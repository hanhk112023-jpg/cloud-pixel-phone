#!/usr/bin/env bash
# ==============================================================================
# Heartbeat & Keep-Alive Monitor for Rust Cloud Phone Engine + Android Emulator
# ==============================================================================
set -euo pipefail

MINUTES="${1:-300}"
APP_PORT="${PORT:-8080}"
SECONDS_TOTAL=$((MINUTES * 60))
START_TIME=$(date +%s)
END_TIME=$((START_TIME + SECONDS_TOTAL))

echo "============================================================"
echo "⏱️ Duy trì UGPixel Cloud Phone (Rust) hoạt động trong $MINUTES phút..."
echo "============================================================"

URL="$(cat /tmp/cloud_phone_url.txt 2>/dev/null || echo 'Chưa rõ URL')"

while true; do
    CURRENT_TIME=$(date +%s)
    REMAINING=$((END_TIME - CURRENT_TIME))

    if [ "$REMAINING" -le 0 ]; then
        echo "⏰ Đã hết thời lượng $MINUTES phút theo yêu cầu. Đang đóng phiên làm việc..."
        break
    fi

    REM_MIN=$((REMAINING / 60))
    REM_SEC=$((REMAINING % 60))
    MEM_INFO=$(free -m | awk '/Mem:/ {print $3"MB / "$2"MB"}')
    CPU_LOAD=$(uptime | awk -F'load average:' '{ print $2 }')

    RUST_OK="OFFLINE"
    if curl -sf "http://127.0.0.1:${APP_PORT}/api/ping" >/dev/null 2>&1; then
        RUST_OK="ONLINE"
    fi

    echo "💓 [Heartbeat] Còn lại: ${REM_MIN}p ${REM_SEC}s | Rust: $RUST_OK | RAM: $MEM_INFO | Load:$CPU_LOAD | Web: $URL"

    if ! adb shell getprop sys.boot_completed >/dev/null 2>&1; then
        echo "⚠️ Mất kết nối ADB với emulator, đang thử khôi phục..."
        adb reconnect || true
    fi

    sleep 60
done

echo "🏁 Phiên Cloud Phone kết thúc an toàn."
