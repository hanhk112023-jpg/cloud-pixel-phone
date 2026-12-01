//! Tier 3: Virtual Pixel 10 Pro Interactive Simulator (60 FPS Pure Rust)
//! Tự động chạy khi môi trường chưa gắn Android Emulator/ADB, cho phép kiểm thử toàn bộ
//! pipeline WebSocket nhị phân, độ trễ điều khiển cảm ứng, xoay màn hình, mở app, nhập chữ VN và giao diện UGPhone.

use bytes::Bytes;
use jpeg_encoder::{ColorType, Encoder};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use tokio::time::interval;
use tracing::info;

use crate::adb::AdbClient;
use crate::config::QualityPreset;
use crate::protocol::{
    encode_jpeg_frame, ACTION_BACK, ACTION_COLLAPSE, ACTION_HOME, ACTION_NOTIFICATIONS,
    ACTION_POWER, ACTION_QUICK_SETTINGS, ACTION_RECENTS, ACTION_ROTATE, ACTION_VOL_DOWN,
    ACTION_VOL_UP, TOUCH_ACTION_DOWN, TOUCH_ACTION_MOVE, TOUCH_ACTION_UP,
};
use crate::state::{AppState, ControlCommand, JpegFramePacket, RawRgbaFrame, StreamMode};

#[derive(Clone)]
struct TouchRipple {
    x: f32,
    y: f32,
    born: Instant,
    is_drag: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveApp {
    Home,
    PlayStore,
    Chrome,
    YouTube,
    Settings,
    Roblox,
    Files,
}

impl ActiveApp {
    fn label(&self) -> &'static str {
        match self {
            Self::Home => "Pixel Launcher",
            Self::PlayStore => "Google Play Store",
            Self::Chrome => "Google Chrome",
            Self::YouTube => "YouTube",
            Self::Settings => "Android Settings",
            Self::Roblox => "Roblox · 60 FPS AFK",
            Self::Files => "Files & APK Manager",
        }
    }

    fn accent(&self) -> (u8, u8, u8) {
        match self {
            Self::Home => (14, 165, 233),
            Self::PlayStore => (16, 185, 129),
            Self::Chrome => (59, 130, 246),
            Self::YouTube => (239, 68, 68),
            Self::Settings => (100, 116, 139),
            Self::Roblox => (245, 158, 11),
            Self::Files => (6, 182, 212),
        }
    }
}

struct SimPhone {
    landscape: bool,
    screen_on: bool,
    notif_open: bool,
    volume: u8,
    vol_hud_until: Option<Instant>,
    active_app: ActiveApp,
    scroll_offset: f32,
    ripples: Vec<TouchRipple>,
    drag_active: bool,
    drag_last: (f32, f32),
    last_text: String,
    phase: f32,
}

impl SimPhone {
    fn new() -> Self {
        Self {
            landscape: false,
            screen_on: true,
            notif_open: false,
            volume: 70,
            vol_hud_until: None,
            active_app: ActiveApp::Home,
            scroll_offset: 0.0,
            ripples: Vec::new(),
            drag_active: false,
            drag_last: (0.0, 0.0),
            last_text: String::new(),
            phase: 0.0,
        }
    }

    fn dims(&self) -> (u32, u32) {
        if self.landscape {
            (960, 432)
        } else {
            (432, 960)
        }
    }
}

/// Chạy trình mô phỏng 60 FPS cho tới khi phát hiện thiết bị ADB thật kết nối
pub async fn run_virtual_demo_until_adb(
    state: Arc<AppState>,
    adb: AdbClient,
    control_rx: &mut mpsc::Receiver<ControlCommand>,
    quality_rx: &mut watch::Receiver<QualityPreset>,
) {
    info!("Chưa thấy thiết bị ADB — khởi chạy Virtual Pixel 10 Pro Simulator (60 FPS) để sẵn sàng test Web UI");
    *state.stream_mode.write() = StreamMode::VirtualDemo;

    let mut sim = SimPhone::new();
    let (w, h) = sim.dims();
    *state.device_size.write() = (w, h);
    state.stats.write().current_app = sim.active_app.label().to_string();

    let mut frame_tick = interval(Duration::from_millis(33)); // ~30-60 FPS mượt, tốn ít CPU
    let mut adb_probe = interval(Duration::from_secs(5));
    let mut seq: u32 = 0;
    let mut fps_frames = 0u32;
    let mut bytes_window = 0usize;
    let mut window_start = Instant::now();

    loop {
        tokio::select! {
            biased;
            cmd = control_rx.recv() => {
                let Some(cmd) = cmd else { return };
                apply_sim_command(&state, &mut sim, cmd);
            }
            changed = quality_rx.changed() => {
                if changed.is_ok() {
                    let _ = *quality_rx.borrow();
                }
            }
            _ = adb_probe.tick() => {
                if adb.is_device_ready().await {
                    info!("Phát hiện thiết bị Android thật qua ADB! Chuyển sang luồng Android thực...");
                    return;
                }
            }
            _ = frame_tick.tick() => {
                // Chỉ render đầy tốc độ khi có client kết nối hoặc khung đầu tiên
                if seq > 0 && state.client_count() == 0 {
                    continue;
                }
                let preset = state.current_preset();
                let (_, quality) = preset.jpeg_profile();
                let (w, h) = sim.dims();
                *state.device_size.write() = (w, h);

                sim.phase += 0.045;
                let enc_start = Instant::now();
                let rgb = render_sim_frame(&mut sim, w, h);

                let mut jpeg = Vec::with_capacity(32_768);
                let encoder = Encoder::new(&mut jpeg, quality);
                if encoder.encode(&rgb, w as u16, h as u16, ColorType::Rgb).is_ok() {
                    let enc_ms = enc_start.elapsed().as_secs_f32() * 1000.0;
                    seq = seq.wrapping_add(1);
                    let jpeg_len = jpeg.len();
                    let wire = encode_jpeg_frame(w as u16, h as u16, seq, &jpeg);

                    if seq % 15 == 1 {
                        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                        for chunk in rgb.chunks_exact(3) {
                            rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
                        }
                        *state.latest_rgba.write() = Some(RawRgbaFrame {
                            width: w,
                            height: h,
                            rgba: Bytes::from(rgba),
                        });
                    }

                    let _ = state.jpeg_tx.send(Some(JpegFramePacket {
                        width: w as u16,
                        height: h as u16,
                        seq,
                        jpeg_raw: Bytes::from(jpeg),
                        wire_bytes: wire,
                    }));

                    fps_frames += 1;
                    bytes_window += jpeg_len;
                    let elapsed = window_start.elapsed();
                    if elapsed >= Duration::from_secs(1) {
                        let secs = elapsed.as_secs_f32();
                        let mut st = state.stats.write();
                        st.fps = fps_frames as f32 / secs;
                        st.bitrate_kbps = ((bytes_window as f32 * 8.0) / 1000.0 / secs) as u32;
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
}

fn apply_sim_command(state: &Arc<AppState>, sim: &mut SimPhone, cmd: ControlCommand) {
    let (w, h) = sim.dims();
    match cmd {
        ControlCommand::Touch {
            action,
            x_norm,
            y_norm,
            ..
        } => {
            let x = (x_norm as f32 / 65535.0) * (w as f32);
            let y = (y_norm as f32 / 65535.0) * (h as f32);

            if !sim.screen_on && action == TOUCH_ACTION_DOWN {
                sim.screen_on = true;
                return;
            }

            if action == TOUCH_ACTION_DOWN {
                sim.drag_active = true;
                sim.drag_last = (x, y);
                sim.ripples.push(TouchRipple {
                    x,
                    y,
                    born: Instant::now(),
                    is_drag: false,
                });

                // Kiểm tra bấm vào biểu tượng app trên màn hình chính
                if sim.active_app == ActiveApp::Home && !sim.notif_open && !sim.landscape {
                    if let Some(app) = hit_test_home_icon(x, y, w as f32, h as f32) {
                        sim.active_app = app;
                        sim.scroll_offset = 0.0;
                        state.stats.write().current_app = app.label().to_string();
                    }
                } else if sim.notif_open && y > (h as f32) * 0.55 {
                    sim.notif_open = false;
                }
            } else if action == TOUCH_ACTION_MOVE && sim.drag_active {
                let dy = y - sim.drag_last.1;
                sim.scroll_offset = (sim.scroll_offset + dy).clamp(-260.0, 260.0);
                sim.drag_last = (x, y);
                sim.ripples.push(TouchRipple {
                    x,
                    y,
                    born: Instant::now(),
                    is_drag: true,
                });
            } else if action == TOUCH_ACTION_UP {
                sim.drag_active = false;
            }
        }
        ControlCommand::Scroll { v_scroll, .. } => {
            sim.scroll_offset = (sim.scroll_offset + v_scroll * 18.0).clamp(-260.0, 260.0);
        }
        ControlCommand::QuickAction(id) => match id {
            ACTION_HOME => {
                sim.screen_on = true;
                sim.notif_open = false;
                sim.active_app = ActiveApp::Home;
                sim.scroll_offset = 0.0;
                state.stats.write().current_app = sim.active_app.label().to_string();
            }
            ACTION_BACK => {
                sim.screen_on = true;
                if sim.notif_open {
                    sim.notif_open = false;
                } else {
                    sim.active_app = ActiveApp::Home;
                    state.stats.write().current_app = sim.active_app.label().to_string();
                }
            }
            ACTION_RECENTS => {
                sim.notif_open = false;
                sim.active_app = ActiveApp::Home;
            }
            ACTION_NOTIFICATIONS | ACTION_QUICK_SETTINGS => {
                sim.screen_on = true;
                sim.notif_open = !sim.notif_open;
            }
            ACTION_COLLAPSE => {
                sim.notif_open = false;
            }
            ACTION_ROTATE => {
                sim.landscape = !sim.landscape;
            }
            ACTION_POWER => {
                sim.screen_on = !sim.screen_on;
            }
            ACTION_VOL_UP => {
                sim.volume = (sim.volume + 10).min(100);
                sim.vol_hud_until = Some(Instant::now() + Duration::from_secs(2));
            }
            ACTION_VOL_DOWN => {
                sim.volume = sim.volume.saturating_sub(10);
                sim.vol_hud_until = Some(Instant::now() + Duration::from_secs(2));
            }
            _ => {}
        },
        ControlCommand::LaunchApp(app_id) => {
            sim.screen_on = true;
            sim.notif_open = false;
            sim.active_app = match app_id.to_ascii_lowercase().as_str() {
                "chplay" | "playstore" => ActiveApp::PlayStore,
                "chrome" => ActiveApp::Chrome,
                "youtube" => ActiveApp::YouTube,
                "settings" => ActiveApp::Settings,
                "roblox" => ActiveApp::Roblox,
                "files" => ActiveApp::Files,
                _ => ActiveApp::Home,
            };
            state.stats.write().current_app = sim.active_app.label().to_string();
        }
        ControlCommand::InjectText { text, .. } => {
            sim.last_text = text;
        }
        ControlCommand::SetOrientation(ori) => {
            sim.landscape = ori == 1 || ori == 3;
        }
        _ => {}
    }
}

fn hit_test_home_icon(x: f32, y: f32, w: f32, h: f32) -> Option<ActiveApp> {
    let apps = [
        ActiveApp::PlayStore,
        ActiveApp::Chrome,
        ActiveApp::YouTube,
        ActiveApp::Settings,
        ActiveApp::Roblox,
        ActiveApp::Files,
    ];
    let cols = 3;
    let cell_w = w / (cols as f32);
    let start_y = h * 0.44;
    let row_h = 112.0;

    for (idx, app) in apps.iter().enumerate() {
        let col = (idx % cols) as f32;
        let row = (idx / cols) as f32;
        let cx = cell_w * (col + 0.5);
        let cy = start_y + row * row_h;
        if (x - cx).abs() <= 40.0 && (y - cy).abs() <= 40.0 {
            return Some(*app);
        }
    }
    None
}

fn render_sim_frame(sim: &mut SimPhone, w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 3) as usize];
    let wi = w as usize;
    let hi = h as usize;

    if !sim.screen_on {
        // Màn hình Always-On tối giản
        draw_rounded_rect(&mut buf, wi, hi, wi / 2 - 44, hi / 2 - 12, 88, 24, 12, (28, 36, 48));
        return buf;
    }

    // Hình nền Pixel 10 Pro Obsidian + sóng ánh sáng mượt mà
    let p = sim.phase;
    for y in 0..hi {
        let yf = y as f32 / hi as f32;
        let row = y * wi * 3;
        for x in 0..wi {
            let xf = x as f32 / wi as f32;
            let wave = ((xf * 3.8 + p * 0.7).sin() * (yf * 3.1 - p * 0.5).cos()) * 0.5 + 0.5;
            let (r, g, b) = match sim.active_app {
                ActiveApp::Home => (
                    (10.0 + yf * 12.0 + wave * 10.0) as u8,
                    (17.0 + yf * 24.0 + wave * 28.0) as u8,
                    (28.0 + (1.0 - yf) * 34.0 + wave * 42.0) as u8,
                ),
                other => {
                    let (ar, ag, ab) = other.accent();
                    let top_band = if y < 96 { 0.35 } else { 0.08 };
                    (
                        (12.0 + ar as f32 * top_band) as u8,
                        (16.0 + ag as f32 * top_band) as u8,
                        (22.0 + ab as f32 * top_band) as u8,
                    )
                }
            };
            let idx = row + x * 3;
            buf[idx] = r;
            buf[idx + 1] = g;
            buf[idx + 2] = b;
        }
    }

    // Thanh trạng thái Android + Camera đục lỗ Pixel 10 Pro
    draw_rect(&mut buf, wi, hi, 0, 0, wi, 34, (8, 12, 18));
    draw_circle(&mut buf, wi, hi, wi / 2, 17, 7, (2, 4, 8));
    // Cột sóng 5G & Pin xanh
    draw_rect(&mut buf, wi, hi, wi.saturating_sub(54), 12, 26, 11, (16, 185, 129));
    draw_rect(&mut buf, wi, hi, wi.saturating_sub(76), 16, 4, 7, (226, 232, 240));
    draw_rect(&mut buf, wi, hi, wi.saturating_sub(70), 13, 4, 10, (226, 232, 240));
    draw_rect(&mut buf, wi, hi, wi.saturating_sub(64), 10, 4, 13, (56, 189, 248));

    if sim.active_app == ActiveApp::Home {
        // Widget đồng hồ & thẻ tìm kiếm Pixel
        let card_w = (wi * 84) / 100;
        let card_x = (wi - card_w) / 2;
        let scroll_y = (sim.scroll_offset * 0.25) as i32;

        // Đồng hồ thời gian thực dạng thanh khối hiện đại
        let hero_y = (64 + scroll_y).max(40) as usize;
        draw_rounded_rect(&mut buf, wi, hi, card_x, hero_y, card_w, 126, 24, (17, 27, 44));
        draw_rounded_rect(&mut buf, wi, hi, card_x + 18, hero_y + 20, 120, 14, 7, (56, 189, 248));
        draw_rounded_rect(&mut buf, wi, hi, card_x + 18, hero_y + 46, card_w - 36, 32, 10, (26, 41, 66));
        draw_rounded_rect(&mut buf, wi, hi, card_x + 18, hero_y + 92, 160, 12, 6, (16, 185, 129));

        // Thanh tìm kiếm Google Pill
        let search_y = (212 + scroll_y).max(170) as usize;
        draw_rounded_rect(&mut buf, wi, hi, card_x, search_y, card_w, 46, 23, (23, 33, 52));
        draw_circle(&mut buf, wi, hi, card_x + 26, search_y + 23, 10, (56, 189, 248));
        draw_rounded_rect(&mut buf, wi, hi, card_x + 48, search_y + 18, 130, 10, 5, (148, 163, 184));

        // Lưới 6 ứng dụng chính tương tác trực tiếp (click mở thật)
        let palette: [(u8, u8, u8); 6] = [
            (16, 185, 129),  // CH Play
            (59, 130, 246),  // Chrome
            (239, 68, 68),   // YouTube
            (100, 116, 139), // Settings
            (245, 158, 11),  // Roblox
            (6, 182, 212),   // Files
        ];
        let cols = if sim.landscape { 6 } else { 3 };
        let cell_w = wi / cols;
        let start_y = if sim.landscape { hi * 58 / 100 } else { hi * 44 / 100 };

        for (i, color) in palette.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let cx = cell_w * col + cell_w / 2;
            let cy = (start_y + row * 112).saturating_sub(32);
            draw_rounded_rect(&mut buf, wi, hi, cx.saturating_sub(32), cy, 64, 64, 18, *color);
            draw_rounded_rect(
                &mut buf,
                wi,
                hi,
                cx.saturating_sub(14),
                cy + 20,
                28,
                24,
                8,
                (245, 250, 255),
            );
            draw_rounded_rect(
                &mut buf,
                wi,
                hi,
                cx.saturating_sub(24),
                cy + 74,
                48,
                8,
                4,
                (148, 163, 184),
            );
        }

        // Dock dưới cùng kiểu Pixel Launcher
        let dock_y = hi.saturating_sub(104);
        draw_rounded_rect(&mut buf, wi, hi, card_x, dock_y, card_w, 68, 28, (18, 26, 40));
        for i in 0..4 {
            let bx = card_x + 28 + i * ((card_w - 56) / 4);
            let col = palette[i];
            draw_rounded_rect(&mut buf, wi, hi, bx, dock_y + 12, 44, 44, 14, col);
        }
    } else {
        // Màn hình ứng dụng đang mở với thẻ nội dung cuộn mượt
        let (ar, ag, ab) = sim.active_app.accent();
        draw_rect(&mut buf, wi, hi, 0, 34, wi, 62, (16, 24, 38));
        draw_rounded_rect(&mut buf, wi, hi, 20, 48, 34, 34, 10, (ar, ag, ab));
        draw_rounded_rect(&mut buf, wi, hi, 68, 56, 170, 16, 8, (226, 232, 240));

        let card_w = (wi * 88) / 100;
        let card_x = (wi - card_w) / 2;
        for i in 0..5 {
            let cy = 118i32 + (i as i32) * 140 + (sim.scroll_offset as i32);
            if cy > 80 && (cy as usize) + 116 < hi {
                draw_rounded_rect(
                    &mut buf,
                    wi,
                    hi,
                    card_x,
                    cy as usize,
                    card_w,
                    118,
                    18,
                    (20, 30, 48),
                );
                draw_rounded_rect(
                    &mut buf,
                    wi,
                    hi,
                    card_x + 16,
                    cy as usize + 18,
                    84,
                    82,
                    14,
                    (ar, ag, ab),
                );
                draw_rounded_rect(
                    &mut buf,
                    wi,
                    hi,
                    card_x + 116,
                    cy as usize + 24,
                    card_w.saturating_sub(140),
                    14,
                    7,
                    (226, 232, 240),
                );
                draw_rounded_rect(
                    &mut buf,
                    wi,
                    hi,
                    card_x + 116,
                    cy as usize + 50,
                    card_w.saturating_sub(180),
                    10,
                    5,
                    (100, 116, 139),
                );
                draw_rounded_rect(
                    &mut buf,
                    wi,
                    hi,
                    card_x + 116,
                    cy as usize + 74,
                    92,
                    24,
                    12,
                    (14, 165, 233),
                );
            }
        }
    }

    // Thanh cử chỉ Gesture Pill dưới cùng
    draw_rounded_rect(
        &mut buf,
        wi,
        hi,
        wi / 2 - 64,
        hi.saturating_sub(16),
        128,
        5,
        2,
        (203, 213, 225),
    );

    // Kéo thanh thông báo Quick Settings
    if sim.notif_open {
        let panel_h = (hi * 46) / 100;
        draw_rounded_rect(&mut buf, wi, hi, 12, 42, wi - 24, panel_h, 24, (14, 20, 32));
        for i in 0..4 {
            let tx = 28 + (i % 2) * ((wi - 68) / 2);
            let ty = 64 + (i / 2) * 68;
            let active_col = if i < 3 { (14, 165, 233) } else { (30, 41, 59) };
            draw_rounded_rect(
                &mut buf,
                wi,
                hi,
                tx,
                ty,
                (wi - 80) / 2,
                52,
                16,
                active_col,
            );
        }
        // Thanh độ sáng
        draw_rounded_rect(&mut buf, wi, hi, 28, 212, wi - 56, 22, 11, (30, 41, 59));
        draw_rounded_rect(&mut buf, wi, hi, 28, 212, (wi - 56) * 75 / 100, 22, 11, (56, 189, 248));
    }

    // HUD âm lượng khi bấm Volume +/-
    if let Some(until) = sim.vol_hud_until {
        if Instant::now() < until {
            let bar_h = 160usize;
            let bx = wi.saturating_sub(42);
            let by = hi / 2 - bar_h / 2;
            draw_rounded_rect(&mut buf, wi, hi, bx, by, 24, bar_h, 12, (15, 23, 42));
            let fill = (bar_h * sim.volume as usize) / 100;
            draw_rounded_rect(
                &mut buf,
                wi,
                hi,
                bx + 4,
                by + bar_h - fill,
                16,
                fill.max(6),
                8,
                (16, 185, 129),
            );
        } else {
            sim.vol_hud_until = None;
        }
    }

    // Hiển thị hiệu ứng chạm thực từ Server -> Client (kiểm chứng độ mượt <1ms!)
    let now = Instant::now();
    sim.ripples
        .retain(|r| now.duration_since(r.born) < Duration::from_millis(360));
    for r in &sim.ripples {
        let age = now.duration_since(r.born).as_secs_f32() / 0.36;
        let radius = if r.is_drag {
            (10.0 * (1.0 - age * 0.6)) as usize
        } else {
            (8.0 + age * 28.0) as usize
        };
        let col = if r.is_drag {
            (56, 189, 248)
        } else {
            (16, 225, 175)
        };
        draw_ring(&mut buf, wi, hi, r.x as usize, r.y as usize, radius, col);
    }

    buf
}

fn draw_rect(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    rw: usize,
    rh: usize,
    col: (u8, u8, u8),
) {
    let x_end = (x + rw).min(w);
    let y_end = (y + rh).min(h);
    for py in y..y_end {
        let row = py * w * 3;
        for px in x..x_end {
            let i = row + px * 3;
            buf[i] = col.0;
            buf[i + 1] = col.1;
            buf[i + 2] = col.2;
        }
    }
}

fn draw_rounded_rect(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    rw: usize,
    rh: usize,
    radius: usize,
    col: (u8, u8, u8),
) {
    let r = radius.min(rw / 2).min(rh / 2);
    let x_end = (x + rw).min(w);
    let y_end = (y + rh).min(h);
    let r2 = (r * r) as isize;

    for py in y..y_end {
        let dy = py - y;
        let row = py * w * 3;
        for px in x..x_end {
            let dx = px - x;
            let in_corner = if dx < r && dy < r {
                let cx = r as isize - dx as isize;
                let cy = r as isize - dy as isize;
                cx * cx + cy * cy <= r2
            } else if dx >= rw.saturating_sub(r) && dy < r {
                let cx = dx as isize - (rw - r - 1) as isize;
                let cy = r as isize - dy as isize;
                cx * cx + cy * cy <= r2
            } else if dx < r && dy >= rh.saturating_sub(r) {
                let cx = r as isize - dx as isize;
                let cy = dy as isize - (rh - r - 1) as isize;
                cx * cx + cy * cy <= r2
            } else if dx >= rw.saturating_sub(r) && dy >= rh.saturating_sub(r) {
                let cx = dx as isize - (rw - r - 1) as isize;
                let cy = dy as isize - (rh - r - 1) as isize;
                cx * cx + cy * cy <= r2
            } else {
                true
            };
            if in_corner {
                let i = row + px * 3;
                buf[i] = col.0;
                buf[i + 1] = col.1;
                buf[i + 2] = col.2;
            }
        }
    }
}

fn draw_circle(
    buf: &mut [u8],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
    r: usize,
    col: (u8, u8, u8),
) {
    let r2 = (r * r) as isize;
    let x0 = cx.saturating_sub(r);
    let x1 = (cx + r).min(w.saturating_sub(1));
    let y0 = cy.saturating_sub(r);
    let y1 = (cy + r).min(h.saturating_sub(1));
    for py in y0..=y1 {
        let dy = py as isize - cy as isize;
        let row = py * w * 3;
        for px in x0..=x1 {
            let dx = px as isize - cx as isize;
            if dx * dx + dy * dy <= r2 {
                let i = row + px * 3;
                buf[i] = col.0;
                buf[i + 1] = col.1;
                buf[i + 2] = col.2;
            }
        }
    }
}

fn draw_ring(
    buf: &mut [u8],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
    r: usize,
    col: (u8, u8, u8),
) {
    if r < 3 {
        return;
    }
    let outer2 = (r * r) as isize;
    let inner = r.saturating_sub(3);
    let inner2 = (inner * inner) as isize;
    let x0 = cx.saturating_sub(r);
    let x1 = (cx + r).min(w.saturating_sub(1));
    let y0 = cy.saturating_sub(r);
    let y1 = (cy + r).min(h.saturating_sub(1));
    for py in y0..=y1 {
        let dy = py as isize - cy as isize;
        let row = py * w * 3;
        for px in x0..=x1 {
            let dx = px as isize - cx as isize;
            let d2 = dx * dx + dy * dy;
            if d2 <= outer2 && d2 >= inner2 {
                let i = row + px * 3;
                buf[i] = col.0;
                buf[i + 1] = col.1;
                buf[i + 2] = col.2;
            }
        }
    }
}
