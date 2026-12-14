use funddesk_core::model::Board;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

use crate::service;
use crate::service::{AppState, BoardView};

const CLOUD_BASE: &str = "https://fund.52310.cn";
const SESSION_FILE: &str = "cloud-session.json";
const SYNC_FORMAT: &str = "funddesk-sync-v1";
const MAX_HOLDINGS: usize = 20;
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
}

impl CloudError {
    fn new(message: impl Into<String>, status: u16, code: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status,
            code: code.into(),
            captcha_required: false,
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
    phone_masked: String,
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloudUser {
    phone_masked: String,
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
struct SyncPayload {
    sync: CloudSyncView,
}

#[derive(Deserialize)]
struct DraftPayload {
    text: String,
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
    save_session(app, &session)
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
    let mut request = client
        .request(method, format!("{}{path}", base_url()))
        .header("Accept", "application/json")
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
        }
    } else {
        CloudError::new(message, status, code)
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

fn local_sync_envelope(state: &AppState) -> Result<SyncEnvelope, CloudError> {
    let board = {
        let mut board = state
            .board
            .lock()
            .map_err(|_| CloudError::new("看板锁定失败。", 0, "board_lock"))?
            .clone();
        board.snapshots.clear();
        if let Some(observations) = &mut board.observations {
            for observation in observations.values_mut() {
                observation.series = None;
            }
        }
        board
    };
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
        let Some(content) = files.get(name).filter(|content| !content.trim().is_empty()) else {
            continue;
        };
        let path = directory.join(name);
        let temp = path.with_extension("json.cloud.tmp");
        std::fs::write(&temp, content)
            .map_err(|error| CloudError::new(format!("写入 {name} 失败：{error}"), 0, "io"))?;
        std::fs::rename(&temp, &path)
            .map_err(|error| CloudError::new(format!("替换 {name} 失败：{error}"), 0, "io"))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn cloud_captcha(app: AppHandle) -> Result<CloudCaptchaView, CloudError> {
    let session = load_session(&app)?;
    let response = request(
        &app,
        &session,
        reqwest::Method::GET,
        "/api/auth/captcha?purpose=login",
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
    save_session(&app, &session)?;
    Ok(CloudAccountView {
        phone_masked: payload.user.phone_masked,
        sync: payload.sync,
        must_change_password: payload.must_change_password,
    })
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
    Ok(Some(CloudAccountView {
        phone_masked: payload.user.phone_masked,
        sync: payload.sync,
        must_change_password: payload.must_change_password,
    }))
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
    let draft = serde_json::to_string(&envelope)
        .map_err(|error| CloudError::new(format!("序列化本机配置失败：{error}"), 0, "serialize"))?;
    let response = request(
        &app,
        &session,
        reqwest::Method::POST,
        "/api/sync/upload",
        true,
    )?
    .json(&json!({
        "draft": draft,
        "baseVersion": base_version,
        "force": force,
    }))
    .send()
    .await
    .map_err(CloudError::network)?;
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(&app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            status.as_u16(),
            "unauthorized",
        ));
    }
    let payload: SyncPayload = response_json(response).await?;
    Ok(payload.sync)
}

#[tauri::command]
pub async fn cloud_sync_restore(app: AppHandle) -> Result<CloudRestoreView, CloudError> {
    let session = load_session(&app)?;
    let download = request(
        &app,
        &session,
        reqwest::Method::POST,
        "/api/sync/download",
        true,
    )?
    .send()
    .await
    .map_err(CloudError::network)?;
    let status = download.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        clear_token(&app)?;
        return Err(CloudError::new(
            "登录已过期，请重新登录。",
            status.as_u16(),
            "unauthorized",
        ));
    }
    let _: Value = response_json(download).await?;

    let draft_response = request(
        &app,
        &session,
        reqwest::Method::GET,
        "/api/sync/draft",
        true,
    )?
    .send()
    .await
    .map_err(CloudError::network)?;
    let draft: DraftPayload = response_json(draft_response).await?;
    let envelope: SyncEnvelope = serde_json::from_str(&draft.text).map_err(|error| {
        CloudError::new(format!("云端配置格式无效：{error}"), 0, "invalid_sync")
    })?;
    if envelope.format != SYNC_FORMAT {
        return Err(CloudError::new("云端配置格式不受支持。", 0, "invalid_sync"));
    }
    if envelope.board.holdings.len() > MAX_HOLDINGS {
        return Err(CloudError::new(
            format!(
                "云端有 {} 只基金，超过每账号 {} 只上限。",
                envelope.board.holdings.len(),
                MAX_HOLDINGS
            ),
            0,
            "too_many_holdings",
        ));
    }
    if !funddesk_core::backup::valid_holdings(&envelope.board.holdings) {
        return Err(CloudError::new("云端持仓数据无效。", 0, "invalid_sync"));
    }

    let state = app.state::<AppState>();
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
        let mut restored = envelope.board;
        let codes = restored
            .holdings
            .iter()
            .map(|holding| holding.id().to_string())
            .collect::<std::collections::HashSet<_>>();
        restored.snapshots = current
            .snapshots
            .iter()
            .filter(|(code, _)| codes.contains(*code))
            .map(|(code, snapshot)| (code.clone(), snapshot.clone()))
            .collect();
        funddesk_core::backup::restore_board(&state.storage, &restored, &current)
            .map_err(|error| CloudError::new(error.to_string(), 0, "restore"))?;
        *current = restored;
        write_sync_files(state.storage.directory(), &envelope.files)?;
        Ok::<(), CloudError>(())
    })();
    service::finish_refresh(&state, false);
    result?;

    let view = service::bootstrap(&state).board;
    let _ = app.emit("board://updated", &view);
    crate::update_tray(&app);
    let session = load_session(&app)?;
    let status_response = request(&app, &session, reqwest::Method::GET, "/api/auth/me", true)?
        .send()
        .await
        .map_err(CloudError::network)?;
    let payload: AuthPayload = response_json(status_response).await?;
    Ok(CloudRestoreView {
        board: view,
        sync: payload.sync,
    })
}
