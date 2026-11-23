use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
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

async fn body_text(body: Body) -> String {
    let bytes = body.collect().await.unwrap().to_bytes();
    String::from_utf8_lossy(&bytes).to_string()
}

#[tokio::test]
async fn api_status_does_not_expose_code() {
    let (state, dir) = make_state();
    let app = filehop_temp_lib::server::create_router(state);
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
    let app = filehop_temp_lib::server::create_router(state);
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
    let app = filehop_temp_lib::server::create_router(state.clone());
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
    let app = filehop_temp_lib::server::create_router(state.clone());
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
    let router = filehop_temp_lib::server::create_router(state.clone());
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
    let router = filehop_temp_lib::server::create_router(state.clone());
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
    let app = filehop_temp_lib::server::create_router(state);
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
    let app = filehop_temp_lib::server::create_router(state);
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
    let app = filehop_temp_lib::server::create_router(state);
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
async fn mobile_page_contains_expected_russian_strings_without_mojibake() {
    let (state, _dir) = make_state();
    let app = filehop_temp_lib::server::create_router(state);
    let resp = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    for s in [
        "????????? ?? ??",
        "????????",
        "??????????",
        "????????",
        "??????",
    ] {
        assert!(html.contains(s), "mobile page missing: {s}");
    }
    assert!(!html.contains("????????"));
}

#[tokio::test]
async fn close_guard_state_reflects_unsaved_and_pending_pc() {
    let (state, dir) = make_state();
    let (has, inc, pc) = state.close_guard_state().await;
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
    state.enqueue_incoming(payload).await;
    let _rx = state.register_pc_decision("pc1".to_string()).await;

    let (has, inc, pc) = state.close_guard_state().await;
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
    let outside = dir.join("outside.txt");
    std::fs::write(&outside, b"outside").unwrap();

    state
        .enqueue_incoming(filehop_temp_lib::server::models::FileReceivedPayload {
            id: "m1".to_string(),
            filename: "m.txt".to_string(),
            temp_path: managed.to_string_lossy().to_string(),
            size: 7,
            source: "phone".to_string(),
            sender_ip: None,
        })
        .await;
    state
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

fn enable_clipboard(state: &filehop_temp_lib::server::state::AppState) {
    let mut s = state.settings.blocking_write();
    s.clipboard_sync_enabled = true;
    s.clipboard_warning_ack = true;
}

#[tokio::test]
async fn clipboard_push_rejected_when_disabled() {
    let (state, dir) = make_state();
    let code = state.access_code.read().await.clone();
    let app = filehop_temp_lib::server::create_router(state);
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
    enable_clipboard(&state);
    let app = filehop_temp_lib::server::create_router(state);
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
    enable_clipboard(&state);
    let code = state.access_code.read().await.clone();
    let app = filehop_temp_lib::server::create_router(state);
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
    let app = filehop_temp_lib::server::create_router(state.clone());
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

    enable_clipboard(&state);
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
    let app = filehop_temp_lib::server::create_router(state.clone());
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

    enable_clipboard(&state);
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
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn clipboard_dedup_and_limits_unit() {
    let (state, dir) = make_state();
    enable_clipboard(&state);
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
