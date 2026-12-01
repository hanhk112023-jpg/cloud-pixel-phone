#!/usr/bin/env bash
# ==============================================================================
# Cloud Pixel Phone (Rust Engine) — VN Ultra-Low-Latency Launcher & CF QUIC Tunnel
# ==============================================================================
set -euo pipefail

REPO_DIR="${GITHUB_WORKSPACE:-$(pwd)}"
SUMMARY="${GITHUB_STEP_SUMMARY:-/dev/null}"
APP_PORT="${PORT:-8080}"
SCRCPY_VERSION="3.1"
SCRCPY_JAR="/usr/local/share/scrcpy/scrcpy-server-v${SCRCPY_VERSION}"
BIN_PATH="$REPO_DIR/target/release/cloud-pixel-phone"

echo "============================================================"
echo "⚡ [1/4] Tối ưu hóa mạng nhân Linux cho đường truyền IP Việt Nam"
echo "============================================================"
# Giảm buffer TCP outbound để ngăn phình độ trễ (bufferbloat) trên tuyến quốc tế VN
sudo sysctl -w net.core.default_qdisc=fq 2>/dev/null || true
sudo sysctl -w net.ipv4.tcp_congestion_control=bbr 2>/dev/null || true
sudo sysctl -w net.ipv4.tcp_notsent_lowat=16384 2>/dev/null || true
sudo sysctl -w net.ipv4.tcp_low_latency=1 2>/dev/null || true

echo "============================================================"
echo "📦 [2/4] Chuẩn bị Scrcpy Server v${SCRCPY_VERSION} & Rust Binary"
echo "============================================================"
if [ ! -f "$SCRCPY_JAR" ]; then
    sudo mkdir -p /usr/local/share/scrcpy
    sudo curl -fsSL -o "$SCRCPY_JAR" \
        "https://github.com/Genymobile/scrcpy/releases/download/v${SCRCPY_VERSION}/scrcpy-server-v${SCRCPY_VERSION}"
    echo "✅ Đã tải scrcpy-server v${SCRCPY_VERSION}"
fi

if [ ! -x "$BIN_PATH" ]; then
    echo "🔨 Đang biên dịch Cloud Pixel Phone Rust (release)..."
    (cd "$REPO_DIR" && cargo build --release)
fi

echo "============================================================"
echo "🚀 [3/4] Khởi chạy Rust Ultra-Low-Latency Engine (Port ${APP_PORT})"
echo "============================================================"
pkill -f "cloud-pixel-phone" 2>/dev/null || true
sleep 0.5

export HOST="0.0.0.0"
export PORT="$APP_PORT"
export SCRCPY_SERVER_PATH="$SCRCPY_JAR"
export SCRCPY_VERSION="$SCRCPY_VERSION"
export WEB_DIR="$REPO_DIR/web"
export DEVICE_LABEL="${DEVICE_MODEL:-Google Pixel 10 Pro}"
export SERVER_NODE="${SERVER_NODE:-VN-Edge · Cloudflare QUIC}"

nohup "$BIN_PATH" > /tmp/rust_cloud_phone.log 2>&1 &
RUST_PID=$!

for _ in $(seq 1 20); do
    if curl -sf "http://127.0.0.1:${APP_PORT}/api/ping" >/dev/null 2>&1; then
        echo "✅ Rust Cloud Phone Engine đã sẵn sàng (PID: ${RUST_PID}, Port: ${APP_PORT})!"
        break
    fi
    sleep 0.5
done

echo "============================================================"
echo "🌐 [4/4] Khởi động Cloudflare Quick Tunnel (QUIC ưu tiên cho IP VN)"
echo "============================================================"
if [ ! -x /usr/local/bin/cloudflared ]; then
    sudo curl -fsSL -o /usr/local/bin/cloudflared \
        https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64
    sudo chmod +x /usr/local/bin/cloudflared
fi

start_tunnel() {
    local proto="$1"
    rm -f /tmp/cloudflared.log
    pkill -f "cloudflared tunnel" 2>/dev/null || true
    nohup /usr/local/bin/cloudflared tunnel \
        --url "http://127.0.0.1:${APP_PORT}" \
        --no-autoupdate \
        --protocol "$proto" \
        --edge-ip-version auto \
        > /tmp/cloudflared.log 2>&1 &

    local url=""
    for _ in $(seq 1 20); do
        url=$(grep -oE 'https://[a-zA-Z0-9-]+\.trycloudflare\.com' /tmp/cloudflared.log | head -1 || true)
        [ -n "$url" ] && break
        sleep 1.5
    done
    echo "$url"
}

# Ưu tiên QUIC (UDP/HTTP3) để loại bỏ TCP Head-of-Line blocking khi mạng VN rớt gói
TUNNEL_URL=$(start_tunnel "quic")
TUNNEL_PROTO="QUIC (UDP/HTTP3)"

if [ -z "$TUNNEL_URL" ]; then
    echo "⚠️ UDP/QUIC bị chặn trên runner, tự động chuyển sang HTTP/2..."
    TUNNEL_URL=$(start_tunnel "http2")
    TUNNEL_PROTO="HTTP/2"
fi

if [ -z "$TUNNEL_URL" ]; then
    echo "::error::Không thể tạo Cloudflare Tunnel! Chi tiết log:"
    cat /tmp/cloudflared.log || true
    exit 1
fi

echo "============================================================"
echo "🎉 CLOUD PIXEL PHONE (RUST ENGINE) ĐÃ TRỰC TUYẾN!"
echo "🔗 Link Web UGPhone: $TUNNEL_URL"
echo "⚡ Giao thức Tunnel: $TUNNEL_PROTO"
echo "============================================================"

echo "$TUNNEL_URL" > /tmp/cloud_phone_url.txt

cat << EOF >> "$SUMMARY"
# 📱 UGPixel Cloud Phone — Rust Ultra-Low-Latency Engine

### 🌐 [BẤM VÀO ĐÂY ĐỂ MỞ GIAO DIỆN WEB KIỂU UGPHONE]($TUNNEL_URL)
> **Link truy cập:** \`$TUNNEL_URL\`

---

### ⚡ Thông Số Tối Ưu Độ Trễ Việt Nam:
- **Backend:** Rust (Tokio + Axum) zero-copy binary WebSocket (\`TCP_NODELAY\` + Linux BBR)
- **Video Stream:** Scrcpy v${SCRCPY_VERSION} H.264 60 FPS -> WebCodecs GPU 0-Buffer (tự động fallback Rust SIMD TurboJPEG)
- **Điều khiển:** Gói nhị phân 9-byte gửi thẳng \`InputManager\` (<1ms), gom điểm chạm 12ms, hỗ trợ dán tiếng Việt có dấu Unicode
- **Cloudflare Tunnel:** ${TUNNEL_PROTO} (không qua Nginx trung gian)
- **Giao diện Web:** Phong cách **UGPhone Web** (thanh công cụ bên phải, Auto-Click AFK, APK Center, ADB Shell, biểu đồ Ping VN trực tiếp)
EOF

if [ -n "${GITHUB_TOKEN:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
    curl -s -X PATCH \
        -H "Authorization: token ${GITHUB_TOKEN}" \
        -H "Accept: application/vnd.github.v3+json" \
        "https://api.github.com/repos/${GITHUB_REPOSITORY}" \
        -d "{\"homepage\": \"$TUNNEL_URL\"}" > /dev/null 2>&1 || true

    git config user.name "github-actions[bot]"
    git config user.email "github-actions[bot]@users.noreply.github.com"
    git branch -D live 2>/dev/null || true
    git checkout --orphan live 2>/dev/null || true
    echo "$TUNNEL_URL" > url.txt
    git add url.txt
    git commit -m "chore: live rust cloud phone at $TUNNEL_URL" || true
    git push -f origin live || true
    git checkout -f main || true
fi

if [ -n "${TELEGRAM_BOT_TOKEN:-}" ] && [ -n "${TELEGRAM_CHAT_ID:-}" ]; then
    MSG="📱 *UGPixel Cloud Phone (Rust Engine) Đã Sẵn Sàng\!*%0A%0A🌐 *Link Web UGPhone:*%0A$TUNNEL_URL%0A%0A⚡ _Rust H\.264 60FPS · VN Low\-Latency · ${TUNNEL_PROTO}_"
    curl -s -X POST "https://api.telegram.org/bot${TELEGRAM_BOT_TOKEN}/sendMessage" \
        -d "chat_id=${TELEGRAM_CHAT_ID}" \
        -d "text=${MSG}" \
        -d "parse_mode=MarkdownV2" >/dev/null 2>&1 || true
fi
