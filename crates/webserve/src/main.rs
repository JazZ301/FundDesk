use axum::{
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use funddesk_core::backup::BoardBackup;
use funddesk_core::import::HoldingsImportRow;
use funddesk_core::market::{
    index_session, IndexTradingSession, IndexTrendData, MarketIndex, StockHistoryRange,
};
use funddesk_core::model::Fund;
use funddesk_core::provider::MarketClient;
use funddesk_core::sources::Sources;
use funddesk_service::{self as service, AppState};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower_http::services::{ServeDir, ServeFile};

mod redis;
mod store;

use redis::RedisClient;
use store::Store;

const WEB_REFRESH_INTERVAL: Duration = Duration::from_secs(10);
const DB_PERSIST_INTERVAL: Duration = Duration::from_secs(60);
const MAX_USERS: usize = 500;
// 实测 767 KB 看板约占 3.5–5 MB 常驻内存；200 用户冷启动峰值约 850 MB。
// 上限取 180，给 MySQL、Redis、Nginx 和系统留出安全余量。
const MAX_LOADED_USERS: usize = 180;
const USER_FILES: [&str; 2] = ["custom-futures.json", "futures-order.json"];

struct WebUser {
    state: AppState,
    hash: String,
    last_board_refresh: Mutex<Option<Instant>>,
    last_db_touch: Mutex<Option<Instant>>,
    last_db_persist: Mutex<Option<Instant>>,
    last_cache_hash: Mutex<Option<u64>>,
    last_db_hash: Mutex<Option<u64>>,
}

struct Ctx {
    data_root: PathBuf,
    market: MarketClient,
    cache: funddesk_core::cache::ResearchCache,
    catalog: Arc<Mutex<Option<Vec<Fund>>>>,
    store: Option<Store>,
    redis: Option<RedisClient>,
    users: Mutex<HashMap<String, Arc<WebUser>>>,
    token_dirs: Mutex<HashMap<String, PathBuf>>,
    index_quotes: Mutex<service::IndexRefreshView>,
    index_fetch: tokio::sync::Mutex<()>,
    last_indices_refresh: Mutex<Option<Instant>>,
    last_seen: Mutex<HashMap<String, Instant>>,
}

impl Ctx {
    async fn user(&self, token: &str) -> Option<Arc<WebUser>> {
        let hash = token_hash(token);
        if let Some(user) = self.users.lock().ok()?.get(&hash) {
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
        let user = Arc::new(WebUser {
            state,
            hash: hash.clone(),
            last_board_refresh: Mutex::default(),
            last_db_touch: Mutex::default(),
            last_db_persist: Mutex::default(),
            last_cache_hash: Mutex::default(),
            last_db_hash: Mutex::default(),
        });
        if let Some(board) = loaded.as_deref() {
            seed_user_hashes(&user, board);
        }
        self.users
            .lock()
            .ok()?
            .insert(hash, user.clone());
        Some(user)
    }

    async fn hydrate_board(&self, hash: &str, directory: &Path) -> Option<String> {
        if let Some(store) = &self.store {
            let store = store.clone();
            let hash = hash.to_string();
            if let Ok(files) =
                tokio::task::spawn_blocking(move || store.load_files(&hash)).await
            {
                if let Ok(files) = files {
                    for (name, content) in files {
                        if USER_FILES.contains(&name.as_str()) {
                            let _ = std::fs::write(directory.join(name), content);
                        }
                    }
                }
            }
        }
        let key = format!("funddesk:board:{hash}");
        let mut board = match &self.redis {
            Some(redis) => redis.get(&key).await,
            None => None,
        };
        if board.is_none() {
            if let Some(store) = &self.store {
                let store = store.clone();
                let hash = hash.to_string();
                board = tokio::task::spawn_blocking(move || store.load_board(&hash))
                    .await
                    .ok()
                    .and_then(|result| result.ok())
                    .flatten();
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

    fn touch(&self, user: &WebUser) {
        if let Ok(mut seen) = self.last_seen.lock() {
            seen.insert(user.hash.clone(), Instant::now());
        }
        if let Ok(mut touched) = user.last_db_touch.lock() {
            let due = touched.is_none_or(|at| at.elapsed() >= Duration::from_secs(60));
            if due {
                *touched = Some(Instant::now());
                if let Some(store) = &self.store {
                    let store = store.clone();
                    let hash = user.hash.clone();
                    tokio::task::spawn_blocking(move || store.touch(&hash));
                }
            }
        }
    }

    async fn create_user(&self, token: &str) -> Result<Arc<WebUser>, String> {
        if !valid_token(token) {
            return Err("访问令牌格式无效。".to_string());
        }
        let hash = token_hash(token);
        if let Some(user) = self.user(token).await {
            return Ok(user);
        }
        let (exists, full) = {
            let dirs = self.token_dirs.lock().map_err(|_| "用户表锁定失败".to_string())?;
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
        std::fs::create_dir_all(&directory).map_err(|error| format!("创建用户目录失败：{error}"))?;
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
        let user = Arc::new(WebUser {
            state,
            hash: hash.clone(),
            last_board_refresh: Mutex::default(),
            last_db_touch: Mutex::default(),
            last_db_persist: Mutex::default(),
            last_cache_hash: Mutex::default(),
            last_db_hash: Mutex::default(),
        });
        seed_user_hashes(&user, &empty);
        self.users
            .lock()
            .map_err(|_| "用户表锁定失败".to_string())?
            .insert(hash.clone(), user.clone());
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

fn token_hash(token: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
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
struct IdArgs {
    id: String,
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RestorePointView {
    id: String,
    created_at: String,
    funds: usize,
}

#[tokio::main]
async fn main() {
    let mut port: u16 = 8788;
    let mut data: Option<PathBuf> = None;
    let mut dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dist");
    let mut token: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => port = args.next().and_then(|value| value.parse().ok()).unwrap_or(port),
            "--data" => data = args.next().map(PathBuf::from),
            "--dist" => dist = args.next().map(PathBuf::from).unwrap_or(dist),
            "--token" => token = args.next(),
            other => eprintln!("忽略未知参数：{other}"),
        }
    }

    let directory = data.unwrap_or_else(default_web_dir);
    seed_if_empty(&directory);
    let sources =
        Sources::from_json(include_str!("../../../src-tauri/resources/data-sources.json"))
            .expect("内置数据源配置无效");
    let market = MarketClient::with_sources(sources).expect("创建行情客户端");
    let cache = funddesk_core::cache::ResearchCache::new(&directory);
    let catalog = Arc::new(Mutex::new(None));
    let store = std::env::var("FUNDDESK_MYSQL_URL")
        .ok()
        .and_then(|url| match Store::connect(&url) {
            Ok(store) => Some(store),
            Err(error) => {
                eprintln!("MySQL 连接失败，回退到文件存储：{error}");
                None
            }
        });
    let redis = std::env::var("FUNDDESK_REDIS_URL")
        .ok()
        .and_then(|url| RedisClient::from_url(&url));
    let legacy_token = token.unwrap_or_else(random_token);
    let legacy_hash = token_hash(&legacy_token);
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
    let mut users = HashMap::new();
    let legacy_user = Arc::new(WebUser {
        state: legacy_state,
        hash: legacy_hash.clone(),
        last_board_refresh: Mutex::default(),
        last_db_touch: Mutex::default(),
        last_db_persist: Mutex::default(),
        last_cache_hash: Mutex::default(),
        last_db_hash: Mutex::default(),
    });
    if let Ok(board) = std::fs::read_to_string(directory.join("board.json")) {
        seed_user_hashes(&legacy_user, &board);
    }
    users.insert(legacy_hash.clone(), legacy_user);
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
                    let hash = token_hash(&token);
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
        market,
        cache,
        catalog,
        store,
        redis,
        users: Mutex::new(users),
        token_dirs: Mutex::new(token_dirs),
        index_quotes: Mutex::default(),
        index_fetch: tokio::sync::Mutex::default(),
        last_indices_refresh: Mutex::default(),
        last_seen: Mutex::default(),
    });
    tokio::spawn(background(ctx.clone()));

    let index = dist.join("index.html");
    let app = Router::new()
        .route("/healthz", get(health))
        .route("/api/session", post(session))
        .route(
            "/api/invoke",
            post(invoke).layer(DefaultBodyLimit::max(80 * 1024 * 1024)),
        )
        .with_state(ctx.clone())
        .fallback_service(ServeDir::new(dist.clone()).fallback(ServeFile::new(index)));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .unwrap_or_else(|error| panic!("无法监听 {port} 端口：{error}"));
    println!("FundDesk 网页桥已启动");
    println!("数据目录：{}", directory.display());
    println!("静态资源：{}", dist.display());
    println!("本机访问：http://127.0.0.1:{port}/?token={legacy_token}");
    println!("手机访问：http://<本机局域网IP>:{port}/?token={legacy_token}");
    axum::serve(listener, app).await.expect("网页桥运行失败");
}

async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "service": "funddesk-web",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

async fn session(State(ctx): State<Arc<Ctx>>) -> Result<Json<Value>, (StatusCode, String)> {
    let token = uuid::Uuid::new_v4().simple().to_string();
    ctx.create_user(&token)
        .await
        .map_err(|error| (StatusCode::SERVICE_UNAVAILABLE, error))?;
    Ok(Json(json!({ "token": token })))
}

async fn background(ctx: Arc<Ctx>) {
    let mut ticker = tokio::time::interval(Duration::from_secs(15));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let limit = Arc::new(tokio::sync::Semaphore::new(4));
    loop {
        ticker.tick().await;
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
            users.retain(|token, _| {
                seen.get(token)
                    .is_some_and(|at| at.elapsed() < idle)
            });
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
    let supplied = headers
        .get("x-funddesk-token")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let user = ctx.user(supplied).await.ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, "访问令牌无效。".to_string())
    })?;
    ctx.touch(&user);
    let result = dispatch(&ctx, &user, &req.cmd, req.args).await;
    if result.is_ok() && is_mutating(&req.cmd) {
        persist_board(&ctx, &user, true).await;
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
            to_value(service::set_holding(state, &args.code, args.shares, args.cost)?)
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
        "stock_history" => {
            let args: StockArgs = parse(args)?;
            to_value(
                state
                    .market
                    .stock_history(&args.symbol, args.range.unwrap_or_default())
                    .await
                    .map_err(|error| error.to_string())?,
            )
        }
        "market_center" => {
            let args: MarketArgs = parse(args)?;
            to_value(service::market_center(state, &args.category, &args.period).await)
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
        "restore_points" => to_value(restore_points(state)?),
        "restore_restore_point" => {
            let args: IdArgs = parse(args)?;
            restore_restore_point(state, &args.id)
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
        "holdings_template_text" => Ok(json!(include_str!("../../../src/holdings-import-template.txt"))),
        "read_holdings_import_file" | "read_board_backup" | "export_board_backup"
        | "export_board_portable" | "export_holdings_backup"
        | "save_mobile_image" => Err("网页版通过浏览器完成文件读写。".to_string()),
        "open_data_directory" => Err("网页版没有可直接打开的本地目录。".to_string()),
        "choose_temperature_folder" | "create_temperature_export_folder"
        | "write_temperature_assets" | "write_temperature_video" | "open_temperature_folder"
        | "choose_red_index_poster_folder" | "write_red_index_posters" => {
            Err("网页版暂不支持导出到本地文件夹。".to_string())
        }
        other => Err(format!("网页版暂不支持该命令：{other}")),
    }
}

async fn refresh_all(ctx: &Ctx, user: &WebUser, manual: bool) -> Result<service::BoardView, String> {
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
    let (view, ()) = tokio::join!(
        service::refresh_board(state, manual),
        refresh_indices(ctx)
    );
    service::finish_refresh(state, true);
    let db_due = user
        .last_db_persist
        .lock()
        .map(|last| last.is_none_or(|at| at.elapsed() >= DB_PERSIST_INTERVAL))
        .unwrap_or(true);
    if db_due {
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
            | "restore_restore_point"
            | "restore_board_backup"
            | "fund_detail"
            | "fund_temperature"
            | "add_futures"
            | "remove_futures"
            | "reorder_futures"
    )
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
        ctx.cache_board(&user.hash, &board).await;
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
        .map(|last| last.is_none_or(|at| at.elapsed() >= DB_PERSIST_INTERVAL))
        .unwrap_or(true);
    if force || (db_changed && db_due) {
        ctx.save_board(&user.hash, &board, user.state.storage.directory())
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

fn restore_points(state: &AppState) -> Result<Vec<RestorePointView>, String> {
    let directory = state.storage.restore_directory();
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("读取恢复点失败：{error}")),
    };
    let mut points = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|value| value == "json"))
        .filter_map(|entry| {
            let id = entry.file_name().to_string_lossy().to_string();
            let board = funddesk_core::backup::restore_point_for(&entry.path()).ok()?;
            let created_at = id
                .split_once('.')
                .and_then(|(seconds, _)| seconds.parse::<f64>().ok())
                .and_then(|seconds| {
                    chrono::DateTime::from_timestamp(seconds as i64, 0).map(|value| {
                        value
                            .with_timezone(&chrono::Local)
                            .format("%Y-%m-%d %H:%M:%S")
                            .to_string()
                    })
                })
                .unwrap_or_else(|| "时间未知".to_string());
            Some(RestorePointView {
                id,
                created_at,
                funds: board.holdings.len(),
            })
        })
        .collect::<Vec<_>>();
    points.sort_by(|left, right| right.id.cmp(&left.id));
    points.truncate(50);
    Ok(points)
}

fn restore_restore_point(state: &AppState, id: &str) -> Result<Value, String> {
    if id.contains('/') || id.contains('\\') || !id.ends_with(".json") {
        return Err("恢复点标识无效。".to_string());
    }
    if !service::try_begin_refresh(state, false) {
        return Err("基金数据正在刷新，请稍后重试。".to_string());
    }
    let path = state.storage.restore_directory().join(id);
    let restored = match funddesk_core::backup::restore_point_for(&path) {
        Ok(restored) => restored,
        Err(error) => {
            service::finish_refresh(state, false);
            return Err(error.to_string());
        }
    };
    let result = {
        let mut current = state.board.lock().unwrap();
        funddesk_core::backup::restore_board(&state.storage, &restored, &current)
            .map(|_| {
                *current = restored;
            })
            .map_err(|error| error.to_string())
    };
    service::finish_refresh(state, false);
    result?;
    to_value(service::bootstrap(state).board)
}

fn restore_board_backup(state: &AppState, text: &str) -> Result<Value, String> {
    if text.len() as u64 > 64 * 1024 * 1024 {
        return Err("完整备份超过 64 MB。".to_string());
    }
    let backup = BoardBackup::decode(text.as_bytes()).map_err(|error| error.to_string())?;
    if !service::try_begin_refresh(state, false) {
        return Err("基金数据正在刷新，请稍后重试。".to_string());
    }
    let result = {
        let mut current = state.board.lock().unwrap();
        let restored = backup.restored_board(&current);
        funddesk_core::backup::restore_board(&state.storage, &restored, &current).map(|_| {
            *current = restored;
        })
    };
    service::finish_refresh(state, false);
    result.map_err(|error| error.to_string())?;
    to_value(service::bootstrap(state).board)
}

fn preview_board_backup(text: &str) -> Result<Value, String> {
    let backup = BoardBackup::decode(text.as_bytes()).map_err(|error| error.to_string())?;
    to_value(json!({
        "text": text,
        "funds": backup.board.holdings.len(),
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
    let label = if portable { "便携备份" } else { "完整备份" };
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
