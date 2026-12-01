#!/usr/bin/env bash
# ==============================================================================
# Triển khai UGPixel Cloud Phone (Rust) trên VPS Việt Nam / Singapore (<25ms Ping)
# Hỗ trợ: Android Emulator, Redroid Docker, Waydroid, hoặc điện thoại Android cắm USB/ADB TCP
# ==============================================================================
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PORT="${PORT:-8080}"
SCRCPY_VERSION="3.1"
SCRCPY_JAR="/usr/local/share/scrcpy/scrcpy-server-v${SCRCPY_VERSION}"

echo "🇻🇳 Tối ưu hóa nhân mạng Linux (BBR + Low-Latency Socket) cho VPS Việt Nam..."
sudo sysctl -w net.core.default_qdisc=fq 2>/dev/null || true
sudo sysctl -w net.ipv4.tcp_congestion_control=bbr 2>/dev/null || true
sudo sysctl -w net.ipv4.tcp_notsent_lowat=16384 2>/dev/null || true
sudo sysctl -w net.ipv4.tcp_fastopen=3 2>/dev/null || true

if [ ! -f "$SCRCPY_JAR" ]; then
    echo "📦 Đang tải scrcpy-server v${SCRCPY_VERSION}..."
    sudo mkdir -p /usr/local/share/scrcpy
    sudo curl -fsSL -o "$SCRCPY_JAR" \
        "https://github.com/Genymobile/scrcpy/releases/download/v${SCRCPY_VERSION}/scrcpy-server-v${SCRCPY_VERSION}"
fi

echo "🦀 Biên dịch Rust Engine (Release)..."
cd "$REPO_DIR"
cargo build --release

echo "🚀 Khởi chạy UGPixel Cloud Phone trên cổng ${PORT}..."
exec env \
    HOST="0.0.0.0" \
    PORT="$PORT" \
    SCRCPY_SERVER_PATH="$SCRCPY_JAR" \
    SCRCPY_VERSION="$SCRCPY_VERSION" \
    WEB_DIR="$REPO_DIR/web" \
    SERVER_NODE="${SERVER_NODE:-VN Direct VPS · BBR}" \
    "$REPO_DIR/target/release/cloud-pixel-phone"
