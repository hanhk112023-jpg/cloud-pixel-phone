#!/usr/bin/env bash
# ==============================================================================
# Turbo Setup Android SDK, KVM & Prebuilt Binaries on Debian 12 (Bookworm Slim)
# ==============================================================================
set -euo pipefail

API_LEVEL="${1:-34}"
IMAGE_VARIANT="${2:-google_apis_playstore}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-/opt/android-sdk}"
HOST_SDK="${HOST_ANDROID_SDK:-/opt/host-android-sdk}"
SCRCPY_VERSION="3.1"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

export ANDROID_HOME="$ANDROID_SDK_ROOT"
export ANDROID_SDK_ROOT="$ANDROID_SDK_ROOT"

echo "============================================================"
echo "⚡ [1/4] Kiểm tra Debian 12 & KVM + Cài đặt thư viện runtime"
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

# Tải song song cloudflared & scrcpy-server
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

echo "============================================================"
echo "🔗 [2/4] Chuẩn bị Android SDK trên Debian 12 (tận dụng Host SDK)"
echo "============================================================"
mkdir -p "$ANDROID_SDK_ROOT/system-images" "$ANDROID_SDK_ROOT/licenses"

# Symlink platform-tools từ host (0 giây)
if [ -d "$HOST_SDK/platform-tools" ] && [ ! -e "$ANDROID_SDK_ROOT/platform-tools" ]; then
    ln -s "$HOST_SDK/platform-tools" "$ANDROID_SDK_ROOT/platform-tools"
    echo "  ↳ Dùng trực tiếp platform-tools từ host (0s)"
fi

# QUAN TRỌNG: COPY (không symlink) cmdline-tools để avdmanager tính đúng SDK_ROOT=/opt/android-sdk!
if [ ! -x "$ANDROID_SDK_ROOT/cmdline-tools/latest/bin/avdmanager" ]; then
    rm -rf "$ANDROID_SDK_ROOT/cmdline-tools"
    if [ -d "$HOST_SDK/cmdline-tools/latest" ]; then
        mkdir -p "$ANDROID_SDK_ROOT/cmdline-tools"
        cp -a "$HOST_SDK/cmdline-tools/latest" "$ANDROID_SDK_ROOT/cmdline-tools/latest"
        echo "  ↳ Sao chép nhanh cmdline-tools từ host (<1s)"
    else
        mkdir -p "$ANDROID_SDK_ROOT/cmdline-tools"
        TMP_CT="/tmp/commandlinetools"
        mkdir -p "$TMP_CT"
        curl -fsSL -o "$TMP_CT/ct.zip" "https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip"
        unzip -q "$TMP_CT/ct.zip" -d "$TMP_CT"
        mv "$TMP_CT/cmdline-tools" "$ANDROID_SDK_ROOT/cmdline-tools/latest"
        rm -rf "$TMP_CT"
    fi
fi

# Tận dụng emulator từ host nếu đã có sẵn và chưa có trong cache
if [ ! -x "$ANDROID_SDK_ROOT/emulator/emulator" ] && [ -x "$HOST_SDK/emulator/emulator" ]; then
    ln -s "$HOST_SDK/emulator" "$ANDROID_SDK_ROOT/emulator"
    echo "  ↳ Dùng trực tiếp emulator từ host (0s)"
fi

export PATH="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin:$ANDROID_SDK_ROOT/platform-tools:$ANDROID_SDK_ROOT/emulator:$PATH"

echo "============================================================"
echo "📥 [3/4] Kiểm tra System Image Android ${API_LEVEL} (${IMAGE_VARIANT})"
echo "============================================================"
IMAGE_DIR="$ANDROID_SDK_ROOT/system-images/android-${API_LEVEL}/${IMAGE_VARIANT}/x86_64"
IMAGE_TAG="system-images;android-${API_LEVEL};${IMAGE_VARIANT};x86_64"

if [ -f "$IMAGE_DIR/system.img" ] && [ -x "$ANDROID_SDK_ROOT/platform-tools/adb" ] && [ -x "$ANDROID_SDK_ROOT/emulator/emulator" ]; then
    echo "✅ System Image & Emulator đã có sẵn trong Cache — bỏ qua tải xuống!"
else
    yes | sdkmanager --sdk_root="$ANDROID_SDK_ROOT" --licenses >/dev/null 2>&1 || true
    PKGS=()
    [ ! -f "$IMAGE_DIR/system.img" ] && PKGS+=("$IMAGE_TAG")
    [ ! -x "$ANDROID_SDK_ROOT/platform-tools/adb" ] && PKGS+=("platform-tools")
    [ ! -x "$ANDROID_SDK_ROOT/emulator/emulator" ] && PKGS+=("emulator")
    if [ "${#PKGS[@]}" -gt 0 ]; then
        echo "Đang tải các gói còn thiếu: ${PKGS[*]} ..."
        sdkmanager --sdk_root="$ANDROID_SDK_ROOT" "${PKGS[@]}" | grep -v "=" || true
    fi
fi

# Xác nhận chắc chắn system.img đã tồn tại trước khi qua bước tạo AVD
if [ ! -f "$IMAGE_DIR/system.img" ]; then
    echo "::error::Không tìm thấy $IMAGE_DIR/system.img sau khi chạy sdkmanager!"
    ls -la "$ANDROID_SDK_ROOT/system-images" || true
    exit 1
fi

wait "$PID_CF" "$PID_SCRCPY"

echo "============================================================"
echo "✅ [4/4] Android SDK, System Image & Tools sẵn sàng trên Debian 12!"
echo "============================================================"
adb version | head -1
emulator -version | head -1 || true
