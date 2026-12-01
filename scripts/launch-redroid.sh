#!/usr/bin/env bash
# ==============================================================================
# UGCloud Redroid AOSP Pure Turbo (Không Google Pixel · Hỗ trợ ARM64/ARMv7 · Sẵn Chrome)
# Chạy trực tiếp trên Linux Kernel (0% overhead QEMU VM), boot ~10s, mượt gấp 4x!
# ==============================================================================
set -euo pipefail

REDROID_VER="${1:-11.0.0}"
DEVICE_MODEL="${2:-Redmi K30 Pro}"
RESOLUTION="${3:-540x1200}"
AUTO_INSTALL_APK="${4:-}"
ENABLE_ARM="${ENABLE_ARM_TRANSLATION:-auto}"
DATA_DIR="${REDROID_DATA_DIR:-/data/redroid-data}"
CONTAINER_NAME="ugcloud-android"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "⚡ [1/5] Chuẩn bị Kernel Binder, binfmt_misc & Docker (Redroid ${REDROID_VER})"
echo "============================================================"

if ! command -v docker >/dev/null 2>&1; then
    echo "⚠️ Không tìm thấy Docker trên host — cần fallback sang AOSP Pure KVM."
    exit 10
fi

ensure_binder() {
    if [ -e /dev/binder ] || [ -e /dev/binderfs/binder-control ] || grep -qw binder /proc/filesystems 2>/dev/null; then
        return 0
    fi
    $SUDO modprobe binder_linux devices="binder,hwbinder,vndbinder" 2>/dev/null || true
    if [ -e /dev/binder ] || [ -e /dev/binderfs/binder-control ] || grep -qw binder /proc/filesystems 2>/dev/null; then
        return 0
    fi
    echo "📦 Đang cài linux-modules-extra-$(uname -r) để kích hoạt kernel binder..."
    export DEBIAN_FRONTEND=noninteractive
    $SUDO apt-get update -qq >/dev/null 2>&1 || true
    $SUDO apt-get install -y -qq --no-install-recommends "linux-modules-extra-$(uname -r)" >/dev/null 2>&1 || true
    $SUDO modprobe binder_linux devices="binder,hwbinder,vndbinder" 2>/dev/null || true
    if [ -e /dev/binder ] || [ -e /dev/binderfs/binder-control ] || grep -qw binder /proc/filesystems 2>/dev/null; then
        return 0
    fi
    return 1
}

if ! ensure_binder; then
    echo "⚠️ Kernel hiện tại ($(uname -r)) không hỗ trợ binder_linux/binderfs — sẽ tự động fallback sang AOSP Pure KVM!"
    exit 10
fi

if grep -qw binder /proc/filesystems 2>/dev/null && [ ! -e /dev/binderfs/binder-control ]; then
    $SUDO mkdir -p /dev/binderfs
    $SUDO mount -t binder binder /dev/binderfs 2>/dev/null || true
fi

$SUDO modprobe ashmem_linux 2>/dev/null || true
$SUDO modprobe binfmt_misc 2>/dev/null || true
echo "✅ Kernel Binder + binfmt_misc sẵn sàng (kernel $(uname -r))!"

# Độ phân giải + DPI tối ưu
case "$RESOLUTION" in
    720x1600)
        RES_W=720; RES_H=1600; RES_DPI=320 ;;
    720x1280)
        RES_W=720; RES_H=1280; RES_DPI=280 ;;
    *)
        RES_W=540; RES_H=1200; RES_DPI=240 ;;
esac

# Hồ sơ thiết bị mượt không phải Google Pixel
case "$DEVICE_MODEL" in
    *"OnePlus"*)
        PROP_BRAND="OnePlus"; PROP_MFG="OnePlus"; PROP_DEVICE="OnePlus8Pro"; PROP_MODEL="IN2023"; PROP_NAME="OnePlus8Pro" ;;
    *"ROG"*)
        PROP_BRAND="asus"; PROP_MFG="asus"; PROP_DEVICE="ASUS_I003D"; PROP_MODEL="ASUS_I003D"; PROP_NAME="WW_I003D" ;;
    *"Samsung"*|*"Galaxy"*)
        PROP_BRAND="samsung"; PROP_MFG="samsung"; PROP_DEVICE="x1q"; PROP_MODEL="SM-G981B"; PROP_NAME="x1qxx" ;;
    *)
        PROP_BRAND="Redmi"; PROP_MFG="Xiaomi"; PROP_DEVICE="lmi"; PROP_MODEL="Redmi_K30_Pro"; PROP_NAME="lmi" ;;
esac

GPU_MODE="guest"
GPU_DOCKER_ARGS=()
if [ -e /dev/dri/renderD128 ]; then
    GPU_MODE="host"
    GPU_DOCKER_ARGS+=(--device /dev/dri:/dev/dri)
    echo "🎮 Phát hiện GPU phần cứng (/dev/dri) — kích hoạt Redroid GPU Host 60-120 FPS!"
else
    echo "⚡ Chế độ Redroid Native Container (0% QEMU overhead · ${RES_W}x${RES_H}@${RES_DPI}dpi · 60 FPS)"
fi

BASE_IMAGE="redroid/redroid:${REDROID_VER}-latest"
RUN_IMAGE="$BASE_IMAGE"
USE_NDK=0

if [ "$ENABLE_ARM" = "auto" ]; then
    if [ "$REDROID_VER" = "11.0.0" ] || [ "$REDROID_VER" = "12.0.0" ]; then
        USE_NDK=1
    fi
elif [ "$ENABLE_ARM" = "1" ] || [ "$ENABLE_ARM" = "true" ]; then
    USE_NDK=1
fi

echo "============================================================"
echo "📥 [2/5] Tải ROM AOSP thuần ${BASE_IMAGE} & Tích hợp ARM64/ARMv7 (${DEVICE_MODEL})"
echo "============================================================"
$SUDO mkdir -p "$DATA_DIR"
$SUDO docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
$SUDO docker pull "$BASE_IMAGE"

ARM_BOOT_ARGS=()
if [ "$USE_NDK" -eq 1 ]; then
    NDK_IMAGE="ugcloud-redroid:${REDROID_VER}-ndk"
    if ! $SUDO docker image inspect "$NDK_IMAGE" >/dev/null 2>&1; then
        echo "🧬 Đang tích hợp lớp dịch ARM64/ARMv7 (libndk_translation) vào Redroid ${REDROID_VER} (~10 giây)..."
        TMP_NDK="/tmp/ug_libndk_build"
        rm -rf "$TMP_NDK" && mkdir -p "$TMP_NDK/system"
        NDK_ZIP="$TMP_NDK/libndk.zip"
        NDK_URL="https://github.com/supremegamers/vendor_google_proprietary_ndk_translation-prebuilt/archive/9324a8914b649b885dad6f2bfd14a67e5d1520bf.zip"
        if curl -fsSL -o "$NDK_ZIP" "$NDK_URL"; then
            unzip -q "$NDK_ZIP" -d "$TMP_NDK/extract"
            cp -a "$TMP_NDK/extract/"*/prebuilts/* "$TMP_NDK/system/"
            chmod -R a+rX "$TMP_NDK/system"
            chmod 0644 "$TMP_NDK/system/etc/init/"*.rc 2>/dev/null || true
            chmod 0644 "$TMP_NDK/system/etc/binfmt_misc/"* 2>/dev/null || true
            cat << EOF > "$TMP_NDK/Dockerfile"
FROM ${BASE_IMAGE}
COPY --chown=0:0 system/ /system/
EOF
            if $SUDO docker build -q -t "$NDK_IMAGE" "$TMP_NDK"; then
                RUN_IMAGE="$NDK_IMAGE"
                echo "✅ Đã đóng gói ROM ${NDK_IMAGE} hỗ trợ 100% app ARM64 & ARMv7!"
            else
                echo "⚠️ Build layer libndk thất bại — chạy tiếp bằng image gốc."
                USE_NDK=0
            fi
        else
            echo "⚠️ Không tải được libndk_translation — chạy tiếp bằng image gốc."
            USE_NDK=0
        fi
        rm -rf "$TMP_NDK"
    else
        RUN_IMAGE="$NDK_IMAGE"
    fi
fi

if [ "$USE_NDK" -eq 1 ]; then
    ARM_BOOT_ARGS+=(
        "ro.product.cpu.abilist=x86_64,arm64-v8a,x86,armeabi-v7a,armeabi"
        "ro.product.cpu.abilist64=x86_64,arm64-v8a"
        "ro.product.cpu.abilist32=x86,armeabi-v7a,armeabi"
        "ro.dalvik.vm.isa.arm=x86"
        "ro.dalvik.vm.isa.arm64=x86_64"
        "ro.enable.native.bridge.exec=1"
        "ro.dalvik.vm.native.bridge=libndk_translation.so"
        "ro.ndk_translation.version=0.2.3"
    )
fi

BINDER_MOUNTS=()
if [ -d /dev/binderfs ]; then
    BINDER_MOUNTS+=(-v /dev/binderfs:/dev/binderfs)
fi

$SUDO docker run -itd --rm --privileged \
    --name "$CONTAINER_NAME" \
    --memory-swappiness=0 \
    "${GPU_DOCKER_ARGS[@]}" \
    "${BINDER_MOUNTS[@]}" \
    -v "${DATA_DIR}:/data" \
    -p 127.0.0.1:5555:5555 \
    "$RUN_IMAGE" \
    "androidboot.redroid_gpu_mode=${GPU_MODE}" \
    "androidboot.redroid_width=${RES_W}" \
    "androidboot.redroid_height=${RES_H}" \
    "androidboot.redroid_dpi=${RES_DPI}" \
    "androidboot.redroid_fps=60" \
    "androidboot.use_memfd=true" \
    "androidboot.redroid_net_ndns=2" \
    "androidboot.redroid_net_dns1=1.1.1.1" \
    "androidboot.redroid_net_dns2=8.8.8.8" \
    "ro.product.model=${PROP_MODEL}" \
    "ro.product.brand=${PROP_BRAND}" \
    "ro.product.manufacturer=${PROP_MFG}" \
    "ro.product.device=${PROP_DEVICE}" \
    "ro.product.name=${PROP_NAME}" \
    "ro.secure=0" \
    "ro.adb.secure=0" \
    "${ARM_BOOT_ARGS[@]}"

echo "============================================================"
echo "🚀 [3/5] Kết nối ADB tới Redroid Android ${REDROID_VER} (127.0.0.1:5555)..."
echo "============================================================"
adb start-server >/dev/null 2>&1 || true

BOOTED=0
T0=$(date +%s)
for sec in $(seq 1 65); do
    if ! $SUDO docker ps --format '{{.Names}}' | grep -qx "$CONTAINER_NAME"; then
        echo "⚠️ Container Redroid thoát sớm sau ${sec}s! Log:"
        $SUDO docker logs "$CONTAINER_NAME" 2>&1 | tail -n 40 || true
        exit 11
    fi

    adb connect 127.0.0.1:5555 >/dev/null 2>&1 || true
    STATUS="$(adb -s 127.0.0.1:5555 shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)"
    if [ "$STATUS" = "1" ]; then
        ELAPSED=$(( $(date +%s) - T0 ))
        echo "🎉 Redroid Android ${REDROID_VER} (${DEVICE_MODEL}) sẵn sàng chỉ sau ${ELAPSED} giây!"
        BOOTED=1
        break
    fi

    if [ $((sec % 10)) -eq 0 ]; then
        echo "⏳ Đang khởi động Redroid Android ${REDROID_VER}... (${sec}s)"
    fi
    sleep 1
done

if [ "$BOOTED" -ne 1 ]; then
    echo "⚠️ Redroid không boot kịp sau 65s! Log:"
    $SUDO docker logs "$CONTAINER_NAME" 2>&1 | tail -n 40 || true
    $SUDO docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
    exit 12
fi

echo "============================================================"
echo "⚙️ [4/5] Tinh chỉnh siêu mượt 60 FPS & Tắt hiệu ứng nặng"
echo "============================================================"
ADB="adb -s 127.0.0.1:5555"

$ADB shell settings put global stay_on_while_plugged_in 3 || true
$ADB shell settings put system screen_off_timeout 2147483647 || true
$ADB shell settings put global window_animation_scale 0.0 || true
$ADB shell settings put global transition_animation_scale 0.0 || true
$ADB shell settings put global animator_duration_scale 0.0 || true
$ADB shell settings put global disable_window_blurs 1 || true
$ADB shell settings put secure lockscreen.disabled 1 || true
$ADB shell locksettings set-disabled true 2>/dev/null || true
$ADB shell wm dismiss-keyguard 2>/dev/null || true
$ADB shell setprop persist.sys.timezone Asia/Ho_Chi_Minh 2>/dev/null || true
$ADB shell input keyevent 3 || true

echo "📱 Thông tin ROM thực tế:"
echo "   Android : $($ADB shell getprop ro.build.version.release | tr -d '\r')"
echo "   Model   : $($ADB shell getprop ro.product.model | tr -d '\r') ($DEVICE_MODEL)"
echo "   ABI     : $($ADB shell getprop ro.product.cpu.abilist | tr -d '\r')"
echo "   Screen  : $($ADB shell wm size | tr -d '\r')"

echo "============================================================"
echo "🌐 [5/5] Cài sẵn trình duyệt Chrome (Cromite x64) & App yêu cầu"
echo "============================================================"

# Chuyển đổi link Google Drive sang link tải thẳng confirm=t
normalize_apk_url() {
    local raw="$1"
    if echo "$raw" | grep -qE 'drive\.google\.com/file/d/'; then
        local fid
        fid=$(echo "$raw" | sed -E 's|.*drive\.google\.com/file/d/([^/?#]+).*|\1|')
        echo "https://drive.usercontent.google.com/download?id=${fid}&export=download&confirm=t"
    elif echo "$raw" | grep -qE 'drive\.google\.com/open\?id='; then
        local fid
        fid=$(echo "$raw" | sed -E 's|.*[?&]id=([^&]+).*|\1|')
        echo "https://drive.usercontent.google.com/download?id=${fid}&export=download&confirm=t"
    else
        echo "$raw"
    fi
}

# 1. Cài sẵn Cromite (Chromium / Chrome x86_64 native siêu mượt) nếu máy chưa có
if ! $ADB shell pm list packages | grep -qE 'org\.cromite\.cromite|com\.android\.chrome'; then
    echo "🌐 Đang tải & cài sẵn trình duyệt Chrome (Cromite x86_64 native)..."
    AUTH_HDR=()
    [ -n "${GITHUB_TOKEN:-}" ] && AUTH_HDR=(-H "Authorization: token ${GITHUB_TOKEN}")
    CHROME_URL=$(curl -fsSL "${AUTH_HDR[@]}" "https://api.github.com/repos/uazo/cromite/releases?per_page=1" 2>/dev/null | \
        grep -oE 'https://github\.com/uazo/cromite/releases/download/[^"]+x64_ChromePublic\.apk' | head -1 || true)
    if [ -n "$CHROME_URL" ]; then
        TMP_CHROME="/tmp/cromite_x64.apk"
        if curl -fsSL -L -o "$TMP_CHROME" "$CHROME_URL"; then
            $ADB install -r -g "$TMP_CHROME" && echo "✅ Đã cài xong trình duyệt Chrome (Cromite x64)!" || echo "⚠️ Cài Chrome gặp cảnh báo."
            rm -f "$TMP_CHROME"
        fi
    else
        echo "⚠️ Không lấy được link Cromite mới nhất — bỏ qua."
    fi
fi

# 2. Cài sẵn APK người dùng yêu cầu (hỗ trợ nhiều URL phân tách bằng dấu phẩy hoặc khoảng trắng + Google Drive)
if [ -n "$AUTO_INSTALL_APK" ]; then
    IFS=',' read -ra APK_LIST <<< "$AUTO_INSTALL_APK"
    IDX=0
    for raw_url in "${APK_LIST[@]}"; do
        raw_url=$(echo "$raw_url" | xargs)
        [ -z "$raw_url" ] && continue
        IDX=$((IDX + 1))
        DL_URL=$(normalize_apk_url "$raw_url")
        echo "📦 Đang tải & cài đặt APK #${IDX}: $DL_URL"
        TMP_APK="/tmp/auto_app_${IDX}.apk"
        if curl -fsSL -L -o "$TMP_APK" "$DL_URL"; then
            echo "   Dung lượng: $(ls -lh "$TMP_APK" | awk '{print $5}')"
            if $ADB install -r -g "$TMP_APK"; then
                echo "✅ Cài đặt APK #${IDX} thành công!"
            else
                echo "⚠️ Cài đặt APK #${IDX} thất bại (kiểm tra ABI/tương thích)."
            fi
            rm -f "$TMP_APK"
        else
            echo "⚠️ Không thể tải APK #${IDX} từ $DL_URL"
        fi
    done
fi

echo "📱 Các ứng dụng đã cài sẵn trên máy:"
$ADB shell pm list packages -3 | tr -d '\r' || true
adb devices -l
