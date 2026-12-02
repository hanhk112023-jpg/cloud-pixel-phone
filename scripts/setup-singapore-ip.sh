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

# 1. Nếu có Secret VMESS_JSON (Shadowrocket JSON hoặc vmess://) -> kích hoạt ngay Xray-core qua Rust API (tự thử lại 3 lần)!
if [ -n "$VMESS_JSON" ]; then
    echo "🚀 Phát hiện Secret VMESS_JSON — đang kích hoạt Xray VMess & gắn IP cho Android..."
    PAYLOAD=$(python3 -c 'import json,os; print(json.dumps({"config": os.environ["VMESS_JSON"]}))' 2>/dev/null || \
        node -e 'console.log(JSON.stringify({config: process.env.VMESS_JSON}))' 2>/dev/null || true)
    if [ -z "$PAYLOAD" ]; then
        ESC=$(printf '%s' "$VMESS_JSON" | sed 's/\\/\\\\/g; s/"/\\"/g' | tr '\n' ' ')
        PAYLOAD="{\"config\":\"${ESC}\"}"
    fi
    for attempt in 1 2 3; do
        RESP=$(curl -sS --max-time 35 -X POST "http://127.0.0.1:${APP_PORT}/api/vmess" \
            -H "Content-Type: application/json" \
            -d "$PAYLOAD" 2>&1 || true)
        echo "   [Lần ${attempt}] ${RESP}"
        if echo "$RESP" | grep -q '"success":true'; then
            break
        fi
        sleep 2
    done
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

# 3. Nếu có HTTP/SOCKS Proxy thủ công (SG_PROXY) và chưa dùng VMess -> kích hoạt qua /api/proxy (Transparent Kernel DNAT)
if [ -n "$SG_PROXY" ] && [ -z "$VMESS_JSON" ]; then
    echo "🌐 Đang kiểm tra & kích hoạt Transparent Proxy ($SG_PROXY) qua Rust API..."
    curl -s -X POST "http://127.0.0.1:${APP_PORT}/api/proxy" \
        -H "Content-Type: application/json" \
        -d "{\"proxy\":\"${SG_PROXY}\"}" || true
    echo ""
fi

# 4. Đảm bảo Transparent Kernel Proxy (iptables DNAT -> Xray :12345 + chặn QUIC UDP/443) luôn bật cho Redroid Docker!
if [ -n "$VMESS_JSON" ] && docker ps --format '{{.Names}}' 2>/dev/null | grep -qx "ugcloud-android"; then
    VMESS_HOST=$(python3 -c 'import json,os; d=json.loads(os.environ["VMESS_JSON"]); print(d.get("host") or d.get("add") or "")' 2>/dev/null || true)
    GW_IP=$(ip -4 addr show docker0 2>/dev/null | awk '/inet /{split($2,a,"/"); print a[1]; exit}')
    [ -z "$GW_IP" ] && GW_IP="172.17.0.1"
    IPT=$($SUDO which iptables 2>/dev/null || echo "/usr/sbin/iptables")
    if [ -x "$IPT" ]; then
        $SUDO "$IPT" -t nat -N UG_XRAY 2>/dev/null || true
        $SUDO "$IPT" -t nat -F UG_XRAY
        for net in 0.0.0.0/8 10.0.0.0/8 127.0.0.0/8 169.254.0.0/16 172.16.0.0/12 192.168.0.0/16 224.0.0.0/4 240.0.0.0/4; do
            $SUDO "$IPT" -t nat -A UG_XRAY -d "$net" -j RETURN
        done
        if [ -n "$VMESS_HOST" ]; then
            VMESS_IP="$VMESS_HOST"
            if ! echo "$VMESS_IP" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$'; then
                VMESS_IP=$(getent ahostsv4 "$VMESS_HOST" 2>/dev/null | awk '{print $1; exit}' || true)
            fi
            [ -n "$VMESS_IP" ] && $SUDO "$IPT" -t nat -A UG_XRAY -d "${VMESS_IP}/32" -j RETURN
        fi
        $SUDO "$IPT" -t nat -A UG_XRAY -p tcp -j DNAT --to-destination "${GW_IP}:12345"
        while $SUDO "$IPT" -t nat -D PREROUTING -s 172.17.0.0/16 -p tcp -j UG_XRAY 2>/dev/null; do :; done
        $SUDO "$IPT" -t nat -I PREROUTING 1 -s 172.17.0.0/16 -p tcp -j UG_XRAY
        $SUDO "$IPT" -C INPUT -s 172.17.0.0/16 -p tcp --dport 12345 -j ACCEPT 2>/dev/null || \
            $SUDO "$IPT" -I INPUT 1 -s 172.17.0.0/16 -p tcp --dport 12345 -j ACCEPT || true
        $SUDO "$IPT" -C FORWARD -s 172.17.0.0/16 -p udp --dport 443 -j REJECT --reject-with icmp-port-unreachable 2>/dev/null || \
            $SUDO "$IPT" -I FORWARD 1 -s 172.17.0.0/16 -p udp --dport 443 -j REJECT --reject-with icmp-port-unreachable || true
        adb shell settings put global http_proxy :0 >/dev/null 2>&1 || true
        echo "✅ Đã áp dụng Transparent Kernel Proxy (iptables DNAT -> ${GW_IP}:12345 + chặn QUIC) & xóa http_proxy :0!"
        $SUDO "$IPT" -t nat -L UG_XRAY -n || true
    fi
fi

grep -iE "xray|vmess|transparent|iptables|http_proxy" /tmp/rust_cloud_phone.log 2>/dev/null | tail -n 10 || true
curl -s -m 6 "http://127.0.0.1:${APP_PORT}/api/ip" || true
echo ""
