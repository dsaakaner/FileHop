pub mod server;

use server::filename::sanitize_filename_component;
use server::models::{
    AppSettings, ClipboardItem, DeviceInfo, DownloadTokenStatus, FileReceivedPayload,
};
use server::state::{AppState, ServerStatus, now_ms, now_secs};
use std::ffi::OsStr;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{Emitter, Manager, WindowEvent, command};
use tauri_plugin_opener::OpenerExt;

static CLOSE_ALLOWED: AtomicBool = AtomicBool::new(false);
const CLOSE_GUARD_TIMEOUT_SECS: u64 = 7;
pub const DISCOVERY_PORT: u16 = 7433;

struct CloseGuardSaveGuard(AppState);

impl CloseGuardSaveGuard {
    fn new(state: AppState) -> Self {
        state.close_guard_begin_save();
        Self(state)
    }
}

impl Drop for CloseGuardSaveGuard {
    fn drop(&mut self) {
        self.0.close_guard_end_save();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeaconInfo {
    pub name: String,
    pub ip: String,
}

pub fn parse_beacon_message(msg: &str) -> Option<BeaconInfo> {
    if !msg.starts_with("BEACON|") {
        return None;
    }
    let parts: Vec<&str> = msg.trim().split('|').collect();
    if parts.len() != 3 {
        return None;
    }
    let name = sanitize_device_name(parts[1])?;
    let ip_str = parts[2].trim();
    let parsed_ip = ip_str.parse::<IpAddr>().ok()?;
    Some(BeaconInfo {
        name,
        ip: parsed_ip.to_string(),
    })
}

pub fn is_self_discovery_ip(ip: &str, active_ip: &str, local_ips: &[String]) -> bool {
    if ip == active_ip && !active_ip.is_empty() {
        return true;
    }
    local_ips.iter().any(|o| o == ip)
}

#[command]
async fn get_incoming_queue(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<FileReceivedPayload>, String> {
    let q = state.incoming_queue.lock().await;
    Ok(q.iter().map(|i| i.payload.clone()).collect())
}

#[command]
async fn save_incoming_file(
    id: String,
    dest_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let _close_guard_save = CloseGuardSaveGuard::new(state.inner().clone());
    if state.take_discarded_incoming(&id).await {
        return Err("Входящий файл уже был отклонён".to_string());
    }
    let payload = state
        .remove_incoming_by_id(&id)
        .await
        .ok_or_else(|| "Входящий файл не найден или уже обработан".to_string())?;
    let temp = PathBuf::from(&payload.temp_path);
    if !state.is_path_in_temp_dir(&temp) {
        let _ = state.enqueue_incoming(payload).await;
        if let Some(h) = &state.app_handle {
            let _ = h.emit("incoming-queue-updated", ());
        }
        return Err("Недопустимый путь временного файла".to_string());
    }
    if let Err(e) = tokio::fs::copy(&temp, &dest_path).await {
        if state.take_discarded_incoming(&id).await {
            let _ = tokio::fs::remove_file(&temp).await;
            if let Some(h) = &state.app_handle {
                let _ = h.emit("incoming-queue-updated", ());
            }
            return Err("Входящий файл был отклонён во время сохранения".to_string());
        }
        let _ = state.enqueue_incoming(payload).await;
        if let Some(h) = &state.app_handle {
            let _ = h.emit("incoming-queue-updated", ());
        }
        return Err(format!("Ошибка сохранения: {}", e));
    }
    if state.take_discarded_incoming(&id).await {
        let _ = tokio::fs::remove_file(&dest_path).await;
        let _ = tokio::fs::remove_file(&temp).await;
        if let Some(h) = &state.app_handle {
            let _ = h.emit("incoming-queue-updated", ());
        }
        return Err("Входящий файл был отклонён во время сохранения".to_string());
    }
    let _ = tokio::fs::remove_file(&temp).await;
    if let Some(h) = &state.app_handle {
        let _ = h.emit("incoming-queue-updated", ());
    }
    Ok("Файл успешно сохранен".to_string())
}

#[command]
async fn discard_incoming_file(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    if let Some(payload) = state.remove_incoming_by_id(&id).await {
        let temp = PathBuf::from(&payload.temp_path);
        if state.is_path_in_temp_dir(&temp) {
            let _ = tokio::fs::remove_file(&temp).await;
        }
        if let Some(h) = &state.app_handle {
            let _ = h.emit("incoming-queue-updated", ());
        }
    } else {
        // If save is in progress, mark for deterministic resolution on save completion.
        state.mark_incoming_discarded(&id).await;
    }
    Ok(())
}

#[command]
async fn prepare_file_for_download(
    file_path: String,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let token = format!("{:016x}", rand::random::<u64>());

    let path = Path::new(&file_path);
    let meta = tokio::fs::metadata(&file_path)
        .await
        .map_err(|e| format!("Не удалось прочитать файл: {}", e))?;
    if !meta.is_file() {
        return Err("Можно отправлять только обычные файлы".to_string());
    }
    let filename = path
        .file_name()
        .unwrap_or_else(|| OsStr::new("unknown"))
        .to_string_lossy()
        .to_string();
    let filename = sanitize_filename_component(&filename);
    let size = meta.len();

    state
        .add_pending_download(token.clone(), filename, file_path, size, false)
        .await;
    Ok(token)
}

#[command]
async fn revoke_download_token(
    token: String,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state.revoke_pending_download(&token).await)
}

#[command]
async fn list_download_tokens(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<DownloadTokenStatus>, String> {
    Ok(state.list_pending_downloads().await)
}

use std::sync::Arc as StdArc;
static SEND_CANCEL: std::sync::OnceLock<StdArc<AtomicBool>> = std::sync::OnceLock::new();

fn send_cancel_flag() -> StdArc<AtomicBool> {
    SEND_CANCEL
        .get_or_init(|| StdArc::new(AtomicBool::new(false)))
        .clone()
}

#[command]
async fn cancel_send_file() -> Result<(), String> {
    send_cancel_flag().store(true, Ordering::SeqCst);
    Ok(())
}

#[command]
async fn respond_pc_transfer(
    id: String,
    accepted: bool,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state.resolve_pc_decision(&id, accepted).await)
}

#[command]
async fn get_clipboard_history(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ClipboardItem>, String> {
    Ok(state.clipboard_list().await)
}

#[command]
async fn clear_clipboard_history(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.clipboard_clear().await;
    Ok(())
}

#[command]
async fn set_clipboard_sync_enabled(
    enabled: bool,
    ack_warning: bool,
    state: tauri::State<'_, AppState>,
) -> Result<AppSettings, String> {
    {
        let mut s = state.settings.write().await;
        if enabled && !s.clipboard_warning_ack && !ack_warning {
            return Err("Требуется подтверждение предупреждения".to_string());
        }
        if enabled && ack_warning {
            s.clipboard_warning_ack = true;
        }
        s.clipboard_sync_enabled = enabled;
        if !enabled {
            // keep warning ack; history can remain in memory until cleared? requirement says clear history button exists; disabling should not silently send. Keep history but user can clear. We'll keep.
        }
    }
    state.save_settings_to_disk().await?;
    Ok(state.settings.read().await.clone())
}

#[command]
async fn push_clipboard_text(
    text: String,
    state: tauri::State<'_, AppState>,
) -> Result<ClipboardItem, String> {
    if !state.clipboard_enabled().await {
        return Err("Синхронизация буфера отключена".to_string());
    }
    if !state.clipboard_check_rate("desktop:push").await {
        return Err("Слишком много запросов буфера".to_string());
    }
    state
        .clipboard_add_text(text, "desktop".to_string())
        .await
        .map_err(|e| {
            if e == "duplicate" {
                "Элемент уже есть в истории".to_string()
            } else {
                e
            }
        })
}

#[command]
async fn respond_pc_clipboard(
    id: String,
    accepted: bool,
    state: tauri::State<'_, AppState>,
) -> Result<bool, String> {
    Ok(state.resolve_pc_clipboard_decision(&id, accepted).await)
}

#[command]
async fn send_clipboard_to_device(
    target_ip: String,
    text: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    if !state.clipboard_enabled().await {
        return Err("Синхронизация буфера отключена".to_string());
    }
    if !state.clipboard_check_rate("desktop:pc-send").await {
        return Err("Слишком много запросов буфера".to_string());
    }
    let ip: IpAddr = target_ip
        .trim()
        .parse()
        .map_err(|_| "Некорректный IP-адрес получателя".to_string())?;
    let size = text.len();
    if size == 0 || size > server::state::CLIPBOARD_MAX_TEXT_BYTES {
        return Err(format!(
            "Недопустимый размер текста (макс. {} байт)",
            server::state::CLIPBOARD_MAX_TEXT_BYTES
        ));
    }
    let sender_name = hostname::get()
        .map(|h| sanitize_filename_component(&h.to_string_lossy()))
        .unwrap_or_else(|_| "FileHop-PC".to_string());
    let url = match ip {
        IpAddr::V4(v4) => format!("http://{}:7431/clipboard/pc", v4),
        IpAddr::V6(v6) => format!("http://[{}]:7431/clipboard/pc", v6),
    };
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Ошибка запроса: {}", e))?;
    let resp = client
        .post(&url)
        .header("X-FileHop-Clipboard", "2")
        .header("X-FileHop-Sender-Name", sender_name)
        .json(&serde_json::json!({"text": text}))
        .send()
        .await
        .map_err(|e| format!("Ошибка чтения: {}", e))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        let _ = state.clipboard_add_text(text, format!("pc:{ip}")).await;
        return Ok(());
    }
    if status == reqwest::StatusCode::UPGRADE_REQUIRED {
        return Err("Целевой клиент не поддерживает подтверждение буфера. Обновите FileHop на обеих устройствах.".to_string());
    }
    Err(if body.is_empty() {
        format!("Ошибка получателя: {}", status)
    } else {
        body
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CloseGuardState {
    has_unsaved: bool,
    incoming_count: usize,
    pending_pc_count: usize,
    pending_pc_clipboard_count: usize,
}

#[command]
async fn get_close_guard_state(
    state: tauri::State<'_, AppState>,
) -> Result<CloseGuardState, String> {
    let (has_unsaved, incoming_count, pending_pc_count, pending_pc_clipboard_count) =
        state.close_guard_state().await;
    Ok(CloseGuardState {
        has_unsaved,
        incoming_count,
        pending_pc_count,
        pending_pc_clipboard_count,
    })
}

#[command]
async fn discard_unsaved_and_close(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.close_guard_cancel();
    // Best-effort cleanup: errors must not block close.
    let _ = state.discard_all_unsaved_incoming().await;
    let _ = state.reject_all_pending_pc_decisions().await;
    let _ = state.reject_all_pending_pc_clipboard_decisions().await;
    CLOSE_ALLOWED.store(true, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    } else {
        app.exit(0);
    }
    Ok(())
}

#[command]
async fn allow_window_close(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.close_guard_cancel();
    CLOSE_ALLOWED.store(true, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    } else {
        app.exit(0);
    }
    Ok(())
}

#[command]
async fn ack_close_guard(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.close_guard_ack();
    Ok(())
}

#[command]
async fn cancel_close_guard(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.close_guard_cancel();
    Ok(())
}

#[command]
async fn begin_close_guard_save(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.close_guard_begin_save();
    Ok(())
}

#[command]
async fn end_close_guard_save(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.close_guard_end_save();
    Ok(())
}

#[command]
async fn rotate_access_code(state: tauri::State<'_, AppState>) -> Result<String, String> {
    Ok(state.rotate_access_code().await)
}

#[command]
async fn send_file_to_device(
    target_ip: String,
    file_path: String,
    app: tauri::AppHandle,
) -> Result<(), String> {
    use tokio::io::AsyncReadExt;

    let ip: IpAddr = target_ip
        .trim()
        .parse()
        .map_err(|_| "Некорректный IP-адрес устройства".to_string())?;

    let filename = sanitize_filename_component(
        &Path::new(&file_path)
            .file_name()
            .unwrap_or_else(|| OsStr::new("unknown"))
            .to_string_lossy(),
    );
    let total = tokio::fs::metadata(&file_path)
        .await
        .map_err(|e| format!("Ошибка чтения файла: {}", e))?
        .len();
    let sender_name = hostname::get()
        .map(|h| sanitize_filename_component(&h.to_string_lossy()))
        .unwrap_or_else(|_| "FileHop-PC".to_string());

    let cancel = send_cancel_flag();
    cancel.store(false, Ordering::SeqCst);

    let boundary = format!("----FileHopBoundary{:016x}", rand::random::<u64>());
    let header = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let footer = format!("\r\n--{boundary}--\r\n");

    let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Vec<u8>>>(8);
    let progress_app = app.clone();
    let source = file_path.clone();
    let cancel_task = cancel.clone();
    tokio::spawn(async move {
        if tx.send(Ok(header.into_bytes())).await.is_err() {
            return;
        }
        let mut file = match tokio::fs::File::open(&source).await {
            Ok(file) => file,
            Err(e) => {
                let _ = tx.send(Err(e)).await;
                return;
            }
        };
        let mut buf = vec![0u8; 256 * 1024];
        let mut sent = 0u64;
        let mut last_emit = std::time::Instant::now();
        let _ = progress_app.emit(
            "transfer-progress",
            serde_json::json!({"percent": 0u32, "sent": 0u64, "total": total}),
        );
        loop {
            if cancel_task.load(Ordering::SeqCst) {
                let _ = tx
                    .send(Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "cancelled",
                    )))
                    .await;
                return;
            }
            match file.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    sent += n as u64;
                    let percent = sent.saturating_mul(100).checked_div(total).unwrap_or(0) as u32;
                    if last_emit.elapsed() >= Duration::from_millis(150) || sent == total {
                        last_emit = std::time::Instant::now();
                        let _ = progress_app.emit(
                            "transfer-progress",
                            serde_json::json!({"percent": percent, "sent": sent, "total": total}),
                        );
                    }
                    if tx.send(Ok(buf[..n].to_vec())).await.is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e)).await;
                    return;
                }
            }
        }
        let _ = tx.send(Ok(footer.into_bytes())).await;
    });

    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    let body = reqwest::Body::wrap_stream(stream);
    let url = match ip {
        IpAddr::V4(v4) => format!("http://{}:7431/upload_pc", v4),
        IpAddr::V6(v6) => format!("http://[{}]:7431/upload_pc", v6),
    };

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(60 * 60))
        .build()
        .map_err(|e| format!("Ошибка клиента: {}", e))?;

    let response = client
        .post(&url)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={}", boundary),
        )
        .header("X-FileHop-PC-Upload", "2")
        .header("X-FileHop-Sender-Name", sender_name)
        .body(body)
        .send()
        .await
        .map_err(|e| {
            let msg = if cancel.load(Ordering::SeqCst) {
                "Передача отменена пользователем".to_string()
            } else if e.is_timeout() {
                "Таймаут передачи. Проверьте соединение и повторите попытку.".to_string()
            } else if e.is_connect() {
                "Не удалось подключиться к устройству. Проверьте, запущен ли FileHop на получателе."
                    .to_string()
            } else {
                format!("Ошибка сети: {}", e)
            };
            let _ = app.emit(
                "transfer-complete",
                serde_json::json!({"status": "error", "message": msg}),
            );
            msg
        })?;

    let status = response.status();
    let body_text = response.text().await.unwrap_or_default();
    if status.is_success() {
        let _ = app.emit(
            "transfer-progress",
            serde_json::json!({"percent": 100u32, "sent": total, "total": total}),
        );
        let _ = app.emit(
            "transfer-complete",
            serde_json::json!({"status": "success", "message": "Файл успешно отправлен!"}),
        );
        Ok(())
    } else {
        let msg = if body_text.is_empty() {
            format!("Ошибка сервера: {}", status)
        } else {
            body_text
        };
        let _ = app.emit(
            "transfer-complete",
            serde_json::json!({"status": "error", "message": msg}),
        );
        Err(msg)
    }
}

#[command]
async fn get_devices(state: tauri::State<'_, AppState>) -> Result<Vec<DeviceInfo>, String> {
    let now = now_secs();
    let mut devices = state.devices.write().await;
    devices.retain(|d| now.saturating_sub(d.last_seen) < 10);
    Ok(devices.clone())
}

fn validate_manual_ip(ip: &str) -> Result<String, String> {
    let trimmed = ip.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let parsed: IpAddr = trimmed.parse().map_err(|_| {
        "Некорректный IP-адрес. Используйте IPv4, например 192.168.1.10".to_string()
    })?;
    match parsed {
        IpAddr::V4(v4) => Ok(v4.to_string()),
        IpAddr::V6(_) => Err("Поддерживается только IPv4-адрес".to_string()),
    }
}

#[command]
async fn update_settings(
    theme: String,
    manual_ip: String,
    state: tauri::State<'_, AppState>,
) -> Result<AppSettings, String> {
    let normalized_ip = validate_manual_ip(&manual_ip)?;
    let normalized_theme = match theme.as_str() {
        "light" | "dark" | "system" => theme,
        _ => "system".to_string(),
    };
    {
        let mut settings = state.settings.write().await;
        settings.theme = normalized_theme;
        settings.manual_ip = normalized_ip;
    }
    state.save_settings_to_disk().await?;
    Ok(state.settings.read().await.clone())
}

#[command]
async fn get_settings(state: tauri::State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings.read().await.clone())
}

#[command]
async fn get_server_status(state: tauri::State<'_, AppState>) -> Result<ServerStatus, String> {
    Ok(state.server_status.read().await.clone())
}

#[command]
async fn get_access_code(state: tauri::State<'_, AppState>) -> Result<String, String> {
    Ok(state.access_code.read().await.clone())
}

#[command]
async fn get_active_ip(state: tauri::State<'_, AppState>) -> Result<String, String> {
    Ok(state.get_active_ip().await)
}

async fn apply_firewall_status(state: &AppState, status: server::firewall::FirewallStatus) {
    let mut server_status = state.server_status.write().await;
    server_status.firewall_ok = status.state == server::firewall::FirewallState::Ok;
    server_status.firewall_state = status.state.as_str().to_string();
    server_status.firewall_message = Some(status.message);
    server_status.firewall_manual_command = status.manual_command;
}

#[command]
async fn refresh_firewall_status(
    state: tauri::State<'_, AppState>,
) -> Result<ServerStatus, String> {
    let status = tokio::task::spawn_blocking(server::firewall::inspect_rules)
        .await
        .map_err(|error| format!("Не удалось проверить брандмауэр: {}", error))?;
    let state = state.inner().clone();
    apply_firewall_status(&state, status).await;
    Ok(state.server_status.read().await.clone())
}

const EXTERNAL_LINKS: &[(&str, &str)] = &[
    ("boosty", "https://boosty.to/xdavid/donate"),
    ("repository", "https://github.com/dsaakaner/FileHop"),
];

#[command]
fn get_app_version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

fn resolve_external_link(target: &str) -> Option<&'static str> {
    EXTERNAL_LINKS
        .iter()
        .find(|(key, _)| *key == target)
        .map(|(_, url)| *url)
}

#[command]
fn open_external_link(app: tauri::AppHandle, target: String) -> Result<(), String> {
    let url = resolve_external_link(&target).ok_or_else(|| "Ссылка недоступна".to_string())?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| format!("Не удалось открыть ссылку: {error}"))
}

fn sanitize_device_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cleaned: String = trimmed.chars().take(64).collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn start_background(state: AppState) {
    // HTTP server
    let http_state = state.clone();
    tauri::async_runtime::spawn(async move {
        let ip = http_state.get_active_ip().await;
        let router = server::create_router(http_state.clone());
        match tokio::net::TcpListener::bind("0.0.0.0:7431").await {
            Ok(listener) => {
                {
                    let mut st = http_state.server_status.write().await;
                    st.http_ok = true;
                    st.http_error = None;
                }
                println!("[Server] FileHop HTTP running on http://{}:7431", ip);

                let cleanup_state = http_state.clone();
                tauri::async_runtime::spawn(async move {
                    let mut interval = tokio::time::interval(Duration::from_secs(60));
                    loop {
                        interval.tick().await;
                        cleanup_state.cleanup_expired_downloads().await;
                        cleanup_state.cleanup_rate_limits().await;
                    }
                });

                if let Err(e) = axum::serve(
                    listener,
                    router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
                )
                .await
                {
                    let msg = format!("Ошибка HTTP-сервера: {}", e);
                    eprintln!("[Server] {}", msg);
                    let mut st = http_state.server_status.write().await;
                    st.http_ok = false;
                    st.http_error = Some(msg);
                }
            }
            Err(e) => {
                let msg = format!("Не удалось слушать порт 7431: {}", e);
                eprintln!("[Server] {}", msg);
                let mut st = http_state.server_status.write().await;
                st.http_ok = false;
                st.http_error = Some(msg);
            }
        }
    });

    // UDP beacon sender
    let sender_state = state.clone();
    tauri::async_runtime::spawn(async move {
        let hostname = hostname::get()
            .unwrap_or_else(|_| std::ffi::OsString::from("Unknown-PC"))
            .to_string_lossy()
            .chars()
            .take(64)
            .collect::<String>();

        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let manual_ip = {
                let settings = sender_state.settings.read().await;
                settings.manual_ip.parse::<Ipv4Addr>().ok()
            };
            let interfaces = server::network::list_lan_interfaces();
            let targets = server::network::select_beacon_targets(&interfaces, manual_ip);
            let active_ip = server::network::find_active_ip(&interfaces, manual_ip);
            let interface_summary = interfaces
                .iter()
                .map(server::network::interface_summary)
                .collect::<Vec<_>>();

            if targets.is_empty() {
                let msg = "Не найден подходящий LAN-интерфейс для discovery. Проверьте сетевой адаптер или укажите IP вручную в настройках.".to_string();
                eprintln!("[UDP] {}", msg);
                let mut st = sender_state.server_status.write().await;
                st.discovery_sender_ok = false;
                st.discovery_sender_error = Some(msg);
                st.active_ip = active_ip.map(|ip| ip.to_string()).unwrap_or_default();
                st.discovery_interfaces = interface_summary;
                continue;
            }

            let mut sent = 0usize;
            let mut errors = Vec::new();
            for target in &targets {
                let socket = match tokio::net::UdpSocket::bind(SocketAddr::from((
                    target.source_ip,
                    0,
                )))
                .await
                {
                    Ok(socket) => socket,
                    Err(error) => {
                        errors.push(format!(
                            "{}: не удалось привязать {}: {}",
                            target.interface_name, target.source_ip, error
                        ));
                        continue;
                    }
                };
                if let Err(error) = socket.set_broadcast(true) {
                    errors.push(format!(
                        "{}: не удалось включить broadcast: {}",
                        target.interface_name, error
                    ));
                    continue;
                }
                let destination = SocketAddr::from((target.destination, DISCOVERY_PORT));
                let message = format!("BEACON|{}|{}", hostname, target.source_ip);
                match socket.send_to(message.as_bytes(), destination).await {
                    Ok(sent_bytes) if sent_bytes == message.len() => sent += 1,
                    Ok(sent_bytes) => errors.push(format!(
                        "{}: отправлено {} из {} байт",
                        target.interface_name,
                        sent_bytes,
                        message.len()
                    )),
                    Err(error) => errors.push(format!(
                        "{}: {} → {}: {}",
                        target.interface_name, target.source_ip, target.destination, error
                    )),
                }
            }

            let mut st = sender_state.server_status.write().await;
            st.discovery_sender_ok = sent > 0;
            st.discovery_sender_error = if errors.is_empty() {
                None
            } else {
                Some(errors.join("; "))
            };
            st.active_ip = active_ip.map(|ip| ip.to_string()).unwrap_or_default();
            st.discovery_interfaces = interface_summary;
        }
    });

    // UDP beacon receiver
    let recv_state = state.clone();
    tauri::async_runtime::spawn(async move {
        let socket = match tokio::net::UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).await {
            Ok(s) => s,
            Err(e) => {
                let msg = format!("Не удалось слушать порт {}: {}", DISCOVERY_PORT, e);
                eprintln!("[UDP] {}", msg);
                let mut st = recv_state.server_status.write().await;
                st.discovery_receiver_ok = false;
                st.discovery_receiver_error = Some(msg);
                return;
            }
        };
        {
            let mut st = recv_state.server_status.write().await;
            st.discovery_receiver_ok = true;
            st.discovery_receiver_error = None;
        }

        let mut buf = [0u8; 2048];
        let mut last_update: std::collections::HashMap<String, u64> =
            std::collections::HashMap::new();
        loop {
            let (len, _addr) = match socket.recv_from(&mut buf).await {
                Ok(v) => v,
                Err(_) => continue,
            };
            if len == 0 || len > 1024 {
                continue;
            }
            let msg = String::from_utf8_lossy(&buf[..len]);
            let Some(beacon) = parse_beacon_message(&msg) else {
                continue;
            };
            let name = beacon.name;
            let ip = beacon.ip;

            // ignore self
            let active_ip = recv_state.get_active_ip().await;
            let own_ips = server::state::list_local_ipv4s();
            if is_self_discovery_ip(&ip, &active_ip, &own_ips) {
                continue;
            }

            let now = now_secs();
            if let Some(prev) = last_update.get(&ip)
                && now.saturating_sub(*prev) < 1
            {
                continue;
            }
            last_update.insert(ip.clone(), now);
            last_update.retain(|_, t| now.saturating_sub(*t) < 30);

            let mut devices = recv_state.devices.write().await;
            if let Some(pos) = devices.iter().position(|d| d.ip == ip) {
                devices[pos].last_seen = now;
                devices[pos].name = name;
            } else {
                devices.push(DeviceInfo {
                    name,
                    ip,
                    last_seen: now,
                });
            }
            devices.retain(|d| now.saturating_sub(d.last_seen) < 10);
        }
    });

    // periodic device cleanup (B4)
    let cleanup_devices_state = state;
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        loop {
            interval.tick().await;
            let now = now_secs();
            let mut devices = cleanup_devices_state.devices.write().await;
            devices.retain(|d| now.saturating_sub(d.last_seen) < 10);
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(e) =
        tauri::Builder::default()
            .plugin(tauri_plugin_dialog::init())
            .plugin(tauri_plugin_opener::init())
            .invoke_handler(tauri::generate_handler![
                get_incoming_queue,
                save_incoming_file,
                discard_incoming_file,
                prepare_file_for_download,
                revoke_download_token,
                list_download_tokens,
                send_file_to_device,
                cancel_send_file,
                respond_pc_transfer,
                get_close_guard_state,
                discard_unsaved_and_close,
                allow_window_close,
                ack_close_guard,
                cancel_close_guard,
                begin_close_guard_save,
                end_close_guard_save,
                get_clipboard_history,
                clear_clipboard_history,
                set_clipboard_sync_enabled,
                push_clipboard_text,
                respond_pc_clipboard,
                send_clipboard_to_device,
                rotate_access_code,
                get_devices,
                update_settings,
                get_settings,
                get_server_status,
                get_access_code,
                get_active_ip,
                refresh_firewall_status,
                get_app_version,
                open_external_link
            ])
            .on_window_event(|window, event| {
                if window.label() != "main" {
                    return;
                }
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if CLOSE_ALLOWED.swap(false, Ordering::SeqCst) {
                        return;
                    }
                    api.prevent_close();
                    let app = window.app_handle().clone();
                    let state = app.state::<AppState>().inner().clone();
                    tauri::async_runtime::spawn(async move {
                        let (
                            has_unsaved,
                            incoming_count,
                            pending_pc_count,
                            pending_pc_clipboard_count,
                        ) = state.close_guard_state().await;
                        if !has_unsaved {
                            state.close_guard_cancel();
                            CLOSE_ALLOWED.store(true, Ordering::SeqCst);
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.close();
                            }
                            return;
                        }
                        let payload = serde_json::json!({
                            "incomingCount": incoming_count,
                            "pendingPcCount": pending_pc_count,
                            "pendingPcClipboardCount": pending_pc_clipboard_count,
                        });
                        let generation = state.close_guard_begin_request();
                        if app.emit("close-requested", payload).is_err() {
                            state.close_guard_cancel();
                            CLOSE_ALLOWED.store(true, Ordering::SeqCst);
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.close();
                            }
                            return;
                        }
                        let app_for_timeout = app.clone();
                        let state_for_timeout = state.clone();
                        tauri::async_runtime::spawn(async move {
                            loop {
                                tokio::time::sleep(Duration::from_secs(1)).await;
                                let (still_has_unsaved, _, _, _) =
                                    state_for_timeout.close_guard_state().await;
                                if !still_has_unsaved {
                                    return;
                                }
                                if !state_for_timeout.close_guard_is_active(generation) {
                                    return;
                                }
                                let current_ms = now_ms();
                                if !state_for_timeout.close_guard_fallback_due(
                                    generation,
                                    current_ms,
                                    CLOSE_GUARD_TIMEOUT_SECS,
                                    still_has_unsaved,
                                ) {
                                    continue;
                                }
                                // Fallback only for a genuinely unresponsive UI:
                                // no acks, no cancel, no save in progress.
                                if !state_for_timeout.close_guard_is_active(generation) {
                                    return;
                                }
                                let _ = state_for_timeout.discard_all_unsaved_incoming().await;
                                let _ = state_for_timeout.reject_all_pending_pc_decisions().await;
                                let _ = state_for_timeout
                                    .reject_all_pending_pc_clipboard_decisions()
                                    .await;
                                state_for_timeout.close_guard_cancel();
                                CLOSE_ALLOWED.store(true, Ordering::SeqCst);
                                if let Some(w) = app_for_timeout.get_webview_window("main") {
                                    let _ = w.close();
                                }
                                return;
                            }
                        });
                    });
                }
            })
            .setup(|app| {
                let state = AppState::new(app.handle().clone());
                app.manage(state.clone());
                start_background(state.clone());

                tauri::async_runtime::spawn(async move {
                    let program = std::env::current_exe().unwrap_or_default();
                    let status = tokio::task::spawn_blocking(move || {
                        server::firewall::ensure_rules(&program)
                    })
                    .await
                    .unwrap_or_else(|error| {
                        server::firewall::FirewallStatus {
                            state: server::firewall::FirewallState::Unknown,
                            message: format!(
                                "Проверка правил брандмауэра не завершилась: {}",
                                error
                            ),
                            manual_command: None,
                        }
                    });
                    apply_firewall_status(&state, status).await;
                });
                Ok(())
            })
            .run(tauri::generate_context!())
    {
        eprintln!("[FileHop] Ошибка запуска приложения: {}", e);
    }
}

#[cfg(test)]
mod external_link_tests {
    use super::{EXTERNAL_LINKS, resolve_external_link};

    #[test]
    fn only_whitelisted_https_targets_resolve() {
        for (key, url) in EXTERNAL_LINKS {
            assert!(!key.is_empty());
            assert!(url.starts_with("https://"), "{url}");
        }
        assert_eq!(
            resolve_external_link("boosty"),
            Some("https://boosty.to/xdavid/donate")
        );
        assert_eq!(
            resolve_external_link("repository"),
            Some("https://github.com/dsaakaner/FileHop")
        );
        assert_eq!(resolve_external_link("https://example.com"), None);
        assert_eq!(resolve_external_link("../main"), None);
        assert_eq!(resolve_external_link(""), None);
    }
}
