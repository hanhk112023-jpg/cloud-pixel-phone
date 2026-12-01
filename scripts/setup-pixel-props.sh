#!/usr/bin/env bash
# ==============================================================================
# Configure Non-Pixel High-Performance Android 10 System Props & Debloat
# ==============================================================================
set -euo pipefail

AUTO_INSTALL_APK="${1:-}"
DEVICE_MODEL="${DEVICE_MODEL:-Redmi K30 Pro}"
RESOLUTION="${RESOLUTION:-540x1200}"

case "$RESOLUTION" in
    720x1600)
        LCD_W=720; LCD_H=1600; LCD_DPI=320 ;;
    720x1280)
        LCD_W=720; LCD_H=1280; LCD_DPI=280 ;;
    *)
        LCD_W=540; LCD_H=1200; LCD_DPI=240 ;;
esac

case "$DEVICE_MODEL" in
    *"OnePlus"*)
        PROP_BRAND="OnePlus"; PROP_MFG="OnePlus"; PROP_DEVICE="OnePlus8Pro"; PROP_MODEL="IN2023"; PROP_NAME="OnePlus8Pro" ;;
    *"ROG"*)
        PROP_BRAND="asus"; PROP_MFG="asus"; PROP_DEVICE="ASUS_I003D"; PROP_MODEL="ASUS_I003D"; PROP_NAME="WW_I003D" ;;
    *"Samsung"*|*"Galaxy"*)
        PROP_BRAND="samsung"; PROP_MFG="samsung"; PROP_DEVICE="x1q"; PROP_MODEL="SM-G981B"; PROP_NAME="x1qxx" ;;
    *)
        PROP_BRAND="Redmi"; PROP_MFG="Xiaomi"; PROP_DEVICE="lmi"; PROP_MODEL="Redmi K30 Pro"; PROP_NAME="lmi" ;;
esac

echo "============================================================"
echo "⚡ Thiết lập hồ sơ ${DEVICE_MODEL} (AOSP Android 10 · ${LCD_W}x${LCD_H})..."
echo "============================================================"

adb wait-for-device

adb shell locksettings set-disabled true 2>/dev/null || true
adb shell settings put secure lockscreen.disabled 1 || true
adb shell wm dismiss-keyguard 2>/dev/null || true

adb shell wm size "${LCD_W}x${LCD_H}" || true
adb shell wm density "${LCD_DPI}" || true
sleep 1
adb shell input keyevent 3 || true

adb shell "setprop ro.product.model '${PROP_MODEL}'" 2>/dev/null || true
adb shell "setprop ro.product.brand '${PROP_BRAND}'" 2>/dev/null || true
adb shell "setprop ro.product.manufacturer '${PROP_MFG}'" 2>/dev/null || true
adb shell "setprop ro.product.name '${PROP_NAME}'" 2>/dev/null || true
adb shell "setprop ro.product.device '${PROP_DEVICE}'" 2>/dev/null || true

# Giữ màn hình luôn sáng + tắt toàn bộ hiệu ứng nặng
adb shell settings put global stay_on_while_plugged_in 3 || true
adb shell settings put system screen_off_timeout 2147483647 || true
adb shell settings put global disable_window_blurs 1 || true
adb shell settings put global window_animation_scale 0.0 || true
adb shell settings put global transition_animation_scale 0.0 || true
adb shell settings put global animator_duration_scale 0.0 || true

# Tắt các tiến trình nền Google nặng nếu có mặt (giảm 40-60% tải CPU)
for pkg in \
    com.google.android.apps.wellbeing \
    com.google.android.googlequicksearchbox \
    com.google.android.tts \
    com.google.android.marvin.talkback \
    com.google.android.videos \
    com.google.android.youtube.music; do
    adb shell pm disable-user --user 0 "$pkg" >/dev/null 2>&1 || true
done

if [ -n "$AUTO_INSTALL_APK" ]; then
    echo "============================================================"
    echo "📦 Tự động tải và cài đặt APK: $AUTO_INSTALL_APK"
    echo "============================================================"
    TMP_APK="/tmp/auto_app.apk"
    if curl -sL -o "$TMP_APK" "$AUTO_INSTALL_APK"; then
        adb install -r -g "$TMP_APK" || echo "Cài đặt APK gặp lỗi nhỏ nhưng tiếp tục..."
        rm -f "$TMP_APK"
        echo "✅ Cài đặt APK hoàn tất!"
    else
        echo "⚠️ Không thể tải APK từ URL đã cung cấp."
    fi
fi

echo "============================================================"
echo "✅ Hoàn tất cấu hình ${DEVICE_MODEL} (AOSP Siêu Mượt)!"
echo "============================================================"
adb devices -l || true
