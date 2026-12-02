use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::interval;
use tracing::{debug, info};

use crate::protocol::{
    decode_client_binary, encode_pong, ClientMessage, ServerTextEvent,
};
use crate::state::{AppState, ControlCommand, StreamMode};

pub async fn handle_stream_ws(socket: WebSocket, state: Arc<AppState>) {
    let clients = state.active_clients.fetch_add(1, Ordering::Relaxed) + 1;
    info!("WebSocket client đã kết nối (tổng: {})", clients);

    let (mut ws_tx, mut ws_rx) = socket.split();

    // Gửi thông tin luồng ban đầu ngay khi kết nối
    if send_stream_info(&mut ws_tx, &state).await.is_err() {
        state.active_clients.fetch_sub(1, Ordering::Relaxed);
        return;
    }

    // Nếu đang ở chế độ H.264, gửi ngay SPS/PPS + keyframe mới nhất để hiển thị trong <1 RTT
    if *state.stream_mode.read() == StreamMode::ScrcpyH264 {
        let cfg = state.h264_config.read().clone();
        let kf = state.h264_last_keyframe.read().clone();
        if let Some(c) = cfg {
            let _ = ws_tx.send(Message::Binary(c.wire_bytes.to_vec())).await;
        }
        if let Some(k) = kf {
            let _ = ws_tx.send(Message::Binary(k.wire_bytes.to_vec())).await;
        } else {
            let _ = state.control_tx.try_send(ControlCommand::RequestKeyframe);
        }
    } else {
        // Gửi khung hình JPEG mới nhất ngay lập tức (0ms black screen)
        let init_jpeg = state.jpeg_tx.borrow().clone();
        if let Some(frame) = init_jpeg {
            let _ = ws_tx.send(Message::Binary(frame.wire_bytes.to_vec())).await;
        }
    }

    let mut h264_rx = state.h264_tx.subscribe();
    let mut jpeg_rx = state.jpeg_tx.subscribe();
    let mut clip_rx = state.clipboard_tx.subscribe();
    let mut quality_rx = state.quality_tx.subscribe();
    let mut telemetry_tick = interval(Duration::from_millis(1200));

    // Theo dõi trạng thái cần keyframe khi client mạng VN bị trễ gói
    let mut waiting_for_keyframe = false;
    let mut last_mode = *state.stream_mode.read();

    loop {
        tokio::select! {
            biased;

            // 1. Ưu tiên cao nhất: Nhận thao tác chạm / phím / Ping từ trình duyệt (<1ms)
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        if let Some(msg) = decode_client_binary(&data) {
                            match msg {
                                ClientMessage::Ping { client_ts_ms } => {
                                    let pong = encode_pong(client_ts_ms);
                                    if ws_tx.send(Message::Binary(pong.to_vec())).await.is_err() {
                                        break;
                                    }
                                }
                                ClientMessage::Touch { action, pointer_id, x_norm, y_norm, pressure } => {
                                    let _ = state.control_tx.try_send(ControlCommand::Touch {
                                        action,
                                        pointer_id,
                                        x_norm,
                                        y_norm,
                                        pressure,
                                    });
                                }
                                ClientMessage::Key { action, keycode, meta } => {
                                    let _ = state.control_tx.try_send(ControlCommand::Key {
                                        action,
                                        keycode,
                                        meta,
                                    });
                                }
                                ClientMessage::Scroll { x_norm, y_norm, h_scroll, v_scroll } => {
                                    let _ = state.control_tx.try_send(ControlCommand::Scroll {
                                        x_norm,
                                        y_norm,
                                        h_scroll,
                                        v_scroll,
                                    });
                                }
                                ClientMessage::Action { action_id } => {
                                    let _ = state.control_tx.try_send(ControlCommand::QuickAction(action_id));
                                }
                                ClientMessage::Text { paste, text } => {
                                    let _ = state.control_tx.try_send(ControlCommand::InjectText { paste, text });
                                }
                                ClientMessage::Quality { preset } => {
                                    let _ = state.quality_tx.send(preset);
                                    let _ = send_stream_info(&mut ws_tx, &state).await;
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Text(txt))) => {
                        handle_client_json(&state, &txt);
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if ws_tx.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        debug!("WebSocket recv error: {}", e);
                        break;
                    }
                    _ => {}
                }
            }

            // 2. Luồng H.264 Tier 1 (zero-copy broadcast, tự động phục hồi khi nghẽn mạng VN)
            pkt = h264_rx.recv() => {
                match pkt {
                    Ok(frame) => {
                        if waiting_for_keyframe {
                            if !frame.is_keyframe {
                                continue;
                            }
                            waiting_for_keyframe = false;
                        }
                        if ws_tx.send(Message::Binary(frame.wire_bytes.to_vec())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        state.stats.write().dropped_frames += skipped;
                        // Chờ IDR keyframe tự nhiên mỗi 1 giây — KHÔNG gọi TYPE_RESET_VIDEO vì sẽ phá hủy/tạo lại MediaCodec gây giật & nhoè!
                        waiting_for_keyframe = true;
                    }
                    Err(_) => break,
                }
            }

            // 3. Luồng JPEG Tier 2/3 (`watch` luôn lấy khung mới nhất — 0ms tồn đọng hàng đợi!)
            changed = jpeg_rx.changed() => {
                if changed.is_ok() {
                    let maybe_frame = jpeg_rx.borrow_and_update().clone();
                    if let Some(frame) = maybe_frame {
                        if ws_tx.send(Message::Binary(frame.wire_bytes.to_vec())).await.is_err() {
                            break;
                        }
                    }
                }
            }

            // 4. Đồng bộ clipboard từ Android về trình duyệt
            clip = clip_rx.recv() => {
                if let Ok(text) = clip {
                    let evt = ServerTextEvent::Clipboard { text };
                    if let Ok(json) = serde_json::to_string(&evt) {
                        if ws_tx.send(Message::Text(json)).await.is_err() {
                            break;
                        }
                    }
                }
            }

            // 5. Thông báo khi chất lượng thay đổi từ client khác hoặc API
            q_changed = quality_rx.changed() => {
                if q_changed.is_ok() {
                    let _ = quality_rx.borrow_and_update();
                    if send_stream_info(&mut ws_tx, &state).await.is_err() {
                        break;
                    }
                }
            }

            // 6. Nhịp tim Telemetry mỗi 1.2 giây
            _ = telemetry_tick.tick() => {
                let cur_mode = *state.stream_mode.read();
                if cur_mode != last_mode {
                    last_mode = cur_mode;
                    if send_stream_info(&mut ws_tx, &state).await.is_err() {
                        break;
                    }
                }

                let st = state.stats.read().clone();
                let evt = ServerTextEvent::Telemetry {
                    fps: (st.fps * 10.0).round() / 10.0,
                    bitrate_kbps: st.bitrate_kbps,
                    encode_ms: (st.encode_ms * 10.0).round() / 10.0,
                    clients: state.client_count(),
                    uptime_secs: state.uptime_secs(),
                    battery: st.battery,
                    current_app: st.current_app,
                };
                if let Ok(json) = serde_json::to_string(&evt) {
                    if ws_tx.send(Message::Text(json)).await.is_err() {
                        break;
                    }
                }
            }
        }
    }

    let left = state.active_clients.fetch_sub(1, Ordering::Relaxed).saturating_sub(1);
    info!("WebSocket client đã ngắt kết nối (còn lại: {})", left);
}

async fn send_stream_info(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    state: &Arc<AppState>,
) -> Result<(), axum::Error> {
    let mode = *state.stream_mode.read();
    let (w, h) = *state.device_size.read();
    let preset = state.current_preset();
    let st = state.stats.read().clone();

    let evt = ServerTextEvent::StreamInfo {
        mode: mode.as_str().to_string(),
        codec: mode.codec_label().to_string(),
        width: w,
        height: h,
        preset_id: preset.id(),
        preset_label: preset.label().to_string(),
        device_label: st.model,
        server_node: state.config.server_node.clone(),
        android_version: st.android_version,
        is_demo: mode == StreamMode::VirtualDemo,
    };

    if let Ok(json) = serde_json::to_string(&evt) {
        ws_tx.send(Message::Text(json)).await?;
    }
    Ok(())
}

fn handle_client_json(state: &Arc<AppState>, raw: &str) {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(kind) = val.get("type").and_then(|v| v.as_str()) {
            match kind {
                "launch_app" => {
                    if let Some(app) = val.get("app").and_then(|v| v.as_str()) {
                        let _ = state
                            .control_tx
                            .try_send(ControlCommand::LaunchApp(app.to_string()));
                    }
                }
                "rotate" => {
                    if let Some(ori) = val.get("orientation").and_then(|v| v.as_u64()) {
                        let _ = state
                            .control_tx
                            .try_send(ControlCommand::SetOrientation(ori as u8));
                    }
                }
                "request_keyframe" => {
                    let _ = state.control_tx.try_send(ControlCommand::RequestKeyframe);
                }
                _ => {}
            }
        }
    }
}
