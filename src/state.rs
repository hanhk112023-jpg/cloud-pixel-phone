use bytes::Bytes;
use parking_lot::RwLock;
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{broadcast, mpsc, watch};

use crate::config::{QualityPreset, ServerConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamMode {
    ScrcpyH264,
    RawAdbJpeg,
    VirtualDemo,
}

impl StreamMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ScrcpyH264 => "scrcpy_h264",
            Self::RawAdbJpeg => "raw_adb_jpeg",
            Self::VirtualDemo => "virtual_demo",
        }
    }

    pub fn codec_label(&self) -> &'static str {
        match self {
            Self::ScrcpyH264 => "H.264 WebCodecs (0-Buffer)",
            Self::RawAdbJpeg => "Rust TurboJPEG (Raw FB)",
            Self::VirtualDemo => "Virtual Pixel 10 Pro (60 FPS)",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct H264ConfigPacket {
    pub width: u16,
    pub height: u16,
    pub wire_bytes: Bytes,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct H264FramePacket {
    pub is_keyframe: bool,
    pub pts_us: u64,
    pub wire_bytes: Bytes,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct JpegFramePacket {
    pub width: u16,
    pub height: u16,
    pub seq: u32,
    pub jpeg_raw: Bytes,
    pub wire_bytes: Bytes,
}

#[derive(Debug, Clone)]
pub struct RawRgbaFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Bytes,
}

/// Lệnh điều khiển chuẩn hóa đẩy xuống thiết bị (Scrcpy / ADB / Simulator)
#[derive(Debug, Clone)]
pub enum ControlCommand {
    Touch {
        action: u8,
        pointer_id: u8,
        x_norm: u16,
        y_norm: u16,
        pressure: u16,
    },
    Key {
        action: u8,
        keycode: i32,
        meta: u8,
    },
    Scroll {
        x_norm: u16,
        y_norm: u16,
        h_scroll: f32,
        v_scroll: f32,
    },
    QuickAction(u8),
    InjectText {
        paste: bool,
        text: String,
    },
    LaunchApp(String),
    SetOrientation(u8),
    RequestKeyframe,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineStats {
    pub fps: f32,
    pub bitrate_kbps: u32,
    pub encode_ms: f32,
    pub total_frames: u64,
    pub dropped_frames: u64,
    pub battery: u8,
    pub android_version: String,
    pub model: String,
    pub current_app: String,
    pub ram_info: String,
}

impl Default for EngineStats {
    fn default() -> Self {
        Self {
            fps: 60.0,
            bitrate_kbps: 0,
            encode_ms: 1.2,
            total_frames: 0,
            dropped_frames: 0,
            battery: 100,
            android_version: "10.0".to_string(),
            model: "Redmi K30 Pro · Android 10".to_string(),
            current_app: "AOSP Launcher".to_string(),
            ram_info: "AOSP 10 · Native".to_string(),
        }
    }
}

pub struct AppState {
    pub config: ServerConfig,
    pub started_at: Instant,

    // Stream mode & video geometry
    pub stream_mode: RwLock<StreamMode>,
    pub device_size: RwLock<(u32, u32)>,

    // Tier 1: H.264 zero-copy broadcast + cached SPS/PPS & latest IDR keyframe
    pub h264_tx: broadcast::Sender<H264FramePacket>,
    pub h264_config: RwLock<Option<H264ConfigPacket>>,
    pub h264_last_keyframe: RwLock<Option<H264FramePacket>>,

    // Tier 2/3: Always-latest JPEG frame channel (zero backlog for VN connections!)
    pub jpeg_tx: watch::Sender<Option<JpegFramePacket>>,

    // Lossless RGBA snapshot for HD PNG download
    pub latest_rgba: RwLock<Option<RawRgbaFrame>>,

    // High-priority control command channel
    pub control_tx: mpsc::Sender<ControlCommand>,

    // Dynamic quality switcher
    pub quality_tx: watch::Sender<QualityPreset>,

    // Clipboard broadcast (Device -> All Web clients)
    pub clipboard_tx: broadcast::Sender<String>,

    // Metrics & active WebSocket connections
    pub active_clients: AtomicUsize,
    pub stats: RwLock<EngineStats>,

    // Xray-core VMess Proxy Manager (đổi IP VN / Sing trực tiếp)
    pub xray: Arc<crate::proxy::XrayManager>,
}

impl AppState {
    pub fn new(
        config: ServerConfig,
        control_tx: mpsc::Sender<ControlCommand>,
    ) -> Arc<Self> {
        let (h264_tx, _) = broadcast::channel(256);
        let (jpeg_tx, _) = watch::channel(None);
        let (quality_tx, _) = watch::channel(QualityPreset::VnTurbo);
        let (clipboard_tx, _) = broadcast::channel(16);

        let mut stats = EngineStats::default();
        stats.model = config.device_label.clone();

        Arc::new(Self {
            config,
            started_at: Instant::now(),
            stream_mode: RwLock::new(StreamMode::VirtualDemo),
            device_size: RwLock::new((1080, 2400)),
            h264_tx,
            h264_config: RwLock::new(None),
            h264_last_keyframe: RwLock::new(None),
            jpeg_tx,
            latest_rgba: RwLock::new(None),
            control_tx,
            quality_tx,
            clipboard_tx,
            active_clients: AtomicUsize::new(0),
            stats: RwLock::new(stats),
            xray: crate::proxy::XrayManager::new(),
        })
    }

    pub fn current_preset(&self) -> QualityPreset {
        *self.quality_tx.borrow()
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    pub fn client_count(&self) -> usize {
        self.active_clients.load(Ordering::Relaxed)
    }

    pub fn map_norm_to_device(&self, x_norm: u16, y_norm: u16) -> (i32, i32, u16, u16) {
        let (w, h) = *self.device_size.read();
        let w = w.max(1);
        let h = h.max(1);
        let x = ((x_norm as u64 * (w as u64 - 1)) / 65535) as i32;
        let y = ((y_norm as u64 * (h as u64 - 1)) / 65535) as i32;
        (x, y, w as u16, h as u16)
    }
}
