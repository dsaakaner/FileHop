use crate::server::models::{
    AppSettings, ClipboardItem, DeviceInfo, DownloadTokenStatus, FileReceivedPayload,
    PendingDownload,
};
use rand::Rng;
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tokio::sync::{Mutex, RwLock, oneshot};

pub const DOWNLOAD_TOKEN_TTL_SECS: u64 = 600;
pub const PC_UPLOAD_CONFIRM_TIMEOUT_SECS: u64 = 120;
pub const MAX_PC_UPLOAD_SIZE: u64 = 4 * 1024 * 1024 * 1024;
pub const PC_PRE_CONSENT_STAGE_BYTES: usize = 8 * 1024 * 1024;

pub fn pc_pre_consent_stage_bytes() -> usize {
    std::env::var("FILEHOP_PC_PRE_CONSENT_STAGE_BYTES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(PC_PRE_CONSENT_STAGE_BYTES)
}
pub const CLIPBOARD_MAX_TEXT_BYTES: usize = 64 * 1024;
pub const CLIPBOARD_MAX_BODY_BYTES: usize = 128 * 1024;
pub const CLIPBOARD_MAX_ITEMS: usize = 30;
pub const CLIPBOARD_MAX_TOTAL_BYTES: usize = 512 * 1024;
pub const CLIPBOARD_RATE_LIMIT_MAX: u32 = 20;
pub const CLIPBOARD_RATE_LIMIT_WINDOW_SECS: u64 = 60;
pub const CLIPBOARD_DEDUP_WINDOW_SECS: u64 = 120;

// Incoming queue quotas (managed temp only).
pub const INCOMING_QUEUE_MAX_ITEMS: usize = 32;
pub const INCOMING_QUEUE_MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const INCOMING_ITEM_TTL_SECS: u64 = 30 * 60;

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug)]
pub struct PendingIncomingDecision {
    pub sender: oneshot::Sender<bool>,
}

#[derive(Clone, Debug)]
pub struct IncomingQueueItem {
    pub payload: FileReceivedPayload,
    pub created_at: u64,
}

fn is_virtual_interface(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "virtual",
        "vethernet",
        "vmware",
        "virtualbox",
        "vbox",
        "docker",
        "br-",
        "veth",
        "wg",
        "tailscale",
        "tun",
        "tap",
        "wsl",
        "hyper-v",
        "loopback",
        "utun",
        "zt",
    ]
    .iter()
    .any(|m| n.contains(m))
}

pub fn list_local_ipv4s() -> Vec<String> {
    let mut ips = Vec::new();
    if let Ok(interfaces) = local_ip_address::list_afinet_netifas() {
        for (name, ip) in interfaces {
            if is_virtual_interface(&name) {
                continue;
            }
            if let IpAddr::V4(v4) = ip {
                if v4.is_loopback() || v4.is_link_local() {
                    continue;
                }
                let s = v4.to_string();
                if !ips.contains(&s) {
                    ips.push(s);
                }
            }
        }
    }
    ips
}

pub fn find_local_ip() -> String {
    match local_ip_address::list_afinet_netifas() {
        Ok(interfaces) => {
            let mut fallback_ip = String::new();
            for (name, ip) in interfaces {
                if is_virtual_interface(&name) {
                    continue;
                }
                let ip_str = ip.to_string();
                if ip_str.starts_with("127.") || ip_str.contains(':') {
                    continue;
                }

                if ip_str.starts_with("192.168.") || ip_str.starts_with("10.") {
                    println!("[Network] Active IP: {} ({})", ip_str, name);
                    return ip_str;
                }
                if fallback_ip.is_empty() {
                    fallback_ip = ip_str;
                }
            }
            if !fallback_ip.is_empty() {
                return fallback_ip;
            }
            "127.0.0.1".to_string()
        }
        Err(_) => "127.0.0.1".to_string(),
    }
}

#[derive(Debug)]
pub struct PendingClipboardDecision {
    pub sender: oneshot::Sender<bool>,
    pub text: String,
    pub source: String,
    pub created_at: u64,
    pub size_bytes: usize,
}

#[derive(Clone)]
pub struct AppState {
    pub app_handle: Option<AppHandle>,
    /// Headless test servers still need to exercise the UI-request branches.
    pub ui_events_available: bool,
    pub access_code: Arc<RwLock<String>>,
    pub temp_dir: PathBuf,
    pub devices: Arc<RwLock<Vec<DeviceInfo>>>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub pending_downloads: Arc<RwLock<Vec<PendingDownload>>>,
    pub failed_web_attempts: Arc<RwLock<HashMap<String, (u32, u64)>>>,
    pub server_status: Arc<RwLock<ServerStatus>>,
    pub incoming_queue: Arc<Mutex<VecDeque<IncomingQueueItem>>>,
    pub pc_decisions: Arc<Mutex<HashMap<String, PendingIncomingDecision>>>,
    pub clipboard_history: Arc<Mutex<VecDeque<ClipboardItem>>>,
    pub clipboard_rate: Arc<RwLock<HashMap<String, (u32, u64)>>>,
    pub clipboard_dedup: Arc<RwLock<HashMap<String, u64>>>,
    pub pc_clipboard_decisions: Arc<Mutex<HashMap<String, PendingClipboardDecision>>>,
    pub pc_pre_consent_stage_bytes: Arc<AtomicUsize>,
    pub pc_confirm_timeout_secs: Arc<AtomicU64>,
    pub discarded_incoming_ids: Arc<Mutex<std::collections::HashSet<String>>>,
    pub close_guard_last_ack_ms: Arc<AtomicU64>,
    pub close_guard_generation: Arc<AtomicU64>,
    pub close_guard_cancelled: Arc<AtomicBool>,
    pub close_guard_saving: Arc<AtomicUsize>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct ServerStatus {
    pub http_ok: bool,
    pub http_error: Option<String>,
    pub discovery_sender_ok: bool,
    pub discovery_sender_error: Option<String>,
    pub discovery_receiver_ok: bool,
    pub discovery_receiver_error: Option<String>,
}

impl AppState {
    pub fn new(app_handle: AppHandle) -> Self {
        let code = format!("{:06}", rand::thread_rng().gen_range(1..1000000));
        let mut dir = std::env::temp_dir();
        dir.push("FileHop_temp");
        let _ = std::fs::create_dir_all(&dir);

        let mut state = Self {
            app_handle: Some(app_handle),
            ui_events_available: true,
            access_code: Arc::new(RwLock::new(code)),
            temp_dir: dir,
            devices: Arc::new(RwLock::new(Vec::new())),
            settings: Arc::new(RwLock::new(AppSettings::default())),
            pending_downloads: Arc::new(RwLock::new(Vec::new())),
            failed_web_attempts: Arc::new(RwLock::new(HashMap::new())),
            server_status: Arc::new(RwLock::new(ServerStatus::default())),
            incoming_queue: Arc::new(Mutex::new(VecDeque::new())),
            pc_decisions: Arc::new(Mutex::new(HashMap::new())),
            clipboard_history: Arc::new(Mutex::new(VecDeque::new())),
            clipboard_rate: Arc::new(RwLock::new(HashMap::new())),
            clipboard_dedup: Arc::new(RwLock::new(HashMap::new())),
            pc_clipboard_decisions: Arc::new(Mutex::new(HashMap::new())),
            pc_pre_consent_stage_bytes: Arc::new(AtomicUsize::new(pc_pre_consent_stage_bytes())),
            pc_confirm_timeout_secs: Arc::new(AtomicU64::new(
                std::env::var("FILEHOP_PC_CONFIRM_TIMEOUT_SECS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(PC_UPLOAD_CONFIRM_TIMEOUT_SECS),
            )),
            discarded_incoming_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            close_guard_last_ack_ms: Arc::new(AtomicU64::new(0)),
            close_guard_generation: Arc::new(AtomicU64::new(0)),
            close_guard_cancelled: Arc::new(AtomicBool::new(false)),
            close_guard_saving: Arc::new(AtomicUsize::new(0)),
        };
        state.load_settings_from_disk();
        state.cleanup_temp_orphans_on_startup();
        state
    }

    pub fn new_headless(temp_dir: PathBuf) -> Self {
        let code = format!("{:06}", rand::thread_rng().gen_range(1..1000000));
        let _ = std::fs::create_dir_all(&temp_dir);
        Self {
            app_handle: None,
            ui_events_available: true,
            access_code: Arc::new(RwLock::new(code)),
            temp_dir,
            devices: Arc::new(RwLock::new(Vec::new())),
            settings: Arc::new(RwLock::new(AppSettings::default())),
            pending_downloads: Arc::new(RwLock::new(Vec::new())),
            failed_web_attempts: Arc::new(RwLock::new(HashMap::new())),
            server_status: Arc::new(RwLock::new(ServerStatus::default())),
            incoming_queue: Arc::new(Mutex::new(VecDeque::new())),
            pc_decisions: Arc::new(Mutex::new(HashMap::new())),
            clipboard_history: Arc::new(Mutex::new(VecDeque::new())),
            clipboard_rate: Arc::new(RwLock::new(HashMap::new())),
            clipboard_dedup: Arc::new(RwLock::new(HashMap::new())),
            pc_clipboard_decisions: Arc::new(Mutex::new(HashMap::new())),
            pc_pre_consent_stage_bytes: Arc::new(AtomicUsize::new(pc_pre_consent_stage_bytes())),
            pc_confirm_timeout_secs: Arc::new(AtomicU64::new(
                std::env::var("FILEHOP_PC_CONFIRM_TIMEOUT_SECS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(PC_UPLOAD_CONFIRM_TIMEOUT_SECS),
            )),
            discarded_incoming_ids: Arc::new(Mutex::new(std::collections::HashSet::new())),
            close_guard_last_ack_ms: Arc::new(AtomicU64::new(0)),
            close_guard_generation: Arc::new(AtomicU64::new(0)),
            close_guard_cancelled: Arc::new(AtomicBool::new(false)),
            close_guard_saving: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn settings_path(&self) -> Option<PathBuf> {
        self.app_handle
            .as_ref()
            .and_then(|h| h.path().app_config_dir().ok())
            .map(|d| d.join("settings.json"))
    }

    fn load_settings_from_disk(&mut self) {
        let Some(path) = self.settings_path() else {
            return;
        };
        if let Ok(bytes) = std::fs::read(&path)
            && let Ok(parsed) = serde_json::from_slice::<AppSettings>(&bytes)
        {
            let settings = AppSettings {
                theme: match parsed.theme.as_str() {
                    "light" | "dark" | "system" => parsed.theme,
                    _ => "system".to_string(),
                },
                manual_ip: parsed.manual_ip.trim().to_string(),
                clipboard_sync_enabled: parsed.clipboard_sync_enabled,
                clipboard_warning_ack: parsed.clipboard_warning_ack,
            };
            if let Ok(mut s) = self.settings.try_write() {
                *s = settings;
            } else {
                // best effort in ctor
                let rt = tokio::runtime::Handle::try_current();
                if let Ok(h) = rt {
                    let settings_lock = self.settings.clone();
                    let settings_clone = settings;
                    h.spawn(async move {
                        *settings_lock.write().await = settings_clone;
                    });
                }
            }
        }
    }

    pub async fn save_settings_to_disk(&self) -> Result<(), String> {
        let Some(path) = self.settings_path() else {
            return Err("Не удалось определить каталог настроек".to_string());
        };
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| format!("Не удалось создать каталог настроек: {}", e))?;
        }
        let settings = self.settings.read().await.clone();
        let json = serde_json::to_vec_pretty(&settings)
            .map_err(|e| format!("Не удалось сериализовать настройки: {}", e))?;
        let tmp = path.with_extension("json.tmp");
        tokio::fs::write(&tmp, json)
            .await
            .map_err(|e| format!("Не удалось записать настройки: {}", e))?;
        tokio::fs::rename(&tmp, &path)
            .await
            .map_err(|e| format!("Не удалось сохранить настройки: {}", e))?;
        Ok(())
    }

    pub fn cleanup_temp_orphans_on_startup(&self) {
        let dir = self.temp_dir.clone();
        let _ = std::fs::create_dir_all(&dir);
        let now = now_secs();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let is_managed = name.starts_with("up_")
                    || name.starts_with("pc_")
                    || name.starts_with("dl_")
                    || name.starts_with("pcstage_");
                if !is_managed {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(now);
                if now.saturating_sub(modified) > 300 {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }

    pub fn is_path_in_temp_dir(&self, path: &Path) -> bool {
        let Ok(temp_canon) = self.temp_dir.canonicalize() else {
            return false;
        };
        let Ok(path_canon) = path.canonicalize() else {
            return false;
        };
        path_canon.starts_with(temp_canon)
    }

    pub fn get_temp_dir(&self) -> PathBuf {
        self.temp_dir.clone()
    }

    pub async fn get_active_ip(&self) -> String {
        let settings = self.settings.read().await;
        if !settings.manual_ip.is_empty() {
            settings.manual_ip.clone()
        } else {
            find_local_ip()
        }
    }

    pub async fn add_pending_download(
        &self,
        token: String,
        filename: String,
        source_path: String,
        size: u64,
        managed: bool,
    ) {
        let now = now_secs();
        let mut downloads = self.pending_downloads.write().await;
        downloads.push(PendingDownload {
            token,
            filename,
            source_path,
            size,
            created_at: now,
            managed,
            downloaded_at: None,
        });
        drop(downloads);
        self.cleanup_expired_downloads().await;
    }

    pub async fn revoke_pending_download(&self, token: &str) -> bool {
        let mut downloads = self.pending_downloads.write().await;
        let index = downloads.iter().position(|d| d.token == token);
        let Some(index) = index else {
            return false;
        };
        let item = downloads.remove(index);
        drop(downloads);
        if item.managed {
            let _ = tokio::fs::remove_file(&item.source_path).await;
        }
        true
    }

    pub async fn mark_download_started(&self, token: &str) -> bool {
        let now = now_secs();
        let mut downloads = self.pending_downloads.write().await;
        if let Some(item) = downloads.iter_mut().find(|d| d.token == token) {
            item.downloaded_at.get_or_insert(now);
            true
        } else {
            false
        }
    }

    pub async fn list_pending_downloads(&self) -> Vec<DownloadTokenStatus> {
        self.cleanup_expired_downloads().await;
        let downloads = self.pending_downloads.read().await;
        downloads
            .iter()
            .map(|item| DownloadTokenStatus {
                token: item.token.clone(),
                filename: item.filename.clone(),
                size: item.size,
                created_at: item.created_at,
                downloaded: item.downloaded_at.is_some(),
            })
            .collect()
    }

    pub async fn get_pending_download(&self, token: &str) -> Option<PendingDownload> {
        let now = now_secs();
        let mut downloads = self.pending_downloads.write().await;
        let found = downloads.iter().find(|d| d.token == token).cloned();
        if let Some(ref item) = found
            && now.saturating_sub(item.created_at) >= DOWNLOAD_TOKEN_TTL_SECS
        {
            downloads.retain(|d| d.token != token);
            let managed = item.managed;
            let path = item.source_path.clone();
            drop(downloads);
            if managed {
                let _ = tokio::fs::remove_file(&path).await;
            }
            return None;
        }
        found
    }

    pub async fn cleanup_expired_downloads(&self) {
        let now = now_secs();
        let mut downloads = self.pending_downloads.write().await;
        let mut expired = Vec::new();
        downloads.retain(|d| {
            if now.saturating_sub(d.created_at) >= DOWNLOAD_TOKEN_TTL_SECS {
                expired.push(d.clone());
                false
            } else {
                true
            }
        });
        drop(downloads);
        for item in expired {
            if item.managed {
                let _ = tokio::fs::remove_file(&item.source_path).await;
            }
        }
    }

    pub async fn cleanup_rate_limits(&self) {
        let now = now_secs();
        let mut attempts = self.failed_web_attempts.write().await;
        attempts.retain(|_, (_, ts)| now.saturating_sub(*ts) < 300);
    }

    pub async fn check_rate_limit(&self, ip: &str) -> bool {
        let now = now_secs();
        let mut attempts = self.failed_web_attempts.write().await;
        attempts.retain(|_, (_, ts)| now.saturating_sub(*ts) < 300);
        let entry = attempts.entry(ip.to_string()).or_insert((0, now));
        if now.saturating_sub(entry.1) >= 60 {
            entry.0 = 0;
            entry.1 = now;
        }
        entry.0 += 1;
        entry.0 <= 5
    }

    pub async fn rotate_access_code(&self) -> String {
        let code = format!("{:06}", rand::thread_rng().gen_range(1..1000000));
        *self.access_code.write().await = code.clone();
        code
    }

    fn is_managed_temp_name(name: &str) -> bool {
        name.starts_with("up_")
            || name.starts_with("pc_")
            || name.starts_with("dl_")
            || name.starts_with("pcstage_")
    }

    pub async fn managed_temp_bytes(&self) -> Result<u64, String> {
        let dir = self.temp_dir.clone();
        let mut total = 0u64;
        let mut rd = tokio::fs::read_dir(&dir)
            .await
            .map_err(|e| format!("Не удалось прочитать temp-каталог: {}", e))?;
        while let Some(entry) = rd
            .next_entry()
            .await
            .map_err(|e| format!("Не удалось прочитать temp-каталог: {}", e))?
        {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !Self::is_managed_temp_name(name) {
                continue;
            }
            let meta = match entry.metadata().await {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
        Ok(total)
    }

    pub async fn cleanup_expired_incoming(&self) -> usize {
        let now = now_secs();
        let expired: Vec<IncomingQueueItem> = {
            let mut q = self.incoming_queue.lock().await;
            let mut kept = VecDeque::with_capacity(q.len());
            let mut expired = Vec::new();
            while let Some(item) = q.pop_front() {
                if now.saturating_sub(item.created_at) >= INCOMING_ITEM_TTL_SECS {
                    expired.push(item);
                } else {
                    kept.push_back(item);
                }
            }
            *q = kept;
            expired
        };
        let count = expired.len();
        for item in expired {
            let temp = PathBuf::from(&item.payload.temp_path);
            if self.is_path_in_temp_dir(&temp) {
                let _ = tokio::fs::remove_file(&temp).await;
            }
        }
        count
    }

    pub async fn reserve_incoming_item(&self, incoming_size: u64) -> Result<(), String> {
        self.cleanup_expired_incoming().await;
        let (count, queued_bytes) = {
            let q = self.incoming_queue.lock().await;
            let bytes = q.iter().map(|i| i.payload.size as u64).sum::<u64>();
            (q.len(), bytes)
        };
        if count >= INCOMING_QUEUE_MAX_ITEMS {
            return Err(format!(
                "Очередь входящих переполнена (максимум {} файлов). Сохраните или отклоните существующие файлы.",
                INCOMING_QUEUE_MAX_ITEMS
            ));
        }
        let managed = self.managed_temp_bytes().await?;
        let projected = managed.saturating_add(incoming_size);
        let queued_projected = queued_bytes.saturating_add(incoming_size);
        if queued_projected > INCOMING_QUEUE_MAX_TOTAL_BYTES
            || projected > INCOMING_QUEUE_MAX_TOTAL_BYTES
        {
            return Err(format!(
                "Недостаточно места во временной очереди FileHop (лимит {} МБ). Сохраните или отклоните существующие файлы.",
                INCOMING_QUEUE_MAX_TOTAL_BYTES / 1024 / 1024
            ));
        }
        Ok(())
    }

    pub async fn enqueue_incoming(&self, payload: FileReceivedPayload) -> Result<(), String> {
        self.reserve_incoming_item(payload.size as u64).await?;
        let mut q = self.incoming_queue.lock().await;
        if q.len() >= INCOMING_QUEUE_MAX_ITEMS {
            return Err(format!(
                "Очередь входящих переполнена (максимум {} файлов). Сохраните или отклоните существующие файлы.",
                INCOMING_QUEUE_MAX_ITEMS
            ));
        }
        q.push_back(IncomingQueueItem {
            payload,
            created_at: now_secs(),
        });
        Ok(())
    }

    pub async fn pop_incoming(&self) -> Option<FileReceivedPayload> {
        let mut q = self.incoming_queue.lock().await;
        q.pop_front().map(|i| i.payload)
    }

    pub async fn remove_incoming_by_id(&self, id: &str) -> Option<FileReceivedPayload> {
        let mut q = self.incoming_queue.lock().await;
        if let Some(pos) = q.iter().position(|i| i.payload.id == id) {
            return Some(q.remove(pos).unwrap().payload);
        }
        None
    }

    pub async fn register_pc_decision(&self, id: String) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        let mut map = self.pc_decisions.lock().await;
        map.insert(id, PendingIncomingDecision { sender: tx });
        rx
    }

    pub async fn resolve_pc_decision(&self, id: &str, accepted: bool) -> bool {
        let mut map = self.pc_decisions.lock().await;
        if let Some(pending) = map.remove(id) {
            let _ = pending.sender.send(accepted);
            return true;
        }
        false
    }

    pub async fn has_unsaved_incoming(&self) -> bool {
        let q = self.incoming_queue.lock().await;
        !q.is_empty()
    }

    pub async fn has_pending_pc_decisions(&self) -> bool {
        let map = self.pc_decisions.lock().await;
        !map.is_empty()
    }

    pub async fn close_guard_state(&self) -> (bool, usize, usize, usize) {
        let incoming = self.incoming_queue.lock().await.len();
        let pending_pc = self.pc_decisions.lock().await.len();
        let pending_pc_clipboard = self.pc_clipboard_decisions.lock().await.len();
        (
            incoming > 0 || pending_pc > 0 || pending_pc_clipboard > 0,
            incoming,
            pending_pc,
            pending_pc_clipboard,
        )
    }

    /// Starts a new close-guard cycle and returns its generation. Any older
    /// fallback loop becomes stale and must stop without touching files.
    pub fn close_guard_begin_request(&self) -> u64 {
        let generation = self
            .close_guard_generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        self.close_guard_cancelled
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.close_guard_last_ack_ms
            .store(now_ms(), std::sync::atomic::Ordering::SeqCst);
        generation
    }

    pub fn close_guard_ack(&self) {
        self.close_guard_last_ack_ms
            .store(now_ms(), std::sync::atomic::Ordering::SeqCst);
    }

    /// Explicit cancel must permanently disable the current fallback loop.
    pub fn close_guard_cancel(&self) {
        self.close_guard_cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.close_guard_generation
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn close_guard_begin_save(&self) {
        self.close_guard_saving
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.close_guard_ack();
    }

    pub fn close_guard_end_save(&self) {
        let _ = self.close_guard_saving.try_update(
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
            |value| value.checked_sub(1),
        );
    }

    pub fn close_guard_is_saving(&self) -> bool {
        self.close_guard_saving
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
    }

    pub fn close_guard_is_active(&self, generation: u64) -> bool {
        self.close_guard_generation
            .load(std::sync::atomic::Ordering::SeqCst)
            == generation
            && !self
                .close_guard_cancelled
                .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A stale generation or an explicit cancel never triggers the fallback.
    /// While a save is running the timeout is suspended and the last ack is
    /// refreshed, so an open native save dialog cannot close the app.
    pub fn close_guard_fallback_due(
        &self,
        generation: u64,
        now_ms: u64,
        timeout_secs: u64,
        has_unsaved: bool,
    ) -> bool {
        if !has_unsaved || !self.close_guard_is_active(generation) {
            return false;
        }
        if self.close_guard_is_saving() {
            self.close_guard_last_ack_ms
                .store(now_ms, std::sync::atomic::Ordering::SeqCst);
            return false;
        }
        let last_ack_ms = self
            .close_guard_last_ack_ms
            .load(std::sync::atomic::Ordering::SeqCst);
        now_ms.saturating_sub(last_ack_ms) >= timeout_secs.saturating_mul(1000)
    }

    pub async fn mark_incoming_discarded(&self, id: &str) {
        let mut set = self.discarded_incoming_ids.lock().await;
        set.insert(id.to_string());
    }

    pub async fn take_discarded_incoming(&self, id: &str) -> bool {
        let mut set = self.discarded_incoming_ids.lock().await;
        set.remove(id)
    }

    pub async fn discard_all_unsaved_incoming(&self) -> usize {
        let items: Vec<IncomingQueueItem> = {
            let mut q = self.incoming_queue.lock().await;
            q.drain(..).collect()
        };
        let mut removed = 0usize;
        for item in items {
            let temp = PathBuf::from(&item.payload.temp_path);
            if self.is_path_in_temp_dir(&temp) {
                let _ = tokio::fs::remove_file(&temp).await;
            }
            removed += 1;
        }
        removed
    }

    pub async fn reject_all_pending_pc_decisions(&self) -> usize {
        let pending: Vec<(String, PendingIncomingDecision)> = {
            let mut map = self.pc_decisions.lock().await;
            map.drain().collect()
        };
        let count = pending.len();
        for (_id, decision) in pending {
            let _ = decision.sender.send(false);
        }
        count
    }

    pub async fn clipboard_enabled(&self) -> bool {
        self.settings.read().await.clipboard_sync_enabled
    }

    pub async fn clipboard_check_rate(&self, key: &str) -> bool {
        let now = now_secs();
        let mut map = self.clipboard_rate.write().await;
        map.retain(|_, (_, ts)| now.saturating_sub(*ts) < CLIPBOARD_RATE_LIMIT_WINDOW_SECS);
        let entry = map.entry(key.to_string()).or_insert((0, now));
        if now.saturating_sub(entry.1) >= CLIPBOARD_RATE_LIMIT_WINDOW_SECS {
            entry.0 = 0;
            entry.1 = now;
        }
        entry.0 += 1;
        entry.0 <= CLIPBOARD_RATE_LIMIT_MAX
    }

    fn clipboard_hash(text: &str) -> String {
        // simple stable hash for dedup; not crypto, metadata only
        let mut h: u64 = 1469598103934665603;
        for b in text.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(1099511628211);
        }
        format!("{:016x}", h)
    }

    pub async fn clipboard_add_text(
        &self,
        text: String,
        source: String,
    ) -> Result<ClipboardItem, String> {
        let size_bytes = text.len();
        if size_bytes == 0 {
            return Err("Пустой текст".to_string());
        }
        if size_bytes > CLIPBOARD_MAX_TEXT_BYTES {
            return Err(format!(
                "Текст превышает лимит {} байт",
                CLIPBOARD_MAX_TEXT_BYTES
            ));
        }
        let now = now_secs();
        let hash = Self::clipboard_hash(&text);
        {
            let mut dedup = self.clipboard_dedup.write().await;
            dedup.retain(|_, ts| now.saturating_sub(*ts) < CLIPBOARD_DEDUP_WINDOW_SECS);
            if dedup.get(&hash).is_some() {
                return Err("duplicate".to_string());
            }
            dedup.insert(hash, now);
        }
        let item = ClipboardItem {
            id: format!("{:016x}", rand::random::<u64>()),
            text,
            source,
            created_at: now,
            size_bytes,
        };
        let mut hist = self.clipboard_history.lock().await;
        hist.push_front(item.clone());
        while hist.len() > CLIPBOARD_MAX_ITEMS {
            hist.pop_back();
        }
        let mut total: usize = hist.iter().map(|i| i.size_bytes).sum();
        while total > CLIPBOARD_MAX_TOTAL_BYTES && hist.len() > 1 {
            if let Some(removed) = hist.pop_back() {
                total = total.saturating_sub(removed.size_bytes);
            } else {
                break;
            }
        }
        Ok(item)
    }

    pub async fn clipboard_list(&self) -> Vec<ClipboardItem> {
        let hist = self.clipboard_history.lock().await;
        hist.iter().cloned().collect()
    }

    pub async fn clipboard_clear(&self) {
        let mut hist = self.clipboard_history.lock().await;
        hist.clear();
        let mut dedup = self.clipboard_dedup.write().await;
        dedup.clear();
    }

    pub async fn clipboard_visible_for_pull(&self) -> Vec<ClipboardItem> {
        // Items available to remote pull; cleared by clipboard_clear.
        self.clipboard_list().await
    }

    pub async fn register_pc_clipboard_decision(
        &self,
        id: String,
        text: String,
        source: String,
        size_bytes: usize,
    ) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        let mut map = self.pc_clipboard_decisions.lock().await;
        map.insert(
            id,
            PendingClipboardDecision {
                sender: tx,
                text,
                source,
                created_at: now_secs(),
                size_bytes,
            },
        );
        rx
    }

    pub async fn resolve_pc_clipboard_decision(&self, id: &str, accepted: bool) -> bool {
        let pending = {
            let mut map = self.pc_clipboard_decisions.lock().await;
            map.remove(id)
        };
        if let Some(p) = pending {
            if accepted {
                let _ = self.clipboard_add_text(p.text, p.source).await;
            }
            let _ = p.sender.send(accepted);
            return true;
        }
        false
    }

    pub async fn reject_all_pending_pc_clipboard_decisions(&self) -> usize {
        let pending: Vec<(String, PendingClipboardDecision)> = {
            let mut map = self.pc_clipboard_decisions.lock().await;
            map.drain().collect()
        };
        let count = pending.len();
        for (_, p) in pending {
            let _ = p.sender.send(false);
        }
        count
    }
}
