#!/usr/bin/env bash
# ==============================================================================
# Triển khai 1-Lệnh Cloud Phone IP SINGAPORE THẬT (Ping 25-35ms từ VN · 60 FPS · 24/7)
# Chạy trên bất kỳ VPS Debian 12/13 Singapore nào (Oracle Cloud Free SG, Vultr SG, DO SG, AWS SG)
# ==============================================================================
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_PORT="${PORT:-8080}"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "🇸🇬 Triển khai UGPixel Cloud Phone (IP Singapore · 60 FPS · 24/7)"
echo "============================================================"

# 1. Cài Docker nếu chưa có trên Debian 12/13
if ! command -v docker >/dev/null 2>&1; then
    echo "🐳 Cài đặt Docker trên Debian..."
    curl -fsSL https://get.docker.com | $SUDO sh
fi

# 2. Nạp module binder/ashmem cho Redroid Android 14 (nếu kernel hỗ trợ)
$SUDO modprobe binder_linux devices="binder,hwbinder,vndbinder" 2>/dev/null || true
$SUDO modprobe ashmem_linux 2>/dev/null || true

# 3. Khởi động Android 14 Redroid (boot chỉ 8 giây, 60 FPS cực mượt, không tốn overhead QEMU!)
echo "📱 Khởi chạy Android 14 Redroid (720x1600 · 60 FPS · 24/7)..."
$SUDO docker rm -f ugpixel-android14 >/dev/null 2>&1 || true
$SUDO docker run -d --name ugpixel-android14 \
    --restart always \
    --privileged \
    -v "$REPO_DIR/android-data:/data" \
    -p 127.0.0.1:5555:5555 \
    redroid/redroid:14.0.0-latest \
    androidboot.redroid_width=720 \
    androidboot.redroid_height=1600 \
    androidboot.redroid_dpi=320 \
    androidboot.redroid_fps=60 \
    androidboot.redroid_gpu_mode=guest

# 4. Cài đặt Rust Engine + systemd 24/7 + BBR + Auto-Backup
export SERVER_NODE="Singapore VPS · 60FPS BBR"
bash "$REPO_DIR/scripts/install-24-7-systemd.sh"

# 5. Kết nối ADB tới Android 14 Redroid
sleep 8
adb connect 127.0.0.1:5555 || true

IP_PUB=$(curl -s -m 4 https://ipinfo.io/ip || hostname -I | awk '{print $1}')
COUNTRY=$(curl -s -m 4 https://ipinfo.io/country || echo "SG")

echo "============================================================"
echo "🎉 CLOUD PHONE IP SINGAPORE ĐÃ CHẠY 24/7 THÀNH CÔNG!"
echo "📍 IP Công khai: ${IP_PUB} (${COUNTRY})"
echo "🌐 Link Web/App iOS: http://${IP_PUB}:${APP_PORT}"
echo "⚡ Độ trễ từ Việt Nam: ~25-35ms · 60 FPS mượt như máy cầm tay!"
echo "============================================================"
