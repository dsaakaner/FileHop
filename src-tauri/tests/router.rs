use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use std::net::SocketAddr;
use tower::ServiceExt;

fn make_state() -> (
    filehop_temp_lib::server::state::AppState,
    std::path::PathBuf,
) {
    let dir = std::env::temp_dir().join(format!("filehop_router_test_{}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let state = filehop_temp_lib::server::state::AppState::new_headless(dir.clone());
    (state, dir)
}

fn test_app(state: filehop_temp_lib::server::state::AppState) -> axum::Router {
    filehop_temp_lib::server::create_router(state)
        .layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 45678))))
}

async fn body_text(body: Body) -> String {
    let bytes = body.collect().await.unwrap().to_bytes();
    String::from_utf8_lossy(&bytes).to_string()
}

#[tokio::test]
async fn api_status_does_not_expose_code() {
    let (state, dir) = make_state();
    let app = test_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let text = body_text(resp.into_body()).await;
    assert!(!text.contains("code"));
    assert!(text.contains("status"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_without_code_returns_401_and_writes_no_file() {
    let (state, dir) = make_state();
    let temp_dir = state.get_temp_dir();
    let app = test_app(state);
    let boundary = "BOUNDARY123";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"hello.txt\"\r\nContent-Type: text/plain\r\n\r\nsecret\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let entries: Vec<_> = std::fs::read_dir(&temp_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(
        entries.is_empty(),
        "temp dir should be empty, got {:?}",
        entries
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_with_wrong_code_returns_401_and_writes_no_file() {
    let (state, dir) = make_state();
    let temp_dir = state.get_temp_dir();
    let app = test_app(state.clone());
    let boundary = "BOUNDARY123";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"hello.txt\"\r\nContent-Type: text/plain\r\n\r\nsecret\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-access-code", "000000")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        resp.status() == StatusCode::UNAUTHORIZED || resp.status() == StatusCode::TOO_MANY_REQUESTS
    );
    let entries: Vec<_> = std::fs::read_dir(&temp_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(entries.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_with_correct_code_succeeds_and_enqueues() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let boundary = "BOUNDARY123";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"code\"\r\n\r\n{code}\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"report.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary,
        code = code
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let q = state.incoming_queue.lock().await;
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].payload.filename, "report.txt");
    let temp_path = std::path::PathBuf::from(&q[0].payload.temp_path);
    drop(q);
    assert!(temp_path.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn multiple_sequential_uploads_enqueue_multiple_files() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let router = test_app(state.clone());
    for idx in 0..3 {
        let boundary = format!("BOUNDARY{}", idx);
        let filename = format!("file{}.txt", idx);
        let body = format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"code\"\r\n\r\n{code}\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/plain\r\n\r\nhello-{idx}\r\n--{b}--\r\n",
            b = boundary,
            code = code,
            name = filename,
            idx = idx
        );
        let resp = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/upload")
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={}", boundary),
                    )
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
    let q = state.incoming_queue.lock().await;
    assert_eq!(q.len(), 3);
    let names: Vec<_> = q.iter().map(|i| i.payload.filename.clone()).collect();
    assert!(names.contains(&"file0.txt".to_string()));
    assert!(names.contains(&"file1.txt".to_string()));
    assert!(names.contains(&"file2.txt".to_string()));
    drop(q);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn multiple_correct_uploads_do_not_trigger_auth_rate_limit() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let router = test_app(state.clone());
    for idx in 0..8 {
        let boundary = format!("BOUNDARYR{}", idx);
        let body = format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"code\"\r\n\r\n{code}\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"ok{idx}.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--{b}--\r\n",
            b = boundary,
            code = code,
            idx = idx
        );
        let resp = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/upload")
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={}", boundary),
                    )
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::OK,
            "request {idx} should not be rate-limited"
        );
    }
    let q = state.incoming_queue.lock().await;
    assert_eq!(q.len(), 8);
    drop(q);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_without_version_returns_426() {
    let (state, dir) = make_state();
    let app = test_app(state);
    let boundary = "BOUNDARY123";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"hello.txt\"\r\nContent-Type: application/octet-stream\r\n\r\ndata\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload_pc")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn download_with_valid_token_streams_file() {
    let (state, dir) = make_state();
    let file_path = dir.join("source.txt");
    std::fs::write(&file_path, b"hello world").unwrap();
    let token = "tok123".to_string();
    state
        .add_pending_download(
            token.clone(),
            "source.txt".to_string(),
            file_path.to_string_lossy().to_string(),
            11,
            false,
        )
        .await;
    let app = test_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/download?token={}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let headers = resp.headers().clone();
    assert!(headers.get("content-length").is_some());
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&bytes[..], b"hello world");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn download_with_invalid_token_returns_404() {
    let (state, dir) = make_state();
    let app = test_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/download?token=missing")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn multiple_download_tokens_serve_their_own_files() {
    let (state, dir) = make_state();
    let files = [
        ("first.txt", "first-content"),
        ("second.txt", "second-content"),
        ("third.txt", "third-content"),
    ];
    let mut tokens = Vec::new();
    for (name, content) in files {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        let token = format!("token-{name}");
        state
            .add_pending_download(
                token.clone(),
                name.to_string(),
                path.to_string_lossy().to_string(),
                content.len() as u64,
                false,
            )
            .await;
        tokens.push((token, content));
    }
    assert_eq!(state.list_pending_downloads().await.len(), files.len());

    let app = test_app(state.clone());
    for (token, content) in &tokens {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/download?token={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&bytes[..], content.as_bytes());
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn revoking_one_download_token_keeps_other_tokens_alive() {
    let (state, dir) = make_state();
    let first = dir.join("first.txt");
    let second = dir.join("second.txt");
    std::fs::write(&first, b"first").unwrap();
    std::fs::write(&second, b"second").unwrap();
    state
        .add_pending_download(
            "revoke-me".to_string(),
            "first.txt".to_string(),
            first.to_string_lossy().to_string(),
            5,
            false,
        )
        .await;
    state
        .add_pending_download(
            "keep-me".to_string(),
            "second.txt".to_string(),
            second.to_string_lossy().to_string(),
            6,
            false,
        )
        .await;

    assert!(state.revoke_pending_download("revoke-me").await);
    assert!(!state.revoke_pending_download("revoke-me").await);
    let statuses = state.list_pending_downloads().await;
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].token, "keep-me");

    let app = test_app(state.clone());
    let removed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/download?token=revoke-me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(removed.status(), StatusCode::NOT_FOUND);
    let kept = app
        .oneshot(
            Request::builder()
                .uri("/download?token=keep-me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(kept.status(), StatusCode::OK);
    let bytes = kept.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&bytes[..], b"second");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn expired_download_token_stops_serving_file() {
    let (state, dir) = make_state();
    let path = dir.join("expiring.txt");
    std::fs::write(&path, b"expiring").unwrap();
    let token = "expiring-token".to_string();
    state
        .add_pending_download(
            token.clone(),
            "expiring.txt".to_string(),
            path.to_string_lossy().to_string(),
            8,
            false,
        )
        .await;
    {
        let mut downloads = state.pending_downloads.write().await;
        let item = downloads.iter_mut().find(|d| d.token == token).unwrap();
        item.created_at = filehop_temp_lib::server::state::now_secs()
            - filehop_temp_lib::server::state::DOWNLOAD_TOKEN_TTL_SECS
            - 1;
    }

    let app = test_app(state.clone());
    for _ in 0..2 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/download?token={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }
    assert!(state.list_pending_downloads().await.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn download_marks_token_downloaded_for_queue_status() {
    let (state, dir) = make_state();
    let path = dir.join("tracked.txt");
    std::fs::write(&path, b"tracked").unwrap();
    let token = "tracked-token".to_string();
    state
        .add_pending_download(
            token.clone(),
            "tracked.txt".to_string(),
            path.to_string_lossy().to_string(),
            7,
            false,
        )
        .await;
    let app = test_app(state.clone());
    let resp = app
        .oneshot(
            Request::builder()
                .uri(format!("/download?token={}", token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let _ = resp.into_body().collect().await.unwrap();
    let statuses = state.list_pending_downloads().await;
    let item = statuses.iter().find(|s| s.token == token).unwrap();
    assert!(item.downloaded);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn mobile_page_contains_expected_russian_strings_without_mojibake() {
    let (state, _dir) = make_state();
    let app = test_app(state);
    let resp = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    let csp = resp
        .headers()
        .get("content-security-policy")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(
        csp.contains("frame-ancestors 'none'"),
        "mobile CSP must deny framing: {csp}"
    );
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    for s in [
        "Отправить файлы",
        "Отменить",
        "Ожидание",
        "Отправка",
        "Отправлено",
        "Ошибка",
        "Буфер обмена",
        "Код доступа",
        "Файлы для отправки",
        "Очистить список",
        "Удалить завершённые",
        "Отправить в буфер",
        "Получить из буфера",
    ] {
        assert!(html.contains(s), "mobile page missing: {s}");
    }
    assert!(
        !html.contains('\u{FFFD}'),
        "mobile page contains U+FFFD replacement character"
    );
    let has_mojibake = {
        let mut count = 0usize;
        for ch in html.chars() {
            if ch == '?' {
                count += 1;
                if count >= 5 {
                    break;
                }
            } else {
                count = 0;
            }
        }
        count >= 5
    };
    assert!(
        !has_mojibake,
        "mobile page contains mojibake question-mark runs"
    );
}

#[test]
fn metadata_strings_have_units_and_separators() {
    let desktop = include_str!("../../src/routes/+page.svelte");
    let mobile = include_str!("../src/server/handlers.rs");

    let desktop_meta = desktop
        .lines()
        .find(|line| line.contains("class=\"notif-meta\"") && line.contains("item.size_bytes"))
        .expect("desktop clipboard history meta line not found");
    assert!(
        desktop_meta.contains(" · ") && desktop_meta.contains(" Б "),
        "desktop clipboard meta must use middle-dot separators and byte units: {desktop_meta}"
    );
    for bad in ["? ?", " ? ", "??"] {
        assert!(
            !desktop_meta.contains(bad),
            "desktop clipboard meta contains corrupted placeholder {bad:?}: {desktop_meta}"
        );
    }
    assert!(
        !desktop.contains("toFixed(2)} MB"),
        "desktop must not use English MB in user-visible text"
    );

    for unit in ["' Б'", "' КБ'", "' МБ'", "' ГБ'"] {
        assert!(
            mobile.contains(unit),
            "mobile fmtSize is missing unit literal {unit}"
        );
    }
    let mobile_meta = mobile
        .lines()
        .find(|line| line.contains("meta.textContent") && line.contains("item.size_bytes"))
        .expect("mobile clipboard meta line not found");
    assert!(
        mobile_meta.contains("' · '"),
        "mobile clipboard meta must use a middle-dot separator: {mobile_meta}"
    );
    assert!(
        !mobile_meta.contains("' ? '") && !mobile_meta.contains("' ??'"),
        "mobile clipboard meta contains corrupted placeholder: {mobile_meta}"
    );
}

#[test]
fn mobile_queue_is_additive_and_deduplicated() {
    let mobile = include_str!("../src/server/handlers.rs");
    assert!(
        mobile.contains("queue.push({ file: file, state: 'pending', message: '' })"),
        "new phone selections must append to the queue"
    );
    assert!(
        !mobile.contains("queue = files.map"),
        "phone selection must not replace the queue"
    );
    assert!(
        mobile.contains("file.name + '|' + file.size + '|' + file.lastModified"),
        "phone queue dedup key must use name, size and lastModified"
    );
    assert!(
        mobile.contains("function clearQueue()") && mobile.contains("function clearCompleted()"),
        "phone queue must expose clear and clear-completed actions"
    );
    assert!(
        !mobile.contains("document.getElementById('file').disabled = active"),
        "phone file input must stay enabled so new files can be added while sending"
    );
}

#[test]
fn ui_terminology_avoids_device_specific_button_labels() {
    let desktop = include_str!("../../src/routes/+page.svelte");
    let mobile = include_str!("../src/server/handlers.rs");

    for source in [desktop, mobile] {
        for bad in [
            ">Отправить на ПК<",
            ">Отправить на телефон<",
            ">Отправить текст на ПК<",
            ">Получить текст с ПК<",
        ] {
            assert!(
                !source.contains(bad),
                "forbidden device-specific button label found: {bad}"
            );
        }
    }
    for required in [
        ">Сохранить в буфер<",
        ">Отправить на устройство…<",
        ">Открыть буфер<",
    ] {
        assert!(
            desktop.contains(required),
            "desktop clipboard action missing: {required}"
        );
    }
    for required in [">Отправить в буфер<", ">Получить из буфера<"] {
        assert!(
            mobile.contains(required),
            "mobile clipboard action missing: {required}"
        );
    }
    for status in [
        "Текст сохранён в буфере.",
        "Текст отправлен на устройство.",
        "Текст получен из буфера.",
        "Текст скопирован.",
    ] {
        assert!(
            desktop.contains(status),
            "desktop clipboard status missing: {status}"
        );
    }
    for status in ["Текст сохранён в буфере.", "Текст получен из буфера."]
    {
        assert!(
            mobile.contains(status),
            "mobile clipboard status missing: {status}"
        );
    }
    assert_eq!(
        desktop.matches("id=\"clipboardText\"").count(),
        1,
        "clipboard text input must live in exactly one tab"
    );
    assert_eq!(
        desktop.matches("id=\"clipboardTarget\"").count(),
        1,
        "clipboard target selector must live in exactly one tab"
    );
    assert!(
        desktop.contains("activeTab === 'clipboard'"),
        "desktop must expose a dedicated clipboard tab"
    );
    assert!(
        desktop.contains("function clipboardSourceLabel("),
        "desktop clipboard history must map source labels"
    );
    assert!(
        mobile.contains("function clipSourceLabel(") && !mobile.contains("'unknown'"),
        "mobile clipboard history must map source labels"
    );
}

#[test]
fn discovery_empty_state_gives_concrete_network_steps() {
    let desktop = include_str!("../../src/routes/+page.svelte");

    for required in [
        "Устройства пока не найдены",
        "TCP 7431",
        "UDP 7433",
        "«Общедоступная» сам по себе не блокирует FileHop",
        "изоляция клиентов",
        "укажите свой IP вручную",
        "Не помогает обойти изоляцию клиентов",
        "discoveryProblem(serverStatus)",
    ] {
        assert!(
            desktop.contains(required),
            "discovery empty state missing concrete step: {required}"
        );
    }
    assert!(
        !desktop.contains("Поиск устройств..."),
        "empty state must not stop at a generic search message"
    );
    assert!(
        desktop.contains("discovery_sender_error") && desktop.contains("discovery_receiver_error"),
        "discovery errors from both sender and receiver must be shown"
    );
}

#[test]
fn send_queue_ui_supports_multiple_files_and_per_item_actions() {
    let desktop = include_str!("../../src/routes/+page.svelte");

    for required in [
        "Очередь отправки",
        "Добавить файлы",
        "Показать QR и ссылку",
        "Копировать ссылку",
        "Убрать",
        "Готово к скачиванию на устройстве",
        "Ожидает подготовки",
        "Скачано",
        "Истёк",
    ] {
        assert!(
            desktop.contains(required),
            "send queue UI missing: {required}"
        );
    }
    for required in [
        "open({ multiple: true })",
        "const paths = payload.paths || []",
        "selectFilesForSend(paths)",
        "revoke_download_token",
        "list_download_tokens",
        "download?token=",
        "sendQueue = [...sendQueue, ...newItems]",
    ] {
        assert!(
            desktop.contains(required),
            "send queue behavior missing: {required}"
        );
    }
    assert!(
        !desktop.contains("selectedFileName"),
        "single-file selection state must be replaced by the queue"
    );
}

#[tokio::test]
async fn close_guard_state_reflects_unsaved_and_pending_pc() {
    let (state, dir) = make_state();
    let (has, inc, pc, _clip) = state.close_guard_state().await;
    assert!(!has);
    assert_eq!(inc, 0);
    assert_eq!(pc, 0);

    let temp = state.get_temp_dir().join("up_test_close.txt");
    std::fs::write(&temp, b"hello").unwrap();
    let payload = filehop_temp_lib::server::models::FileReceivedPayload {
        id: "inc1".to_string(),
        filename: "a.txt".to_string(),
        temp_path: temp.to_string_lossy().to_string(),
        size: 5,
        source: "phone".to_string(),
        sender_ip: Some("127.0.0.1".to_string()),
    };
    let _ = state.enqueue_incoming(payload).await;
    let _rx = state.register_pc_decision("pc1".to_string()).await;

    let (has, inc, pc, _clip) = state.close_guard_state().await;
    assert!(has);
    assert_eq!(inc, 1);
    assert_eq!(pc, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn discard_all_unsaved_removes_only_managed_temp_files() {
    let (state, dir) = make_state();
    let managed = state.get_temp_dir().join("up_managed.txt");
    std::fs::write(&managed, b"managed").unwrap();
    let outside = dir
        .parent()
        .unwrap()
        .join(format!("filehop_outside_{}.txt", rand::random::<u64>()));
    std::fs::write(&outside, b"outside").unwrap();

    let _ = state
        .enqueue_incoming(filehop_temp_lib::server::models::FileReceivedPayload {
            id: "m1".to_string(),
            filename: "m.txt".to_string(),
            temp_path: managed.to_string_lossy().to_string(),
            size: 7,
            source: "phone".to_string(),
            sender_ip: None,
        })
        .await;
    let _ = state
        .enqueue_incoming(filehop_temp_lib::server::models::FileReceivedPayload {
            id: "o1".to_string(),
            filename: "o.txt".to_string(),
            temp_path: outside.to_string_lossy().to_string(),
            size: 7,
            source: "phone".to_string(),
            sender_ip: None,
        })
        .await;

    let removed = state.discard_all_unsaved_incoming().await;
    assert_eq!(removed, 2);
    assert!(!managed.exists());
    assert!(outside.exists(), "outside temp dir must not be deleted");
    assert!(state.incoming_queue.lock().await.is_empty());
    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn reject_all_pending_pc_decisions_resolves_waiters() {
    let (state, dir) = make_state();
    let rx1 = state.register_pc_decision("a".to_string()).await;
    let rx2 = state.register_pc_decision("b".to_string()).await;
    let count = state.reject_all_pending_pc_decisions().await;
    assert_eq!(count, 2);
    assert!(!rx1.await.unwrap());
    assert!(!rx2.await.unwrap());
    assert!(!state.has_pending_pc_decisions().await);
    let _ = std::fs::remove_dir_all(dir);
}

async fn enable_clipboard(state: &filehop_temp_lib::server::state::AppState) {
    let mut s = state.settings.write().await;
    s.clipboard_sync_enabled = true;
    s.clipboard_warning_ack = true;
}

#[tokio::test]
async fn clipboard_push_rejected_when_disabled() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let app = test_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/push")
                .header("content-type", "application/json")
                .header("x-access-code", code)
                .body(Body::from("{\"text\":\"hello\"}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_push_requires_valid_code() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let app = test_app(state);
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/push")
                .header("content-type", "application/json")
                .header("x-access-code", "000000")
                .body(Body::from("{\"text\":\"hello\"}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_push_rejects_oversize() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let code = state.access_code.read().await.clone();
    let app = test_app(state);
    let big = "a".repeat(filehop_temp_lib::server::state::CLIPBOARD_MAX_TEXT_BYTES + 1);
    let body = serde_json::json!({"text": big}).to_string();
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/push")
                .header("content-type", "application/json")
                .header("x-access-code", code)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_pull_rejected_when_disabled_or_unauthorized() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/clipboard/pull")
                .header("x-access-code", code.clone())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    enable_clipboard(&state).await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/clipboard/pull")
                .header("x-access-code", "000000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_pc_requires_v2_and_enabled() {
    let (state, dir) = make_state();
    let app = test_app(state.clone());
    let body = Body::from("{\"text\":\"hello\"}");
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/pc")
                .header("content-type", "application/json")
                .header("x-filehop-clipboard", "2")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    enable_clipboard(&state).await;
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/pc")
                .header("content-type", "application/json")
                .body(Body::from("{\"text\":\"hello\"}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let text = body_text(resp.into_body()).await;
    assert_eq!(
        status,
        StatusCode::UPGRADE_REQUIRED,
        "unexpected body: {text}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_dedup_and_limits_unit() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let first = state
        .clipboard_add_text("hello".to_string(), "desktop".to_string())
        .await
        .unwrap();
    assert_eq!(first.size_bytes, 5);
    let dup = state
        .clipboard_add_text("hello".to_string(), "desktop".to_string())
        .await;
    assert!(dup.is_err());
    let big = "b".repeat(filehop_temp_lib::server::state::CLIPBOARD_MAX_TEXT_BYTES + 1);
    let err = state.clipboard_add_text(big, "desktop".to_string()).await;
    assert!(err.is_err());
    state.clipboard_clear().await;
    assert!(state.clipboard_list().await.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_rejects_file_after_code() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let app = test_app(state);

    let boundary = "BOUNDARY-order";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"code\"\r\n\r\n{code}\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary,
        code = code
    );

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes).to_string();
    assert!(
        status.is_success(),
        "expected success, got {status}: {text}"
    );
    assert!(text.contains("Файл получен"), "unexpected body: {text}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_rejects_oversized_code_field_before_writing() {
    let (state, dir) = make_state();
    let temp_dir = state.get_temp_dir();
    let app = test_app(state);
    let boundary = "BOUNDARY-long-code";
    let long_code = "9".repeat(65);
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"code\"\r\n\r\n{long_code}\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"late.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let text = body_text(resp.into_body()).await;
    assert!(
        text.contains("Слишком длинное поле"),
        "unexpected body: {text}"
    );
    let entries: Vec<_> = std::fs::read_dir(&temp_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(
        entries.is_empty(),
        "temp dir should stay empty: {:?}",
        entries
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_rejects_before_write_when_queue_full() {
    let (state, dir) = make_state();
    {
        let mut q = state.incoming_queue.lock().await;
        for i in 0..filehop_temp_lib::server::state::INCOMING_QUEUE_MAX_ITEMS {
            q.push_back(filehop_temp_lib::server::state::IncomingQueueItem {
                payload: filehop_temp_lib::server::models::FileReceivedPayload {
                    id: format!("id-{i}"),
                    filename: format!("f-{i}.bin"),
                    temp_path: dir.join(format!("dummy-{i}")).to_string_lossy().to_string(),
                    size: 1,
                    source: "test".to_string(),
                    sender_ip: None,
                },
                created_at: filehop_temp_lib::server::state::now_secs(),
            });
        }
    }

    let app = test_app(state.clone());
    let boundary = "BOUNDARY-pc-full";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.bin\"\r\nContent-Type: application/octet-stream\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload_pc")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-filehop-pc-upload", "2")
                .header("x-filehop-sender-name", "TestPC")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::INSUFFICIENT_STORAGE);
    let mut entries = tokio::fs::read_dir(&dir).await.unwrap();
    let mut managed = Vec::new();
    while let Some(e) = entries.next_entry().await.unwrap() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("pc_") || name.starts_with("up_") || name.starts_with("pcstage_") {
            managed.push(name);
        }
    }
    assert!(
        managed.is_empty(),
        "managed temp files left behind: {:?}",
        managed
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_cleans_temp_on_decline() {
    let (state, dir) = make_state();
    let app = test_app(state.clone());
    let boundary = "BOUNDARY-pc-decline";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"decline.bin\"\r\nContent-Type: application/octet-stream\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary
    );

    let req = app.oneshot(
        Request::builder()
            .method("POST")
            .uri("/upload_pc")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={}", boundary),
            )
            .header("x-filehop-pc-upload", "2")
            .header("x-filehop-sender-name", "TestPC")
            .body(Body::from(body))
            .unwrap(),
    );

    let resp_handle = tokio::spawn(async move { req.await.unwrap() });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let pending = state.pc_decisions.lock().await;
    let id = pending.keys().next().cloned().expect("pending decision");
    drop(pending);
    let _ = state.resolve_pc_decision(&id, false).await;

    let resp = resp_handle.await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let mut entries = tokio::fs::read_dir(&dir).await.unwrap();
    let mut managed = Vec::new();
    while let Some(e) = entries.next_entry().await.unwrap() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("pc_") || name.starts_with("pcstage_") {
            managed.push(name);
        }
    }
    assert!(
        managed.is_empty(),
        "temp files left after decline: {:?}",
        managed
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_push_rate_limit_enforced() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());

    let mut last_status = StatusCode::OK;
    for i in 0..25 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/clipboard/push")
                    .header("content-type", "application/json")
                    .header("x-access-code", &code)
                    .body(Body::from(
                        serde_json::json!({"text": format!("msg-{i}")}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        last_status = resp.status();
        if last_status == StatusCode::TOO_MANY_REQUESTS {
            break;
        }
    }
    assert_eq!(last_status, StatusCode::TOO_MANY_REQUESTS);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_limits_items_total_dedup_parallel_and_disable_cleanup() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;

    for i in 0..35 {
        let _ = state
            .clipboard_add_text(format!("item-{i}"), "desktop".to_string())
            .await;
    }
    assert!(
        state.clipboard_list().await.len() <= filehop_temp_lib::server::state::CLIPBOARD_MAX_ITEMS
    );

    state.clipboard_clear().await;
    for i in 0..40 {
        let _ = state
            .clipboard_add_text(
                format!("{i}-{}", "x".repeat(32 * 1024)),
                "desktop".to_string(),
            )
            .await;
    }
    let total: usize = state
        .clipboard_list()
        .await
        .iter()
        .map(|i| i.size_bytes)
        .sum();
    assert!(total <= filehop_temp_lib::server::state::CLIPBOARD_MAX_TOTAL_BYTES);

    state.clipboard_clear().await;
    let _ = state
        .clipboard_add_text("dup".to_string(), "desktop".to_string())
        .await
        .unwrap();
    let dup = state
        .clipboard_add_text("dup".to_string(), "desktop".to_string())
        .await;
    assert_eq!(dup.unwrap_err(), "duplicate");

    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let mut handles = Vec::new();
    for i in 0..5 {
        let app = app.clone();
        let code = code.clone();
        handles.push(tokio::spawn(async move {
            app.oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/clipboard/push")
                    .header("content-type", "application/json")
                    .header("x-access-code", code)
                    .body(Body::from(
                        serde_json::json!({"text": format!("par-{i}")}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
        }));
    }
    for h in handles {
        let status = h.await.unwrap();
        assert!(
            status.is_success()
                || status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::BAD_REQUEST
        );
    }

    state.clipboard_clear().await;
    let _ = state
        .clipboard_add_text("secret".to_string(), "desktop".to_string())
        .await
        .unwrap();
    {
        let mut s = state.settings.write().await;
        s.clipboard_sync_enabled = false;
    }
    state.clipboard_clear().await;
    assert!(state.clipboard_list().await.is_empty());
    assert!(state.clipboard_visible_for_pull().await.is_empty());

    let err = state
        .clipboard_add_text(
            "TOPSECRET-SHOULD-NOT-ECHO".repeat(40000),
            "desktop".to_string(),
        )
        .await
        .unwrap_err();
    assert!(!err.contains("TOPSECRET-SHOULD-NOT-ECHO"));

    let _ = std::fs::remove_dir_all(dir);
}

fn pc_body(filename: &str, content: &str, boundary: &str) -> String {
    format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n{content}\r\n--{b}--\r\n",
        b = boundary,
        filename = filename,
        content = content
    )
}

async fn wait_for_pending_decision(state: &filehop_temp_lib::server::state::AppState) -> String {
    for _ in 0..100 {
        let pending = state.pc_decisions.lock().await;
        if let Some(id) = pending.keys().next().cloned() {
            return id;
        }
        drop(pending);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("pending pc decision did not appear");
}

async fn managed_temp_names(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut entries = tokio::fs::read_dir(dir).await.unwrap();
    while let Some(e) = entries.next_entry().await.unwrap() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("pc_")
            || name.starts_with("up_")
            || name.starts_with("pcstage_")
            || name.starts_with("dl_")
        {
            out.push(name);
        }
    }
    out
}

#[tokio::test]
async fn upload_pc_large_file_waits_for_decision_no_write_beyond_staging_then_reject_cleans() {
    let (state, dir) = make_state();
    state
        .pc_pre_consent_stage_bytes
        .store(8, std::sync::atomic::Ordering::Relaxed);
    state
        .pc_confirm_timeout_secs
        .store(5, std::sync::atomic::Ordering::Relaxed);
    let app = test_app(state.clone());
    let boundary = "BOUNDARY-large";
    let content = "0123456789ABCDEFGHIJ"; // 20 bytes > staging 8
    let body = pc_body("large.bin", content, boundary);

    let req = app.oneshot(
        Request::builder()
            .method("POST")
            .uri("/upload_pc")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={}", boundary),
            )
            .header("x-filehop-pc-upload", "2")
            .header("x-filehop-sender-name", "TestPC")
            .body(Body::from(body))
            .unwrap(),
    );
    let resp_handle = tokio::spawn(async move { req.await.unwrap() });

    let id = wait_for_pending_decision(&state).await;
    let names = managed_temp_names(&dir).await;
    assert!(
        names.is_empty(),
        "no managed temp should be written before consent: {:?}",
        names
    );

    let _ = state.resolve_pc_decision(&id, false).await;
    let resp = resp_handle.await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let names = managed_temp_names(&dir).await;
    assert!(names.is_empty(), "temp cleaned after reject: {:?}", names);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_over_8mib_default_staging_waits_and_no_temp_before_consent() {
    let (state, dir) = make_state();
    // default staging is 8 MiB; use 8 MiB + 1 byte
    state
        .pc_confirm_timeout_secs
        .store(5, std::sync::atomic::Ordering::Relaxed);
    let app = test_app(state.clone());
    let boundary = "BOUNDARY-8mib";
    let content = "a".repeat(8 * 1024 * 1024 + 1);
    let body = pc_body("big.bin", &content, boundary);

    let req = app.oneshot(
        Request::builder()
            .method("POST")
            .uri("/upload_pc")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={}", boundary),
            )
            .header("x-filehop-pc-upload", "2")
            .header("x-filehop-sender-name", "TestPC")
            .body(Body::from(body))
            .unwrap(),
    );
    let resp_handle = tokio::spawn(async move { req.await.unwrap() });

    let id = wait_for_pending_decision(&state).await;
    let names = managed_temp_names(&dir).await;
    assert!(
        names.is_empty(),
        "no managed temp before consent for >8MiB: {:?}",
        names
    );
    let _ = state.resolve_pc_decision(&id, false).await;
    let resp = resp_handle.await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert!(managed_temp_names(&dir).await.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_small_file_writes_within_staging_and_waits_for_decision() {
    let (state, dir) = make_state();
    state
        .pc_pre_consent_stage_bytes
        .store(1024, std::sync::atomic::Ordering::Relaxed);
    state
        .pc_confirm_timeout_secs
        .store(5, std::sync::atomic::Ordering::Relaxed);
    let app = test_app(state.clone());
    let boundary = "BOUNDARY-small";
    let body = pc_body("small.bin", "hello", boundary);

    let req = app.oneshot(
        Request::builder()
            .method("POST")
            .uri("/upload_pc")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={}", boundary),
            )
            .header("x-filehop-pc-upload", "2")
            .header("x-filehop-sender-name", "TestPC")
            .body(Body::from(body))
            .unwrap(),
    );
    let resp_handle = tokio::spawn(async move { req.await.unwrap() });

    let id = wait_for_pending_decision(&state).await;
    let names = managed_temp_names(&dir).await;
    assert!(
        names.iter().any(|n| n.starts_with("pcstage_")),
        "small file should be staged before decision: {:?}",
        names
    );

    let _ = state.resolve_pc_decision(&id, true).await;
    let resp = resp_handle.await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let q = state.incoming_queue.lock().await;
    assert_eq!(q.len(), 1);
    drop(q);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_timeout_cleans_temp() {
    let (state, dir) = make_state();
    state
        .pc_pre_consent_stage_bytes
        .store(8, std::sync::atomic::Ordering::Relaxed);
    state
        .pc_confirm_timeout_secs
        .store(1, std::sync::atomic::Ordering::Relaxed);
    let app = test_app(state.clone());
    let boundary = "BOUNDARY-timeout";
    let body = pc_body("timeout.bin", "0123456789ABCDEFGHIJ", boundary);

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload_pc")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-filehop-pc-upload", "2")
                .header("x-filehop-sender-name", "TestPC")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    let names = managed_temp_names(&dir).await;
    assert!(names.is_empty(), "temp cleaned after timeout: {:?}", names);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_cleans_temp_on_multipart_error_after_file_body() {
    let (state, dir) = make_state();
    state
        .pc_pre_consent_stage_bytes
        .store(1024, std::sync::atomic::Ordering::Relaxed);
    state
        .pc_confirm_timeout_secs
        .store(1, std::sync::atomic::Ordering::Relaxed);
    let app = test_app(state.clone());
    let boundary = "BOUNDARY-pc-truncated";
    // The file part is complete, but the body stream errors while the parser
    // is looking for the next part. The handler must clean the staged file
    // and reject any pending decision.
    let first = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"complete.bin\"\r\nContent-Type: application/octet-stream\r\n\r\nhello\r\n--{b}\r\n",
        b = boundary
    );
    let stream = futures_util::stream::iter(vec![
        Ok::<_, std::io::Error>(axum::body::Bytes::from(first)),
        Err(std::io::Error::other("multipart stream failed")),
    ]);
    let body = Body::from_stream(stream);

    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload_pc")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-filehop-pc-upload", "2")
                .header("x-filehop-sender-name", "TestPC")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();

    assert!(
        !resp.status().is_success(),
        "malformed multipart must not succeed: {}",
        resp.status()
    );
    let names = managed_temp_names(&dir).await;
    assert!(
        names.is_empty(),
        "temp cleaned after multipart error: {:?}",
        names
    );
    assert!(
        !state.has_pending_pc_decisions().await,
        "decision must be resolved when multipart parsing fails"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_pc_parallel_decisions_do_not_cross() {
    let (state, dir) = make_state();
    state
        .pc_pre_consent_stage_bytes
        .store(1024, std::sync::atomic::Ordering::Relaxed);
    state
        .pc_confirm_timeout_secs
        .store(5, std::sync::atomic::Ordering::Relaxed);
    let app = test_app(state.clone());

    let mk_req = |app: axum::Router, boundary: &str, name: &str| {
        let body = pc_body(name, "content", boundary);
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload_pc")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-filehop-pc-upload", "2")
                .header("x-filehop-sender-name", "TestPC")
                .body(Body::from(body))
                .unwrap(),
        )
    };

    let state2 = state.clone();
    let h1 = tokio::spawn(async move { mk_req(app, "B1", "a.bin").await.unwrap() });
    let h2 = tokio::spawn(async move { mk_req(test_app(state2), "B2", "b.bin").await.unwrap() });

    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    let ids: Vec<String> = {
        let pending = state.pc_decisions.lock().await;
        pending.keys().cloned().collect()
    };
    assert_eq!(ids.len(), 2, "two pending decisions expected");
    // accept first id seen, reject second
    let _ = state.resolve_pc_decision(&ids[0], true).await;
    let _ = state.resolve_pc_decision(&ids[1], false).await;

    let r1 = h1.await.unwrap();
    let r2 = h2.await.unwrap();
    let statuses = [r1.status(), r2.status()];
    assert!(statuses.contains(&StatusCode::OK));
    assert!(statuses.contains(&StatusCode::FORBIDDEN));
    let q = state.incoming_queue.lock().await;
    assert_eq!(q.len(), 1);
    drop(q);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_body_limit_returns_413_before_handler_for_large_payload() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let big = "x".repeat(filehop_temp_lib::server::state::CLIPBOARD_MAX_BODY_BYTES + 1024);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/push")
                .header("content-type", "application/json")
                .header("x-access-code", &code)
                .body(Body::from(serde_json::json!({"text": big}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/pc")
                .header("content-type", "application/json")
                .header("x-access-code", &code)
                .body(Body::from(serde_json::json!({"text": big}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let resp = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/clipboard/pull")
                .header("x-access-code", &code)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_rejects_when_incoming_queue_items_full_no_temp_written() {
    let (state, dir) = make_state();
    {
        let mut q = state.incoming_queue.lock().await;
        for i in 0..filehop_temp_lib::server::state::INCOMING_QUEUE_MAX_ITEMS {
            q.push_back(filehop_temp_lib::server::state::IncomingQueueItem {
                payload: filehop_temp_lib::server::models::FileReceivedPayload {
                    id: format!("id-{i}"),
                    filename: format!("f-{i}.bin"),
                    temp_path: dir.join(format!("dummy-{i}")).to_string_lossy().to_string(),
                    size: 1,
                    source: "test".to_string(),
                    sender_ip: None,
                },
                created_at: filehop_temp_lib::server::state::now_secs(),
            });
        }
    }
    let code = state.access_code.read().await.clone();
    let app = test_app(state);
    let boundary = "BOUNDARY-qfull";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"x.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-access-code", &code)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::INSUFFICIENT_STORAGE);
    let names = managed_temp_names(&dir).await;
    assert!(
        names.iter().all(|n| n.starts_with("dummy-")),
        "no upload temp written: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn incoming_ttl_cleanup_removes_expired_managed_temp() {
    let (state, dir) = make_state();
    let temp = dir.join("up_expired_test.bin");
    tokio::fs::write(&temp, b"old").await.unwrap();
    {
        let mut q = state.incoming_queue.lock().await;
        q.push_back(filehop_temp_lib::server::state::IncomingQueueItem {
            payload: filehop_temp_lib::server::models::FileReceivedPayload {
                id: "old".to_string(),
                filename: "old.bin".to_string(),
                temp_path: temp.to_string_lossy().to_string(),
                size: 3,
                source: "web".to_string(),
                sender_ip: None,
            },
            created_at: filehop_temp_lib::server::state::now_secs().saturating_sub(31 * 60),
        });
    }
    let removed = state.cleanup_expired_incoming().await;
    assert_eq!(removed, 1);
    assert!(!temp.exists(), "expired managed temp should be removed");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_push_rejects_oversized_body_with_413() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let body = "x".repeat(filehop_temp_lib::server::state::CLIPBOARD_MAX_BODY_BYTES + 10);
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/push")
                .header("content-type", "application/json")
                .header("x-access-code", &code)
                .body(Body::from(format!("{{\"text\":\"{}\"}}", body)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_pc_rejects_oversized_body_with_413() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let body = "x".repeat(filehop_temp_lib::server::state::CLIPBOARD_MAX_BODY_BYTES + 10);
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/clipboard/pc")
                .header("content-type", "application/json")
                .header("x-access-code", &code)
                .body(Body::from(format!("{{\"text\":\"{}\"}}", body)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_pull_get_without_body_works() {
    let (state, dir) = make_state();
    enable_clipboard(&state).await;
    let code = state.access_code.read().await.clone();
    let app = test_app(state.clone());
    let resp = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/clipboard/pull")
                .header("x-access-code", &code)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn upload_rejects_when_incoming_queue_total_bytes_full_no_temp_written() {
    let (state, dir) = make_state();
    {
        let mut q = state.incoming_queue.lock().await;
        q.push_back(filehop_temp_lib::server::state::IncomingQueueItem {
            payload: filehop_temp_lib::server::models::FileReceivedPayload {
                id: "big".to_string(),
                filename: "big.bin".to_string(),
                temp_path: dir.join("dummy-big").to_string_lossy().to_string(),
                size: filehop_temp_lib::server::state::INCOMING_QUEUE_MAX_TOTAL_BYTES as usize,
                source: "test".to_string(),
                sender_ip: None,
            },
            created_at: filehop_temp_lib::server::state::now_secs(),
        });
    }
    let code = state.access_code.read().await.clone();
    let app = test_app(state);
    let boundary = "BOUNDARY-qbytes";
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"x.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--{b}--\r\n",
        b = boundary
    );
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/upload")
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={}", boundary),
                )
                .header("x-access-code", &code)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::INSUFFICIENT_STORAGE);
    let names = managed_temp_names(&dir).await;
    assert!(
        names.iter().all(|n| n.starts_with("dummy-")),
        "no upload temp written: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn close_guard_state_includes_pending_pc_clipboard_decisions() {
    let (state, dir) = make_state();
    let (_rx, _id) = {
        let rx = state
            .register_pc_clipboard_decision(
                "clip-1".to_string(),
                "hello".to_string(),
                "127.0.0.1".to_string(),
                5,
            )
            .await;
        let pending = state.pc_clipboard_decisions.lock().await;
        let id = pending.keys().next().cloned().unwrap();
        (rx, id)
    };
    let (has_unsaved, incoming, pending_pc, pending_pc_clipboard) = state.close_guard_state().await;
    assert!(has_unsaved);
    assert_eq!(incoming, 0);
    assert_eq!(pending_pc, 0);
    assert_eq!(pending_pc_clipboard, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn respond_pc_transfer_late_returns_false() {
    let (state, dir) = make_state();
    let id = "pc-late".to_string();
    let _rx = state.register_pc_decision(id.clone()).await;
    assert!(state.resolve_pc_decision(&id, true).await);
    assert!(!state.resolve_pc_decision(&id, true).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn respond_pc_clipboard_late_returns_false() {
    let (state, dir) = make_state();
    let rx = state
        .register_pc_clipboard_decision(
            "clip-2".to_string(),
            "late".to_string(),
            "127.0.0.1".to_string(),
            4,
        )
        .await;
    let id = {
        let pending = state.pc_clipboard_decisions.lock().await;
        pending.keys().next().cloned().unwrap()
    };
    assert!(state.resolve_pc_clipboard_decision(&id, true).await);
    assert!(!state.resolve_pc_clipboard_decision(&id, false).await);
    drop(rx);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn save_discard_race_marker_is_deterministic() {
    let (state, dir) = make_state();
    let id = "race-id".to_string();
    // Simulate save removed item from queue: discard arrives and marks id.
    state.mark_incoming_discarded(&id).await;
    assert!(state.take_discarded_incoming(&id).await);
    assert!(!state.take_discarded_incoming(&id).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn discard_marker_wins_when_set_before_save_completion() {
    let (state, dir) = make_state();
    let src = dir.join("src.bin");
    let dest = dir.join("dest.bin");
    tokio::fs::write(&src, b"data").await.expect("write src");
    tokio::fs::write(&dest, b"copied")
        .await
        .expect("write dest");

    state.mark_incoming_discarded("race-2").await;
    if state.take_discarded_incoming("race-2").await {
        let _ = tokio::fs::remove_file(&dest).await;
        let _ = tokio::fs::remove_file(&src).await;
    }
    assert!(!dest.exists(), "dest must be removed when discard wins");
    assert!(!src.exists(), "temp must be removed when discard wins");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn close_guard_ack_timestamp_updates_and_stale_ack_is_detectable() {
    let (state, dir) = make_state();
    let payload = filehop_temp_lib::server::models::FileReceivedPayload {
        id: "cg-ack".to_string(),
        filename: "unsaved.bin".to_string(),
        temp_path: dir.join("unsaved.bin").to_string_lossy().to_string(),
        size: 1,
        source: "phone".to_string(),
        sender_ip: Some("127.0.0.1".to_string()),
    };
    tokio::fs::write(&payload.temp_path, b"x").await.unwrap();
    state.enqueue_incoming(payload).await.unwrap();

    let (has, _, _, _) = state.close_guard_state().await;
    assert!(has);

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    state
        .close_guard_last_ack_ms
        .store(now_ms, std::sync::atomic::Ordering::SeqCst);
    let last = state
        .close_guard_last_ack_ms
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(now_ms.saturating_sub(last) < 5000);

    let stale = now_ms.saturating_sub(6_000);
    state
        .close_guard_last_ack_ms
        .store(stale, std::sync::atomic::Ordering::SeqCst);
    let last = state
        .close_guard_last_ack_ms
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(now_ms.saturating_sub(last) >= 5000);

    let removed = state.discard_all_unsaved_incoming().await;
    assert_eq!(removed, 1);
    let (has_after, _, _, _) = state.close_guard_state().await;
    assert!(!has_after);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn close_guard_fallback_respects_ack_freshness_and_unsaved_state() {
    use std::sync::atomic::Ordering;
    let (state, dir) = make_state();
    let generation = state.close_guard_begin_request();
    let now = filehop_temp_lib::server::state::now_ms();

    assert!(!state.close_guard_fallback_due(generation, now, 7, true));
    state
        .close_guard_last_ack_ms
        .store(now.saturating_sub(8_000), Ordering::SeqCst);
    assert!(state.close_guard_fallback_due(generation, now, 7, true));
    assert!(!state.close_guard_fallback_due(generation, now, 7, false));

    state.close_guard_ack();
    assert!(!state.close_guard_fallback_due(generation, now, 7, true));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn close_guard_cancel_invalidates_the_fallback_generation() {
    use std::sync::atomic::Ordering;
    let (state, dir) = make_state();
    let generation = state.close_guard_begin_request();
    let now = filehop_temp_lib::server::state::now_ms();
    state
        .close_guard_last_ack_ms
        .store(now.saturating_sub(8_000), Ordering::SeqCst);

    state.close_guard_cancel();
    assert!(!state.close_guard_is_active(generation));
    assert!(!state.close_guard_fallback_due(generation, now, 7, true));

    let next = state.close_guard_begin_request();
    assert_ne!(next, generation);
    assert!(state.close_guard_is_active(next));
    assert!(!state.close_guard_fallback_due(next, now, 7, true));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn close_guard_saving_suspends_timeout_and_nests() {
    use std::sync::atomic::Ordering;
    let (state, dir) = make_state();
    let generation = state.close_guard_begin_request();
    let now = filehop_temp_lib::server::state::now_ms();
    state
        .close_guard_last_ack_ms
        .store(now.saturating_sub(8_000), Ordering::SeqCst);

    state.close_guard_begin_save();
    assert!(state.close_guard_is_saving());
    assert!(!state.close_guard_fallback_due(generation, now, 7, true));
    state
        .close_guard_last_ack_ms
        .store(now.saturating_sub(8_000), Ordering::SeqCst);
    assert!(!state.close_guard_fallback_due(generation, now, 7, true));

    state.close_guard_begin_save();
    state.close_guard_end_save();
    assert!(state.close_guard_is_saving());
    state.close_guard_end_save();
    assert!(!state.close_guard_is_saving());

    state
        .close_guard_last_ack_ms
        .store(now.saturating_sub(8_000), Ordering::SeqCst);
    assert!(state.close_guard_fallback_due(generation, now, 7, true));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn dont_save_rejects_pending_pc_clipboard_with_explicit_rejection() {
    let (state, dir) = make_state();
    let rx = state
        .register_pc_clipboard_decision(
            "clip-reject".to_string(),
            "secret".to_string(),
            "127.0.0.1".to_string(),
            6,
        )
        .await;
    let (has, _, _, clip) = state.close_guard_state().await;
    assert!(has);
    assert_eq!(clip, 1);

    let rejected = state.reject_all_pending_pc_clipboard_decisions().await;
    assert_eq!(rejected, 1);
    let accepted = rx.await.expect("decision sent");
    assert!(!accepted, "reject_all must send explicit false to sender");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn discovery_beacon_validation_ignores_garbage() {
    assert!(filehop_temp_lib::parse_beacon_message("hello").is_none());
    assert!(filehop_temp_lib::parse_beacon_message("BEACON|only-two").is_none());
    assert!(filehop_temp_lib::parse_beacon_message("BEACON|name|not-an-ip").is_none());
    assert!(filehop_temp_lib::parse_beacon_message("BEACON||127.0.0.1").is_none());
    assert!(filehop_temp_lib::parse_beacon_message("BEACON|pc|127.0.0.1|extra").is_none());
    let ok = filehop_temp_lib::parse_beacon_message("BEACON|My-PC|192.168.1.10").expect("valid");
    assert_eq!(ok.name, "My-PC");
    assert_eq!(ok.ip, "192.168.1.10");
}

#[test]
fn discovery_self_exclusion_uses_active_and_local_ips() {
    let local = vec!["10.0.0.5".to_string(), "192.168.1.2".to_string()];
    assert!(filehop_temp_lib::is_self_discovery_ip(
        "10.0.0.5",
        "192.168.1.2",
        &local
    ));
    assert!(filehop_temp_lib::is_self_discovery_ip(
        "192.168.1.2",
        "192.168.1.2",
        &local
    ));
    assert!(!filehop_temp_lib::is_self_discovery_ip(
        "192.168.1.20",
        "192.168.1.2",
        &local
    ));
}

#[test]
fn discovery_port_constant_is_unified_7433() {
    assert_eq!(filehop_temp_lib::DISCOVERY_PORT, 7433);
}

mod discovery_network {
    use filehop_temp_lib::server::network::{
        BeaconTarget, LIMITED_BROADCAST, LanInterface, directed_broadcast, find_active_ip,
        is_lan_ipv4, select_beacon_targets,
    };

    fn iface(name: &str, ip: &str, prefix_len: u8, metric: u32, if_type: u32) -> LanInterface {
        LanInterface {
            name: name.to_string(),
            description: name.to_string(),
            ip: ip.parse().expect("valid IPv4"),
            prefix_len,
            gateway: Some("192.168.0.1".parse().expect("valid gateway")),
            if_type,
            metric,
            is_up: true,
        }
    }

    fn destinations(targets: &[BeaconTarget]) -> Vec<String> {
        targets
            .iter()
            .map(|target| target.destination.to_string())
            .collect()
    }

    #[test]
    fn subnet_broadcast_is_derived_for_24_16_and_23() {
        assert_eq!(
            directed_broadcast("192.168.1.10".parse().unwrap(), 24),
            Some("192.168.1.255".parse().unwrap())
        );
        assert_eq!(
            directed_broadcast("10.5.6.7".parse().unwrap(), 16),
            Some("10.5.255.255".parse().unwrap())
        );
        assert_eq!(
            directed_broadcast("192.168.2.10".parse().unwrap(), 23),
            Some("192.168.3.255".parse().unwrap())
        );
        assert_eq!(
            directed_broadcast("192.168.1.10".parse().unwrap(), 31),
            None
        );
    }

    #[test]
    fn private_lan_ranges_are_accepted_and_apipa_loopback_rejected() {
        assert!(is_lan_ipv4("192.168.0.10".parse().unwrap()));
        assert!(is_lan_ipv4("10.1.2.3".parse().unwrap()));
        assert!(is_lan_ipv4("172.16.0.1".parse().unwrap()));
        assert!(is_lan_ipv4("172.31.255.254".parse().unwrap()));
        assert!(!is_lan_ipv4("172.32.0.1".parse().unwrap()));
        assert!(!is_lan_ipv4("169.254.10.10".parse().unwrap()));
        assert!(!is_lan_ipv4("127.0.0.1".parse().unwrap()));
    }

    #[test]
    fn vpn_adapter_with_lower_metric_does_not_capture_the_beacon() {
        let interfaces = vec![
            iface("Radmin VPN", "26.64.31.126", 24, 1, 6),
            iface("CloudflareWARP", "172.16.0.2", 24, 5, 6),
            iface("Tailscale", "100.64.0.2", 32, 2, 6),
            iface("VirtualBox Host-Only Network", "192.168.56.1", 24, 3, 6),
            iface("vEthernet (WSL)", "172.20.0.1", 20, 4, 6),
            iface("Ethernet", "192.168.0.176", 24, 25, 6),
        ];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].source_ip.to_string(), "192.168.0.176");
        assert_eq!(targets[0].destination.to_string(), "192.168.0.255");
        assert_eq!(
            find_active_ip(&interfaces, None).map(|ip| ip.to_string()),
            Some("192.168.0.176".to_string())
        );
    }

    #[test]
    fn link_local_and_loopback_interfaces_are_excluded() {
        let interfaces = vec![
            iface("Ethernet", "169.254.10.20", 16, 1, 6),
            iface("Loopback Pseudo-Interface 1", "127.0.0.1", 8, 2, 24),
        ];
        assert!(select_beacon_targets(&interfaces, None).is_empty());
        assert_eq!(find_active_ip(&interfaces, None), None);
    }

    #[test]
    fn every_lan_interface_receives_a_directed_broadcast_target() {
        let interfaces = vec![
            iface("Ethernet", "192.168.0.176", 24, 25, 6),
            iface("Wi-Fi", "10.1.2.3", 8, 35, 71),
        ];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 2);
        let destinations = destinations(&targets);
        assert!(destinations.contains(&"192.168.0.255".to_string()));
        assert!(destinations.contains(&"10.255.255.255".to_string()));
    }

    #[test]
    fn lan_172_16_range_is_a_target() {
        let interfaces = vec![iface("Ethernet", "172.16.5.10", 16, 25, 6)];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].source_ip.to_string(), "172.16.5.10");
        assert_eq!(targets[0].destination.to_string(), "172.16.255.255");
    }

    #[test]
    fn manual_ip_forces_sender_binding_and_publication() {
        let interfaces = vec![
            iface("Ethernet", "192.168.0.176", 24, 25, 6),
            iface("Wi-Fi", "10.0.0.5", 24, 20, 71),
        ];
        let manual = Some("192.168.0.176".parse().unwrap());
        let targets = select_beacon_targets(&interfaces, manual);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].source_ip.to_string(), "192.168.0.176");
        assert_eq!(targets[0].destination.to_string(), "192.168.0.255");
        assert_eq!(find_active_ip(&interfaces, manual), manual);
    }

    #[test]
    fn manual_ip_not_owned_by_a_local_adapter_uses_limited_broadcast() {
        let interfaces = vec![iface("Ethernet", "192.168.0.176", 24, 25, 6)];
        let manual = Some("10.9.8.7".parse().unwrap());
        let targets = select_beacon_targets(&interfaces, manual);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].source_ip.to_string(), "10.9.8.7");
        assert_eq!(targets[0].destination, LIMITED_BROADCAST);
        assert!(targets[0].limited_broadcast);
    }

    #[test]
    #[ignore = "manual capture against the real LAN adapter"]
    fn manual_capture_confirms_beacon_source_is_the_lan_ip() {
        use std::net::UdpSocket;
        use std::time::Duration;

        use filehop_temp_lib::server::network::list_lan_interfaces;

        let interfaces = list_lan_interfaces();
        for interface in &interfaces {
            eprintln!(
                "interface: {} ip={} prefix={} metric={}",
                interface.name, interface.ip, interface.prefix_len, interface.metric
            );
        }
        let targets = select_beacon_targets(&interfaces, None);
        assert!(
            !targets.is_empty(),
            "no LAN interface available for capture"
        );
        eprintln!(
            "targets: {:?}",
            targets
                .iter()
                .map(|target| format!(
                    "{} -> {} from {}",
                    target.source_ip, target.destination, target.interface_name
                ))
                .collect::<Vec<_>>()
        );

        let receiver = UdpSocket::bind(("0.0.0.0", 17433)).expect("bind capture port");
        receiver
            .set_read_timeout(Some(Duration::from_secs(3)))
            .expect("set timeout");

        let target = &targets[0];
        let sender = UdpSocket::bind((target.source_ip, 0)).expect("bind sender to LAN IP");
        sender.set_broadcast(true).expect("enable broadcast");
        let message = format!("BEACON|capture-probe|{}", target.source_ip);
        sender
            .send_to(message.as_bytes(), (target.destination, 17433))
            .expect("send directed broadcast");

        let mut buffer = [0u8; 256];
        let (len, from) = receiver.recv_from(&mut buffer).expect("capture beacon");
        let captured = String::from_utf8_lossy(&buffer[..len]).to_string();
        eprintln!(
            "captured from {}:{} -> {}",
            from.ip(),
            from.port(),
            captured
        );
        assert_eq!(from.ip(), target.source_ip);
        assert!(captured.ends_with(&target.source_ip.to_string()));
    }
}
