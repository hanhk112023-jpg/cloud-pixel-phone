#!/usr/bin/env bash
# ==============================================================================
# Setup Android SDK, Emulator & KVM Hardware Acceleration on Debian 12 (Bookworm)
# ==============================================================================
set -euo pipefail

API_LEVEL="${1:-34}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-/opt/android-sdk}"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "🐧 [1/6] Kiểm tra hệ điều hành Debian & KVM Hardware Acceleration"
echo "============================================================"
cat /etc/os-release 2>/dev/null | head -n 4 || true

if [ ! -e /dev/kvm ]; then
    echo "::error::/dev/kvm không khả dụng trên runner! Cần KVM để chạy giả lập Android mượt mà."
    exit 1
fi

$SUDO chmod 666 /dev/kvm || true
ls -l /dev/kvm
echo "✅ KVM Hardware Virtualization đã kích hoạt thành công!"

echo "============================================================"
echo "📦 [2/6] Cài đặt thư viện runtime Debian 12 (Bookworm) cho Android Emulator"
echo "============================================================"
export DEBIAN_FRONTEND=noninteractive
$SUDO apt-get update -qq
$SUDO apt-get install -y -qq --no-install-recommends \
    ca-certificates \
    curl \
    unzip \
    tar \
    gzip \
    zstd \
    procps \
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

$SUDO ldconfig || true
echo "✅ Thư viện runtime Debian 12 cho Android Emulator đã được cài đặt!"

echo "============================================================"
echo "📦 [3/6] Thiết lập Android Command-line Tools"
echo "============================================================"
mkdir -p "$ANDROID_SDK_ROOT/cmdline-tools"

if [ ! -x "$ANDROID_SDK_ROOT/cmdline-tools/latest/bin/sdkmanager" ]; then
    TMP_CT="/tmp/commandlinetools"
    mkdir -p "$TMP_CT"
    curl -fsSL -o "$TMP_CT/ct.zip" "https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip"
    unzip -q "$TMP_CT/ct.zip" -d "$TMP_CT"
    rm -rf "$ANDROID_SDK_ROOT/cmdline-tools/latest"
    mv "$TMP_CT/cmdline-tools" "$ANDROID_SDK_ROOT/cmdline-tools/latest"
    rm -rf "$TMP_CT"
fi

export PATH="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin:$ANDROID_SDK_ROOT/platform-tools:$ANDROID_SDK_ROOT/emulator:$PATH"

echo "============================================================"
echo "🔑 [4/6] Chấp thuận bản quyền Android SDK & Google APIs"
echo "============================================================"
yes | sdkmanager --sdk_root="$ANDROID_SDK_ROOT" --licenses > /dev/null 2>&1 || true

echo "============================================================"
echo "📥 [5/6] Cài đặt System Image Android $API_LEVEL (Google Play Store)"
echo "============================================================"
IMAGE_TAG="system-images;android-${API_LEVEL};google_apis_playstore;x86_64"
echo "Đang cài đặt gói: $IMAGE_TAG ..."
sdkmanager --sdk_root="$ANDROID_SDK_ROOT" "platform-tools" "emulator" "$IMAGE_TAG" | grep -v "=" || true

PULSE_LIB="$(find /usr/lib -name "libpulse.so.0" 2>/dev/null | head -1 || true)"
if [ -n "$PULSE_LIB" ] && [ -d "$ANDROID_SDK_ROOT/emulator/lib64" ]; then
    ln -sf "$PULSE_LIB" "$ANDROID_SDK_ROOT/emulator/lib64/libpulse.so.0" || true
fi

echo "============================================================"
echo "✅ [6/6] Hoàn tất thiết lập Android SDK trên Debian 12!"
echo "============================================================"
adb version
emulator -version | head -2 || true
