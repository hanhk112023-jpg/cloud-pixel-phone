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
            Self::VnTurbo => "Siêu Mượt (VN Tối Ưu)",
            Self::Balanced => "HD 720p (Cân Bằng)",
            Self::Ultra => "FHD (Siêu Nét)",
            Self::Saver => "Tiết Kiệm (4G / Cao Điểm)",
        }
    }

    /// Chiều dài cạnh lớn nhất cho scrcpy-server (khớp 1:1 độ phân giải 540x1200 siêu mượt)
    pub fn scrcpy_max_size(&self) -> u32 {
        match self {
            Self::VnTurbo => 1280,  // 540x1200 / 576x1280 native 1:1 cực nhẹ CPU & siêu mượt 60 FPS
            Self::Balanced => 1600, // 720x1600 sắc nét
            Self::Ultra => 1920,    // FHD sắc nét cao
            Self::Saver => 960,     // 432x960 siêu nhẹ cho 4G yếu
        }
    }

    /// Bitrate mục tiêu (bps) cho H.264 MediaCodec (giảm nghẽn hàng đợi mạng & độ trễ khung hình)
    pub fn video_bit_rate(&self) -> u32 {
        match self {
            Self::VnTurbo => 1_800_000,  // 1.8 Mbps siêu mượt 60 FPS, không tụt ping
            Self::Balanced => 3_000_000, // 3.0 Mbps HD rõ nét
            Self::Ultra => 5_000_000,    // 5.0 Mbps siêu nét
            Self::Saver => 900_000,      // 900 Kbps tiết kiệm 4G
        }
    }

    /// FPS tối đa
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
