#!/usr/bin/env bash
# ==============================================================================
# Heartbeat, Keep-Alive & Periodic Auto-Backup (mỗi 45 phút) cho Debian Cloud Phone
# ==============================================================================
set -euo pipefail

MINUTES="${1:-300}"
APP_PORT="${PORT:-8080}"
REPO_DIR="${GITHUB_WORKSPACE:-$(pwd)}"
SECONDS_TOTAL=$((MINUTES * 60))
START_TIME=$(date +%s)
END_TIME=$((START_TIME + SECONDS_TOTAL))
LAST_BACKUP_TIME=$START_TIME
AUTO_BACKUP_INTERVAL=2700 # 45 phút tự sao lưu 1 lần

echo "============================================================"
echo "⏱️ Duy trì UGPixel Cloud Phone (Debian + Rust) trong $MINUTES phút..."
echo "💾 Tự động sao lưu định kỳ mỗi 45 phút & trước khi tắt phiên"
echo "============================================================"

URL="$(cat /tmp/cloud_phone_url.txt 2>/dev/null || echo 'Chưa rõ URL')"

while true; do
    CURRENT_TIME=$(date +%s)
    REMAINING=$((END_TIME - CURRENT_TIME))

    if [ "$REMAINING" -le 0 ]; then
        echo "⏰ Hết thời lượng $MINUTES phút — tiến hành sao lưu cuối phiên..."
        bash "$REPO_DIR/scripts/backup-data.sh" "Auto Backup cuối phiên" || true
        break
    fi

    # Tự động sao lưu định kỳ mỗi 45 phút
    if [ $((CURRENT_TIME - LAST_BACKUP_TIME)) -ge "$AUTO_BACKUP_INTERVAL" ]; then
        echo "💾 Đến chu kỳ sao lưu định kỳ 45 phút..."
        bash "$REPO_DIR/scripts/backup-data.sh" "Auto Backup định kỳ" || true
        LAST_BACKUP_TIME=$CURRENT_TIME
    fi

    REM_MIN=$((REMAINING / 60))
    REM_SEC=$((REMAINING % 60))
    MEM_INFO=$(free -m | awk '/Mem:/ {print $3"MB / "$2"MB"}')
    CPU_LOAD=$(uptime | awk -F'load average:' '{ print $2 }')

    RUST_OK="OFFLINE"
    if curl -sf "http://127.0.0.1:${APP_PORT}/api/ping" >/dev/null 2>&1; then
        RUST_OK="ONLINE"
    fi

    echo "💓 [Heartbeat] Còn: ${REM_MIN}p ${REM_SEC}s | Rust: $RUST_OK | RAM: $MEM_INFO | Load:$CPU_LOAD | Web: $URL"

    if ! adb shell getprop sys.boot_completed >/dev/null 2>&1; then
        echo "⚠️ Mất kết nối ADB với emulator, đang thử khôi phục..."
        adb reconnect || true
        adb connect 127.0.0.1:5555 >/dev/null 2>&1 || true
    fi

    # Tự giám sát IP Việt Nam (VMESS_JSON): nếu Xray chưa bật hoặc rớt, tự kích hoạt lại ngay!
    if [ -n "${VMESS_JSON:-}" ] && [ "$RUST_OK" = "ONLINE" ]; then
        IP_JSON=$(curl -sS --max-time 6 "http://127.0.0.1:${APP_PORT}/api/ip" 2>/dev/null || true)
        if ! echo "$IP_JSON" | grep -q '"xray_active":true'; then
            echo "⚠️ Phát hiện Xray VMess chưa bật — tự động kích hoạt lại Transparent VN IP..."
            bash "$REPO_DIR/scripts/setup-singapore-ip.sh" "${SG_PROXY:-}" || true
        fi
    fi

    sleep 60
done

echo "🏁 Phiên Cloud Phone kết thúc an toàn."
