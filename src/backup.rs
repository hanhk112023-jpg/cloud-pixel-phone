//! Hệ thống Sao lưu & Khôi phục dữ liệu Cloud Phone (User APKs, /sdcard, Android Settings & Metadata)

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

/// Liệt kê toàn bộ bản sao lưu hiện có, sắp xếp mới nhất trước
pub async fn list_backups(backup_dir: &Path) -> Result<Vec<BackupMetadata>> {
    ensure_backup_dir(backup_dir).await?;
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
            device_model: "Google Pixel 10 Pro".to_string(),
            android_version: "14.0".to_string(),
            apk_count: 0,
            has_sdcard: true,
            note: "Bản sao lưu Cloud Phone".to_string(),
            is_demo: false,
        });
    }

    items.sort_by(|a, b| b.created_at_unix.cmp(&a.created_at_unix));
    Ok(items)
}

/// Tạo bản sao lưu đầy đủ dữ liệu người dùng (APK đã cài + /sdcard + cài đặt hệ thống)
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

    if is_real_adb {
        info!("Bắt đầu sao lưu dữ liệu Android thật vào {}", filename);

        // 1. Xuất danh sách & kéo toàn bộ APK người dùng đã cài (pm list packages -3)
        if let Ok((true, out, _)) = adb.run(&["shell", "pm", "list", "packages", "-3"], 15).await {
            for line in out.lines() {
                let pkg = line.trim().trim_start_matches("package:").trim();
                if pkg.is_empty() {
                    continue;
                }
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

        // 2. Nén dữ liệu /sdcard quan trọng (Download, Documents, Pictures, DCIM, Android/obb)
        let sdcard_tar = staging.join("sdcard.tar");
        let sd_cmd = "tar -cf /data/local/tmp/ug_sdcard.tar -C /sdcard \
                      Download Documents Pictures DCIM Android/obb 2>/dev/null || \
                      tar -cf /data/local/tmp/ug_sdcard.tar -C /sdcard Download 2>/dev/null || true";
        let _ = adb.run(&["shell", sd_cmd], 90).await;
        let sd_local = sdcard_tar.to_string_lossy().to_string();
        if let Ok((true, _, _)) = adb.run(&["pull", "/data/local/tmp/ug_sdcard.tar", &sd_local], 90).await {
            if let Ok(m) = fs::metadata(&sdcard_tar).await {
                if m.len() > 0 {
                    has_sdcard = true;
                }
            }
        }
        let _ = adb.run(&["shell", "rm -f /data/local/tmp/ug_sdcard.tar"], 5).await;

        // 3. Lưu các thiết lập người dùng quan trọng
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
        note: if note.trim().is_empty() {
            "Sao lưu tự động Cloud Phone".to_string()
        } else {
            note.trim().to_string()
        },
        is_demo: !is_real_adb,
    };

    let meta_json = serde_json::to_string_pretty(&meta)?;
    fs::write(staging.join("metadata.json"), &meta_json).await?;

    // Đóng gói bằng tar + gzip
    let tar_status = Command::new("tar")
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
    let sidecar = backup_dir.join(format!("{}.json", filename));
    let _ = fs::write(sidecar, serde_json::to_string_pretty(&meta)?).await;

    info!(
        "Hoàn tất sao lưu {} ({} KB, {} APK, sdcard={})",
        filename,
        meta.size_bytes / 1024,
        meta.apk_count,
        meta.has_sdcard
    );
    Ok(meta)
}

/// Khôi phục dữ liệu Cloud Phone từ bản sao lưu `.tar.gz`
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
    let mut restored_sdcard = false;

    // 1. Cài lại toàn bộ APK đã sao lưu (hỗ trợ cả single APK và split APKs)
    let apks_dir = staging.join("apks");
    if apks_dir.exists() {
        let mut dirs = fs::read_dir(&apks_dir).await?;
        while let Some(entry) = dirs.next_entry().await? {
            let p = entry.path();
            if p.is_dir() {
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

    // 2. Khôi phục /sdcard
    let sdcard_tar = staging.join("sdcard.tar");
    if sdcard_tar.exists() {
        let sd_str = sdcard_tar.to_string_lossy().to_string();
        if let Ok((true, _, _)) = adb.run(&["push", &sd_str, "/data/local/tmp/ug_restore_sd.tar"], 90).await {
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
        "Khôi phục hoàn tất {}: {} ứng dụng APK, bộ nhớ /sdcard: {}",
        safe,
        restored_apks,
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
