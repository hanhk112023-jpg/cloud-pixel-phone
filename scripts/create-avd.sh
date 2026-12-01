#!/usr/bin/env bash
# ==============================================================================
# Create or Reuse Cached Warm Google Pixel 10 Pro Virtual Device (AVD)
# Kích hoạt Quick Boot Snapshot + 4 vCPU để khởi động lại chỉ mất 8-15 giây
# ==============================================================================
set -euo pipefail

AVD_NAME="${1:-ugcloud_a10}"
API_LEVEL="${2:-29}"
IMAGE_VARIANT="${3:-default}"
RESOLUTION="${4:-540x1200}"
DEVICE_MODEL="${DEVICE_MODEL:-Redmi K30 Pro}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-/opt/android-sdk}"
AVD_HOME="${ANDROID_AVD_HOME:-/opt/android-avd}"

mkdir -p "$AVD_HOME"
export ANDROID_HOME="$ANDROID_SDK_ROOT"
export ANDROID_SDK_ROOT="$ANDROID_SDK_ROOT"
export ANDROID_AVD_HOME="$AVD_HOME"
export PATH="$ANDROID_SDK_ROOT/cmdline-tools/latest/bin:$ANDROID_SDK_ROOT/platform-tools:$ANDROID_SDK_ROOT/emulator:$PATH"

AVD_PATH="$AVD_HOME/$AVD_NAME.avd"
IMAGE_TAG="system-images;android-${API_LEVEL};${IMAGE_VARIANT};x86_64"

case "$RESOLUTION" in
    720x1600)
        LCD_W=720; LCD_H=1600; LCD_DPI=320 ;;
    720x1280)
        LCD_W=720; LCD_H=1280; LCD_DPI=280 ;;
    *)
        LCD_W=540; LCD_H=1200; LCD_DPI=240 ;;
esac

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
echo "📱 Tạo mới thiết bị ảo AOSP Pure ${DEVICE_MODEL} (Android API $API_LEVEL · $IMAGE_VARIANT · ${LCD_W}x${LCD_H})..."
echo "============================================================"

avdmanager delete avd -n "$AVD_NAME" >/dev/null 2>&1 || true
rm -rf "$AVD_PATH" "$AVD_HOME/$AVD_NAME.ini"

# Không dùng profile Pixel nặng — tạo từ Generic AOSP siêu nhẹ
echo no | avdmanager create avd -n "$AVD_NAME" -p "$AVD_PATH" -k "$IMAGE_TAG" --force

CONFIG_FILE="$AVD_PATH/config.ini"
mkdir -p "$AVD_PATH"
touch "$CONFIG_FILE"

CPU_CORES=$(nproc 2>/dev/null || echo 4)
[ "$CPU_CORES" -gt 4 ] && CPU_CORES=4

PLAYSTORE_FLAG="false"
[ "$IMAGE_VARIANT" = "google_apis_playstore" ] && PLAYSTORE_FLAG="true"

cat << EOF >> "$CONFIG_FILE"
hw.device.name=${DEVICE_MODEL}
hw.device.manufacturer=Xiaomi
hw.cpu.ncore=${CPU_CORES}
hw.ramSize=2048
vm.heapSize=384
disk.dataPartition.size=12G
PlayStore.enabled=${PLAYSTORE_FLAG}
hw.lcd.width=${LCD_W}
hw.lcd.height=${LCD_H}
hw.lcd.density=${LCD_DPI}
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
skin.name=${LCD_W}x${LCD_H}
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

echo "✅ Tạo AVD AOSP Pure thành công (${CPU_CORES} vCPU · ${LCD_W}x${LCD_H}@${LCD_DPI}dpi · Quick Boot Enabled)"
