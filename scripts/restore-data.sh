#!/usr/bin/env bash
# ==============================================================================
# Tự động tải & khôi phục bản sao lưu Cloud Phone mới nhất (AppData + APK + /sdcard)
# ==============================================================================
set -euo pipefail

BACKUP_DIR="${BACKUP_DIR:-/data/backups}"
APP_PORT="${PORT:-8080}"
mkdir -p "$BACKUP_DIR"

LATEST_FILE="$BACKUP_DIR/cloudphone_latest.tar.gz"

# Nếu chưa có bản cục bộ, tải từ GitHub Release `backup-latest`
if [ ! -f "$LATEST_FILE" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
    echo "☁️ Kiểm tra bản sao lưu trên GitHub Release (backup-latest)..."
    AUTH_HEADER=()
    [ -n "${GITHUB_TOKEN:-}" ] && AUTH_HEADER=(-H "Authorization: token ${GITHUB_TOKEN}")
    DL_URL="https://github.com/${GITHUB_REPOSITORY}/releases/download/backup-latest/cloudphone_latest.tar.gz"
    if curl -fsSL "${AUTH_HEADER[@]}" -o "$LATEST_FILE.tmp" "$DL_URL" 2>/dev/null; then
        mv "$LATEST_FILE.tmp" "$LATEST_FILE"
        echo "✅ Đã tải bản sao lưu từ GitHub Release ($(du -h "$LATEST_FILE" | awk '{print $1}'))!"
    else
        rm -f "$LATEST_FILE.tmp"
        echo "ℹ️ Chưa có bản sao lưu trước đó trên GitHub Release."
    fi
fi

if [ ! -f "$LATEST_FILE" ]; then
    echo "ℹ️ Khởi chạy Cloud Phone mới (chưa có file sao lưu)."
    exit 0
fi

# Ưu tiên gọi API Rust nội bộ (tự khôi phục APK + AppData đúng UID/SELinux + /sdcard)
if curl -sf "http://127.0.0.1:${APP_PORT}/api/ping" >/dev/null 2>&1; then
    echo "♻️ Đang khôi phục dữ liệu Cloud Phone qua Rust Engine..."
    RESP=$(curl -sS --max-time 180 -X POST "http://127.0.0.1:${APP_PORT}/api/backups/restore" \
        -H "Content-Type: application/json" \
        -d '{"filename":"cloudphone_latest.tar.gz"}' || true)
    echo "   Kết quả: ${RESP}"
    if echo "$RESP" | grep -q '"success":true'; then
        echo "✅ Khôi phục dữ liệu Cloud Phone hoàn tất!"
        exit 0
    fi
fi

if ! adb get-state 2>/dev/null | grep -q "device"; then
    echo "⚠️ Thiết bị ADB chưa sẵn sàng, hoãn khôi phục."
    exit 0
fi

echo "============================================================"
echo "♻️ Khôi phục trực tiếp qua ADB từ $LATEST_FILE..."
echo "============================================================"

STAGE="/tmp/restore_stage_$(date +%s)"
mkdir -p "$STAGE"
if ! tar -xzf "$LATEST_FILE" -C "$STAGE" 2>/dev/null; then
    echo "⚠️ File sao lưu bị hỏng, bỏ qua khôi phục."
    rm -rf "$STAGE"
    exit 0
fi

# 1. Cài lại các APK chưa có trên máy
INSTALLED=$(adb shell pm list packages -3 2>/dev/null | tr -d '\r' || true)
if [ -d "$STAGE/apks" ]; then
    for pkg_dir in "$STAGE/apks"/*; do
        [ -d "$pkg_dir" ] || continue
        pkg=$(basename "$pkg_dir")
        if echo "$INSTALLED" | grep -qx "package:${pkg}"; then
            continue
        fi
        apks=("$pkg_dir"/*.apk)
        [ -e "${apks[0]}" ] || continue
        if [ "${#apks[@]}" -eq 1 ]; then
            echo "📦 Cài lại $pkg..."
            adb install -r -g "${apks[0]}" >/dev/null 2>&1 || true
        else
            echo "📦 Cài lại split-APK $pkg..."
            adb install-multiple -r -g "${apks[@]}" >/dev/null 2>&1 || true
        fi
    done
fi

# 2. Khôi phục dữ liệu đăng nhập App (/data/user/0/<pkg>) chuẩn UID/GID & SELinux
if [ -f "$STAGE/appdata.tar" ] && [ -s "$STAGE/appdata.tar" ]; then
    echo "🔐 Khôi phục dữ liệu đăng nhập & cài đặt App..."
    adb push "$STAGE/appdata.tar" /data/local/tmp/ug_restore_appdata.tar >/dev/null 2>&1 || true
    adb shell '
      PKGS=$(tar -tf /data/local/tmp/ug_restore_appdata.tar 2>/dev/null | cut -d/ -f1 | sort -u)
      for pkg in $PKGS; do
        [ -z "$pkg" ] && continue
        if [ -d "/data/user/0/$pkg" ]; then
          UIDGID=$(stat -c "%u:%g" "/data/user/0/$pkg" 2>/dev/null || true)
          am force-stop "$pkg" 2>/dev/null || true
          tar -xf /data/local/tmp/ug_restore_appdata.tar -C /data/user/0 "$pkg" 2>/dev/null || true
          [ -n "$UIDGID" ] && chown -R "$UIDGID" "/data/user/0/$pkg" 2>/dev/null || true
          restorecon -RF "/data/user/0/$pkg" 2>/dev/null || true
        fi
      done
      rm -f /data/local/tmp/ug_restore_appdata.tar
    ' || true
fi

# 3. Khôi phục /sdcard
if [ -f "$STAGE/sdcard.tar" ] && [ -s "$STAGE/sdcard.tar" ]; then
    echo "📂 Khôi phục dữ liệu /sdcard..."
    adb push "$STAGE/sdcard.tar" /data/local/tmp/ug_restore_sd.tar >/dev/null 2>&1 || true
    adb shell "tar -xf /data/local/tmp/ug_restore_sd.tar -C /sdcard 2>/dev/null || true; rm -f /data/local/tmp/ug_restore_sd.tar" || true
fi

rm -rf "$STAGE"
echo "✅ Khôi phục dữ liệu Cloud Phone hoàn tất!"
