use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, Query, State, WebSocketUpgrade},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tracing::info;

use crate::adb::{map_key_name, AdbClient};
use crate::backup;
use crate::config::QualityPreset;
use crate::protocol::{
    now_ms, ACTION_COLLAPSE, ACTION_NOTIFICATIONS, ACTION_QUICK_SETTINGS, TOUCH_ACTION_DOWN,
    TOUCH_ACTION_UP,
};
use crate::state::{AppState, ControlCommand, StreamMode};
use crate::ws::handle_stream_ws;

// Nhúng sẵn giao diện web vào binary để chạy độc lập không cần file rời
const EMBEDDED_INDEX_HTML: &str = include_str!("../web/index.html");
const EMBEDDED_STYLES_CSS: &str = include_str!("../web/styles.css");
const EMBEDDED_APP_JS: &str = include_str!("../web/app.js");

pub fn build_router(state: Arc<AppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        // Giao diện Web UGPhone
        .route("/", get(serve_index))
        .route("/index.html", get(serve_index))
        .route("/styles.css", get(serve_css))
        .route("/app.js", get(serve_js))
        // Kênh nhị phân siêu thấp độ trễ (Video + Touch + Key + Ping)
        .route("/ws/stream", get(ws_upgrade))
        // REST API đầy đủ tính năng & tương thích ngược
        .route("/api/ping", get(api_ping))
        .route("/api/status", get(api_status))
        .route("/api/screenshot", get(api_screenshot))
        .route("/api/screen.jpg", get(api_screenshot))
        .route("/api/launch", get(api_launch_get).post(api_launch_post))
        .route("/api/key", post(api_key))
        .route("/api/keyevent", post(api_key))
        .route("/api/tap", post(api_tap))
        .route("/api/swipe", post(api_swipe))
        .route("/api/text", post(api_text))
        .route("/api/rotate", post(api_rotate))
        .route("/api/quality", post(api_quality))
        .route("/api/shell", post(api_shell))
        .route("/api/install-url", post(api_install_url))
        .route(
            "/api/upload",
            post(api_upload_apk).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        // Hệ thống Sao lưu & Khôi phục dữ liệu Cloud Phone
        .route("/api/backups", get(api_backups_list))
        .route("/api/backups/create", post(api_backups_create))
        .route("/api/backups/restore", post(api_backups_restore))
        .route("/api/backups/download/:name", get(api_backups_download))
        .route("/api/backups/:name", delete(api_backups_delete))
        .route(
            "/api/backups/upload",
            post(api_backups_upload).layer(DefaultBodyLimit::max(1024 * 1024 * 1024)),
        )
        // Kiểm tra IP máy chủ & đổi Proxy / VMess (Việt Nam / Singapore) trực tiếp trên Android
        .route("/api/ip", get(api_ip_info))
        .route("/api/proxy", post(api_set_proxy))
        .route("/api/vmess", post(api_vmess_start).delete(api_vmess_stop))
        .layer(CompressionLayer::new())
        .layer(cors)
        .with_state(state)
}

async fn serve_index(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let path = state.config.web_dir.join("index.html");
    let body = tokio::fs::read_to_string(&path)
        .await
        .unwrap_or_else(|_| EMBEDDED_INDEX_HTML.to_string());
    (
        [
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        ],
        Html(body),
    )
}

async fn serve_css(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let path = state.config.web_dir.join("styles.css");
    let body = tokio::fs::read_to_string(&path)
        .await
        .unwrap_or_else(|_| EMBEDDED_STYLES_CSS.to_string());
    (
        [
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
        ],
        body,
    )
}

async fn serve_js(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let path = state.config.web_dir.join("app.js");
    let body = tokio::fs::read_to_string(&path)
        .await
        .unwrap_or_else(|_| EMBEDDED_APP_JS.to_string());
    (
        [
            (header::CACHE_CONTROL, "no-cache"),
            (
                header::CONTENT_TYPE,
                "application/javascript; charset=utf-8",
            ),
        ],
        body,
    )
}

async fn ws_upgrade(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_stream_ws(socket, state))
}

async fn api_ping(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "success": true,
        "engine": "cloud-pixel-phone-rust",
        "mode": state.stream_mode.read().as_str(),
        "server_ts_ms": now_ms(),
        "uptime_secs": state.uptime_secs()
    }))
}

async fn api_status(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let mode = *state.stream_mode.read();
    let (w, h) = *state.device_size.read();
    let preset = state.current_preset();
    let st = state.stats.read().clone();

    Json(serde_json::json!({
        "success": true,
        "engine": "Rust Tokio/Axum Ultra-Low-Latency",
        "stream_mode": mode.as_str(),
        "codec": mode.codec_label(),
        "is_demo": mode == StreamMode::VirtualDemo,
        "preset": {
            "id": preset.id(),
            "label": preset.label(),
            "max_fps": preset.max_fps(),
            "bitrate_kbps": preset.video_bit_rate() / 1000
        },
        "device": {
            "model": st.model,
            "brand": "Google",
            "android_version": st.android_version,
            "battery": format!("{}%", st.battery),
            "current_app": st.current_app,
            "ram_info": st.ram_info,
            "resolution": format!("{}x{}", w, h),
            "server_node": state.config.server_node
        },
        "metrics": {
            "fps": st.fps,
            "bitrate_kbps": st.bitrate_kbps,
            "encode_ms": st.encode_ms,
            "total_frames": st.total_frames,
            "dropped_frames": st.dropped_frames,
            "clients": state.client_count(),
            "uptime_secs": state.uptime_secs()
        }
    }))
}

async fn api_screenshot(
    State(state): State<Arc<AppState>>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let want_hd = params
        .get("hd")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
        || params.get("format").map(|v| v == "png").unwrap_or(false);

    if want_hd {
        // Thử chụp PNG gốc từ ADB trước nếu có thiết bị thật
        let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
        if adb.is_device_ready().await {
            if let Ok(png_bytes) = adb.screencap_png().await {
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "image/png"),
                        (header::CACHE_CONTROL, "no-store"),
                    ],
                    png_bytes,
                )
                    .into_response();
            }
        }
        // Hoặc mã hóa PNG lossless trực tiếp từ framebuffer RGBA trong RAM
        if let Some(raw) = state.latest_rgba.read().clone() {
            let mut png_out = Vec::new();
            let ok = {
                let mut encoder = png::Encoder::new(&mut png_out, raw.width, raw.height);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .and_then(|mut writer| writer.write_image_data(&raw.rgba))
                    .is_ok()
            };
            if ok {
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "image/png"),
                        (header::CACHE_CONTROL, "no-store"),
                    ],
                    png_out,
                )
                    .into_response();
            }
        }
    }

    if let Some(frame) = state.jpeg_tx.borrow().clone() {
        return (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            frame.jpeg_raw.to_vec(),
        )
            .into_response();
    }

    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({"success": false, "error": "Chưa có khung hình sẵn sàng"})),
    )
        .into_response()
}

#[derive(Deserialize)]
struct LaunchReq {
    app: String,
}

async fn api_launch_get(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LaunchReq>,
) -> Json<serde_json::Value> {
    let _ = state
        .control_tx
        .try_send(ControlCommand::LaunchApp(q.app.clone()));
    Json(serde_json::json!({"success": true, "app": q.app}))
}

async fn api_launch_post(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LaunchReq>,
) -> Json<serde_json::Value> {
    let _ = state
        .control_tx
        .try_send(ControlCommand::LaunchApp(req.app.clone()));
    Json(serde_json::json!({"success": true, "app": req.app}))
}

#[derive(Deserialize)]
struct KeyReq {
    key: Option<String>,
    keycode: Option<i32>,
}

async fn api_key(
    State(state): State<Arc<AppState>>,
    Json(req): Json<KeyReq>,
) -> Json<serde_json::Value> {
    if let Some(ref key_name) = req.key {
        let up = key_name.to_ascii_uppercase();
        if up == "NOTIFICATIONS" {
            let _ = state
                .control_tx
                .try_send(ControlCommand::QuickAction(ACTION_NOTIFICATIONS));
            return Json(serde_json::json!({"success": true, "key": up}));
        }
        if up == "QUICK_SETTINGS" {
            let _ = state
                .control_tx
                .try_send(ControlCommand::QuickAction(ACTION_QUICK_SETTINGS));
            return Json(serde_json::json!({"success": true, "key": up}));
        }
        if up == "COLLAPSE" {
            let _ = state
                .control_tx
                .try_send(ControlCommand::QuickAction(ACTION_COLLAPSE));
            return Json(serde_json::json!({"success": true, "key": up}));
        }
    }

    let code = req
        .key
        .as_deref()
        .and_then(map_key_name)
        .or(req.keycode)
        .unwrap_or(3);
    let _ = state.control_tx.try_send(ControlCommand::Key {
        action: 2,
        keycode: code,
        meta: 0,
    });
    Json(serde_json::json!({"success": true, "keycode": code}))
}

#[derive(Deserialize)]
struct TapReq {
    x: f32,
    y: f32,
}

async fn api_tap(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TapReq>,
) -> Json<serde_json::Value> {
    let (w, h) = *state.device_size.read();
    let x_norm = ((req.x / (w.max(1) as f32)).clamp(0.0, 1.0) * 65535.0) as u16;
    let y_norm = ((req.y / (h.max(1) as f32)).clamp(0.0, 1.0) * 65535.0) as u16;
    let _ = state.control_tx.try_send(ControlCommand::Touch {
        action: TOUCH_ACTION_DOWN,
        pointer_id: 1,
        x_norm,
        y_norm,
        pressure: 0xFFFF,
    });
    let _ = state.control_tx.try_send(ControlCommand::Touch {
        action: TOUCH_ACTION_UP,
        pointer_id: 1,
        x_norm,
        y_norm,
        pressure: 0,
    });
    Json(serde_json::json!({"success": true}))
}

#[derive(Deserialize)]
struct SwipeReq {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    duration: Option<u32>,
}

async fn api_swipe(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SwipeReq>,
) -> Json<serde_json::Value> {
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    let dur = req.duration.unwrap_or(200).clamp(50, 800);
    if adb.is_device_ready().await {
        let s1 = req.x1.to_string();
        let s2 = req.y1.to_string();
        let e1 = req.x2.to_string();
        let e2 = req.y2.to_string();
        let d = dur.to_string();
        let _ = adb
            .run(&["shell", "input", "swipe", &s1, &s2, &e1, &e2, &d], 5)
            .await;
    }
    Json(serde_json::json!({"success": true}))
}

#[derive(Deserialize)]
struct TextReq {
    text: String,
    paste: Option<bool>,
}

async fn api_text(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TextReq>,
) -> Json<serde_json::Value> {
    let _ = state.control_tx.try_send(ControlCommand::InjectText {
        paste: req.paste.unwrap_or(true),
        text: req.text.clone(),
    });
    Json(serde_json::json!({"success": true, "text": req.text}))
}

#[derive(Deserialize)]
struct RotateReq {
    orientation: u8,
}

async fn api_rotate(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RotateReq>,
) -> Json<serde_json::Value> {
    let _ = state
        .control_tx
        .try_send(ControlCommand::SetOrientation(req.orientation));
    Json(serde_json::json!({"success": true, "orientation": req.orientation}))
}

#[derive(Deserialize)]
struct QualityReq {
    preset_id: u8,
}

async fn api_quality(
    State(state): State<Arc<AppState>>,
    Json(req): Json<QualityReq>,
) -> Json<serde_json::Value> {
    let preset = QualityPreset::from_id(req.preset_id);
    let _ = state.quality_tx.send(preset);
    Json(serde_json::json!({
        "success": true,
        "preset_id": preset.id(),
        "label": preset.label()
    }))
}

#[derive(Deserialize)]
struct ShellReq {
    command: String,
}

#[derive(Serialize)]
struct ShellResp {
    success: bool,
    stdout: String,
    stderr: String,
}

async fn api_shell(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ShellReq>,
) -> Json<ShellResp> {
    let cmd = req.command.trim();
    if cmd.is_empty() {
        return Json(ShellResp {
            success: false,
            stdout: String::new(),
            stderr: "Thiếu lệnh command".to_string(),
        });
    }
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    if !adb.is_device_ready().await {
        return Json(ShellResp {
            success: true,
            stdout: format!(
                "[Virtual Pixel 10 Pro Demo] Đã nhận lệnh: {}\n(Kết nối Android Emulator/ADB để thực thi trực tiếp trên hệ điều hành thật)",
                cmd
            ),
            stderr: String::new(),
        });
    }

    match adb.run(&["shell", cmd], 15).await {
        Ok((ok, stdout, stderr)) => Json(ShellResp {
            success: ok,
            stdout,
            stderr,
        }),
        Err(e) => Json(ShellResp {
            success: false,
            stdout: String::new(),
            stderr: e.to_string(),
        }),
    }
}

#[derive(Deserialize)]
struct InstallUrlReq {
    url: String,
}

async fn api_install_url(
    State(state): State<Arc<AppState>>,
    Json(req): Json<InstallUrlReq>,
) -> (StatusCode, Json<serde_json::Value>) {
    let url = req.url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"success": false, "error": "URL phải bắt đầu bằng http:// hoặc https://"})),
        );
    }

    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    if !adb.is_device_ready().await {
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "message": "Chế độ Demo: đã mô phỏng tải & cài APK thành công!"
            })),
        );
    }

    let dl_url = normalize_apk_download_url(url);
    let tmp_path = std::env::temp_dir().join(format!("cloud_phone_{}.apk", now_ms()));
    let dl = tokio::process::Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&tmp_path)
        .arg(&dl_url)
        .status()
        .await;

    match dl {
        Ok(st) if st.success() => {
            let res = adb.install_apk(&tmp_path).await;
            let _ = tokio::fs::remove_file(&tmp_path).await;
            match res {
                Ok((true, out, _)) => (
                    StatusCode::OK,
                    Json(serde_json::json!({"success": true, "message": format!("Cài đặt thành công: {}", out)})),
                ),
                Ok((false, out, err)) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"success": false, "error": format!("{} {}", err, out).trim()})),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"success": false, "error": e.to_string()})),
                ),
            }
        }
        _ => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"success": false, "error": "Không thể tải file APK từ đường dẫn đã nhập"})),
            )
        }
    }
}

async fn api_upload_apk(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> (StatusCode, Json<serde_json::Value>) {
    while let Ok(Some(field)) = multipart.next_field().await {
        let filename = field
            .file_name()
            .unwrap_or("uploaded_app.apk")
            .to_string();
        if let Ok(bytes) = field.bytes().await {
            info!("Nhận file APK '{}' ({} KB)", filename, bytes.len() / 1024);
            let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
            if !adb.is_device_ready().await {
                return (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "success": true,
                        "filename": filename,
                        "message": format!("Chế độ Demo: đã tiếp nhận {} ({} KB)!", filename, bytes.len() / 1024)
                    })),
                );
            }

            let safe_name = filename.replace(['/', '\\', ' '], "_");
            let tmp_path = std::env::temp_dir().join(format!("{}_{}", now_ms(), safe_name));
            if let Err(e) = tokio::fs::write(&tmp_path, &bytes).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"success": false, "error": e.to_string()})),
                );
            }

            let res = adb.install_apk(&tmp_path).await;
            let _ = tokio::fs::remove_file(&tmp_path).await;

            return match res {
                Ok((true, out, _)) => (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "success": true,
                        "filename": filename,
                        "message": format!("Cài đặt thành công {}: {}", filename, out)
                    })),
                ),
                Ok((false, out, err)) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "success": false,
                        "filename": filename,
                        "error": format!("Lỗi cài APK: {} {}", err, out).trim()
                    })),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"success": false, "error": e.to_string()})),
                ),
            };
        }
    }

    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"success": false, "error": "Không tìm thấy file .apk trong request"})),
    )
}

// =============================================================================
// BACKUP & RESTORE CLOUD PHONE DATA API
// =============================================================================

async fn api_backups_list(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    match backup::list_backups(&state.config.backup_dir).await {
        Ok(items) => Json(serde_json::json!({
            "success": true,
            "backup_dir": state.config.backup_dir.to_string_lossy(),
            "backups": items
        })),
        Err(e) => Json(serde_json::json!({
            "success": false,
            "error": e.to_string(),
            "backups": []
        })),
    }
}

#[derive(Deserialize)]
struct CreateBackupReq {
    note: Option<String>,
}

async fn api_backups_create(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateBackupReq>,
) -> (StatusCode, Json<serde_json::Value>) {
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    let (model, android_ver) = {
        let st = state.stats.read();
        (st.model.clone(), st.android_version.clone())
    };
    let note = req.note.unwrap_or_default();

    match backup::create_backup(
        &state.config.backup_dir,
        &adb,
        &model,
        &android_ver,
        &note,
    )
    .await
    {
        Ok(meta) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "message": format!("Đã sao lưu {} ({} KB)", meta.filename, meta.size_bytes / 1024),
                "backup": meta
            })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "success": false,
                "error": e.to_string()
            })),
        ),
    }
}

#[derive(Deserialize)]
struct RestoreBackupReq {
    filename: String,
}

async fn api_backups_restore(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RestoreBackupReq>,
) -> (StatusCode, Json<serde_json::Value>) {
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    match backup::restore_backup(&state.config.backup_dir, &adb, &req.filename).await {
        Ok(msg) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "message": msg
            })),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "error": e.to_string()
            })),
        ),
    }
}

async fn api_backups_download(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Response {
    let Ok(safe) = backup::sanitize_backup_name(&name) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"success": false, "error": "Tên file không hợp lệ"})),
        )
            .into_response();
    };
    let file_path = state.config.backup_dir.join(&safe);
    match tokio::fs::read(&file_path).await {
        Ok(bytes) => {
            let disp = format!("attachment; filename=\"{}\"", safe);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/gzip".to_string()),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"success": false, "error": "Không tìm thấy bản sao lưu"})),
        )
            .into_response(),
    }
}

async fn api_backups_delete(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    match backup::delete_backup(&state.config.backup_dir, &name).await {
        Ok(()) => (
            StatusCode::OK,
            Json(serde_json::json!({"success": true, "message": format!("Đã xóa {}", name)})),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"success": false, "error": e.to_string()})),
        ),
    }
}

async fn api_backups_upload(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(e) = backup::ensure_backup_dir(&state.config.backup_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"success": false, "error": e.to_string()})),
        );
    }

    while let Ok(Some(field)) = multipart.next_field().await {
        let orig = field
            .file_name()
            .unwrap_or("uploaded_backup.tar.gz")
            .to_string();
        if let Ok(bytes) = field.bytes().await {
            let safe_name = format!(
                "uploaded_{}_{}",
                now_ms(),
                orig.replace(['/', '\\', ' '], "_")
            );
            let final_name = if safe_name.ends_with(".tar.gz") || safe_name.ends_with(".tgz") {
                safe_name
            } else {
                format!("{}.tar.gz", safe_name)
            };
            let dest = state.config.backup_dir.join(&final_name);
            if let Err(e) = tokio::fs::write(&dest, &bytes).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"success": false, "error": e.to_string()})),
                );
            }
            return (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "filename": final_name,
                    "message": format!("Đã tải lên bản sao lưu {} ({} KB)", final_name, bytes.len() / 1024)
                })),
            );
        }
    }

    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"success": false, "error": "Không tìm thấy file sao lưu .tar.gz"})),
    )
}

// =============================================================================
// IP REGION CHECK & SINGAPORE PROXY SWITCHER
// =============================================================================

async fn api_ip_info(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    let xray_running = state.xray.is_running().await;
    let active_vmess = state.xray.active_profile().await;

    let current_proxy = if adb.is_device_ready().await {
        adb.run(&["shell", "settings", "get", "global", "http_proxy"], 3)
            .await
            .ok()
            .map(|(_, o, _)| o)
            .filter(|s| !s.is_empty() && s != "null" && s != ":0")
            .unwrap_or_default()
    } else {
        String::new()
    };

    let mut cmd = tokio::process::Command::new("curl");
    cmd.args(["-s", "-m", "6"]);
    if xray_running {
        cmd.args([
            "--proxy",
            &format!("http://127.0.0.1:{}", crate::proxy::XRAY_HTTP_PORT),
        ]);
    }
    cmd.arg("https://ipinfo.io/json");

    let transparent_status = state.xray.transparent_status().await;

    if let Ok(res) = cmd.output().await {
        if res.status.success() {
            if let Ok(mut val) = serde_json::from_slice::<serde_json::Value>(&res.stdout) {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("success".into(), serde_json::json!(true));
                    obj.insert("android_proxy".into(), serde_json::json!(current_proxy));
                    obj.insert("xray_active".into(), serde_json::json!(xray_running));
                    obj.insert(
                        "transparent_status".into(),
                        serde_json::json!(transparent_status),
                    );
                    obj.insert(
                        "vmess_title".into(),
                        serde_json::json!(active_vmess.map(|p| p.title).unwrap_or_default()),
                    );
                    return Json(val);
                }
            }
        }
    }

    Json(serde_json::json!({
        "success": true,
        "ip": "unknown",
        "country": "??",
        "city": "",
        "org": "",
        "android_proxy": current_proxy,
        "xray_active": xray_running
    }))
}

#[derive(Deserialize)]
struct ProxyReq {
    proxy: String,
}

async fn api_set_proxy(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ProxyReq>,
) -> (StatusCode, Json<serde_json::Value>) {
    let proxy = req.proxy.trim();
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    if !adb.is_device_ready().await {
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "proxy": proxy,
                "message": "Chế độ Demo: đã lưu cấu hình Proxy"
            })),
        );
    }

    if proxy.is_empty() {
        state.xray.stop(&adb).await;
        return (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "proxy": "",
                "message": "Đã tắt Proxy & khôi phục mạng gốc trên Android"
            })),
        );
    }

    match state.xray.start_from_proxy_url(proxy, &adb).await {
        Ok((profile, ip_info)) => {
            let ip_str = ip_info
                .as_ref()
                .and_then(|v| v.get("ip"))
                .and_then(|v| v.as_str())
                .unwrap_or(&profile.address);
            let country = ip_info
                .as_ref()
                .and_then(|v| v.get("country"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "proxy": proxy,
                    "title": profile.title,
                    "ip": ip_info,
                    "message": format!("✅ Đã bật Transparent Proxy {} ({} {})!", profile.title, ip_str, country).trim().to_string()
                })),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "error": e.to_string()
            })),
        ),
    }
}

#[derive(Deserialize)]
struct VmessReq {
    config: String,
}

async fn api_vmess_start(
    State(state): State<Arc<AppState>>,
    Json(req): Json<VmessReq>,
) -> (StatusCode, Json<serde_json::Value>) {
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    match state.xray.start_from_input(&req.config, &adb).await {
        Ok(profile) => {
            let ip_check = tokio::process::Command::new("curl")
                .args([
                    "-s",
                    "-m",
                    "6",
                    "--proxy",
                    &format!("http://127.0.0.1:{}", crate::proxy::XRAY_HTTP_PORT),
                    "https://ipinfo.io/json",
                ])
                .output()
                .await
                .ok()
                .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());

            let ip_summary = ip_check
                .as_ref()
                .map(|v| {
                    let ip = v.get("ip").and_then(|x| x.as_str()).unwrap_or("?");
                    let cc = v.get("country").and_then(|x| x.as_str()).unwrap_or("??");
                    let city = v.get("city").and_then(|x| x.as_str()).unwrap_or("");
                    format!("{} ({} {})", ip, cc, city).trim().to_string()
                })
                .unwrap_or_else(|| format!("{}:{}", profile.address, profile.port));

            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "title": profile.title,
                    "ip_summary": ip_summary,
                    "message": format!("Đã bật VMess '{}' -> IP: {}", profile.title, ip_summary)
                })),
            )
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "error": e.to_string()
            })),
        ),
    }
}

async fn api_vmess_stop(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let adb = AdbClient::new(state.config.adb_bin.clone(), state.config.adb_serial.clone());
    state.xray.stop(&adb).await;
    Json(serde_json::json!({
        "success": true,
        "message": "Đã tắt VMess và khôi phục IP gốc"
    }))
}

fn normalize_apk_download_url(raw: &str) -> String {
    if let Some(idx) = raw.find("drive.google.com/file/d/") {
        let rest = &raw[idx + "drive.google.com/file/d/".len()..];
        let id: String = rest
            .chars()
            .take_while(|c| *c != '/' && *c != '?' && *c != '#')
            .collect();
        if !id.is_empty() {
            return format!(
                "https://drive.usercontent.google.com/download?id={}&export=download&confirm=t",
                id
            );
        }
    }
    raw.to_string()
}


