use anyhow::{Context, Result};
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Debug, Clone)]
pub struct AdbClient {
    pub bin: String,
    pub serial: Option<String>,
}

impl AdbClient {
    pub fn new(bin: String, serial: Option<String>) -> Self {
        Self { bin, serial }
    }

    pub fn base_command(&self) -> Command {
        let mut cmd = Command::new(&self.bin);
        if let Some(ref s) = self.serial {
            cmd.arg("-s").arg(s);
        }
        cmd
    }

    /// Kiểm tra xem có thiết bị Android nào đang online qua ADB hay không
    /// (Tự động kết nối TCP 127.0.0.1:5555 nếu đang chạy Redroid container)
    pub async fn is_device_ready(&self) -> bool {
        let mut cmd = self.base_command();
        cmd.arg("get-state");
        if let Ok(Ok(out)) = timeout(Duration::from_secs(2), cmd.output()).await {
            if out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "device" {
                return true;
            }
        }

        // Nếu chưa có thiết bị nhưng cổng Redroid 127.0.0.1:5555 đang mở -> tự adb connect ngay
        if tokio::net::TcpStream::connect(("127.0.0.1", 5555))
            .await
            .is_ok()
        {
            let mut conn = Command::new(&self.bin);
            conn.args(["connect", "127.0.0.1:5555"]);
            let _ = timeout(Duration::from_secs(2), conn.output()).await;

            let mut retry = self.base_command();
            retry.arg("get-state");
            if let Ok(Ok(out)) = timeout(Duration::from_secs(2), retry.output()).await {
                return out.status.success()
                    && String::from_utf8_lossy(&out.stdout).trim() == "device";
            }
        }
        false
    }

    /// Thực thi lệnh ADB bất đồng bộ với timeout an toàn
    pub async fn run(&self, args: &[&str], timeout_secs: u64) -> Result<(bool, String, String)> {
        let mut cmd = self.base_command();
        cmd.args(args);
        let output = timeout(Duration::from_secs(timeout_secs), cmd.output())
            .await
            .context("ADB command timed out")?
            .context("Failed to execute ADB")?;

        let ok = output.status.success();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Ok((ok, stdout, stderr))
    }

    /// Chụp framebuffer RGBA thô (`adb exec-out screencap` - KHÔNG dùng `-p` để bỏ qua nén PNG cực chậm trên emulator)
    pub async fn screencap_raw(&self) -> Result<Vec<u8>> {
        let mut cmd = self.base_command();
        cmd.args(["exec-out", "screencap"]);
        let output = timeout(Duration::from_secs(3), cmd.output())
            .await
            .context("screencap timeout")?
            .context("screencap exec failed")?;
        if !output.status.success() || output.stdout.len() < 16 {
            anyhow::bail!("screencap returned invalid raw buffer");
        }
        Ok(output.stdout)
    }

    /// Chụp ảnh PNG gốc HD
    pub async fn screencap_png(&self) -> Result<Vec<u8>> {
        let mut cmd = self.base_command();
        cmd.args(["exec-out", "screencap", "-p"]);
        let output = timeout(Duration::from_secs(5), cmd.output())
            .await
            .context("screencap -p timeout")?
            .context("screencap -p failed")?;
        if !output.status.success() || output.stdout.len() < 100 {
            anyhow::bail!("screencap -p failed");
        }
        Ok(output.stdout)
    }

    /// Cài đặt file APK qua ADB
    pub async fn install_apk(&self, path: &Path) -> Result<(bool, String, String)> {
        let path_str = path.to_string_lossy();
        self.run(&["install", "-r", "-g", &path_str], 120).await
    }

    /// Mở nhanh ứng dụng theo alias hoặc package name (ưu tiên resolve-activity + am start ổn định hơn monkey)
    pub async fn launch_app(&self, app_id: &str) -> Result<(bool, String, String)> {
        let candidates: Vec<&str> =
            if app_id.eq_ignore_ascii_case("chrome") || app_id.eq_ignore_ascii_case("browser") {
                vec![
                    "mark.via.gp",
                    "com.android.chrome",
                    "org.cromite.cromite",
                    "org.chromium.webview_shell",
                ]
            } else {
                vec![resolve_package_name(app_id)]
            };

        let mut last_res = (false, String::new(), "Không tìm thấy ứng dụng".to_string());
        for pkg in candidates {
            let cmd = format!(
                "ACT=$(cmd package resolve-activity --brief '{0}' 2>/dev/null | tail -n 1); \
                 if [ -n \"$ACT\" ] && echo \"$ACT\" | grep -q '/'; then am start -n \"$ACT\"; \
                 else monkey -p '{0}' -c android.intent.category.LAUNCHER 1; fi",
                pkg
            );
            if let Ok(res) = self.run(&["shell", &cmd], 10).await {
                if res.0 && !res.1.contains("No activities found") && !res.1.contains("Error:") {
                    return Ok(res);
                }
                last_res = res;
            }
        }
        Ok(last_res)
    }

    /// Thu thập thông số thiết bị (model, Android version, pin, app đang mở)
    pub async fn fetch_device_telemetry(&self) -> Option<(String, String, u8, String)> {
        let script = "echo MODEL=$(getprop ro.product.model); \
                      echo VER=$(getprop ro.build.version.release); \
                      echo BAT=$(dumpsys battery | awk '/level:/{print $2; exit}'); \
                      echo APP=$(dumpsys activity activities | grep -m1 mResumedActivity | awk '{print $4}')";
        let (ok, out, _) = self.run(&["shell", script], 4).await.ok()?;
        if !ok {
            return None;
        }
        let mut model = String::new();
        let mut ver = String::new();
        let mut bat = 100u8;
        let mut app = String::new();

        for line in out.lines() {
            if let Some(v) = line.strip_prefix("MODEL=") {
                model = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("VER=") {
                ver = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("BAT=") {
                if let Ok(b) = v.trim().parse::<u8>() {
                    bat = b;
                }
            } else if let Some(v) = line.strip_prefix("APP=") {
                app = v.trim().to_string();
            }
        }
        Some((model, ver, bat, app))
    }

    /// Đẩy file lên Android
    pub async fn push(&self, local: &Path, remote: &str) -> Result<()> {
        let local_str = local.to_string_lossy();
        let (ok, _, err) = self.run(&["push", &local_str, remote], 15).await?;
        if !ok {
            anyhow::bail!("adb push failed: {}", err);
        }
        Ok(())
    }

    /// Forward TCP port tới abstract unix socket trên Android
    pub async fn forward_tcp_to_abstract(&self, local_port: u16, abstract_name: &str) -> Result<()> {
        let tcp = format!("tcp:{}", local_port);
        let remote = format!("localabstract:{}", abstract_name);
        let (ok, _, err) = self.run(&["forward", &tcp, &remote], 5).await?;
        if !ok {
            anyhow::bail!("adb forward failed: {}", err);
        }
        Ok(())
    }

    pub async fn remove_forward(&self, local_port: u16) {
        let tcp = format!("tcp:{}", local_port);
        let _ = self.run(&["forward", "--remove", &tcp], 3).await;
    }
}

pub fn resolve_package_name(app_id: &str) -> &str {
    match app_id.to_ascii_lowercase().as_str() {
        "chplay" | "playstore" | "store" => "com.android.vending",
        "chrome" | "browser" => "com.android.chrome",
        "youtube" | "yt" => "com.google.android.youtube",
        "settings" => "com.android.settings",
        "gmail" => "com.google.android.gm",
        "maps" => "com.google.android.apps.maps",
        "photos" => "com.google.android.apps.photos",
        "files" => "com.google.android.documentsui",
        "camera" => "com.android.camera2",
        "tiktok" => "com.ss.android.ugc.trill",
        "facebook" => "com.facebook.katana",
        "zalo" => "com.zing.zalo",
        "roblox" => "com.roblox.client",
        _ => app_id,
    }
}

pub fn map_key_name(name: &str) -> Option<i32> {
    match name.to_ascii_uppercase().as_str() {
        "HOME" => Some(3),
        "BACK" => Some(4),
        "POWER" => Some(26),
        "VOLUME_UP" | "VOL_UP" => Some(24),
        "VOLUME_DOWN" | "VOL_DOWN" => Some(25),
        "MUTE" => Some(164),
        "RECENTS" | "APP_SWITCH" => Some(187),
        "MENU" => Some(82),
        "ENTER" => Some(66),
        "DELETE" | "BACKSPACE" => Some(67),
        "TAB" => Some(61),
        "SPACE" => Some(62),
        "CAMERA" => Some(27),
        "WAKEUP" => Some(224),
        "SLEEP" => Some(223),
        "ESCAPE" | "ESC" => Some(111),
        _ => None,
    }
}
