# 📱 UGPixel Cloud Phone — Debian 12 + Rust Engine + Backup + iOS IPA

> Hệ thống **Cloud Android Phone** chạy trên **Debian 12 (Bookworm)**, backend viết hoàn toàn bằng **Rust (Tokio + Axum)** tối ưu độ trễ siêu thấp cho **IP Việt Nam**, giao diện Web phong cách **UGPhone**, tích hợp **Sao lưu & Khôi phục dữ liệu tự động** và ứng dụng **iOS `.ipa` (`UGPixelCloud.ipa`)**.

---

## ⚡ Tính Năng Chính

### 1. Hệ Điều Hành Debian 12 (Bookworm) & Rust Ultra-Low-Latency
- Chạy gốc trong container **Debian 12 (`rust:1-bookworm` / `debian:bookworm-slim`)** trên GitHub Actions (có KVM `/dev/kvm`) lẫn VPS Debian 12/13 Việt Nam / Singapore.
- **WebSocket nhị phân hợp nhất (`/ws/stream`) + `TCP_NODELAY` + Linux BBR:**
  - Gói chạm cảm ứng chỉ **9 byte**, bơm thẳng Android `InputManager` (<1ms) qua **Scrcpy v3.1**.
  - Truyền hình ảnh **H.264 60 FPS -> WebCodecs GPU 0-Buffer**, tự động fallback **Rust SIMD TurboJPEG** (Raw RGBA không nén PNG).
  - Ưu tiên **Cloudflare Tunnel QUIC (UDP/HTTP3)** giảm lag và chống nghẽn TCP trên tuyến cáp biển Việt Nam.
  - 4 chế độ chất lượng đổi động: `Siêu Mượt (VN Tối Ưu)`, `HD 720p`, `FHD 1080p`, `Tiết Kiệm 4G`.

### 2. Giao Diện Web Phong Cách UGPhone
- Top HUD đo **Ping RTT**, **FPS**, **Băng thông**, phát hiện **Cloudflare POP (`SGN`/`HAN`/`HKG`/`SIN`)**.
- Thanh bên trái quản lý máy Cloud 24/7, biểu đồ **Ping Sparkline**, Cửa hàng mở nhanh (CH Play, Chrome, YouTube, Roblox, Cài đặt, Tệp).
- Thanh công cụ dọc kiểu UGPhone bên phải: Xoay Dọc/Ngang, Âm lượng, Nhập tiếng Việt có dấu Unicode, Trung tâm APK (kéo thả / URL), **Auto-Click AFK**, **Sao lưu & Khôi phục**, Chụp PNG HD, ADB Shell Console, Fix Lag (IDR), Nút nguồn, và Bóng nổi nam châm toàn màn hình.

### 3. Sao Lưu & Khôi Phục Dữ Liệu Cloud Phone
- **Tự động xuyên phiên trên GitHub Actions:**
  - Tự động sao lưu toàn bộ **APK người dùng đã cài + bộ nhớ `/sdcard` + thiết lập** mỗi **45 phút** và **trước khi tắt máy** (`if: always()`).
  - Tự động đẩy lên GitHub Release tag `backup-latest` và Actions Artifact (giữ 30 ngày) — lần mở máy tiếp theo sẽ tự động tải về & khôi phục lại ứng dụng, dữ liệu!
- **Quản lý trực tiếp trên Web UI (`Sao lưu`):**
  - Bấm 1 chạm để tạo bản sao lưu mới có ghi chú, **Tải về máy (`.tar.gz`)**, **Tải lên từ máy để khôi phục**, hoặc xóa bản cũ.

### 4. Ứng Dụng iOS `.ipa` (`UGPixelCloud.ipa`)
- Mã nguồn SwiftUI + WKWebView gốc cho **iOS 15+ (ARM64)** tại thư mục `ios/`.
- **1-chạm tự động lấy link Cloud Phone mới nhất** trực tiếp từ nhánh `live` của repo (không cần copy-paste link mỗi lần bật máy!), hỗ trợ nhập IP VPS Việt Nam, lưu lịch sử máy chủ, tràn viền toàn màn hình không tắt màn hình khi treo AFK.
- Tự động biên dịch trên GitHub Actions `macos-latest` ([`.github/workflows/build-ios-ipa.yml`](.github/workflows/build-ios-ipa.yml)) và phát hành tại **Releases -> `ios-ipa-latest` -> `UGPixelCloud.ipa`** (cài qua **TrollStore, AltStore, Sideloadly, ESign, Scarlet**).

---

## 🚀 Hướng Dẫn Khởi Chạy

### 1. Chạy Cloud Phone trên GitHub Actions (Debian 12 + KVM)
1. Vào tab **Actions** -> chọn **UGPixel Cloud Phone (Debian 12 + Rust)** -> bấm **Run workflow**.
2. Chọn phiên bản Android (`34`/`33`/`31`), bật/tắt **Tự động khôi phục dữ liệu sao lưu**, và bấm chạy.
3. Mở link `https://xxxx.trycloudflare.com` trên trình duyệt hoặc bấm **Mở Cloud Phone Mới Nhất** trong app iOS `UGPixelCloud.ipa`.

### 2. Triển Khai Trên VPS Debian 12 / 13 Việt Nam (Ping 12–28ms)
```bash
# Cách A: Chạy trực tiếp trên Debian 12/13
chmod +x scripts/run-vps-vn.sh
./scripts/run-vps-vn.sh

# Cách B: Chạy bằng Docker Compose (Debian 12 Slim + persistent ./backups)
docker compose up -d --build
# Hoặc kèm sẵn Android 14 Redroid:
docker compose --profile android up -d --build
```

### 3. Tải & Cài Đặt File `.ipa` Trên iPhone / iPad
1. Tải `UGPixelCloud.ipa` từ mục **Releases (`ios-ipa-latest`)** trên GitHub (hoặc chạy workflow **Build iOS Cloud Phone IPA** trong tab **Actions**).
2. Cài đặt bằng **TrollStore**, **AltStore**, **Sideloadly**, hoặc **ESign**.
3. Mở app -> bấm **Mở Cloud Phone Mới Nhất (GitHub Live)** hoặc nhập IP VPS Debian của bạn.
