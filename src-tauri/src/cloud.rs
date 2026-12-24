use funddesk_core::model::Board;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

use crate::service;
use crate::service::{AppState, BoardView};

const CLOUD_BASE: &str = "https://fund.52310.cn";
const SESSION_FILE: &str = "cloud-session.json";
const AUTO_SYNC_STATE_FILE: &str = "cloud-auto-sync.json";
const SYNC_FORMAT: &str = "funddesk-sync-v1";
const MAX_HOLDINGS: usize = 20;
const AUTO_SYNC_BACKUP_DIR: &str = "auto-sync-backups";
const AUTO_SYNC_BACKUP_KEEP: usize = 5;
const USER_FILES: [&str; 3] = [
    "futures-watchlist.json",
    "futures-order.json",
    "futures-hidden.json",
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudError {
    message: String,
    status: u16,
    code: String,
    captcha_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fund_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_after: Option<u64>,
}

impl CloudError {
    fn new(message: impl Into<String>, status: u16, code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status,
            code: code.into(),
            captcha_required: false,
            fund_code: None,
            reason: None,
            retry_after: None,
        }
    }

    fn network(error: reqwest::Error) -> Self {
        Self::new(
            format!("无法连接云端服务，请检查网络后重试：{error}"),
            0,
            "network",
        )
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSession {
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    user_id: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutoSyncState {
    #[serde(default)]
    user_id: Option<u64>,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    board_version: u64,
    #[serde(default)]
    sip_revision: u64,
    #[serde(default)]
    local_hash: Option<String>,
    #[serde(default)]
    synced_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoSyncConflictView {
    code: String,
    message: String,
    local_only: Vec<String>,
    cloud_only: Vec<String>,
    changed: Vec<String>,
    cloud_version: u64,
    sip_revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    fund_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudAutoSyncView {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    synced_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    board_version: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sip_revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<AutoSyncConflictView>,
    updated: bool,
}

impl CloudAutoSyncView {
    fn simple(
        status: &'static str,
        message: Option<String>,
        state: Option<&AutoSyncState>,
        updated: bool,
    ) -> Self {
        Self {
            status,
            message,
            user_id: state.and_then(|value| value.user_id),
            synced_at: state.and_then(|value| value.synced_at.clone()),
            board_version: state.map(|value| value.board_version),
            sip_revision: state.map(|value| value.sip_revision),
            conflict: None,
            updated,
        }
    }

    fn conflict(
        conflict: AutoSyncConflictView,
        user_id: Option<u64>,
        synced_at: Option<String>,
    ) -> Self {
        Self {
            status: "conflict",
            message: Some(conflict.message.clone()),
            user_id,
            synced_at,
            board_version: Some(conflict.cloud_version),
            sip_revision: Some(conflict.sip_revision),
            conflict: Some(conflict),
            updated: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncView {
    #[serde(default)]
    version: u64,
    #[serde(default)]
    synced_at: Option<String>,
    #[serde(default)]
    dirty: bool,
    #[serde(default)]
    funds: u64,
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    snapshot_count: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudAccountView {
    user_id: u64,
    phone_masked: String,
    status: u32,
    sync: CloudSyncView,
    must_change_password: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudCaptchaView {
    ticket: String,
    image: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRestoreView {
    board: BoardView,
    sync: CloudSyncView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSessionStateView {
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<CloudAccountView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudWorkspaceView {
    board: Option<BoardView>,
    sync: CloudSyncView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudAuthConfigView {
    registration_mode: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSipCapabilityView {
    build_enabled: bool,
    entry_enabled: bool,
    existing_access: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloudUser {
    id: u64,
    phone_masked: String,
    #[serde(default = "default_user_status")]
    status: u32,
}

fn default_user_status() -> u32 {
    1
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthPayload {
    user: CloudUser,
    sync: CloudSyncView,
    #[serde(default)]
    must_change_password: bool,
}

#[derive(Deserialize)]
struct CaptchaPayload {
    ticket: String,
    image: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthConfigPayload {
    registration_mode: String,
}

#[derive(Deserialize)]
struct SyncPayload {
    sync: CloudSyncView,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloudBoardPayload {
    format: String,
    version: u64,
    sip_revision: u64,
    etag: String,
    user_id: u64,
    board: Board,
    #[serde(default)]
    files: HashMap<String, String>,
    sync: CloudSyncView,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadPayload {
    sync: CloudSyncView,
    #[serde(default)]
    board: Option<Board>,
    #[serde(default)]
    files: HashMap<String, String>,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    sip_revision: Option<u64>,
}

enum CloudBoardFetch {
    NotModified {
        etag: String,
        version: u64,
        sip_revision: u64,
        user_id: Option<u64>,
    },
    Payload(CloudBoardPayload),
    NotSynced(CloudSyncView),
}

#[derive(Serialize, Deserialize)]
struct SyncEnvelope {
    format: String,
    board: Board,
    #[serde(default)]
    files: HashMap<String, String>,
}

fn base_url() -> String {
    std::env::var("FUNDDESK_CLOUD_BASE")
        .unwrap_or_else(|_| CLOUD_BASE.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn session_path(app: &AppHandle) -> Result<PathBuf, CloudError> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join(SESSION_FILE))
        .map_err(|error| CloudError::new(format!("无法定位云端会话目录：{error}"), 0, "config"))
}

fn load_session(app: &AppHandle) -> Result<StoredSession, CloudError> {
    let path = session_path(app)?;
    let mut stored = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<StoredSession>(&bytes).ok())
        .unwrap_or_default();
    if stored.device_id.len() < 8 {
        stored.device_id = uuid::Uuid::new_v4().simple().to_string();
        save_session(app, &stored)?;
    }
    Ok(stored)
}

fn save_session(app: &AppHandle, session: &StoredSession) -> Result<(), CloudError> {
    let path = session_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| CloudError::new(format!("创建云端会话目录失败：{error}"), 0, "io"))?;
    }
    let bytes = serde_json::to_vec_pretty(session)
        .map_err(|error| CloudError::new(format!("保存云端会话失败：{error}"), 0, "io"))?;
    std::fs::write(&path, bytes)
        .map_err(|error| CloudError::new(format!("保存云端会话失败：{error}"), 0, "io"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn clear_token(app: &AppHandle) -> Result<(), CloudError> {
    let mut session = load_session(app)?;
    session.token = None;
    session.user_id = None;
    save_session(app, &session)?;
    clear_auto_sync_state(app)
}

fn auto_sync_state_path(app: &AppHandle) -> Result<PathBuf, CloudError> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join(AUTO_SYNC_STATE_FILE))
        .map_err(|error| CloudError::new(format!("无法定位云端同步状态目录：{error}"), 0, "config"))
}

fn load_auto_sync_state(app: &AppHandle) -> Result<AutoSyncState, CloudError> {
    let path = auto_sync_state_path(app)?;
    Ok(std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AutoSyncState>(&bytes).ok())
        .unwrap_or_default())
}

fn save_auto_sync_state(app: &AppHandle, state: &AutoSyncState) -> Result<(), CloudError> {
    let path = auto_sync_state_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CloudError::new(format!("创建云端同步状态目录失败：{error}"), 0, "io")
        })?;
    }
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|error| CloudError::new(format!("保存云端同步状态失败：{error}"), 0, "io"))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, bytes)
        .map_err(|error| CloudError::new(format!("保存云端同步状态失败：{error}"), 0, "io"))?;
    std::fs::rename(&temp, &path)
        .map_err(|error| CloudError::new(format!("保存云端同步状态失败：{error}"), 0, "io"))
}

fn clear_auto_sync_state(app: &AppHandle) -> Result<(), CloudError> {
    let path = auto_sync_state_path(app)?;
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|error| CloudError::new(format!("清理云端同步状态失败：{error}"), 0, "io"))?;
    }
    Ok(())
}

fn remember_session_user(
    app: &AppHandle,
    session: &StoredSession,
    user_id: u64,
) -> Result<StoredSession, CloudError> {
    if session.user_id == Some(user_id) {
        return load_session(app);
    }
    let mut stored = load_session(app)?;
    stored.user_id = Some(user_id);
    save_session(app, &stored)?;
    Ok(stored)
}

fn now_sync_time() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn emit_auto_sync_view(app: &AppHandle, view: &CloudAutoSyncView) {
    let _ = app.emit("cloud://auto-sync", view);
}

fn app_version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

fn os_name() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

fn request(
    app: &AppHandle,
    session: &StoredSession,
    method: reqwest::Method,
    path: &str,
    auth: bool,
) -> Result<reqwest::RequestBuilder, CloudError> {
    let version = app_version(app);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .user_agent(format!("FundDesk-Desktop/{version} ({})", os_name()))
        .build()
        .map_err(CloudError::network)?;
    let base = base_url();
    let mut request = client
        .request(method, format!("{base}{path}"))
        .header("Accept", "application/json")
        .header(reqwest::header::ORIGIN, base)
        .header("X-Requested-With", "FundDesk")
        .header("X-Device-Id", &session.device_id)
        .header("X-Device-Model", "PC")
        .header("X-OS-Name", os_name())
        .header("X-App-Version", version);
    if auth {
        let token = session
            .token
            .as_deref()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| CloudError::new("请先登录云端账号。", 401, "unauthorized"))?;
        request = request
            .bearer_auth(token)
            .header(reqwest::header::COOKIE, format!("fd_session={token}"));
    }
    Ok(request)
}

fn api_error(status: u16, text: &str) -> CloudError {
    let value = serde_json::from_str::<Value>(text).ok();
    let message = value
        .as_ref()
        .and_then(|value| value.get("message"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or(text)
        .to_string();
    let code = value
        .as_ref()
        .and_then(|value| value.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let captcha_required = value
        .as_ref()
        .and_then(|value| value.get("captchaRequired"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let fund_code = value
        .as_ref()
        .and_then(|value| value.get("fundCode"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let reason = value
        .as_ref()
        .and_then(|value| value.get("reason"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let retry_after = value
        .as_ref()
        .and_then(|value| value.get("retryAfter"))
        .and_then(Value::as_u64);
    if captcha_required {
        CloudError {
            message,
            status,
            code: if code.is_empty() {
                "captcha_required".to_string()
            } else {
                code
            },
            captcha_required: true,
            fund_code,
            reason,
            retry_after,
        }
    } else {
        let mut error = CloudError::new(message, status, code);
        error.fund_code = fund_code;
        error.reason = reason;
        error.retry_after = retry_after;
        error
    }
}

async fn response_json<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, CloudError> {
    let status = response.status();
    let text = response.text().await.map_err(CloudError::network)?;
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("云端返回格式无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })
}

fn session_token(response: &reqwest::Response) -> Option<String> {
    for value in response.headers().get_all(reqwest::header::SET_COOKIE) {
        let Ok(value) = value.to_str() else {
            continue;
        };
        for part in value.split(';') {
            if let Some(token) = part.trim().strip_prefix("fd_session=") {
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

fn clean_board_holdings(board: &mut Board) {
    for holding in &mut board.holdings {
        holding.clean_decimal_noise();
    }
}

fn local_sync_envelope(state: &AppState) -> Result<SyncEnvelope, CloudError> {
    let mut board = {
        let board = state
            .board
            .lock()
            .map_err(|_| CloudError::new("看板锁定失败。", 0, "board_lock"))?
            .clone();
        funddesk_core::sync::sync_payload(&board)
    };
    clean_board_holdings(&mut board);
    let mut files = HashMap::new();
    for name in USER_FILES {
        if let Ok(content) = std::fs::read_to_string(state.storage.directory().join(name)) {
            if !content.trim().is_empty() {
                files.insert(name.to_string(), content);
            }
        }
    }
    Ok(SyncEnvelope {
        format: SYNC_FORMAT.to_string(),
        board,
        files,
    })
}

fn write_sync_files(directory: &Path, files: &HashMap<String, String>) -> Result<(), CloudError> {
    for name in USER_FILES {
        let path = directory.join(name);
        let Some(content) = files.get(name).filter(|content| !content.trim().is_empty()) else {
            if path.exists() {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        };
        let temp = path.with_extension("json.cloud.tmp");
        std::fs::write(&temp, content)
            .map_err(|error| CloudError::new(format!("写入 {name} 失败：{error}"), 0, "io"))?;
        std::fs::rename(&temp, &path)
            .map_err(|error| CloudError::new(format!("替换 {name} 失败：{error}"), 0, "io"))?;
    }
    Ok(())
}

fn sync_content_hash(board: &Board, files: &HashMap<String, String>) -> String {
    let mut hasher = DefaultHasher::new();
    let text = serde_json::to_string(board).unwrap_or_default();
    text.hash(&mut hasher);
    for name in USER_FILES {
        name.hash(&mut hasher);
        let content = files
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty());
        content.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

fn envelope_hash(envelope: &SyncEnvelope) -> String {
    sync_content_hash(&envelope.board, &envelope.files)
}

fn validate_cloud_payload(format: &str, board: &Board) -> Result<(), CloudError> {
    if format != SYNC_FORMAT {
        return Err(CloudError::new("云端配置格式不受支持。", 0, "invalid_sync"));
    }
    if board.holdings.len() > MAX_HOLDINGS {
        return Err(CloudError::new(
            format!(
                "云端有 {} 只基金，超过每账号 {} 只上限。",
                board.holdings.len(),
                MAX_HOLDINGS
            ),
            0,
            "too_many_holdings",
        ));
    }
    if !funddesk_core::backup::valid_holdings(&board.holdings) {
        return Err(CloudError::new("云端持仓数据无效。", 0, "invalid_sync"));
    }
    Ok(())
}

/// 云端数据覆盖本机之前，把本机当前看板存成一份可直接"恢复备份"的完整备份。
///
/// 只在本机确实有内容会被替换（持仓被改/被删，或期货自选等文件不同）时才写，
/// 最多保留最近 5 份；任何失败都不阻断同步，避免引入新的失败路径。
fn backup_local_before_overwrite(
    app: &AppHandle,
    state: &AppState,
    incoming: &Board,
    incoming_files: &HashMap<String, String>,
) {
    let Ok(local) = state.board.lock().map(|board| board.clone()) else {
        return;
    };
    let (local_only, _, changed) = holding_diff(&local, incoming);
    let files_differ = USER_FILES.iter().any(|name| {
        let current =
            std::fs::read_to_string(state.storage.directory().join(name)).unwrap_or_default();
        let next = incoming_files.get(*name).map(String::as_str).unwrap_or("");
        current.trim() != next.trim()
    });
    if local_only.is_empty() && changed.is_empty() && !files_differ {
        return;
    }
    let Ok(bytes) = funddesk_core::backup::BoardBackup::export(&local) else {
        return;
    };
    let Ok(directory) = app.path().app_config_dir() else {
        return;
    };
    let directory = directory.join(AUTO_SYNC_BACKUP_DIR);
    if std::fs::create_dir_all(&directory).is_err() {
        return;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f");
    let path = directory.join(format!("基金看板-自动备份-{stamp}.json"));
    if std::fs::write(&path, bytes).is_err() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&directory) else {
        return;
    };
    let mut backups: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
        .collect();
    backups.sort();
    while backups.len() > AUTO_SYNC_BACKUP_KEEP {
        let oldest = backups.remove(0);
        let _ = std::fs::remove_file(oldest);
    }
}

fn apply_cloud_sync_to_local(
    app: &AppHandle,
    payload: &Board,
    files: &HashMap<String, String>,
) -> Result<BoardView, CloudError> {
    let mut payload = payload.clone();
    clean_board_holdings(&mut payload);
    let payload = &payload;
    let state = app.state::<AppState>();
    backup_local_before_overwrite(app, &state, payload, files);
    if !service::try_begin_refresh(&state, false) {
        return Err(CloudError::new(
            "基金数据正在刷新，请稍后重试。",
            0,
            "refresh_busy",
        ));
    }
    let result = (|| {
        let mut current = state
            .board
            .lock()
            .map_err(|_| CloudError::new("看板锁定失败。", 0, "board_lock"))?;
        let restored = funddesk_core::sync::merge_sync_payload(&current, payload);
        state
            .storage
            .save(&restored)
            .map_err(|error| CloudError::new(error.to_string(), 0, "restore"))?;
        *current = restored;
        write_sync_files(state.storage.directory(), files)?;
        Ok::<(), CloudError>(())
    })();
    service::finish_refresh(&state, false);
    result?;

    let view = service::bootstrap(&state).board;
    let _ = app.emit("board://updated", &view);
    crate::update_tray(app);
    Ok(view)
}

fn holding_diff(local: &Board, cloud: &Board) -> (Vec<String>, Vec<String>, Vec<String>) {
    let local_map = local
        .holdings
        .iter()
        .map(|holding| (holding.id().to_string(), holding))
        .collect::<HashMap<_, _>>();
    let cloud_map = cloud
        .holdings
        .iter()
        .map(|holding| (holding.id().to_string(), holding))
        .collect::<HashMap<_, _>>();
    let mut local_only = Vec::new();
    for (code, _) in &local_map {
        if !cloud_map.contains_key(code) {
            local_only.push(code.clone());
        }
    }
    let mut cloud_only = Vec::new();
    let mut changed = Vec::new();
    for (code, cloud_holding) in &cloud_map {
        match local_map.get(code) {
            None => cloud_only.push(code.clone()),
            Some(local_holding) if *local_holding != *cloud_holding => changed.push(code.clone()),
            Some(_) => {}
        }
    }
    local_only.sort();
    cloud_only.sort();
    changed.sort();
    (local_only, cloud_only, changed)
}

fn conflict_message(local_only: &[String], cloud_only: &[String], changed: &[String]) -> String {
    format!(
        "本地与云端都有修改：仅本机 {} 只、仅云端 {} 只、份额或成本不同 {} 只。",
        local_only.len(),
        cloud_only.len(),
        changed.len()
    )
}

#[allow(clippy::too_many_arguments)]
fn conflict_view(
    code: &str,
    message: String,
    local: &Board,
    cloud: &Board,
    cloud_version: u64,
    sip_revision: u64,
    fund_code: Option<String>,
    reason: Option<String>,
    state: &AutoSyncState,
) -> CloudAutoSyncView {
    let (local_only, cloud_only, changed) = holding_diff(local, cloud);
    CloudAutoSyncView::conflict(
        AutoSyncConflictView {
            code: code.to_string(),
            message,
            local_only,
            cloud_only,
            changed,
            cloud_version,
            sip_revision,
            fund_code,
            reason,
        },
        state.user_id,
        state.synced_at.clone(),
    )
}

async fn fetch_cloud_status(
    app: &AppHandle,
    session: &StoredSession,
) -> Result<CloudSyncView, CloudError> {
    let response = request(app, session, reqwest::Method::GET, "/api/sync/status", true)?
        .send()
        .await
        .map_err(CloudError::network)?;
    let status = response.status();
    let text = response.text().await.map_err(CloudError::network)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            401,
            "unauthorized",
        ));
    }
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let payload: SyncPayload = serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("云端状态无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })?;
    Ok(payload.sync)
}

async fn fetch_cloud_board(
    app: &AppHandle,
    session: &StoredSession,
    etag: Option<&str>,
) -> Result<CloudBoardFetch, CloudError> {
    let mut builder = request(
        app,
        session,
        reqwest::Method::GET,
        "/api/sync/cloud-board",
        true,
    )?;
    if let Some(etag) = etag.filter(|value| !value.is_empty()) {
        builder = builder.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    let response = builder.send().await.map_err(CloudError::network)?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_MODIFIED {
        let header_value = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
        };
        return Ok(CloudBoardFetch::NotModified {
            etag: header_value("etag")
                .or_else(|| etag.map(str::to_string))
                .unwrap_or_default(),
            version: header_value("x-board-version")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0),
            sip_revision: header_value("x-sip-revision")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0),
            user_id: header_value("x-user-id").and_then(|value| value.parse().ok()),
        });
    }
    let text = response.text().await.map_err(CloudError::network)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            401,
            "unauthorized",
        ));
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        let error = api_error(status.as_u16(), &text);
        if error.code == "not_synced" {
            let sync = fetch_cloud_status(app, session).await?;
            return Ok(CloudBoardFetch::NotSynced(sync));
        }
        return Err(error);
    }
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let mut payload: CloudBoardPayload = serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("云端看板响应无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })?;
    validate_cloud_payload(&payload.format, &payload.board)?;
    clean_board_holdings(&mut payload.board);
    Ok(CloudBoardFetch::Payload(payload))
}

async fn upload_sync_envelope(
    app: &AppHandle,
    session: &StoredSession,
    envelope: &SyncEnvelope,
    base_version: u64,
    force: bool,
) -> Result<UploadPayload, CloudError> {
    upload_sync_envelope_with_adopt(app, session, envelope, base_version, force, false).await
}

/// `adopt_sip_baseline` 仅在用户明确选择"以本机为准"时为 true：
/// 允许把本机对定投受管基金的改动转成云端手动底稿。
async fn upload_sync_envelope_with_adopt(
    app: &AppHandle,
    session: &StoredSession,
    envelope: &SyncEnvelope,
    base_version: u64,
    force: bool,
    adopt_sip_baseline: bool,
) -> Result<UploadPayload, CloudError> {
    let draft = serde_json::to_string(envelope)
        .map_err(|error| CloudError::new(format!("序列化本机配置失败：{error}"), 0, "serialize"))?;
    let response = request(
        app,
        session,
        reqwest::Method::POST,
        "/api/sync/upload",
        true,
    )?
    .json(&json!({
        "draft": draft,
        "baseVersion": base_version,
        "force": force,
        "adoptSipBaseline": adopt_sip_baseline,
    }))
    .send()
    .await
    .map_err(CloudError::network)?;
    let status = response.status();
    let text = response.text().await.map_err(CloudError::network)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            401,
            "unauthorized",
        ));
    }
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let payload: UploadPayload = serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("云端同步响应无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })?;
    if let Some(board) = &payload.board {
        validate_cloud_payload(SYNC_FORMAT, board)?;
    }
    Ok(payload)
}

fn auto_state_after_pull(
    app: &AppHandle,
    payload: &CloudBoardPayload,
) -> Result<AutoSyncState, CloudError> {
    let envelope = {
        let state = app.state::<AppState>();
        local_sync_envelope(&state)?
    };
    Ok(AutoSyncState {
        user_id: Some(payload.user_id),
        etag: Some(payload.etag.clone()),
        board_version: payload.version,
        sip_revision: payload.sip_revision,
        local_hash: Some(envelope_hash(&envelope)),
        synced_at: payload
            .sync
            .synced_at
            .clone()
            .or_else(|| Some(now_sync_time())),
    })
}

fn finish_auto_pull(
    app: &AppHandle,
    payload: &CloudBoardPayload,
) -> Result<CloudAutoSyncView, CloudError> {
    apply_cloud_sync_to_local(app, &payload.board, &payload.files)?;
    let state = auto_state_after_pull(app, payload)?;
    save_auto_sync_state(app, &state)?;
    let view = CloudAutoSyncView::simple("pulled", None, Some(&state), true);
    emit_auto_sync_view(app, &view);
    Ok(view)
}

fn finish_auto_push(
    app: &AppHandle,
    session: &StoredSession,
    previous: &AutoSyncState,
    upload: &UploadPayload,
) -> Result<CloudAutoSyncView, CloudError> {
    if let Some(board) = &upload.board {
        apply_cloud_sync_to_local(app, board, &upload.files)?;
    }
    let envelope = {
        let state = app.state::<AppState>();
        local_sync_envelope(&state)?
    };
    let has_baseline = upload.board.is_some() && upload.etag.is_some();
    let state = AutoSyncState {
        user_id: session.user_id.or(previous.user_id),
        etag: if has_baseline {
            upload.etag.clone()
        } else {
            None
        },
        board_version: upload.sync.version,
        sip_revision: upload.sip_revision.unwrap_or(previous.sip_revision),
        local_hash: if has_baseline {
            Some(envelope_hash(&envelope))
        } else {
            None
        },
        synced_at: upload
            .sync
            .synced_at
            .clone()
            .or_else(|| Some(now_sync_time())),
    };
    save_auto_sync_state(app, &state)?;
    let view = CloudAutoSyncView::simple("pushed", None, Some(&state), true);
    emit_auto_sync_view(app, &view);
    Ok(view)
}

fn account_view(payload: AuthPayload) -> CloudAccountView {
    CloudAccountView {
        user_id: payload.user.id,
        phone_masked: payload.user.phone_masked,
        status: payload.user.status,
        sync: payload.sync,
        must_change_password: payload.must_change_password,
    }
}

#[tauri::command]
pub async fn cloud_auth_config(app: AppHandle) -> Result<CloudAuthConfigView, CloudError> {
    let session = load_session(&app)?;
    let response = request(
        &app,
        &session,
        reqwest::Method::GET,
        "/api/auth/config",
        false,
    )?
    .send()
    .await
    .map_err(CloudError::network)?;
    let payload: AuthConfigPayload = response_json(response).await?;
    Ok(CloudAuthConfigView {
        registration_mode: payload.registration_mode,
    })
}

#[tauri::command]
pub async fn cloud_captcha(
    app: AppHandle,
    purpose: Option<String>,
) -> Result<CloudCaptchaView, CloudError> {
    let session = load_session(&app)?;
    let purpose = match purpose.as_deref() {
        Some("register") => "register",
        _ => "login",
    };
    let response = request(
        &app,
        &session,
        reqwest::Method::GET,
        &format!("/api/auth/captcha?purpose={purpose}"),
        false,
    )?
    .send()
    .await
    .map_err(CloudError::network)?;
    let payload: CaptchaPayload = response_json(response).await?;
    Ok(CloudCaptchaView {
        ticket: payload.ticket,
        image: payload.image,
    })
}

#[tauri::command]
pub async fn cloud_login(
    app: AppHandle,
    phone: String,
    password: String,
    captcha_ticket: String,
    captcha: String,
) -> Result<CloudAccountView, CloudError> {
    let mut session = load_session(&app)?;
    let response = request(
        &app,
        &session,
        reqwest::Method::POST,
        "/api/auth/login",
        false,
    )?
    .json(&json!({
        "phone": phone,
        "password": password,
        "captchaTicket": captcha_ticket,
        "captcha": captcha,
    }))
    .send()
    .await
    .map_err(CloudError::network)?;
    let status = response.status();
    let token = session_token(&response);
    let text = response.text().await.map_err(CloudError::network)?;
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let payload: AuthPayload = serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("登录响应无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })?;
    let token = token
        .ok_or_else(|| CloudError::new("登录成功，但云端没有返回会话。", 0, "missing_session"))?;
    session.token = Some(token);
    session.user_id = Some(payload.user.id);
    let _ = clear_auto_sync_state(&app);
    save_session(&app, &session)?;
    Ok(account_view(payload))
}

#[tauri::command]
pub async fn cloud_register(
    app: AppHandle,
    phone: String,
    password: String,
    invite_code: String,
    captcha_ticket: String,
    captcha: String,
    consent_version: String,
) -> Result<CloudAccountView, CloudError> {
    let mut session = load_session(&app)?;
    let response = request(
        &app,
        &session,
        reqwest::Method::POST,
        "/api/auth/register",
        false,
    )?
    .json(&json!({
        "phone": phone,
        "password": password,
        "inviteCode": invite_code,
        "captchaTicket": captcha_ticket,
        "captcha": captcha,
        "consentVersion": consent_version,
    }))
    .send()
    .await
    .map_err(CloudError::network)?;
    let status = response.status();
    let token = session_token(&response);
    let text = response.text().await.map_err(CloudError::network)?;
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let payload: AuthPayload = serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("注册响应无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })?;
    let token = token
        .ok_or_else(|| CloudError::new("注册成功，但云端没有返回会话。", 0, "missing_session"))?;
    session.token = Some(token);
    session.user_id = Some(payload.user.id);
    let _ = clear_auto_sync_state(&app);
    save_session(&app, &session)?;
    Ok(account_view(payload))
}

#[tauri::command]
pub async fn cloud_session(app: AppHandle) -> Result<Option<CloudAccountView>, CloudError> {
    let session = load_session(&app)?;
    if session.token.as_deref().unwrap_or_default().is_empty() {
        return Ok(None);
    }
    let response = request(&app, &session, reqwest::Method::GET, "/api/auth/me", true)?
        .send()
        .await
        .map_err(CloudError::network)?;
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(&app)?;
        return Ok(None);
    }
    let payload: AuthPayload = response_json(response).await?;
    let _ = remember_session_user(&app, &session, payload.user.id);
    Ok(Some(account_view(payload)))
}

#[tauri::command]
pub async fn cloud_session_state(app: AppHandle) -> Result<CloudSessionStateView, CloudError> {
    let session = load_session(&app)?;
    if session.token.as_deref().unwrap_or_default().is_empty() {
        return Ok(CloudSessionStateView {
            state: "anonymous",
            account: None,
            message: None,
        });
    }
    let response = request(&app, &session, reqwest::Method::GET, "/api/auth/me", true)?
        .send()
        .await
        .map_err(CloudError::network)?;
    let status = response.status();
    let text = response.text().await.map_err(CloudError::network)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(&app)?;
        let error = api_error(status.as_u16(), &text);
        return Ok(CloudSessionStateView {
            state: "expired",
            account: None,
            message: Some(if error.message.trim().is_empty() {
                "登录已过期，请重新登录。".to_string()
            } else {
                error.message
            }),
        });
    }
    if status == reqwest::StatusCode::FORBIDDEN {
        let error = api_error(status.as_u16(), &text);
        clear_token(&app)?;
        if error.code == "account_disabled" || error.code == "device_disabled" {
            return Ok(CloudSessionStateView {
                state: "disabled",
                account: None,
                message: Some(error.message),
            });
        }
        return Err(error);
    }
    if !status.is_success() {
        return Err(api_error(status.as_u16(), &text));
    }
    let payload: AuthPayload = serde_json::from_str(&text).map_err(|error| {
        CloudError::new(
            format!("账号状态响应无法解析：{error}"),
            status.as_u16(),
            "invalid_response",
        )
    })?;
    let _ = remember_session_user(&app, &session, payload.user.id);
    Ok(CloudSessionStateView {
        state: "authenticated",
        account: Some(account_view(payload)),
        message: None,
    })
}

#[tauri::command]
pub async fn cloud_logout(app: AppHandle) -> Result<(), CloudError> {
    let session = load_session(&app)?;
    if session.token.as_deref().unwrap_or_default().is_empty() {
        return Ok(());
    }
    if let Ok(request) = request(
        &app,
        &session,
        reqwest::Method::POST,
        "/api/auth/logout",
        true,
    ) {
        let _ = request.send().await;
    }
    clear_token(&app)
}

#[tauri::command]
pub async fn cloud_workspace(app: AppHandle) -> Result<CloudWorkspaceView, CloudError> {
    let session = load_session(&app)?;
    match fetch_cloud_board(&app, &session, None).await? {
        CloudBoardFetch::NotSynced(sync) => Ok(CloudWorkspaceView { board: None, sync }),
        CloudBoardFetch::Payload(payload) => {
            let _ = remember_session_user(&app, &session, payload.user_id);
            let state = app.state::<AppState>();
            let view = service::cloud_board_view(&state, &payload.board).await;
            Ok(CloudWorkspaceView {
                board: Some(view),
                sync: payload.sync,
            })
        }
        CloudBoardFetch::NotModified { .. } => {
            unreachable!("cloud workspace requested without etag")
        }
    }
}

#[tauri::command]
pub async fn cloud_sip_capability(app: AppHandle) -> Result<CloudSipCapabilityView, CloudError> {
    let session = load_session(&app)?;
    let response = request(
        &app,
        &session,
        reqwest::Method::GET,
        "/api/sip/capability",
        true,
    )?
    .send()
    .await
    .map_err(CloudError::network)?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(&app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            401,
            "unauthorized",
        ));
    }
    response_json(response).await
}

fn validate_sip_plan_id(plan_id: &str) -> Result<&str, CloudError> {
    let valid = !plan_id.is_empty()
        && plan_id.len() <= 64
        && plan_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if !valid {
        return Err(CloudError::new(
            "计划标识格式无效。",
            400,
            "invalid_request",
        ));
    }
    Ok(plan_id)
}

fn validate_sip_effective_date(date: &str) -> Result<&str, CloudError> {
    let bytes = date.as_bytes();
    let valid = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if !valid {
        return Err(CloudError::new(
            "批次日期格式无效。",
            400,
            "invalid_request",
        ));
    }
    Ok(date)
}

fn validate_sip_idempotency_key(key: &str) -> Result<&str, CloudError> {
    let valid = (8..=128).contains(&key.len())
        && key.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || byte == b'.'
                || byte == b'_'
                || byte == b':'
                || byte == b'-'
        });
    if !valid {
        return Err(CloudError::new(
            "创建幂等键格式无效。",
            400,
            "sip_invalid_idempotency_key",
        ));
    }
    Ok(key)
}

async fn sip_get(app: &AppHandle, path: &str) -> Result<Value, CloudError> {
    let session = load_session(app)?;
    let response = request(app, &session, reqwest::Method::GET, path, true)?
        .send()
        .await
        .map_err(CloudError::network)?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            401,
            "unauthorized",
        ));
    }
    response_json(response).await
}

async fn sip_post(
    app: &AppHandle,
    path: &str,
    body: Option<&Value>,
    idempotency_key: Option<&str>,
) -> Result<Value, CloudError> {
    let session = load_session(app)?;
    let mut request = request(app, &session, reqwest::Method::POST, path, true)?;
    if let Some(key) = idempotency_key {
        request = request.header("Idempotency-Key", key);
    }
    if let Some(body) = body {
        request = request.json(body);
    }
    let response = request.send().await.map_err(CloudError::network)?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            401,
            "unauthorized",
        ));
    }
    response_json(response).await
}

#[tauri::command]
pub async fn cloud_sip_plans(app: AppHandle) -> Result<Value, CloudError> {
    sip_get(&app, "/api/sip/plans").await
}

#[tauri::command]
pub async fn cloud_sip_plan(app: AppHandle, plan_id: String) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    sip_get(&app, &format!("/api/sip/plans/{plan_id}")).await
}

#[tauri::command]
pub async fn cloud_sip_batch(
    app: AppHandle,
    plan_id: String,
    effective_date: String,
) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    let date = validate_sip_effective_date(&effective_date)?;
    sip_get(&app, &format!("/api/sip/plans/{plan_id}/batches/{date}")).await
}

#[tauri::command]
pub async fn cloud_sip_preview_plan(app: AppHandle, payload: Value) -> Result<Value, CloudError> {
    sip_post(&app, "/api/sip/plans/preview", Some(&payload), None).await
}

#[tauri::command]
pub async fn cloud_sip_create_plan(
    app: AppHandle,
    payload: Value,
    idempotency_key: String,
) -> Result<Value, CloudError> {
    let key = validate_sip_idempotency_key(&idempotency_key)?;
    sip_post(&app, "/api/sip/plans", Some(&payload), Some(key)).await
}

#[tauri::command]
pub async fn cloud_sip_revise_plan(
    app: AppHandle,
    plan_id: String,
    payload: Value,
) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    sip_post(
        &app,
        &format!("/api/sip/plans/{plan_id}/versions"),
        Some(&payload),
        None,
    )
    .await
}

#[tauri::command]
pub async fn cloud_sip_pause_plan(
    app: AppHandle,
    plan_id: String,
    payload: Value,
) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    sip_post(
        &app,
        &format!("/api/sip/plans/{plan_id}/pause"),
        Some(&payload),
        None,
    )
    .await
}

#[tauri::command]
pub async fn cloud_sip_resume_plan(
    app: AppHandle,
    plan_id: String,
    payload: Value,
) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    sip_post(
        &app,
        &format!("/api/sip/plans/{plan_id}/resume"),
        Some(&payload),
        None,
    )
    .await
}

#[tauri::command]
pub async fn cloud_sip_stop_plan(
    app: AppHandle,
    plan_id: String,
    payload: Value,
) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    sip_post(
        &app,
        &format!("/api/sip/plans/{plan_id}/stop"),
        Some(&payload),
        None,
    )
    .await
}

#[tauri::command]
pub async fn cloud_sip_not_debited(
    app: AppHandle,
    plan_id: String,
    effective_date: String,
) -> Result<Value, CloudError> {
    let plan_id = validate_sip_plan_id(&plan_id)?;
    let date = validate_sip_effective_date(&effective_date)?;
    sip_post(
        &app,
        &format!("/api/sip/plans/{plan_id}/batches/{date}/not-debited"),
        None,
        None,
    )
    .await
}

#[tauri::command]
pub async fn cloud_sync_upload(
    app: AppHandle,
    base_version: u64,
    force: bool,
) -> Result<CloudSyncView, CloudError> {
    let session = load_session(&app)?;
    let envelope = {
        let state = app.state::<AppState>();
        local_sync_envelope(&state)?
    };
    let upload = upload_sync_envelope(&app, &session, &envelope, base_version, force).await?;
    if let Some(board) = &upload.board {
        apply_cloud_sync_to_local(&app, board, &upload.files)?;
    }
    let envelope_after = {
        let state = app.state::<AppState>();
        local_sync_envelope(&state)?
    };
    let has_baseline = upload.board.is_some() && upload.etag.is_some();
    let state = AutoSyncState {
        user_id: session.user_id,
        etag: if has_baseline {
            upload.etag.clone()
        } else {
            None
        },
        board_version: upload.sync.version,
        sip_revision: upload.sip_revision.unwrap_or(0),
        local_hash: if has_baseline {
            Some(envelope_hash(&envelope_after))
        } else {
            None
        },
        synced_at: upload
            .sync
            .synced_at
            .clone()
            .or_else(|| Some(now_sync_time())),
    };
    save_auto_sync_state(&app, &state)?;
    let view = CloudAutoSyncView::simple("upToDate", None, Some(&state), false);
    emit_auto_sync_view(&app, &view);
    Ok(upload.sync)
}

#[tauri::command]
pub async fn cloud_sync_restore(app: AppHandle) -> Result<CloudRestoreView, CloudError> {
    let session = load_session(&app)?;
    let payload = match fetch_cloud_board(&app, &session, None).await? {
        CloudBoardFetch::Payload(payload) => payload,
        CloudBoardFetch::NotSynced(_) => {
            return Err(CloudError::new(
                "尚未同步过，当前没有可恢复的服务端版本。",
                404,
                "not_synced",
            ))
        }
        CloudBoardFetch::NotModified { .. } => unreachable!("cloud restore requested without etag"),
    };
    let _ = remember_session_user(&app, &session, payload.user_id);
    let view = apply_cloud_sync_to_local(&app, &payload.board, &payload.files)?;
    let state = auto_state_after_pull(&app, &payload)?;
    save_auto_sync_state(&app, &state)?;
    let sync_status = CloudAutoSyncView::simple("upToDate", None, Some(&state), false);
    emit_auto_sync_view(&app, &sync_status);
    Ok(CloudRestoreView {
        board: view,
        sync: payload.sync,
    })
}

fn auth_failure_view(app: &AppHandle, error: &CloudError) -> Option<CloudAutoSyncView> {
    if error.status == 401 {
        return Some(CloudAutoSyncView::simple(
            "reauth",
            Some(error.message.clone()),
            None,
            false,
        ));
    }
    if error.status == 403 && matches!(error.code.as_str(), "account_disabled" | "device_disabled")
    {
        let _ = clear_token(app);
        return Some(CloudAutoSyncView::simple(
            "disabled",
            Some(error.message.clone()),
            None,
            false,
        ));
    }
    None
}

#[tauri::command]
pub async fn cloud_auto_sync_status(app: AppHandle) -> Result<CloudAutoSyncView, CloudError> {
    let session = load_session(&app)?;
    if session.token.as_deref().unwrap_or_default().is_empty() {
        return Ok(CloudAutoSyncView::simple("notLoggedIn", None, None, false));
    }
    let state = load_auto_sync_state(&app)?;
    let status = if state.local_hash.is_some() {
        "upToDate"
    } else {
        "idle"
    };
    Ok(CloudAutoSyncView::simple(status, None, Some(&state), false))
}

#[tauri::command]
pub async fn cloud_auto_sync(app: AppHandle) -> Result<CloudAutoSyncView, CloudError> {
    let session = load_session(&app)?;
    if session.token.as_deref().unwrap_or_default().is_empty() {
        return Ok(CloudAutoSyncView::simple("notLoggedIn", None, None, false));
    }
    let mut saved_state = load_auto_sync_state(&app)?;
    if let (Some(session_uid), Some(state_uid)) = (session.user_id, saved_state.user_id) {
        if session_uid != state_uid {
            saved_state = AutoSyncState::default();
            save_auto_sync_state(&app, &saved_state)?;
        }
    }
    let local_envelope = {
        let state = app.state::<AppState>();
        local_sync_envelope(&state)?
    };
    let local_hash = envelope_hash(&local_envelope);
    let has_baseline = saved_state.etag.is_some() && saved_state.local_hash.is_some();
    let local_dirty =
        has_baseline && saved_state.local_hash.as_deref() != Some(local_hash.as_str());
    let requested_etag = if has_baseline {
        saved_state.etag.as_deref()
    } else {
        None
    };
    let fetched = match fetch_cloud_board(&app, &session, requested_etag).await {
        Ok(value) => value,
        Err(error) => {
            if let Some(view) = auth_failure_view(&app, &error) {
                return Ok(view);
            }
            return Err(error);
        }
    };
    match fetched {
        CloudBoardFetch::NotModified {
            etag,
            version,
            sip_revision,
            user_id,
        } => {
            if let Some(uid) = user_id {
                let _ = remember_session_user(&app, &session, uid);
                saved_state.user_id = Some(uid);
            }
            if !has_baseline {
                saved_state.etag = Some(etag);
                saved_state.board_version = version;
                saved_state.sip_revision = sip_revision;
                saved_state.local_hash = Some(local_hash);
                if saved_state.synced_at.is_none() {
                    saved_state.synced_at = Some(now_sync_time());
                }
                save_auto_sync_state(&app, &saved_state)?;
                return Ok(CloudAutoSyncView::simple(
                    "upToDate",
                    None,
                    Some(&saved_state),
                    false,
                ));
            }
            if !local_dirty {
                saved_state.board_version = version;
                saved_state.sip_revision = sip_revision;
                save_auto_sync_state(&app, &saved_state)?;
                return Ok(CloudAutoSyncView::simple(
                    "upToDate",
                    None,
                    Some(&saved_state),
                    false,
                ));
            }
            let upload = match upload_sync_envelope(
                &app,
                &session,
                &local_envelope,
                saved_state.board_version,
                false,
            )
            .await
            {
                Ok(upload) => upload,
                Err(error) => {
                    if let Some(view) = auth_failure_view(&app, &error) {
                        return Ok(view);
                    }
                    if error.status == 409 {
                        let (code, fund_code, reason) = if error.code == "sip_snapshot_conflict" {
                            (
                                "sip_snapshot_conflict",
                                error.fund_code.clone(),
                                error.reason.clone(),
                            )
                        } else {
                            ("version_conflict", None, None)
                        };
                        return Ok(conflict_view(
                            code,
                            error.message.clone(),
                            &local_envelope.board,
                            &local_envelope.board,
                            saved_state.board_version,
                            saved_state.sip_revision,
                            fund_code,
                            reason,
                            &saved_state,
                        ));
                    }
                    return Err(error);
                }
            };
            finish_auto_push(&app, &session, &saved_state, &upload)
        }
        CloudBoardFetch::NotSynced(_sync) => {
            let upload = match upload_sync_envelope(&app, &session, &local_envelope, 0, false).await
            {
                Ok(upload) => upload,
                Err(error) => {
                    if let Some(view) = auth_failure_view(&app, &error) {
                        return Ok(view);
                    }
                    if error.status == 409 {
                        return Ok(conflict_view(
                            "version_conflict",
                            error.message.clone(),
                            &local_envelope.board,
                            &local_envelope.board,
                            0,
                            0,
                            None,
                            None,
                            &saved_state,
                        ));
                    }
                    return Err(error);
                }
            };
            let mut previous = saved_state.clone();
            previous.board_version = 0;
            finish_auto_push(&app, &session, &previous, &upload)
        }
        CloudBoardFetch::Payload(payload) => {
            let _ = remember_session_user(&app, &session, payload.user_id);
            let cloud_hash = sync_content_hash(&payload.board, &payload.files);
            if !has_baseline {
                if local_hash == cloud_hash {
                    let state = auto_state_after_pull(&app, &payload)?;
                    save_auto_sync_state(&app, &state)?;
                    let view = CloudAutoSyncView::simple("upToDate", None, Some(&state), false);
                    emit_auto_sync_view(&app, &view);
                    return Ok(view);
                }
                let local_empty =
                    local_envelope.board.holdings.is_empty() && local_envelope.files.is_empty();
                if local_empty {
                    return finish_auto_pull(&app, &payload);
                }
                let (local_only, cloud_only, changed) =
                    holding_diff(&local_envelope.board, &payload.board);
                let message = format!(
                    "本机与云端都有持仓且不一致：仅本机 {} 只、仅云端 {} 只、份额或成本不同 {} 只。请选择以云端为准或以本机为准。",
                    local_only.len(),
                    cloud_only.len(),
                    changed.len()
                );
                return Ok(conflict_view(
                    "initial_divergence",
                    message,
                    &local_envelope.board,
                    &payload.board,
                    payload.version,
                    payload.sip_revision,
                    None,
                    None,
                    &saved_state,
                ));
            }
            if !local_dirty {
                return finish_auto_pull(&app, &payload);
            }
            let (local_only, cloud_only, changed) =
                holding_diff(&local_envelope.board, &payload.board);
            let message = conflict_message(&local_only, &cloud_only, &changed);
            Ok(conflict_view(
                "both_changed",
                message,
                &local_envelope.board,
                &payload.board,
                payload.version,
                payload.sip_revision,
                None,
                None,
                &saved_state,
            ))
        }
    }
}

#[tauri::command]
pub async fn cloud_auto_sync_resolve(
    app: AppHandle,
    keep: String,
) -> Result<CloudAutoSyncView, CloudError> {
    let session = load_session(&app)?;
    if session.token.as_deref().unwrap_or_default().is_empty() {
        return Ok(CloudAutoSyncView::simple("notLoggedIn", None, None, false));
    }
    let state = load_auto_sync_state(&app)?;
    match keep.as_str() {
        "cloud" => {
            let payload = match fetch_cloud_board(&app, &session, None).await {
                Ok(CloudBoardFetch::Payload(payload)) => payload,
                Ok(CloudBoardFetch::NotSynced(_)) => {
                    return Err(CloudError::new(
                        "尚未同步过，当前没有可恢复的服务端版本。",
                        404,
                        "not_synced",
                    ))
                }
                Ok(CloudBoardFetch::NotModified { .. }) => {
                    unreachable!("conflict resolve requested without etag")
                }
                Err(error) => {
                    if let Some(view) = auth_failure_view(&app, &error) {
                        return Ok(view);
                    }
                    return Err(error);
                }
            };
            let _ = remember_session_user(&app, &session, payload.user_id);
            finish_auto_pull(&app, &payload)
        }
        "local" => {
            let local_envelope = {
                let current = app.state::<AppState>();
                local_sync_envelope(&current)?
            };
            let upload = match upload_sync_envelope_with_adopt(
                &app,
                &session,
                &local_envelope,
                state.board_version,
                true,
                true,
            )
            .await
            {
                Ok(upload) => upload,
                Err(error) => {
                    if let Some(view) = auth_failure_view(&app, &error) {
                        return Ok(view);
                    }
                    return Err(error);
                }
            };
            finish_auto_push(&app, &session, &state, &upload)
        }
        _ => Err(CloudError::new(
            "不支持的同步处理方式。",
            400,
            "bad_request",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sip_bridge_accepts_frozen_plan_and_date_shapes() {
        assert_eq!(
            validate_sip_plan_id("sp_0123456789abcdef01234567").unwrap(),
            "sp_0123456789abcdef01234567"
        );
        assert_eq!(
            validate_sip_effective_date("2026-12-18").unwrap(),
            "2026-12-18"
        );
    }

    #[test]
    fn sip_bridge_rejects_path_injection_values() {
        for value in ["", "../auth", "sp_x/y", "sp x", "sp_x?y=1", "é"] {
            assert!(validate_sip_plan_id(value).is_err());
        }
        for value in ["", "2026-12", "2026-1-18", "2026-12-18/../x", "20261218"] {
            assert!(validate_sip_effective_date(value).is_err());
        }
    }

    #[test]
    fn sip_bridge_validates_creation_idempotency_keys() {
        assert_eq!(
            validate_sip_idempotency_key("sip_1234-abc.def:ghi").unwrap(),
            "sip_1234-abc.def:ghi"
        );
        for value in [
            "short",
            "has space-1234",
            "has/slash-1234",
            "中文幂等键-1234",
        ] {
            assert!(validate_sip_idempotency_key(value).is_err());
        }
    }

    #[test]
    fn api_error_keeps_retry_after_and_sip_conflict_code() {
        let limited = api_error(
            429,
            r#"{"code":"rate_limited","message":"稍后再试","retryAfter":42}"#,
        );
        assert_eq!(limited.status, 429);
        assert_eq!(limited.code, "rate_limited");
        assert_eq!(limited.retry_after, Some(42));
        let sip = api_error(
            409,
            r#"{"code":"sip_snapshot_conflict","message":"不能覆盖","fundCode":"007339"}"#,
        );
        assert_eq!(sip.status, 409);
        assert_eq!(sip.code, "sip_snapshot_conflict");
        assert_eq!(sip.fund_code.as_deref(), Some("007339"));
        // 旧服务端不带 reason：保持"以本机为准"不可用，避免误覆盖定投持仓。
        assert_eq!(sip.reason, None);
        let adoptable = api_error(
            409,
            r#"{"code":"sip_snapshot_conflict","message":"不能覆盖","fundCode":"007339","reason":"holding_changed"}"#,
        );
        assert_eq!(adoptable.reason.as_deref(), Some("holding_changed"));
        let removed = api_error(
            409,
            r#"{"code":"sip_snapshot_conflict","message":"不能删除","fundCode":"007339","reason":"fund_removed"}"#,
        );
        assert_eq!(removed.reason.as_deref(), Some("fund_removed"));
    }

    #[test]
    fn holding_diff_reports_only_changed_codes() {
        let local = Board {
            holdings: vec![
                funddesk_core::model::Holding {
                    fund: funddesk_core::model::Fund {
                        code: "000001".into(),
                        name: "A".into(),
                        kind: String::new(),
                        initials: String::new(),
                        pinyin: String::new(),
                    },
                    shares: Some(rust_decimal::Decimal::new(100, 0)),
                    cost_per_share: Some(rust_decimal::Decimal::new(1, 0)),
                    groups: None,
                },
                funddesk_core::model::Holding {
                    fund: funddesk_core::model::Fund {
                        code: "000002".into(),
                        name: "B".into(),
                        kind: String::new(),
                        initials: String::new(),
                        pinyin: String::new(),
                    },
                    shares: Some(rust_decimal::Decimal::new(200, 0)),
                    cost_per_share: Some(rust_decimal::Decimal::new(1, 0)),
                    groups: None,
                },
            ],
            ..Board::default()
        };
        let cloud = Board {
            holdings: vec![
                funddesk_core::model::Holding {
                    fund: funddesk_core::model::Fund {
                        code: "000001".into(),
                        name: "A".into(),
                        kind: String::new(),
                        initials: String::new(),
                        pinyin: String::new(),
                    },
                    shares: Some(rust_decimal::Decimal::new(200, 0)),
                    cost_per_share: Some(rust_decimal::Decimal::new(1, 0)),
                    groups: None,
                },
                funddesk_core::model::Holding {
                    fund: funddesk_core::model::Fund {
                        code: "000003".into(),
                        name: "C".into(),
                        kind: String::new(),
                        initials: String::new(),
                        pinyin: String::new(),
                    },
                    shares: Some(rust_decimal::Decimal::new(100, 0)),
                    cost_per_share: Some(rust_decimal::Decimal::new(1, 0)),
                    groups: None,
                },
            ],
            ..Board::default()
        };
        let (local_only, cloud_only, changed) = holding_diff(&local, &cloud);
        assert_eq!(local_only, vec!["000002".to_string()]);
        assert_eq!(cloud_only, vec!["000003".to_string()]);
        assert_eq!(changed, vec!["000001".to_string()]);
    }

    #[test]
    fn clean_board_holdings_prevents_precision_only_sync_conflicts() {
        use funddesk_core::model::{Fund, Holding};
        use rust_decimal::Decimal;
        use std::str::FromStr;

        let mut cloud = Board {
            holdings: vec![Holding {
                fund: Fund {
                    code: "005693".into(),
                    name: "军工".into(),
                    kind: String::new(),
                    initials: String::new(),
                    pinyin: String::new(),
                },
                shares: Some(Decimal::from_str("49770.79892648397").unwrap()),
                cost_per_share: Some(Decimal::from_str("1.000421955724421").unwrap()),
                groups: None,
            }],
            ..Board::default()
        };
        let local = Board {
            holdings: vec![Holding {
                fund: cloud.holdings[0].fund.clone(),
                shares: Some(Decimal::from_str("49770.79892648").unwrap()),
                cost_per_share: Some(Decimal::from_str("1.00042196").unwrap()),
                groups: None,
            }],
            ..Board::default()
        };
        clean_board_holdings(&mut cloud);
        assert_eq!(
            cloud.holdings[0].shares,
            Some(Decimal::from_str("49770.79892648").unwrap())
        );
        assert_eq!(
            cloud.holdings[0].cost_per_share,
            Some(Decimal::from_str("1.00042196").unwrap())
        );
        let (_, _, changed) = holding_diff(&local, &cloud);
        assert!(changed.is_empty());
    }

    #[test]
    fn sync_hash_tracks_holdings_and_files_but_not_empty_file_entries() {
        let board = Board::default();
        let mut files = HashMap::new();
        files.insert("futures-order.json".to_string(), "[]".to_string());
        let base = sync_content_hash(&board, &files);
        let mut extra_empty = files.clone();
        extra_empty.insert("futures-hidden.json".to_string(), "   ".to_string());
        assert_eq!(base, sync_content_hash(&board, &extra_empty));
        let mut changed = files.clone();
        changed.insert("futures-order.json".to_string(), "[1]".to_string());
        assert_ne!(base, sync_content_hash(&board, &changed));
    }
}
