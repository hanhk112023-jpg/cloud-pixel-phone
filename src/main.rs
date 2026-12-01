mod adb;
mod api;
mod backup;
mod capture;
mod config;
mod protocol;
mod proxy;
mod scrcpy;
mod state;
mod ws;

use anyhow::Result;
use clap::Parser;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::adb::AdbClient;
use crate::api::build_router;
use crate::capture::run_capture_orchestrator;
use crate::config::ServerConfig;
use crate::state::AppState;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("cloud_pixel_phone=info,tower_http=warn")),
        )
        .with_target(false)
        .compact()
        .init();

    let config = ServerConfig::parse();
    let bind_addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;

    // Kênh điều khiển dung lượng 256 với độ ưu tiên cao cho touch/key thời gian thực
    let (control_tx, control_rx) = mpsc::channel(256);
    let state = AppState::new(config.clone(), control_tx);
    let quality_rx = state.quality_tx.subscribe();

    let adb = AdbClient::new(config.adb_bin.clone(), config.adb_serial.clone());

    // Khởi chạy Multi-Tier Capture & Control Orchestrator (Tier 1 Scrcpy H.264 -> Tier 2 Raw ADB -> Tier 3 Demo)
    let orch_state = state.clone();
    tokio::spawn(async move {
        run_capture_orchestrator(orch_state, adb, control_rx, quality_rx).await;
    });

    let app = build_router(state);
    let listener = TcpListener::bind(bind_addr).await?;

    info!("====================================================================");
    info!("🚀 Cloud Pixel Phone Rust Engine v{}", env!("CARGO_PKG_VERSION"));
    info!("🌐 Web UI (UGPhone Style): http://{}", bind_addr);
    info!("⚡ Binary WebSocket Stream: ws://{}/ws/stream (TCP_NODELAY)", bind_addr);
    info!("🇻🇳 Chế độ mặc định: Siêu Mượt (VN Tối Ưu) · H.264 WebCodecs / TurboJPEG");
    info!("====================================================================");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    info!("Đang tắt Cloud Pixel Phone Rust Engine an toàn...");
}
