pub mod filename;
pub mod firewall;
pub mod handlers;
pub mod models;
pub mod network;
pub mod state;

use crate::server::handlers::*;
use crate::server::state::{AppState, CLIPBOARD_MAX_BODY_BYTES};
use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};

pub fn create_router(state: AppState) -> Router {
    let clipboard_routes = Router::new()
        .route("/clipboard/push", post(handle_clipboard_push))
        .route("/clipboard/pull", get(handle_clipboard_pull))
        .route("/clipboard/pc", post(handle_clipboard_pc))
        .layer(DefaultBodyLimit::max(CLIPBOARD_MAX_BODY_BYTES));

    Router::new()
        .route("/", get(serve_mobile_page))
        .route("/upload", post(handle_upload))
        .route("/upload_pc", post(handle_pc_upload))
        .route("/download", get(handle_download))
        .route("/api/status", get(get_status))
        .merge(clipboard_routes)
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_SIZE))
        .with_state(state)
}
