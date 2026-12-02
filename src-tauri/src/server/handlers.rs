use crate::server::{
    filename::{content_disposition_attachment, sanitize_filename_component},
    models::*,
    state::{
        AppState, CLIPBOARD_MAX_TEXT_BYTES, MAX_PC_UPLOAD_SIZE, PC_UPLOAD_CONFIRM_TIMEOUT_SECS,
    },
};
use axum::{
    Json,
    body::Body,
    extract::{ConnectInfo, Multipart, Query, State, multipart::Field, multipart::MultipartError},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use tauri::Emitter;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

/// Лимит тела запроса. Потоковая запись позволяет держать это ограничение
/// на уровне 4 ГиБ без загрузки всего файла в память.
pub const MAX_UPLOAD_SIZE: usize = 4 * 1024 * 1024 * 1024;

type UploadResult = Result<(StatusCode, String), (StatusCode, String)>;

const MAX_ACCESS_CODE_BYTES: usize = 64;

fn multipart_error(err: MultipartError) -> (StatusCode, String) {
    let status = err.status();
    let message = if status == StatusCode::PAYLOAD_TOO_LARGE {
        format!(
            "Файл слишком большой. Максимальный размер: {} МБ.",
            MAX_UPLOAD_SIZE / 1024 / 1024
        )
    } else {
        "Ошибка при передаче файла".to_string()
    };
    eprintln!("[Upload] Ошибка multipart ({}): {}", status, err);
    (status, message)
}

/// Reads a small text field without buffering an arbitrarily large body.
async fn read_limited_text_field(
    mut field: Field<'_>,
    limit: usize,
    label: &str,
) -> Result<String, (StatusCode, String)> {
    let mut buf = Vec::with_capacity(limit.min(64));
    loop {
        let chunk = field.chunk().await.map_err(multipart_error)?;
        let Some(chunk) = chunk else {
            break;
        };
        if buf.len().saturating_add(chunk.len()) > limit {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("Слишком длинное поле «{}»: максимум {} байт.", label, limit),
            ));
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            format!("Поле «{}» должно быть текстом UTF-8.", label),
        )
    })
}

/// Читает поле multipart кусками и сразу пишет их на диск.
/// Возвращает (безопасное имя, путь к временному файлу, размер).
async fn save_file_field(
    state: &AppState,
    mut field: Field<'_>,
    prefix: &str,
    max_size: usize,
) -> Result<(String, PathBuf, usize), (StatusCode, String)> {
    let original_name = field.file_name().unwrap_or("unknown_file").to_string();
    let filename = sanitize_filename_component(&original_name);
    let token = format!("{:016x}", rand::random::<u64>());
    let mut temp_path = state.temp_dir.clone();
    temp_path.push(format!("{}_{}_{}", prefix, token, filename));

    let mut file: Option<File> = None;
    let mut written = 0usize;
    async fn cleanup_file(file: &mut Option<File>, temp_path: &std::path::Path) {
        if let Some(f) = file.take() {
            drop(f);
        }
        let _ = tokio::fs::remove_file(temp_path).await;
    }
    loop {
        let chunk = match field.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(err) => {
                cleanup_file(&mut file, &temp_path).await;
                return Err(multipart_error(err));
            }
        };
        written += chunk.len();
        if written > max_size {
            cleanup_file(&mut file, &temp_path).await;
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                format!(
                    "Файл слишком большой. Максимальный размер: {} МБ.",
                    max_size / 1024 / 1024
                ),
            ));
        }
        if file.is_none() {
            let created = File::create(&temp_path).await.map_err(|e| {
                eprintln!("[Upload] Не удалось создать файл: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Ошибка создания файла".to_string(),
                )
            })?;
            file = Some(created);
        }
        let Some(f) = file.as_mut() else {
            cleanup_file(&mut file, &temp_path).await;
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Ошибка создания файла".to_string(),
            ));
        };
        if let Err(e) = f.write_all(&chunk).await {
            cleanup_file(&mut file, &temp_path).await;
            eprintln!("[Upload] Ошибка записи: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Ошибка записи файла".to_string(),
            ));
        }
    }
    if let Some(f) = file.as_mut()
        && let Err(e) = f.flush().await
    {
        cleanup_file(&mut file, &temp_path).await;
        eprintln!("[Upload] Ошибка записи: {}", e);
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Ошибка записи файла".to_string(),
        ));
    }
    if let Some(f) = file.take() {
        drop(f);
    }

    Ok((filename, temp_path, written))
}

pub async fn get_status(State(state): State<AppState>) -> Json<StatusResponse> {
    let local_ip = state.get_active_ip().await;

    Json(StatusResponse {
        status: "online".to_string(),
        local_ip,
    })
}

pub async fn handle_download(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Response<Body>, StatusCode> {
    let token = params.get("token").ok_or(StatusCode::BAD_REQUEST)?;
    let download = state
        .get_pending_download(token)
        .await
        .ok_or(StatusCode::NOT_FOUND)?;

    let path = std::path::PathBuf::from(&download.source_path);
    let meta = tokio::fs::metadata(&path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let file = File::open(&path).await.map_err(|_| StatusCode::NOT_FOUND)?;
    state.mark_download_started(token).await;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    let size = meta.len();
    let filename_header = content_disposition_attachment(&download.filename);

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, filename_header)
        .header(header::CONTENT_LENGTH, size.to_string())
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn drain_multipart(mut multipart: Multipart) {
    loop {
        match multipart.next_field().await {
            Ok(Some(_)) => continue,
            Ok(None) => break,
            Err(_) => break,
        }
    }
}

/// Загрузка файла с другого устройства. Требуется заголовок протокола новой версии;
/// старые клиенты (v0.1.1 и ниже) получают явный отказ.
pub async fn handle_pc_upload(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> UploadResult {
    let version = headers
        .get("x-filehop-pc-upload")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if version != "2" {
        drain_multipart(multipart).await;
        return Err((StatusCode::UPGRADE_REQUIRED, "Несовместимая версия FileHop. Обновите приложение на обеих компьютерах до актуальной версии и повторите отправку.".to_string()));
    }
    let sender_name = headers
        .get("x-filehop-sender-name")
        .and_then(|v| v.to_str().ok())
        .map(|s| sanitize_filename_component(s.trim()))
        .filter(|s| !s.is_empty() && s != "unknown_file");
    let sender_ip = addr.ip().to_string();
    let id = format!("{:016x}", rand::random::<u64>());
    let mut request = IncomingTransferRequest {
        id: id.clone(),
        filename: "file.bin".to_string(),
        size: 0,
        sender_ip: sender_ip.clone(),
        sender_name,
    };
    let mut rx = state.register_pc_decision(id.clone()).await;
    let mut decision_resolved = false;
    let mut announced = false;
    let mut saved: Option<(String, PathBuf, usize)> = None;
    let mut temp_path: Option<PathBuf> = None;
    let mut file: Option<File> = None;
    let mut written: u64 = 0;
    async fn cleanup_pc(file: &mut Option<File>, temp_path: &Option<PathBuf>) {
        if let Some(f) = file.take() {
            drop(f);
        }
        if let Some(p) = temp_path {
            let _ = tokio::fs::remove_file(p).await;
        }
    }
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(err) => {
                // The file may already be fully staged, but the multipart
                // stream can still fail on a later field or the closing part.
                cleanup_pc(&mut file, &temp_path).await;
                if !decision_resolved {
                    let _ = state.resolve_pc_decision(&id, false).await;
                }
                return Err(multipart_error(err));
            }
        };
        if field.name().unwrap_or("") != "file" {
            continue;
        }
        if saved.is_some() || file.is_some() || temp_path.is_some() {
            cleanup_pc(&mut file, &temp_path).await;
            if !decision_resolved {
                let _ = state.resolve_pc_decision(&id, false).await;
            }
            drain_multipart(multipart).await;
            return Err((
                StatusCode::BAD_REQUEST,
                "Можно отправить только один файл".to_string(),
            ));
        }
        let original_name = field.file_name().unwrap_or("unknown_file").to_string();
        let filename = sanitize_filename_component(&original_name);
        request.filename = filename.clone();
        let token = format!("{:016x}", rand::random::<u64>());
        let mut tp = state.temp_dir.clone();
        tp.push(format!("pcstage_{}_{}", token, filename));
        temp_path = Some(tp.clone());
        let mut field = field;
        loop {
            let chunk = match field.chunk().await {
                Ok(Some(c)) => c,
                Ok(None) => break,
                Err(err) => {
                    cleanup_pc(&mut file, &temp_path).await;
                    if !decision_resolved {
                        let _ = state.resolve_pc_decision(&id, false).await;
                    }
                    return Err(multipart_error(err));
                }
            };
            let next = written.saturating_add(chunk.len() as u64);
            if next > MAX_PC_UPLOAD_SIZE {
                cleanup_pc(&mut file, &temp_path).await;
                if !decision_resolved {
                    let _ = state.resolve_pc_decision(&id, false).await;
                }
                return Err((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!(
                        "Файл слишком большой. Максимальный размер: {} МБ.",
                        MAX_PC_UPLOAD_SIZE / 1024 / 1024
                    ),
                ));
            }
            let staging_limit = state
                .pc_pre_consent_stage_bytes
                .load(std::sync::atomic::Ordering::Relaxed) as u64;
            let needs_consent = written >= staging_limit || next > staging_limit;
            if needs_consent && !decision_resolved {
                if !announced {
                    request.size = next as usize;
                    let emitted = state
                        .app_handle
                        .as_ref()
                        .map(|h| h.emit("pc-incoming-request", request.clone()).is_ok())
                        .unwrap_or(state.ui_events_available);
                    if !emitted {
                        cleanup_pc(&mut file, &temp_path).await;
                        let _ = state.resolve_pc_decision(&id, false).await;
                        return Err((StatusCode::SERVICE_UNAVAILABLE, "UI недоступен".to_string()));
                    }
                    announced = true;
                }
                let timeout_secs = state
                    .pc_confirm_timeout_secs
                    .load(std::sync::atomic::Ordering::Relaxed);
                let accepted = match tokio::time::timeout(
                    std::time::Duration::from_secs(timeout_secs),
                    &mut rx,
                )
                .await
                {
                    Ok(Ok(v)) => v,
                    _ => {
                        let _ = state.resolve_pc_decision(&id, false).await;
                        false
                    }
                };
                decision_resolved = true;
                if !accepted {
                    cleanup_pc(&mut file, &temp_path).await;
                    return Err((
                        StatusCode::FORBIDDEN,
                        "Получатель отклонил передачу или истёк таймаут ожидания".to_string(),
                    ));
                }
                if let Err(msg) = state.reserve_incoming_item(next).await {
                    cleanup_pc(&mut file, &temp_path).await;
                    return Err((StatusCode::INSUFFICIENT_STORAGE, msg));
                }
            } else if !decision_resolved && let Err(msg) = state.reserve_incoming_item(next).await {
                cleanup_pc(&mut file, &temp_path).await;
                return Err((StatusCode::INSUFFICIENT_STORAGE, msg));
            }
            if file.is_none() {
                let created = File::create(&tp).await.map_err(|e| {
                    eprintln!("[PC Upload] Не удалось создать файл: {}", e);
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Ошибка создания файла".to_string(),
                    )
                })?;
                file = Some(created);
            }
            let Some(f) = file.as_mut() else {
                cleanup_pc(&mut file, &temp_path).await;
                if !decision_resolved {
                    let _ = state.resolve_pc_decision(&id, false).await;
                }
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Ошибка создания файла".to_string(),
                ));
            };
            if let Err(e) = f.write_all(&chunk).await {
                cleanup_pc(&mut file, &temp_path).await;
                if !decision_resolved {
                    let _ = state.resolve_pc_decision(&id, false).await;
                }
                eprintln!("[PC Upload] Ошибка записи: {}", e);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Ошибка записи файла".to_string(),
                ));
            }
            written = next;
        }
        if let Some(f) = file.as_mut()
            && let Err(e) = f.flush().await
        {
            cleanup_pc(&mut file, &temp_path).await;
            if !decision_resolved {
                let _ = state.resolve_pc_decision(&id, false).await;
            }
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Ошибка записи файла: {}", e),
            ));
        }
        if !decision_resolved {
            request.size = written as usize;
            if !announced {
                let emitted = state
                    .app_handle
                    .as_ref()
                    .map(|h| h.emit("pc-incoming-request", request.clone()).is_ok())
                    .unwrap_or(state.ui_events_available);
                if !emitted {
                    cleanup_pc(&mut file, &temp_path).await;
                    let _ = state.resolve_pc_decision(&id, false).await;
                    return Err((StatusCode::SERVICE_UNAVAILABLE, "UI недоступен".to_string()));
                }
                announced = true;
            }
            let timeout_secs = state
                .pc_confirm_timeout_secs
                .load(std::sync::atomic::Ordering::Relaxed);
            let accepted =
                match tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), &mut rx)
                    .await
                {
                    Ok(Ok(v)) => v,
                    _ => {
                        let _ = state.resolve_pc_decision(&id, false).await;
                        false
                    }
                };
            decision_resolved = true;
            if !accepted {
                cleanup_pc(&mut file, &temp_path).await;
                return Err((
                    StatusCode::FORBIDDEN,
                    "Получатель отклонил передачу или истёк таймаут ожидания".to_string(),
                ));
            }
            if let Err(msg) = state.reserve_incoming_item(written).await {
                cleanup_pc(&mut file, &temp_path).await;
                return Err((StatusCode::INSUFFICIENT_STORAGE, msg));
            }
        }
        if let Some(f) = file.take() {
            drop(f);
        }
        let tp = temp_path.clone().ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Временный файл потерян".to_string(),
            )
        })?;
        saved = Some((filename.clone(), tp, written as usize));
    }
    let Some((name, temp_path, size)) = saved else {
        if !decision_resolved {
            let _ = state.resolve_pc_decision(&id, false).await;
        }
        return Err((StatusCode::BAD_REQUEST, "Файл не был получен".to_string()));
    };
    let payload = FileReceivedPayload {
        id: format!("{:016x}", rand::random::<u64>()),
        filename: name.clone(),
        temp_path: temp_path.to_string_lossy().to_string(),
        size,
        source: "pc".to_string(),
        sender_ip: Some(sender_ip),
    };
    if let Err(msg) = state.enqueue_incoming(payload).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err((StatusCode::INSUFFICIENT_STORAGE, msg));
    }
    if let Some(h) = &state.app_handle {
        let _ = h.emit("incoming-queue-updated", ());
    }
    Ok((StatusCode::OK, "Файл готов к подтверждению".to_string()))
}

pub async fn serve_mobile_page() -> Response {
    let html = r##"<!DOCTYPE html>
<html lang="ru">
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <meta http-equiv="Cache-Control" content="no-store, no-cache, must-revalidate, max-age=0">
    <meta http-equiv="Pragma" content="no-cache">
    <meta http-equiv="Expires" content="0">
    <title>FileHop Web</title>
    <style>
        *, *::before, *::after { box-sizing: border-box; }
        html, body { margin: 0; padding: 0; width: 100%; max-width: 100%; overflow-x: hidden; }
        body { font-family: system-ui, -apple-system, sans-serif; background: #f4f4f5; color: #1f2937; padding: 20px; }
        .page { width: 100%; max-width: 560px; margin: 0 auto; }
        h1 { color: #2563eb; margin: 0 0 12px; font-size: 1.8rem; }
        p { margin: 0 0 8px; }
        .warning { background: #fff3cd; color: #7c5a00; padding: 10px 12px; border-radius: 8px; font-size: 0.85rem; margin-bottom: 14px; border: 1px solid #ffeeba; overflow-wrap: anywhere; }
        .hint { font-size: 0.85rem; color: #52525b; margin: 6px 0 10px; overflow-wrap: anywhere; }
        label { display: block; font-weight: 600; margin: 12px 0 6px; }
        input[type="text"] { width: 100%; max-width: 280px; padding: 12px; font-size: 1.4rem; text-align: center; letter-spacing: 0.25rem; border: 2px solid #d4d4d8; border-radius: 8px; background: #fff; }
        input[type="file"] { width: 100%; margin: 8px 0 12px; padding: 10px; background: #fff; border-radius: 8px; border: 1px solid #d4d4d8; }
        .actions { display: flex; gap: 10px; flex-wrap: wrap; margin: 12px 0; }
        button { padding: 12px 18px; font-size: 1rem; border: none; border-radius: 8px; cursor: pointer; font-weight: 600; }
        button:disabled { opacity: 0.55; cursor: not-allowed; }
        .btn-primary { background: #2563eb; color: #fff; flex: 1 1 180px; }
        .btn-secondary { background: #e4e4e7; color: #1f2937; flex: 1 1 140px; }
        .hidden { display: none !important; }
        #status { margin-top: 12px; font-weight: 600; min-height: 24px; overflow-wrap: anywhere; }
        .progress-track { display: none; width: 100%; height: 8px; margin: 12px 0 0; background: #e4e4e7; border-radius: 4px; overflow: hidden; }
        .progress-fill { width: 0; height: 100%; background: #2563eb; border-radius: 4px; transition: width 0.2s ease; }
        .progress-track.indeterminate .progress-fill { width: 40% !important; animation: progress-slide 1s ease-in-out infinite; }
        @keyframes progress-slide { 0% { margin-left: -40%; } 100% { margin-left: 100%; } }
        .success { color: #16a34a; }
        .error { color: #dc2626; }
        .info { color: #2563eb; }
        .file-list { margin-top: 12px; display: flex; flex-direction: column; gap: 8px; }
        .file-item { background: #fff; border: 1px solid #e4e4e7; border-radius: 8px; padding: 10px 12px; text-align: left; }
        .file-name { font-weight: 600; font-size: 0.95rem; overflow-wrap: anywhere; word-break: break-word; }
        .file-meta { font-size: 0.8rem; color: #52525b; margin-top: 2px; overflow-wrap: anywhere; }
        .file-state { font-size: 0.82rem; margin-top: 4px; font-weight: 600; }
        .state-pending { color: #52525b; }
        .state-sending { color: #2563eb; }
        .state-sent { color: #16a34a; }
        .state-error { color: #dc2626; }
        .state-cancelled { color: #b45309; }
        .overall { margin-top: 14px; padding: 10px 12px; background: #fff; border: 1px solid #e4e4e7; border-radius: 8px; font-size: 0.9rem; overflow-wrap: anywhere; }
    </style>
</head>
<body>
    <div class="page">
        <h1>FileHop Web</h1>
        <div class="warning">Внимание: страница открыта по незащищённому HTTP. Файлы и код доступа передаются без шифрования. Используйте только в доверенной локальной сети.</div>
        <label for="code">Код доступа</label>
        <input type="text" maxlength="6" placeholder="000000" inputmode="numeric" id="code" autocomplete="one-time-code" />
        <label for="file">Файлы для отправки</label>
        <input type="file" id="file" multiple onchange="onFilesSelected()" />
        <div id="queueHint" class="hint hidden"></div>
        <div id="sizeWarning" class="warning hidden"></div>
        <div class="actions">
            <button id="sendBtn" class="btn-primary" onclick="startUpload()">Отправить файлы</button>
            <button id="cancelBtn" class="btn-secondary hidden" onclick="cancelUpload()">Отменить</button>
        </div>
        <div class="actions">
            <button id="clearQueueBtn" class="btn-secondary" onclick="clearQueue()">Очистить список</button>
            <button id="clearDoneBtn" class="btn-secondary" onclick="clearCompleted()">Удалить завершённые</button>
        </div>
        <div id="progressTrack" class="progress-track"><div id="progressFill" class="progress-fill"></div></div>
        <div id="status"></div>
        <div id="overall" class="overall hidden"></div>
        <div id="fileList" class="file-list"></div>
        <hr style="margin:20px 0;border:none;border-top:1px solid #e4e4e7;">
        <h2 style="font-size:1.2rem;margin:0 0 8px;">Буфер обмена</h2>
        <div class="warning">Буфер работает по локальной сети без шифрования. Отправляйте и получайте чувствительные данные по одному только в доверенной сети.</div>
        <label for="clipText">Текст</label>
        <textarea id="clipText" rows="4" style="width:100%;max-width:100%;padding:10px;border:1px solid #d4d4d8;border-radius:8px;font:inherit;"></textarea>
        <div class="actions">
            <button id="clipSendBtn" class="btn-primary" onclick="sendClipboard()">Отправить в буфер</button>
            <button id="clipPullBtn" class="btn-secondary" onclick="pullClipboard()">Получить из буфера</button>
        </div>
        <div id="clipStatus" style="margin-top:8px;font-size:0.9rem;overflow-wrap:anywhere;"></div>
        <div id="clipList" class="file-list"></div>
    </div>
    <script>
        const MAX_UPLOAD_BYTES = __MAX_UPLOAD_BYTES__;
        const urlParams = new URLSearchParams(window.location.search);
        if (urlParams.get('code')) document.getElementById('code').value = urlParams.get('code');

        let queue = [];
        let currentIndex = -1;
        let activeXhr = null;
        let cancelRequested = false;
        let sending = false;
        let activeCompleted = false;

        function setStatus(text, kind) {
            const el = document.getElementById('status');
            el.textContent = text || '';
            el.className = kind || '';
        }

        function fmtSize(bytes) {
            if (bytes < 1024) return bytes + ' Б';
            if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' КБ';
            if (bytes < 1024 * 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(2) + ' МБ';
            return (bytes / (1024 * 1024 * 1024)).toFixed(2) + ' ГБ';
        }

        function stateLabel(state) {
            if (state === 'pending') return 'Ожидание';
            if (state === 'sending') return 'Отправка';
            if (state === 'sent') return 'Отправлено';
            if (state === 'error') return 'Ошибка';
            if (state === 'cancelled') return 'Отменено';
            return state;
        }

        function renderList() {
            const list = document.getElementById('fileList');
            list.innerHTML = '';
            for (let i = 0; i < queue.length; i++) {
                const item = queue[i];
                const row = document.createElement('div');
                row.className = 'file-item';
                const name = document.createElement('div');
                name.className = 'file-name';
                name.textContent = item.file.name;
                const meta = document.createElement('div');
                meta.className = 'file-meta';
                meta.textContent = fmtSize(item.file.size);
                const st = document.createElement('div');
                st.className = 'file-state state-' + item.state;
                st.textContent = stateLabel(item.state) + (item.message ? ': ' + item.message : '');
                row.appendChild(name);
                row.appendChild(meta);
                row.appendChild(st);
                list.appendChild(row);
            }
        }

        function renderOverall() {
            const el = document.getElementById('overall');
            if (queue.length === 0) { el.classList.add('hidden'); el.textContent = ''; return; }
            const sent = queue.filter(i => i.state === 'sent').length;
            const errors = queue.filter(i => i.state === 'error').length;
            const cancelled = queue.filter(i => i.state === 'cancelled').length;
            const total = queue.length;
            let text = 'Готово: ' + sent + ' из ' + total + ' отправлено';
            if (errors) text += ', ошибок: ' + errors;
            if (cancelled) text += ', отменено: ' + cancelled;
            el.textContent = text;
            el.classList.remove('hidden');
        }

        function setSendingUi(active) {
            sending = active;
            document.getElementById('sendBtn').disabled = active;
            document.getElementById('code').disabled = active;
            document.getElementById('cancelBtn').classList.toggle('hidden', !active);
            document.getElementById('clearQueueBtn').disabled = active;
            document.getElementById('clearDoneBtn').disabled = active;
            document.getElementById('progressTrack').style.display = active ? 'block' : 'none';
            if (!active) {
                document.getElementById('progressFill').style.width = '0%';
                document.getElementById('progressTrack').classList.remove('indeterminate');
            }
        }

        function fileKey(file) {
            return file.name + '|' + file.size + '|' + file.lastModified;
        }

        function setQueueHint(text) {
            const el = document.getElementById('queueHint');
            el.textContent = text || '';
            el.classList.toggle('hidden', !text);
        }

        function updateSizeWarning() {
            const warn = document.getElementById('sizeWarning');
            const tooBig = queue
                .filter(i => i.file.size > MAX_UPLOAD_BYTES)
                .map(i => i.file.name);
            if (tooBig.length > 0) {
                warn.textContent = 'Файлы больше ' + Math.round(MAX_UPLOAD_BYTES / 1048576) + ' МБ будут отклонены сервером: ' + tooBig.join(', ');
                warn.classList.remove('hidden');
            } else {
                warn.classList.add('hidden');
            }
        }

        function onFilesSelected() {
            const input = document.getElementById('file');
            const files = Array.from(input.files || []);
            input.value = '';
            if (files.length === 0) return;
            const seen = new Set(queue.map(i => fileKey(i.file)));
            const added = [];
            const duplicates = [];
            for (const file of files) {
                const key = fileKey(file);
                if (seen.has(key)) {
                    duplicates.push(file.name);
                    continue;
                }
                seen.add(key);
                queue.push({ file: file, state: 'pending', message: '' });
                added.push(file.name);
            }
            updateSizeWarning();
            renderList();
            renderOverall();
            let hint = '';
            if (added.length > 0) hint = 'Добавлено файлов: ' + added.length + '.';
            if (duplicates.length > 0) {
                hint += (hint ? ' ' : '') + 'Уже в списке: ' + duplicates.join(', ') + '.';
            }
            setQueueHint(hint);
            if (!sending) setStatus('', '');
        }

        function clearQueue() {
            if (sending) return;
            queue = [];
            currentIndex = -1;
            cancelRequested = false;
            document.getElementById('file').value = '';
            setQueueHint('');
            updateSizeWarning();
            setStatus('', '');
            renderList();
            renderOverall();
        }

        function clearCompleted() {
            if (sending) return;
            const before = queue.length;
            queue = queue.filter(i => i.state === 'pending');
            const removed = before - queue.length;
            updateSizeWarning();
            renderList();
            renderOverall();
            if (removed > 0) {
                setQueueHint('Удалено завершённых файлов: ' + removed + '.');
                setStatus('', '');
            } else {
                setQueueHint('');
            }
        }

        function cancelUpload() {
            if (!sending) return;
            cancelRequested = true;
            setStatus('Отмена...', 'info');
            if (activeXhr && !activeCompleted) {
                try { activeXhr.abort(); } catch (_) {}
            }
        }

        function finishBatch() {
            setSendingUi(false);
            activeXhr = null;
            currentIndex = -1;
            renderList();
            renderOverall();
            const sent = queue.filter(i => i.state === 'sent').length;
            const errors = queue.filter(i => i.state === 'error');
            const cancelled = queue.filter(i => i.state === 'cancelled').length;
            const total = queue.length;
            if (cancelRequested) {
                setStatus('Отмена запрошена. Отправлено ' + sent + ' из ' + total + '.', 'info');
                return;
            }
            if (errors.length === 0) {
                setStatus(total === 1 ? 'Файл отправлен.' : 'Все файлы отправлены (' + sent + ' из ' + total + ').', 'success');
                document.getElementById('file').value = '';
            } else if (sent > 0) {
                setStatus('Отправлено ' + sent + ' из ' + total + '. Ошибок: ' + errors.length + '.', 'error');
            } else {
                setStatus('Не удалось отправить файлы. Ошибок: ' + errors.length + '.', 'error');
            }
        }

        function sendNext(code) {
            if (cancelRequested) {
                for (let i = 0; i < queue.length; i++) {
                    if (queue[i].state === 'pending' || queue[i].state === 'sending') {
                        queue[i].state = 'cancelled';
                        queue[i].message = '';
                    }
                }
                finishBatch();
                return;
            }
            let next = -1;
            for (let i = 0; i < queue.length; i++) {
                if (queue[i].state === 'pending') { next = i; break; }
            }
            if (next === -1) { finishBatch(); return; }

            currentIndex = next;
            const item = queue[next];
            item.state = 'sending';
            item.message = '';
            activeCompleted = false;
            renderList();
            renderOverall();
            setStatus('Отправка файла ' + (next + 1) + ' из ' + queue.length + ': ' + item.file.name, 'info');
            document.getElementById('progressFill').style.width = '0%';
            document.getElementById('progressTrack').classList.remove('indeterminate');

            const formData = new FormData();
            formData.append('code', code);
            formData.append('file', item.file);
            const xhr = new XMLHttpRequest();
            activeXhr = xhr;
            xhr.open('POST', '/upload');
            xhr.setRequestHeader('X-Access-Code', code);
            xhr.upload.onprogress = function (event) {
                if (event.lengthComputable && event.total > 0) {
                    const percent = Math.min(100, Math.floor(event.loaded * 100 / event.total));
                    document.getElementById('progressFill').style.width = percent + '%';
                    setStatus('Отправка файла ' + (next + 1) + ' из ' + queue.length + ': ' + item.file.name + ' (' + percent + '%)', 'info');
                } else {
                    document.getElementById('progressTrack').classList.add('indeterminate');
                }
            };
            xhr.onload = function () {
                activeCompleted = true;
                const ok = xhr.status >= 200 && xhr.status < 300;
                if (ok) {
                    item.state = 'sent';
                    item.message = '';
                } else {
                    item.state = 'error';
                    const raw = xhr.responseText || ''; if (xhr.status === 413) item.message = 'Файл слишком большой или превышен лимит запроса (413).'; else if (xhr.status === 507) item.message = 'Недостаточно места во временной очереди FileHop (507). Сохраните или отклоните файлы на компьютере.'; else if (xhr.status === 429) item.message = 'Слишком много попыток, попробуйте позже (429).'; else if (xhr.status === 401 || xhr.status === 403) item.message = raw || 'Неверный код доступа.'; else item.message = raw || ('HTTP ' + xhr.status);
                }
                renderList();
                renderOverall();
                sendNext(code);
            };
                        xhr.onerror = function () {
                if (activeCompleted) return;
                activeCompleted = true;
                item.state = 'error';
                item.message = 'Ошибка сети при отправке файла';
                renderList();
                renderOverall();
                sendNext(code);
            };
                        xhr.onabort = function () {
                if (activeCompleted) { sendNext(code); return; }
                activeCompleted = true;
                item.state = 'cancelled';
                item.message = 'Отправка отменена';
                for (let i = 0; i < queue.length; i++) {
                    if (queue[i].state === 'pending') {
                        queue[i].state = 'cancelled';
                        queue[i].message = '';
                    }
                }
                cancelRequested = true;
                renderList();
                renderOverall();
                finishBatch();
            };
            xhr.send(formData);
        }

        function startUpload() {
            if (sending) return;
            const code = document.getElementById('code').value.trim();
            if (!/^\d{6}$/.test(code)) { setStatus('Введите 6-значный код доступа.', 'error'); return; }
            if (queue.length === 0) { setStatus('Выберите хотя бы один файл.', 'error'); return; }
            if (!queue.some(i => i.state === 'pending')) {
                for (let i = 0; i < queue.length; i++) { queue[i].state = 'pending'; queue[i].message = ''; }
            }
            cancelRequested = false;
            activeCompleted = false;
            setSendingUi(true);
            renderList();
            renderOverall();
            sendNext(code);
        }

        function setClipStatus(text, kind) {
            const el = document.getElementById('clipStatus');
            el.textContent = text || '';
            el.className = kind || '';
            el.style.color = kind === 'error' ? '#dc2626' : (kind === 'success' ? '#16a34a' : '#2563eb');
        }
        function getCode() {
            const code = document.getElementById('code').value.trim();
            if (!/^\d{6}$/.test(code)) { setClipStatus('Введите 6-значный код доступа.', 'error'); return null; }
            return code;
        }
        async function sendClipboard() {
            const code = getCode();
            if (!code) return;
            const text = document.getElementById('clipText').value;
            if (!text) { setClipStatus('Введите текст.', 'error'); return; }
            setClipStatus('Отправка текста...', 'info');
            try {
                const resp = await fetch('/clipboard/push', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json', 'X-Access-Code': code },
                    body: JSON.stringify({ text })
                });
                const data = await resp.json().catch(() => ({}));
                if (!resp.ok) { setClipStatus(data && data.message ? String(data.message) : ('Ошибка: ' + resp.status), 'error'); return; }
                if (data.duplicate) setClipStatus('Текст уже сохранён в буфере.', 'info');
                else setClipStatus('Текст сохранён в буфере.', 'success');
                document.getElementById('clipText').value = '';
            } catch (_) {
                setClipStatus('Ошибка сети при отправке текста.', 'error');
            }
        }
        function clipSourceLabel(source) {
            const raw = String(source || '');
            if (!raw) return 'Неизвестный источник';
            const parts = raw.split(':');
            const base = parts[0] === 'desktop' ? 'Этот компьютер'
                : parts[0] === 'pc' ? 'Компьютер'
                : parts[0] === 'phone' ? 'Телефон'
                : 'Устройство';
            return parts[1] ? base + ' (' + parts[1] + ')' : base;
        }
        function renderClipItems(items) {
            const list = document.getElementById('clipList');
            list.innerHTML = '';
            for (const item of items || []) {
                const row = document.createElement('div');
                row.className = 'file-item';
                const meta = document.createElement('div');
                meta.className = 'file-meta';
                const when = item.created_at ? new Date(item.created_at * 1000).toLocaleTimeString() : '';
                meta.textContent = [clipSourceLabel(item.source), fmtSize(item.size_bytes || 0), when].filter(Boolean).join(' · ');
                const pre = document.createElement('textarea');
                pre.readOnly = true;
                pre.rows = Math.min(6, Math.max(2, String(item.text || '').split('\n').length));
                pre.style.width = '100%';
                pre.style.marginTop = '6px';
                pre.style.padding = '8px';
                pre.style.border = '1px solid #e4e4e7';
                pre.style.borderRadius = '6px';
                pre.style.font = 'inherit';
                pre.value = item.text || '';
                const btn = document.createElement('button');
                btn.className = 'btn-secondary';
                btn.style.marginTop = '8px';
                btn.textContent = 'Скопировать';
                btn.onclick = async () => {
                    try {
                        if (navigator.clipboard && window.isSecureContext) {
                            await navigator.clipboard.writeText(pre.value);
                        } else {
                            pre.focus(); pre.select(); document.execCommand('copy');
                        }
                        setClipStatus('Текст скопирован.', 'success');
                    } catch (_) {
                        setClipStatus('Не удалось скопировать. Скопируйте текст вручную.', 'error');
                    }
                };
                row.appendChild(meta);
                row.appendChild(pre);
                row.appendChild(btn);
                list.appendChild(row);
            }
        }
        async function pullClipboard() {
            const code = getCode();
            if (!code) return;
            setClipStatus('Получение текста...', 'info');
            try {
                const resp = await fetch('/clipboard/pull', { headers: { 'X-Access-Code': code } });
                const data = await resp.json().catch(() => ({}));
                if (!resp.ok) { setClipStatus('Ошибка: ' + resp.status, 'error'); return; }
                const items = Array.isArray(data.items) ? data.items : [];
                renderClipItems(items);
                setClipStatus(items.length ? 'Текст получен из буфера.' : 'В буфере нет текста.', items.length ? 'success' : 'info');
            } catch (_) {
                setClipStatus('Ошибка сети при получении текста.', 'error');
            }
        }
    </script>
</body>
</html>"##;
    let html = html.replace(
        "__MAX_UPLOAD_BYTES__",
        &(MAX_UPLOAD_SIZE as u64).to_string(),
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(
            header::CACHE_CONTROL,
            "no-store, no-cache, must-revalidate, max-age=0",
        )
        .header(header::PRAGMA, "no-cache")
        .header(header::EXPIRES, "0")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        )
        .header("x-content-type-options", "nosniff")
        .body(Body::from(html))
        .unwrap_or_else(|_| (StatusCode::INTERNAL_SERVER_ERROR, "error").into_response())
}

pub async fn handle_upload(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> UploadResult {
    let header_code = headers
        .get("x-access-code")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let current_code = state.access_code.read().await.clone();
    if let Some(ref provided) = header_code
        && provided != &current_code
    {
        let ip = addr.ip().to_string();
        if !state.check_rate_limit(&ip).await {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много неверных попыток. Попробуйте позже.".to_string(),
            ));
        }
        return Err((StatusCode::UNAUTHORIZED, "Неверный код!".to_string()));
    }

    let mut received_code = header_code.unwrap_or_default();
    let mut saved: Option<(String, PathBuf, usize)> = None;

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(err) => return Err(multipart_error(err)),
        };
        let name = field.name().unwrap_or("").to_string();
        if name == "code" {
            let code = read_limited_text_field(field, MAX_ACCESS_CODE_BYTES, "code")
                .await?
                .trim()
                .to_string();
            if !received_code.is_empty() && received_code != code {
                if let Some((_, path, _)) = saved {
                    let _ = tokio::fs::remove_file(path).await;
                }
                let ip = addr.ip().to_string();
                if !state.check_rate_limit(&ip).await {
                    return Err((
                        StatusCode::TOO_MANY_REQUESTS,
                        "Слишком много неверных попыток. Попробуйте позже.".to_string(),
                    ));
                }
                return Err((StatusCode::UNAUTHORIZED, "Неверный код!".to_string()));
            }
            if received_code.is_empty() {
                if code != current_code {
                    if let Some((_, path, _)) = saved {
                        let _ = tokio::fs::remove_file(path).await;
                    }
                    let ip = addr.ip().to_string();
                    if !state.check_rate_limit(&ip).await {
                        return Err((
                            StatusCode::TOO_MANY_REQUESTS,
                            "Слишком много неверных попыток. Попробуйте позже.".to_string(),
                        ));
                    }
                    return Err((StatusCode::UNAUTHORIZED, "Неверный код!".to_string()));
                }
                received_code = code;
            }
        } else if name == "file" {
            if received_code != current_code {
                // Код не передан в заголовке и поле code ещё не встретилось — не пишем файл на диск.
                let ip = addr.ip().to_string();
                if !state.check_rate_limit(&ip).await {
                    return Err((
                        StatusCode::TOO_MANY_REQUESTS,
                        "Слишком много неверных попыток. Попробуйте позже.".to_string(),
                    ));
                }
                return Err((StatusCode::UNAUTHORIZED, "Неверный код!".to_string()));
            }
            let result = save_file_field(&state, field, "up", MAX_UPLOAD_SIZE).await;
            match result {
                Ok(r) => {
                    if let Some((_, old_path, _)) = saved.take() {
                        let _ = tokio::fs::remove_file(old_path).await;
                    }
                    println!("[Upload] Получен файл ({} байт)", r.2);
                    saved = Some(r);
                }
                Err(e) => {
                    if let Some((_, path, _)) = saved {
                        let _ = tokio::fs::remove_file(path).await;
                    }
                    return Err(e);
                }
            }
        }
    }

    if received_code != current_code {
        if let Some((_, path, _)) = saved {
            let _ = tokio::fs::remove_file(path).await;
        }
        let ip = addr.ip().to_string();
        if !state.check_rate_limit(&ip).await {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много неверных попыток. Попробуйте позже.".to_string(),
            ));
        }
        return Err((StatusCode::UNAUTHORIZED, "Неверный код!".to_string()));
    }

    if let Some((filename, temp_path, size)) = saved {
        let payload = FileReceivedPayload {
            id: format!("{:016x}", rand::random::<u64>()),
            filename: filename.clone(),
            temp_path: temp_path.to_string_lossy().to_string(),
            size,
            source: "phone".to_string(),
            sender_ip: Some(addr.ip().to_string()),
        };
        if let Err(msg) = state.enqueue_incoming(payload).await {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err((StatusCode::INSUFFICIENT_STORAGE, msg));
        }
        if let Some(h) = &state.app_handle {
            let _ = h.emit("incoming-queue-updated", ());
        }
        println!("[Upload] Файл получен и ждёт подтверждения: {}", filename);
        return Ok((StatusCode::OK, "Файл получен".to_string()));
    }

    Err((StatusCode::BAD_REQUEST, "Файл не прикреплен".to_string()))
}

fn clipboard_err(status: StatusCode, msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(serde_json::json!({"ok": false, "error": msg})))
}

pub async fn handle_clipboard_push(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<ClipboardPushRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if !state.clipboard_enabled().await {
        return Err(clipboard_err(StatusCode::FORBIDDEN, "Неверный код доступа"));
    }
    let header_code = headers
        .get("x-access-code")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let current_code = state.access_code.read().await.clone();
    if header_code.as_deref() != Some(current_code.as_str()) {
        let ip = addr.ip().to_string();
        if !state.check_rate_limit(&ip).await {
            return Err(clipboard_err(
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много попыток. Попробуйте позже",
            ));
        }
        return Err(clipboard_err(StatusCode::UNAUTHORIZED, "Неверный код"));
    }
    let ip = addr.ip().to_string();
    if !state.clipboard_check_rate(&format!("push:{ip}")).await {
        return Err(clipboard_err(
            StatusCode::TOO_MANY_REQUESTS,
            "Слишком много попыток. Попробуйте позже",
        ));
    }
    let size = payload.text.len();
    if size == 0 || size > CLIPBOARD_MAX_TEXT_BYTES {
        return Err(clipboard_err(
            StatusCode::PAYLOAD_TOO_LARGE,
            &format!(
                "Превышен лимит текста (макс. {} КБ)",
                CLIPBOARD_MAX_TEXT_BYTES
            ),
        ));
    }
    match state
        .clipboard_add_text(payload.text, format!("phone:{ip}"))
        .await
    {
        Ok(item) => Ok(Json(serde_json::json!({
            "ok": true,
            "id": item.id,
            "size_bytes": item.size_bytes,
        }))),
        Err(e) if e == "duplicate" => Ok(Json(serde_json::json!({
            "ok": true,
            "duplicate": true,
        }))),
        Err(_) => Err(clipboard_err(
            StatusCode::BAD_REQUEST,
            "Не удалось прочитать текст",
        )),
    }
}

pub async fn handle_clipboard_pull(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Result<Json<ClipboardPullResponse>, (StatusCode, Json<serde_json::Value>)> {
    if !state.clipboard_enabled().await {
        return Err(clipboard_err(StatusCode::FORBIDDEN, "Неверный код доступа"));
    }
    let header_code = headers
        .get("x-access-code")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let current_code = state.access_code.read().await.clone();
    if header_code.as_deref() != Some(current_code.as_str()) {
        let ip = addr.ip().to_string();
        if !state.check_rate_limit(&ip).await {
            return Err(clipboard_err(
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много попыток. Попробуйте позже",
            ));
        }
        return Err(clipboard_err(StatusCode::UNAUTHORIZED, "Неверный код"));
    }
    let ip = addr.ip().to_string();
    if !state.clipboard_check_rate(&format!("pull:{ip}")).await {
        return Err(clipboard_err(
            StatusCode::TOO_MANY_REQUESTS,
            "Слишком много попыток. Попробуйте позже",
        ));
    }
    Ok(Json(ClipboardPullResponse {
        items: state.clipboard_visible_for_pull().await,
    }))
}

pub async fn handle_clipboard_pc(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<ClipboardPushRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if !state.clipboard_enabled().await {
        return Err(clipboard_err(StatusCode::FORBIDDEN, "Неверный код доступа"));
    }
    let is_v2 = headers
        .get("x-filehop-clipboard")
        .and_then(|v| v.to_str().ok())
        .map(|v| v == "2")
        .unwrap_or(false);
    if !is_v2 {
        return Err(clipboard_err(
            StatusCode::UPGRADE_REQUIRED,
            "Обновите приложение FileHop на отправляющем устройстве",
        ));
    }
    let ip = addr.ip().to_string();
    if !state.clipboard_check_rate(&format!("pc:{ip}")).await {
        return Err(clipboard_err(
            StatusCode::TOO_MANY_REQUESTS,
            "Слишком много попыток. Попробуйте позже",
        ));
    }
    let size = payload.text.len();
    if size == 0 || size > CLIPBOARD_MAX_TEXT_BYTES {
        return Err(clipboard_err(
            StatusCode::PAYLOAD_TOO_LARGE,
            &format!(
                "Превышен лимит текста (макс. {} КБ)",
                CLIPBOARD_MAX_TEXT_BYTES
            ),
        ));
    }
    let id = format!("{:016x}", rand::random::<u64>());
    let sender_name = headers
        .get("x-filehop-sender-name")
        .and_then(|v| v.to_str().ok())
        .map(sanitize_filename_component)
        .filter(|v| !v.is_empty());
    let preview: String = payload.text.chars().take(120).collect();
    let req = ClipboardPcIncomingRequest {
        id: id.clone(),
        sender_ip: ip.clone(),
        sender_name,
        size_bytes: size,
        preview,
    };
    let rx = state
        .register_pc_clipboard_decision(id.clone(), payload.text, format!("pc:{ip}"), size)
        .await;
    let emitted = if let Some(h) = &state.app_handle {
        h.emit("pc-clipboard-request", req).is_ok()
    } else {
        state.ui_events_available
    };
    if !emitted {
        let _ = state.resolve_pc_clipboard_decision(&id, false).await;
        return Err(clipboard_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Неизвестное устройство",
        ));
    }
    let accepted = match tokio::time::timeout(
        std::time::Duration::from_secs(PC_UPLOAD_CONFIRM_TIMEOUT_SECS),
        rx,
    )
    .await
    {
        Ok(Ok(v)) => v,
        _ => {
            let _ = state.resolve_pc_clipboard_decision(&id, false).await;
            false
        }
    };
    if !accepted {
        return Err(clipboard_err(
            StatusCode::FORBIDDEN,
            "Получатель отклонил текст",
        ));
    }
    Ok(Json(serde_json::json!({"ok": true})))
}
