//! Hệ thống Sao lưu & Khôi phục dữ liệu Cloud Phone toàn diện
//! Lưu đầy đủ: Dữ liệu ứng dụng & đăng nhập (/data/user/0/<pkg>), User APKs, /sdcard & tự động đồng bộ GitHub Release (backup-latest)

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs;
use tokio::process::Command;
use tracing::{info, warn};

use crate::adb::AdbClient;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMetadata {
    pub filename: String,
    pub created_at_unix: u64,
    pub size_bytes: u64,
    pub device_model: String,
    pub android_version: String,
    pub apk_count: usize,
    pub has_sdcard: bool,
    #[serde(default)]
    pub has_appdata: bool,
    #[serde(default)]
    pub cloud_synced: bool,
    pub note: String,
    pub is_demo: bool,
}

/// Kiểm tra tên file sao lưu an toàn (chống path traversal)
pub fn sanitize_backup_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || !(trimmed.ends_with(".tar.gz") || trimmed.ends_with(".tgz"))
    {
        anyhow::bail!("Tên file sao lưu không hợp lệ (chỉ chấp nhận .tar.gz)");
    }
    Ok(trimmed.to_string())
}

pub async fn ensure_backup_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)
        .await
        .with_context(|| format!("Không thể tạo thư mục sao lưu {}", dir.display()))?;
    Ok(())
}

/// Tự động kéo bản sao lưu mới nhất từ GitHub Release `backup-latest` nếu thư mục cục bộ đang trống
async fn pull_latest_from_github_if_empty(backup_dir: &Path) {
    let repo = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    if repo.trim().is_empty() {
        return;
    }
    let token = std::env::var("GITHUB_TOKEN")
        .or_else(|_| std::env::var("PAT_TOKEN"))
        .unwrap_or_default();

    let latest_path = backup_dir.join("cloudphone_latest.tar.gz");
    if latest_path.exists() {
        return;
    }

    let tmp_path = backup_dir.join(".cloudphone_latest.tmp");
    let dl_url = format!(
        "https://github.com/{}/releases/download/backup-latest/cloudphone_latest.tar.gz",
        repo.trim()
    );

    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL", "--max-time", "45"]);
    if !token.trim().is_empty() {
        cmd.args(["-H", &format!("Authorization: token {}", token.trim())]);
    }
    cmd.args(["-o", &tmp_path.to_string_lossy(), &dl_url]);

    if let Ok(st) = cmd.status().await {
        if st.success() {
            if let Ok(m) = fs::metadata(&tmp_path).await {
                if m.len() > 256 {
                    let _ = fs::rename(&tmp_path, &latest_path).await;
                    let sidecar = backup_dir.join("cloudphone_latest.tar.gz.json");
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let meta = BackupMetadata {
                        filename: "cloudphone_latest.tar.gz".to_string(),
                        created_at_unix: ts,
                        size_bytes: m.len(),
                        device_model: "UGCloud ARM64".to_string(),
                        android_version: "11".to_string(),
                        apk_count: 0,
                        has_sdcard: true,
                        has_appdata: true,
                        cloud_synced: true,
                        note: "☁️ Bản sao lưu đồng bộ từ GitHub Cloud".to_string(),
                        is_demo: false,
                    };
                    if let Ok(s) = serde_json::to_string_pretty(&meta) {
                        let _ = fs::write(sidecar, s).await;
                    }
                    info!("Đã tự tải bản sao lưu từ GitHub Release backup-latest ({} KB)!", m.len() / 1024);
                    return;
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp_path).await;
}

/// Đẩy bản sao lưu mới nhất lên GitHub Release `backup-latest` để không bao giờ mất dữ liệu khi đổi phiên 24/7
async fn sync_backup_to_github(archive_path: &Path) -> bool {
    let repo = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    let token = std::env::var("GITHUB_TOKEN")
        .or_else(|_| std::env::var("PAT_TOKEN"))
        .unwrap_or_default();
    if repo.trim().is_empty() || token.trim().is_empty() {
        return false;
    }

    let script = r#"
set -e
REL_JSON=$(curl -sS -H "Authorization: token ${GH_TOK}" "https://api.github.com/repos/${GH_REPO}/releases/tags/backup-latest")
REL_ID=$(echo "$REL_JSON" | grep -m1 '"id":' | grep -oE '[0-9]+' || true)
if [ -z "$REL_ID" ]; then
  REL_JSON=$(curl -sS -X POST -H "Authorization: token ${GH_TOK}" -H "Accept: application/vnd.github.v3+json" \
    "https://api.github.com/repos/${GH_REPO}/releases" \
    -d '{"tag_name":"backup-latest","name":"Cloud Phone Auto Backup","body":"Bản sao lưu dữ liệu Cloud Phone tự động (AppData + APK + /sdcard).","prerelease":true}')
  REL_ID=$(echo "$REL_JSON" | grep -m1 '"id":' | grep -oE '[0-9]+' || true)
fi
[ -z "$REL_ID" ] && exit 1
OLD_ID=$(curl -sS -H "Authorization: token ${GH_TOK}" "https://api.github.com/repos/${GH_REPO}/releases/${REL_ID}/assets" \
  | grep -B2 '"name": "cloudphone_latest.tar.gz"' | grep '"id":' | head -1 | grep -oE '[0-9]+' || true)
if [ -n "$OLD_ID" ]; then
  curl -sS -X DELETE -H "Authorization: token ${GH_TOK}" "https://api.github.com/repos/${GH_REPO}/releases/assets/${OLD_ID}" >/dev/null || true
fi
curl -fsSL --max-time 120 -X POST \
  -H "Authorization: token ${GH_TOK}" \
  -H "Content-Type: application/gzip" \
  --data-binary @"${ARCHIVE_PATH}" \
  "https://uploads.github.com/repos/${GH_REPO}/releases/${REL_ID}/assets?name=cloudphone_latest.tar.gz" >/dev/null
"#;

    match Command::new("bash")
        .args(["-c", script])
        .env("GH_TOK", token.trim())
        .env("GH_REPO", repo.trim())
        .env("ARCHIVE_PATH", archive_path)
        .status()
        .await
    {
        Ok(st) if st.success() => {
            info!("☁️ Đã đồng bộ bản sao lưu lên GitHub Release backup-latest thành công!");
            true
        }
        Ok(st) => {
            warn!("Đồng bộ GitHub Release backup-latest thất bại (code {:?})", st.code());
            false
        }
        Err(e) => {
            warn!("Không thể gọi đồng bộ GitHub Release: {}", e);
            false
        }
    }
}

/// Liệt kê toàn bộ bản sao lưu hiện có (tự đồng bộ từ GitHub Cloud nếu thư mục cục bộ trống), sắp xếp mới nhất trước
pub async fn list_backups(backup_dir: &Path) -> Result<Vec<BackupMetadata>> {
    ensure_backup_dir(backup_dir).await?;

    let mut has_any = false;
    {
        let mut check_dir = fs::read_dir(backup_dir).await?;
        while let Some(entry) = check_dir.next_entry().await? {
            if let Some(f) = entry.file_name().to_str() {
                if f.ends_with(".tar.gz") || f.ends_with(".tgz") {
                    has_any = true;
                    break;
                }
            }
        }
    }
    if !has_any {
        pull_latest_from_github_if_empty(backup_dir).await;
    }

    let mut entries = fs::read_dir(backup_dir).await?;
    let mut items = Vec::new();

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !(fname.ends_with(".tar.gz") || fname.ends_with(".tgz")) {
            continue;
        }
        let meta_fs = entry.metadata().await?;
        let sidecar = backup_dir.join(format!("{}.json", fname));
        if let Ok(raw) = fs::read_to_string(&sidecar).await {
            if let Ok(mut parsed) = serde_json::from_str::<BackupMetadata>(&raw) {
                parsed.size_bytes = meta_fs.len();
                parsed.filename = fname.to_string();
                items.push(parsed);
                continue;
            }
        }

        let created = meta_fs
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        items.push(BackupMetadata {
            filename: fname.to_string(),
            created_at_unix: created,
            size_bytes: meta_fs.len(),
            device_model: "UGCloud ARM64".to_string(),
            android_version: "11".to_string(),
            apk_count: 0,
            has_sdcard: true,
            has_appdata: true,
            cloud_synced: fname == "cloudphone_latest.tar.gz",
            note: if fname == "cloudphone_latest.tar.gz" {
                "☁️ Bản sao lưu mới nhất (Cloud)".to_string()
            } else {
                "Bản sao lưu Cloud Phone".to_string()
            },
            is_demo: false,
        });
    }

    items.sort_by(|a, b| b.created_at_unix.cmp(&a.created_at_unix));
    Ok(items)
}

/// Tạo bản sao lưu đầy đủ: Dữ liệu đăng nhập App (/data/user/0/<pkg>) + User APKs + /sdcard + đồng bộ GitHub Cloud
pub async fn create_backup(
    backup_dir: &Path,
    adb: &AdbClient,
    device_model: &str,
    android_version: &str,
    note: &str,
) -> Result<BackupMetadata> {
    ensure_backup_dir(backup_dir).await?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("cloudphone_backup_{}.tar.gz", ts);
    let archive_path = backup_dir.join(&filename);
    let staging = std::env::temp_dir().join(format!("ugpixel_backup_stage_{}", ts));
    let apks_dir = staging.join("apks");
    fs::create_dir_all(&apks_dir).await?;

    let is_real_adb = adb.is_device_ready().await;
    let mut apk_count = 0usize;
    let mut has_sdcard = false;
    let mut has_appdata = false;
    let mut user_pkgs: Vec<String> = Vec::new();

    if is_real_adb {
        info!("Bắt đầu sao lưu đầy đủ (AppData + APK + /sdcard) vào {}", filename);

        // 1. Lấy danh sách toàn bộ app bên thứ 3 & kéo APK
        if let Ok((true, out, _)) = adb.run(&["shell", "pm", "list", "packages", "-3"], 15).await {
            for line in out.lines() {
                let pkg = line.trim().trim_start_matches("package:").trim();
                if pkg.is_empty() {
                    continue;
                }
                user_pkgs.push(pkg.to_string());

                if let Ok((true, path_out, _)) = adb.run(&["shell", "pm", "path", pkg], 10).await {
                    let pkg_dir = apks_dir.join(pkg);
                    let _ = fs::create_dir_all(&pkg_dir).await;
                    let mut pulled_any = false;
                    for (idx, pline) in path_out.lines().enumerate() {
                        let remote_apk = pline.trim().trim_start_matches("package:").trim();
                        if remote_apk.is_empty() {
                            continue;
                        }
                        let local_apk = pkg_dir.join(format!("part_{}.apk", idx));
                        let local_str = local_apk.to_string_lossy().to_string();
                        if let Ok((true, _, _)) = adb.run(&["pull", remote_apk, &local_str], 45).await {
                            pulled_any = true;
                        }
                    }
                    if pulled_any {
                        apk_count += 1;
                    }
                }
            }
        }

        // 2. Sao lưu DỮ LIỆU ĐĂNG NHẬP & CÀI ĐẶT CỦA TẤT CẢ APP (/data/user/0/<pkg>, bỏ qua cache & file tạm lớn)
        if !user_pkgs.is_empty() {
            let pkg_list = user_pkgs.join(" ");
            let appdata_cmd = format!(
                "rm -f /data/local/tmp/ug_appdata.tar; \
                 tar -cf /data/local/tmp/ug_appdata.tar -C /data/user/0 \
                 --exclude='*/cache' --exclude='*/code_cache' --exclude='*/no_backup' \
                 --exclude='*/files/origin*.apk' --exclude='*/app_webview*/Cache' \
                 {} 2>/dev/null || true",
                pkg_list
            );
            let _ = adb.run(&["shell", &appdata_cmd], 90).await;
            let appdata_local = staging.join("appdata.tar");
            let appdata_str = appdata_local.to_string_lossy().to_string();
            if let Ok((true, _, _)) = adb
                .run(&["pull", "/data/local/tmp/ug_appdata.tar", &appdata_str], 90)
                .await
            {
                if let Ok(m) = fs::metadata(&appdata_local).await {
                    if m.len() > 0 {
                        has_appdata = true;
                    }
                }
            }
            let _ = adb
                .run(&["shell", "rm -f /data/local/tmp/ug_appdata.tar"], 5)
                .await;
            let _ = fs::write(staging.join("packages.txt"), user_pkgs.join("\n")).await;
        }

        // 3. Nén dữ liệu /sdcard quan trọng (Download, Documents, Pictures, DCIM, Android/obb)
        let sdcard_tar = staging.join("sdcard.tar");
        let sd_cmd = "rm -f /data/local/tmp/ug_sdcard.tar; \
                      tar -cf /data/local/tmp/ug_sdcard.tar -C /sdcard \
                      Download Documents Pictures DCIM Android/obb 2>/dev/null || \
                      tar -cf /data/local/tmp/ug_sdcard.tar -C /sdcard Download 2>/dev/null || true";
        let _ = adb.run(&["shell", sd_cmd], 90).await;
        let sd_local = sdcard_tar.to_string_lossy().to_string();
        if let Ok((true, _, _)) = adb
            .run(&["pull", "/data/local/tmp/ug_sdcard.tar", &sd_local], 90)
            .await
        {
            if let Ok(m) = fs::metadata(&sdcard_tar).await {
                if m.len() > 0 {
                    has_sdcard = true;
                }
            }
        }
        let _ = adb
            .run(&["shell", "rm -f /data/local/tmp/ug_sdcard.tar"], 5)
            .await;

        // 4. Lưu các thiết lập hệ thống quan trọng
        if let Ok((true, settings_out, _)) = adb.run(&["shell", "settings list system"], 10).await {
            let _ = fs::write(staging.join("settings_system.txt"), settings_out).await;
        }
    } else {
        info!("Tạo bản sao lưu ở chế độ Virtual Demo: {}", filename);
        let demo_note = format!(
            "UGPixel Cloud Phone Backup Snapshot\nModel: {}\nAndroid: {}\nTimestamp: {}\nNote: {}\n",
            device_model, android_version, ts, note
        );
        fs::write(staging.join("README_BACKUP.txt"), demo_note).await?;
    }

    let mut meta = BackupMetadata {
        filename: filename.clone(),
        created_at_unix: ts,
        size_bytes: 0,
        device_model: device_model.to_string(),
        android_version: android_version.to_string(),
        apk_count,
        has_sdcard,
        has_appdata,
        cloud_synced: false,
        note: if note.trim().is_empty() {
            "Sao lưu đầy đủ (AppData + APK + /sdcard)".to_string()
        } else {
            note.trim().to_string()
        },
        is_demo: !is_real_adb,
    };

    let meta_json = serde_json::to_string_pretty(&meta)?;
    fs::write(staging.join("metadata.json"), &meta_json).await?;

    // Đóng gói siêu nhanh bằng GZIP=-1 (nhanh gấp 5x với APK đã nén sẵn, không bị timeout!)
    let tar_status = Command::new("tar")
        .env("GZIP", "-1")
        .arg("-czf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&staging)
        .arg(".")
        .status()
        .await
        .context("Không thể chạy lệnh tar để nén bản sao lưu")?;

    let _ = fs::remove_dir_all(&staging).await;

    if !tar_status.success() {
        anyhow::bail!("Nén bản sao lưu thất bại (exit code {:?})", tar_status.code());
    }

    meta.size_bytes = fs::metadata(&archive_path).await?.len();

    // Chỉ cập nhật bản mới nhất & đồng bộ lên GitHub Cloud khi sao lưu từ máy Android thật có dữ liệu (KHÔNG bao giờ ghi đè bằng bản Demo rỗng!)
    if is_real_adb && (meta.has_appdata || meta.apk_count > 0 || meta.has_sdcard) && meta.size_bytes > 10_240 {
        let latest_copy = backup_dir.join("cloudphone_latest.tar.gz");
        let _ = fs::copy(&archive_path, &latest_copy).await;
        meta.cloud_synced = sync_backup_to_github(&latest_copy).await;
    }

    let sidecar = backup_dir.join(format!("{}.json", filename));
    let _ = fs::write(sidecar, serde_json::to_string_pretty(&meta)?).await;

    info!(
        "Hoàn tất sao lưu {} ({} KB, {} APK, appdata={}, sdcard={}, cloud={})",
        filename,
        meta.size_bytes / 1024,
        meta.apk_count,
        meta.has_appdata,
        meta.has_sdcard,
        meta.cloud_synced
    );
    Ok(meta)
}

/// Khôi phục đầy đủ dữ liệu Cloud Phone: APK + Dữ liệu đăng nhập App (/data/user/0/<pkg> chuẩn UID/SELinux) + /sdcard
pub async fn restore_backup(backup_dir: &Path, adb: &AdbClient, filename: &str) -> Result<String> {
    let safe = sanitize_backup_name(filename)?;
    let archive_path = backup_dir.join(&safe);
    if !archive_path.exists() {
        anyhow::bail!("Không tìm thấy bản sao lưu {}", safe);
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let staging = std::env::temp_dir().join(format!("ugpixel_restore_stage_{}", ts));
    fs::create_dir_all(&staging).await?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&staging)
        .status()
        .await
        .context("Giải nén bản sao lưu thất bại")?;

    if !status.success() {
        let _ = fs::remove_dir_all(&staging).await;
        anyhow::bail!("File sao lưu bị lỗi hoặc không đúng định dạng .tar.gz");
    }

    if !adb.is_device_ready().await {
        let _ = fs::remove_dir_all(&staging).await;
        return Ok(format!(
            "Chế độ Demo: đã kiểm tra và khôi phục thành công cấu trúc bản sao lưu {}!",
            safe
        ));
    }

    let mut restored_apks = 0usize;
    let mut restored_appdata = 0usize;
    let mut restored_sdcard = false;

    // Lấy danh sách gói đã cài sẵn để tránh cài đè tốn thời gian cho app giống nhau
    let installed_out = adb
        .run(&["shell", "pm", "list", "packages", "-3"], 10)
        .await
        .map(|(_, o, _)| o)
        .unwrap_or_default();

    // 1. Cài lại các APK chưa có trên máy (hỗ trợ cả single APK và split APKs)
    let apks_dir = staging.join("apks");
    if apks_dir.exists() {
        let mut dirs = fs::read_dir(&apks_dir).await?;
        while let Some(entry) = dirs.next_entry().await? {
            let p = entry.path();
            if p.is_dir() {
                let pkg_name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string();
                if !pkg_name.is_empty() && installed_out.contains(&format!("package:{}", pkg_name)) {
                    restored_apks += 1;
                    continue;
                }

                let mut apk_files: Vec<PathBuf> = Vec::new();
                let mut sub = fs::read_dir(&p).await?;
                while let Some(f) = sub.next_entry().await? {
                    let fp = f.path();
                    if fp.extension().and_then(|e| e.to_str()) == Some("apk") {
                        apk_files.push(fp);
                    }
                }
                apk_files.sort();
                if apk_files.len() == 1 {
                    if let Ok((true, _, _)) = adb.install_apk(&apk_files[0]).await {
                        restored_apks += 1;
                    }
                } else if apk_files.len() > 1 {
                    let mut args: Vec<String> = vec![
                        "install-multiple".to_string(),
                        "-r".to_string(),
                        "-g".to_string(),
                    ];
                    for f in &apk_files {
                        args.push(f.to_string_lossy().to_string());
                    }
                    let str_args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                    if let Ok((true, _, _)) = adb.run(&str_args, 120).await {
                        restored_apks += 1;
                    }
                }
            }
        }
    }

    // 2. Khôi phục DỮ LIỆU ĐĂNG NHẬP APP (/data/user/0/<pkg>) & giữ đúng quyền UID/GID + SELinux!
    let appdata_tar = staging.join("appdata.tar");
    if appdata_tar.exists() {
        let ad_str = appdata_tar.to_string_lossy().to_string();
        if let Ok((true, _, _)) = adb
            .run(&["push", &ad_str, "/data/local/tmp/ug_restore_appdata.tar"], 90)
            .await
        {
            let restore_script = r#"
PKGS=$(tar -tf /data/local/tmp/ug_restore_appdata.tar 2>/dev/null | cut -d/ -f1 | sort -u)
CNT=0
for pkg in $PKGS; do
  [ -z "$pkg" ] && continue
  if [ -d "/data/user/0/$pkg" ]; then
    UIDGID=$(stat -c '%u:%g' "/data/user/0/$pkg" 2>/dev/null || true)
    am force-stop "$pkg" 2>/dev/null || true
    tar -xf /data/local/tmp/ug_restore_appdata.tar -C /data/user/0 "$pkg" 2>/dev/null || true
    if [ -n "$UIDGID" ]; then
      chown -R "$UIDGID" "/data/user/0/$pkg" 2>/dev/null || true
    fi
    restorecon -RF "/data/user/0/$pkg" 2>/dev/null || true
    CNT=$((CNT + 1))
  fi
done
rm -f /data/local/tmp/ug_restore_appdata.tar
echo "RESTORED_APPDATA=$CNT"
"#;
            if let Ok((true, out, _)) = adb.run(&["shell", restore_script], 90).await {
                for line in out.lines() {
                    if let Some(n) = line.trim().strip_prefix("RESTORED_APPDATA=") {
                        restored_appdata = n.parse().unwrap_or(0);
                    }
                }
            }
        }
    }

    // 3. Khôi phục /sdcard
    let sdcard_tar = staging.join("sdcard.tar");
    if sdcard_tar.exists() {
        let sd_str = sdcard_tar.to_string_lossy().to_string();
        if let Ok((true, _, _)) = adb
            .run(&["push", &sd_str, "/data/local/tmp/ug_restore_sd.tar"], 90)
            .await
        {
            let _ = adb
                .run(
                    &[
                        "shell",
                        "tar -xf /data/local/tmp/ug_restore_sd.tar -C /sdcard 2>/dev/null || true; rm -f /data/local/tmp/ug_restore_sd.tar",
                    ],
                    90,
                )
                .await;
            restored_sdcard = true;
        } else {
            warn!("Không thể đẩy sdcard.tar lên thiết bị");
        }
    }

    let _ = fs::remove_dir_all(&staging).await;
    Ok(format!(
        "Khôi phục hoàn tất {}: {} APK, {} dữ liệu đăng nhập App, /sdcard: {}",
        safe,
        restored_apks,
        restored_appdata,
        if restored_sdcard { "Đã khôi phục" } else { "Không có" }
    ))
}

/// Xóa bản sao lưu an toàn
pub async fn delete_backup(backup_dir: &Path, filename: &str) -> Result<()> {
    let safe = sanitize_backup_name(filename)?;
    let archive_path = backup_dir.join(&safe);
    let sidecar = backup_dir.join(format!("{}.json", safe));
    if archive_path.exists() {
        fs::remove_file(&archive_path).await?;
    }
    if sidecar.exists() {
        let _ = fs::remove_file(&sidecar).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_backup_name_blocks_traversal() {
        assert!(sanitize_backup_name("cloudphone_backup_123.tar.gz").is_ok());
        assert!(sanitize_backup_name("../etc/passwd.tar.gz").is_err());
        assert!(sanitize_backup_name("bad/path.tar.gz").is_err());
        assert!(sanitize_backup_name("not_archive.zip").is_err());
    }
}
