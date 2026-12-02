use clap::Parser;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Cấu hình máy chủ Cloud Pixel Phone bằng Rust
#[derive(Parser, Debug, Clone)]
#[command(
    name = "cloud-pixel-phone",
    version,
    about = "Ultra-low-latency Rust Cloud Phone Engine optimized for Vietnam IPs"
)]
pub struct ServerConfig {
    /// Địa chỉ lắng nghe (mặc định 0.0.0.0)
    #[arg(long, env = "HOST", default_value = "0.0.0.0")]
    pub host: String,

    /// Cổng HTTP + WebSocket hợp nhất (không cần Nginx trung gian)
    #[arg(short, long, env = "PORT", default_value_t = 8080)]
    pub port: u16,

    /// Đường dẫn tới binary adb
    #[arg(long, env = "ADB_BIN", default_value = "adb")]
    pub adb_bin: String,

    /// Serial thiết bị ADB cụ thể (để trống = tự nhận thiết bị đầu tiên)
    #[arg(long, env = "ADB_SERIAL")]
    pub adb_serial: Option<String>,

    /// Đường dẫn tới scrcpy-server.jar (scrcpy v3.1)
    #[arg(
        long,
        env = "SCRCPY_SERVER_PATH",
        default_value = "/usr/local/share/scrcpy/scrcpy-server-v3.1"
    )]
    pub scrcpy_server_path: PathBuf,

    /// Phiên bản giao thức scrcpy-server
    #[arg(long, env = "SCRCPY_VERSION", default_value = "3.1")]
    pub scrcpy_version: String,

    /// Cổng TCP local cho adb forward scrcpy
    #[arg(long, env = "SCRCPY_PORT", default_value_t = 27183)]
    pub scrcpy_port: u16,

    /// Thư mục chứa giao diện web (nếu tồn tại sẽ đọc trực tiếp, ngược lại dùng bản nhúng trong binary)
    #[arg(long, env = "WEB_DIR", default_value = "web")]
    pub web_dir: PathBuf,

    /// Bật chế độ giả lập Virtual Pixel 10 Pro nếu không tìm thấy thiết bị ADB
    #[arg(long, env = "ENABLE_DEMO_FALLBACK", default_value_t = true)]
    pub enable_demo_fallback: bool,

    /// Tên máy hiển thị trên giao diện UGPhone
    #[arg(long, env = "DEVICE_LABEL", default_value = "Redmi K30 Pro · Android 10")]
    pub device_label: String,

    /// Nhãn node máy chủ hiển thị cho người dùng VN
    #[arg(long, env = "SERVER_NODE", default_value = "Redroid AOSP 10 · Rust VN-Edge")]
    pub server_node: String,

    /// Thư mục lưu trữ các bản sao lưu dữ liệu Cloud Phone (.tar.gz)
    #[arg(long, env = "BACKUP_DIR", default_value = "backups")]
    pub backup_dir: PathBuf,
}

/// Các cấu hình chất lượng tối ưu riêng cho mạng Việt Nam (Viettel / VNPT / FPT)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    /// Tối ưu nhất cho IP Việt Nam: siêu mượt 60 FPS, độ trễ mã hóa H.264 tối thiểu
    VnTurbo = 0,
    /// Cân bằng HD 720p 60 FPS
    Balanced = 1,
    /// Độ nét cao FHD 60 FPS
    Ultra = 2,
    /// Tiết kiệm dữ liệu cho 4G/3G yếu hoặc giờ cao điểm đứt cáp
    Saver = 3,
}

impl QualityPreset {
    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::VnTurbo,
            1 => Self::Balanced,
            2 => Self::Ultra,
            3 => Self::Saver,
            _ => Self::VnTurbo,
        }
    }

    pub fn id(&self) -> u8 {
        *self as u8
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::VnTurbo => "Siêu Nét Mượt (60FPS · 6M)",
            Self::Balanced => "HD Cực Nét (60FPS · 8M)",
            Self::Ultra => "Tối Đa (60FPS · 10M)",
            Self::Saver => "Tiết Kiệm 4G (30FPS · 2.5M)",
        }
    }

    /// Chiều dài cạnh lớn nhất cho scrcpy-server (khớp 1:1 640x1408 hoặc 720x1600 sắc nét cho Retina iPhone)
    pub fn scrcpy_max_size(&self) -> u32 {
        match self {
            Self::VnTurbo => 1600,  // 640x1408 / 720x1600 native 1:1 sắc nét, mượt 60 FPS
            Self::Balanced => 1600, // 720x1600 cực nét 8 Mbps
            Self::Ultra => 1920,    // FHD tối đa 10 Mbps
            Self::Saver => 1280,    // 540x1200 nhẹ cho 4G yếu
        }
    }

    /// Bitrate mục tiêu (bps) cho H.264 MediaCodec Baseline (đủ cao để giữ QP thấp, chữ & video live sắc nét không nhoè)
    pub fn video_bit_rate(&self) -> u32 {
        match self {
            Self::VnTurbo => 6_000_000,  // 6.0 Mbps sắc nét cao, không vỡ khối
            Self::Balanced => 8_000_000, // 8.0 Mbps cực nét
            Self::Ultra => 10_000_000,   // 10.0 Mbps tối đa cho OMX.google.h264.encoder (giới hạn 12M)
            Self::Saver => 2_500_000,    // 2.5 Mbps @ 30 FPS tiết kiệm 4G vẫn rõ chữ
        }
    }

    /// FPS mục tiêu ổn định
    pub fn max_fps(&self) -> u32 {
        match self {
            Self::VnTurbo => 60,
            Self::Balanced => 60,
            Self::Ultra => 60,
            Self::Saver => 30,
        }
    }

    /// Tỉ lệ scale & chất lượng JPEG cho Tier 2 Raw ADB fallback
    pub fn jpeg_profile(&self) -> (u32, u8) {
        match self {
            Self::VnTurbo => (640, 76),
            Self::Balanced => (720, 82),
            Self::Ultra => (900, 88),
            Self::Saver => (480, 62),
        }
    }
}
