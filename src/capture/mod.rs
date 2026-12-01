pub mod raw_adb;
pub mod simulator;

use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::time::sleep;
use tracing::{info, warn};

use crate::adb::AdbClient;
use crate::config::QualityPreset;
use crate::scrcpy::run_scrcpy_session;
use crate::state::{AppState, ControlCommand};

/// Bộ điều phối đa tầng tự động chọn engine nhanh nhất:
/// - Tier 1: Scrcpy v3.1 H.264 60FPS + Native InputManager Socket (<1ms touch)
/// - Tier 2: Raw RGBA ADB Framebuffer + Rust SIMD JPEG (0-PNG overhead)
/// - Tier 3: Virtual Pixel 10 Pro 60FPS Simulator (tự động chuyển sang Android thật ngay khi ADB xuất hiện)
pub async fn run_capture_orchestrator(
    state: Arc<AppState>,
    adb: AdbClient,
    mut control_rx: mpsc::Receiver<ControlCommand>,
    mut quality_rx: watch::Receiver<QualityPreset>,
) {
    // Luồng ngầm cập nhật thông số pin / app đang mở trên thiết bị mỗi 8 giây
    let tele_state = state.clone();
    let tele_adb = adb.clone();
    tokio::spawn(async move {
        loop {
            if tele_adb.is_device_ready().await {
                if let Some((model, ver, bat, app)) = tele_adb.fetch_device_telemetry().await {
                    let mut st = tele_state.stats.write();
                    if !model.is_empty() && !model.contains("sdk_gphone") {
                        st.model = model;
                    }
                    if !ver.is_empty() {
                        st.android_version = ver;
                    }
                    st.battery = bat;
                    if !app.is_empty() {
                        st.current_app = app;
                    }
                }
            }
            sleep(Duration::from_secs(8)).await;
        }
    });

    let mut scrcpy_failures: u32 = 0;

    loop {
        if adb.is_device_ready().await {
            let has_scrcpy_jar = state.config.scrcpy_server_path.exists();
            if has_scrcpy_jar && scrcpy_failures < 3 {
                info!("Phát hiện thiết bị Android qua ADB -> khởi chạy Tier 1 (Scrcpy H.264 60FPS)");
                match run_scrcpy_session(state.clone(), adb.clone(), &mut control_rx, &mut quality_rx)
                    .await
                {
                    Ok(()) => {
                        // Khởi động lại sạch (ví dụ do người dùng đổi cấu hình chất lượng)
                        scrcpy_failures = 0;
                        sleep(Duration::from_millis(120)).await;
                        continue;
                    }
                    Err(e) => {
                        scrcpy_failures += 1;
                        warn!(
                            "Phiên Scrcpy H.264 dừng ({}/3): {}. Thử khôi phục...",
                            scrcpy_failures, e
                        );
                        sleep(Duration::from_millis(400)).await;
                        continue;
                    }
                }
            }

            // Tier 2 Fallback: Raw Framebuffer + Rust TurboJPEG
            raw_adb::run_raw_adb_session(
                state.clone(),
                adb.clone(),
                &mut control_rx,
                &mut quality_rx,
            )
            .await;
            scrcpy_failures = 0;
            sleep(Duration::from_millis(500)).await;
        } else if state.config.enable_demo_fallback {
            scrcpy_failures = 0;
            simulator::run_virtual_demo_until_adb(
                state.clone(),
                adb.clone(),
                &mut control_rx,
                &mut quality_rx,
            )
            .await;
        } else {
            warn!("Đang chờ thiết bị Android ADB sẵn sàng...");
            sleep(Duration::from_secs(2)).await;
        }
    }
}
