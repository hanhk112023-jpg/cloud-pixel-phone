use ahash::AHasher;
use bytes::Bytes;
use jpeg_encoder::{ColorType, Encoder};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use tokio::time::sleep;
use tracing::{debug, info, warn};

use crate::adb::AdbClient;
use crate::config::QualityPreset;
use crate::protocol::{
    encode_jpeg_frame, ACTION_BACK, ACTION_COLLAPSE, ACTION_HOME, ACTION_NOTIFICATIONS,
    ACTION_POWER, ACTION_QUICK_SETTINGS, ACTION_RECENTS, ACTION_ROTATE, ACTION_VOL_DOWN,
    ACTION_VOL_UP, TOUCH_ACTION_DOWN, TOUCH_ACTION_UP,
};
use crate::state::{AppState, ControlCommand, JpegFramePacket, RawRgbaFrame, StreamMode};

/// Tier 2 Fallback: Chụp framebuffer RGBA thô (`adb exec-out screencap`) không nén PNG
/// và mã hóa bằng Rust SIMD `jpeg-encoder` (~4-8ms) với cơ chế lọc khung hình trùng (0 byte khi đứng yên).
pub async fn run_raw_adb_session(
    state: Arc<AppState>,
    adb: AdbClient,
    control_rx: &mut mpsc::Receiver<ControlCommand>,
    quality_rx: &mut watch::Receiver<QualityPreset>,
) {
    info!("Kích hoạt Tier 2: Rust TurboJPEG Raw Framebuffer Engine");
    *state.stream_mode.write() = StreamMode::RawAdbJpeg;

    let capture_state = state.clone();
    let capture_adb = adb.clone();
    let capture_task = tokio::spawn(async move {
        let mut seq: u32 = 0;
        let mut last_hash: u64 = 0;
        let mut fps_frames = 0u32;
        let mut bytes_window = 0usize;
        let mut window_start = Instant::now();
        let mut consecutive_errors = 0u32;

        loop {
            let t0 = Instant::now();
            match capture_adb.screencap_raw().await {
                Ok(raw) => {
                    consecutive_errors = 0;
                    if let Some((w, h, rgba_offset)) = parse_screencap_header(&raw) {
                        *capture_state.device_size.write() = (w, h);
                        let rgba = &raw[rgba_offset..];
                        let hash = fast_frame_hash(rgba);

                        if hash != last_hash || seq == 0 {
                            last_hash = hash;
                            let preset = capture_state.current_preset();
                            let (target_w, quality) = preset.jpeg_profile();

                            // Lưu bản RGBA gốc phục vụ tải ảnh PNG HD
                            if seq % 4 == 0 {
                                *capture_state.latest_rgba.write() = Some(RawRgbaFrame {
                                    width: w,
                                    height: h,
                                    rgba: Bytes::copy_from_slice(rgba),
                                });
                            }

                            let enc_start = Instant::now();
                            if let Some((dw, dh, jpeg)) =
                                downscale_and_encode_jpeg(rgba, w, h, target_w, quality)
                            {
                                let enc_ms = enc_start.elapsed().as_secs_f32() * 1000.0;
                                seq = seq.wrapping_add(1);
                                let jpeg_len = jpeg.len();
                                let wire = encode_jpeg_frame(dw as u16, dh as u16, seq, &jpeg);

                                let pkt = JpegFramePacket {
                                    width: dw as u16,
                                    height: dh as u16,
                                    seq,
                                    jpeg_raw: Bytes::from(jpeg),
                                    wire_bytes: wire,
                                };
                                let _ = capture_state.jpeg_tx.send(Some(pkt));

                                fps_frames += 1;
                                bytes_window += jpeg_len;
                                let elapsed = window_start.elapsed();
                                if elapsed >= Duration::from_secs(1) {
                                    let secs = elapsed.as_secs_f32();
                                    let mut st = capture_state.stats.write();
                                    st.fps = fps_frames as f32 / secs;
                                    st.bitrate_kbps =
                                        ((bytes_window as f32 * 8.0) / 1000.0 / secs) as u32;
                                    st.encode_ms = enc_ms;
                                    st.total_frames += fps_frames as u64;
                                    fps_frames = 0;
                                    bytes_window = 0;
                                    window_start = Instant::now();
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    consecutive_errors += 1;
                    debug!("raw screencap err ({}): {}", consecutive_errors, e);
                    if consecutive_errors >= 5 {
                        warn!("Mất kết nối ADB trong chế độ Raw Framebuffer");
                        break;
                    }
                    sleep(Duration::from_millis(200)).await;
                }
            }

            // Điều tiết chu kỳ tối thiểu 16ms (~60 FPS tối đa)
            let spent = t0.elapsed();
            if spent < Duration::from_millis(16) {
                sleep(Duration::from_millis(16) - spent).await;
            }
        }
    });

    // Theo dõi trạng thái chạm để gom DOWN -> UP thành tap/swipe mượt mà trên ADB fallback
    let mut active_touch: Option<(i32, i32, Instant)> = None;
    let mut capture_handle = capture_task;

    loop {
        tokio::select! {
            biased;
            cmd = control_rx.recv() => {
                let Some(cmd) = cmd else { break };
                handle_adb_control(&state, &adb, cmd, &mut active_touch);
            }
            changed = quality_rx.changed() => {
                if changed.is_ok() {
                    info!("Tier 2 chuyển chất lượng sang {}", quality_rx.borrow().label());
                }
            }
            _ = &mut capture_handle => {
                break;
            }
        }
    }
}

fn handle_adb_control(
    state: &Arc<AppState>,
    adb: &AdbClient,
    cmd: ControlCommand,
    active_touch: &mut Option<(i32, i32, Instant)>,
) {
    let adb = adb.clone();
    match cmd {
        ControlCommand::Touch {
            action,
            x_norm,
            y_norm,
            ..
        } => {
            let (x, y, _, _) = state.map_norm_to_device(x_norm, y_norm);
            if action == TOUCH_ACTION_DOWN {
                *active_touch = Some((x, y, Instant::now()));
            } else if action == TOUCH_ACTION_UP {
                if let Some((sx, sy, started)) = active_touch.take() {
                    let dx = (x - sx) as f32;
                    let dy = (y - sy) as f32;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let dur = started.elapsed().as_millis().clamp(60, 400);
                    tokio::spawn(async move {
                        if dist < 24.0 {
                            let xs = x.to_string();
                            let ys = y.to_string();
                            let _ = adb.run(&["shell", "input", "tap", &xs, &ys], 4).await;
                        } else {
                            let s1 = sx.to_string();
                            let s2 = sy.to_string();
                            let e1 = x.to_string();
                            let e2 = y.to_string();
                            let d = dur.to_string();
                            let _ = adb
                                .run(&["shell", "input", "swipe", &s1, &s2, &e1, &e2, &d], 4)
                                .await;
                        }
                    });
                }
            }
        }
        ControlCommand::Scroll {
            x_norm,
            y_norm,
            v_scroll,
            ..
        } => {
            let (x, y, _, h) = state.map_norm_to_device(x_norm, y_norm);
            let delta = (v_scroll * 45.0).clamp(-500.0, 500.0) as i32;
            let y2 = (y + delta).clamp(40, (h as i32) - 40);
            tokio::spawn(async move {
                let xs = x.to_string();
                let y1s = y.to_string();
                let y2s = y2.to_string();
                let _ = adb
                    .run(&["shell", "input", "swipe", &xs, &y1s, &xs, &y2s, "120"], 4)
                    .await;
            });
        }
        ControlCommand::Key {
            action, keycode, ..
        } => {
            if action != 1 {
                tokio::spawn(async move {
                    let kc = keycode.to_string();
                    let _ = adb.run(&["shell", "input", "keyevent", &kc], 4).await;
                });
            }
        }
        ControlCommand::QuickAction(id) => {
            tokio::spawn(async move {
                match id {
                    ACTION_BACK => {
                        let _ = adb.run(&["shell", "input", "keyevent", "4"], 4).await;
                    }
                    ACTION_HOME => {
                        let _ = adb.run(&["shell", "input", "keyevent", "3"], 4).await;
                    }
                    ACTION_RECENTS => {
                        let _ = adb.run(&["shell", "input", "keyevent", "187"], 4).await;
                    }
                    ACTION_NOTIFICATIONS => {
                        let _ = adb
                            .run(&["shell", "cmd", "statusbar", "expand-notifications"], 4)
                            .await;
                    }
                    ACTION_QUICK_SETTINGS => {
                        let _ = adb
                            .run(&["shell", "cmd", "statusbar", "expand-settings"], 4)
                            .await;
                    }
                    ACTION_COLLAPSE => {
                        let _ = adb.run(&["shell", "cmd", "statusbar", "collapse"], 4).await;
                    }
                    ACTION_POWER => {
                        let _ = adb.run(&["shell", "input", "keyevent", "26"], 4).await;
                    }
                    ACTION_VOL_UP => {
                        let _ = adb.run(&["shell", "input", "keyevent", "24"], 4).await;
                    }
                    ACTION_VOL_DOWN => {
                        let _ = adb.run(&["shell", "input", "keyevent", "25"], 4).await;
                    }
                    ACTION_ROTATE => {
                        let _ = adb
                            .run(
                                &[
                                    "shell",
                                    "settings",
                                    "put",
                                    "system",
                                    "accelerometer_rotation",
                                    "0",
                                ],
                                4,
                            )
                            .await;
                        let (_, cur, _) = adb
                            .run(&["shell", "settings", "get", "system", "user_rotation"], 3)
                            .await
                            .unwrap_or((false, "0".into(), String::new()));
                        let next = if cur.trim() == "1" { "0" } else { "1" };
                        let _ = adb
                            .run(&["shell", "settings", "put", "system", "user_rotation", next], 4)
                            .await;
                    }
                    _ => {}
                }
            });
        }
        ControlCommand::InjectText { text, .. } => {
            tokio::spawn(async move {
                let escaped = text
                    .replace(' ', "%s")
                    .replace('&', "\\&")
                    .replace('\'', "\\'")
                    .replace('"', "\\\"");
                let _ = adb.run(&["shell", "input", "text", &escaped], 6).await;
            });
        }
        ControlCommand::LaunchApp(app) => {
            tokio::spawn(async move {
                let _ = adb.launch_app(&app).await;
            });
        }
        ControlCommand::SetOrientation(ori) => {
            tokio::spawn(async move {
                let _ = adb
                    .run(
                        &["shell", "settings", "put", "system", "accelerometer_rotation", "0"],
                        4,
                    )
                    .await;
                let s = ori.to_string();
                let _ = adb
                    .run(&["shell", "settings", "put", "system", "user_rotation", &s], 4)
                    .await;
            });
        }
        ControlCommand::RequestKeyframe => {}
    }
}

/// Phân tích header raw `screencap` (hỗ trợ cả Android <=8 12-byte và Android 9+ 16-byte)
fn parse_screencap_header(raw: &[u8]) -> Option<(u32, u32, usize)> {
    if raw.len() < 16 {
        return None;
    }
    let w = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let h = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let expected_pixels = (w as usize) * (h as usize) * 4;
    if raw.len() >= expected_pixels + 16 {
        Some((w, h, 16))
    } else if raw.len() >= expected_pixels + 12 {
        Some((w, h, 12))
    } else {
        None
    }
}

/// Băm mẫu pixel siêu tốc (<0.1ms) để bỏ qua khung hình tĩnh hoàn toàn
fn fast_frame_hash(rgba: &[u8]) -> u64 {
    let mut hasher = AHasher::default();
    let step = (rgba.len() / 256).max(64);
    let mut idx = 0;
    while idx + 8 <= rgba.len() {
        rgba[idx..idx + 8].hash(&mut hasher);
        idx += step;
    }
    hasher.finish()
}

/// Giảm độ phân giải nhanh (RGB24) và nén JPEG SIMD bằng `jpeg-encoder`
pub fn downscale_and_encode_jpeg(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    max_short_side: u32,
    quality: u8,
) -> Option<(u32, u32, Vec<u8>)> {
    let short_side = src_w.min(src_h).max(1);
    let scale = if short_side > max_short_side {
        max_short_side as f32 / short_side as f32
    } else {
        1.0
    };
    let dst_w = ((src_w as f32 * scale).round() as u32).max(64) & !1;
    let dst_h = ((src_h as f32 * scale).round() as u32).max(64) & !1;

    let mut rgb = vec![0u8; (dst_w * dst_h * 3) as usize];
    let x_ratio = (src_w as u64 * 65536) / (dst_w as u64);
    let y_ratio = (src_h as u64 * 65536) / (dst_h as u64);

    for dy in 0..dst_h {
        let sy = ((dy as u64 * y_ratio) >> 16) as usize;
        let src_row = sy * (src_w as usize) * 4;
        let dst_row = (dy as usize) * (dst_w as usize) * 3;
        for dx in 0..dst_w {
            let sx = ((dx as u64 * x_ratio) >> 16) as usize;
            let si = src_row + sx * 4;
            let di = dst_row + (dx as usize) * 3;
            if si + 2 < rgba.len() {
                rgb[di] = rgba[si];
                rgb[di + 1] = rgba[si + 1];
                rgb[di + 2] = rgba[si + 2];
            }
        }
    }

    let mut out = Vec::with_capacity((dst_w * dst_h / 6) as usize);
    let encoder = Encoder::new(&mut out, quality);
    encoder
        .encode(&rgb, dst_w as u16, dst_h as u16, ColorType::Rgb)
        .ok()?;
    Some((dst_w, dst_h, out))
}
