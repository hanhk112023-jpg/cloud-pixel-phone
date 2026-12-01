#!/usr/bin/env bash
# ==============================================================================
# Thiết lập IP Việt Nam / Singapore (VMess Xray-Core, WireGuard VPN hoặc HTTP Proxy)
# ==============================================================================
set -euo pipefail

SG_PROXY="${1:-${SG_PROXY:-}}"
WG_CONFIG_B64="${WG_CONFIG_B64:-}"
VMESS_JSON="${VMESS_JSON:-}"
APP_PORT="${PORT:-8080}"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "🇻🇳🇸🇬 Thiết lập IP khu vực cho Cloud Phone (VMess / WireGuard / Proxy)"
echo "============================================================"

# 1. Nếu có Secret VMESS_JSON (Shadowrocket JSON hoặc vmess://) -> kích hoạt ngay Xray-core qua Rust API!
if [ -n "$VMESS_JSON" ]; then
    echo "🚀 Phát hiện Secret VMESS_JSON — đang kích hoạt Xray VMess & gắn IP cho Android..."
    PAYLOAD=$(python3 -c 'import json,os; print(json.dumps({"config": os.environ["VMESS_JSON"]}))' 2>/dev/null || \
        node -e 'console.log(JSON.stringify({config: process.env.VMESS_JSON}))' 2>/dev/null || true)
    if [ -n "$PAYLOAD" ]; then
        curl -s -X POST "http://127.0.0.1:${APP_PORT}/api/vmess" \
            -H "Content-Type: application/json" \
            -d "$PAYLOAD" || true
        echo ""
    else
        # Fallback không cần python3/node bằng file JSON tạm
        ESC=$(printf '%s' "$VMESS_JSON" | sed 's/\\/\\\\/g; s/"/\\"/g' | tr '\n' ' ')
        curl -s -X POST "http://127.0.0.1:${APP_PORT}/api/vmess" \
            -H "Content-Type: application/json" \
            -d "{\"config\":\"${ESC}\"}" || true
        echo ""
    fi
fi

# 2. Nếu có cấu hình WireGuard (Secret WG_CONFIG_B64)
if [ -n "$WG_CONFIG_B64" ]; then
    echo "🔐 Phát hiện WG_CONFIG_B64 — đang kích hoạt WireGuard VPN..."
    $SUDO apt-get update -qq >/dev/null 2>&1 || true
    $SUDO apt-get install -y -qq --no-install-recommends wireguard-tools iproute2 openresolv >/dev/null 2>&1 || true
    $SUDO mkdir -p /etc/wireguard
    echo "$WG_CONFIG_B64" | base64 -d | $SUDO tee /etc/wireguard/wg0.conf >/dev/null
    $SUDO chmod 600 /etc/wireguard/wg0.conf
    $SUDO wg-quick up wg0 >/dev/null 2>&1 && echo "✅ WireGuard đã kết nối!" || true
fi

# 3. Nếu có HTTP Proxy thủ công (SG_PROXY) và chưa dùng VMess
if [ -n "$SG_PROXY" ] && [ -z "$VMESS_JSON" ] && command -v adb >/dev/null 2>&1; then
    if adb get-state 2>/dev/null | grep -q "device"; then
        echo "🌐 Đang gắn HTTP Proxy ($SG_PROXY) vào Android..."
        adb shell settings put global http_proxy "$SG_PROXY" || true
        echo "✅ Đã áp dụng Proxy lên Android!"
    fi
fi

# 4. Kiểm tra trạng thái Transparent Kernel Proxy (iptables -> Xray :12345) & in thông tin IP thực tế
if command -v iptables >/dev/null 2>&1 || [ -x /usr/sbin/iptables ]; then
    echo "🔍 Kiểm tra quy tắc Transparent Proxy (UG_XRAY):"
    $SUDO /usr/sbin/iptables -t nat -L UG_XRAY -n 2>/dev/null || $SUDO iptables -t nat -L UG_XRAY -n 2>/dev/null || echo "  (chưa có chain UG_XRAY)"
fi
grep -iE "xray|vmess|transparent|iptables|http_proxy" /tmp/rust_cloud_phone.log 2>/dev/null | tail -n 10 || true
curl -s -m 6 "http://127.0.0.1:${APP_PORT}/api/ip" || true
echo ""
