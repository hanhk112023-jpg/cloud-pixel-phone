#!/usr/bin/env bash
# ==============================================================================
# Turbo Launch Headless Android Emulator (Quick Boot Snapshot 8-15s + Fast Fail)
# ==============================================================================
set -euo pipefail

AVD_NAME="${1:-pixel10}"
ANDROID_SDK_ROOT="${ANDROID_SDK_ROOT:-/opt/android-sdk}"
AVD_HOME="${ANDROID_AVD_HOME:-/opt/android-avd}"
SNAPSHOT_NAME="quickboot_ready"

export ANDROID_HOME="$ANDROID_SDK_ROOT"
export ANDROID_SDK_ROOT="$ANDROID_SDK_ROOT"
export ANDROID_AVD_HOME="$AVD_HOME"
export QT_QPA_PLATFORM=offscreen
export PATH="$ANDROID_SDK_ROOT/platform-tools:$ANDROID_SDK_ROOT/emulator:$PATH"

AVD_PATH="$AVD_HOME/$AVD_NAME.avd"
CPU_CORES=$(nproc 2>/dev/null || echo 4)
[ "$CPU_CORES" -gt 4 ] && CPU_CORES=4

rm -f "$AVD_PATH/"*.lock 2>/dev/null || true
adb start-server >/dev/null 2>&1 || true

wait_for_boot() {
    local max_secs="$1"
    local t0
    t0=$(date +%s)
    for sec in $(seq 1 "$max_secs"); do
        # Phát hiện ngay trong 1 giây nếu tiến trình emulator bị crash (KHÔNG BAO GIỜ TREO!)
        if ! kill -0 "$EMU_PID" 2>/dev/null; then
            echo "::error::Tiến trình Android Emulator (PID $EMU_PID) đã thoát sớm sau ${sec}s! Chi tiết /tmp/emulator.log:"
            cat /tmp/emulator.log || true
            return 2
        fi

        local booted
        booted="$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)"
        if [ "$booted" = "1" ]; then
            local elapsed=$(( $(date +%s) - t0 ))
            echo "🎉 Android sẵn sàng chỉ sau ${elapsed} giây!"
            return 0
        fi

        if [ $((sec % 15)) -eq 0 ]; then
            echo "⏳ Đang boot Android... (${sec}s) | $(tail -n 1 /tmp/emulator.log 2>/dev/null || true)"
        fi
        sleep 1
    done
    return 1
}

start_emulator() {
    local extra_args=("$@")
    if [ -n "${SG_PROXY:-}" ]; then
        extra_args+=(-http-proxy "$SG_PROXY")
    fi

    local gpu_mode="swiftshader_indirect"
    if [ -e /dev/dri/renderD128 ] || command -v nvidia-smi >/dev/null 2>&1; then
        gpu_mode="host"
        echo "🎮 Phát hiện GPU phần cứng! Kích hoạt -gpu host (giảm tải CPU tối đa, 60-120 FPS)."
    else
        echo "ℹ️ Máy chủ không có GPU vật lý — dùng swiftshader_indirect tối ưu 720x1600."
    fi

    rm -f /tmp/emulator.log
    nohup "$ANDROID_SDK_ROOT/emulator/emulator" -avd "$AVD_NAME" \
        -no-window \
        -no-audio \
        -no-boot-anim \
        -camera-back none \
        -camera-front none \
        -no-metrics \
        -netfast \
        -gpu "$gpu_mode" \
        -cores "$CPU_CORES" \
        -memory 3072 \
        -timezone Asia/Ho_Chi_Minh \
        "${extra_args[@]}" \
        > /tmp/emulator.log 2>&1 &
    EMU_PID=$!
    echo "Emulator PID: $EMU_PID (cores=$CPU_CORES, gpu=$gpu_mode)"
}

BOOTED_FROM_SNAPSHOT=0

if [ -f "$AVD_PATH/snapshots/$SNAPSHOT_NAME/snapshot.pb" ]; then
    echo "============================================================"
    echo "⚡ Khởi động SIÊU TỐC từ Quick Boot Snapshot ($SNAPSHOT_NAME)..."
    echo "============================================================"
    start_emulator -snapshot "$SNAPSHOT_NAME" -no-snapshot-save
    if wait_for_boot 45; then
        BOOTED_FROM_SNAPSHOT=1
    else
        echo "⚠️ Quick Boot Snapshot thất bại — chuyển sang Cold Boot sạch..."
        kill "$EMU_PID" 2>/dev/null || true
        sleep 2
        rm -f "$AVD_PATH/"*.lock 2>/dev/null || true
    fi
fi

if [ "$BOOTED_FROM_SNAPSHOT" -eq 0 ]; then
    echo "============================================================"
    echo "🚀 Khởi động Android Emulator (Cold Boot 720x1600 · ${CPU_CORES} vCPU KVM)..."
    echo "============================================================"
    start_emulator -no-snapshot-load
    if ! wait_for_boot 240; then
        echo "::error::Android không thể boot hoàn tất. Toàn bộ /tmp/emulator.log:"
        cat /tmp/emulator.log || true
        exit 1
    fi

    # Tinh chỉnh hiệu năng cao (tắt blur/animation nặng -> tăng FPS gấp 2-3 lần)
    adb shell settings put global stay_on_while_plugged_in 3 || true
    adb shell settings put system screen_off_timeout 2147483647 || true
    adb shell settings put global disable_window_blurs 1 || true
    adb shell settings put global window_animation_scale 0.0 || true
    adb shell settings put global transition_animation_scale 0.0 || true
    adb shell settings put global animator_duration_scale 0.0 || true
    adb shell locksettings set-disabled true || true
    adb shell wm dismiss-keyguard || true
    adb shell wm size 720x1600 || true
    adb shell wm density 320 || true
    adb shell input keyevent 3 || true
    sleep 2

    echo "💾 Lưu Quick Boot Snapshot '$SNAPSHOT_NAME' để lần chạy sau boot chỉ mất ~10 giây..."
    adb emu avd snapshot save "$SNAPSHOT_NAME" >/dev/null 2>&1 || true
fi

adb devices -l
