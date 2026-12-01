#!/usr/bin/env bash
# ==============================================================================
# Triển khai UGPixel Cloud Phone (Rust) trên VPS Debian 12/13 Việt Nam / Singapore
# Ping thực tế 12-28ms · Tích hợp Sao lưu dữ liệu /data/backups
# ==============================================================================
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PORT="${PORT:-8080}"
BACKUP_DIR="${BACKUP_DIR:-$REPO_DIR/backups}"
SCRCPY_VERSION="3.1"
SCRCPY_JAR="/usr/local/share/scrcpy/scrcpy-server-v${SCRCPY_VERSION}"

bash "$REPO_DIR/scripts/setup-debian.sh"
mkdir -p "$BACKUP_DIR"

echo "🦀 Biên dịch Rust Engine (Release) trên Debian..."
cd "$REPO_DIR"
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release

echo "🚀 Khởi chạy UGPixel Cloud Phone (Debian + Rust) trên cổng ${PORT}..."
exec env \
    HOST="0.0.0.0" \
    PORT="$PORT" \
    BACKUP_DIR="$BACKUP_DIR" \
    SCRCPY_SERVER_PATH="$SCRCPY_JAR" \
    SCRCPY_VERSION="$SCRCPY_VERSION" \
    WEB_DIR="$REPO_DIR/web" \
    SERVER_NODE="${SERVER_NODE:-Debian 12 · VN Direct BBR}" \
    "$REPO_DIR/target/release/cloud-pixel-phone"
