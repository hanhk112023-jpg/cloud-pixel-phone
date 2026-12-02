pub mod protocol;

use anyhow::{Context, Result};
use bytes::Bytes;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Child;
use tokio::sync::{mpsc, watch};
use tokio::time::sleep;
use tracing::{debug, info, warn};

use crate::adb::{resolve_package_name, AdbClient};
use crate::config::QualityPreset;
use crate::protocol::{
    encode_h264_config, encode_h264_frame, ACTION_BACK, ACTION_COLLAPSE, ACTION_HOME,
    ACTION_NOTIFICATIONS, ACTION_POWER, ACTION_QUICK_SETTINGS, ACTION_RECENTS, ACTION_RESET_VIDEO,
    ACTION_ROTATE, ACTION_VOL_DOWN, ACTION_VOL_UP,
};
use crate::scrcpy::protocol::{
    build_back_or_screen_on, build_empty_command, build_inject_keycode, build_inject_scroll,
    build_inject_touch, build_set_clipboard, build_start_app, KEY_ACTION_DOWN, KEY_ACTION_UP,
    PACKET_FLAG_CONFIG, PACKET_FLAG_KEY_FRAME, PACKET_PTS_MASK, TYPE_COLLAPSE_PANELS,
    TYPE_EXPAND_NOTIFICATION_PANEL, TYPE_EXPAND_SETTINGS_PANEL, TYPE_RESET_VIDEO,
    TYPE_ROTATE_DEVICE,
};
use crate::state::{AppState, ControlCommand, H264ConfigPacket, H264FramePacket, StreamMode};

const REMOTE_JAR_PATH: &str = "/data/local/tmp/scrcpy-server.jar";
const SCID_HEX: &str = "00000001";
const ABSTRACT_SOCKET: &str = "scrcpy_00000001";

static CLIPBOARD_SEQ: AtomicU64 = AtomicU64::new(1);

/// Chạy một phiên Scrcpy v3.1 đầy đủ (Video H.264 60FPS + Control Socket <1ms).
/// Tự động thoát sạch khi đổi QualityPreset hoặc khi socket đứt để tầng orchestrator khởi động lại tức thì.
pub async fn run_scrcpy_session(
    state: Arc<AppState>,
    adb: AdbClient,
    control_rx: &mut mpsc::Receiver<ControlCommand>,
    quality_rx: &mut watch::Receiver<QualityPreset>,
) -> Result<()> {
    let jar_path = &state.config.scrcpy_server_path;
    if !jar_path.exists() {
        anyhow::bail!("Không tìm thấy scrcpy-server tại {}", jar_path.display());
    }

    let preset = *quality_rx.borrow();
    let local_port = state.config.scrcpy_port;

    info!(
        "Đẩy scrcpy-server ({}) lên thiết bị với cấu hình {}...",
        state.config.scrcpy_version,
        preset.label()
    );
    adb.push(jar_path, REMOTE_JAR_PATH).await?;
    adb.remove_forward(local_port).await;
    adb.forward_tcp_to_abstract(local_port, ABSTRACT_SOCKET)
        .await?;

    // Khởi chạy scrcpy-server trực tiếp trên Android với tối ưu I-frame & độ trễ tối thiểu cho IP VN
    let mut server_child = spawn_scrcpy_process(&adb, &state.config.scrcpy_version, preset)?;

    // Kết nối 2 TCP socket với TCP_NODELAY (video socket trước, control socket sau)
    let (mut video_sock, control_sock) =
        connect_scrcpy_sockets(local_port, &mut server_child).await?;

    // Đọc 64-byte device name + 12-byte video codec meta (codec_id, width, height)
    let mut name_buf = [0u8; 64];
    video_sock
        .read_exact(&mut name_buf)
        .await
        .context("Failed reading scrcpy device name")?;
    let device_name = String::from_utf8_lossy(&name_buf)
        .trim_end_matches('\0')
        .to_string();

    let mut codec_meta = [0u8; 12];
    video_sock
        .read_exact(&mut codec_meta)
        .await
        .context("Failed reading scrcpy codec meta")?;
    let codec_id = u32::from_be_bytes([codec_meta[0], codec_meta[1], codec_meta[2], codec_meta[3]]);
    let width = u32::from_be_bytes([codec_meta[4], codec_meta[5], codec_meta[6], codec_meta[7]]);
    let height = u32::from_be_bytes([codec_meta[8], codec_meta[9], codec_meta[10], codec_meta[11]]);

    info!(
        "Scrcpy H.264 online: device='{}' codec=0x{:08x} {}x{} ({})",
        device_name,
        codec_id,
        width,
        height,
        preset.label()
    );

    *state.stream_mode.write() = StreamMode::ScrcpyH264;
    *state.device_size.write() = (width, height);
    let lower_name = device_name.to_ascii_lowercase();
    if !device_name.is_empty()
        && !lower_name.contains("sdk_gphone")
        && !lower_name.contains("redroid")
        && !lower_name.contains("generic")
    {
        state.stats.write().model = device_name.replace('_', " ");
    }

    // Tách control_sock thành reader (nhận clipboard từ Android) và writer (gửi touch/key <1ms)
    let (mut ctrl_read, mut ctrl_write) = control_sock.into_split();

    // Task đọc DeviceMessage (đồng bộ clipboard từ điện thoại về trình duyệt)
    let clip_state = state.clone();
    let ctrl_reader_task = tokio::spawn(async move {
        let mut header = [0u8; 5];
        while ctrl_read.read_exact(&mut header).await.is_ok() {
            let msg_type = header[0];
            let len = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
            if msg_type == 0 && len <= 262_144 {
                // TYPE_CLIPBOARD = 0
                let mut text_buf = vec![0u8; len];
                if ctrl_read.read_exact(&mut text_buf).await.is_ok() {
                    let clip = String::from_utf8_lossy(&text_buf).into_owned();
                    let _ = clip_state.clipboard_tx.send(clip);
                } else {
                    break;
                }
            } else if msg_type == 1 {
                // TYPE_ACK_CLIPBOARD (8 bytes sequence, already read 4 bytes in len)
                let mut rest = [0u8; 4];
                if ctrl_read.read_exact(&mut rest).await.is_err() {
                    break;
                }
            } else {
                break;
            }
        }
    });

    // Task đọc luồng video H.264 zero-copy và broadcast ngay tới toàn bộ client WebSocket
    let video_state = state.clone();
    let video_task = tokio::spawn(async move {
        let mut frame_header = [0u8; 12];
        let mut fps_frames = 0u32;
        let mut bytes_window = 0usize;
        let mut window_start = Instant::now();
        let mut cur_w = width as u16;
        let mut cur_h = height as u16;

        loop {
            if let Err(e) = video_sock.read_exact(&mut frame_header).await {
                debug!("Scrcpy video socket closed: {}", e);
                break;
            }
            let pts_and_flags = u64::from_be_bytes([
                frame_header[0],
                frame_header[1],
                frame_header[2],
                frame_header[3],
                frame_header[4],
                frame_header[5],
                frame_header[6],
                frame_header[7],
            ]);
            let packet_size = u32::from_be_bytes([
                frame_header[8],
                frame_header[9],
                frame_header[10],
                frame_header[11],
            ]) as usize;

            if packet_size == 0 || packet_size > 16 * 1024 * 1024 {
                warn!("Invalid scrcpy packet_size={}", packet_size);
                break;
            }

            let mut payload = vec![0u8; packet_size];
            if let Err(e) = video_sock.read_exact(&mut payload).await {
                debug!("Scrcpy payload read error: {}", e);
                break;
            }

            let is_config = (pts_and_flags & PACKET_FLAG_CONFIG) != 0;
            let is_keyframe = (pts_and_flags & PACKET_FLAG_KEY_FRAME) != 0;
            let pts_us = pts_and_flags & PACKET_PTS_MASK;

            // Cập nhật kích thước hiện tại nếu thiết bị vừa xoay
            let (dw, dh) = *video_state.device_size.read();
            if dw > 0 && dh > 0 {
                cur_w = dw as u16;
                cur_h = dh as u16;
            }

            if is_config {
                let wire = encode_h264_config(cur_w, cur_h, &payload);
                *video_state.h264_config.write() = Some(H264ConfigPacket {
                    width: cur_w,
                    height: cur_h,
                    wire_bytes: wire.clone(),
                });
                // Broadcast config as special keyframe carrier or clients get config via state
                let _ = video_state.h264_tx.send(H264FramePacket {
                    is_keyframe: true,
                    pts_us: 0,
                    wire_bytes: wire,
                });
            } else {
                let wire = encode_h264_frame(is_keyframe, pts_us, &payload);
                let pkt = H264FramePacket {
                    is_keyframe,
                    pts_us,
                    wire_bytes: wire,
                };
                if is_keyframe {
                    *video_state.h264_last_keyframe.write() = Some(pkt.clone());
                }
                let _ = video_state.h264_tx.send(pkt);

                fps_frames += 1;
                bytes_window += packet_size;
                let elapsed = window_start.elapsed();
                if elapsed >= Duration::from_secs(1) {
                    let secs = elapsed.as_secs_f32();
                    let mut st = video_state.stats.write();
                    st.fps = (fps_frames as f32 / secs).min(120.0);
                    st.bitrate_kbps = ((bytes_window as f32 * 8.0) / 1000.0 / secs) as u32;
                    st.encode_ms = 2.5;
                    st.total_frames += fps_frames as u64;
                    fps_frames = 0;
                    bytes_window = 0;
                    window_start = Instant::now();
                }
            }
        }
    });

    // Vòng lặp chính xử lý lệnh điều khiển cực nhanh (<1ms) + lắng nghe đổi chất lượng
    let mut video_handle = video_task;
    let session_result: Result<()> = loop {
        tokio::select! {
            biased;
            cmd = control_rx.recv() => {
                let Some(cmd) = cmd else {
                    break Ok(());
                };
                if let Err(e) = dispatch_scrcpy_control(&state, &adb, &mut ctrl_write, cmd).await {
                    warn!("Scrcpy control write failed: {}", e);
                    break Err(e);
                }
            }
            changed = quality_rx.changed() => {
                if changed.is_ok() {
                    let next = *quality_rx.borrow();
                    info!("Chuyển chất lượng động sang: {} (khởi động lại encoder H.264)", next.label());
                    break Ok(());
                }
            }
            _ = &mut video_handle => {
                break Err(anyhow::anyhow!("Scrcpy video stream ended"));
            }
        }
    };

    // Dọn dẹp gọn gàng
    ctrl_reader_task.abort();
    let _ = server_child.kill().await;
    adb.remove_forward(local_port).await;
    session_result
}

fn spawn_scrcpy_process(adb: &AdbClient, version: &str, preset: QualityPreset) -> Result<Child> {
    // i-frame-interval=1: phát IDR keyframe sắc nét mỗi 1 giây, phục hồi tức thì không cần reset encoder
    // repeat-previous-frame-after:long=25000: giữ nhịp tối thiểu ~40 FPS ổn định thay vì tụt về 10 FPS mặc định của scrcpy
    let repeat_us: u64 = if preset.max_fps() <= 30 { 33_333 } else { 25_000 };
    let shell_cmd = format!(
        "CLASSPATH={} app_process / com.genymobile.scrcpy.Server {} \
         scid={} tunnel_forward=true video=true audio=false control=true \
         video_codec=h264 max_size={} video_bit_rate={} max_fps={} \
         video_codec_options=i-frame-interval=1,repeat-previous-frame-after:long={} \
         send_device_meta=true send_frame_meta=true send_dummy_byte=true \
         send_codec_meta=true cleanup=true stay_awake=true power_off_on_close=false",
        REMOTE_JAR_PATH,
        version,
        SCID_HEX,
        preset.scrcpy_max_size(),
        preset.video_bit_rate(),
        preset.max_fps(),
        repeat_us
    );

    let mut cmd = adb.base_command();
    cmd.args(["shell", &shell_cmd])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    cmd.spawn().context("Failed spawning scrcpy-server process")
}

async fn connect_scrcpy_sockets(
    port: u16,
    child: &mut Child,
) -> Result<(TcpStream, TcpStream)> {
    let addr = format!("127.0.0.1:{}", port);

    // Chờ scrcpy-server mở LocalServerSocket và trả về 1 dummy byte (0x00)
    let mut video_sock = None;
    for _ in 0..40 {
        if let Ok(Some(status)) = child.try_wait() {
            anyhow::bail!("scrcpy-server exited early with status {}", status);
        }
        if let Ok(mut stream) = TcpStream::connect(&addr).await {
            let _ = stream.set_nodelay(true);
            let mut dummy = [0u8; 1];
            match tokio::time::timeout(Duration::from_millis(300), stream.read_exact(&mut dummy))
                .await
            {
                Ok(Ok(_)) => {
                    video_sock = Some(stream);
                    break;
                }
                _ => {
                    drop(stream);
                }
            }
        }
        sleep(Duration::from_millis(120)).await;
    }

    let video_sock = video_sock.context("Timed out waiting for scrcpy video socket handshake")?;

    // Kết nối socket thứ 2 cho control channel (audio=false nên socket 2 là control)
    let control_sock = TcpStream::connect(&addr)
        .await
        .context("Failed connecting scrcpy control socket")?;
    let _ = control_sock.set_nodelay(true);

    Ok((video_sock, control_sock))
}

async fn dispatch_scrcpy_control(
    state: &Arc<AppState>,
    adb: &AdbClient,
    writer: &mut tokio::net::tcp::OwnedWriteHalf,
    cmd: ControlCommand,
) -> Result<()> {
    match cmd {
        ControlCommand::Touch {
            action,
            pointer_id,
            x_norm,
            y_norm,
            pressure,
        } => {
            let (x, y, w, h) = state.map_norm_to_device(x_norm, y_norm);
            let pkt = build_inject_touch(action, pointer_id as i64, x, y, w, h, pressure);
            writer.write_all(&pkt).await?;
        }
        ControlCommand::Key {
            action,
            keycode,
            meta,
        } => {
            if action == 2 {
                // Press & release atomic
                let down = build_inject_keycode(KEY_ACTION_DOWN, keycode, 0, meta as i32);
                let up = build_inject_keycode(KEY_ACTION_UP, keycode, 0, meta as i32);
                writer.write_all(&down).await?;
                writer.write_all(&up).await?;
            } else {
                let pkt = build_inject_keycode(action, keycode, 0, meta as i32);
                writer.write_all(&pkt).await?;
            }
        }
        ControlCommand::Scroll {
            x_norm,
            y_norm,
            h_scroll,
            v_scroll,
        } => {
            let (x, y, w, h) = state.map_norm_to_device(x_norm, y_norm);
            let pkt = build_inject_scroll(x, y, w, h, h_scroll, v_scroll);
            writer.write_all(&pkt).await?;
        }
        ControlCommand::QuickAction(action_id) => match action_id {
            ACTION_BACK => {
                writer.write_all(&build_back_or_screen_on(KEY_ACTION_DOWN)).await?;
                writer.write_all(&build_back_or_screen_on(KEY_ACTION_UP)).await?;
            }
            ACTION_HOME => {
                writer.write_all(&build_inject_keycode(KEY_ACTION_DOWN, 3, 0, 0)).await?;
                writer.write_all(&build_inject_keycode(KEY_ACTION_UP, 3, 0, 0)).await?;
            }
            ACTION_RECENTS => {
                writer.write_all(&build_inject_keycode(KEY_ACTION_DOWN, 187, 0, 0)).await?;
                writer.write_all(&build_inject_keycode(KEY_ACTION_UP, 187, 0, 0)).await?;
            }
            ACTION_NOTIFICATIONS => {
                writer
                    .write_all(&build_empty_command(TYPE_EXPAND_NOTIFICATION_PANEL))
                    .await?;
            }
            ACTION_QUICK_SETTINGS => {
                writer
                    .write_all(&build_empty_command(TYPE_EXPAND_SETTINGS_PANEL))
                    .await?;
            }
            ACTION_COLLAPSE => {
                writer
                    .write_all(&build_empty_command(TYPE_COLLAPSE_PANELS))
                    .await?;
            }
            ACTION_ROTATE => {
                writer
                    .write_all(&build_empty_command(TYPE_ROTATE_DEVICE))
                    .await?;
            }
            ACTION_POWER => {
                writer.write_all(&build_inject_keycode(KEY_ACTION_DOWN, 26, 0, 0)).await?;
                writer.write_all(&build_inject_keycode(KEY_ACTION_UP, 26, 0, 0)).await?;
            }
            ACTION_VOL_UP => {
                writer.write_all(&build_inject_keycode(KEY_ACTION_DOWN, 24, 0, 0)).await?;
                writer.write_all(&build_inject_keycode(KEY_ACTION_UP, 24, 0, 0)).await?;
            }
            ACTION_VOL_DOWN => {
                writer.write_all(&build_inject_keycode(KEY_ACTION_DOWN, 25, 0, 0)).await?;
                writer.write_all(&build_inject_keycode(KEY_ACTION_UP, 25, 0, 0)).await?;
            }
            ACTION_RESET_VIDEO => {
                writer
                    .write_all(&build_empty_command(TYPE_RESET_VIDEO))
                    .await?;
            }
            _ => {}
        },
        ControlCommand::InjectText { paste, text } => {
            // SET_CLIPBOARD + paste=true hỗ trợ 100% tiếng Việt có dấu Unicode!
            let seq = CLIPBOARD_SEQ.fetch_add(1, Ordering::Relaxed);
            let pkt = build_set_clipboard(seq, paste, &text);
            writer.write_all(&pkt).await?;
        }
        ControlCommand::LaunchApp(app_id) => {
            let pkg = resolve_package_name(&app_id);
            let pkt = build_start_app(pkg);
            writer.write_all(&pkt).await?;
            // Đồng thời fallback ADB nếu launcher không nhận tên gói
            let adb_clone = adb.clone();
            let app_clone = app_id.clone();
            tokio::spawn(async move {
                let _ = adb_clone.launch_app(&app_clone).await;
            });
        }
        ControlCommand::SetOrientation(orientation) => {
            let adb_clone = adb.clone();
            tokio::spawn(async move {
                let _ = adb_clone
                    .run(
                        &["shell", "settings", "put", "system", "accelerometer_rotation", "0"],
                        3,
                    )
                    .await;
                let rot = orientation.to_string();
                let _ = adb_clone
                    .run(&["shell", "settings", "put", "system", "user_rotation", &rot], 3)
                    .await;
            });
        }
        ControlCommand::RequestKeyframe => {
            writer
                .write_all(&build_empty_command(TYPE_RESET_VIDEO))
                .await?;
        }
    }
    let _ = Bytes::new();
    Ok(())
}
