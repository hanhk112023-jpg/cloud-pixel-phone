//! Bộ quản lý Xray-Core Proxy tích hợp (hỗ trợ Shadowrocket VMess JSON & link vmess://)
//! Giúp đổi IP của Android Cloud Phone sang IP Việt Nam / Singapore trực tiếp qua `adb reverse` + `http_proxy`.

use anyhow::{Context, Result};
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration};
use tracing::{info, warn};

use crate::adb::AdbClient;

pub const XRAY_HTTP_PORT: u16 = 10809;
pub const XRAY_SOCKS_PORT: u16 = 10808;
pub const XRAY_TPROXY_PORT: u16 = 12345;
const XRAY_CONFIG_PATH: &str = "/tmp/ug_xray_config.json";

#[derive(Debug, Clone, Serialize)]
pub struct VmessProfile {
    pub title: String,
    pub address: String,
    pub port: u16,
    pub user_id: String,
    pub alter_id: u16,
    pub security: String,
    pub network: String,
    pub ws_host: String,
    pub ws_path: String,
    pub tls: bool,
}

#[derive(Default)]
pub struct XrayManager {
    child: Mutex<Option<Child>>,
    active_profile: Mutex<Option<VmessProfile>>,
    transparent_status: Mutex<String>,
}

impl XrayManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub async fn active_profile(&self) -> Option<VmessProfile> {
        self.active_profile.lock().await.clone()
    }

    pub async fn transparent_status(&self) -> String {
        self.transparent_status.lock().await.clone()
    }

    pub async fn is_running(&self) -> bool {
        let mut guard = self.child.lock().await;
        if let Some(ref mut c) = *guard {
            match c.try_wait() {
                Ok(None) => return true,
                _ => {
                    *guard = None;
                }
            }
        }
        false
    }

    /// Dừng Xray-Core, gỡ transparent iptables & gỡ proxy trên Android
    pub async fn stop(&self, adb: &AdbClient) {
        if let Some(mut c) = self.child.lock().await.take() {
            let _ = c.kill().await;
        }
        *self.active_profile.lock().await = None;
        *self.transparent_status.lock().await = "off".to_string();
        clear_redroid_transparent_proxy().await;

        if adb.is_device_ready().await {
            let _ = adb
                .run(&["shell", "settings", "put", "global", "http_proxy", ":0"], 4)
                .await;
            let rev = format!("tcp:{}", XRAY_HTTP_PORT);
            let _ = adb.run(&["reverse", "--remove", &rev], 3).await;
        }
    }

    /// Phân tích cấu hình Shadowrocket JSON hoặc link `vmess://`, khởi chạy Xray-core và gắn vào Android
    pub async fn start_from_input(&self, raw_input: &str, adb: &AdbClient) -> Result<VmessProfile> {
        let profile = parse_vmess_input(raw_input)?;
        let xray_cfg = build_xray_config(&profile);
        self.start_with_xray_config(profile.clone(), xray_cfg, adb)
            .await?;
        Ok(profile)
    }

    /// Hỗ trợ Proxy thủ công HTTP / SOCKS5 (`ip:port`, `ip:port:user:pass`, `http://...`, `socks5://...`)
    /// Kiểm tra sống trước khi áp dụng, sau đó chạy qua Xray Transparent Kernel DNAT (:12345) để 100% app không bị lỗi mạng!
    pub async fn start_from_proxy_url(
        &self,
        raw_proxy: &str,
        adb: &AdbClient,
    ) -> Result<(VmessProfile, Option<Value>)> {
        let parsed = parse_custom_proxy(raw_proxy)?;

        // Kiểm tra proxy còn sống trước khi gắn để tránh chết mạng toàn máy như khi nhập proxy hỏng
        let probe = Command::new("curl")
            .args([
                "-sS",
                "-m",
                "6",
                "--proxy",
                &parsed.curl_proxy_url(),
                "https://ipinfo.io/json",
            ])
            .output()
            .await
            .context("Không thể kiểm tra kết nối Proxy")?;

        let stdout = String::from_utf8_lossy(&probe.stdout).trim().to_string();
        let ip_info = serde_json::from_str::<Value>(&stdout)
            .ok()
            .filter(|v| v.get("ip").and_then(|x| x.as_str()).is_some());

        if !probe.status.success() || ip_info.is_none() {
            let err_hint = String::from_utf8_lossy(&probe.stderr).trim().to_string();
            anyhow::bail!(
                "Proxy {}:{} không phản hồi hoặc sai mật khẩu ({}). Giữ nguyên mạng hiện tại để tránh mất kết nối!",
                parsed.host,
                parsed.port,
                if err_hint.is_empty() { "timeout" } else { &err_hint }
            );
        }

        let profile = VmessProfile {
            title: format!("{} {}:{}", parsed.scheme.to_uppercase(), parsed.host, parsed.port),
            address: parsed.host.clone(),
            port: parsed.port,
            user_id: String::new(),
            alter_id: 0,
            security: parsed.scheme.clone(),
            network: parsed.scheme.clone(),
            ws_host: String::new(),
            ws_path: String::new(),
            tls: false,
        };
        let xray_cfg = build_custom_proxy_xray_config(&parsed);
        self.start_with_xray_config(profile.clone(), xray_cfg, adb)
            .await?;
        Ok((profile, ip_info))
    }

    async fn start_with_xray_config(
        &self,
        profile: VmessProfile,
        xray_cfg: Value,
        adb: &AdbClient,
    ) -> Result<()> {
        let xray_bin = ensure_xray_binary().await?;

        tokio::fs::write(XRAY_CONFIG_PATH, serde_json::to_string_pretty(&xray_cfg)?)
            .await
            .context("Không ghi được file cấu hình Xray")?;

        // Dừng tiến trình cũ nếu đang chạy
        if let Some(mut old) = self.child.lock().await.take() {
            let _ = old.kill().await;
            sleep(Duration::from_millis(150)).await;
        }

        info!(
            "Khởi chạy Xray '{}' -> {}:{} (proto={}, path={})",
            profile.title, profile.address, profile.port, profile.network, profile.ws_path
        );

        let child = Command::new(&xray_bin)
            .args(["run", "-c", XRAY_CONFIG_PATH])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("Không khởi chạy được {}", xray_bin))?;

        *self.child.lock().await = Some(child);
        *self.active_profile.lock().await = Some(profile.clone());

        // Chờ cổng 10809 & 12345 sẵn sàng (tối đa 2 giây)
        for _ in 0..20 {
            if tokio::net::TcpStream::connect(("127.0.0.1", XRAY_HTTP_PORT))
                .await
                .is_ok()
            {
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }

        if adb.is_device_ready().await {
            // CÁCH 1 (TỐT NHẤT CHO REDROID): Transparent Proxy tầng nhân Linux (iptables DNAT -> dokodemo-door:12345)
            // -> 100% mọi app (kể cả app bỏ qua/chặn http_proxy như 789Live, game Unity, raw TCP) đều đi qua IP vô hình!
            let eth0_out = match adb.run(&["shell", "ip addr show eth0"], 3).await {
                Ok((true, out, _)) => out,
                Ok((false, out, err)) => format!("eth0_err:{} {}", err, out),
                Err(e) => format!("eth0_exc:{}", e),
            };
            let is_docker_redroid = eth0_out.contains("inet 172.");

            if is_docker_redroid {
                let (ok, detail) = setup_redroid_transparent_proxy(&profile.address).await;
                if ok {
                    *self.transparent_status.lock().await =
                        format!("active (iptables DNAT -> :{} + no-QUIC)", XRAY_TPROXY_PORT);
                    // Xóa sạch global http_proxy để app chống proxy (anti-proxy/OBS_SEC) không phát hiện!
                    let _ = adb
                        .run(&["shell", "settings", "put", "global", "http_proxy", ":0"], 4)
                        .await;
                    info!(
                        "Đã bật Transparent Kernel Proxy (iptables DNAT -> Xray :{}) cho toàn bộ Redroid Android!",
                        XRAY_TPROXY_PORT
                    );
                    return Ok(());
                } else {
                    *self.transparent_status.lock().await = format!("iptables_failed: {}", detail);
                }
            } else {
                *self.transparent_status.lock().await = format!(
                    "not_redroid: {}",
                    eth0_out.chars().take(120).collect::<String>()
                );
            }

            // CÁCH 2 (Fallback cho Android Emulator / máy không có quyền iptables): gắn HTTP Proxy trực tiếp
            let mut candidates: Vec<String> = Vec::new();
            if let Ok((true, gw_out, _)) = adb
                .run(
                    &["shell", "ip route | awk '/^default/{print $3; exit}'"],
                    3,
                )
                .await
            {
                let gw = gw_out.trim().to_string();
                if !gw.is_empty() && gw.chars().all(|c| c.is_ascii_digit() || c == '.') {
                    candidates.push(gw);
                }
            }
            for host in ["172.17.0.1", "10.0.2.2"] {
                if !candidates.iter().any(|c| c == host) {
                    candidates.push(host.to_string());
                }
            }

            let mut selected: Option<String> = None;
            for host in candidates {
                let probe_cmd = format!(
                    "(toybox nc -w 2 {0} {1} </dev/null || nc -w 2 {0} {1} </dev/null) >/dev/null 2>&1",
                    host, XRAY_HTTP_PORT
                );
                if matches!(adb.run(&["shell", &probe_cmd], 4).await, Ok((true, _, _))) {
                    selected = Some(format!("{}:{}", host, XRAY_HTTP_PORT));
                    break;
                }
            }

            let proxy_addr = match selected {
                Some(addr) => addr,
                None => {
                    let port_spec = format!("tcp:{}", XRAY_HTTP_PORT);
                    let _ = adb.run(&["reverse", &port_spec, &port_spec], 5).await;
                    format!("127.0.0.1:{}", XRAY_HTTP_PORT)
                }
            };

            if let Ok((true, _, _)) = adb
                .run(
                    &["shell", "settings", "put", "global", "http_proxy", &proxy_addr],
                    5,
                )
                .await
            {
                info!(
                    "Đã gắn HTTP Proxy ({}) vào Android thành công!",
                    proxy_addr
                );
            } else {
                warn!("Không đặt được global http_proxy qua ADB");
            }
        }

        Ok(())
    }
}

/// Phân tích cả Shadowrocket JSON lẫn chuẩn `vmess://base64`
pub fn parse_vmess_input(raw: &str) -> Result<VmessProfile> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Cấu hình VMess đang trống");
    }

    let val: Value = if let Some(b64) = trimmed.strip_prefix("vmess://") {
        let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&cleaned)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&cleaned))
            .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&cleaned))
            .context("Không giải mã được chuỗi base64 vmess://")?;
        serde_json::from_slice(&decoded).context("JSON bên trong vmess:// không hợp lệ")?
    } else {
        serde_json::from_str(trimmed).context("Chuỗi JSON VMess không hợp lệ")?
    };

    let str_field = |keys: &[&str]| -> String {
        for k in keys {
            if let Some(v) = val.get(*k) {
                if let Some(s) = v.as_str() {
                    if !s.trim().is_empty() {
                        return s.trim().to_string();
                    }
                } else if let Some(n) = v.as_i64() {
                    return n.to_string();
                } else if let Some(n) = v.as_u64() {
                    return n.to_string();
                }
            }
        }
        String::new()
    };

    // Nhận diện định dạng Shadowrocket JSON vs V2RayN JSON:
    // Shadowrocket lưu địa chỉ ở "host", UUID tài khoản ở "password", SNI/WS Host ở "obfsParam", "obfs"="websocket"
    let is_shadowrocket = val.get("obfs").is_some()
        || val.get("obfsParam").is_some()
        || (val.get("password").is_some() && val.get("add").is_none());

    let address = if is_shadowrocket {
        str_field(&["host", "server", "add"])
    } else {
        str_field(&["add", "host", "server"])
    };
    if address.is_empty() {
        anyhow::bail!("Thiếu địa chỉ máy chủ (host / add)");
    }

    let port: u16 = str_field(&["port"])
        .parse()
        .context("Thiếu hoặc sai số cổng (port)")?;

    let user_id = if is_shadowrocket {
        str_field(&["password", "id", "uuid"])
    } else {
        str_field(&["id", "password", "uuid"])
    };
    if user_id.is_empty() {
        anyhow::bail!("Thiếu UUID người dùng VMess (password / id)");
    }

    let alter_id: u16 = str_field(&["alterId", "aid"]).parse().unwrap_or(0);
    let security = {
        let m = str_field(&["method", "scy", "security"]);
        if m.is_empty() { "auto".to_string() } else { m }
    };

    let obfs = str_field(&["obfs", "net"]).to_ascii_lowercase();
    let network = if obfs == "websocket" || obfs == "ws" {
        "ws".to_string()
    } else if obfs == "grpc" {
        "grpc".to_string()
    } else {
        "tcp".to_string()
    };

    let ws_host = if is_shadowrocket {
        str_field(&["obfsParam", "wsHost", "sni"])
    } else {
        str_field(&["host", "obfsParam", "sni"])
    };

    let ws_path = {
        let p = str_field(&["path"]);
        if p.is_empty() { "/".to_string() } else { p }
    };

    let tls_raw = str_field(&["tls"]).to_ascii_lowercase();
    let tls = tls_raw == "tls" || tls_raw == "1" || tls_raw == "true" || port == 443;

    let title = {
        let t = str_field(&["title", "ps", "name"]);
        if t.is_empty() {
            format!("VMess {}:{}", address, port)
        } else {
            t
        }
    };

    Ok(VmessProfile {
        title,
        address,
        port,
        user_id,
        alter_id,
        security,
        network,
        ws_host,
        ws_path,
        tls,
    })
}

pub fn build_xray_config(p: &VmessProfile) -> Value {
    let mut stream = json!({
        "network": p.network,
        "security": if p.tls { "tls" } else { "none" }
    });

    if p.network == "ws" {
        let mut ws = json!({ "path": p.ws_path });
        if !p.ws_host.is_empty() {
            ws["headers"] = json!({ "Host": p.ws_host });
        }
        stream["wsSettings"] = ws;
    }

    if p.tls && !p.ws_host.is_empty() {
        stream["tlsSettings"] = json!({
            "serverName": p.ws_host,
            "allowInsecure": true
        });
    }

    json!({
        "log": { "loglevel": "warning" },
        "inbounds": [
            {
                "tag": "http-in",
                "listen": "0.0.0.0",
                "port": XRAY_HTTP_PORT,
                "protocol": "http",
                "settings": { "allowTransparent": false }
            },
            {
                "tag": "socks-in",
                "listen": "0.0.0.0",
                "port": XRAY_SOCKS_PORT,
                "protocol": "socks",
                "settings": { "udp": true }
            },
            {
                "tag": "tproxy-in",
                "listen": "0.0.0.0",
                "port": XRAY_TPROXY_PORT,
                "protocol": "dokodemo-door",
                "settings": {
                    "network": "tcp,udp",
                    "followRedirect": true
                },
                "sniffing": {
                    "enabled": true,
                    "destOverride": ["http", "tls", "quic"]
                }
            }
        ],
        "outbounds": [
            {
                "tag": "vmess-out",
                "protocol": "vmess",
                "settings": {
                    "vnext": [{
                        "address": p.address,
                        "port": p.port,
                        "users": [{
                            "id": p.user_id,
                            "alterId": p.alter_id,
                            "security": p.security
                        }]
                    }]
                },
                "streamSettings": stream
            },
            {
                "tag": "direct",
                "protocol": "freedom"
            }
        ]
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomProxy {
    pub scheme: String, // "http" hoặc "socks"
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub pass: Option<String>,
}

impl CustomProxy {
    pub fn curl_proxy_url(&self) -> String {
        let proto = if self.scheme == "socks" {
            "socks5h"
        } else {
            "http"
        };
        match (&self.user, &self.pass) {
            (Some(u), Some(p)) if !u.is_empty() => {
                format!("{}://{}:{}@{}:{}", proto, u, p, self.host, self.port)
            }
            _ => format!("{}://{}:{}", proto, self.host, self.port),
        }
    }
}

/// Phân tích chuỗi proxy thủ công: `ip:port`, `ip:port:user:pass`, `http://[user:pass@]host:port`, `socks5://[user:pass@]host:port`
pub fn parse_custom_proxy(raw: &str) -> Result<CustomProxy> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Địa chỉ Proxy đang trống");
    }

    let (scheme, rest) = if let Some(s) = trimmed.strip_prefix("socks5h://") {
        ("socks".to_string(), s)
    } else if let Some(s) = trimmed.strip_prefix("socks5://") {
        ("socks".to_string(), s)
    } else if let Some(s) = trimmed.strip_prefix("socks://") {
        ("socks".to_string(), s)
    } else if let Some(s) = trimmed.strip_prefix("https://") {
        ("http".to_string(), s)
    } else if let Some(s) = trimmed.strip_prefix("http://") {
        ("http".to_string(), s)
    } else {
        ("http".to_string(), trimmed)
    };

    let rest = rest.trim_end_matches('/');

    // Dạng user:pass@host:port
    if let Some((auth, hostport)) = rest.rsplit_once('@') {
        let (host, port_s) = hostport
            .rsplit_once(':')
            .context("Thiếu cổng (:port) trong địa chỉ Proxy")?;
        let port: u16 = port_s.parse().context("Cổng Proxy không hợp lệ")?;
        let (u, p) = auth
            .split_once(':')
            .map(|(a, b)| (Some(a.to_string()), Some(b.to_string())))
            .unwrap_or((Some(auth.to_string()), Some(String::new())));
        if host.trim().is_empty() {
            anyhow::bail!("Thiếu IP/Host của Proxy");
        }
        return Ok(CustomProxy {
            scheme,
            host: host.trim().to_string(),
            port,
            user: u,
            pass: p,
        });
    }

    // Dạng ip:port:user:pass hoặc ip:port
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() == 2 {
        let host = parts[0].trim();
        let port: u16 = parts[1].trim().parse().context("Cổng Proxy không hợp lệ")?;
        if host.is_empty() {
            anyhow::bail!("Thiếu IP/Host của Proxy");
        }
        return Ok(CustomProxy {
            scheme,
            host: host.to_string(),
            port,
            user: None,
            pass: None,
        });
    } else if parts.len() == 4 {
        let host = parts[0].trim();
        let port: u16 = parts[1].trim().parse().context("Cổng Proxy không hợp lệ")?;
        if host.is_empty() {
            anyhow::bail!("Thiếu IP/Host của Proxy");
        }
        return Ok(CustomProxy {
            scheme,
            host: host.to_string(),
            port,
            user: Some(parts[2].to_string()),
            pass: Some(parts[3].to_string()),
        });
    }

    anyhow::bail!("Định dạng Proxy không hợp lệ (hỗ trợ ip:port, ip:port:user:pass, http://..., socks5://...)")
}

pub fn build_custom_proxy_xray_config(p: &CustomProxy) -> Value {
    let mut server = json!({
        "address": p.host,
        "port": p.port
    });
    if let (Some(u), Some(pass)) = (&p.user, &p.pass) {
        if !u.is_empty() {
            server["users"] = json!([{
                "user": u,
                "pass": pass
            }]);
        }
    }

    json!({
        "log": { "loglevel": "warning" },
        "inbounds": [
            {
                "tag": "http-in",
                "listen": "0.0.0.0",
                "port": XRAY_HTTP_PORT,
                "protocol": "http",
                "settings": { "allowTransparent": false }
            },
            {
                "tag": "socks-in",
                "listen": "0.0.0.0",
                "port": XRAY_SOCKS_PORT,
                "protocol": "socks",
                "settings": { "udp": true }
            },
            {
                "tag": "tproxy-in",
                "listen": "0.0.0.0",
                "port": XRAY_TPROXY_PORT,
                "protocol": "dokodemo-door",
                "settings": {
                    "network": "tcp,udp",
                    "followRedirect": true
                },
                "sniffing": {
                    "enabled": true,
                    "destOverride": ["http", "tls", "quic"]
                }
            }
        ],
        "outbounds": [
            {
                "tag": "proxy-out",
                "protocol": p.scheme,
                "settings": {
                    "servers": [server]
                }
            },
            {
                "tag": "direct",
                "protocol": "freedom"
            }
        ]
    })
}

/// Chuyển hướng trong suốt 100% lưu lượng TCP từ container Redroid (172.17.0.0/16) vào Xray dokodemo-door:12345
/// Đồng thời chặn UDP/443 (QUIC HTTP/3) trên FORWARD để Cronet/Chrome tự rơi về TCP/443 đi qua Xray, không rò rỉ IP máy chủ Mỹ!
async fn setup_redroid_transparent_proxy(vmess_host: &str) -> (bool, String) {
    let safe_host: String = vmess_host
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect();

    let script = format!(
        r#"
export PATH="/usr/sbin:/sbin:/usr/bin:/bin:$PATH"
IPT=$(command -v iptables || command -v iptables-nft || command -v iptables-legacy || true)
if [ -z "$IPT" ]; then
  echo "iptables binary not found" >&2
  exit 1
fi
GW_IP=$(ip -4 addr show docker0 2>/dev/null | awk '/inet /{{split($2,a,"/"); print a[1]; exit}}')
[ -z "$GW_IP" ] && GW_IP="172.17.0.1"
if ! $IPT -t nat -L UG_XRAY >/dev/null 2>&1; then
  $IPT -t nat -N UG_XRAY || exit 1
fi
$IPT -t nat -F UG_XRAY || exit 1
for net in 0.0.0.0/8 10.0.0.0/8 127.0.0.0/8 169.254.0.0/16 172.16.0.0/12 192.168.0.0/16 224.0.0.0/4 240.0.0.0/4; do
  $IPT -t nat -A UG_XRAY -d "$net" -j RETURN || exit 1
done
VMESS_IP="{host}"
if ! echo "$VMESS_IP" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$'; then
  VMESS_IP=$(getent ahostsv4 "{host}" 2>/dev/null | awk '{{print $1; exit}}' || true)
fi
if [ -n "$VMESS_IP" ]; then
  $IPT -t nat -A UG_XRAY -d "${{VMESS_IP}}/32" -j RETURN || exit 1
fi
$IPT -t nat -A UG_XRAY -p tcp -j DNAT --to-destination "${{GW_IP}}:{port}" || exit 1
while $IPT -t nat -D PREROUTING -s 172.17.0.0/16 -p tcp -j UG_XRAY 2>/dev/null; do :; done
$IPT -t nat -I PREROUTING 1 -s 172.17.0.0/16 -p tcp -j UG_XRAY || exit 1
$IPT -C INPUT -s 172.17.0.0/16 -p tcp --dport {port} -j ACCEPT 2>/dev/null || \
  $IPT -I INPUT 1 -s 172.17.0.0/16 -p tcp --dport {port} -j ACCEPT || true
$IPT -C FORWARD -s 172.17.0.0/16 -p udp --dport 443 -j REJECT --reject-with icmp-port-unreachable 2>/dev/null || \
  $IPT -I FORWARD 1 -s 172.17.0.0/16 -p udp --dport 443 -j REJECT --reject-with icmp-port-unreachable || true
"#,
        host = safe_host,
        port = XRAY_TPROXY_PORT
    );

    let (ok, err) = run_privileged_sh(&script).await;
    if !ok {
        warn!("Không thể cài iptables DNAT transparent proxy: {}", err);
    }
    (ok, err)
}

async fn clear_redroid_transparent_proxy() {
    let script = format!(
        r#"
export PATH="/usr/sbin:/sbin:/usr/bin:/bin:$PATH"
IPT=$(command -v iptables || command -v iptables-nft || command -v iptables-legacy || true)
[ -z "$IPT" ] && exit 0
while $IPT -t nat -D PREROUTING -s 172.17.0.0/16 -p tcp -j UG_XRAY 2>/dev/null; do :; done
$IPT -t nat -F UG_XRAY 2>/dev/null || true
$IPT -t nat -X UG_XRAY 2>/dev/null || true
$IPT -D INPUT -s 172.17.0.0/16 -p tcp --dport {port} -j ACCEPT 2>/dev/null || true
while $IPT -D FORWARD -s 172.17.0.0/16 -p udp --dport 443 -j REJECT --reject-with icmp-port-unreachable 2>/dev/null; do :; done
"#,
        port = XRAY_TPROXY_PORT
    );
    let _ = run_privileged_sh(&script).await;
}

async fn run_privileged_sh(script: &str) -> (bool, String) {
    let is_root = matches!(
        Command::new("id").arg("-u").output().await,
        Ok(o) if String::from_utf8_lossy(&o.stdout).trim() == "0"
    );
    let res = if is_root {
        Command::new("sh").args(["-c", script]).output().await
    } else {
        Command::new("sudo")
            .args(["-n", "sh", "-c", script])
            .output()
            .await
    };
    match res {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ),
        Err(e) => (false, e.to_string()),
    }
}

async fn ensure_xray_binary() -> Result<String> {
    for cand in ["/usr/local/bin/xray", "/usr/bin/xray", "/tmp/xray/xray"] {
        if Path::new(cand).exists() {
            return Ok(cand.to_string());
        }
    }

    let xray_zip_name = if std::env::consts::ARCH == "aarch64" {
        "Xray-linux-arm64-v8a.zip"
    } else {
        "Xray-linux-64.zip"
    };
    let dl_url = format!(
        "https://github.com/XTLS/Xray-core/releases/latest/download/{}",
        xray_zip_name
    );

    info!(
        "Chưa thấy xray-core — đang tải nhanh {} từ GitHub Releases...",
        xray_zip_name
    );
    let dl_dir = "/tmp/xray";
    tokio::fs::create_dir_all(dl_dir).await?;
    let zip_path = "/tmp/xray/xray.zip";

    let st = Command::new("curl")
        .args(["-fsSL", "-o", zip_path, &dl_url])
        .status()
        .await
        .context("Không tải được Xray-core")?;
    if !st.success() {
        anyhow::bail!("Tải {} thất bại", xray_zip_name);
    }

    let uz = Command::new("unzip")
        .args(["-oq", zip_path, "xray", "-d", dl_dir])
        .status()
        .await
        .context("Không giải nén được xray")?;
    if !uz.success() {
        anyhow::bail!("Giải nén xray thất bại");
    }

    let bin = "/tmp/xray/xray";
    let _ = Command::new("chmod").args(["+x", bin]).status().await;
    Ok(bin.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_shadowrocket_vmess_json() {
        let sample = r#"{
            "host": "10.0.0.1",
            "port": "80",
            "type": "Vmess",
            "uuid": "LOCAL-SHADOWROCKET-ID",
            "password": "11111111-2222-3333-4444-555555555555",
            "alterId": "0",
            "method": "auto",
            "obfs": "websocket",
            "obfsParam": "cdn.example.net",
            "path": "/ws-vn",
            "title": "VN HANOI"
        }"#;
        let p = parse_vmess_input(sample).unwrap();
        assert_eq!(p.address, "10.0.0.1");
        assert_eq!(p.port, 80);
        // Phải lấy `password` làm VMess user ID (không nhầm với Shadowrocket local uuid)
        assert_eq!(p.user_id, "11111111-2222-3333-4444-555555555555");
        assert_eq!(p.network, "ws");
        assert_eq!(p.ws_host, "cdn.example.net");
        assert_eq!(p.ws_path, "/ws-vn");
        assert!(!p.tls);

        let cfg = build_xray_config(&p);
        assert_eq!(cfg["outbounds"][0]["protocol"], "vmess");
        assert_eq!(
            cfg["outbounds"][0]["streamSettings"]["wsSettings"]["headers"]["Host"],
            "cdn.example.net"
        );
    }

    #[test]
    fn test_parse_custom_proxy_formats() {
        let p1 = parse_custom_proxy("1.2.3.4:8080").unwrap();
        assert_eq!(p1.scheme, "http");
        assert_eq!(p1.host, "1.2.3.4");
        assert_eq!(p1.port, 8080);
        assert_eq!(p1.curl_proxy_url(), "http://1.2.3.4:8080");

        let p2 = parse_custom_proxy("1.2.3.4:1080:alice:secret").unwrap();
        assert_eq!(p2.user.as_deref(), Some("alice"));
        assert_eq!(p2.pass.as_deref(), Some("secret"));
        assert_eq!(p2.curl_proxy_url(), "http://alice:secret@1.2.3.4:1080");

        let p3 = parse_custom_proxy("socks5://bob:pw@5.6.7.8:1080").unwrap();
        assert_eq!(p3.scheme, "socks");
        assert_eq!(p3.curl_proxy_url(), "socks5h://bob:pw@5.6.7.8:1080");

        let cfg = build_custom_proxy_xray_config(&p3);
        assert_eq!(cfg["outbounds"][0]["protocol"], "socks");
        assert_eq!(cfg["outbounds"][0]["settings"]["servers"][0]["port"], 1080);
    }
}
