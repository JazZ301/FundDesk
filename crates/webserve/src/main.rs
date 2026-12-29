use axum::{
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Json, Router,
};
use funddesk_core::backup::BoardBackup;
use funddesk_core::import::HoldingsImportRow;
use funddesk_core::market::{
    etf_quote_symbol, index_session, FuturesInstrument, IndexTradingSession, IndexTrendData,
    MarketIndex, StockHistoryRange,
};
use funddesk_core::metrics::FundMetrics;
use funddesk_core::model::{Board, Fund, Nav, MAX_HOLDINGS};
use funddesk_core::provider::MarketClient;
use funddesk_core::sources::Sources;
use funddesk_service::{self as service, AppState};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower_http::services::{ServeDir, ServeFile};

mod auth;
mod captcha;
mod community_qr;
mod redis;
mod sip_api;
mod sip_backup;
mod sip_cache;
#[allow(dead_code)]
mod sip_job;
#[allow(dead_code)]
mod sip_nav_store;
#[allow(dead_code)]
mod sip_posting;
#[allow(dead_code)]
mod sip_repo;
#[allow(dead_code)]
mod sip_retention;
mod sip_rollout;
#[allow(dead_code)]
mod sip_scan;
mod sip_store;
#[allow(dead_code)]
mod sip_sync;
#[allow(dead_code)]
mod sip_worker;
mod store;

#[cfg(test)]
mod sip_recovery_tests;

use redis::RedisClient;
use store::{Account, AuthLookup, Store};

const WEB_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
const MAX_USERS: usize = 500;
// 中央报价台把上游请求与用户数解耦，但每个用户的看板仍完整驻留内存：
// 实测 767 KB 看板约占 3.5–5 MB 常驻，200 用户冷启动峰值约 850 MB。
// 上限取 180，给 MySQL、Redis、Nginx 和系统留出安全余量；500+ 并发需先扩容或共享快照。
const MAX_LOADED_USERS: usize = 180;
const USER_FILES: [&str; 3] = [
    "futures-watchlist.json",
    "futures-order.json",
    "futures-hidden.json",
];
const LEGACY_FUTURES_FILE: &str = "custom-futures.json";
const SESSION_DAYS: u32 = 30;
const MAX_SESSIONS: u64 = 5;
const SYNC_MAX_BYTES: usize = 8 * 1024 * 1024;
// 请求体还要容纳 JSON 字符串转义，但必须有独立上限，不能让同步接口无限读取。
const SYNC_REQUEST_MAX_BYTES: usize = 16 * 1024 * 1024;
const INVOKE_REQUEST_MAX_BYTES: usize = 16 * 1024 * 1024;
const AUTH_REQUEST_MAX_BYTES: usize = 64 * 1024;
const SYNC_KEEP_VERSIONS: u64 = 10;
// 工作区有未同步修改时落盘标记，重启后保留磁盘看板而不是回退到云端版本。
const UNSYNCED_MARKER: &str = "unsynced.marker";
const LOGIN_LOG_RETENTION_DAYS: u32 = 180;
const CONSENT_VERSION: &str = "2026-12-11";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthMode {
    Enforce,
    Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegistrationMode {
    Invite,
    Open,
    Closed,
}

impl RegistrationMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Invite => "invite",
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "invite" | "required" | "true" | "1" => Some(Self::Invite),
            "open" | "none" | "false" | "0" => Some(Self::Open),
            "closed" | "disabled" => Some(Self::Closed),
            _ => None,
        }
    }

    fn from_env() -> Self {
        env_value("FUNDDESK_REGISTRATION_MODE")
            .and_then(|value| Self::parse(&value))
            .unwrap_or(Self::Invite)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Invite => "邀请码注册",
            Self::Open => "开放注册",
            Self::Closed => "关闭注册",
        }
    }
}

impl From<RegistrationMode> for Value {
    fn from(mode: RegistrationMode) -> Self {
        Value::String(mode.as_str().to_string())
    }
}

fn registration_setting_view(mode: RegistrationMode, setting: Option<store::AppSetting>) -> Value {
    let (updated_at, updated_by) = setting
        .map(|setting| (setting.updated_at, setting.updated_by))
        .unwrap_or_default();
    json!({
        "mode": mode.as_str(),
        "updatedAt": updated_at,
        "updatedBy": updated_by,
    })
}

#[cfg(test)]
mod registration_mode_tests {
    use super::RegistrationMode;

    #[test]
    fn parses_supported_registration_modes() {
        assert_eq!(
            RegistrationMode::parse("invite"),
            Some(RegistrationMode::Invite)
        );
        assert_eq!(
            RegistrationMode::parse(" OPEN "),
            Some(RegistrationMode::Open)
        );
        assert_eq!(
            RegistrationMode::parse("closed"),
            Some(RegistrationMode::Closed)
        );
        assert_eq!(
            RegistrationMode::parse("true"),
            Some(RegistrationMode::Invite)
        );
        assert_eq!(
            RegistrationMode::parse("false"),
            Some(RegistrationMode::Open)
        );
        assert_eq!(RegistrationMode::parse("unknown"), None);
    }
}

#[derive(Clone)]
struct Config {
    auth_mode: AuthMode,
    registration_mode: RegistrationMode,
    sip_entry_build_enabled: bool,
    sip_rollout_policy: sip_rollout::SipRolloutPolicy,
    public_origin: String,
    cookie_secure: bool,
    auth_secret: Vec<u8>,
    internal_token: Option<String>,
    internal_port: u16,
}

impl Config {
    fn from_env() -> Self {
        let auth_mode = match env_value("FUNDDESK_AUTH_MODE")
            .unwrap_or_else(|| "enforce".to_string())
            .to_ascii_lowercase()
            .as_str()
        {
            "legacy" => AuthMode::Legacy,
            _ => AuthMode::Enforce,
        };
        let registration_mode = RegistrationMode::from_env();
        let auth_secret = match env_value("FUNDDESK_AUTH_SECRET") {
            Some(value) if value.len() >= 16 => value.into_bytes(),
            _ => {
                eprintln!("警告：未配置 FUNDDESK_AUTH_SECRET，本次进程使用随机邀请码密钥。");
                auth::generate_secret()
            }
        };
        Self {
            auth_mode,
            registration_mode,
            sip_entry_build_enabled: cfg!(feature = "sip-entry"),
            sip_rollout_policy: sip_rollout::SipRolloutPolicy::from_env(),
            public_origin: env_value("FUNDDESK_PUBLIC_ORIGIN")
                .unwrap_or_else(|| "https://fund.52310.cn".to_string()),
            cookie_secure: env_value("FUNDDESK_COOKIE_SECURE")
                .map(|value| value != "false" && value != "0")
                .unwrap_or(true),
            auth_secret,
            internal_token: env_value("FUNDDESK_INTERNAL_TOKEN")
                .filter(|value| !value.trim().is_empty()),
            internal_port: env_value("FUNDDESK_INTERNAL_PORT")
                .and_then(|value| value.parse().ok())
                .unwrap_or(8789),
        }
    }
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().or_else(|| {
        let legacy = name.replacen("FUNDDESK_", "FUNDDSK_", 1);
        std::env::var(legacy).ok()
    })
}

#[derive(Clone, Default)]
struct SyncMeta {
    version: u64,
    synced_at: Option<String>,
    last_sync_hash: String,
}

struct WebUser {
    state: AppState,
    key: String,
    user_id: Option<u64>,
    board_key: String,
    dirty: AtomicBool,
    sync_lock: tokio::sync::Mutex<()>,
    must_change_password: AtomicBool,
    last_board_refresh: Mutex<Option<Instant>>,
    last_db_touch: Mutex<Option<Instant>>,
    last_db_persist: Mutex<Option<Instant>>,
    last_cache_hash: Mutex<Option<u64>>,
    last_db_hash: Mutex<Option<u64>>,
    sync: Mutex<SyncMeta>,
    sip_revision: AtomicU64,
}

struct Ctx {
    data_root: PathBuf,
    started: Instant,
    market: MarketClient,
    cache: funddesk_core::cache::ResearchCache,
    catalog: Arc<Mutex<Option<Vec<Fund>>>>,
    store: Option<Store>,
    redis: Option<RedisClient>,
    quotes: Arc<service::QuoteHub>,
    users: Mutex<HashMap<String, Arc<WebUser>>>,
    token_dirs: Mutex<HashMap<String, PathBuf>>,
    index_quotes: Mutex<service::IndexRefreshView>,
    index_fetch: tokio::sync::Mutex<()>,
    last_indices_refresh: Mutex<Option<Instant>>,
    last_seen: Mutex<HashMap<String, Instant>>,
    captchas: Mutex<HashMap<String, CaptchaEntry>>,
    rate: Mutex<HashMap<String, Vec<Instant>>>,
    login_fail: Mutex<HashMap<String, Vec<Instant>>>,
    internal_nonces: Mutex<HashMap<String, Instant>>,
    password_sem: tokio::sync::Semaphore,
    metrics: RefreshMetrics,
    config: Config,
    sip_clock: Arc<dyn sip_worker::SipClock>,
}

#[derive(Default)]
struct RefreshMetrics {
    durations: Mutex<VecDeque<u64>>,
    count: AtomicU64,
    active_funds: AtomicUsize,
}

impl RefreshMetrics {
    fn record(&self, millis: u64) {
        if let Ok(mut durations) = self.durations.lock() {
            durations.push_back(millis);
            while durations.len() > 512 {
                durations.pop_front();
            }
        }
        self.count.fetch_add(1, Ordering::Relaxed);
    }

    fn stats(&self) -> (u64, u64, u64) {
        let count = self.count.load(Ordering::Relaxed);
        let mut values = self
            .durations
            .lock()
            .map(|durations| durations.iter().copied().collect::<Vec<_>>())
            .unwrap_or_default();
        if values.is_empty() {
            return (count, 0, 0);
        }
        values.sort_unstable();
        let percentile = |p: f64| {
            let index = ((values.len() as f64 * p).ceil() as usize)
                .saturating_sub(1)
                .min(values.len() - 1);
            values[index]
        };
        (count, percentile(0.50), percentile(0.95))
    }
}

struct CaptchaEntry {
    code: String,
    expires: Instant,
    purpose: String,
    ip: String,
}

struct AuthSession {
    user: Arc<WebUser>,
    account: Account,
    token_hash: String,
}

struct AuthError {
    status: StatusCode,
    code: &'static str,
    message: String,
    captcha_required: bool,
    extra: Option<Value>,
}

impl AuthError {
    fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthorized",
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code,
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn too_many(message: impl Into<String>, captcha_required: bool) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: if captcha_required {
                "captcha_required"
            } else {
                "rate_limited"
            },
            message: message.into(),
            captcha_required,
            extra: None,
        }
    }

    fn registration_ip_limit(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "registration_ip_limit",
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn rate_limited_after(wait: Duration) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "rate_limited",
            message: "操作过于频繁，请稍后再试。".to_string(),
            captcha_required: false,
            extra: Some(json!({
                "retryAfter": wait.as_secs().max(1),
            })),
        }
    }

    fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "internal",
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::CONFLICT,
            code,
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code,
            message: message.into(),
            captcha_required: false,
            extra: None,
        }
    }

    fn sip_snapshot_conflict(conflict: &sip_sync::SipBoardMergeConflict) -> Self {
        let message = match conflict.reason() {
            "fund_removed" => format!(
                "本机删除了已启用自动定投的基金 {}；删除无法用定投底稿表达，请先在移动端停止该基金的定投计划，或选择“以云端为准”。",
                conflict.fund_code()
            ),
            _ => format!(
                "基金 {} 已启用自动定投，本机修改不能直接覆盖其持仓；可选择“以本机为准”把本机份额与成本登记为定投底稿，或在移动端计划详情里“校准总持仓”。",
                conflict.fund_code()
            ),
        };
        Self {
            status: StatusCode::CONFLICT,
            code: conflict.code(),
            message,
            captcha_required: false,
            extra: Some(json!({
                "fundCode": conflict.fund_code(),
                "reason": conflict.reason(),
            })),
        }
    }
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let mut body = json!({
            "code": self.code,
            "message": self.message,
            "captchaRequired": self.captcha_required,
        });
        if let (Some(Value::Object(extra)), Some(object)) = (self.extra, body.as_object_mut()) {
            for (key, value) in extra {
                object.insert(key, value);
            }
        }
        (self.status, Json(body)).into_response()
    }
}

impl Ctx {
    fn account_key(user_id: u64) -> String {
        format!("u:{user_id}")
    }

    async fn account_user(&self, account: &Account) -> Result<Arc<WebUser>, String> {
        let key = Self::account_key(account.id);
        if let Some(user) = self
            .users
            .lock()
            .ok()
            .and_then(|users| users.get(&key).cloned())
        {
            user.must_change_password
                .store(account.must_change_password, Ordering::Relaxed);
            return Ok(user);
        }
        let directory = self
            .data_root
            .join("users")
            .join(user_directory_name(&account.board_key));
        let disk_board = if workspace_is_unsynced(&directory) {
            match read_unsynced_board(&directory) {
                Some(board) => Some(board),
                None => {
                    // 标记存在但磁盘看板不可读：回退到云端版本并清掉失效标记，
                    // 否则之后每次同步都会误报版本冲突。
                    let _ = std::fs::remove_file(marker_path(&directory));
                    None
                }
            }
        } else {
            None
        };
        let keep_disk = disk_board.is_some();
        let loaded = match disk_board {
            Some(board) => Some(board),
            None => self.hydrate_board(&account.board_key, &directory).await,
        };
        let mut state = AppState::open_with(
            directory.clone(),
            self.market.clone(),
            self.cache.clone(),
            self.catalog.clone(),
        );
        state.save_on_refresh = false;
        state.quote_hub = Some(self.quotes.clone());
        let user = Arc::new(WebUser {
            state,
            key: key.clone(),
            user_id: Some(account.id),
            board_key: account.board_key.clone(),
            dirty: AtomicBool::new(keep_disk),
            sync_lock: tokio::sync::Mutex::new(()),
            must_change_password: AtomicBool::new(account.must_change_password),
            last_board_refresh: Mutex::default(),
            last_db_touch: Mutex::default(),
            last_db_persist: Mutex::default(),
            last_cache_hash: Mutex::default(),
            last_db_hash: Mutex::default(),
            sync: Mutex::new(SyncMeta {
                version: account.board_version,
                synced_at: account.last_sync_at.clone(),
                last_sync_hash: account.last_sync_hash.clone(),
            }),
            sip_revision: AtomicU64::new(0),
        });
        if let Some(board) = loaded.as_deref() {
            seed_user_hashes(&user, board);
        }
        self.users
            .lock()
            .map_err(|_| "用户表锁定失败".to_string())?
            .insert(key, user.clone());
        Ok(user)
    }

    fn cached_account(&self, user_id: u64) -> Option<Arc<WebUser>> {
        self.users
            .lock()
            .ok()
            .and_then(|users| users.get(&Self::account_key(user_id)).cloned())
    }

    fn make_room_for_loaded_user(&self) {
        let oldest = self.last_seen.lock().ok().and_then(|seen| {
            seen.iter()
                .min_by_key(|(_, at)| **at)
                .map(|(key, _)| key.clone())
        });
        let Some(oldest) = oldest else {
            return;
        };
        if let Ok(mut users) = self.users.lock() {
            if users.len() >= MAX_LOADED_USERS {
                users.remove(&oldest);
            }
        }
    }

    async fn auth_user(&self, headers: &HeaderMap) -> Result<AuthSession, AuthError> {
        let token =
            auth::cookie_token(headers).ok_or_else(|| AuthError::unauthorized("请先登录。"))?;
        let token_hash = auth::token_hash(&token);
        let store = self
            .store
            .as_ref()
            .ok_or_else(|| AuthError::internal("账号服务未配置数据库。"))?
            .clone();
        let lookup_hash = token_hash.clone();
        let lookup = tokio::task::spawn_blocking(move || store.auth_lookup(&lookup_hash))
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?
            .map_err(AuthError::internal)?;
        let AuthLookup {
            session,
            account,
            device_disabled,
            sip_revision,
        } = match lookup {
            Some(found) => found,
            None => {
                // 合并查询未命中时，区分“会话不存在”与“账号记录缺失”，保持原有错误文案。
                let store = self.store.as_ref().unwrap().clone();
                let lookup_hash = token_hash.clone();
                let has_session =
                    tokio::task::spawn_blocking(move || store.session_by_hash(&lookup_hash))
                        .await
                        .map_err(|error| AuthError::internal(error.to_string()))?
                        .map_err(AuthError::internal)?
                        .is_some();
                return Err(if has_session {
                    AuthError::unauthorized("账号不存在。")
                } else {
                    AuthError::unauthorized("登录已过期，请重新登录。")
                });
            }
        };
        if account.status != 1 {
            return Err(AuthError::forbidden(
                "account_disabled",
                "账号已停用，请联系管理员。",
            ));
        }
        let device_info = auth::device_info_from_headers(headers).ok_or_else(|| {
            AuthError::bad_request("device_required", "请刷新页面或重新打开应用后再试。")
        })?;
        let disabled = if session.device_hash.is_empty() {
            let store = self.store.as_ref().unwrap().clone();
            let lookup_hash = device_info.hash.clone();
            tokio::task::spawn_blocking(move || store.device_disabled(&lookup_hash))
                .await
                .map_err(|error| AuthError::internal(error.to_string()))?
                .map_err(AuthError::internal)?
        } else {
            device_disabled
        };
        if disabled {
            return Err(AuthError::forbidden(
                "device_disabled",
                "该设备已被停用，请联系管理员。",
            ));
        }
        if session.device_hash.is_empty() {
            let store = self.store.as_ref().unwrap().clone();
            let session_id = session.id;
            let user_id = account.id;
            let device_info = device_info.clone();
            if let Err(error) = tokio::task::spawn_blocking(move || {
                store.set_session_device(session_id, &device_info.hash)?;
                store.record_device(user_id, &device_info)
            })
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?
            {
                eprintln!("旧会话补记设备标识失败：{error}");
            }
        }
        let user = self
            .account_user(&account)
            .await
            .map_err(AuthError::internal)?;
        if let Ok(mut sync) = user.sync.lock() {
            sync.version = account.board_version;
            sync.synced_at = account.last_sync_at.clone();
            sync.last_sync_hash = account.last_sync_hash.clone();
        }
        self.refresh_sip_cached_board(&user, account.id, sip_revision)
            .await;
        self.touch(&user, Some(session.id));
        Ok(AuthSession {
            user,
            account,
            token_hash,
        })
    }

    async fn refresh_sip_cached_board(&self, user: &Arc<WebUser>, user_id: u64, revision: u64) {
        if user.sip_revision.load(Ordering::Relaxed) == revision
            || user.dirty.load(Ordering::Relaxed)
        {
            return;
        }
        let Some(store) = self.store.clone() else {
            return;
        };
        let user = user.clone();
        let result = tokio::task::spawn_blocking(move || {
            sip_cache::refresh_user_board(&store, &user, user_id, revision)
        })
        .await;
        match result {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!(
                "FundDesk SIP 看板缓存刷新失败：{}",
                sip_worker::sanitize_log_text(&error)
            ),
            Err(error) => eprintln!(
                "FundDesk SIP 看板缓存任务失败：{}",
                sip_worker::sanitize_log_text(&error.to_string())
            ),
        }
    }

    async fn hash_password_slow(&self, password: String) -> Result<String, String> {
        let _permit = self
            .password_sem
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        tokio::task::spawn_blocking(move || auth::hash_password(&password))
            .await
            .map_err(|error| error.to_string())?
    }

    async fn verify_password_slow(&self, hash: String, password: String) -> Result<bool, String> {
        let _permit = self
            .password_sem
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        tokio::task::spawn_blocking(move || auth::verify_password(&hash, &password))
            .await
            .map_err(|error| error.to_string())
    }

    fn allow(&self, key: &str, limit: usize, window: Duration) -> bool {
        self.allow_with_wait(key, limit, window).is_ok()
    }

    fn allow_with_wait(&self, key: &str, limit: usize, window: Duration) -> Result<(), Duration> {
        let Ok(mut hits) = self.rate.lock() else {
            return Ok(());
        };
        let now = Instant::now();
        let entries = hits.entry(key.to_string()).or_default();
        entries.retain(|at| now.duration_since(*at) < window);
        if entries.len() >= limit {
            let wait = entries
                .first()
                .map(|at| window.saturating_sub(now.duration_since(*at)))
                .unwrap_or(window);
            return Err(wait.max(Duration::from_secs(1)));
        }
        entries.push(now);
        if hits.len() > 5000 {
            hits.retain(|_, values| {
                values
                    .last()
                    .is_some_and(|at| now.duration_since(*at) < window)
            });
        }
        Ok(())
    }

    fn login_failure_count(&self, key: &str) -> usize {
        let Ok(mut entries) = self.login_fail.lock() else {
            return 0;
        };
        let now = Instant::now();
        let values = entries.entry(key.to_string()).or_default();
        values.retain(|at| now.duration_since(*at) < Duration::from_secs(15 * 60));
        let count = values.len();
        if entries.len() > 5000 {
            entries.retain(|_, values| {
                values
                    .last()
                    .is_some_and(|at| now.duration_since(*at) < Duration::from_secs(15 * 60))
            });
        }
        count
    }

    fn note_login_failure(&self, key: &str) -> usize {
        let Ok(mut entries) = self.login_fail.lock() else {
            return 0;
        };
        let now = Instant::now();
        let values = entries.entry(key.to_string()).or_default();
        values.retain(|at| now.duration_since(*at) < Duration::from_secs(15 * 60));
        values.push(now);
        let count = values.len();
        if entries.len() > 5000 {
            entries.retain(|_, values| {
                values
                    .last()
                    .is_some_and(|at| now.duration_since(*at) < Duration::from_secs(15 * 60))
            });
        }
        count
    }

    fn clear_login_failures(&self, key: &str) {
        if let Ok(mut entries) = self.login_fail.lock() {
            entries.remove(key);
        }
    }

    fn issue_captcha(&self, purpose: &str, ip: &str) -> (String, String) {
        let code = captcha::random_code();
        let ticket = auth::new_ticket();
        if let Ok(mut captchas) = self.captchas.lock() {
            let now = Instant::now();
            captchas.retain(|_, entry| entry.expires > now);
            captchas.insert(
                ticket.clone(),
                CaptchaEntry {
                    code: code.clone(),
                    expires: now + Duration::from_secs(300),
                    purpose: purpose.to_string(),
                    ip: ip.to_string(),
                },
            );
        }
        (ticket, code)
    }

    fn verify_captcha(&self, ticket: &str, code: &str, purpose: &str, ip: &str) -> bool {
        let Ok(mut captchas) = self.captchas.lock() else {
            return false;
        };
        let Some(entry) = captchas.remove(ticket) else {
            return false;
        };
        entry.expires > Instant::now()
            && entry.purpose == purpose
            && entry.ip == ip
            && entry.code.eq_ignore_ascii_case(code.trim())
    }

    async fn user(&self, token: &str) -> Option<Arc<WebUser>> {
        let hash = auth::token_hash(token);
        let key = format!("t:{hash}");
        if let Some(user) = self.users.lock().ok()?.get(&key) {
            return Some(user.clone());
        }
        let directory = self.token_dirs.lock().ok()?.get(&hash)?.clone();
        let loaded = self.hydrate_board(&hash, &directory).await;
        let mut state = AppState::open_with(
            directory.clone(),
            self.market.clone(),
            self.cache.clone(),
            self.catalog.clone(),
        );
        state.save_on_refresh = false;
        state.quote_hub = Some(self.quotes.clone());
        let user = Arc::new(WebUser {
            state,
            key,
            user_id: None,
            board_key: hash.clone(),
            dirty: AtomicBool::new(false),
            sync_lock: tokio::sync::Mutex::new(()),
            must_change_password: AtomicBool::new(false),
            last_board_refresh: Mutex::default(),
            last_db_touch: Mutex::default(),
            last_db_persist: Mutex::default(),
            last_cache_hash: Mutex::default(),
            last_db_hash: Mutex::default(),
            sync: Mutex::default(),
            sip_revision: AtomicU64::new(0),
        });
        if let Some(board) = loaded.as_deref() {
            seed_user_hashes(&user, board);
        }
        self.make_room_for_loaded_user();
        self.users
            .lock()
            .ok()?
            .insert(format!("t:{hash}"), user.clone());
        Some(user)
    }

    async fn hydrate_board(&self, hash: &str, directory: &Path) -> Option<String> {
        if let Some(store) = &self.store {
            let store = store.clone();
            let hash = hash.to_string();
            if let Ok(files) = tokio::task::spawn_blocking(move || store.load_files(&hash)).await {
                if let Ok(files) = files {
                    for (name, content) in files {
                        if USER_FILES.contains(&name.as_str()) {
                            let _ = std::fs::write(directory.join(name), content);
                        } else if name == LEGACY_FUTURES_FILE
                            && !directory.join("futures-watchlist.json").exists()
                        {
                            let _ =
                                std::fs::write(directory.join("futures-watchlist.json"), content);
                        }
                    }
                }
            }
        }
        let key = format!("funddesk:board:{hash}");
        // 优先读 MySQL（持久化源），Redis 只作为加速层：一份过期的空缓存不能
        // 掩盖 MySQL 里的完整看板。
        let mut board = if let Some(store) = &self.store {
            let store = store.clone();
            let hash = hash.to_string();
            tokio::task::spawn_blocking(move || store.load_board(&hash))
                .await
                .ok()
                .and_then(|result| result.ok())
                .flatten()
        } else {
            None
        };
        if board.is_none() {
            if let Some(redis) = &self.redis {
                board = redis.get(&key).await;
            }
        }
        if let Some(board) = board.filter(|value| !value.trim().is_empty()) {
            write_board_file(directory, &board);
            if let Some(redis) = &self.redis {
                let _ = redis.set_ex(&key, &board, 3600).await;
            }
            return Some(board);
        }
        let path = directory.join("board.json");
        if let Ok(board) = std::fs::read_to_string(&path) {
            self.store_board(hash, &board, directory).await;
            return Some(board);
        }
        None
    }

    async fn store_board(&self, hash: &str, board: &str, directory: &Path) {
        self.cache_board(hash, board).await;
        self.save_board(hash, board, directory).await;
    }

    async fn cache_board(&self, hash: &str, board: &str) {
        if let Some(redis) = &self.redis {
            let _ = redis
                .set_ex(&format!("funddesk:board:{hash}"), board, 3600)
                .await;
        }
    }

    async fn save_board(&self, hash: &str, board: &str, directory: &Path) {
        if let Some(store) = &self.store {
            let store = store.clone();
            let hash = hash.to_string();
            let board = board.to_string();
            let directory = directory.to_path_buf();
            if let Ok(Err(error)) = tokio::task::spawn_blocking(move || {
                store.save(&hash, &board)?;
                for name in USER_FILES {
                    if let Ok(content) = std::fs::read_to_string(directory.join(name)) {
                        store.save_file(&hash, name, &content)?;
                    }
                }
                Ok::<(), String>(())
            })
            .await
            {
                eprintln!("MySQL 保存看板失败：{error}");
            }
        }
    }

    fn touch(&self, user: &WebUser, session_id: Option<u64>) {
        if let Ok(mut seen) = self.last_seen.lock() {
            seen.insert(user.key.clone(), Instant::now());
        }
        if let Ok(mut touched) = user.last_db_touch.lock() {
            let due = touched.is_none_or(|at| at.elapsed() >= Duration::from_secs(300));
            if due {
                *touched = Some(Instant::now());
                if let Some(store) = &self.store {
                    let store = store.clone();
                    let hash = user.board_key.clone();
                    tokio::task::spawn_blocking(move || {
                        store.touch(&hash);
                        if let Some(session_id) = session_id {
                            store.touch_session(session_id, SESSION_DAYS);
                        }
                    });
                }
            }
        }
    }

    async fn create_user(&self, token: &str) -> Result<Arc<WebUser>, String> {
        if !valid_token(token) {
            return Err("访问令牌格式无效。".to_string());
        }
        let hash = auth::token_hash(token);
        if let Some(user) = self.user(token).await {
            return Ok(user);
        }
        let (exists, full) = {
            let dirs = self
                .token_dirs
                .lock()
                .map_err(|_| "用户表锁定失败".to_string())?;
            (dirs.contains_key(&hash), dirs.len() >= MAX_USERS)
        };
        if exists {
            return self
                .user(token)
                .await
                .ok_or_else(|| "用户加载失败".to_string());
        }
        if full {
            let evicted = self
                .store
                .as_ref()
                .and_then(|store| store.evict_one_empty(128).ok().flatten());
            let Some(evicted) = evicted else {
                return Err("测试实例用户数量已达上限。".to_string());
            };
            if let Ok(mut dirs) = self.token_dirs.lock() {
                dirs.remove(&evicted);
            }
            if let Ok(mut users) = self.users.lock() {
                users.remove(&evicted);
            }
            let _ = std::fs::remove_dir_all(
                self.data_root
                    .join("users")
                    .join(user_directory_name(&evicted)),
            );
        }
        let directory = self
            .data_root
            .join("users")
            .join(user_directory_name(&hash));
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("创建用户目录失败：{error}"))?;
        let empty = serde_json::to_string(&funddesk_core::model::Board::default())
            .unwrap_or_else(|_| "{}".to_string());
        write_board_file(&directory, &empty);
        self.store_board(&hash, &empty, &directory).await;
        if self.store.is_none() {
            let token_path = directory.join("token.txt");
            std::fs::write(&token_path, token)
                .map_err(|error| format!("写入用户令牌失败：{error}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ =
                    std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600));
            }
        }
        let mut state = AppState::open_with(
            directory.clone(),
            self.market.clone(),
            self.cache.clone(),
            self.catalog.clone(),
        );
        state.save_on_refresh = false;
        state.quote_hub = Some(self.quotes.clone());
        let user = Arc::new(WebUser {
            state,
            key: format!("t:{hash}"),
            user_id: None,
            board_key: hash.clone(),
            dirty: AtomicBool::new(false),
            sync_lock: tokio::sync::Mutex::new(()),
            must_change_password: AtomicBool::new(false),
            last_board_refresh: Mutex::default(),
            last_db_touch: Mutex::default(),
            last_db_persist: Mutex::default(),
            last_cache_hash: Mutex::default(),
            last_db_hash: Mutex::default(),
            sync: Mutex::default(),
            sip_revision: AtomicU64::new(0),
        });
        seed_user_hashes(&user, &empty);
        self.users
            .lock()
            .map_err(|_| "用户表锁定失败".to_string())?
            .insert(format!("t:{hash}"), user.clone());
        self.token_dirs
            .lock()
            .map_err(|_| "用户表锁定失败".to_string())?
            .insert(hash, directory);
        Ok(user)
    }
}

fn valid_token(token: &str) -> bool {
    (10..=64).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn user_directory_name(hash: &str) -> String {
    hash[..32].to_string()
}

fn write_board_file(directory: &Path, board: &str) {
    if std::fs::create_dir_all(directory).is_err() {
        return;
    }
    let path = directory.join("board.json");
    let temp = directory.join("board.json.remote.tmp");
    if std::fs::write(&temp, board).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

fn marker_path(directory: &Path) -> PathBuf {
    directory.join(UNSYNCED_MARKER)
}

fn mark_workspace_unsynced(user: &WebUser, base_version: u64) {
    let directory = user.state.storage.directory();
    let _ = std::fs::create_dir_all(directory);
    let path = marker_path(directory);
    // 保留首次未同步时的云端版本，后续编辑不覆盖，避免漏掉其他设备的新版本。
    if path.exists() {
        return;
    }
    let _ = std::fs::write(&path, base_version.to_string());
}

fn clear_workspace_unsynced(user: &WebUser) {
    let _ = std::fs::remove_file(marker_path(user.state.storage.directory()));
}

fn mark_workspace_synced(user: &WebUser) {
    user.dirty.store(false, Ordering::Relaxed);
    clear_workspace_unsynced(user);
}

fn workspace_is_unsynced(directory: &Path) -> bool {
    marker_path(directory).is_file()
}

fn workspace_base_version(directory: &Path) -> Option<u64> {
    std::fs::read_to_string(marker_path(directory))
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

fn read_unsynced_board(directory: &Path) -> Option<String> {
    let board = std::fs::read_to_string(directory.join("board.json")).ok()?;
    if board.trim().is_empty() {
        return None;
    }
    serde_json::from_str::<Board>(&board).ok()?;
    Some(board)
}

#[derive(Deserialize)]
struct InvokeReq {
    cmd: String,
    #[serde(default)]
    args: Value,
}

#[derive(Deserialize)]
struct RefreshArgs {
    refresh: bool,
}

#[derive(Deserialize)]
struct LogFrontendArgs {
    entries: Vec<funddesk_core::storage::FrontendLogEntry>,
}

#[derive(Deserialize)]
struct IndexArgs {
    index: String,
}

#[derive(Deserialize)]
struct IndexHistoryArgs {
    index: String,
    months: u32,
    force: bool,
}

#[derive(Deserialize)]
struct SearchArgs {
    keyword: String,
}

#[derive(Deserialize)]
struct AddFundArgs {
    code: String,
    group: Option<String>,
}

#[derive(Deserialize)]
struct SetHoldingArgs {
    code: String,
    shares: Option<f64>,
    cost: Option<f64>,
}

#[derive(Deserialize)]
struct SettingsArgs {
    theme: String,
    interval: i32,
}

#[derive(Deserialize)]
struct MenuBarArgs {
    visible: bool,
    items: Vec<String>,
}

#[derive(Deserialize)]
struct CodeArgs {
    code: String,
}

#[derive(Deserialize)]
struct CodeForceArgs {
    code: String,
    force: Option<bool>,
}

#[derive(Deserialize)]
struct RedIndexArgs {
    force: bool,
}

#[derive(Deserialize)]
struct ColumnsArgs {
    columns: Vec<String>,
}

#[derive(Deserialize)]
struct MoveFundArgs {
    code: String,
    target: String,
    after: bool,
    visible: Vec<String>,
}

#[derive(Deserialize)]
struct GroupsArgs {
    code: String,
    groups: Vec<String>,
}

#[derive(Deserialize)]
struct MoveTabArgs {
    source: String,
    target: String,
}

#[derive(Deserialize)]
struct StockArgs {
    symbol: String,
    range: Option<StockHistoryRange>,
}

#[derive(Deserialize)]
struct SymbolArgs {
    symbol: String,
}

#[derive(Deserialize)]
struct AddFuturesArgs {
    symbol: String,
    title: String,
}

#[derive(Deserialize)]
struct OrderArgs {
    order: Vec<String>,
}

#[derive(Deserialize)]
struct MarketArgs {
    category: String,
    period: String,
}

#[derive(Deserialize)]
struct ImportArgs {
    rows: Vec<HoldingsImportRow>,
    overwrite: bool,
}

#[derive(Deserialize)]
struct TextArgs {
    text: String,
}

#[derive(Deserialize)]
struct BackupDataArgs {
    portable: bool,
}

#[derive(Serialize)]
struct TrendView {
    #[serde(flatten)]
    trend: IndexTrendData,
    session: IndexTradingSession,
}

#[tokio::main]
async fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = sip_worker::run_cli_if_requested(&raw_args).await {
        std::process::exit(code);
    }
    let mut port: u16 = 8788;
    let mut host = "0.0.0.0".to_string();
    let mut data: Option<PathBuf> = None;
    let mut dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dist");
    let mut token: Option<String> = None;
    let mut args = raw_args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--host" => {
                if let Some(value) = args.next() {
                    host = value;
                }
            }
            "--port" => {
                port = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(port)
            }
            "--data" => data = args.next().map(PathBuf::from),
            "--dist" => dist = args.next().map(PathBuf::from).unwrap_or(dist),
            "--token" => token = args.next(),
            other => eprintln!("忽略未知参数：{other}"),
        }
    }

    let config = Config::from_env();
    let directory = data.unwrap_or_else(default_web_dir);
    seed_if_empty(&directory);
    let sources = Sources::from_json(include_str!(
        "../../../src-tauri/resources/data-sources.json"
    ))
    .expect("内置数据源配置无效");
    let market = MarketClient::with_sources(sources).expect("创建行情客户端");
    let cache = funddesk_core::cache::ResearchCache::new(&directory);
    let catalog = Arc::new(Mutex::new(None));
    let quotes = Arc::new(service::QuoteHub::new(
        market.clone(),
        service::QuoteHubConfig::default(),
    ));
    let store = match env_value("FUNDDESK_MYSQL_URL") {
        Some(url) => match Store::connect(&url) {
            Ok(store) => Some(store),
            Err(error) => {
                eprintln!("MySQL 连接失败，回退到文件存储：{error}");
                None
            }
        },
        None => {
            eprintln!("未读取到 FUNDDESK_MYSQL_URL");
            None
        }
    };
    if let Some(store) = &store {
        if let Err(error) = store.ensure_schema() {
            eprintln!("账号表初始化失败：{error}");
        }
        if let Err(error) = store.ensure_setting(
            "registration_mode",
            config.registration_mode.as_str(),
            "startup",
        ) {
            eprintln!("注册方式初始化失败：{error}");
        }
        if let Err(error) = store.ensure_setting(
            sip_rollout::SIP_ROLLOUT_POLICY_SETTING,
            &config.sip_rollout_policy.to_storage_json(),
            "startup",
        ) {
            eprintln!("定投灰度策略初始化失败：{error}");
        }
        if let Err(error) = store.purge_login_logs(LOGIN_LOG_RETENTION_DAYS) {
            eprintln!("登录日志清理失败：{error}");
        }
    } else if config.auth_mode == AuthMode::Enforce {
        eprintln!("警告：未配置 FUNDDESK_MYSQL_URL，手机号账号接口将不可用。");
    }
    let redis = env_value("FUNDDESK_REDIS_URL").and_then(|url| RedisClient::from_url(&url));
    let legacy_token = token.unwrap_or_else(random_token);
    let legacy_hash = auth::token_hash(&legacy_token);
    if let Some(store) = &store {
        if let Ok(Some(board)) = store.load_board(&legacy_hash) {
            write_board_file(&directory, &board);
        }
    }
    let mut legacy_state = AppState::open_with(
        directory.clone(),
        market.clone(),
        cache.clone(),
        catalog.clone(),
    );
    legacy_state.save_on_refresh = false;
    legacy_state.quote_hub = Some(quotes.clone());
    let mut users = HashMap::new();
    let legacy_user = Arc::new(WebUser {
        state: legacy_state,
        key: format!("t:{legacy_hash}"),
        user_id: None,
        board_key: legacy_hash.clone(),
        dirty: AtomicBool::new(false),
        sync_lock: tokio::sync::Mutex::new(()),
        must_change_password: AtomicBool::new(false),
        last_board_refresh: Mutex::default(),
        last_db_touch: Mutex::default(),
        last_db_persist: Mutex::default(),
        last_cache_hash: Mutex::default(),
        last_db_hash: Mutex::default(),
        sync: Mutex::default(),
        sip_revision: AtomicU64::new(0),
    });
    if let Ok(board) = std::fs::read_to_string(directory.join("board.json")) {
        seed_user_hashes(&legacy_user, &board);
    }
    users.insert(format!("t:{legacy_hash}"), legacy_user);
    let mut token_dirs = HashMap::new();
    token_dirs.insert(legacy_hash.clone(), directory.clone());
    if let Some(store) = &store {
        if let Ok(board) = std::fs::read_to_string(directory.join("board.json")) {
            let _ = store.save(&legacy_hash, &board);
        }
        for name in USER_FILES {
            if let Ok(content) = std::fs::read_to_string(directory.join(name)) {
                let _ = store.save_file(&legacy_hash, name, &content);
            }
        }
        if let Ok(hashes) = store.hashes() {
            for hash in hashes {
                if hash.len() == 64 && hash != legacy_hash {
                    token_dirs.insert(
                        hash.clone(),
                        directory.join("users").join(user_directory_name(&hash)),
                    );
                }
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(directory.join("users")) {
        for entry in entries.flatten() {
            let user_dir = entry.path();
            if !user_dir.is_dir() {
                continue;
            }
            if let Ok(token) = std::fs::read_to_string(user_dir.join("token.txt")) {
                let token = token.trim().to_string();
                if valid_token(&token) {
                    let hash = auth::token_hash(&token);
                    if hash == legacy_hash {
                        continue;
                    }
                    token_dirs.insert(hash.clone(), user_dir.clone());
                    if let Some(store) = &store {
                        if let Ok(board) = std::fs::read_to_string(user_dir.join("board.json")) {
                            let _ = store.save(&hash, &board);
                        }
                    }
                }
            }
        }
    }
    let ctx = Arc::new(Ctx {
        data_root: directory.clone(),
        started: Instant::now(),
        market,
        cache,
        catalog,
        store,
        redis,
        quotes,
        users: Mutex::new(users),
        token_dirs: Mutex::new(token_dirs),
        index_quotes: Mutex::default(),
        index_fetch: tokio::sync::Mutex::default(),
        last_indices_refresh: Mutex::default(),
        last_seen: Mutex::default(),
        captchas: Mutex::default(),
        rate: Mutex::default(),
        login_fail: Mutex::default(),
        internal_nonces: Mutex::default(),
        password_sem: tokio::sync::Semaphore::new(4),
        metrics: RefreshMetrics::default(),
        config: config.clone(),
        sip_clock: Arc::new(sip_worker::SystemSipClock),
    });
    tokio::spawn(background(ctx.clone()));
    tokio::spawn(quote_hub_loop(ctx.clone()));
    tokio::spawn(metrics_loop(ctx.clone()));
    tokio::spawn(nav_backfill_loop(ctx.clone()));

    let index = dist.join("index.html");
    let auth_routes = Router::new()
        .route("/api/auth/config", get(auth_config))
        .route("/api/auth/captcha", get(auth_captcha))
        .route("/api/auth/register", post(auth_register))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/auth/logout-all", post(auth_logout_all))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/password", post(auth_password))
        .layer(DefaultBodyLimit::max(AUTH_REQUEST_MAX_BYTES));
    let sync_routes = sync_routes();
    let community_routes = Router::new()
        .route("/api/community/qr", get(community_qr_info))
        .route("/api/community/qr/image", get(community_qr_image));
    let sip_routes =
        sip_api::routes().layer(DefaultBodyLimit::max(sip_api::SIP_API_REQUEST_MAX_BYTES));
    let api_routes = Router::new()
        .merge(auth_routes)
        .merge(sync_routes)
        .merge(community_routes)
        .merge(sip_routes)
        .route("/api/session", post(session))
        .route(
            "/api/invoke",
            post(invoke).layer(DefaultBodyLimit::max(INVOKE_REQUEST_MAX_BYTES)),
        )
        .route("/api", any(api_not_found))
        .route("/api/{*path}", any(api_not_found))
        .layer(middleware::from_fn(api_security_headers));
    let app = Router::new()
        .route("/healthz", get(health))
        .merge(api_routes)
        .with_state(ctx.clone())
        .fallback_service(ServeDir::new(dist.clone()).fallback(ServeFile::new(index)));

    if config.internal_port > 0 {
        let internal = Router::new()
            .route("/internal/admin/reset-password", post(admin_reset_password))
            .route(
                "/internal/admin/revoke-sessions",
                post(admin_revoke_sessions),
            )
            .route("/internal/admin/set-status", post(admin_set_status))
            .route("/internal/admin/delete-account", post(admin_delete_account))
            .route("/internal/admin/bind-legacy", post(admin_bind_legacy))
            .route("/internal/admin/invites", post(admin_invites))
            .route("/internal/admin/invites/create", post(admin_invite_create))
            .route("/internal/admin/invites/revoke", post(admin_invite_revoke))
            .route(
                "/internal/admin/registration-mode",
                get(admin_registration_mode).post(admin_set_registration_mode),
            )
            .route(
                "/internal/admin/sip-rollout",
                get(admin_sip_rollout)
                    .post(admin_set_sip_rollout)
                    .layer(DefaultBodyLimit::max(64 * 1024)),
            )
            .route(
                "/internal/admin/community-qr",
                get(admin_community_qr)
                    .post(admin_set_community_qr)
                    .delete(admin_delete_community_qr),
            )
            .route("/internal/admin/holdings/funds", get(admin_holding_funds))
            .route(
                "/internal/admin/holdings/fund/{code}",
                get(admin_holding_fund_detail),
            )
            .merge(crate::sip_api::admin_routes())
            .route("/internal/metrics", get(internal_metrics))
            .with_state(ctx.clone());
        let internal_port = config.internal_port;
        tokio::spawn(async move {
            let listener = match tokio::net::TcpListener::bind(("127.0.0.1", internal_port)).await {
                Ok(listener) => listener,
                Err(error) => {
                    eprintln!("内部管理接口监听失败：{error}");
                    return;
                }
            };
            println!("内部管理接口：http://127.0.0.1:{internal_port}");
            if let Err(error) = axum::serve(listener, internal).await {
                eprintln!("内部管理接口退出：{error}");
            }
        });
    }

    let listener = tokio::net::TcpListener::bind((host.as_str(), port))
        .await
        .unwrap_or_else(|error| panic!("无法监听 {port} 端口：{error}"));
    println!("FundDesk 网页桥已启动");
    println!("数据目录：{}", directory.display());
    println!("静态资源：{}", dist.display());
    println!("认证模式：{:?}", config.auth_mode);
    println!("注册方式：{}", config.registration_mode.label());
    println!(
        "定投新入口：构建开关={}，首次播种灰度模式={}",
        config.sip_entry_build_enabled,
        config.sip_rollout_policy.mode.as_str()
    );
    if config.auth_mode == AuthMode::Legacy {
        println!("本机访问：http://127.0.0.1:{port}/?token={legacy_token}");
    } else {
        println!("本机访问：http://127.0.0.1:{port}/");
    }
    axum::serve(listener, app).await.expect("网页桥运行失败");
}

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "service": "funddesk-web",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn api_not_found() -> (StatusCode, Json<Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "code": "not_found",
            "message": "接口不存在。"
        })),
    )
}

async fn api_security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

fn current_registration_mode(ctx: &Ctx) -> RegistrationMode {
    let Some(store) = &ctx.store else {
        return RegistrationMode::Closed;
    };
    match store.get_setting("registration_mode") {
        Ok(Some(setting)) => {
            RegistrationMode::parse(&setting.value).unwrap_or(RegistrationMode::Invite)
        }
        Ok(None) => ctx.config.registration_mode,
        Err(error) => {
            eprintln!("读取注册方式失败：{error}");
            RegistrationMode::Closed
        }
    }
}

async fn auth_config(State(ctx): State<Arc<Ctx>>) -> Json<Value> {
    let mode = current_registration_mode(&ctx);
    Json(json!({
        "registrationMode": mode.as_str(),
        "inviteRequired": mode == RegistrationMode::Invite,
        "registrationOpen": mode != RegistrationMode::Closed,
    }))
}

async fn session(State(ctx): State<Arc<Ctx>>) -> Result<Json<Value>, (StatusCode, String)> {
    if ctx.config.auth_mode == AuthMode::Enforce {
        return Err((
            StatusCode::GONE,
            "匿名会话已停用，请使用手机号登录。".to_string(),
        ));
    }
    let token = uuid::Uuid::new_v4().simple().to_string();
    ctx.create_user(&token)
        .await
        .map_err(|error| (StatusCode::SERVICE_UNAVAILABLE, error))?;
    Ok(Json(json!({ "token": token })))
}

fn require_store(ctx: &Ctx) -> Result<Store, AuthError> {
    ctx.store
        .clone()
        .ok_or_else(|| AuthError::internal("账号服务未配置数据库。"))
}

fn require_request(ctx: &Ctx, headers: &HeaderMap) -> Result<(), AuthError> {
    if !auth::check_origin(headers, &ctx.config.public_origin) {
        return Err(AuthError::forbidden("bad_origin", "请求来源无效。"));
    }
    let requested_with = headers
        .get("x-requested-with")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !requested_with.eq_ignore_ascii_case("funddesk") {
        return Err(AuthError::forbidden("bad_request", "请求缺少必要标识。"));
    }
    Ok(())
}

async fn load_account_sip_projections(
    ctx: &Ctx,
    user_id: u64,
) -> Result<(Vec<sip_repo::SipFundProjection>, u64), AuthError> {
    let store = require_store(ctx)?;
    let pool = store.pool();
    tokio::task::spawn_blocking(move || {
        let repository = sip_repo::SipRepository::new(pool);
        let projections = repository
            .account_projections(user_id)
            .map_err(|error| AuthError::internal(error.to_string()))?;
        let revision = repository
            .projection_revision(user_id)
            .map_err(|error| AuthError::internal(error.to_string()))?;
        Ok((projections, revision))
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
}

fn json_with_cookie(value: Value, cookie: String) -> Response {
    let mut response = Json(value).into_response();
    if let Ok(header) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, header);
    }
    response
}

fn clear_cookie_response(ctx: &Ctx, status: StatusCode) -> Response {
    let mut response = status.into_response();
    if let Ok(header) = HeaderValue::from_str(&auth::clear_cookie(ctx.config.cookie_secure)) {
        response.headers_mut().insert(header::SET_COOKIE, header);
    }
    response
}

fn user_view(account: &Account) -> Value {
    json!({
        "id": account.id,
        "phoneMasked": auth::mask_phone(&account.phone),
        "mustChangePassword": account.must_change_password,
        "status": account.status,
        "createdAt": account.created_at,
        "lastLoginAt": account.last_login_at,
        "lastSyncAt": account.last_sync_at,
        "consentVersion": account.consent_version,
    })
}

fn sync_view(user: &WebUser, account: &Account, snapshot_count: u64) -> Value {
    let (funds, bytes) = user
        .state
        .board
        .lock()
        .map(|board| {
            (
                board.holdings.len(),
                serde_json::to_string(&*board)
                    .map(|value| value.len())
                    .unwrap_or(account.board_bytes as usize),
            )
        })
        .unwrap_or((0, account.board_bytes as usize));
    let sync = user
        .sync
        .lock()
        .map(|sync| sync.clone())
        .unwrap_or_default();
    json!({
        "version": sync.version,
        "syncedAt": sync.synced_at,
        "syncedAtUnix": account.last_sync_at_unix,
        "dirty": user.dirty.load(Ordering::Relaxed),
        "funds": funds,
        "bytes": bytes,
        "snapshotCount": snapshot_count,
    })
}

async fn snapshot_count(ctx: &Ctx, user_id: u64) -> u64 {
    let Some(store) = ctx.store.clone() else {
        return 0;
    };
    tokio::task::spawn_blocking(move || store.snapshot_count(user_id))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(0)
}

async fn auth_payload(ctx: &Ctx, session: &AuthSession) -> Value {
    let snapshots = snapshot_count(ctx, session.account.id).await;
    json!({
        "user": user_view(&session.account),
        "sync": sync_view(&session.user, &session.account, snapshots),
        "mustChangePassword": session
            .user
            .must_change_password
            .load(Ordering::Relaxed),
    })
}

fn write_login_log(
    store: &Store,
    device: &auth::DeviceInfo,
    phone: &str,
    user_id: Option<u64>,
    result: &str,
    reason: &str,
    session_id: Option<u64>,
) {
    let entry = store::LoginLogEntry {
        user_id,
        phone: phone.chars().take(11).collect(),
        device: device.clone(),
        result: result.to_string(),
        reason: reason.to_string(),
        session_id,
    };
    if let Err(error) = store.log_login(&entry) {
        eprintln!("写入登录日志失败：{error}");
    }
}

async fn create_account_session(
    ctx: &Ctx,
    user_id: u64,
    device: &auth::DeviceInfo,
) -> Result<(String, u64), AuthError> {
    let store = require_store(ctx)?;
    let token = auth::new_token();
    let token_hash = auth::token_hash(&token);
    let device = device.clone();
    let session_id = tokio::task::spawn_blocking(move || {
        if store.active_session_count(user_id).unwrap_or(0) >= MAX_SESSIONS {
            store.revoke_oldest_session(user_id);
        }
        store.create_session(user_id, &token_hash, &device, SESSION_DAYS)
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(AuthError::internal)?;
    Ok((token, session_id))
}

#[derive(Deserialize)]
struct CaptchaQuery {
    #[serde(default)]
    purpose: String,
}

async fn auth_captcha(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Query(query): Query<CaptchaQuery>,
) -> Result<Json<Value>, AuthError> {
    let ip = auth::client_ip(&headers);
    if !ctx.allow(&format!("captcha:{ip}"), 10, Duration::from_secs(60)) {
        return Err(AuthError::too_many(
            "验证码请求过于频繁，请稍后再试。",
            false,
        ));
    }
    let purpose = if query.purpose == "register" {
        "register"
    } else {
        "login"
    };
    let (ticket, code) = ctx.issue_captcha(purpose, &ip);
    let png = captcha::render_png(&code).map_err(AuthError::internal)?;
    use base64::Engine;
    let image = base64::engine::general_purpose::STANDARD.encode(png);
    Ok(Json(json!({
        "ticket": ticket,
        "image": format!("data:image/png;base64,{image}"),
    })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterReq {
    phone: String,
    password: String,
    #[serde(default)]
    invite_code: String,
    #[serde(default)]
    captcha_ticket: String,
    #[serde(default)]
    captcha: String,
    #[serde(default)]
    consent_version: String,
}

fn registration_ip_limit_error() -> AuthError {
    AuthError::registration_ip_limit(format!(
        "当前网络最多注册 {} 个账号，请使用已有账号登录或联系管理员。",
        store::MAX_REGISTRATIONS_PER_IP
    ))
}

async fn auth_register(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<RegisterReq>,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let device_info = auth::device_info_from_headers(&headers).ok_or_else(|| {
        AuthError::bad_request("device_required", "请刷新页面或重新打开应用后再试。")
    })?;
    let phone_for_log = auth::normalize_phone(&req.phone).unwrap_or_default();
    let registration_mode = current_registration_mode(&ctx);
    if registration_mode == RegistrationMode::Closed {
        let store = require_store(&ctx)?;
        write_login_log(
            &store,
            &device_info,
            &phone_for_log,
            None,
            "registration_closed",
            "closed",
            None,
        );
        return Err(AuthError::forbidden(
            "registration_closed",
            "当前暂未开放注册。",
        ));
    }
    let ip = auth::client_ip(&headers);
    let registration_ip_hash = auth::token_hash(&ip);
    if let Err(wait) = ctx.allow_with_wait(
        &format!("register_attempt:{ip}"),
        10,
        Duration::from_secs(60),
    ) {
        let seconds = wait.as_secs().max(1);
        return Err(AuthError::too_many(
            format!("注册请求过于频繁，请 {seconds} 秒后再试。"),
            false,
        ));
    }
    let store = require_store(&ctx)?;
    if store
        .device_disabled(&device_info.hash)
        .map_err(AuthError::internal)?
    {
        write_login_log(
            &store,
            &device_info,
            &phone_for_log,
            None,
            "device_disabled",
            "device_status",
            None,
        );
        return Err(AuthError::forbidden(
            "device_disabled",
            "该设备已被停用，请联系管理员。",
        ));
    }
    if store.count_accounts().map_err(AuthError::internal)? >= MAX_USERS as u64 {
        write_login_log(
            &store,
            &device_info,
            &phone_for_log,
            None,
            "register_failed",
            "max_users",
            None,
        );
        return Err(AuthError::too_many("测试实例账号数量已达上限。", false));
    }
    let Some(phone) = auth::normalize_phone(&req.phone) else {
        write_login_log(
            &store,
            &device_info,
            &phone_for_log,
            None,
            "invalid_phone",
            "normalize",
            None,
        );
        return Err(AuthError::bad_request(
            "invalid_phone",
            "请输入有效的中国大陆手机号。",
        ));
    };
    if let Err(message) = auth::validate_password(&req.password) {
        write_login_log(
            &store,
            &device_info,
            &phone,
            None,
            "invalid_password",
            "validate",
            None,
        );
        return Err(AuthError::bad_request("invalid_password", message));
    }
    if !ctx.verify_captcha(&req.captcha_ticket, &req.captcha, "register", &ip) {
        write_login_log(
            &store,
            &device_info,
            &phone,
            None,
            "captcha_failed",
            "register",
            None,
        );
        return Err(AuthError::bad_request(
            "invalid_captcha",
            "验证码不正确或已过期，请刷新后重试。",
        ));
    }
    if !store
        .registration_ip_available(&registration_ip_hash)
        .map_err(AuthError::internal)?
    {
        write_login_log(
            &store,
            &device_info,
            &phone,
            None,
            "registration_ip_limited",
            "ip_limit",
            None,
        );
        return Err(registration_ip_limit_error());
    }
    if let Err(wait) =
        ctx.allow_with_wait(&format!("register:{ip}"), 3, Duration::from_secs(60 * 60))
    {
        let minutes = ((wait.as_secs() + 59) / 60).max(1);
        return Err(AuthError::too_many(
            format!("注册请求过于频繁，请约 {minutes} 分钟后再试。"),
            false,
        ));
    }
    let invite_required = registration_mode == RegistrationMode::Invite;
    let invite_hmac = if invite_required {
        if auth::normalize_invite(&req.invite_code).len() < 6 {
            write_login_log(
                &store,
                &device_info,
                &phone,
                None,
                "invite_invalid",
                "format",
                None,
            );
            return Err(AuthError::bad_request(
                "invalid_invite",
                "请输入 6 位邀请码。",
            ));
        }
        Some(auth::invite_hmac(&req.invite_code, &ctx.config.auth_secret))
    } else {
        None
    };
    let password_hash = ctx
        .hash_password_slow(req.password.clone())
        .await
        .map_err(AuthError::internal)?;
    let board_key = auth::token_hash(&auth::new_token());
    let empty_board = serde_json::to_string(&Board::default()).unwrap_or_else(|_| "{}".to_string());
    let consent_version = if req.consent_version.trim().is_empty() {
        CONSENT_VERSION.to_string()
    } else {
        req.consent_version.chars().take(16).collect()
    };
    let register_store = store.clone();
    let phone_for_store = phone.clone();
    let invite_for_store = invite_hmac.clone();
    let consent_for_store = consent_version.clone();
    let empty_for_store = empty_board.clone();
    let device_for_store = device_info.clone();
    let register_result = tokio::task::spawn_blocking(move || {
        register_store.register_account(
            &phone_for_store,
            &password_hash,
            &board_key,
            &consent_for_store,
            invite_for_store.as_deref(),
            &empty_for_store,
            &device_for_store,
            &registration_ip_hash,
            invite_required,
        )
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?;
    let user_id = match register_result {
        Ok(user_id) => user_id,
        Err(error) => {
            let (result, reason, auth_error) = match error {
                store::RegisterAccountError::IpLimit => (
                    "registration_ip_limited",
                    "ip_limit",
                    registration_ip_limit_error(),
                ),
                store::RegisterAccountError::Message(error) => {
                    let (result, reason) = if error.contains("已注册") {
                        ("phone_exists", "duplicate")
                    } else if error.contains("邀请码") {
                        ("invite_invalid", "unusable")
                    } else if error.contains("注册方式") || error.contains("开放注册") {
                        ("registration_changed", "mode")
                    } else {
                        ("register_failed", "store")
                    };
                    let auth_error = if error.contains("已注册") {
                        AuthError::bad_request("phone_exists", error)
                    } else if error.contains("暂未开放注册") {
                        AuthError::forbidden("registration_closed", error)
                    } else if error.contains("注册方式") {
                        AuthError::conflict("registration_changed", error)
                    } else {
                        AuthError::bad_request("register_failed", error)
                    };
                    (result, reason, auth_error)
                }
            };
            write_login_log(&store, &device_info, &phone, None, result, reason, None);
            return Err(auth_error);
        }
    };
    let (token, session_id) = create_account_session(&ctx, user_id, &device_info).await?;
    write_login_log(
        &store,
        &device_info,
        &phone,
        Some(user_id),
        "registered",
        "register",
        Some(session_id),
    );
    let account = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号创建后读取失败。"))?;
    let user = ctx
        .account_user(&account)
        .await
        .map_err(AuthError::internal)?;
    let session = AuthSession {
        user,
        account,
        token_hash: auth::token_hash(&token),
    };
    let payload = auth_payload(&ctx, &session).await;
    Ok(json_with_cookie(
        payload,
        auth::session_cookie(&token, SESSION_DAYS, ctx.config.cookie_secure),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginReq {
    phone: String,
    password: String,
    #[serde(default)]
    captcha_ticket: String,
    #[serde(default)]
    captcha: String,
}

async fn auth_login(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let device_info = auth::device_info_from_headers(&headers).ok_or_else(|| {
        AuthError::bad_request("device_required", "请刷新页面或重新打开应用后再试。")
    })?;
    let ip = auth::client_ip(&headers);
    if !ctx.allow(&format!("login:{ip}"), 30, Duration::from_secs(60)) {
        return Err(AuthError::too_many("登录请求过于频繁，请稍后再试。", false));
    }
    let store = require_store(&ctx)?;
    let Some(phone) = auth::normalize_phone(&req.phone) else {
        write_login_log(
            &store,
            &device_info,
            &req.phone,
            None,
            "invalid_phone",
            "normalize",
            None,
        );
        return Err(AuthError::bad_request(
            "invalid_phone",
            "请输入有效的中国大陆手机号。",
        ));
    };
    if req.password.is_empty() {
        write_login_log(
            &store,
            &device_info,
            &phone,
            None,
            "invalid_password",
            "empty",
            None,
        );
        return Err(AuthError::bad_request("invalid_password", "请输入密码。"));
    }
    let account = store
        .account_by_phone(&phone)
        .map_err(AuthError::internal)?;
    if store
        .device_disabled(&device_info.hash)
        .map_err(AuthError::internal)?
    {
        write_login_log(
            &store,
            &device_info,
            &phone,
            account.as_ref().map(|account| account.id),
            "device_disabled",
            "device_status",
            None,
        );
        return Err(AuthError::forbidden(
            "device_disabled",
            "该设备已被停用，请联系管理员。",
        ));
    }
    let fail_key = format!("{phone}|{ip}");
    let failures = ctx.login_failure_count(&fail_key);
    let captcha_required = failures >= 3
        || account
            .as_ref()
            .is_some_and(|account| account.failed_attempts >= 3);
    if captcha_required && !ctx.verify_captcha(&req.captcha_ticket, &req.captcha, "login", &ip) {
        write_login_log(
            &store,
            &device_info,
            &phone,
            account.as_ref().map(|account| account.id),
            "captcha_failed",
            "login",
            None,
        );
        return Err(AuthError {
            status: StatusCode::UNAUTHORIZED,
            code: "captcha_required",
            message: "请输入正确的验证码。".to_string(),
            captcha_required: true,
            extra: None,
        });
    }
    let locked = account.as_ref().is_some_and(|account| account.locked);
    if locked {
        let until = account
            .as_ref()
            .and_then(|account| account.locked_until.clone())
            .unwrap_or_default();
        write_login_log(
            &store,
            &device_info,
            &phone,
            account.as_ref().map(|account| account.id),
            "locked",
            "failed_attempts",
            None,
        );
        return Err(AuthError::too_many(
            if until.is_empty() {
                "尝试次数过多，请 15 分钟后再试。".to_string()
            } else {
                format!("尝试次数过多，请于 {until} 后重试。")
            },
            true,
        ));
    }
    let password_ok = if let Some(account) = &account {
        ctx.verify_password_slow(account.password_hash.clone(), req.password.clone())
            .await
            .map_err(AuthError::internal)?
    } else {
        let hash = auth::dummy_hash().to_string();
        let _ = ctx
            .verify_password_slow(hash, req.password.clone())
            .await
            .map_err(AuthError::internal)?;
        false
    };
    let Some(account) = account else {
        let count = ctx.note_login_failure(&fail_key);
        write_login_log(
            &store,
            &device_info,
            &phone,
            None,
            "bad_credentials",
            "unknown_phone",
            None,
        );
        return Err(AuthError {
            status: StatusCode::UNAUTHORIZED,
            code: if count >= 3 {
                "captcha_required"
            } else {
                "bad_credentials"
            },
            message: "手机号或密码不正确。".to_string(),
            captcha_required: count >= 3,
            extra: None,
        });
    };
    if !password_ok {
        store.record_login_failure(account.id);
        let count = ctx.note_login_failure(&fail_key);
        write_login_log(
            &store,
            &device_info,
            &phone,
            Some(account.id),
            "bad_credentials",
            "wrong_password",
            None,
        );
        return Err(AuthError {
            status: StatusCode::UNAUTHORIZED,
            code: if count >= 3 {
                "captcha_required"
            } else {
                "bad_credentials"
            },
            message: "手机号或密码不正确。".to_string(),
            captcha_required: count >= 3,
            extra: None,
        });
    }
    if account.temp_password_expired {
        write_login_log(
            &store,
            &device_info,
            &phone,
            Some(account.id),
            "temp_password_expired",
            "temp_password",
            None,
        );
        return Err(AuthError::bad_request(
            "temp_password_expired",
            "临时密码已过期，请联系管理员重新重置。",
        ));
    }
    if account.status != 1 {
        let _ = store.record_device(account.id, &device_info);
        write_login_log(
            &store,
            &device_info,
            &phone,
            Some(account.id),
            "account_disabled",
            "account_status",
            None,
        );
        return Err(AuthError::forbidden(
            "account_disabled",
            "账号已停用，请联系管理员。",
        ));
    }
    ctx.clear_login_failures(&fail_key);
    store.record_login_success(account.id, &device_info.ip_hash);
    store
        .record_device(account.id, &device_info)
        .map_err(AuthError::internal)?;
    let (token, session_id) = create_account_session(&ctx, account.id, &device_info).await?;
    write_login_log(
        &store,
        &device_info,
        &phone,
        Some(account.id),
        "success",
        "password",
        Some(session_id),
    );
    let account = store
        .account_by_id(account.id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    let user = ctx
        .account_user(&account)
        .await
        .map_err(AuthError::internal)?;
    let session = AuthSession {
        user,
        account,
        token_hash: auth::token_hash(&token),
    };
    let payload = auth_payload(&ctx, &session).await;
    Ok(json_with_cookie(
        payload,
        auth::session_cookie(&token, SESSION_DAYS, ctx.config.cookie_secure),
    ))
}

async fn auth_me(State(ctx): State<Arc<Ctx>>, headers: HeaderMap) -> Result<Response, AuthError> {
    let session = ctx.auth_user(&headers).await?;
    Ok(Json(auth_payload(&ctx, &session).await).into_response())
}

async fn auth_logout(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    if let Some(token) = auth::cookie_token(&headers) {
        if let Some(store) = ctx.store.clone() {
            let hash = auth::token_hash(&token);
            tokio::task::spawn_blocking(move || store.revoke_session(&hash));
        }
    }
    Ok(clear_cookie_response(&ctx, StatusCode::NO_CONTENT))
}

async fn auth_logout_all(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let session = ctx.auth_user(&headers).await?;
    if let Some(store) = ctx.store.clone() {
        let user_id = session.account.id;
        tokio::task::spawn_blocking(move || store.revoke_all_sessions(user_id));
    }
    Ok(clear_cookie_response(&ctx, StatusCode::NO_CONTENT))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PasswordReq {
    current_password: String,
    new_password: String,
}

async fn auth_password(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<PasswordReq>,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let session = ctx.auth_user(&headers).await?;
    let store = require_store(&ctx)?;
    if req.new_password == req.current_password {
        return Err(AuthError::bad_request(
            "same_password",
            "新密码不能与当前密码相同。",
        ));
    }
    if !ctx
        .verify_password_slow(session.account.password_hash.clone(), req.current_password)
        .await
        .map_err(AuthError::internal)?
    {
        return Err(AuthError::bad_request("bad_password", "当前密码不正确。"));
    }
    auth::validate_password(&req.new_password)
        .map_err(|message| AuthError::bad_request("invalid_password", message))?;
    let new_hash = ctx
        .hash_password_slow(req.new_password)
        .await
        .map_err(AuthError::internal)?;
    let user_id = session.account.id;
    let hash_for_store = new_hash.clone();
    let token_hash = session.token_hash.clone();
    tokio::task::spawn_blocking(move || {
        store.update_password(user_id, &hash_for_store, false, None)?;
        store.revoke_other_sessions(user_id, &token_hash);
        Ok::<(), String>(())
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(AuthError::internal)?;
    session
        .user
        .must_change_password
        .store(false, Ordering::Relaxed);
    let account = ctx
        .store
        .as_ref()
        .unwrap()
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    let session = AuthSession { account, ..session };
    Ok(Json(auth_payload(&ctx, &session).await).into_response())
}

#[derive(Serialize, Deserialize)]
struct SyncEnvelope {
    format: String,
    board: Board,
    #[serde(default)]
    files: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sip: Option<Value>,
}

fn read_user_files(user: &WebUser) -> HashMap<String, String> {
    let directory = user.state.storage.directory();
    let mut files = HashMap::new();
    for name in USER_FILES {
        if let Ok(content) = std::fs::read_to_string(directory.join(name)) {
            if !content.trim().is_empty() {
                files.insert(name.to_string(), content);
            }
        }
    }
    if !files.contains_key("futures-watchlist.json") {
        if let Ok(content) = std::fs::read_to_string(directory.join(LEGACY_FUTURES_FILE)) {
            if !content.trim().is_empty() {
                files.insert("futures-watchlist.json".to_string(), content);
            }
        }
    }
    files
}

fn sync_envelope_for_board(
    user: &WebUser,
    board: &Board,
) -> Result<(SyncEnvelope, String), String> {
    let envelope = SyncEnvelope {
        format: "funddesk-sync-v1".to_string(),
        board: funddesk_core::sync::sync_payload(board),
        files: read_user_files(user),
        sip: None,
    };
    let text =
        serde_json::to_string(&envelope).map_err(|error| format!("同步数据序列化失败：{error}"))?;
    if text.len() > SYNC_MAX_BYTES {
        return Err("看板同步数据超过 8 MB，请先导出完整备份并精简持仓。".to_string());
    }
    Ok((envelope, text))
}

#[cfg(test)]
fn sync_envelope(user: &WebUser) -> Result<(SyncEnvelope, String), String> {
    let board = user
        .state
        .board
        .lock()
        .map_err(|_| "看板锁定失败。".to_string())?
        .clone();
    sync_envelope_for_board(user, &board)
}

struct ParsedSyncFiles {
    custom: Vec<service::CustomFutures>,
    order: Vec<String>,
    hidden: Vec<String>,
}

fn parse_sync_files(files: &HashMap<String, String>) -> Result<ParsedSyncFiles, String> {
    let custom = match files.get("futures-watchlist.json") {
        Some(content) if !content.trim().is_empty() => {
            serde_json::from_str::<Vec<service::CustomFutures>>(content)
                .map_err(|_| "期货自选文件格式无效。".to_string())?
        }
        _ => Vec::new(),
    };
    let order = match files.get("futures-order.json") {
        Some(content) if !content.trim().is_empty() => serde_json::from_str::<Vec<String>>(content)
            .map_err(|_| "期货排序文件格式无效。".to_string())?,
        _ => Vec::new(),
    };
    let hidden = match files.get("futures-hidden.json") {
        Some(content) if !content.trim().is_empty() => serde_json::from_str::<Vec<String>>(content)
            .map_err(|_| "期货隐藏品种文件格式无效。".to_string())?,
        _ => Vec::new(),
    };
    Ok(ParsedSyncFiles {
        custom,
        order,
        hidden,
    })
}

fn files_for_storage(files: &HashMap<String, String>) -> HashMap<String, String> {
    files
        .iter()
        .filter(|(name, content)| USER_FILES.contains(&name.as_str()) && !content.trim().is_empty())
        .map(|(name, content)| (name.clone(), content.clone()))
        .collect()
}

fn validate_sync_board(board: &Board) -> Result<(), String> {
    let validation = serde_json::to_vec(&json!({
        "version": 4,
        "board": board,
    }))
    .map_err(|error| error.to_string())?;
    let backup = BoardBackup::decode(&validation).map_err(|error| error.to_string())?;
    if backup.board.holdings.len() > MAX_HOLDINGS {
        return Err(format!(
            "同步看板有 {} 只基金，超过每账号 {MAX_HOLDINGS} 只上限",
            backup.board.holdings.len()
        ));
    }
    Ok(())
}

fn apply_board_and_files(
    user: &WebUser,
    board: &Board,
    files: &HashMap<String, String>,
    parsed: &ParsedSyncFiles,
) -> Result<(), String> {
    if !service::try_begin_refresh(&user.state, false) {
        return Err("基金数据正在刷新，请稍后重试。".to_string());
    }
    let result = (|| {
        let mut current = user
            .state
            .board
            .lock()
            .map_err(|_| "看板锁定失败。".to_string())?;
        let restored = funddesk_core::sync::merge_sync_payload(&current, board);
        user.state
            .storage
            .save(&restored)
            .map_err(|error| error.to_string())?;
        *current = restored;
        Ok::<(), String>(())
    })();
    service::finish_refresh(&user.state, false);
    result?;

    let directory = user.state.storage.directory();
    for name in USER_FILES {
        let path = directory.join(name);
        match files.get(name) {
            Some(content) if !content.trim().is_empty() => {
                std::fs::write(&path, content)
                    .map_err(|error| format!("写入 {name} 失败：{error}"))?;
            }
            _ => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = std::fs::remove_file(directory.join(LEGACY_FUTURES_FILE));
    if let Ok(mut items) = user.state.custom_futures.lock() {
        *items = parsed.custom.clone();
    }
    if let Ok(mut items) = user.state.futures_order.lock() {
        *items = parsed.order.clone();
    }
    if let Ok(mut items) = user.state.futures_hidden.lock() {
        *items = parsed.hidden.clone();
    }
    Ok(())
}

fn apply_sync_envelope(user: &WebUser, envelope: &SyncEnvelope) -> Result<(), String> {
    if envelope.format != "funddesk-sync-v1" {
        return Err("同步数据格式不受支持。".to_string());
    }
    let parsed = parse_sync_files(&envelope.files)?;
    validate_sync_board(&envelope.board)?;
    apply_board_and_files(user, &envelope.board, &envelope.files, &parsed)?;
    user.dirty.store(true, Ordering::Relaxed);
    let base = user.sync.lock().map(|sync| sync.version).unwrap_or(0);
    mark_workspace_unsynced(user, base);
    Ok(())
}

async fn apply_saved_sync(
    ctx: &Ctx,
    user: &WebUser,
    saved: &sip_sync::SavedSync,
) -> Result<(), AuthError> {
    let parsed = parse_sync_files(&saved.files).map_err(AuthError::internal)?;
    apply_board_and_files(user, &saved.board, &saved.files, &parsed)
        .map_err(AuthError::internal)?;
    if let Ok(mut sync) = user.sync.lock() {
        sync.version = saved.version;
        sync.synced_at = Some(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string());
        sync.last_sync_hash = saved.payload_sha256.clone();
    }
    user.sip_revision
        .store(saved.sip_revision, Ordering::Relaxed);
    mark_workspace_synced(user);
    ctx.cache_board(&user.board_key, &saved.board_json).await;
    seed_user_hashes(user, &saved.board_json);
    Ok(())
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

fn gzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(data)
        .map_err(|error| format!("同步数据压缩失败：{error}"))?;
    encoder
        .finish()
        .map_err(|error| format!("同步数据压缩失败：{error}"))
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = flate2::read::GzDecoder::new(data).take((SYNC_MAX_BYTES + 1) as u64);
    let mut decoded = Vec::new();
    decoder
        .read_to_end(&mut decoded)
        .map_err(|error| format!("云端备份解压失败：{error}"))?;
    if decoded.len() > SYNC_MAX_BYTES {
        return Err("云端备份超过 8 MB，无法恢复。".to_string());
    }
    Ok(decoded)
}

pub(crate) fn sync_routes() -> Router<Arc<Ctx>> {
    Router::new()
        .route("/api/sync/status", get(sync_status))
        .route("/api/sync/draft", get(sync_draft))
        .route("/api/sync/cloud-board", get(sync_cloud_board))
        .route("/api/sync/snapshots", get(sync_snapshots))
        .route("/api/sync/snapshots/preview", get(sync_snapshot_preview))
        .route("/api/sync/snapshots/restore", post(sync_snapshot_restore))
        .route("/api/sync/restore", post(sync_restore))
        .route("/api/sync/upload", post(sync_upload))
        .route("/api/sync/download", post(sync_download))
        .layer(DefaultBodyLimit::max(SYNC_REQUEST_MAX_BYTES))
}

async fn sync_status(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    let session = ctx.auth_user(&headers).await?;
    let snapshots = snapshot_count(&ctx, session.account.id).await;
    Ok(Json(json!({
        "sync": sync_view(&session.user, &session.account, snapshots),
    }))
    .into_response())
}

async fn sync_snapshots(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    let session = ctx.auth_user(&headers).await?;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    let store = require_store(&ctx)?;
    let snapshots =
        tokio::task::spawn_blocking(move || store.list_snapshots(user_id, SYNC_KEEP_VERSIONS))
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?
            .map_err(AuthError::internal)?;
    Ok(Json(json!({ "snapshots": snapshots })).into_response())
}

#[derive(Deserialize)]
struct SnapshotPreviewQuery {
    version: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotFundPreviewView {
    code: String,
    name: String,
    shares: Option<String>,
    cost_per_share: Option<String>,
    groups: Vec<funddesk_core::model::FundGroup>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotPreviewView {
    version: u64,
    created_at: String,
    bytes: u64,
    funds: usize,
    holding_funds: usize,
    futures: Vec<service::CustomFutures>,
    items: Vec<SnapshotFundPreviewView>,
}

fn snapshot_preview_futures(
    files: &HashMap<String, String>,
) -> Result<Vec<service::CustomFutures>, String> {
    let custom = match files.get("futures-watchlist.json") {
        Some(content) if !content.trim().is_empty() => {
            serde_json::from_str::<Vec<service::CustomFutures>>(content)
                .map_err(|_| "云端备份里的期货自选格式无效。".to_string())?
        }
        _ => Vec::new(),
    };
    let order = match files.get("futures-order.json") {
        Some(content) if !content.trim().is_empty() => serde_json::from_str::<Vec<String>>(content)
            .map_err(|_| "云端备份里的期货排序格式无效。".to_string())?,
        _ => Vec::new(),
    };
    let hidden = match files.get("futures-hidden.json") {
        Some(content) if !content.trim().is_empty() => serde_json::from_str::<Vec<String>>(content)
            .map_err(|_| "云端备份里的期货隐藏设置格式无效。".to_string())?,
        _ => Vec::new(),
    };
    let hidden: HashSet<String> = hidden
        .into_iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .collect();
    let mut futures: Vec<service::CustomFutures> = FuturesInstrument::ALL
        .iter()
        .filter(|instrument| !hidden.contains(instrument.raw()))
        .map(|instrument| service::CustomFutures {
            symbol: instrument.raw().to_string(),
            title: instrument.title().to_string(),
        })
        .collect();
    let mut seen: HashSet<String> = futures.iter().map(|item| item.symbol.clone()).collect();
    for item in custom {
        let symbol = item.symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() || !seen.insert(symbol.clone()) {
            continue;
        }
        futures.push(service::CustomFutures {
            symbol,
            title: item.title,
        });
    }
    let order: Vec<String> = order
        .into_iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
        .collect();
    if !order.is_empty() {
        let rank: HashMap<&str, usize> = order
            .iter()
            .enumerate()
            .map(|(index, symbol)| (symbol.as_str(), index))
            .collect();
        futures.sort_by_key(|item| {
            rank.get(item.symbol.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    Ok(futures)
}

fn snapshot_preview_view(
    payload: &[u8],
    version: u64,
    bytes: u64,
    created_at: String,
) -> Result<SnapshotPreviewView, String> {
    let text = String::from_utf8(gunzip(payload)?)
        .map_err(|_| "云端备份内容不是有效的 UTF-8 文本。".to_string())?;
    let envelope: SyncEnvelope =
        serde_json::from_str(&text).map_err(|_| "云端备份格式无效。".to_string())?;
    if envelope.format != "funddesk-sync-v1" {
        return Err("云端备份格式不受支持。".to_string());
    }
    let items = envelope
        .board
        .holdings
        .iter()
        .map(|holding| SnapshotFundPreviewView {
            code: holding.fund.code.clone(),
            name: holding.fund.name.clone(),
            shares: holding.shares.map(|value| value.to_string()),
            cost_per_share: holding.cost_per_share.map(|value| value.to_string()),
            groups: holding.groups.clone().unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    let holding_funds = items
        .iter()
        .filter(|item| item.shares.is_some() || item.cost_per_share.is_some())
        .count();
    let futures = snapshot_preview_futures(&envelope.files)?;
    Ok(SnapshotPreviewView {
        version,
        created_at,
        bytes,
        funds: items.len(),
        holding_funds,
        futures,
        items,
    })
}

async fn sync_snapshot_preview(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Query(query): Query<SnapshotPreviewQuery>,
) -> Result<Response, AuthError> {
    let session = ctx.auth_user(&headers).await?;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    let store = require_store(&ctx)?;
    let account = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    if query.version == 0 || query.version > account.board_version {
        return Err(AuthError::not_found(
            "snapshot_not_found",
            "指定的云端备份不存在或已被清理。",
        ));
    }
    let version = query.version;
    let list_store = store.clone();
    let meta =
        tokio::task::spawn_blocking(move || list_store.list_snapshots(user_id, SYNC_KEEP_VERSIONS))
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?
            .map_err(AuthError::internal)?
            .into_iter()
            .find(|item| item.version == version);
    let load_store = store.clone();
    let payload = tokio::task::spawn_blocking(move || load_store.load_snapshot(user_id, version))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    let Some(payload) = payload else {
        return Err(AuthError::not_found(
            "snapshot_not_found",
            "指定的云端备份不存在或已被清理。",
        ));
    };
    let bytes = meta
        .as_ref()
        .map(|item| item.bytes)
        .unwrap_or(payload.len() as u64);
    let created_at = meta
        .map(|item| item.created_at)
        .unwrap_or_else(|| "时间未知".to_string());
    let preview =
        snapshot_preview_view(&payload, version, bytes, created_at).map_err(AuthError::internal)?;
    Ok(Json(preview).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncSnapshotRestoreReq {
    version: u64,
    #[serde(default)]
    base_version: Option<u64>,
}

async fn sync_snapshot_restore(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<SyncSnapshotRestoreReq>,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let session = ctx.auth_user(&headers).await?;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    let _sync_guard = session.user.sync_lock.lock().await;
    let store = require_store(&ctx)?;
    let account = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    if let Some(base) = req.base_version {
        if base != account.board_version {
            return Err(AuthError::conflict(
                "version_conflict",
                format!(
                    "服务端已更新到版本 {}，请刷新云端备份后再恢复。",
                    account.board_version
                ),
            ));
        }
    }
    if req.version == 0 || req.version > account.board_version {
        return Err(AuthError::not_found(
            "snapshot_not_found",
            "指定的云端备份不存在或已被清理。",
        ));
    }
    let version = req.version;
    let load_store = store.clone();
    let payload = tokio::task::spawn_blocking(move || load_store.load_snapshot(user_id, version))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?
        .ok_or_else(|| {
            AuthError::not_found("snapshot_not_found", "指定的云端备份不存在或已被清理。")
        })?;
    let text = String::from_utf8(gunzip(&payload).map_err(AuthError::internal)?)
        .map_err(|_| AuthError::internal("云端备份内容不是有效的 UTF-8 文本。"))?;
    let envelope: SyncEnvelope = serde_json::from_str(&text)
        .map_err(|_| AuthError::bad_request("invalid_sync", "云端备份格式无效。"))?;
    if envelope.format != "funddesk-sync-v1" {
        return Err(AuthError::bad_request(
            "invalid_sync",
            "云端备份格式不受支持。",
        ));
    }
    validate_sync_board(&envelope.board)
        .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
    parse_sync_files(&envelope.files)
        .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
    let files = files_for_storage(&envelope.files);
    let current_board = session
        .user
        .state
        .board
        .lock()
        .map_err(|_| AuthError::internal("看板锁定失败。"))?
        .clone();
    let board_key = session.user.board_key.clone();
    let pool = store.pool();
    let base_version = account.board_version;
    let restore = sip_sync::SnapshotRestore {
        snapshot_version: version,
        sip_section: envelope.sip.clone(),
    };
    let saved = tokio::task::spawn_blocking(move || {
        sip_sync::save_sync_merged(
            &pool,
            user_id,
            &board_key,
            &current_board,
            &envelope.board,
            &files,
            Some(base_version),
            false,
            false,
            Some(&restore),
            SYNC_KEEP_VERSIONS,
        )
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(|error| match error {
        sip_sync::SyncSaveError::Conflict(current) => {
            session.user.dirty.store(true, Ordering::Relaxed);
            AuthError::conflict(
                "version_conflict",
                format!("服务端已更新到版本 {current}，请刷新后重试。"),
            )
        }
        sip_sync::SyncSaveError::SipConflict(conflict) => {
            AuthError::sip_snapshot_conflict(&conflict)
        }
        sip_sync::SyncSaveError::Invalid(message) => {
            eprintln!(
                "FundDesk 云端备份恢复失败：{}",
                sip_worker::sanitize_log_text(&message)
            );
            AuthError::internal("云端备份恢复失败，请稍后重试。")
        }
    })?;
    apply_saved_sync(&ctx, &session.user, &saved).await?;
    let saved_version = saved.version;
    let account = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    let snapshots = snapshot_count(&ctx, account.id).await;
    Ok(Json(json!({
        "board": web_board_json(&session.user.state).map_err(AuthError::internal)?,
        "sync": sync_view(&session.user, &account, snapshots),
        "restoredVersion": version,
        "savedVersion": saved_version,
    }))
    .into_response())
}

async fn sync_draft(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    let session = ctx.auth_user(&headers).await?;
    let projections = match session.user.user_id {
        Some(user_id) => load_account_sip_projections(&ctx, user_id).await?.0,
        None => Vec::new(),
    };
    let board = {
        let board = session
            .user
            .state
            .board
            .lock()
            .map_err(|_| AuthError::internal("看板锁定失败。"))?
            .clone();
        sip_sync::apply_sip_projections(&board, &projections)
    };
    let (_envelope, text) = sync_envelope_for_board(&session.user, &board)
        .map_err(|error| AuthError::bad_request("sync_failed", error))?;
    let sync = session
        .user
        .sync
        .lock()
        .map(|sync| sync.clone())
        .unwrap_or_default();
    Ok(Json(json!({
        "text": text,
        "version": sync.version,
        "dirty": session.user.dirty.load(Ordering::Relaxed),
        "savedAt": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        "funds": board.holdings.len(),
    }))
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncRestoreReq {
    text: String,
    #[serde(default)]
    base_version: Option<u64>,
    #[serde(default)]
    force: bool,
}

async fn sync_restore(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<SyncRestoreReq>,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let session = ctx.auth_user(&headers).await?;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    let _sync_guard = session.user.sync_lock.lock().await;
    let current_version = session.account.board_version;
    if let Some(base) = req.base_version {
        if base != current_version && !req.force {
            return Err(AuthError::conflict(
                "version_conflict",
                format!("服务端已更新到版本 {current_version}，请确认后再覆盖。"),
            ));
        }
    }
    if req.text.len() > SYNC_MAX_BYTES {
        return Err(AuthError::bad_request(
            "sync_too_large",
            "本机草稿超过 8 MB，无法恢复。",
        ));
    }
    let envelope: SyncEnvelope = serde_json::from_str(&req.text)
        .map_err(|_| AuthError::bad_request("invalid_sync", "本机草稿格式无效。"))?;
    if envelope.format != "funddesk-sync-v1" {
        return Err(AuthError::bad_request(
            "invalid_sync",
            "同步数据格式不受支持。",
        ));
    }
    validate_sync_board(&envelope.board)
        .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
    let parsed = parse_sync_files(&envelope.files)
        .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
    let files = files_for_storage(&envelope.files);
    let current_board = session
        .user
        .state
        .board
        .lock()
        .map_err(|_| AuthError::internal("看板锁定失败。"))?
        .clone();
    let store = require_store(&ctx)?;
    let pool = store.pool();
    let merged = tokio::task::spawn_blocking(move || {
        sip_sync::prepare_restore_merge(
            &pool,
            user_id,
            req.base_version,
            &current_board,
            &envelope.board,
        )
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(|error| match error {
        sip_sync::SyncSaveError::SipConflict(conflict) => {
            AuthError::sip_snapshot_conflict(&conflict)
        }
        sip_sync::SyncSaveError::Conflict(_) => {
            AuthError::conflict("version_conflict", "服务端已更新，请刷新后再恢复草稿。")
        }
        sip_sync::SyncSaveError::Invalid(message) => {
            eprintln!(
                "FundDesk 本机草稿合并失败：{}",
                sip_worker::sanitize_log_text(&message)
            );
            AuthError::internal("本机草稿合并失败，请稍后重试。")
        }
    })?;
    apply_board_and_files(&session.user, &merged, &files, &parsed)
        .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
    session.user.dirty.store(true, Ordering::Relaxed);
    mark_workspace_unsynced(&session.user, current_version);
    let snapshots = snapshot_count(&ctx, session.account.id).await;
    Ok(Json(json!({
        "board": web_board_json(&session.user.state).map_err(AuthError::internal)?,
        "sync": sync_view(&session.user, &session.account, snapshots),
    }))
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncUploadReq {
    #[serde(default)]
    draft: Option<String>,
    #[serde(default)]
    base_version: Option<u64>,
    #[serde(default)]
    force: bool,
    /// 用户在冲突面板明确选择"以本机为准"时为 true：
    /// 允许把本机对定投受管基金的持仓改动转成云端手动底稿，而不是拒绝上传。
    #[serde(default)]
    adopt_sip_baseline: bool,
}

async fn sync_upload(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<SyncUploadReq>,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let session = ctx.auth_user(&headers).await?;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    let _sync_guard = session.user.sync_lock.lock().await;
    let store = require_store(&ctx)?;
    let current_version = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .map(|account| account.board_version)
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    if let Some(base) = req.base_version {
        if base != current_version && !req.force {
            return Err(AuthError::conflict(
                "version_conflict",
                format!("服务端已更新到版本 {current_version}，请确认后再覆盖。"),
            ));
        }
    }
    // 工作区带未同步标记时，标记里的基线版本才是它真正基于的云端版本；
    // 其他设备在此期间同步过，就必须先让用户确认，避免静默覆盖。
    if !req.force {
        if let Some(base) = workspace_base_version(session.user.state.storage.directory()) {
            if base != current_version {
                return Err(AuthError::conflict(
                    "version_conflict",
                    format!("服务端已更新到版本 {current_version}，请确认后再覆盖。"),
                ));
            }
        }
    }
    let current_board = session
        .user
        .state
        .board
        .lock()
        .map_err(|_| AuthError::internal("看板锁定失败。"))?
        .clone();
    let (incoming_board, files) = if let Some(draft) =
        req.draft.clone().filter(|text| !text.trim().is_empty())
    {
        if draft.len() > SYNC_MAX_BYTES {
            return Err(AuthError::bad_request(
                "sync_too_large",
                "本机草稿超过 8 MB，无法同步。",
            ));
        }
        let envelope: SyncEnvelope = serde_json::from_str(&draft)
            .map_err(|_| AuthError::bad_request("invalid_sync", "本机草稿格式无效。"))?;
        if envelope.format != "funddesk-sync-v1" {
            return Err(AuthError::bad_request(
                "invalid_sync",
                "同步数据格式不受支持。",
            ));
        }
        validate_sync_board(&envelope.board)
            .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
        parse_sync_files(&envelope.files)
            .map_err(|error| AuthError::bad_request("invalid_sync", error))?;
        (envelope.board, files_for_storage(&envelope.files))
    } else {
        let files = read_user_files(&session.user);
        parse_sync_files(&files).map_err(|error| AuthError::bad_request("invalid_sync", error))?;
        (current_board.clone(), files)
    };
    let board_key = session.user.board_key.clone();
    let pool = store.pool();
    let saved = tokio::task::spawn_blocking(move || {
        sip_sync::save_sync_merged(
            &pool,
            user_id,
            &board_key,
            &current_board,
            &incoming_board,
            &files,
            req.base_version,
            req.force,
            req.adopt_sip_baseline,
            None,
            SYNC_KEEP_VERSIONS,
        )
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(|error| match error {
        sip_sync::SyncSaveError::Conflict(current) => AuthError::conflict(
            "version_conflict",
            format!("服务端已更新到版本 {current}，请确认后再覆盖。"),
        ),
        sip_sync::SyncSaveError::SipConflict(conflict) => {
            AuthError::sip_snapshot_conflict(&conflict)
        }
        sip_sync::SyncSaveError::Invalid(message) => {
            eprintln!(
                "FundDesk 同步写入失败：{}",
                sip_worker::sanitize_log_text(&message)
            );
            AuthError::internal("同步保存失败，请稍后重试。")
        }
    })?;
    apply_saved_sync(&ctx, &session.user, &saved).await?;
    let account = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    let snapshots = snapshot_count(&ctx, account.id).await;
    let etag = sync_board_etag(saved.version, saved.sip_revision);
    let response_board = funddesk_core::sync::sync_payload(&saved.board);
    let response_files = saved.files.clone();
    Ok(Json(json!({
        "sync": sync_view(&session.user, &account, snapshots),
        "board": response_board,
        "files": response_files,
        "etag": etag,
        "sipRevision": saved.sip_revision,
    }))
    .into_response())
}

async fn sync_download(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_request(&ctx, &headers)?;
    let session = ctx.auth_user(&headers).await?;
    let _sync_guard = session.user.sync_lock.lock().await;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    if session.account.board_version == 0 {
        return Err(AuthError::not_found(
            "not_synced",
            "尚未同步过，当前没有可恢复的服务端版本。",
        ));
    }
    let store = require_store(&ctx)?;
    let board_key = session.user.board_key.clone();
    let board_key_for_load = board_key.clone();
    let board_json = tokio::task::spawn_blocking(move || store.load_board(&board_key_for_load))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::not_found("not_synced", "服务端没有已同步的看板。"))?;
    let store = require_store(&ctx)?;
    let files = tokio::task::spawn_blocking(move || store.load_files(&board_key))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?
        .into_iter()
        .collect::<HashMap<_, _>>();
    let board: Board = serde_json::from_str(&board_json)
        .map_err(|_| AuthError::internal("服务端看板格式无效。"))?;
    let (projections, revision) = load_account_sip_projections(&ctx, user_id).await?;
    let board = sip_sync::apply_sip_projections(&board, &projections);
    let envelope = SyncEnvelope {
        format: "funddesk-sync-v1".to_string(),
        board,
        files,
        sip: None,
    };
    apply_sync_envelope(&session.user, &envelope).map_err(AuthError::internal)?;
    session.user.sip_revision.store(revision, Ordering::Relaxed);
    mark_workspace_synced(&session.user);
    let current_board = session
        .user
        .state
        .board
        .lock()
        .map_err(|_| AuthError::internal("看板锁定失败。"))?
        .clone();
    let board_json = cloud_board_json(&session.user.state, &current_board)
        .await
        .map_err(AuthError::internal)?;
    let snapshots = snapshot_count(&ctx, session.account.id).await;
    Ok(Json(json!({
        "board": board_json,
        "sync": sync_view(&session.user, &session.account, snapshots),
    }))
    .into_response())
}

pub(crate) fn sync_board_etag(version: u64, sip_revision: u64) -> String {
    format!("\"{version}-{sip_revision}\"")
}

fn if_none_match_matches(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|item| item == "*" || item == etag || item.strip_prefix("W/") == Some(etag))
        })
}

fn attach_sync_board_headers(
    response: &mut Response,
    etag: &str,
    version: u64,
    sip_revision: u64,
    user_id: u64,
) {
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(etag) {
        headers.insert(header::ETAG, value);
    }
    if let Ok(value) = HeaderValue::from_str(&version.to_string()) {
        headers.insert("x-board-version", value);
    }
    if let Ok(value) = HeaderValue::from_str(&sip_revision.to_string()) {
        headers.insert("x-sip-revision", value);
    }
    if let Ok(value) = HeaderValue::from_str(&user_id.to_string()) {
        headers.insert("x-user-id", value);
    }
}

/// PC 每日自动同步与只读工作区使用的纯只读接口。
///
/// 只读取账号已保存的云端快照并叠加 SIP 投影，不修改会话 dirty 状态，
/// 也不覆盖服务器内存中的工作区缓存；带 If-None-Match 时无变化直接返回 304。
async fn sync_cloud_board(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    let session = ctx.auth_user(&headers).await?;
    let Some(user_id) = session.user.user_id else {
        return Err(AuthError::bad_request(
            "sync_unavailable",
            "当前会话不支持账号同步。",
        ));
    };
    if let Err(wait) = ctx.allow_with_wait(
        &format!("sync-cloud-board:{user_id}"),
        60,
        Duration::from_secs(3600),
    ) {
        return Err(AuthError::rate_limited_after(wait));
    }
    let _sync_guard = session.user.sync_lock.lock().await;
    let store = require_store(&ctx)?;
    let account = store
        .account_by_id(user_id)
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::internal("账号读取失败。"))?;
    let pool = store.pool();
    let sip_revision = tokio::task::spawn_blocking(move || {
        sip_repo::SipRepository::new(pool).projection_revision(user_id)
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(|error| AuthError::internal(format!("定投投影版本读取失败：{error}")))?;
    let etag = sync_board_etag(account.board_version, sip_revision);
    if if_none_match_matches(&headers, &etag) {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        attach_sync_board_headers(
            &mut response,
            &etag,
            account.board_version,
            sip_revision,
            user_id,
        );
        return Ok(response);
    }
    if account.board_version == 0 {
        return Err(AuthError::not_found(
            "not_synced",
            "尚未同步过，当前没有可恢复的服务端版本。",
        ));
    }
    let store = require_store(&ctx)?;
    let board_key = session.user.board_key.clone();
    let board_key_for_load = board_key.clone();
    let board_json = tokio::task::spawn_blocking(move || store.load_board(&board_key_for_load))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?
        .ok_or_else(|| AuthError::not_found("not_synced", "服务端没有已同步的看板。"))?;
    let store = require_store(&ctx)?;
    let board_key_for_files = board_key.clone();
    let files = tokio::task::spawn_blocking(move || store.load_files(&board_key_for_files))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?
        .into_iter()
        .filter(|(name, _)| USER_FILES.contains(&name.as_str()))
        .collect::<HashMap<_, _>>();
    let board: Board = serde_json::from_str(&board_json)
        .map_err(|_| AuthError::internal("服务端看板格式无效。"))?;
    let (projections, _) = load_account_sip_projections(&ctx, user_id).await?;
    let merged = sip_sync::apply_sip_projections(&board, &projections);
    let payload = funddesk_core::sync::sync_payload(&merged);
    let snapshots = snapshot_count(&ctx, account.id).await;
    let sync = sync_view(&session.user, &account, snapshots);
    let body = json!({
        "format": "funddesk-sync-v1",
        "version": account.board_version,
        "sipRevision": sip_revision,
        "etag": etag,
        "userId": user_id,
        "board": payload,
        "files": files,
        "sync": sync,
    });
    let mut response = Json(body).into_response();
    attach_sync_board_headers(
        &mut response,
        &etag,
        account.board_version,
        sip_revision,
        user_id,
    );
    Ok(response)
}

async fn internal_metrics(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Json<Value>, AuthError> {
    require_metrics_token(&ctx, &headers)?;
    Ok(Json(metrics_snapshot(&ctx)))
}

fn require_metrics_token(ctx: &Ctx, headers: &HeaderMap) -> Result<(), AuthError> {
    let expected = ctx
        .config
        .internal_token
        .as_deref()
        .ok_or_else(|| AuthError::forbidden("internal_disabled", "内部接口未启用。"))?;
    let actual = headers
        .get("x-internal-token")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if actual != expected {
        return Err(AuthError::forbidden(
            "internal_denied",
            "内部接口认证失败。",
        ));
    }
    Ok(())
}

fn require_internal(ctx: &Ctx, headers: &HeaderMap) -> Result<String, AuthError> {
    let expected = ctx
        .config
        .internal_token
        .as_deref()
        .ok_or_else(|| AuthError::forbidden("internal_disabled", "内部管理接口未启用。"))?;
    let actual = headers
        .get("x-internal-token")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if actual != expected {
        return Err(AuthError::forbidden(
            "internal_denied",
            "内部管理接口认证失败。",
        ));
    }
    let actor = headers
        .get("x-internal-actor")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 64)
        .ok_or_else(|| AuthError::forbidden("internal_denied", "内部管理调用缺少管理员身份。"))?;
    let timestamp = headers
        .get("x-internal-timestamp")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| AuthError::forbidden("internal_denied", "内部管理调用缺少时间戳。"))?;
    let timestamp_value = timestamp
        .parse::<i64>()
        .map_err(|_| AuthError::forbidden("internal_denied", "内部管理调用时间戳无效。"))?;
    let now = chrono::Utc::now().timestamp();
    if timestamp_value < now - 300 || timestamp_value > now + 300 {
        return Err(AuthError::forbidden(
            "internal_expired",
            "内部管理调用已过期，请重试。",
        ));
    }
    let nonce = headers
        .get("x-internal-nonce")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| value.len() >= 16 && value.len() <= 128)
        .ok_or_else(|| AuthError::forbidden("internal_denied", "内部管理调用缺少随机数。"))?;
    let signature = headers
        .get("x-internal-signature")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| AuthError::forbidden("internal_denied", "内部管理调用缺少签名。"))?;
    if !auth::verify_internal_actor(expected.as_bytes(), actor, timestamp, nonce, signature) {
        return Err(AuthError::forbidden(
            "internal_denied",
            "内部管理调用签名无效。",
        ));
    }
    let Ok(mut nonces) = ctx.internal_nonces.lock() else {
        return Err(AuthError::internal("内部管理随机数表锁定失败。"));
    };
    let now = Instant::now();
    nonces.retain(|_, at| now.duration_since(*at) < Duration::from_secs(600));
    if nonces.contains_key(nonce) {
        return Err(AuthError::forbidden(
            "internal_replay",
            "内部管理调用已重复使用。",
        ));
    }
    nonces.insert(nonce.to_string(), now);
    Ok(actor.to_string())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminFundHoldingStat {
    code: String,
    name: String,
    holder_count: usize,
    total_shares: f64,
    total_value: Option<f64>,
    total_cost: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminFundHolder {
    user_id: u64,
    phone: String,
    shares: f64,
    value: Option<f64>,
    cost: Option<f64>,
    fund_name: String,
    synced_at: Option<String>,
}

#[derive(Clone, Debug)]
struct AdminHolding {
    code: String,
    name: String,
    shares: Decimal,
    value: Option<Decimal>,
    cost: Option<Decimal>,
}

#[derive(Clone, Debug)]
struct AdminHoldingUser {
    user_id: u64,
    phone: String,
    synced_at: Option<String>,
    holdings: Vec<AdminHolding>,
}

fn admin_holding_users(ctx: &Ctx) -> Result<Vec<AdminHoldingUser>, String> {
    let Some(store) = &ctx.store else {
        return Err("账号服务未配置数据库。".to_string());
    };
    let rows = store.holding_boards()?;
    let now = chrono::Utc::now();
    let mut users = Vec::new();
    for row in rows {
        let parsed: serde_json::Value = serde_json::from_str(&row.board_json)
            .map_err(|_| "已同步看板 JSON 无效。".to_string())?;
        let board: Board = serde_json::from_value(parsed.get("board").cloned().unwrap_or(parsed))
            .map_err(|_| "已同步看板格式无效。".to_string())?;
        let holdings = board
            .holdings
            .iter()
            .filter(|holding| holding.shares.is_some_and(|shares| shares > Decimal::ZERO))
            .map(|holding| {
                let snapshot = board
                    .snapshots
                    .get(holding.id())
                    .cloned()
                    .unwrap_or_default();
                let metrics = FundMetrics::new(holding, &snapshot, now);
                AdminHolding {
                    code: holding.id().to_string(),
                    name: holding.fund.name.clone(),
                    shares: holding.shares.unwrap_or_default(),
                    value: metrics.value,
                    cost: holding
                        .cost_per_share
                        .filter(|cost| *cost > Decimal::ZERO)
                        .map(|cost| cost * holding.shares.unwrap_or_default()),
                }
            })
            .collect::<Vec<_>>();
        users.push(AdminHoldingUser {
            user_id: row.user_id,
            phone: row.phone,
            synced_at: account_sync_time(&row.board_key),
            holdings,
        });
    }
    Ok(users)
}

fn account_sync_time(board_key: &str) -> Option<String> {
    let hash = auth::token_hash(board_key);
    let directory = default_web_dir()
        .join("users")
        .join(user_directory_name(&hash));
    std::fs::metadata(directory.join("board.json"))
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .map(|time| {
            chrono::DateTime::<chrono::Utc>::from(time)
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
}

fn admin_fund_holdings(users: &[AdminHoldingUser]) -> Vec<AdminFundHoldingStat> {
    #[derive(Default)]
    struct Accumulator {
        name: String,
        holder_count: usize,
        total_shares: Decimal,
        total_value: Decimal,
        has_value: bool,
        total_cost: Decimal,
        has_cost: bool,
    }

    let mut funds: std::collections::BTreeMap<String, Accumulator> = Default::default();
    for user in users {
        for holding in &user.holdings {
            let item = funds.entry(holding.code.clone()).or_default();
            if item.name.is_empty() {
                item.name = holding.name.clone();
            }
            item.holder_count += 1;
            item.total_shares += holding.shares;
            if let Some(value) = holding.value {
                item.total_value += value;
                item.has_value = true;
            }
            if let Some(cost) = holding.cost {
                item.total_cost += cost;
                item.has_cost = true;
            }
        }
    }
    funds
        .into_iter()
        .map(|(code, item)| AdminFundHoldingStat {
            code,
            name: item.name,
            holder_count: item.holder_count,
            total_shares: item.total_shares.to_f64().unwrap_or_default(),
            total_value: item
                .has_value
                .then(|| item.total_value.to_f64().unwrap_or_default()),
            total_cost: item
                .has_cost
                .then(|| item.total_cost.to_f64().unwrap_or_default()),
        })
        .collect()
}

async fn admin_holding_funds(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_internal(&ctx, &headers)?;
    let ctx = ctx.clone();
    let users = tokio::task::spawn_blocking(move || admin_holding_users(&ctx))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    let funds = admin_fund_holdings(&users);
    Ok(Json(json!({
        "funds": funds,
        "holderCount": users.len(),
        "syncedAt": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    }))
    .into_response())
}

async fn admin_holding_fund_detail(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    axum::extract::Path(requested_code): axum::extract::Path<String>,
) -> Result<Response, AuthError> {
    let code = requested_code;
    require_internal(&ctx, &headers)?;
    let ctx = ctx.clone();
    let users = tokio::task::spawn_blocking(move || admin_holding_users(&ctx))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    let mut holders = users
        .iter()
        .flat_map(|user| {
            let code = code.clone();
            user.holdings.iter().filter_map(move |holding| {
                (holding.code == code).then(|| AdminFundHolder {
                    user_id: user.user_id,
                    phone: user.phone.clone(),
                    shares: holding.shares.to_f64().unwrap_or_default(),
                    value: holding.value.and_then(|value| value.to_f64()),
                    cost: holding.cost.and_then(|cost| cost.to_f64()),
                    fund_name: holding.name.clone(),
                    synced_at: user.synced_at.clone(),
                })
            })
        })
        .collect::<Vec<_>>();
    holders.sort_by(|left, right| {
        right
            .value
            .or(right.cost)
            .unwrap_or_default()
            .partial_cmp(&left.value.or(left.cost).unwrap_or_default())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.phone.cmp(&right.phone))
    });
    let fund = admin_fund_holdings(&users)
        .into_iter()
        .find(|fund| fund.code == code);
    let name = fund
        .as_ref()
        .map(|fund| fund.name.clone())
        .or_else(|| holders.first().map(|holder| holder.fund_name.clone()))
        .unwrap_or_default();
    Ok(Json(json!({
        "fund": fund.unwrap_or(AdminFundHoldingStat {
            code,
            name,
            holder_count: holders.len(),
            total_shares: holders.iter().map(|holder| holder.shares).sum(),
            total_value: holders.iter().filter_map(|holder| holder.value).reduce(|left, right| left + right),
            total_cost: holders.iter().filter_map(|holder| holder.cost).reduce(|left, right| left + right),
        }),
        "holders": holders,
    }))
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminUserReq {
    user_id: u64,
}

async fn admin_reset_password(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminUserReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let temp = auth::temp_password();
    let hash = ctx
        .hash_password_slow(temp.clone())
        .await
        .map_err(AuthError::internal)?;
    let user_id = req.user_id;
    let hash_for_store = hash.clone();
    tokio::task::spawn_blocking(move || {
        store.update_password(user_id, &hash_for_store, true, Some(24 * 60 * 60))?;
        store.revoke_all_sessions(user_id);
        Ok::<(), String>(())
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(AuthError::internal)?;
    if let Some(user) = ctx.cached_account(user_id) {
        user.must_change_password.store(true, Ordering::Relaxed);
    }
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "重置用户密码",
            &format!("user#{user_id}"),
            "生成 24 小时临时密码并撤销全部会话",
            "",
        );
    }
    Ok(Json(json!({
        "tempPassword": temp,
        "expiresInHours": 24,
    }))
    .into_response())
}

async fn admin_revoke_sessions(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminUserReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let user_id = req.user_id;
    tokio::task::spawn_blocking(move || store.revoke_all_sessions(user_id))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?;
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "撤销用户会话",
            &format!("user#{user_id}"),
            "管理员撤销全部登录会话",
            "",
        );
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminStatusReq {
    user_id: u64,
    status: i8,
}

async fn admin_set_status(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminStatusReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let user_id = req.user_id;
    let status = req.status;
    if status != 0 && status != 1 {
        return Err(AuthError::bad_request(
            "invalid_status",
            "账号状态只能是 0 或 1。",
        ));
    }
    tokio::task::spawn_blocking(move || {
        store.set_account_status(user_id, status)?;
        if status != 1 {
            store.revoke_all_sessions(user_id);
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(AuthError::internal)?;
    if status != 1 {
        if let Ok(mut users) = ctx.users.lock() {
            users.remove(&Ctx::account_key(user_id));
        }
    }
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "修改账号状态",
            &format!("user#{user_id}"),
            &format!("status={status}"),
            "",
        );
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn admin_delete_account(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminUserReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let user_id = req.user_id;
    let actor_for_delete = actor.clone();
    let board_key =
        tokio::task::spawn_blocking(move || store.delete_account(user_id, &actor_for_delete))
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?
            .map_err(AuthError::internal)?;
    if let Some(board_key) = &board_key {
        let _ = std::fs::remove_dir_all(
            ctx.data_root
                .join("users")
                .join(user_directory_name(board_key)),
        );
    }
    if let Ok(mut users) = ctx.users.lock() {
        users.remove(&Ctx::account_key(user_id));
    }
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "删除账号",
            &format!("user#{user_id}"),
            "删除账号、看板、快照与登录会话",
            "",
        );
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminBindLegacyReq {
    user_id: u64,
    legacy_token: String,
}

async fn admin_bind_legacy(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminBindLegacyReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let board_key = auth::token_hash(req.legacy_token.trim());
    let empty_board = serde_json::to_string(&Board::default()).unwrap_or_else(|_| "{}".to_string());
    let user_id = req.user_id;
    let board_key_for_store = board_key.clone();
    tokio::task::spawn_blocking(move || {
        store.bind_legacy(user_id, &board_key_for_store, &empty_board)
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(AuthError::internal)?;
    if let Ok(mut users) = ctx.users.lock() {
        users.remove(&Ctx::account_key(user_id));
    }
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "绑定旧看板",
            &format!("user#{user_id}"),
            &format!("boardKey={}", &board_key[..16.min(board_key.len())]),
            "",
        );
    }
    Ok(Json(json!({ "ok": true, "boardKey": board_key })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InviteListReq {
    #[serde(default = "default_invite_limit")]
    limit: u32,
}

fn default_invite_limit() -> u32 {
    100
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminRegistrationModeReq {
    mode: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AdminSipRolloutReq {
    mode: sip_rollout::SipEntryMode,
    internal_account_ids: Vec<u64>,
}

fn sip_rollout_admin_view(build_enabled: bool, policy: &sip_rollout::SipRolloutPolicy) -> Value {
    let effective_mode = if build_enabled {
        policy.mode
    } else {
        sip_rollout::SipEntryMode::Off
    };
    json!({
        "buildEnabled": build_enabled,
        "mode": policy.mode.as_str(),
        "effectiveMode": effective_mode.as_str(),
        "internalAccountIds": policy.internal_account_ids.iter().copied().collect::<Vec<_>>(),
        "internalAccountCount": policy.internal_account_ids.len(),
    })
}

async fn admin_sip_rollout(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let fallback = ctx.config.sip_rollout_policy.clone();
    let policy = tokio::task::spawn_blocking(move || sip_rollout::load_policy(&store, &fallback))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    Ok(Json(sip_rollout_admin_view(
        ctx.config.sip_entry_build_enabled,
        &policy,
    ))
    .into_response())
}

async fn admin_set_sip_rollout(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminSipRolloutReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let policy = sip_rollout::SipRolloutPolicy::new(req.mode, req.internal_account_ids)
        .map_err(|message| AuthError::bad_request("sip_invalid_rollout_policy", message))?;
    if policy.mode != sip_rollout::SipEntryMode::Off && !ctx.config.sip_entry_build_enabled {
        return Err(AuthError::conflict(
            "sip_entry_build_disabled",
            "当前服务构建未包含定投新入口，不能切换到 internal 或 all。",
        ));
    }
    let fallback = ctx.config.sip_rollout_policy.clone();
    let previous_policy = {
        let store = store.clone();
        tokio::task::spawn_blocking(move || sip_rollout::load_policy(&store, &fallback))
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?
            .map_err(AuthError::internal)?
    };
    let previous_mode = previous_policy.mode;
    let encoded = policy.to_storage_json();
    let actor_for_store = actor.clone();
    {
        let store = store.clone();
        tokio::task::spawn_blocking(move || {
            store.set_setting(
                sip_rollout::SIP_ROLLOUT_POLICY_SETTING,
                &encoded,
                &actor_for_store,
            )
        })
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    }
    let detail = format!(
        "{} → {}，内部账号 {} 个",
        previous_mode.as_str(),
        policy.mode.as_str(),
        policy.internal_account_ids.len()
    );
    store.audit(&actor, "修改定投灰度", "sip_rollout", &detail, "");
    Ok(Json(sip_rollout_admin_view(
        ctx.config.sip_entry_build_enabled,
        &policy,
    ))
    .into_response())
}

async fn admin_registration_mode(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let setting = tokio::task::spawn_blocking(move || store.get_setting("registration_mode"))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    let mode = setting
        .as_ref()
        .and_then(|setting| RegistrationMode::parse(&setting.value))
        .unwrap_or_else(|| current_registration_mode(&ctx));
    Ok(Json(registration_setting_view(mode, setting)).into_response())
}

async fn admin_set_registration_mode(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminRegistrationModeReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let Some(mode) = RegistrationMode::parse(&req.mode) else {
        return Err(AuthError::bad_request(
            "invalid_registration_mode",
            "注册方式只能是 invite、open 或 closed。",
        ));
    };
    let update_store = store.clone();
    let value = mode.as_str().to_string();
    let actor_for_store = actor.clone();
    let previous = tokio::task::spawn_blocking(move || {
        let previous = update_store
            .get_setting("registration_mode")?
            .map(|setting| setting.value)
            .unwrap_or_else(|| "invite".to_string());
        update_store.set_setting("registration_mode", &value, &actor_for_store)?;
        Ok::<String, String>(previous)
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?
    .map_err(AuthError::internal)?;
    let detail = format!("{} → {}", previous, mode.as_str());
    store.audit(&actor, "修改注册方式", "registration_mode", &detail, "");
    Ok(Json(json!({
        "mode": mode.as_str(),
        "inviteRequired": mode == RegistrationMode::Invite,
        "registrationOpen": mode != RegistrationMode::Closed,
        "previousMode": previous,
    }))
    .into_response())
}

fn apply_community_qr_headers(response: &mut Response, cache_control: &'static str) {
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        axum::http::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("cross-origin"),
    );
}

fn community_qr_missing_response(code: &'static str, message: &str) -> Response {
    let mut response = (
        StatusCode::NOT_FOUND,
        Json(json!({ "code": code, "message": message })),
    )
        .into_response();
    apply_community_qr_headers(&mut response, "no-store");
    response
}

async fn community_qr_info(State(ctx): State<Arc<Ctx>>) -> Response {
    let now = chrono::Utc::now().timestamp();
    let data_root = ctx.data_root.clone();
    let view = tokio::task::spawn_blocking(move || {
        let meta = community_qr::read_meta(&data_root);
        let exists = community_qr::image_exists(&data_root);
        community_qr::public_view(meta.as_ref(), exists, now)
    })
    .await
    .unwrap_or_else(|_| community_qr::public_view(None, false, now));
    let mut response = Json(view).into_response();
    apply_community_qr_headers(&mut response, "no-store");
    response
}

async fn community_qr_image(
    State(ctx): State<Arc<Ctx>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let now = chrono::Utc::now().timestamp();
    let data_root = ctx.data_root.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        let Some(meta) = community_qr::read_meta(&data_root) else {
            return Err(("qr_not_found", "尚未配置社群二维码。"));
        };
        if meta.expires_at_unix <= now {
            return Err(("qr_expired", "社群二维码已过期。"));
        }
        match std::fs::read(community_qr::image_path(&data_root)) {
            Ok(bytes) => Ok((meta, bytes)),
            Err(_) => Err(("qr_not_found", "社群二维码图片不存在。")),
        }
    })
    .await;
    let (meta, bytes) = match loaded {
        Ok(Ok(value)) => value,
        Ok(Err((code, message))) => return community_qr_missing_response(code, message),
        Err(_) => return community_qr_missing_response("qr_not_found", "社群二维码读取失败。"),
    };
    let etag = format!("\"{}\"", meta.version);
    if let Some(value) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
    {
        if value.split(',').any(|item| item.trim() == etag) {
            let mut response = StatusCode::NOT_MODIFIED.into_response();
            apply_community_qr_headers(&mut response, "public, max-age=31536000, immutable");
            if let Ok(value) = HeaderValue::from_str(&etag) {
                response.headers_mut().insert(header::ETAG, value);
            }
            return response;
        }
    }
    let version_matches = query
        .get("v")
        .map(|value| value == &meta.version)
        .unwrap_or(false);
    let cache_control = if version_matches {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = bytes.into_response();
    if let Ok(value) = HeaderValue::from_str(&meta.content_type) {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
    apply_community_qr_headers(&mut response, cache_control);
    response
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminCommunityQrReq {
    image_base64: String,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    ttl_days: Option<i64>,
}

fn community_qr_admin_view(
    meta: Option<&community_qr::CommunityQrMeta>,
    exists: bool,
    now: i64,
) -> Value {
    let mut view = community_qr::public_view(meta, exists, now);
    if let Some(meta) = meta.filter(|_| exists) {
        view["updatedBy"] = json!(meta.updated_by);
        view["sha256"] = json!(meta.sha256);
        view["size"] = json!(meta.size);
    }
    view
}

async fn admin_community_qr(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    require_internal(&ctx, &headers)?;
    let now = chrono::Utc::now().timestamp();
    let data_root = ctx.data_root.clone();
    let view = tokio::task::spawn_blocking(move || {
        let meta = community_qr::read_meta(&data_root);
        let exists = community_qr::image_exists(&data_root);
        community_qr_admin_view(meta.as_ref(), exists, now)
    })
    .await
    .map_err(|error| AuthError::internal(error.to_string()))?;
    Ok(Json(view).into_response())
}

async fn admin_set_community_qr(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<AdminCommunityQrReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let now = chrono::Utc::now().timestamp();
    let (bytes, content_type) = community_qr::decode_upload(&req.image_base64)
        .map_err(|error| AuthError::bad_request("invalid_qr_image", error))?;
    let expires_at_unix =
        community_qr::resolve_expiry(req.expires_at.as_deref(), req.ttl_days, now)
            .map_err(|error| AuthError::bad_request("invalid_qr_expiry", error))?;
    let sha256 = sha256_hex(&bytes);
    let version = format!("{}-{}", now, &sha256[..12]);
    let meta = community_qr::CommunityQrMeta {
        version,
        updated_at: community_qr::format_rfc3339(now),
        updated_at_unix: now,
        updated_by: actor.clone(),
        content_type: content_type.to_string(),
        sha256,
        size: bytes.len(),
        expires_at: community_qr::format_rfc3339(expires_at_unix),
        expires_at_unix,
    };
    let save_root = ctx.data_root.clone();
    let meta_for_save = meta.clone();
    tokio::task::spawn_blocking(move || community_qr::save(&save_root, &meta_for_save, &bytes))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "更新社群二维码",
            "community_qr",
            &format!(
                "version={} expires_at={} size={}",
                meta.version, meta.expires_at, meta.size
            ),
            "",
        );
    }
    Ok(Json(community_qr_admin_view(Some(&meta), true, now)).into_response())
}

async fn admin_delete_community_qr(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let data_root = ctx.data_root.clone();
    let removed = tokio::task::spawn_blocking(move || community_qr::remove(&data_root))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    if removed {
        if let Some(store) = &ctx.store {
            store.audit(&actor, "删除社群二维码", "community_qr", "removed", "");
        }
    }
    Ok(Json(json!({ "removed": removed })).into_response())
}

async fn admin_invites(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<InviteListReq>,
) -> Result<Response, AuthError> {
    require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let mut invites = tokio::task::spawn_blocking(move || store.list_invites(req.limit))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    for invite in &mut invites {
        let Some(cipher) = invite.code_cipher.as_deref() else {
            continue;
        };
        match auth::decrypt_invite_code(cipher, &ctx.config.auth_secret) {
            Ok(code) => {
                invite.code = Some(code);
                invite.code_state = "available".to_string();
            }
            Err(error) => {
                eprintln!("邀请码 #{} 解密失败：{error}", invite.id);
                invite.code_state = "unreadable".to_string();
            }
        }
    }
    Ok(Json(json!({ "invites": invites })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InviteCreateReq {
    #[serde(default = "default_invite_count")]
    count: u32,
    #[serde(default = "default_invite_days")]
    days: u32,
    #[serde(default)]
    note: String,
}

fn default_invite_count() -> u32 {
    1
}

fn default_invite_days() -> u32 {
    7
}

async fn admin_invite_create(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<InviteCreateReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let count = req.count.clamp(1, 50);
    let days = req.days.clamp(1, 30);
    let note = req.note.chars().take(100).collect::<String>();
    let secret = ctx.config.auth_secret.clone();
    let mut created = Vec::new();
    for _ in 0..count {
        let mut stored: Option<(u64, String)> = None;
        let mut last_error = String::new();
        for _ in 0..8 {
            let code = auth::random_invite_code();
            let hmac = auth::invite_hmac(&code, &secret);
            let prefix = code.chars().take(3).collect::<String>();
            let cipher = auth::encrypt_invite_code(&code, &secret).map_err(AuthError::internal)?;
            let store = store.clone();
            let note = note.clone();
            let actor = actor.clone();
            let result = tokio::task::spawn_blocking(move || {
                store.create_invite(&hmac, &prefix, &cipher, days, &note, &actor)
            })
            .await
            .map_err(|error| AuthError::internal(error.to_string()))?;
            match result {
                Ok(id) => {
                    stored = Some((id, code));
                    break;
                }
                Err(message) => {
                    last_error = message;
                    if !last_error.contains("Duplicate") {
                        return Err(AuthError::internal(last_error));
                    }
                }
            }
        }
        let Some((id, code)) = stored else {
            return Err(AuthError::internal(format!("生成邀请码失败：{last_error}")));
        };
        created.push(json!({ "id": id, "code": code }));
    }
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "生成邀请码",
            "invite",
            &format!("count={count}, days={days}"),
            "",
        );
    }
    Ok(Json(json!({ "invites": created })).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InviteRevokeReq {
    id: u64,
}

async fn admin_invite_revoke(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<InviteRevokeReq>,
) -> Result<Response, AuthError> {
    let actor = require_internal(&ctx, &headers)?;
    let store = require_store(&ctx)?;
    let id = req.id;
    tokio::task::spawn_blocking(move || store.revoke_invite(id))
        .await
        .map_err(|error| AuthError::internal(error.to_string()))?
        .map_err(AuthError::internal)?;
    if let Some(store) = &ctx.store {
        store.audit(
            &actor,
            "作废邀请码",
            &format!("invite#{id}"),
            "管理员作废未使用的邀请码",
            "",
        );
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn quote_hub_loop(ctx: Arc<Ctx>) {
    let mut ticker = tokio::time::interval(Duration::from_secs(10));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_fund_count = 0;
    loop {
        ticker.tick().await;
        let active: HashSet<String> = match ctx.last_seen.lock() {
            Ok(seen) => seen
                .iter()
                .filter(|(_, at)| at.elapsed() < Duration::from_secs(300))
                .map(|(key, _)| key.clone())
                .collect(),
            Err(_) => continue,
        };
        let users: Vec<_> = match ctx.users.lock() {
            Ok(users) => users
                .iter()
                .filter(|(key, _)| {
                    active.contains(*key)
                        || (ctx.config.auth_mode == AuthMode::Legacy && key.starts_with("t:"))
                })
                .map(|(_, user)| user.clone())
                .collect(),
            Err(_) => continue,
        };
        let mut seen = HashSet::new();
        let mut funds = Vec::new();
        let mut etf_symbols = HashSet::new();
        for user in users {
            let board = match user.state.board.lock() {
                Ok(board) => board,
                Err(_) => continue,
            };
            for holding in &board.holdings {
                if seen.insert(holding.fund.code.clone()) {
                    funds.push(holding.fund.clone());
                }
                if let Some(symbol) = board
                    .snapshots
                    .get(holding.id())
                    .and_then(|snapshot| snapshot.target_etf_code.as_deref())
                    .and_then(etf_quote_symbol)
                {
                    etf_symbols.insert(symbol);
                }
            }
        }
        ctx.metrics
            .active_funds
            .store(funds.len(), Ordering::Relaxed);
        if funds.len() != last_fund_count {
            eprintln!("报价中心：{} 只基金", funds.len());
            last_fund_count = funds.len();
        }
        if !funds.is_empty() {
            ctx.quotes.refresh(funds).await;
        }
        if !etf_symbols.is_empty() {
            ctx.quotes.refresh_etfs(etf_symbols).await;
        }
    }
}

fn rss_kb() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        return status.lines().find_map(|line| {
            let value = line.strip_prefix("VmRSS:")?;
            value.split_whitespace().next()?.parse().ok()
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn metrics_snapshot(ctx: &Ctx) -> Value {
    let loaded_users = ctx.users.lock().map(|users| users.len()).unwrap_or(0);
    let active_users = ctx
        .last_seen
        .lock()
        .map(|seen| {
            seen.values()
                .filter(|at| at.elapsed() < Duration::from_secs(300))
                .count()
        })
        .unwrap_or(0);
    let hub = ctx.quotes.stats();
    let upstream = ctx.market.stats();
    let (refresh_count, refresh_p50, refresh_p95) = ctx.metrics.stats();
    let snapshot_total = hub.snapshot_hits + hub.snapshot_misses;
    let snapshot_hit_rate = if snapshot_total == 0 {
        0.0
    } else {
        (hub.snapshot_hits as f64 * 1000.0 / snapshot_total as f64).round() / 10.0
    };
    json!({
        "activeUsers": active_users,
        "loadedUsers": loaded_users,
        "activeFunds": ctx.metrics.active_funds.load(Ordering::Relaxed),
        "quoteFunds": hub.funds,
        "snapshotHits": hub.snapshot_hits,
        "snapshotMisses": hub.snapshot_misses,
        "snapshotHitRate": snapshot_hit_rate,
        "navHits": hub.nav_hits,
        "navMisses": hub.nav_misses,
        "upstreamRequests": upstream.requests,
        "upstreamFailures": upstream.failures,
        "refreshCount": refresh_count,
        "refreshP50Ms": refresh_p50,
        "refreshP95Ms": refresh_p95,
        "rssKb": rss_kb(),
        "uptimeSeconds": ctx.started.elapsed().as_secs(),
    })
}

async fn metrics_loop(ctx: Arc<Ctx>) {
    let mut ticker = tokio::time::interval(Duration::from_secs(300));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        eprintln!("监控：{}", metrics_snapshot(&ctx));
    }
}

// 云端同步数据只保存持仓，不带本地净值缓存。新账号首次同步时云端看板可能
// 没有 snapshots，管理后台会把它统计成“待估值”。这里定时用公开净值源给
// 缺失 history 的持仓补一份云端快照，不改持仓、不改同步版本。
const NAV_BACKFILL_INTERVAL: Duration = Duration::from_secs(300);

fn board_missing_nav_funds(board: &Board) -> Vec<Fund> {
    board
        .holdings
        .iter()
        .filter(|holding| {
            board
                .snapshots
                .get(holding.id())
                .is_none_or(|snapshot| snapshot.history.is_empty())
        })
        .map(|holding| holding.fund.clone())
        .collect()
}

fn apply_nav_history(board: &mut Board, code: &str, navs: &[Nav]) -> bool {
    if navs.is_empty() {
        return false;
    }
    board
        .snapshots
        .entry(code.to_string())
        .or_default()
        .merge_history(navs);
    true
}

async fn backfill_board_navs(ctx: &Ctx, board: &mut Board) -> usize {
    let missing = board_missing_nav_funds(board);
    if missing.is_empty() {
        return 0;
    }
    let semaphore = Arc::new(tokio::sync::Semaphore::new(4));
    let mut tasks = tokio::task::JoinSet::new();
    for fund in missing {
        let quotes = ctx.quotes.clone();
        let semaphore = semaphore.clone();
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await.ok();
            let navs = quotes.nav_history(&fund, false).await;
            (fund.code, navs)
        });
    }
    let mut filled = 0;
    while let Some(result) = tasks.join_next().await {
        if let Ok((code, Some(navs))) = result {
            if apply_nav_history(board, &code, &navs) {
                filled += 1;
            }
        }
    }
    filled
}

async fn nav_backfill_loop(ctx: Arc<Ctx>) {
    let mut ticker = tokio::time::interval(NAV_BACKFILL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        let Some(store) = ctx.store.clone() else {
            continue;
        };
        let rows = match tokio::task::spawn_blocking(move || store.holding_boards()).await {
            Ok(Ok(rows)) => rows,
            _ => continue,
        };
        let mut boards = 0usize;
        let mut filled = 0usize;
        for row in rows {
            let Ok(parsed) = serde_json::from_str::<Value>(&row.board_json) else {
                continue;
            };
            let wrapped = parsed.get("board").cloned().unwrap_or(parsed);
            let Ok(mut board) = serde_json::from_value::<Board>(wrapped) else {
                continue;
            };
            if board.holdings.is_empty() {
                continue;
            }
            let count = backfill_board_navs(&ctx, &mut board).await;
            if count == 0 {
                continue;
            }
            let Ok(serialized) = serde_json::to_string(&board) else {
                continue;
            };
            let expected = row.board_json.clone();
            let hash = row.board_key.clone();
            let Some(store) = ctx.store.clone() else {
                continue;
            };
            let saved = tokio::task::spawn_blocking(move || {
                store.save_board_if_unchanged(&hash, &expected, &serialized)
            })
            .await;
            if !matches!(saved, Ok(Ok(true))) {
                continue;
            }
            // 该账号当前有驻留内存的会话时，把补到的快照同步进内存看板，
            // 免得下次同步合并用内存里的空快照把刚补好的云端数据覆盖掉。
            let target = ctx.users.lock().ok().and_then(|users| {
                users
                    .values()
                    .find(|user| user.board_key == row.board_key)
                    .cloned()
            });
            if let Some(user) = target {
                if let Ok(mut memory) = user.state.board.lock() {
                    let codes: Vec<String> = memory
                        .holdings
                        .iter()
                        .map(|holding| holding.id().to_string())
                        .filter(|code| {
                            memory
                                .snapshots
                                .get(code)
                                .is_none_or(|snapshot| snapshot.history.is_empty())
                        })
                        .collect();
                    for code in codes {
                        if let Some(navs) = board
                            .snapshots
                            .get(&code)
                            .map(|snapshot| snapshot.history.clone())
                        {
                            apply_nav_history(&mut memory, &code, &navs);
                        }
                    }
                }
            }
            boards += 1;
            filled += count;
        }
        if filled > 0 {
            eprintln!("云端净值回填：{boards} 个看板补全 {filled} 只基金");
        }
    }
}

async fn background(ctx: Arc<Ctx>) {
    let mut ticker = tokio::time::interval(Duration::from_secs(15));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let limit = Arc::new(tokio::sync::Semaphore::new(4));
    let mut last_login_log_prune = Instant::now();
    let mut last_holiday_sync: Option<Instant> = None;
    let mut last_national_team_warm: Option<Instant> = None;
    loop {
        ticker.tick().await;
        if last_national_team_warm.is_none_or(|last| last.elapsed() >= Duration::from_secs(30 * 60))
        {
            last_national_team_warm = Some(Instant::now());
            let cache = ctx.cache.clone();
            tokio::spawn(async move {
                // 每日份额与净值更新后由后台预热共享视图；数据已覆盖最新交易日时命中缓存，零上游请求。
                let _ = funddesk_service::national_team::national_team(&cache, false).await;
            });
        }
        if last_holiday_sync.is_none_or(|last| last.elapsed() >= Duration::from_secs(60 * 60)) {
            last_holiday_sync = Some(Instant::now());
            let today = funddesk_core::sip::schedule_date_in_shanghai(chrono::Utc::now());
            let _ =
                funddesk_service::sip_holiday::ensure_upcoming_exchange_holiday_calendars(today)
                    .await;
        }
        if last_login_log_prune.elapsed() >= Duration::from_secs(24 * 60 * 60) {
            if let Some(store) = ctx.store.clone() {
                let _ = tokio::task::spawn_blocking(move || {
                    store.purge_login_logs(LOGIN_LOG_RETENTION_DAYS)
                })
                .await;
            }
            last_login_log_prune = Instant::now();
        }
        {
            let mut seen = match ctx.last_seen.lock() {
                Ok(seen) => seen,
                Err(_) => continue,
            };
            let mut users = match ctx.users.lock() {
                Ok(users) => users,
                Err(_) => continue,
            };
            let idle = Duration::from_secs(600);
            users.retain(|token, _| seen.get(token).is_some_and(|at| at.elapsed() < idle));
            seen.retain(|_, at| at.elapsed() < idle);
            if users.len() > MAX_LOADED_USERS {
                let mut loaded = seen
                    .iter()
                    .map(|(token, at)| (token.clone(), *at))
                    .collect::<Vec<_>>();
                loaded.sort_by_key(|(_, at)| *at);
                for (token, _) in loaded.into_iter().take(users.len() - MAX_LOADED_USERS) {
                    users.remove(&token);
                }
            }
        }
        let active = {
            let seen = match ctx.last_seen.lock() {
                Ok(seen) => seen,
                Err(_) => continue,
            };
            let users = match ctx.users.lock() {
                Ok(users) => users,
                Err(_) => continue,
            };
            users
                .iter()
                .filter(|(token, _)| {
                    seen.get(*token)
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(300))
                })
                .take(50)
                .map(|(_, user)| user.clone())
                .collect::<Vec<_>>()
        };
        for user in active {
            let ctx = ctx.clone();
            let limit = limit.clone();
            tokio::spawn(async move {
                let Ok(_permit) = limit.clone().acquire_owned().await else {
                    return;
                };
                let _ = refresh_all(&ctx, &user, false).await;
            });
        }
    }
}

async fn invoke(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Json(req): Json<InvokeReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let legacy = ctx.config.auth_mode == AuthMode::Legacy;
    let (user, dirty) = if legacy {
        let supplied = headers
            .get("x-funddesk-token")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let user = ctx
            .user(supplied)
            .await
            .ok_or_else(|| (StatusCode::UNAUTHORIZED, "访问令牌无效。".to_string()))?;
        ctx.touch(&user, None);
        (user, false)
    } else {
        let session = ctx
            .auth_user(&headers)
            .await
            .map_err(|error| (error.status, error.message))?;
        if session.user.must_change_password.load(Ordering::Relaxed) {
            return Err((
                StatusCode::FORBIDDEN,
                "请先修改密码后再使用基金看板。".to_string(),
            ));
        }
        (session.user, true)
    };
    let mut result = dispatch(&ctx, &user, &req.cmd, req.args).await;
    if let Ok(value) = &mut result {
        redact_data_dir(value);
    }
    if result.is_ok() && may_update_board(&req.cmd) {
        if dirty {
            if is_mutating(&req.cmd) {
                user.dirty.store(true, Ordering::Relaxed);
                let base = user.sync.lock().map(|sync| sync.version).unwrap_or(0);
                mark_workspace_unsynced(&user, base);
            }
        } else {
            persist_board(&ctx, &user, true).await;
        }
    }
    result
        .map(Json)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))
}

async fn dispatch(ctx: &Ctx, user: &WebUser, cmd: &str, args: Value) -> Result<Value, String> {
    let state = &user.state;
    match cmd {
        "bootstrap" => to_value(service::bootstrap(state)),
        "board_refresh_remaining" => to_value(service::board_refresh_remaining(state)),
        "log_frontend" => {
            let args: LogFrontendArgs = parse(args)?;
            service::append_frontend_log(state, &args.entries)?;
            Ok(Value::Null)
        }
        "read_frontend_log" => to_value(service::read_frontend_log(state)),
        "cleanup_useless_files" => to_value(service::cleanup_useless_files(state)),
        "refresh_board" => to_value(refresh_all(ctx, user, true).await?),
        "indices" => {
            let args: RefreshArgs = parse(args)?;
            if args.refresh {
                refresh_indices(ctx).await;
            }
            let latest = ctx.index_quotes.lock().unwrap();
            to_value(&*latest)
        }
        "asian_indices" => {
            let quotes = service::asian_indices(state).await;
            if quotes.is_empty() {
                return Err("暂未取得日韩指数报价".to_string());
            }
            to_value(quotes)
        }
        "red_index_valuation" => {
            let args: RedIndexArgs = parse(args)?;
            to_value(service::red_index_valuation(state, args.force).await?)
        }
        "index_trend" => {
            let args: IndexArgs = parse(args)?;
            let index = MarketIndex::from_raw(&args.index).ok_or_else(|| "未知指数".to_string())?;
            let trend = service::index_trend(state, index).await?;
            to_value(TrendView {
                trend,
                session: index_session(index),
            })
        }
        "index_history" => {
            let args: IndexHistoryArgs = parse(args)?;
            let index = MarketIndex::from_raw(&args.index).ok_or_else(|| "未知指数".to_string())?;
            to_value(service::index_history(state, index, args.months, args.force).await?)
        }
        "index_bars" => {
            let args: IndexHistoryArgs = parse(args)?;
            let index = MarketIndex::from_raw(&args.index).ok_or_else(|| "未知指数".to_string())?;
            to_value(service::index_bars(state, index, args.months, args.force).await?)
        }
        "search_funds" => {
            let args: SearchArgs = parse(args)?;
            to_value(service::search_funds(state, &args.keyword).await?)
        }
        "add_fund" => {
            let args: AddFundArgs = parse(args)?;
            to_value(service::add_fund(state, &args.code, args.group.as_deref()).await?)
        }
        "remove_fund" => {
            let args: CodeArgs = parse(args)?;
            to_value(service::remove_fund(state, &args.code)?)
        }
        "set_holding" => {
            let args: SetHoldingArgs = parse(args)?;
            to_value(service::set_holding(
                state,
                &args.code,
                args.shares,
                args.cost,
            )?)
        }
        "save_settings" => {
            let args: SettingsArgs = parse(args)?;
            to_value(service::save_settings(state, &args.theme, args.interval)?)
        }
        "save_menu_bar" => {
            let args: MenuBarArgs = parse(args)?;
            to_value(service::save_menu_bar(state, args.visible, &args.items)?)
        }
        "save_visible_columns" => {
            let args: ColumnsArgs = parse(args)?;
            to_value(service::save_visible_columns(state, &args.columns)?)
        }
        "reorder_columns" => {
            let args: ColumnsArgs = parse(args)?;
            to_value(service::reorder_columns(state, &args.columns)?)
        }
        "move_fund" => {
            let args: MoveFundArgs = parse(args)?;
            to_value(service::move_fund(
                state,
                &args.code,
                &args.target,
                args.after,
                &args.visible,
            )?)
        }
        "set_groups" => {
            let args: GroupsArgs = parse(args)?;
            to_value(service::set_groups(state, &args.code, &args.groups)?)
        }
        "move_detail_tab" => {
            let args: MoveTabArgs = parse(args)?;
            to_value(service::move_detail_tab(state, &args.source, &args.target)?)
        }
        "fund_temperature" => {
            let args: CodeForceArgs = parse(args)?;
            let force = args.force.unwrap_or(false);
            to_value(service::fund_temperature(state, &args.code, force).await?)
        }
        "fund_detail" => {
            let args: CodeForceArgs = parse(args)?;
            let force = args.force.unwrap_or(false);
            to_value(service::fund_detail(state, &args.code, force).await?)
        }
        "fund_theme_news" => {
            let args: CodeForceArgs = parse(args)?;
            let force = args.force.unwrap_or(false);
            to_value(service::fund_theme_news(state, &args.code, force).await?)
        }
        "fund_disclosure" => {
            let args: CodeArgs = parse(args)?;
            to_value(service::fund_disclosure(state, &args.code).await?)
        }
        "fund_fee_rate" => {
            let args: CodeArgs = parse(args)?;
            to_value(service::fund_fee_rate(state, &args.code).await?)
        }
        "stock_history" => {
            let args: StockArgs = parse(args)?;
            to_value(
                service::stock_history(state, &args.symbol, args.range.unwrap_or_default()).await?,
            )
        }
        "market_center" => {
            let args: MarketArgs = parse(args)?;
            to_value(service::market_center(state, &args.category, &args.period).await)
        }
        "national_team" => {
            let args: RedIndexArgs = parse(args)?;
            to_value(service::national_team_view(state, args.force).await)
        }
        "futures_quotes" => to_value(service::futures_quotes(state).await?),
        "search_futures" => {
            let args: SearchArgs = parse(args)?;
            to_value(service::search_futures(state, &args.keyword).await?)
        }
        "add_futures" => {
            let args: AddFuturesArgs = parse(args)?;
            to_value(service::add_futures(state, &args.symbol, &args.title).await?)
        }
        "remove_futures" => {
            let args: SymbolArgs = parse(args)?;
            to_value(service::remove_futures(state, &args.symbol).await?)
        }
        "reorder_futures" => {
            let args: OrderArgs = parse(args)?;
            service::reorder_futures(state, args.order)?;
            Ok(Value::Null)
        }
        "futures_intraday" => {
            let args: SymbolArgs = parse(args)?;
            to_value(service::futures_intraday(state, &args.symbol).await?)
        }
        "futures_detail" => {
            let args: SymbolArgs = parse(args)?;
            to_value(service::futures_detail(state, &args.symbol).await?)
        }
        "import_holdings" => {
            let args: ImportArgs = parse(args)?;
            to_value(service::import_holdings(state, args.rows, args.overwrite).await?)
        }
        "restore_board_backup" => {
            let args: TextArgs = parse(args)?;
            restore_board_backup(state, &args.text)
        }
        "preview_board_backup" => {
            let args: TextArgs = parse(args)?;
            preview_board_backup(&args.text)
        }
        "board_backup_data" => {
            let args: BackupDataArgs = parse(args)?;
            board_backup_data(state, args.portable)
        }
        "holdings_backup_text" => holdings_backup_text(state),
        "holdings_template_text" => Ok(json!(include_str!(
            "../../../src/holdings-import-template.txt"
        ))),
        "read_holdings_import_file"
        | "read_board_backup"
        | "export_board_backup"
        | "export_board_portable"
        | "export_holdings_backup"
        | "save_mobile_image" => Err("网页版通过浏览器完成文件读写。".to_string()),
        "open_data_directory" => Err("网页版没有可直接打开的本地目录。".to_string()),
        "choose_temperature_folder"
        | "create_temperature_export_folder"
        | "write_temperature_assets"
        | "write_temperature_video"
        | "open_temperature_folder"
        | "choose_red_index_poster_folder"
        | "write_red_index_posters" => Err("网页版暂不支持导出到本地文件夹。".to_string()),
        other => Err(format!("网页版暂不支持该命令：{other}")),
    }
}

async fn refresh_all(
    ctx: &Ctx,
    user: &WebUser,
    manual: bool,
) -> Result<service::BoardView, String> {
    let state = &user.state;
    if !service::try_begin_refresh(state, false) {
        return Ok(service::bootstrap(state).board);
    }
    {
        let mut last = user.last_board_refresh.lock().unwrap();
        if last.is_some_and(|at| at.elapsed() < WEB_REFRESH_INTERVAL) {
            drop(last);
            service::finish_refresh(state, false);
            return Ok(service::bootstrap(state).board);
        }
        *last = Some(Instant::now());
    }
    let refresh_started = Instant::now();
    let (view, ()) = tokio::join!(service::refresh_board(state, manual), refresh_indices(ctx));
    ctx.metrics
        .record(refresh_started.elapsed().as_millis() as u64);
    service::finish_refresh(state, true);
    if ctx.config.auth_mode == AuthMode::Legacy {
        persist_board(ctx, user, false).await;
    }
    Ok(view)
}

fn is_mutating(cmd: &str) -> bool {
    matches!(
        cmd,
        "add_fund"
            | "remove_fund"
            | "set_holding"
            | "save_settings"
            | "save_menu_bar"
            | "save_visible_columns"
            | "reorder_columns"
            | "move_fund"
            | "set_groups"
            | "move_detail_tab"
            | "import_holdings"
            | "restore_board_backup"
            | "add_futures"
            | "remove_futures"
            | "reorder_futures"
    )
}

fn may_update_board(cmd: &str) -> bool {
    is_mutating(cmd) || matches!(cmd, "fund_detail" | "fund_temperature")
}

fn board_hash(board: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    board.hash(&mut hasher);
    hasher.finish()
}

/// 重启恢复看板后把当前内容视为已落库，避免所有活跃用户同时重写整份看板。
fn seed_user_hashes(user: &WebUser, board: &str) {
    let digest = board_hash(board);
    if let Ok(mut last) = user.last_cache_hash.lock() {
        *last = Some(digest);
    }
    if let Ok(mut last) = user.last_db_hash.lock() {
        *last = Some(digest);
    }
    if let Ok(mut last) = user.last_db_persist.lock() {
        *last = Some(Instant::now());
    }
}

async fn persist_board(ctx: &Ctx, user: &WebUser, force: bool) {
    let board = match user.state.board.lock() {
        Ok(board) => board.clone(),
        Err(_) => return,
    };
    let Ok(board) = serde_json::to_string(&board) else {
        return;
    };
    let digest = board_hash(&board);
    let cache_changed = user
        .last_cache_hash
        .lock()
        .map(|last| last.is_none_or(|value| value != digest))
        .unwrap_or(true);
    if force || cache_changed {
        ctx.cache_board(&user.board_key, &board).await;
        if let Ok(mut last) = user.last_cache_hash.lock() {
            *last = Some(digest);
        }
    }
    let db_changed = user
        .last_db_hash
        .lock()
        .map(|last| last.is_none_or(|value| value != digest))
        .unwrap_or(true);
    let db_due = user
        .last_db_persist
        .lock()
        .map(|last| last.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)))
        .unwrap_or(true);
    if force || (db_changed && db_due) {
        ctx.save_board(&user.board_key, &board, user.state.storage.directory())
            .await;
        if let Ok(mut last) = user.last_db_hash.lock() {
            *last = Some(digest);
        }
        if let Ok(mut last) = user.last_db_persist.lock() {
            *last = Some(Instant::now());
        }
    }
}

async fn refresh_indices(ctx: &Ctx) {
    let Ok(_guard) = ctx.index_fetch.try_lock() else {
        return;
    };
    {
        let mut last = ctx.last_indices_refresh.lock().unwrap();
        if last.is_some_and(|at| at.elapsed() < WEB_REFRESH_INTERVAL) {
            return;
        }
        *last = Some(Instant::now());
    }
    let quotes = ctx.market.indices().await.unwrap_or_default();
    ctx.index_quotes.lock().unwrap().record(quotes);
}

fn restore_board_backup(state: &AppState, text: &str) -> Result<Value, String> {
    if text.len() as u64 > 64 * 1024 * 1024 {
        return Err("完整备份超过 64 MB。".to_string());
    }
    let backup = BoardBackup::decode(text.as_bytes()).map_err(|error| error.to_string())?;
    if backup.board.holdings.len() > MAX_HOLDINGS {
        return Err(format!(
            "备份有 {} 只基金，超过每账号 {MAX_HOLDINGS} 只上限",
            backup.board.holdings.len()
        ));
    }
    if !service::try_begin_refresh(state, false) {
        return Err("基金数据正在刷新，请稍后重试。".to_string());
    }
    let result = {
        let mut current = state.board.lock().unwrap();
        let restored = backup.restored_board(&current);
        state
            .storage
            .save(&restored)
            .map(|_| {
                *current = restored;
            })
            .map_err(|error| error.to_string())
    };
    service::finish_refresh(state, false);
    result?;
    to_value(service::bootstrap(state).board)
}

fn preview_board_backup(text: &str) -> Result<Value, String> {
    let backup = BoardBackup::decode(text.as_bytes()).map_err(|error| error.to_string())?;
    to_value(json!({
        "text": text,
        "funds": backup.board.holdings.len(),
        "exceedsLimit": backup.board.holdings.len() > MAX_HOLDINGS,
        "maxFunds": MAX_HOLDINGS,
        "includesSettings": backup.includes_settings(),
        "includesSnapshots": backup.includes_snapshots(),
    }))
}

fn board_backup_data(state: &AppState, portable: bool) -> Result<Value, String> {
    let bytes = {
        let board = state.board.lock().unwrap();
        if portable {
            BoardBackup::export_portable(&board)
        } else {
            BoardBackup::export(&board)
        }
        .map_err(|error| error.to_string())?
    };
    if bytes.len() as u64 > 64 * 1024 * 1024 {
        return Err("备份超过 64 MB。".to_string());
    }
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let date = chrono::Local::now().format("%Y-%m-%d");
    let label = if portable {
        "便携备份"
    } else {
        "完整备份"
    };
    to_value(json!({
        "filename": format!("基金看板-{label}-{date}.json"),
        "text": text,
    }))
}

fn holdings_backup_text(state: &AppState) -> Result<Value, String> {
    let board = state.board.lock().unwrap();
    let text = funddesk_core::import::export_holdings_tsv(&board.holdings)
        .ok_or_else(|| "没有可导出的持仓。".to_string())?;
    to_value(text)
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|error| format!("参数无效：{error}"))
}

fn to_value<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

fn redact_data_dir(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(data_dir) = map.get_mut("dataDir") {
                if data_dir.is_string() {
                    *data_dir = Value::String(String::new());
                }
            }
            for child in map.values_mut() {
                redact_data_dir(child);
            }
        }
        Value::Array(items) => {
            for child in items {
                redact_data_dir(child);
            }
        }
        _ => {}
    }
}

fn web_board_json(state: &AppState) -> Result<Value, String> {
    let mut value = to_value(service::bootstrap(state).board)?;
    redact_data_dir(&mut value);
    Ok(value)
}

async fn cloud_board_json(state: &AppState, board: &Board) -> Result<Value, String> {
    let mut value = to_value(service::cloud_board_view(state, board).await)?;
    redact_data_dir(&mut value);
    Ok(value)
}

fn default_web_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("FundDeskWeb");
    }
    std::env::temp_dir().join("FundDeskWeb")
}

fn seed_if_empty(directory: &Path) {
    let source = funddesk_core::storage::default_data_dir();
    if directory.join("board.json").exists() || !source.join("board.json").exists() {
        return;
    }
    if std::fs::create_dir_all(directory).is_err() {
        return;
    }
    for name in ["board.json", "board.backup.json"] {
        let from = source.join(name);
        if from.exists() {
            let _ = std::fs::copy(&from, directory.join(name));
        }
    }
    println!("已从桌面数据目录复制初始看板：{}", source.display());
}

fn random_token() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    format!("{nanos:x}").chars().take(10).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        admin_fund_holdings, apply_nav_history, apply_sync_envelope, board_missing_nav_funds,
        gunzip, gzip, if_none_match_matches, marker_path, read_unsynced_board, redact_data_dir,
        snapshot_preview_view, sync_board_etag, sync_envelope, workspace_base_version,
        workspace_is_unsynced, AdminHolding, AdminHoldingUser, AuthError, RefreshMetrics,
        SyncEnvelope, WebUser,
    };
    use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
    use funddesk_core::model::{Board, Fund, Holding, Nav, Snapshot};
    use funddesk_core::provider::MarketClient;
    use funddesk_core::sources::Sources;
    use rust_decimal::Decimal;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    #[test]
    fn refresh_metrics_reports_p50_p95() {
        let metrics = RefreshMetrics::default();
        for value in [10, 20, 30, 40, 50] {
            metrics.record(value);
        }
        let (count, p50, p95) = metrics.stats();
        assert_eq!(count, 5);
        assert_eq!(p50, 30);
        assert_eq!(p95, 50);
    }

    #[tokio::test]
    async fn unknown_api_returns_not_found() {
        use axum::response::IntoResponse;
        let response = super::api_not_found().await.into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn registration_ip_limit_uses_distinct_rate_limit_error() {
        let error = AuthError::registration_ip_limit("当前网络最多注册 3 个账号。");
        assert_eq!(error.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(error.code, "registration_ip_limit");
        assert!(!error.captcha_required);
        assert_eq!(error.message, "当前网络最多注册 3 个账号。");
    }

    #[test]
    fn sync_snapshot_gzip_roundtrip() {
        let payload = br#"{"format":"funddesk-sync-v1","board":{"holdings":[]},"files":{}}"#;
        let compressed = gzip(payload).unwrap();
        assert_eq!(gunzip(&compressed).unwrap(), payload);
    }

    #[test]
    fn snapshot_preview_lists_holdings_and_futures() {
        let payload = serde_json::to_vec(&json!({
            "format": "funddesk-sync-v1",
            "board": {
                "holdings": [
                    {
                        "fund": {
                            "code": "005693",
                            "name": "广发中证军工ETF联接C",
                            "kind": "指数型",
                            "initials": "GFZZJG",
                            "pinyin": "guangfa"
                        },
                        "shares": "10000.00",
                        "costPerShare": "0.9500",
                        "groups": ["macd"]
                    },
                    {
                        "fund": {
                            "code": "000001",
                            "name": "华夏成长",
                            "kind": "",
                            "initials": "",
                            "pinyin": ""
                        }
                    }
                ]
            },
            "files": {
                "futures-watchlist.json": "[{\"symbol\":\"S\",\"title\":\"美国大豆\"},{\"symbol\":\"C\",\"title\":\"美国玉米\"}]",
                "futures-hidden.json": "[\"OIL\",\"XAU\"]",
                "futures-order.json": "[\"VX\",\"CHA50CFD\",\"CL\",\"GC\",\"SI\",\"HG\",\"CAD\",\"ES\",\"YM\",\"S\",\"C\"]"
            }
        }))
        .unwrap();
        let compressed = gzip(&payload).unwrap();
        let preview =
            snapshot_preview_view(&compressed, 6, 123, "2026-12-13 02:07:30".to_string()).unwrap();
        assert_eq!(preview.version, 6);
        assert_eq!(preview.bytes, 123);
        assert_eq!(preview.created_at, "2026-12-13 02:07:30");
        assert_eq!(preview.funds, 2);
        assert_eq!(preview.holding_funds, 1);
        assert_eq!(preview.items[0].code, "005693");
        assert_eq!(preview.items[0].shares.as_deref(), Some("10000.00"));
        assert_eq!(preview.items[0].cost_per_share.as_deref(), Some("0.9500"));
        assert_eq!(
            preview.items[0].groups,
            vec![funddesk_core::model::FundGroup::Macd]
        );
        assert!(preview.items[1].shares.is_none());
        assert_eq!(preview.futures.len(), 11);
        assert_eq!(
            preview
                .futures
                .iter()
                .map(|item| item.symbol.as_str())
                .collect::<Vec<_>>(),
            vec!["VX", "CHA50CFD", "CL", "GC", "SI", "HG", "CAD", "ES", "YM", "S", "C"]
        );
        assert_eq!(preview.futures[0].title, "VIX 恐慌指数期货");
        assert_eq!(preview.futures[9].title, "美国大豆");
        assert!(!preview
            .futures
            .iter()
            .any(|item| item.symbol == "OIL" || item.symbol == "XAU"));
    }

    #[test]
    fn sync_snapshot_rejects_invalid_gzip() {
        assert!(gunzip(b"not-gzip").is_err());
    }

    fn test_holding(code: &str, name: &str) -> Holding {
        Holding {
            fund: Fund {
                code: code.to_string(),
                name: name.to_string(),
                kind: String::new(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: None,
            cost_per_share: None,
            groups: None,
        }
    }

    fn test_nav(day: &str, value: i64) -> Nav {
        Nav {
            day: day.to_string(),
            value: Decimal::new(value, 2),
            rate: None,
            annualized_rate: None,
            cumulative_value: None,
            source: "天天基金".to_string(),
        }
    }

    #[test]
    fn missing_nav_funds_only_lists_holdings_without_history() {
        let mut snapshot = Snapshot::default();
        snapshot.merge_history(&[test_nav("2026-12-18", 123)]);
        let board = Board {
            holdings: vec![
                test_holding("502048", "易方达上证50指数(LOF)A"),
                test_holding("110019", "易方达深证100ETF联接A"),
            ],
            snapshots: HashMap::from([("502048".to_string(), snapshot)]),
            ..Board::default()
        };
        let missing = board_missing_nav_funds(&board);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].code, "110019");
    }

    #[test]
    fn apply_nav_history_fills_empty_snapshot_and_dedupes_days() {
        let mut board = Board {
            holdings: vec![test_holding("110019", "易方达深证100ETF联接A")],
            ..Board::default()
        };
        assert!(!apply_nav_history(&mut board, "110019", &[]));
        assert!(apply_nav_history(
            &mut board,
            "110019",
            &[test_nav("2026-12-17", 130), test_nav("2026-12-18", 135)]
        ));
        let snapshot = board.snapshots.get("110019").unwrap();
        assert_eq!(snapshot.history.len(), 2);
        assert_eq!(snapshot.nav().unwrap().day, "2026-12-18");
        assert_eq!(snapshot.nav().unwrap().value, Decimal::new(135, 2));
        // 重复回填同一天只更新当天记录，不累加
        assert!(apply_nav_history(
            &mut board,
            "110019",
            &[test_nav("2026-12-18", 136)]
        ));
        let snapshot = board.snapshots.get("110019").unwrap();
        assert_eq!(snapshot.history.len(), 2);
        assert_eq!(snapshot.nav().unwrap().value, Decimal::new(136, 2));
        assert!(board_missing_nav_funds(&board).is_empty());
    }

    fn test_user(directory: std::path::PathBuf, board: Board) -> WebUser {
        let sources = Sources::from_json(include_str!(
            "../../../src-tauri/resources/data-sources.json"
        ))
        .unwrap();
        let market = MarketClient::with_sources(sources).unwrap();
        let cache = funddesk_core::cache::ResearchCache::new(&directory);
        let state = funddesk_service::AppState::open_with(
            directory,
            market,
            cache,
            Arc::new(Mutex::new(None)),
        );
        *state.board.lock().unwrap() = board;
        WebUser {
            state,
            key: "t:test".to_string(),
            user_id: None,
            board_key: "test".to_string(),
            dirty: AtomicBool::new(false),
            sync_lock: tokio::sync::Mutex::new(()),
            must_change_password: AtomicBool::new(false),
            last_board_refresh: Mutex::new(None),
            last_db_touch: Mutex::new(None),
            last_db_persist: Mutex::new(None),
            last_cache_hash: Mutex::new(None),
            last_db_hash: Mutex::new(None),
            sync: Mutex::default(),
            sip_revision: std::sync::atomic::AtomicU64::new(0),
        }
    }

    #[test]
    fn sync_keeps_workspace_preferences_and_only_uploads_holdings() {
        let directory = temp_workspace("sync-preferences");
        let current = Board {
            holdings: vec![test_holding("007339", "本地基金")],
            appearance_theme: Some("dark".to_string()),
            refresh_interval: Some(30),
            fund_column_order: Some(vec!["name".to_string(), "value".to_string()]),
            hidden_fund_column_ids: Some(vec!["estimateTime".to_string()]),
            fund_detail_tab_order: Some(vec!["history".to_string(), "estimate".to_string()]),
            menu_bar_visible: Some(false),
            menu_bar_items: Some(vec!["rate".to_string()]),
            ..Board::default()
        };
        let user = test_user(directory, current);
        let incoming = SyncEnvelope {
            format: "funddesk-sync-v1".to_string(),
            board: Board {
                holdings: vec![test_holding("016843", "云端基金")],
                appearance_theme: Some("light".to_string()),
                refresh_interval: Some(5),
                fund_column_order: Some(vec!["name".to_string(), "code".to_string()]),
                hidden_fund_column_ids: Some(Vec::new()),
                ..Board::default()
            },
            files: HashMap::new(),
            sip: None,
        };

        apply_sync_envelope(&user, &incoming).unwrap();
        let board = user.state.board.lock().unwrap();
        assert_eq!(board.holdings[0].id(), "016843");
        assert_eq!(board.appearance_theme.as_deref(), Some("dark"));
        assert_eq!(board.refresh_interval, Some(30));
        assert_eq!(
            board.fund_column_order.as_deref(),
            Some(["name".to_string(), "value".to_string()].as_slice())
        );
        assert_eq!(
            board.hidden_fund_column_ids.as_deref(),
            Some(["estimateTime".to_string()].as_slice())
        );
        assert_eq!(
            board.fund_detail_tab_order.as_deref(),
            Some(["history".to_string(), "estimate".to_string()].as_slice())
        );
        assert_eq!(board.menu_bar_visible, Some(false));
        drop(board);

        let (envelope, text) = sync_envelope(&user).unwrap();
        assert_eq!(envelope.board.holdings[0].id(), "016843");
        assert_eq!(envelope.board.appearance_theme, None);
        assert_eq!(envelope.board.fund_column_order, None);
        assert_eq!(envelope.board.hidden_fund_column_ids, None);
        assert!(!text.contains("fundColumnOrder"));
        assert!(!text.contains("hiddenFundColumnIDs"));
    }

    #[test]
    fn web_responses_redact_nested_data_dir() {
        let mut value = json!({
            "board": { "dataDir": "<web-root>/fund/users/1", "rows": [] },
            "nested": [{ "dataDir": "<web-root>/fund/users/2" }]
        });
        redact_data_dir(&mut value);
        assert_eq!(value["board"]["dataDir"], "");
        assert_eq!(value["nested"][0]["dataDir"], "");
    }

    fn temp_workspace(label: &str) -> std::path::PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-webserve-{label}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn unsynced_marker_keeps_base_version_and_readable_board() {
        let directory = temp_workspace("unsynced");
        std::fs::write(directory.join("board.json"), br#"{"holdings":[]}"#).unwrap();
        assert!(!workspace_is_unsynced(&directory));
        std::fs::write(marker_path(&directory), b"7").unwrap();

        assert!(workspace_is_unsynced(&directory));
        assert_eq!(workspace_base_version(&directory), Some(7));
        assert_eq!(
            read_unsynced_board(&directory).as_deref(),
            Some(r#"{"holdings":[]}"#)
        );
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn unsynced_marker_rejects_unreadable_or_empty_board() {
        let directory = temp_workspace("unsynced-invalid");
        std::fs::write(directory.join("board.json"), b"not-json").unwrap();
        std::fs::write(marker_path(&directory), b"3").unwrap();
        assert!(read_unsynced_board(&directory).is_none());

        std::fs::write(directory.join("board.json"), b"   ").unwrap();
        assert!(read_unsynced_board(&directory).is_none());
        assert_eq!(workspace_base_version(&directory), Some(3));
        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn sync_board_etag_and_if_none_match() {
        let etag = sync_board_etag(7, 3);
        assert_eq!(etag, "\"7-3\"");
        let mut headers = HeaderMap::new();
        assert!(!if_none_match_matches(&headers, &etag));
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"7-3\""));
        assert!(if_none_match_matches(&headers, &etag));
        headers.insert(
            header::IF_NONE_MATCH,
            HeaderValue::from_static("W/\"7-3\", \"9-1\""),
        );
        assert!(if_none_match_matches(&headers, &etag));
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"7-2\""));
        assert!(!if_none_match_matches(&headers, &etag));
    }

    #[test]
    fn admin_fund_holdings_aggregates_users_and_values() {
        let users = vec![
            AdminHoldingUser {
                user_id: 1,
                phone: "13800000001".into(),
                synced_at: None,
                holdings: vec![AdminHolding {
                    code: "000001".into(),
                    name: "测试基金A".into(),
                    shares: Decimal::new(1000, 0),
                    value: Some(Decimal::new(12345, 2)),
                    cost: Some(Decimal::new(12000, 2)),
                }],
            },
            AdminHoldingUser {
                user_id: 2,
                phone: "13800000002".into(),
                synced_at: None,
                holdings: vec![
                    AdminHolding {
                        code: "000001".into(),
                        name: "测试基金A".into(),
                        shares: Decimal::new(2000, 0),
                        value: None,
                        cost: Some(Decimal::new(25000, 2)),
                    },
                    AdminHolding {
                        code: "000002".into(),
                        name: "测试基金B".into(),
                        shares: Decimal::new(500, 0),
                        value: Some(Decimal::new(5000, 0)),
                        cost: None,
                    },
                ],
            },
        ];

        let funds = admin_fund_holdings(&users);
        assert_eq!(funds.len(), 2);
        assert_eq!(funds[0].code, "000001");
        assert_eq!(funds[0].holder_count, 2);
        assert_eq!(funds[0].total_shares, 3000.0);
        assert_eq!(funds[0].total_value, Some(123.45));
        assert_eq!(funds[0].total_cost, Some(370.0));
        assert_eq!(funds[1].code, "000002");
        assert_eq!(funds[1].holder_count, 1);
    }
}
