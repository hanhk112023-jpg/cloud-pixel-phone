#!/usr/bin/env bash
# ==============================================================================
# Turbo Setup Android SDK, KVM & Prebuilt Binaries on Debian 12 (Bookworm Slim)
# Tái sử dụng SDK có sẵn từ host (/opt/host-android-sdk) + tải song song để giảm thời gian xuống tối thiểu
# ==============================================================================
set -euo pipefail

API_LEVEL="${1:-34}"
IMAGE_VARIANT="${2:-google_apis_playstore}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-/opt/android-sdk}"
HOST_SDK="${HOST_ANDROID_SDK:-/opt/host-android-sdk}"
SCRCPY_VERSION="3.1"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "⚡ [1/4] Kiểm tra Debian 12 & KVM + Tải song song công cụ"
echo "============================================================"
if [ ! -e /dev/kvm ]; then
    echo "::error::/dev/kvm không khả dụng trên runner!"
    exit 1
fi
$SUDO chmod 666 /dev/kvm || true

export DEBIAN_FRONTEND=noninteractive
$SUDO apt-get update -qq
$SUDO apt-get install -y -qq --no-install-recommends \
    ca-certificates \
    curl \
    git \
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
    libdbus-1-3 \
    libfontconfig1 \
    libfreetype6 \
    libglib2.0-0 \
    libbsd0 \
    libdrm2 \
    libgbm1 \
    libsm6 \
    libice6 \
    libuuid1 \
    libx11-6 \
    libx11-xcb1 \
    libxcomposite1 \
    libxcursor1 \
    libxdamage1 \
    libxext6 \
    libxfixes3 \
    libxi6 \
    libxkbfile1 \
    libxrandr2 \
    libxrender1 \
    libxtst6 \
    libxcb1 \
    libasound2 >/dev/null
$SUDO ldconfig || true

# Tải song song cloudflared & scrcpy-server ngay sau khi có curl
(
    if [ ! -x /usr/local/bin/cloudflared ]; then
        $SUDO curl -fsSL -o /usr/local/bin/cloudflared \
            https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64
        $SUDO chmod +x /usr/local/bin/cloudflared
    fi
) &
PID_CF=$!

(
    $SUDO mkdir -p /usr/local/share/scrcpy
    if [ ! -f "/usr/local/share/scrcpy/scrcpy-server-v${SCRCPY_VERSION}" ]; then
        $SUDO curl -fsSL -o "/usr/local/share/scrcpy/scrcpy-server-v${SCRCPY_VERSION}" \
            "https://github.com/Genymobile/scrcpy/releases/download/v${SCRCPY_VERSION}/scrcpy-server-v${SCRCPY_VERSION}"
    fi
) &
PID_SCRCPY=$!

wait "$PID_CF" "$PID_SCRCPY"
echo "✅ Đã cài xong thư viện Debian 12 + Cloudflared + Scrcpy v${SCRCPY_VERSION}!"

echo "============================================================"
echo "🔗 [2/4] Liên kết nhanh Android SDK từ Host (0 giây tải)"
echo "============================================================"
mkdir -p "$ANDROID_SDK_ROOT/system-images" "$ANDROID_SDK_ROOT/licenses"

# Liên kết trực tiếp platform-tools, emulator, cmdline-tools từ host nếu có
for sub in platform-tools emulator cmdline-tools; do
    if [ -d "$HOST_SDK/$sub" ] && [ ! -e "$ANDROID_SDK_ROOT/$sub" ]; then
        ln -s "$HOST_SDK/$sub" "$ANDROID_SDK_ROOT/$sub"
        echo "  ↳ Dùng trực tiếp $sub từ host (0s)"
    fi
done

if [ ! -x "$ANDROID_SDK_ROOT/cmdline-tools/latest/bin/sdkmanager" ]; then
    mkdir -p "$ANDROID_SDK_ROOT/cmdline-tools"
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
echo "📥 [3/4] Kiểm tra System Image Android ${API_LEVEL} (${IMAGE_VARIANT})"
echo "============================================================"
IMAGE_DIR="$ANDROID_SDK_ROOT/system-images/android-${API_LEVEL}/${IMAGE_VARIANT}/x86_64"
IMAGE_TAG="system-images;android-${API_LEVEL};${IMAGE_VARIANT};x86_64"

if [ -f "$IMAGE_DIR/system.img" ] && [ -x "$ANDROID_SDK_ROOT/platform-tools/adb" ] && [ -x "$ANDROID_SDK_ROOT/emulator/emulator" ]; then
    echo "✅ System Image & Emulator đã có sẵn trong Cache/Host — bỏ qua tải xuống!"
else
    yes | sdkmanager --sdk_root="$ANDROID_SDK_ROOT" --licenses >/dev/null 2>&1 || true
    PKGS=("$IMAGE_TAG")
    [ ! -x "$ANDROID_SDK_ROOT/platform-tools/adb" ] && PKGS+=("platform-tools")
    [ ! -x "$ANDROID_SDK_ROOT/emulator/emulator" ] && PKGS+=("emulator")
    echo "Đang tải các gói còn thiếu: ${PKGS[*]} ..."
    sdkmanager --sdk_root="$ANDROID_SDK_ROOT" "${PKGS[@]}" | grep -v "=" || true
fi

echo "============================================================"
echo "✅ [4/4] Android SDK sẵn sàng trên Debian 12!"
echo "============================================================"
adb version | head -1
emulator -version | head -1 || true
