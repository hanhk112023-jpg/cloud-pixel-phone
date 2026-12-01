# 📱 UGPixel Cloud Phone — Hệ Thống Cloud Android Phone Bằng Rust (Tối Ưu IP Việt Nam)

> Hệ thống **Cloud Android Phone** viết hoàn toàn bằng **Rust (Tokio + Axum)** với kiến trúc truyền tải nhị phân siêu thấp độ trễ tối ưu riêng cho đường truyền **IP Việt Nam (Viettel, VNPT, FPT)**, điều khiển mượt mà dưới 1ms, kết hợp giao diện Web **phong cách UGPhone** hiện đại.

---

## ⚡ Kiến Trúc Tối Ưu Độ Trễ Siêu Thấp Cho IP Việt Nam

Phiên bản Rust thay thế hoàn toàn mô hình Python HTTP Polling cũ (vốn gây lag 500ms–2000ms khi truy cập từ Việt Nam):

1. **Kênh WebSocket Nhị Phân Hợp Nhất (`/ws/stream`) + `TCP_NODELAY`:**
   - Gộp toàn bộ luồng hình ảnh, cảm ứng, phím cứng, cuộn chuột, clipboard và đo Ping vào **1 kết nối ấm duy nhất** — không tốn TLS/HTTP handshake cho từng lần chạm.
   - Bỏ hẳn tầng trung gian Nginx khi chạy Tunnel để giảm thêm 1 hop mạng.
2. **Đa Tầng Truyền Hình Ảnh (Multi-Tier Capture Engine):**
   - **Tier 1 — Scrcpy v3.1 H.264 60 FPS -> WebCodecs GPU 0-Buffer:** Đọc thẳng gói H.264 từ `MediaCodec` qua TCP socket, giải mã bằng GPU trình duyệt với `optimizeForLatency: true` và **hàng đợi 0 khung**. Tự động giữ sẵn SPS/PPS + keyframe IDR và tự xả khung trễ khi mạng quốc tế VN biến động.
   - **Tier 2 — Raw RGBA Framebuffer + Rust SIMD TurboJPEG:** Fallback tự động khi thiết bị không hỗ trợ `scrcpy-server`. Đọc framebuffer thô (`adb exec-out screencap`, **không nén PNG** trên emulator), băm lọc khung hình tĩnh (0 byte khi đứng yên) và nén JPEG bằng `jpeg-encoder` SIMD trong ~4–8ms, đẩy qua kênh `watch` (luôn phát khung mới nhất, không bao giờ tồn đọng lag).
   - **Tier 3 — Virtual Pixel 10 Pro Simulator (60 FPS):** Tự chạy khi chưa kết nối ADB để test ngay giao diện và độ mượt điều khiển, tự động chuyển sang máy Android thật ngay khi phát hiện ADB.
3. **Điều Khiển Siêu Nhạy (<1ms Injection):**
   - Mỗi thao tác chạm/vuốt chỉ tốn **9 byte nhị phân** (tọa độ chuẩn hóa `0..65535`), truyền thẳng vào Android `InputManager` qua Scrcpy Control Socket thay vì khởi tạo tiến trình `adb shell input`.
   - **Gom điểm chạm phía trình duyệt (12ms coalescing)** giúp kéo/vuốt cực mượt mà không làm nghẽn băng thông upload từ Việt Nam.
   - Hỗ trợ **gõ tiếng Việt có dấu Unicode 100%** qua `SET_CLIPBOARD + paste`, cuộn chuột mượt (`INJECT_SCROLL_EVENT`), và phóng to/thu nhỏ đa điểm (`Ctrl + Kéo`).
4. **Tối Ưu Mạng Nhân Linux & Cloudflare QUIC:**
   - Kích hoạt Linux **TCP BBR**, `net.ipv4.tcp_notsent_lowat=16384` (chống bufferbloat).
   - Ưu tiên **Cloudflare Tunnel QUIC (UDP/HTTP3)** để loại bỏ lỗi nghẽn đầu hàng TCP (Head-of-Line Blocking) khi tuyến cáp quang biển VN rớt gói, tự động fallback HTTP/2 nếu bị chặn UDP.
   - **4 Chế Độ Chất Lượng Động** đổi ngay trên Web không cần tải lại trang:
     - `Siêu Mượt (VN Tối Ưu)` — 540p · 60 FPS · 1.4 Mbps
     - `HD 720p (Cân Bằng)` — 720p · 60 FPS · 2.8 Mbps
     - `FHD 1080p (Siêu Nét)` — 1080p · 60 FPS · 5.0 Mbps
     - `Tiết Kiệm (4G / Cao Điểm)` — 432p · 30 FPS · 650 Kbps

---

## 🎮 Giao Diện Web Phong Cách UGPhone

- **Thanh HUD Trực Tiếp:** Ping RTT (kèm vạch sóng màu), FPS thực, băng thông (Kbps/Mbps), codec giải mã, phát hiện Cloudflare Edge POP (`SGN`, `HAN`, `HKG`, `SIN`).
- **Thanh Bên Thiết Bị Cloud 24/7:** Thẻ máy ảo Pixel 10 Pro, bộ đếm uptime, biểu đồ **Ping Sparkline** + Jitter thời gian thực, Cửa hàng mở nhanh (CH Play, Chrome, YouTube, Roblox, Cài đặt, Tệp).
- **Thanh Công Cụ Dọc Kiểu UGPhone Bên Phải Màn Hình:**
  - Xoay màn hình Dọc/Ngang tự động, Tăng/Giảm âm lượng, Nút nguồn.
  - **Nhập văn bản tiếng Việt / Clipboard hai chiều.**
  - **Trung tâm APK:** Kéo thả `.apk` lên màn hình hoặc dán link URL cài trực tiếp.
  - **Auto-Click AFK (đặc trưng UGPhone):** Chọn điểm chạm ngay trên màn hình, đặt chu kỳ (ms) và bật/tắt tự động chạm treo game.
  - **Chụp màn hình PNG HD**, **ADB Shell Console**, nút **Fix Lag / Nạp lại IDR** 1 bấm.
- **Chế Độ Toàn Màn Hình & Bóng Nổi Nam Châm (Assistive Ball):** Tự hít cạnh trái/phải khi mở toàn màn hình hoặc dùng trên điện thoại.

---

## 🚀 Hướng Dẫn Khởi Chạy

### Cách 1: Chạy 1-Click trên GitHub Actions (Miễn phí)
1. Vào tab **Actions** trên GitHub -> chọn workflow **UGPixel Cloud Phone (Rust Engine)**.
2. Bấm **Run workflow**, chọn phiên bản Android (`34` / `33` / `31`) và thời lượng duy trì (tối đa 350 phút).
3. Đợi ~2–3 phút (những lần sau cực nhanh nhờ `Swatinem/rust-cache`), mở link `https://xxxx.trycloudflare.com` trong phần **Summary** hoặc Telegram.

### Cách 2: Chạy Trên VPS Việt Nam / Singapore (Ping chỉ 12–28ms!)
```bash
# Cấp quyền thực thi và khởi chạy (tự bật Linux BBR, tải scrcpy-server v3.1, build Rust release)
chmod +x scripts/run-vps-vn.sh
./scripts/run-vps-vn.sh
```
Truy cập `http://<IP-VPS>:8080` (hoặc cấu hình HTTPS với `scripts/nginx.conf`).

### Cách 3: Chạy Cục Bộ / Kiểm Thử Không Cần Emulator
```bash
cargo run --release
# Mở http://127.0.0.1:8080 (tự động chạy Virtual Pixel 10 Pro 60 FPS nếu chưa có ADB)
```

---

## 📂 Cấu Trúc Mã Nguồn

```text
cloud-pixel-phone/
├── Cargo.toml                     # Cấu hình Rust Release (LTO thin, opt-level=3)
├── src/
│   ├── main.rs                    # Khởi động Axum/Tokio server & Orchestrator
│   ├── config.rs                  # Cấu hình CLI/ENV & 4 chế độ chất lượng tối ưu IP VN
│   ├── protocol.rs                # Giao thức nhị phân siêu gọn (9-byte touch/ping)
│   ├── state.rs                   # Trạng thái zero-copy broadcast & watch frame buffer
│   ├── ws.rs                      # WebSocket nhị phân đa kênh, chống nghẽn khung hình
│   ├── api.rs                     # REST API, Static Web nhúng sẵn, Upload/URL APK, Shell
│   ├── adb.rs                     # ADB bất đồng bộ (telemetry, raw screencap, install)
│   ├── scrcpy/
│   │   ├── mod.rs                 # Quản lý phiên Scrcpy v3.1 H.264 & Control Socket <1ms
│   │   └── protocol.rs            # Mã hóa/giải mã nhị phân chuẩn Scrcpy v3.1
│   └── capture/
│       ├── mod.rs                 # Bộ điều phối đa tầng (Tier 1 -> Tier 2 -> Tier 3)
│       ├── raw_adb.rs             # Tier 2 Raw RGBA + Rust SIMD JPEG + frame dedup
│       └── simulator.rs           # Tier 3 Virtual Pixel 10 Pro 60 FPS Simulator
├── web/
│   ├── index.html                 # Giao diện Web kiểu UGPhone
│   ├── styles.css                 # Hệ thống thiết kế Dark Graphite + Electric Cyan
│   └── app.js                     # WebCodecs H.264 GPU, Coalesced Touch, Auto-Click AFK
├── scripts/
│   ├── tunnel.sh                  # Chạy Rust binary + Linux BBR + Cloudflare QUIC
│   ├── run-vps-vn.sh              # Triển khai trực tiếp trên VPS Việt Nam / Singapore
│   ├── setup-pixel-props.sh       # Tối ưu thông số Pixel 10 Pro trên Android
│   ├── keepalive.sh               # Giám sát nhịp tim Rust Engine + ADB
│   └── nginx.conf                 # Reverse proxy tùy chọn (proxy_buffering off, TCP_NODELAY)
└── .github/workflows/
    └── cloud-phone.yml            # GitHub Actions CI/CD biên dịch Rust & chạy Cloud Phone
```
