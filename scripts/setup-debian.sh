#!/usr/bin/env bash
# ==============================================================================
# Cài đặt môi trường Debian 12 (Bookworm) / Debian 13 (Trixie) cho UGPixel Cloud
# ==============================================================================
set -euo pipefail

SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "🐧 Chuẩn bị hệ điều hành Debian cho UGPixel Cloud Phone (Rust)"
echo "============================================================"
cat /etc/os-release 2>/dev/null | head -n 4 || true

$SUDO apt-get update -qq
$SUDO apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    git \
    unzip \
    tar \
    gzip \
    zstd \
    procps \
    adb \
    build-essential \
    pkg-config \
    openjdk-17-jre-headless \
    libpulse0 \
    libnss3 \
    libgl1 \
    libegl1 \
    libvulkan1 \
    libx11-6 \
    libxcomposite1 \
    libxcursor1 \
    libxdamage1 \
    libxext6 \
    libxfixes3 \
    libxi6 \
    libxrandr2 \
    libxrender1 \
    libxtst6 \
    libxcb1 \
    libasound2

# Tải Scrcpy Server v3.1
$SUDO mkdir -p /usr/local/share/scrcpy
if [ ! -f /usr/local/share/scrcpy/scrcpy-server-v3.1 ]; then
    $SUDO curl -fsSL -o /usr/local/share/scrcpy/scrcpy-server-v3.1 \
        https://github.com/Genymobile/scrcpy/releases/download/v3.1/scrcpy-server-v3.1
fi

# Cài Rust toolchain nếu chưa có
if ! command -v cargo >/dev/null 2>&1; then
    echo "🦀 Đang cài đặt Rust stable trên Debian..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    export PATH="$HOME/.cargo/bin:$PATH"
fi

# Tối ưu TCP BBR + giảm bufferbloat cho IP Việt Nam
$SUDO sysctl -w net.core.default_qdisc=fq 2>/dev/null || true
$SUDO sysctl -w net.ipv4.tcp_congestion_control=bbr 2>/dev/null || true
$SUDO sysctl -w net.ipv4.tcp_notsent_lowat=16384 2>/dev/null || true
$SUDO sysctl -w net.ipv4.tcp_fastopen=3 2>/dev/null || true

echo "✅ Hoàn tất thiết lập Debian cho UGPixel Cloud Phone!"
