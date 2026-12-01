#!/usr/bin/env bash
# ==============================================================================
# Tự động sao lưu dữ liệu Cloud Phone (APK đã cài + /sdcard + Metadata)
# Đồng bộ lưu trữ bền vững lên thư mục BACKUP_DIR & GitHub Release (backup-latest)
# ==============================================================================
set -euo pipefail

BACKUP_DIR="${BACKUP_DIR:-/data/backups}"
APP_PORT="${PORT:-8080}"
NOTE="${1:-Auto Backup Debian Cloud Phone}"

mkdir -p "$BACKUP_DIR"

echo "============================================================"
echo "💾 Bắt đầu sao lưu dữ liệu Cloud Phone..."
echo "============================================================"

# Ưu tiên gọi API Rust nội bộ để sao lưu đồng bộ & có sidecar metadata chuẩn
BACKUP_FILE=""
if curl -sf "http://127.0.0.1:${APP_PORT}/api/ping" >/dev/null 2>&1; then
    RESP=$(curl -sf -X POST "http://127.0.0.1:${APP_PORT}/api/backups/create" \
        -H "Content-Type: application/json" \
        -d "{\"note\": \"${NOTE}\"}" || true)
    BACKUP_FILE=$(echo "$RESP" | grep -oE 'cloudphone_backup_[0-9]+\.tar\.gz' | head -1 || true)
fi

# Fallback trực tiếp qua ADB nếu server Rust đã tắt
if [ -z "$BACKUP_FILE" ] && adb get-state 2>/dev/null | grep -q "device"; then
    TS=$(date +%s)
    BACKUP_FILE="cloudphone_backup_${TS}.tar.gz"
    STAGE="/tmp/backup_stage_${TS}"
    mkdir -p "$STAGE/apks"

    for pkg in $(adb shell pm list packages -3 2>/dev/null | sed 's/package://g' | tr -d '\r'); do
        [ -z "$pkg" ] && continue
        mkdir -p "$STAGE/apks/$pkg"
        idx=0
        for p in $(adb shell pm path "$pkg" 2>/dev/null | sed 's/package://g' | tr -d '\r'); do
            adb pull "$p" "$STAGE/apks/$pkg/part_${idx}.apk" >/dev/null 2>&1 || true
            idx=$((idx + 1))
        done
    done

    adb shell "tar -cf /data/local/tmp/ug_sdcard.tar -C /sdcard Download Documents Pictures DCIM Android/obb 2>/dev/null || true" || true
    adb pull /data/local/tmp/ug_sdcard.tar "$STAGE/sdcard.tar" >/dev/null 2>&1 || true
    adb shell "rm -f /data/local/tmp/ug_sdcard.tar" >/dev/null 2>&1 || true

    tar -czf "$BACKUP_DIR/$BACKUP_FILE" -C "$STAGE" .
    rm -rf "$STAGE"
fi

if [ -n "$BACKUP_FILE" ] && [ -f "$BACKUP_DIR/$BACKUP_FILE" ]; then
    cp -f "$BACKUP_DIR/$BACKUP_FILE" "$BACKUP_DIR/cloudphone_latest.tar.gz"
    SIZE_H=$(du -h "$BACKUP_DIR/$BACKUP_FILE" | awk '{print $1}')
    echo "✅ Đã sao lưu thành công: $BACKUP_DIR/$BACKUP_FILE ($SIZE_H)"

    # Giữ tối đa 5 bản sao lưu gần nhất để tránh đầy ổ đĩa
    ls -1t "$BACKUP_DIR"/cloudphone_backup_*.tar.gz 2>/dev/null | tail -n +6 | while read -r old; do
        rm -f "$old" "${old}.json"
    done

    # Đẩy bản sao lưu mới nhất lên GitHub Release tag `backup-latest` nếu chạy trong GitHub Actions
    if [ -n "${GITHUB_TOKEN:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
        echo "☁️ Đang đồng bộ bản sao lưu lên GitHub Release (backup-latest)..."
        REL_JSON=$(curl -s -H "Authorization: token ${GITHUB_TOKEN}" \
            "https://api.github.com/repos/${GITHUB_REPOSITORY}/releases/tags/backup-latest")
        REL_ID=$(echo "$REL_JSON" | grep -m1 '"id":' | grep -oE '[0-9]+' || true)

        if [ -z "$REL_ID" ]; then
            REL_JSON=$(curl -s -X POST \
                -H "Authorization: token ${GITHUB_TOKEN}" \
                -H "Accept: application/vnd.github.v3+json" \
                "https://api.github.com/repos/${GITHUB_REPOSITORY}/releases" \
                -d '{"tag_name":"backup-latest","name":"Cloud Phone Auto Backup","body":"Bản sao lưu dữ liệu Cloud Phone tự động (APK + /sdcard).","prerelease":true}')
            REL_ID=$(echo "$REL_JSON" | grep -m1 '"id":' | grep -oE '[0-9]+' || true)
        fi

        if [ -n "$REL_ID" ]; then
            # Xóa asset cũ cùng tên nếu có
            OLD_ASSET_ID=$(curl -s -H "Authorization: token ${GITHUB_TOKEN}" \
                "https://api.github.com/repos/${GITHUB_REPOSITORY}/releases/${REL_ID}/assets" | \
                grep -B2 '"name": "cloudphone_latest.tar.gz"' | grep '"id":' | head -1 | grep -oE '[0-9]+' || true)
            if [ -n "$OLD_ASSET_ID" ]; then
                curl -s -X DELETE -H "Authorization: token ${GITHUB_TOKEN}" \
                    "https://api.github.com/repos/${GITHUB_REPOSITORY}/releases/assets/${OLD_ASSET_ID}" >/dev/null 2>&1 || true
            fi

            curl -s -X POST \
                -H "Authorization: token ${GITHUB_TOKEN}" \
                -H "Content-Type: application/gzip" \
                --data-binary @"$BACKUP_DIR/cloudphone_latest.tar.gz" \
                "https://uploads.github.com/repos/${GITHUB_REPOSITORY}/releases/${REL_ID}/assets?name=cloudphone_latest.tar.gz" >/dev/null 2>&1 \
                && echo "✅ Đã đồng bộ bản sao lưu lên GitHub Release thành công!" \
                || echo "⚠️ Không thể tải bản sao lưu lên GitHub Release (bỏ qua)."
        fi
    fi
else
    echo "ℹ️ Không có dữ liệu mới hoặc ADB chưa kết nối để sao lưu."
fi
