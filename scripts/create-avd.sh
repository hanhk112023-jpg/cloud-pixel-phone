#!/usr/bin/env bash
# ==============================================================================
# Create or Reuse Cached Warm Google Pixel 10 Pro Virtual Device (AVD)
# Kích hoạt Quick Boot Snapshot + 4 vCPU để khởi động lại chỉ mất 8-15 giây
# ==============================================================================
set -euo pipefail

AVD_NAME="${1:-pixel10}"
API_LEVEL="${2:-34}"
IMAGE_VARIANT="${3:-google_apis_playstore}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-/opt/android-sdk}"
AVD_HOME="${ANDROID_AVD_HOME:-/opt/android-avd}"

mkdir -p "$AVD_HOME"
export ANDROID_HOME="$ANDROID_SDK_ROOT"
export ANDROID_SDK_ROOT="$ANDROID_SDK_ROOT"
export ANDROID_AVD_HOME="$AVD_HOME"
export PATH="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin:$ANDROID_SDK_ROOT/platform-tools:$ANDROID_SDK_ROOT/emulator:$PATH"

AVD_PATH="$AVD_HOME/$AVD_NAME.avd"
IMAGE_TAG="system-images;android-${API_LEVEL};${IMAGE_VARIANT};x86_64"

# Nếu AVD ấm (kèm Quick Boot Snapshot) đã được phục hồi từ Cache -> DÙNG NGAY (0 giây tạo mới!)
if [ -f "$AVD_PATH/config.ini" ] && [ -f "$AVD_PATH/userdata-qemu.img" ]; then
    echo "⚡ Phát hiện AVD ấm trong Cache ($AVD_PATH) — bỏ qua bước tạo mới để Quick Boot tức thì!"
    cat << EOF > "$AVD_HOME/$AVD_NAME.ini"
avd.ini.encoding=UTF-8
path=$AVD_PATH
path.rel=avd/$AVD_NAME.avd
target=android-${API_LEVEL}
EOF
    exit 0
fi

echo "============================================================"
echo "📱 Tạo mới thiết bị ảo Google Pixel 10 Pro (API $API_LEVEL · $IMAGE_VARIANT)..."
echo "============================================================"

avdmanager delete avd -n "$AVD_NAME" >/dev/null 2>&1 || true
rm -rf "$AVD_PATH" "$AVD_HOME/$AVD_NAME.ini"

if echo no | avdmanager create avd -n "$AVD_NAME" -p "$AVD_PATH" -k "$IMAGE_TAG" -d "pixel_7" --force 2>/dev/null; then
    echo "✅ Đã tạo AVD với profile Pixel 7 cơ sở"
else
    echo no | avdmanager create avd -n "$AVD_NAME" -p "$AVD_PATH" -k "$IMAGE_TAG" --force
fi

CONFIG_FILE="$AVD_PATH/config.ini"
mkdir -p "$AVD_PATH"
touch "$CONFIG_FILE"

CPU_CORES=$(nproc 2>/dev/null || echo 4)
[ "$CPU_CORES" -gt 4 ] && CPU_CORES=4

cat << EOF >> "$CONFIG_FILE"
hw.device.name=Pixel 10 Pro
hw.device.manufacturer=Google
hw.cpu.ncore=${CPU_CORES}
hw.ramSize=3072
vm.heapSize=512
disk.dataPartition.size=16G
PlayStore.enabled=true
hw.lcd.width=1080
hw.lcd.height=2400
hw.lcd.density=420
hw.camera.back=none
hw.camera.front=none
hw.gps=yes
hw.battery=yes
hw.accelerometer=yes
hw.audioInput=no
hw.audioOutput=no
hw.keyboard=yes
hw.mainKeys=no
showDeviceFrame=no
skin.dynamic=yes
skin.name=1080x2400
skin.path=_no_skin
fastboot.chosenSnapshotFile=
fastboot.forceChosenSnapshotBoot=no
fastboot.forceColdBoot=no
fastboot.forceFastBoot=yes
EOF

cat << EOF > "$AVD_HOME/$AVD_NAME.ini"
avd.ini.encoding=UTF-8
path=$AVD_PATH
path.rel=avd/$AVD_NAME.avd
target=android-${API_LEVEL}
EOF

echo "✅ Tạo AVD thành công (${CPU_CORES} vCPU · Quick Boot Enabled)"
