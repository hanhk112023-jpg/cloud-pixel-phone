#!/usr/bin/env bash
# ==============================================================================
# Cài đặt chế độ CHẠY 24/7 TUYỆT ĐỐI trên VPS Debian 12/13 (systemd + Auto-Backup)
# Không giới hạn 6 tiếng · Tự khởi động lại khi lỗi/reboot · Ping IP VN chỉ 12-28ms
# ==============================================================================
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_PORT="${PORT:-8080}"
BACKUP_DIR="${BACKUP_DIR:-/data/backups}"
CF_TUNNEL_TOKEN="${CF_TUNNEL_TOKEN:-}"
SUDO=""
[ "$(id -u)" -ne 0 ] && SUDO="sudo"

echo "============================================================"
echo "♾️ Cài đặt UGPixel Cloud Phone chạy 24/7 bằng systemd trên Debian"
echo "============================================================"

bash "$REPO_DIR/scripts/setup-debian.sh"
$SUDO mkdir -p "$BACKUP_DIR"

echo "🦀 Biên dịch bản Release tối ưu..."
cd "$REPO_DIR"
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release
$SUDO cp -f "$REPO_DIR/target/release/cloud-pixel-phone" /usr/local/bin/cloud-pixel-phone
$SUDO chmod +x /usr/local/bin/cloud-pixel-phone

# 1. Service chính: Rust Cloud Phone Engine (Restart=always 24/7)
$SUDO tee /etc/systemd/system/ugpixel-cloud.service >/dev/null << EOF
[Unit]
Description=UGPixel Cloud Phone 24/7 Rust Engine (Debian)
After=network-online.target docker.service
Wants=network-online.target

[Service]
Type=simple
WorkingDirectory=${REPO_DIR}
Environment=HOST=0.0.0.0
Environment=PORT=${APP_PORT}
Environment=BACKUP_DIR=${BACKUP_DIR}
Environment=SCRCPY_SERVER_PATH=/usr/local/share/scrcpy/scrcpy-server-v3.1
Environment=SCRCPY_VERSION=3.1
Environment=WEB_DIR=${REPO_DIR}/web
Environment=SERVER_NODE=Debian 12 · 24/7 Direct BBR
ExecStart=/usr/local/bin/cloud-pixel-phone
Restart=always
RestartSec=3
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
EOF

# 2. Timer tự động sao lưu mỗi 6 tiếng
$SUDO tee /etc/systemd/system/ugpixel-backup.service >/dev/null << EOF
[Unit]
Description=UGPixel Cloud Phone Auto Backup (APK + /sdcard)
After=ugpixel-cloud.service

[Service]
Type=oneshot
Environment=PORT=${APP_PORT}
Environment=BACKUP_DIR=${BACKUP_DIR}
ExecStart=/usr/bin/env bash ${REPO_DIR}/scripts/backup-data.sh "Auto Backup 24/7 VPS"
EOF

$SUDO tee /etc/systemd/system/ugpixel-backup.timer >/dev/null << 'EOF'
[Unit]
Description=Run UGPixel Cloud Phone Auto Backup every 6 hours

[Timer]
OnBootSec=15min
OnUnitActiveSec=6h
Persistent=true

[Install]
WantedBy=timers.target
EOF

# 3. Tùy chọn: Service Cloudflare Named Tunnel cố định tên miền 24/7 (nếu truyền CF_TUNNEL_TOKEN)
if [ -n "$CF_TUNNEL_TOKEN" ]; then
    if [ ! -x /usr/local/bin/cloudflared ]; then
        $SUDO curl -fsSL -o /usr/local/bin/cloudflared \
            https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64
        $SUDO chmod +x /usr/local/bin/cloudflared
    fi
    $SUDO tee /etc/systemd/system/ugpixel-tunnel.service >/dev/null << EOF
[Unit]
Description=UGPixel Cloudflared QUIC 24/7 Tunnel
After=network-online.target ugpixel-cloud.service

[Service]
Type=simple
ExecStart=/usr/local/bin/cloudflared tunnel --no-autoupdate --protocol quic run --token ${CF_TUNNEL_TOKEN}
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
EOF
    $SUDO systemctl enable --now ugpixel-tunnel.service
fi

$SUDO systemctl daemon-reload
$SUDO systemctl enable --now ugpixel-cloud.service
$SUDO systemctl enable --now ugpixel-backup.timer

echo "============================================================"
echo "✅ ĐÃ BẬT CHẾ ĐỘ CHẠY 24/7 THÀNH CÔNG TRÊN DEBIAN!"
echo "🌐 Truy cập: http://$(hostname -I | awk '{print $1}'):${APP_PORT}"
echo "📊 Xem log:   sudo journalctl -u ugpixel-cloud -f"
echo "💾 Sao lưu:   tự động mỗi 6 tiếng vào ${BACKUP_DIR}"
echo "============================================================"
