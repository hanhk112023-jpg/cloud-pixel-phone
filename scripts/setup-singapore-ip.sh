#!/usr/bin/env bash
# ==============================================================================
# Thiết lập IP Singapore (WireGuard VPN SG hoặc HTTP Proxy SG) cho Cloud Phone
# ==============================================================================
set -euo pipefail

SG_PROXY="${1:-${SG_PROXY:-}}"
WG_CONFIG_B64="${WG_CONFIG_B64:-}"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "🇸🇬 Kiểm tra & thiết lập IP khu vực cho Cloud Phone"
echo "============================================================"

# 1. Nếu có cấu hình WireGuard Singapore (Secret WG_CONFIG_B64) -> đổi toàn bộ lưu lượng sang IP Singapore!
if [ -n "$WG_CONFIG_B64" ]; then
    echo "🔐 Phát hiện WG_CONFIG_B64 — đang kích hoạt WireGuard Singapore VPN..."
    $SUDO apt-get update -qq >/dev/null 2>&1 || true
    $SUDO apt-get install -y -qq --no-install-recommends wireguard-tools iproute2 openresolv >/dev/null 2>&1 || true
    $SUDO mkdir -p /etc/wireguard
    echo "$WG_CONFIG_B64" | base64 -d | $SUDO tee /etc/wireguard/wg0.conf >/dev/null
    $SUDO chmod 600 /etc/wireguard/wg0.conf
    if $SUDO wg-quick up wg0 >/dev/null 2>&1; then
        echo "✅ Đã kết nối WireGuard Singapore VPN thành công!"
    else
        echo "⚠️ Không thể bật WireGuard kernel (tiếp tục dùng mạng mặc định)."
    fi
fi

# 2. Nếu có SG_PROXY (host:port) -> gắn trực tiếp lên hệ thống Android
if [ -n "$SG_PROXY" ] && command -v adb >/dev/null 2>&1; then
    if adb get-state 2>/dev/null | grep -q "device"; then
        echo "🌐 Đang gắn Proxy Singapore ($SG_PROXY) vào Android..."
        adb shell settings put global http_proxy "$SG_PROXY" || true
        echo "✅ Đã áp dụng Proxy Singapore lên Android!"
    fi
fi

# 3. In thông tin IP thực tế hiện tại
IP_JSON=$(curl -s -m 5 https://ipinfo.io/json || true)
CUR_IP=$(echo "$IP_JSON" | grep -oE '"ip": *"[^"]+"' | cut -d'"' -f4 || echo "unknown")
CUR_COUNTRY=$(echo "$IP_JSON" | grep -oE '"country": *"[^"]+"' | cut -d'"' -f4 || echo "??")
CUR_CITY=$(echo "$IP_JSON" | grep -oE '"city": *"[^"]+"' | cut -d'"' -f4 || echo "")
echo "📍 IP hiện tại của máy chủ: ${CUR_IP} (${CUR_COUNTRY} ${CUR_CITY})"
if [ "$CUR_COUNTRY" != "SG" ] && [ -z "$SG_PROXY" ] && [ -z "$WG_CONFIG_B64" ]; then
    echo "ℹ️ Lưu ý: GitHub Actions miễn phí đặt máy chủ tại Mỹ (US ~220-290ms từ VN)."
    echo "   Để có IP Singapore thật & Ping chỉ 25-35ms: dùng VPS Singapore (chạy ./scripts/deploy-singapore-vps.sh)"
    echo "   hoặc nhập SG_PROXY / Secret WG_CONFIG_B64 khi chạy workflow!"
fi
