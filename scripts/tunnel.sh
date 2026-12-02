#!/usr/bin/env bash
# ==============================================================================
# Cloud Pixel Phone (Rust Engine · Debian 12) — VN Low-Latency Launcher & QUIC Tunnel
# ==============================================================================
set -euo pipefail

REPO_DIR="${GITHUB_WORKSPACE:-$(pwd)}"
SUMMARY="${GITHUB_STEP_SUMMARY:-/dev/null}"
APP_PORT="${PORT:-8080}"
BACKUP_DIR="${BACKUP_DIR:-/data/backups}"
SCRCPY_VERSION="3.1"
SCRCPY_JAR="/usr/local/share/scrcpy/scrcpy-server-v${SCRCPY_VERSION}"
BIN_PATH="$REPO_DIR/target/release/cloud-pixel-phone"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

mkdir -p "$BACKUP_DIR"

echo "============================================================"
echo "⚡ [1/4] Tối ưu hóa mạng nhân Debian Linux cho IP Việt Nam"
echo "============================================================"
$SUDO sysctl -w net.core.default_qdisc=fq 2>/dev/null || true
$SUDO sysctl -w net.ipv4.tcp_congestion_control=bbr 2>/dev/null || true
$SUDO sysctl -w net.ipv4.tcp_notsent_lowat=16384 2>/dev/null || true
$SUDO sysctl -w net.ipv4.tcp_low_latency=1 2>/dev/null || true

echo "============================================================"
echo "📦 [2/4] Chuẩn bị Scrcpy Server v${SCRCPY_VERSION} & Rust Binary"
echo "============================================================"
if [ ! -f "$SCRCPY_JAR" ]; then
    $SUDO mkdir -p /usr/local/share/scrcpy
    $SUDO curl -fsSL -o "$SCRCPY_JAR" \
        "https://github.com/Genymobile/scrcpy/releases/download/v${SCRCPY_VERSION}/scrcpy-server-v${SCRCPY_VERSION}"
    echo "✅ Đã tải scrcpy-server v${SCRCPY_VERSION}"
fi

if [ ! -x "$BIN_PATH" ]; then
    echo "🔨 Đang biên dịch Cloud Pixel Phone Rust (release) trên Debian..."
    (cd "$REPO_DIR" && cargo build --release)
fi

echo "============================================================"
echo "🚀 [3/4] Khởi chạy Rust Ultra-Low-Latency Engine (Port ${APP_PORT})"
echo "============================================================"
pkill -f "cloud-pixel-phone" 2>/dev/null || true
sleep 0.5

export HOST="0.0.0.0"
export PORT="$APP_PORT"
export BACKUP_DIR="$BACKUP_DIR"
export SCRCPY_SERVER_PATH="$SCRCPY_JAR"
export SCRCPY_VERSION="$SCRCPY_VERSION"
export WEB_DIR="$REPO_DIR/web"
export DEVICE_LABEL="${DEVICE_MODEL:-Redmi K30 Pro · Android 10}"
export SERVER_NODE="${SERVER_NODE:-Redroid AOSP 10 · Rust VN-Edge}"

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
    CF_ARCH="amd64"
    case "$(uname -m)" in aarch64|arm64) CF_ARCH="arm64" ;; esac
    $SUDO curl -fsSL -o /usr/local/bin/cloudflared \
        "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-${CF_ARCH}"
    $SUDO chmod +x /usr/local/bin/cloudflared
fi

start_tunnel() {
    local proto="$1"
    local checks="${2:-20}"
    rm -f /tmp/cloudflared.log
    pkill -f "cloudflared tunnel" 2>/dev/null || true
    nohup /usr/local/bin/cloudflared tunnel \
        --url "http://127.0.0.1:${APP_PORT}" \
        --no-autoupdate \
        --protocol "$proto" \
        --edge-ip-version auto \
        > /tmp/cloudflared.log 2>&1 &

    local url=""
    for _ in $(seq 1 "$checks"); do
        url=$(grep -oE 'https://[a-zA-Z0-9-]+\.trycloudflare\.com' /tmp/cloudflared.log | head -1 || true)
        [ -n "$url" ] && break
        sleep 1
    done
    echo "$url"
}

# Thử QUIC nhanh trong 7 giây, sau đó HTTP/2 và tự động thử lại nếu Cloudflare trả về 429 rate-limit!
TUNNEL_URL=""
TUNNEL_PROTO="QUIC (UDP/HTTP3)"
for attempt in 1 2 3 4; do
    if [ "$attempt" -eq 1 ]; then
        TUNNEL_URL=$(start_tunnel "quic" 8)
        TUNNEL_PROTO="QUIC (UDP/HTTP3)"
    fi
    if [ -z "$TUNNEL_URL" ]; then
        echo "ℹ️ [Lần ${attempt}/4] Khởi tạo Cloudflare Tunnel HTTP/2..."
        TUNNEL_URL=$(start_tunnel "http2" 16)
        TUNNEL_PROTO="HTTP/2"
    fi
    [ -n "$TUNNEL_URL" ] && break
    if grep -q "429" /tmp/cloudflared.log 2>/dev/null; then
        echo "⚠️ Cloudflare Quick Tunnel tạm giới hạn 429 — chờ $((attempt * 8))s rồi thử lại..."
        sleep $((attempt * 8))
    else
        sleep 4
    fi
done

# Fallback sang localhost.run HTTPS nếu Cloudflare vẫn trả về 429 kéo dài
if [ -z "$TUNNEL_URL" ] && command -v ssh >/dev/null 2>&1; then
    echo "ℹ️ Chuyển sang dự phòng HTTPS Tunnel (localhost.run)..."
    rm -f /tmp/lhr_tunnel.log
    nohup ssh -o StrictHostKeyChecking=no -o ServerAliveInterval=30 -R 80:127.0.0.1:${APP_PORT} nokey@localhost.run > /tmp/lhr_tunnel.log 2>&1 &
    for _ in $(seq 1 15); do
        TUNNEL_URL=$(grep -oE 'https://[a-zA-Z0-9-]+\.lhr\.life' /tmp/lhr_tunnel.log | head -1 || true)
        [ -n "$TUNNEL_URL" ] && break
        sleep 1
    done
    TUNNEL_PROTO="HTTPS (localhost.run Fallback)"
fi

if [ -z "$TUNNEL_URL" ]; then
    echo "::error::Không thể tạo Cloudflare Tunnel! Chi tiết log:"
    cat /tmp/cloudflared.log || true
    exit 1
fi

echo "============================================================"
echo "🎉 UGPIXEL CLOUD PHONE (DEBIAN 12 + RUST) ĐÃ TRỰC TUYẾN!"
echo "🔗 Link Web UGPhone: $TUNNEL_URL"
echo "⚡ Giao thức Tunnel: $TUNNEL_PROTO"
echo "============================================================"

echo "$TUNNEL_URL" > /tmp/cloud_phone_url.txt

cat << EOF >> "$SUMMARY"
# 📱 UGPixel Cloud Phone — Debian 12 + Rust Engine (24/7)

### 🌐 [BẤM VÀO ĐÂY ĐỂ MỞ GIAO DIỆN WEB KIỂU UGPHONE]($TUNNEL_URL)
> **Link truy cập:** \`$TUNNEL_URL\`

---

### ⚡ Thông Số Hệ Thống:
- **Hệ điều hành máy chủ:** Debian GNU/Linux 12 (Bookworm Slim)
- **Backend:** Rust (Tokio + Axum) zero-copy binary WebSocket (\`TCP_NODELAY\` + BBR)
- **Video Stream:** Scrcpy v${SCRCPY_VERSION} H.264 60 FPS -> WebCodecs GPU 0-Buffer (fallback Rust SIMD TurboJPEG)
- **Sao lưu dữ liệu:** Tự động đồng bộ APK & \`/sdcard\` qua GitHub Release \`backup-latest\` + quản lý trực tiếp trên Web UI
- **Cloudflare Tunnel:** ${TUNNEL_PROTO}
- **Ứng dụng iOS (.ipa):** Tải \`UGPixelCloud.ipa\` tại mục **Releases** (tự động lấy link mới nhất từ nhánh \`live\`)
EOF

# Cập nhật trang chủ Repo & nhánh `live/url.txt` hoàn toàn bằng GitHub REST API (không phụ thuộc .git cục bộ!)
if [ -n "${GITHUB_TOKEN:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
    curl -s -X PATCH \
        -H "Authorization: token ${GITHUB_TOKEN}" \
        -H "Accept: application/vnd.github.v3+json" \
        "https://api.github.com/repos/${GITHUB_REPOSITORY}" \
        -d "{\"homepage\": \"$TUNNEL_URL\"}" > /dev/null 2>&1 || true

    LIVE_B64=$(printf '%s\n' "$TUNNEL_URL" | base64 | tr -d '\n')
    LIVE_SHA=$(curl -s -H "Authorization: token ${GITHUB_TOKEN}" \
        "https://api.github.com/repos/${GITHUB_REPOSITORY}/contents/url.txt?ref=live" | \
        grep -m1 '"sha":' | sed -E 's/.*"sha": *"([^"]+)".*/\1/' || true)

    if [ -n "$LIVE_SHA" ]; then
        curl -s -X PUT \
            -H "Authorization: token ${GITHUB_TOKEN}" \
            -H "Accept: application/vnd.github+json" \
            "https://api.github.com/repos/${GITHUB_REPOSITORY}/contents/url.txt" \
            -d "{\"message\":\"chore: live debian rust cloud phone at ${TUNNEL_URL}\",\"content\":\"${LIVE_B64}\",\"sha\":\"${LIVE_SHA}\",\"branch\":\"live\"}" \
            >/dev/null 2>&1 && echo "✅ Đã cập nhật nhánh live/url.txt qua GitHub API!" || true
    else
        # Tạo nhánh live bằng thư mục git tạm trong /tmp nếu chưa tồn tại
        (
            TMP_LIVE="/tmp/ug_live_repo"
            rm -rf "$TMP_LIVE" && mkdir -p "$TMP_LIVE" && cd "$TMP_LIVE"
            git init -q
            git config user.name "github-actions[bot]"
            git config user.email "github-actions[bot]@users.noreply.github.com"
            git checkout -q --orphan live
            printf '%s\n' "$TUNNEL_URL" > url.txt
            git add url.txt
            git commit -q -m "chore: live debian rust cloud phone at ${TUNNEL_URL}"
            git push -qf "https://x-access-token:${GITHUB_TOKEN}@github.com/${GITHUB_REPOSITORY}.git" live
        ) >/dev/null 2>&1 || true
    fi
fi

if [ -n "${TELEGRAM_BOT_TOKEN:-}" ] && [ -n "${TELEGRAM_CHAT_ID:-}" ]; then
    MSG="📱 *UGPixel Cloud Phone \(Debian 12 \+ Rust 24\/7\) Đã Sẵn Sàng\!*%0A%0A🌐 *Link Web UGPhone:*%0A$TUNNEL_URL%0A%0A⚡ _H\.264 60FPS · Auto Backup · ${TUNNEL_PROTO}_"
    curl -s -X POST "https://api.telegram.org/bot${TELEGRAM_BOT_TOKEN}/sendMessage" \
        -d "chat_id=${TELEGRAM_CHAT_ID}" \
        -d "text=${MSG}" \
        -d "parse_mode=MarkdownV2" >/dev/null 2>&1 || true
fi
