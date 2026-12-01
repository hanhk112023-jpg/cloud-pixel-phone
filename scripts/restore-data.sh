#!/usr/bin/env bash
# ==============================================================================
# Tự động tải & khôi phục bản sao lưu Cloud Phone mới nhất khi khởi động máy
# ==============================================================================
set -euo pipefail

BACKUP_DIR="${BACKUP_DIR:-/data/backups}"
mkdir -p "$BACKUP_DIR"

LATEST_FILE="$BACKUP_DIR/cloudphone_latest.tar.gz"

# Nếu chưa có bản cục bộ, thử tải từ GitHub Release `backup-latest`
if [ ! -f "$LATEST_FILE" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
    echo "☁️ Kiểm tra bản sao lưu trên GitHub Release (backup-latest)..."
    AUTH_HEADER=()
    [ -n "${GITHUB_TOKEN:-}" ] && AUTH_HEADER=(-H "Authorization: token ${GITHUB_TOKEN}")
    DL_URL="https://github.com/${GITHUB_REPOSITORY}/releases/download/backup-latest/cloudphone_latest.tar.gz"
    if curl -fsSL "${AUTH_HEADER[@]}" -o "$LATEST_FILE.tmp" "$DL_URL" 2>/dev/null; then
        mv "$LATEST_FILE.tmp" "$LATEST_FILE"
        echo "✅ Đã tải bản sao lưu từ GitHub Release!"
    else
        rm -f "$LATEST_FILE.tmp"
        echo "ℹ️ Chưa có bản sao lưu trước đó trên GitHub Release."
    fi
fi

if [ ! -f "$LATEST_FILE" ]; then
    echo "ℹ️ Khởi chạy Cloud Phone mới (chưa có file sao lưu)."
    exit 0
fi

if ! adb get-state 2>/dev/null | grep -q "device"; then
    echo "⚠️ Thiết bị ADB chưa sẵn sàng, hoãn khôi phục."
    exit 0
fi

echo "============================================================"
echo "♻️ Đang khôi phục dữ liệu Cloud Phone từ $LATEST_FILE..."
echo "============================================================"

STAGE="/tmp/restore_stage_$(date +%s)"
mkdir -p "$STAGE"
if ! tar -xzf "$LATEST_FILE" -C "$STAGE" 2>/dev/null; then
    echo "⚠️ File sao lưu bị hỏng, bỏ qua khôi phục."
    rm -rf "$STAGE"
    exit 0
fi

# 1. Cài lại các APK đã sao lưu
if [ -d "$STAGE/apks" ]; then
    for pkg_dir in "$STAGE/apks"/*; do
        [ -d "$pkg_dir" ] || continue
        apks=("$pkg_dir"/*.apk)
        [ -e "${apks[0]}" ] || continue
        if [ "${#apks[@]}" -eq 1 ]; then
            echo "📦 Cài lại $(basename "$pkg_dir")..."
            adb install -r -g "${apks[0]}" >/dev/null 2>&1 || true
        else
            echo "📦 Cài lại split-APK $(basename "$pkg_dir")..."
            adb install-multiple -r -g "${apks[@]}" >/dev/null 2>&1 || true
        fi
    done
fi

# 2. Khôi phục /sdcard
if [ -f "$STAGE/sdcard.tar" ] && [ -s "$STAGE/sdcard.tar" ]; then
    echo "📂 Khôi phục dữ liệu /sdcard..."
    adb push "$STAGE/sdcard.tar" /data/local/tmp/ug_restore_sd.tar >/dev/null 2>&1 || true
    adb shell "tar -xf /data/local/tmp/ug_restore_sd.tar -C /sdcard 2>/dev/null || true; rm -f /data/local/tmp/ug_restore_sd.tar" || true
fi

rm -rf "$STAGE"
echo "✅ Khôi phục dữ liệu Cloud Phone hoàn tất!"
