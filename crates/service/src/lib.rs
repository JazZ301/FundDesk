pub mod national_team;
pub mod quote_hub;
pub mod sip_holiday;
pub mod sip_nav;
pub mod temperature;

pub use national_team::{NationalTeamDay, NationalTeamFund, NationalTeamView};
pub use quote_hub::{QuoteHub, QuoteHubConfig, QuoteSnapshot};

/// 国家队（汇金重仓宽基 ETF）净申购估算，按需抓取并持久化每日份额。
pub async fn national_team_view(state: &AppState, force: bool) -> NationalTeamView {
    national_team::national_team(&state.cache, force).await
}

use funddesk_core::board_ops::{FundDetailTab, FundTableColumn, HoldingPlacement};
use funddesk_core::cache::{now_seconds, Cached, ResearchCache};
use funddesk_core::clock::{
    can_poll_estimates, day, estimate_market_closure, expected_published_nav_day,
    is_a_share_after_close, is_a_share_trading, nav_history_cache_seconds, previous_trading_day,
    shanghai,
};
use funddesk_core::import::{HoldingsImport, HoldingsImportReport, HoldingsImportRow};
use funddesk_core::market::{
    etf_quote_symbol, filter_index_bars, filter_index_history, CustomFuturesQuote, EtfQuote,
    FuturesCandle, FuturesFiveSessions, FuturesInstrument, FuturesIntraday, FuturesQuote,
    FuturesSessionPrices, FuturesSuggestion, IndexHistoryInterval, IndexHistorySeries, IndexQuote,
    IndexTrendData, MarketBreadth, MarketFlowSeries, MarketIndex, SectorCategory, SectorFlow,
    SectorPeriod, StockHistory, StockHistoryRange, StockQuote,
};
use funddesk_core::metrics::{DayProfitExclusion, EstimateHealth, FundMetrics, Portfolio};
use funddesk_core::model::{
    clean_holding_decimal, Board, Estimate, Fund, FundGroup, FundObservation, Holding, MenuBarItem,
    Nav, ObservationPoint, Snapshot, MAX_HOLDINGS,
};
use funddesk_core::news::{self, ThemeNewsItem};
use funddesk_core::observation::{self, ObservationInput};
use funddesk_core::provider::now_text;
use funddesk_core::red_index::RedIndexBoard;
use funddesk_core::research::{
    FundDisclosure, FundHistory, FundManagerHistory, FundProfile, HistoryPeriod,
};
use funddesk_core::sources::Sources;
use funddesk_core::swift::SwiftDate;
use funddesk_core::{BoardStorage, MarketClient};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::future::Future;
#[cfg(mobile)]
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub struct AppState {
    pub storage: BoardStorage,
    pub market: MarketClient,
    pub cache: ResearchCache,
    pub board: Mutex<Board>,
    /// 桌面端每次刷新都落盘；Web 端由服务端合并写入，避免每个用户按固定间隔重写整份看板。
    pub save_on_refresh: bool,
    pub catalog: Arc<Mutex<Option<Vec<Fund>>>>,
    pub custom_futures: Mutex<Vec<CustomFutures>>,
    pub futures_hidden: Mutex<Vec<String>>,
    pub futures_order: Mutex<Vec<String>>,
    pub index_quotes: Mutex<IndexRefreshView>,
    pub index_refresh: tokio::sync::Mutex<()>,
    /// 实时估值快照的共享缓存 TTL。桌面端保持短 TTL，Web 端由服务端放宽，
    /// 避免每个用户的刷新节奏直接放大上游请求量。
    pub quote_ttl_seconds: f64,
    /// Web 端共享的全局报价中心；桌面端为 None，继续使用本地文件缓存。
    pub quote_hub: Option<Arc<QuoteHub>>,
    /// Web 账号的持仓上限；桌面端为 None，不限制本地看板。
    pub max_holdings: Option<usize>,
    futures_cache: Mutex<Option<(Instant, Vec<FuturesQuoteView>)>>,
    futures_fetch: tokio::sync::Mutex<()>,
    refresh: Mutex<BoardRefresh>,
    /// 自动刷新触发的落盘时间。盘中报价每次刷新都在变，限制为最多每 60 秒写一次盘；
    /// 用户主动修改（加删基金、改设置等）仍立即保存。
    last_refresh_save: Mutex<Option<Instant>>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexRefreshView {
    pub quotes: Vec<IndexQuote>,
    pub checked_at: Option<String>,
    pub failed: bool,
    pub incomplete: bool,
}

impl IndexRefreshView {
    pub fn record(&mut self, quotes: Vec<IndexQuote>) {
        self.failed = quotes.is_empty();
        self.incomplete = !self.failed && quotes.len() < MarketIndex::DISPLAY_ORDER.len();
        if self.failed {
            return;
        }
        self.quotes = MarketIndex::DISPLAY_ORDER
            .into_iter()
            .filter_map(|index| {
                quotes
                    .iter()
                    .find(|quote| quote.index == index)
                    .or_else(|| self.quotes.iter().find(|quote| quote.index == index))
                    .cloned()
            })
            .collect();
        self.checked_at = Some(now_text());
    }
}

#[derive(Default)]
struct BoardRefresh {
    busy: bool,
    completed_at: Option<Instant>,
}

impl BoardRefresh {
    fn remaining(&self, interval: Duration) -> Duration {
        self.completed_at.map_or(Duration::ZERO, |time| {
            interval.saturating_sub(time.elapsed())
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomFutures {
    pub symbol: String,
    pub title: String,
}

impl AppState {
    #[cfg(desktop)]
    pub fn new() -> Self {
        Self::with_storage(BoardStorage::from_env())
    }

    #[cfg(mobile)]
    pub fn new_at(directory: PathBuf) -> Self {
        let mut state = Self::with_storage(BoardStorage::new(directory));
        state.quote_ttl_seconds = 25.0;
        state
    }

    pub fn open_at(directory: std::path::PathBuf) -> Self {
        Self::with_storage(BoardStorage::new(directory))
    }

    pub fn open_with(
        directory: std::path::PathBuf,
        market: funddesk_core::provider::MarketClient,
        cache: ResearchCache,
        catalog: Arc<Mutex<Option<Vec<Fund>>>>,
    ) -> Self {
        let mut state = Self::with_parts(BoardStorage::new(directory), market, cache, catalog);
        state.quote_ttl_seconds = 25.0;
        state.max_holdings = Some(MAX_HOLDINGS);
        state
    }

    fn with_storage(storage: BoardStorage) -> Self {
        let cache = ResearchCache::new(storage.directory());
        let sources = Sources::from_json(include_str!(
            "../../../src-tauri/resources/data-sources.json"
        ))
        .expect("内置数据源配置无效");
        assert!(sources.is_configured(), "内置数据源配置缺少必要地址");
        let market = MarketClient::with_sources(sources).expect("创建行情客户端");
        Self::with_parts(storage, market, cache, Arc::new(Mutex::new(None)))
    }

    fn with_parts(
        storage: BoardStorage,
        market: funddesk_core::provider::MarketClient,
        cache: ResearchCache,
        catalog: Arc<Mutex<Option<Vec<Fund>>>>,
    ) -> Self {
        let mut board = storage.open().board;
        let mut cleaned_holdings = false;
        for holding in &mut board.holdings {
            if holding.clean_decimal_noise() {
                cleaned_holdings = true;
            }
        }
        if cleaned_holdings {
            // 旧版把前端 f64 直接存成 Decimal 留下的尾差，加载时顺手清洗并落盘。
            let _ = storage.save(&board);
        }
        let custom_futures = load_custom_futures(&storage);
        let futures_hidden = load_hidden_futures(&storage);
        let futures_order = load_futures_order(&storage);
        Self {
            storage,
            market,
            cache,
            board: Mutex::new(board),
            save_on_refresh: true,
            catalog,
            custom_futures: Mutex::new(custom_futures),
            futures_hidden: Mutex::new(futures_hidden),
            futures_order: Mutex::new(futures_order),
            index_quotes: Mutex::default(),
            index_refresh: tokio::sync::Mutex::default(),
            quote_ttl_seconds: 5.0,
            quote_hub: None,
            max_holdings: None,
            futures_cache: Mutex::default(),
            futures_fetch: tokio::sync::Mutex::default(),
            refresh: Mutex::default(),
            last_refresh_save: Mutex::default(),
        }
    }
}

const RED_INDEX_CACHE_KEY: &str = "red-index";
/// 缓存缺少可比较日期时的兜底 TTL。正常情况下按交易日判断，不依赖固定 TTL。
const RED_INDEX_FALLBACK_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// 红利估值是日频数据。收盘后上游尚未发布当日数据时，最多每 10 分钟重试一次，
/// 既能在发布后尽快更新，又不会把 11 个上游请求打成高频轮询。
const RED_INDEX_RETRY_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// 手动刷新在进程内的最短间隔，合并桌面多窗口、网页多账号同时点击造成的重复请求。
const RED_INDEX_FORCE_MIN_INTERVAL: Duration = Duration::from_secs(10);
/// 红利指数上游失败后的冷却。日频数据不值得在故障时高频重试。
const RED_INDEX_FAILURE_COOLDOWN: Duration = Duration::from_secs(5 * 60);

const NAV_HISTORY_CACHE_VERSION: &str = "fund-nav-history-v2";
/// 手动刷新只允许在极短共享窗口内触发一次真实上游请求。
/// 这既保护上游，又让同一批同时点击刷新的请求共享第一次结果。
const NAV_FORCE_DEDUPE_SECONDS: f64 = 10.0;

/// 上游失败后的短冷却。等待同一只基金的请求直接回退旧值，
/// 避免每个等待者各付一次超时，形成串行重试队列。
const UPSTREAM_FAILURE_COOLDOWN_SECONDS: u64 = 30;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct NavHistoryCache {
    navs: Vec<Nav>,
    #[serde(default)]
    pending_attempts: u32,
}

fn latest_nav_day(navs: &[Nav]) -> Option<&str> {
    navs.iter().map(|nav| nav.day.as_str()).max()
}

fn nav_history_confirmed(fund: &Fund, navs: &[Nav], now: chrono::DateTime<chrono::Utc>) -> bool {
    latest_nav_day(navs).is_some_and(|latest| {
        latest >= expected_published_nav_day(fund.is_cross_border(), now).as_str()
    })
}

fn nav_check_due(
    fund: &Fund,
    latest_day: Option<&str>,
    checked_at: Option<SwiftDate>,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    let Some(checked) = checked_at.and_then(|value| value.to_utc()) else {
        return true;
    };
    let interval = nav_history_cache_seconds(fund.is_cross_border(), latest_day, 0, now);
    now.signed_duration_since(checked) >= chrono::Duration::seconds(interval as i64)
}

fn read_red_index_cache(state: &AppState) -> Option<Cached<RedIndexBoard>> {
    if let Some(cached) = state.cache.read::<RedIndexBoard>(RED_INDEX_CACHE_KEY) {
        return Some(cached);
    }
    // 兼容旧版裸 board 缓存。旧文件与本缓存共用同一个路径，读取时按文件修改时间还原年龄，
    // 下一次真实刷新再写成带 saved_at 的 Cached 结构。
    let path = state.cache.path(RED_INDEX_CACHE_KEY);
    let age = std::fs::metadata(&path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .unwrap_or(Duration::MAX);
    let data = std::fs::read(path).ok()?;
    let board = serde_json::from_slice(&data).ok()?;
    Some(Cached {
        saved_at: now_seconds() - age.as_secs_f64(),
        payload: board,
    })
}

fn red_index_cache_has_rsi(board: &RedIndexBoard) -> bool {
    board
        .indices
        .iter()
        .any(|index| index.rsi.is_some() && !index.rsi_history.is_empty())
}

/// 返回当前已经结束、且估值数据应已可用的交易日，格式与 `RedIndexBoard::as_of` 一致。
///
/// 盘中仍以昨收为最新完整交易日；收盘后才把当天计入，给上游发布留出重试窗口。
fn completed_trading_day_key(now: chrono::DateTime<chrono::Utc>) -> String {
    if is_a_share_after_close(now) {
        now.with_timezone(&shanghai()).format("%Y%m%d").to_string()
    } else {
        previous_trading_day(now).replace('-', "")
    }
}

fn red_index_cache_age(cached: &Cached<RedIndexBoard>) -> Duration {
    let seconds = cached.age_seconds(now_seconds());
    if seconds.is_finite() && seconds >= 0.0 {
        Duration::from_secs_f64(seconds)
    } else {
        RED_INDEX_FALLBACK_TTL
    }
}

fn red_index_cache_is_fresh(
    board: &RedIndexBoard,
    age: Duration,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if !red_index_cache_has_rsi(board) {
        return false;
    }
    if board.as_of.len() != 8 {
        return age < RED_INDEX_FALLBACK_TTL;
    }
    let completed = completed_trading_day_key(now);
    if board.as_of.as_str() >= completed.as_str() {
        return true;
    }
    // 收盘后数据可能还没发布。刚刷新过就先复用，等下一个重试窗口再访问上游。
    age < RED_INDEX_RETRY_INTERVAL
}

pub async fn red_index_valuation(state: &AppState, force: bool) -> Result<RedIndexBoard, String> {
    let now = chrono::Utc::now();
    if !force {
        if let Some(cached) = read_red_index_cache(state) {
            if red_index_cache_is_fresh(&cached.payload, red_index_cache_age(&cached), now) {
                return Ok(cached.payload);
            }
        }
    }

    // 多个页面、多个网页账号可能同时请求；等待锁后重新读取缓存，避免重复打上游。
    let lock = fetch_lock(RED_INDEX_CACHE_KEY);
    let _guard = lock.lock().await;
    let now = chrono::Utc::now();
    let cached = read_red_index_cache(state);
    if let Some(cached) = cached.as_ref() {
        let age = red_index_cache_age(cached);
        if !force && red_index_cache_is_fresh(&cached.payload, age, now) {
            return Ok(cached.payload.clone());
        }
        if force && age < RED_INDEX_FORCE_MIN_INTERVAL {
            return Ok(cached.payload.clone());
        }
    }
    if let Some(remaining) = failure_cooldown_remaining(RED_INDEX_CACHE_KEY) {
        return match cached {
            Some(cached) => {
                let mut board = cached.payload;
                board.warnings.push(format!(
                    "上游请求失败，{} 秒内不再重试",
                    remaining.as_secs().max(1)
                ));
                Ok(board)
            }
            None => Err(format!(
                "上游请求失败，{} 秒内不再重试",
                remaining.as_secs().max(1)
            )),
        };
    }

    match state.market.red_index_board().await {
        Ok(mut board) => {
            if let Some(cached_board) = cached.as_ref() {
                for index in &cached_board.payload.indices {
                    if !board.indices.iter().any(|item| item.code == index.code) {
                        board.indices.push(index.clone());
                        board
                            .warnings
                            .push(format!("{}本次刷新失败，显示上次数据", index.name));
                    }
                }
            }
            let _ = state.cache.write(RED_INDEX_CACHE_KEY, &board);
            clear_failure(RED_INDEX_CACHE_KEY);
            Ok(board)
        }
        Err(error) => {
            mark_failure_for(RED_INDEX_CACHE_KEY, RED_INDEX_FAILURE_COOLDOWN);
            if let Some(cached) = cached {
                let mut board = cached.payload;
                board
                    .warnings
                    .push(format!("刷新失败，显示上次数据：{error}"));
                Ok(board)
            } else {
                Err(error.to_string())
            }
        }
    }
}

fn custom_futures_path(storage: &BoardStorage) -> std::path::PathBuf {
    storage.directory().join("futures-watchlist.json")
}

fn load_custom_futures(storage: &BoardStorage) -> Vec<CustomFutures> {
    std::fs::read(custom_futures_path(storage))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

fn save_custom_futures(storage: &BoardStorage, items: &[CustomFutures]) {
    if let Ok(data) = serde_json::to_vec_pretty(items) {
        let path = custom_futures_path(storage);
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, data).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }
}

fn futures_order_path(storage: &BoardStorage) -> std::path::PathBuf {
    storage.directory().join("futures-order.json")
}

fn futures_hidden_path(storage: &BoardStorage) -> std::path::PathBuf {
    storage.directory().join("futures-hidden.json")
}

fn load_hidden_futures(storage: &BoardStorage) -> Vec<String> {
    std::fs::read(futures_hidden_path(storage))
        .ok()
        .and_then(|data| serde_json::from_slice::<Vec<String>>(&data).ok())
        .map(normalize_futures_symbols)
        .unwrap_or_default()
        .into_iter()
        .filter(|symbol| {
            FuturesInstrument::ALL
                .iter()
                .any(|instrument| instrument.raw() == symbol)
        })
        .collect()
}

fn save_hidden_futures(storage: &BoardStorage, symbols: &[String]) {
    if let Ok(data) = serde_json::to_vec_pretty(symbols) {
        let path = futures_hidden_path(storage);
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, data).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }
}

fn load_futures_order(storage: &BoardStorage) -> Vec<String> {
    std::fs::read(futures_order_path(storage))
        .ok()
        .and_then(|data| serde_json::from_slice::<Vec<String>>(&data).ok())
        .map(normalize_futures_symbols)
        .unwrap_or_default()
}

fn save_futures_order(storage: &BoardStorage, order: &[String]) {
    if let Ok(data) = serde_json::to_vec_pretty(order) {
        let path = futures_order_path(storage);
        let temp = path.with_extension("json.tmp");
        if std::fs::write(&temp, data).is_ok() {
            let _ = std::fs::rename(temp, path);
        }
    }
}

fn normalize_futures_symbols(symbols: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    symbols
        .into_iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| {
            !symbol.is_empty()
                && symbol.len() <= 12
                && symbol.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .filter(|symbol| seen.insert(symbol.clone()))
        .collect()
}

fn apply_futures_order(views: &mut [FuturesQuoteView], order: &[String]) {
    if order.is_empty() {
        return;
    }
    let rank = order
        .iter()
        .enumerate()
        .map(|(index, symbol)| (symbol.as_str(), index))
        .collect::<HashMap<_, _>>();
    views.sort_by_key(|view| {
        rank.get(view.instrument.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundRow {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub groups: Vec<String>,
    pub shares: Option<f64>,
    pub cost: Option<f64>,
    pub value: Option<f64>,
    pub profit: Option<f64>,
    pub profit_rate: Option<f64>,
    pub nav: Option<f64>,
    pub nav_day: Option<String>,
    pub nav_rate: Option<f64>,
    pub nav_annualized_rate: Option<f64>,
    pub estimate_value: Option<f64>,
    pub estimate_rate: Option<f64>,
    pub estimate_time: Option<String>,
    pub estimate_timestamp: Option<SwiftDate>,
    pub estimate_market_day: Option<String>,
    pub estimate_base_day: Option<String>,
    pub estimate_source: Option<String>,
    pub estimate_fresh: bool,
    pub day_profit: Option<f64>,
    pub day_profit_day: Option<String>,
    pub exclusion: Option<String>,
    pub has_observation: bool,
    pub observation_day: Option<String>,
    pub macd_score: Option<f64>,
    pub macd_grade: Option<String>,
    pub macd_recommendation: Option<String>,
    pub red_total: Option<f64>,
    pub red_level: Option<String>,
    pub red_advice: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryView {
    pub value: Option<f64>,
    pub day_profit: Option<f64>,
    pub day_profit_day: Option<String>,
    pub estimated: Option<f64>,
    pub published: Option<f64>,
    pub profit: Option<f64>,
    pub holding_count: usize,
    pub covered_count: usize,
    pub total_cost: Option<f64>,
    pub cost_count: usize,
    pub profit_count: usize,
    pub profit_rate: Option<f64>,
    pub estimated_count: usize,
    pub published_count: usize,
    pub missing_count: usize,
    pub coverage: Option<f64>,
    pub exclusions: Vec<ExclusionView>,
    pub estimate_health: EstimateHealthView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExclusionView {
    pub reason: String,
    pub count: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateHealthView {
    pub market_closure: Option<&'static str>,
    pub after_close: bool,
    pub trading: bool,
    pub nav_failed_count: usize,
    pub fresh_count: usize,
    pub stale_count: usize,
    pub failed_count: usize,
    pub missing_count: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountsView {
    pub all: usize,
    pub holding: usize,
    pub macd: usize,
    pub red: usize,
    pub snapshots: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub theme: String,
    pub refresh_interval: i32,
    pub menu_bar_visible: bool,
    pub menu_bar_items: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardView {
    pub rows: Vec<FundRow>,
    pub summary: SummaryView,
    pub counts: CountsView,
    pub settings: SettingsView,
    pub columns: Vec<String>,
    pub visible_columns: Vec<String>,
    pub detail_tabs: Vec<String>,
    pub data_dir: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapView {
    pub board: BoardView,
    pub platform: String,
    pub tray_mode: String,
}

fn to_f64(value: Option<Decimal>) -> Option<f64> {
    value.and_then(|value| value.to_f64())
}

/// 前端传来的 f64 按最短十进制表示还原成 Decimal，避免把二进制浮点尾差写进持仓：
/// 8111.36_f64 直接 `Decimal::from_f64_retain` 会得到 8111.35999999999967258190736，
/// 再转回 f64 就显示成 8111.360000000001。
fn decimal_from_f64_input(value: f64) -> Option<Decimal> {
    if !value.is_finite() {
        return None;
    }
    Decimal::from_str(&value.to_string())
        .ok()
        .map(clean_holding_decimal)
}

fn sw_date_text(value: Option<SwiftDate>) -> Option<String> {
    let instant = value?.to_utc()?;
    Some(
        instant
            .with_timezone(&funddesk_core::clock::shanghai())
            .format("%H:%M:%S")
            .to_string(),
    )
}

pub fn build_view(
    board: &Board,
    storage: &BoardStorage,
    now: chrono::DateTime<chrono::Utc>,
) -> BoardView {
    let portfolio = Portfolio::new(board, now);
    let closure = estimate_market_closure(now).is_some();
    let rows = board
        .holdings
        .iter()
        .map(|holding| {
            let empty = Snapshot::default();
            let snapshot = board.snapshots.get(holding.id()).unwrap_or(&empty);
            let metrics = FundMetrics::new(holding, snapshot, now);
            let nav = snapshot.nav();
            let effective = snapshot.effective_estimate(now);
            let today = day(now);
            // 今日官方净值已公布后，保留最后一次估算用于置灰展示；
            // 其他情况下基准日不一致或已经过期的估算不再作为当前估算展示。
            let superseded = nav.is_some_and(|nav| nav.day == today)
                && snapshot.estimate.is_some()
                && effective.is_none();
            let estimate = if effective.is_some() || superseded {
                snapshot.estimate.as_ref()
            } else {
                None
            };
            let observation = board
                .observations
                .as_ref()
                .and_then(|observations| observations.get(holding.id()));
            FundRow {
                code: holding.id().to_string(),
                name: holding.fund.name.clone(),
                kind: holding.fund.kind.clone(),
                groups: holding
                    .group_values()
                    .iter()
                    .map(|group| match group {
                        FundGroup::Macd => "macd",
                        FundGroup::Red => "red",
                    })
                    .map(str::to_string)
                    .collect(),
                shares: to_f64(holding.shares.map(clean_holding_decimal)),
                cost: to_f64(holding.cost_per_share.map(clean_holding_decimal)),
                value: to_f64(metrics.value),
                profit: to_f64(metrics.profit),
                profit_rate: to_f64(metrics.rate),
                nav: to_f64(nav.map(|nav| nav.value)),
                nav_day: nav.map(|nav| nav.day.clone()),
                nav_rate: to_f64(nav.and_then(|nav| nav.rate)),
                nav_annualized_rate: to_f64(nav.and_then(|nav| nav.annualized_rate)),
                estimate_value: to_f64(estimate.map(|estimate| estimate.value)),
                estimate_rate: to_f64(estimate.map(|estimate| estimate.percent)),
                estimate_time: sw_date_text(estimate.map(|estimate| estimate.timestamp)),
                estimate_timestamp: estimate.map(|estimate| estimate.timestamp),
                estimate_market_day: estimate.map(|estimate| estimate.market_day.clone()),
                estimate_base_day: estimate.and_then(|estimate| estimate.base_day.clone()),
                estimate_source: estimate.and(snapshot.estimate_source.clone()),
                estimate_fresh: effective.is_some(),
                day_profit: to_f64(metrics.display_day_profit(closure)),
                day_profit_day: metrics.display_day(&today, closure),
                exclusion: if metrics.display_day_profit(closure).is_some() {
                    None
                } else {
                    metrics
                        .day_profit_exclusion
                        .map(DayProfitExclusion::title)
                        .map(str::to_string)
                },
                has_observation: observation.is_some(),
                observation_day: observation.map(|value| value.updated_day.clone()),
                macd_score: to_f64(observation.and_then(|value| value.macd.as_ref()?.score)),
                macd_grade: observation
                    .and_then(|value| value.macd.as_ref().map(|rating| rating.grade.clone())),
                macd_recommendation: observation.and_then(|value| {
                    value
                        .macd
                        .as_ref()
                        .map(|rating| rating.recommendation.clone())
                }),
                red_total: observation.and_then(|value| {
                    value
                        .valuation
                        .as_ref()
                        .map(|valuation| f64::from(valuation.total))
                }),
                red_level: observation.and_then(|value| {
                    value
                        .valuation
                        .as_ref()
                        .map(|valuation| valuation.level.clone())
                }),
                red_advice: observation.and_then(|value| {
                    value
                        .valuation
                        .as_ref()
                        .map(|valuation| valuation.advice.clone())
                }),
            }
        })
        .collect::<Vec<_>>();
    let mut exclusions = portfolio
        .day_profit_exclusions
        .iter()
        .map(|(reason, count)| ExclusionView {
            reason: reason.display_title().to_string(),
            count: *count,
        })
        .collect::<Vec<_>>();
    exclusions.sort_by(|left, right| right.count.cmp(&left.count));
    let estimate_health = EstimateHealth::new(board, &HashSet::new(), now);
    let counts = CountsView {
        all: board.holdings.len(),
        holding: board
            .holdings
            .iter()
            .filter(|holding| holding.shares.unwrap_or_default() > Decimal::ZERO)
            .count(),
        macd: board
            .holdings
            .iter()
            .filter(|holding| holding.group_values().contains(&FundGroup::Macd))
            .count(),
        red: board
            .holdings
            .iter()
            .filter(|holding| holding.group_values().contains(&FundGroup::Red))
            .count(),
        snapshots: board.snapshots.len(),
    };
    BoardView {
        rows,
        summary: SummaryView {
            value: to_f64(portfolio.value),
            day_profit: to_f64(portfolio.day_profit()),
            day_profit_day: portfolio.day_profit_day.clone(),
            estimated: to_f64(portfolio.estimated_day_profit),
            published: to_f64(portfolio.published_day_profit),
            profit: to_f64(portfolio.profit),
            holding_count: portfolio.holding_count,
            covered_count: portfolio.covered_day_count(),
            total_cost: to_f64(portfolio.total_cost),
            cost_count: portfolio.cost_count,
            profit_count: portfolio.profit_count,
            profit_rate: to_f64(portfolio.profit_rate),
            estimated_count: portfolio.estimated_day_count,
            published_count: portfolio.published_day_count,
            missing_count: portfolio.missing_valuation_count,
            coverage: to_f64(portfolio.estimated_coverage),
            exclusions,
            estimate_health: EstimateHealthView {
                market_closure: estimate_market_closure(now),
                after_close: is_a_share_after_close(now),
                trading: is_a_share_trading(now),
                nav_failed_count: board
                    .holdings
                    .iter()
                    .filter(|holding| {
                        board
                            .snapshots
                            .get(holding.id())
                            .is_some_and(|snapshot| snapshot.nav_history_failed == Some(true))
                    })
                    .count(),
                fresh_count: estimate_health.fresh_count,
                stale_count: estimate_health.stale_count,
                failed_count: estimate_health.failed_count,
                missing_count: estimate_health.missing_count,
            },
        },
        counts,
        settings: SettingsView {
            theme: board
                .appearance_theme
                .clone()
                .unwrap_or_else(|| "system".to_string()),
            refresh_interval: board.refresh_interval_value(),
            menu_bar_visible: board.menu_bar_visible_value(),
            menu_bar_items: board
                .menu_bar_items_value()
                .into_iter()
                .map(|item| item.raw().to_string())
                .collect(),
        },
        columns: board
            .fund_columns()
            .into_iter()
            .map(|column| column.raw().to_string())
            .collect(),
        visible_columns: board
            .visible_fund_columns()
            .into_iter()
            .map(|column| column.raw().to_string())
            .collect(),
        detail_tabs: board
            .fund_detail_tabs()
            .into_iter()
            .map(|tab| tab.raw().to_string())
            .collect(),
        data_dir: storage.directory().display().to_string(),
        updated_at: now_text(),
    }
}

/// 云端账号只读看板：用公开最新净值补齐持有金额，不修改本地账本或快照缓存。
///
/// 云端同步 payload 只保存持仓（代码、份额、成本），不含净值快照；
/// 这里并发拉取各基金公开历史净值写入克隆看板的快照，再按与桌面看板相同的口径计算视图。
/// 单个基金失败或整体超时只影响对应行的金额，不影响其余字段展示。
pub async fn cloud_board_view(state: &AppState, board: &Board) -> BoardView {
    const CLOUD_BOARD_NAV_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6);
    let mut hydrated = board.clone();
    if !board.holdings.is_empty() {
        let semaphore = Arc::new(Semaphore::new(4));
        let mut tasks = JoinSet::new();
        for holding in board.holdings.clone() {
            let code = holding.id().to_string();
            let fund = holding.fund.clone();
            let market = state.market.clone();
            let cache = state.cache.clone();
            let quote_hub = state.quote_hub.clone();
            let semaphore = semaphore.clone();
            tasks.spawn(async move {
                let _permit = semaphore.acquire_owned().await.ok();
                let navs = if let Some(hub) = &quote_hub {
                    hub.nav_history(&fund, false).await
                } else {
                    let lock = fetch_lock(&format!("fund-nav/{}", fund.code));
                    let _guard = lock.lock().await;
                    cached_nav_history(&cache, &fund, false, async {
                        market
                            .nav_history(&fund, 20)
                            .await
                            .map_err(|error| error.to_string())
                    })
                    .await
                    .ok()
                    .map(|(navs, _)| navs)
                };
                (code, navs)
            });
        }
        let deadline = tokio::time::Instant::now() + CLOUD_BOARD_NAV_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                tasks.abort_all();
                break;
            }
            match tokio::time::timeout(remaining, tasks.join_next()).await {
                Ok(Some(Ok((code, Some(navs))))) => {
                    hydrated
                        .snapshots
                        .entry(code)
                        .or_default()
                        .merge_history(&navs);
                }
                Ok(Some(Ok(_))) | Ok(Some(Err(_))) => {}
                Ok(None) => break,
                Err(_) => {
                    tasks.abort_all();
                    break;
                }
            }
        }
    }
    let mut view = build_view(&hydrated, &state.storage, chrono::Utc::now());
    view.data_dir.clear();
    view
}

pub fn bootstrap(state: &AppState) -> BootstrapView {
    let board = state.board.lock().unwrap().clone();
    BootstrapView {
        board: build_view(&board, &state.storage, chrono::Utc::now()),
        platform: std::env::consts::OS.to_string(),
        tray_mode: if cfg!(mobile) {
            "none".to_string()
        } else if cfg!(target_os = "macos") {
            "menu-bar-title".to_string()
        } else {
            "tray-tooltip".to_string()
        },
    }
}

fn is_etf_feeder(fund: &Fund) -> bool {
    fund.name.contains("联接")
        && (fund.name.contains("ETF") || fund.name.contains("指数"))
        && !fund.is_money()
}

/// 联接基金通常只把九成多资产投向目标 ETF，按 100% 传导会在大涨大跌时高估。
/// 2026-06 至 2026-12 的 10 只 ETF 联接基金回归中，传导系数中位数约 0.95。
fn target_etf_passthrough() -> Decimal {
    Decimal::new(95, 2)
}

fn etf_estimate(
    base: &Nav,
    quote: &EtfQuote,
    now: chrono::DateTime<chrono::Utc>,
    passthrough: Decimal,
) -> Option<Estimate> {
    if base.day != previous_trading_day(now) {
        return None;
    }
    let market_day = day(quote.time.to_utc()?);
    if market_day != day(now) {
        return None;
    }
    let percent = quote.nav_rate.unwrap_or(quote.rate) * passthrough;
    let value = base.value * (Decimal::ONE + percent / Decimal::ONE_HUNDRED);
    if value <= Decimal::ZERO {
        return None;
    }
    Some(Estimate {
        timestamp: quote.time,
        market_day,
        base_day: Some(base.day.clone()),
        value,
        percent,
    })
}

async fn target_etf_series(
    state: &AppState,
    base: &Nav,
    target_code: &str,
    now: chrono::DateTime<chrono::Utc>,
    passthrough: Decimal,
) -> Result<Vec<Estimate>, String> {
    if base.day != previous_trading_day(now) {
        return Err("最新净值日期与目标 ETF 估值口径不一致".to_string());
    }
    let symbol =
        etf_quote_symbol(target_code).ok_or_else(|| "目标 ETF 代码不可识别".to_string())?;
    let intraday = state
        .market
        .etf_intraday(&symbol)
        .await
        .map_err(|error| error.to_string())?;
    if intraday.day != day(now) {
        return Err("目标 ETF 分时不属于当前交易日".to_string());
    }
    let previous_nav = intraday
        .previous_nav
        .ok_or_else(|| "目标 ETF 缺少昨日净值".to_string())?;
    let market_day = intraday.day.clone();
    let series = intraday
        .points
        .into_iter()
        .filter_map(|point| {
            let percent =
                (point.value / previous_nav - Decimal::ONE) * Decimal::ONE_HUNDRED * passthrough;
            let value = base.value * (Decimal::ONE + percent / Decimal::ONE_HUNDRED);
            if value <= Decimal::ZERO {
                return None;
            }
            Some(Estimate {
                timestamp: point.time,
                market_day: market_day.clone(),
                base_day: Some(base.day.clone()),
                value,
                percent,
            })
        })
        .collect::<Vec<_>>();
    if series.is_empty() {
        return Err("目标 ETF 分时为空".to_string());
    }
    Ok(series)
}

fn filter_estimate_series_for_nav_day(
    series: Vec<Estimate>,
    nav_day: Option<&str>,
) -> Vec<Estimate> {
    match nav_day {
        Some(day) => series
            .into_iter()
            .filter(|point| point.base_day.as_deref() == Some(day))
            .collect(),
        None => series,
    }
}

pub async fn refresh_board(state: &AppState, manual: bool) -> BoardView {
    let board = state.board.lock().unwrap().clone();
    let now = chrono::Utc::now();
    let quote_ttl_seconds = state.quote_ttl_seconds;
    let quote_hub = state.quote_hub.clone();
    let mut targets = HashMap::new();
    let mut target_tasks = JoinSet::new();
    for holding in &board.holdings {
        if !is_etf_feeder(&holding.fund) {
            continue;
        }
        let snapshot = board
            .snapshots
            .get(holding.id())
            .cloned()
            .unwrap_or_default();
        if snapshot.target_etf_code.is_some() {
            targets.insert(holding.id().to_string(), snapshot.target_etf_code);
            continue;
        }
        let id = holding.id().to_string();
        let code = holding.fund.code.clone();
        let market = state.market.clone();
        let cache = state.cache.clone();
        target_tasks.spawn(async move {
            let key = format!("fund-disclosure/{id}");
            let resolved = cached(&cache, &key, 604_800.0, async {
                market
                    .fund_disclosure(&code)
                    .await
                    .map_err(|error| error.to_string())
            })
            .await
            .ok()
            .and_then(|disclosure| disclosure.target_code);
            (id, resolved)
        });
    }
    while let Some(result) = target_tasks.join_next().await {
        if let Ok((id, resolved)) = result {
            targets.insert(id, resolved);
        }
    }
    let semaphore = Arc::new(Semaphore::new(4));
    let mut tasks = JoinSet::new();
    for holding in board.holdings.clone() {
        let market = state.market.clone();
        let cache = state.cache.clone();
        let target_code = targets.get(holding.id()).cloned().flatten();
        let snapshot = board
            .snapshots
            .get(holding.id())
            .cloned()
            .unwrap_or_default();
        let nav_due = manual
            || nav_check_due(
                &holding.fund,
                snapshot.nav().map(|nav| nav.day.as_str()),
                snapshot.nav_checked_at,
                now,
            );
        let want_estimate = manual || can_poll_estimates(now);
        let semaphore = semaphore.clone();
        let quote_hub = quote_hub.clone();
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await.ok();
            let navs = if nav_due {
                if let Some(hub) = &quote_hub {
                    hub.nav_history(&holding.fund, manual).await
                } else {
                    let lock = fetch_lock(&format!("fund-nav/{}", holding.fund.code));
                    let _guard = lock.lock().await;
                    cached_nav_history(&cache, &holding.fund, manual, async {
                        market
                            .nav_history(&holding.fund, 20)
                            .await
                            .map_err(|error| error.to_string())
                    })
                    .await
                    .ok()
                    .map(|(navs, _)| navs)
                }
            } else {
                None
            };
            let sina = if want_estimate {
                if let Some(hub) = &quote_hub {
                    hub.snapshot(&holding.fund).await
                } else {
                    let lock = fetch_lock(&format!("fund-snapshot/{}", holding.fund.code));
                    let _guard = lock.lock().await;
                    cached_with_status(
                        &cache,
                        &format!("fund-snapshot-v1/{}", holding.fund.code),
                        quote_ttl_seconds,
                        false,
                        async {
                            market
                                .sina_snapshot(&holding.fund)
                                .await
                                .map_err(|error| error.to_string())
                        },
                    )
                    .await
                    .ok()
                    .map(|(snapshot, _)| QuoteSnapshot {
                        nav: snapshot.nav,
                        estimate: snapshot.estimate,
                    })
                }
            } else {
                None
            };
            (holding.id().to_string(), nav_due, navs, sina, target_code)
        });
    }
    let mut updates = Vec::new();
    while let Some(result) = tasks.join_next().await {
        if let Ok(update) = result {
            updates.push(update);
        }
    }
    let etf_symbols = updates
        .iter()
        .filter_map(|(_, _, _, _, target_code)| target_code.as_deref().and_then(etf_quote_symbol))
        .collect::<HashSet<_>>();
    let etf_quotes = if etf_symbols.is_empty() {
        HashMap::new()
    } else if let Some(hub) = &quote_hub {
        hub.etf_quotes(&etf_symbols).await
    } else {
        let mut key_symbols = etf_symbols.iter().cloned().collect::<Vec<_>>();
        key_symbols.sort();
        let key = format!("etf-quotes-v1/{}", key_symbols.join(","));
        let lock = fetch_lock(&format!("etf-quotes/{}", key_symbols.join(",")));
        let _guard = lock.lock().await;
        cached_with_status(&state.cache, &key, 5.0, false, async {
            state
                .market
                .etf_quotes(&etf_symbols)
                .await
                .map_err(|error| error.to_string())
        })
        .await
        .map(|(quotes, _)| quotes)
        .unwrap_or_default()
    };
    let passthrough = target_etf_passthrough();
    {
        let mut board = state.board.lock().unwrap();
        let mut changed = false;
        for (code, nav_due, navs, sina, target_code) in updates {
            if !board.holdings.iter().any(|holding| holding.id() == code) {
                continue;
            }
            let snapshot = board.snapshots.entry(code).or_default();
            if let Some(navs) = navs {
                snapshot.merge_history(&navs);
                snapshot.nav_checked_at = Some(SwiftDate::now());
                snapshot.nav_history_failed = None;
                changed = true;
            } else if nav_due {
                changed |= snapshot.nav_history_failed != Some(true);
                snapshot.nav_history_failed = Some(true);
                snapshot.nav_checked_at =
                    Some(SwiftDate::from_utc(now - chrono::Duration::minutes(16)));
            }
            if let Some(sina) = sina {
                if let Some(nav) = sina.nav {
                    snapshot.merge_history(&[nav]);
                }
                if let Some(estimate) = sina.estimate {
                    let existing_usable = snapshot.effective_estimate(now).is_some();
                    if snapshot.estimate_matches_nav_day(&estimate)
                        && snapshot.merge_estimate(&estimate, "新浪财经", existing_usable)
                    {
                        snapshot.estimate_available = Some(true);
                    }
                }
                snapshot.estimate_checked_at = Some(SwiftDate::now());
                changed = true;
            }
            if let Some(target_code) = target_code {
                if snapshot.target_etf_code.as_deref() != Some(target_code.as_str()) {
                    snapshot.target_etf_code = Some(target_code.clone());
                    changed = true;
                }
                if let Some(quote) =
                    etf_quote_symbol(&target_code).and_then(|symbol| etf_quotes.get(&symbol))
                {
                    if let Some(base) = snapshot.nav().cloned() {
                        if let Some(estimate) = etf_estimate(&base, quote, now, passthrough) {
                            let existing_usable = snapshot.effective_estimate(now).is_some();
                            if snapshot.estimate_matches_nav_day(&estimate)
                                && snapshot.merge_estimate(&estimate, "目标 ETF", existing_usable)
                            {
                                snapshot.estimate_available = Some(true);
                                snapshot.estimate_checked_at = Some(SwiftDate::now());
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
        if changed && state.save_on_refresh && refresh_save_due(state) {
            let _ = state.storage.save(&board);
        }
    }
    let _ = refresh_observations(state).await;
    let updated = state.board.lock().unwrap().clone();
    build_view(&updated, &state.storage, chrono::Utc::now())
}

pub async fn ensure_catalog(state: &AppState) -> Result<Vec<Fund>, String> {
    if let Some(catalog) = state.catalog.lock().unwrap().clone() {
        if !catalog.is_empty() {
            return Ok(catalog);
        }
    }
    let mut funds = state.storage.load_catalog();
    if funds.is_empty() {
        funds = state
            .market
            .catalog()
            .await
            .map_err(|error| error.to_string())?;
        let _ = state.storage.save_catalog(&funds);
    }
    *state.catalog.lock().unwrap() = Some(funds.clone());
    Ok(funds)
}

#[derive(Serialize)]
pub struct HoldingsImportResult {
    pub board: BoardView,
    pub report: HoldingsImportReport,
}

pub async fn import_holdings(
    state: &AppState,
    rows: Vec<HoldingsImportRow>,
    overwrite: bool,
) -> Result<HoldingsImportResult, String> {
    let incoming = HoldingsImport::from_rows(rows)?;
    let needs_catalog = incoming.needs_catalog(&state.board.lock().unwrap().holdings);
    let catalog = if needs_catalog {
        ensure_catalog(state).await.unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut board = state.board.lock().unwrap();
    let mut updated = board.clone();
    let report = incoming.merge(&mut updated.holdings, &catalog, overwrite);
    if let Some(max) = state.max_holdings {
        if updated.holdings.len() > board.holdings.len() && updated.holdings.len() > max {
            return Err(format!(
                "导入后会有 {} 只基金，超过每账号 {max} 只上限",
                updated.holdings.len()
            ));
        }
    }
    if updated.holdings != board.holdings {
        state
            .storage
            .save(&updated)
            .map_err(|error| format!("保存导入数据失败：{error}"))?;
        *board = updated;
    }
    Ok(HoldingsImportResult {
        board: build_view(&board, &state.storage, chrono::Utc::now()),
        report,
    })
}

pub async fn search_funds(state: &AppState, keyword: &str) -> Result<Vec<Fund>, String> {
    let catalog = ensure_catalog(state).await?;
    let local = funddesk_core::search::catalog_results(&catalog, keyword, 35);
    if local.len() >= 35 {
        return Ok(local);
    }
    let key = format!("fund-search-v1/{}", cache_key_part(keyword));
    let remote = cached(&state.cache, &key, 600.0, async {
        Ok(state.market.search(keyword).await.unwrap_or_default())
    })
    .await
    .unwrap_or_default();
    Ok(funddesk_core::search::merge(&local, &remote, 35))
}

pub async fn add_fund(
    state: &AppState,
    code: &str,
    group: Option<&str>,
) -> Result<BoardView, String> {
    let code = code.trim();
    if !Fund::valid_code(code) {
        return Err("基金代码应为 6 位数字".to_string());
    }
    let group = match group {
        None => None,
        Some("macd") => Some(FundGroup::Macd),
        Some("red") => Some(FundGroup::Red),
        Some(_) => return Err("未知基金分组".to_string()),
    };
    // Adding a fund must work when the provider is unavailable, and it must
    // not wait for a network catalog request. Only use an already loaded or
    // locally saved catalog to improve the display name.
    let fund = state
        .catalog
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|catalog| catalog.iter().find(|fund| fund.code == code).cloned())
        .or_else(|| {
            state
                .storage
                .load_catalog()
                .into_iter()
                .find(|fund| fund.code == code)
        })
        .unwrap_or_else(|| Fund {
            code: code.to_string(),
            name: code.to_string(),
            kind: String::new(),
            initials: String::new(),
            pinyin: String::new(),
        });
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    let exists = board.holdings.iter().any(|holding| holding.id() == code);
    if let Some(max) = state.max_holdings {
        if !exists && board.holdings.len() >= max {
            return Err(format!("每个账号最多 {max} 只基金"));
        }
    }
    if board.add_holding(fund, group) {
        persist_board(&state.storage, &mut current, &board)?;
    }
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

// The caller holds the board lock across both the disk write and the in-memory commit.
fn persist_board(
    storage: &BoardStorage,
    current: &mut Board,
    updated: &Board,
) -> Result<(), String> {
    storage
        .save(updated)
        .map_err(|error| format!("保存看板失败，修改未生效：{error}"))?;
    current.clone_from(updated);
    Ok(())
}

pub fn remove_fund(state: &AppState, code: &str) -> Result<BoardView, String> {
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    board.holdings.retain(|holding| holding.id() != code);
    board.snapshots.remove(code);
    if let Some(observations) = &mut board.observations {
        observations.remove(code);
    }
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn set_holding(
    state: &AppState,
    code: &str,
    shares: Option<f64>,
    cost: Option<f64>,
) -> Result<BoardView, String> {
    if shares.is_some_and(|value| value < 0.0) || cost.is_some_and(|value| value < 0.0) {
        return Err("份额与成本不能为负数".to_string());
    }
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    let holding = board
        .holdings
        .iter_mut()
        .find(|holding| holding.id() == code)
        .ok_or_else(|| "未找到基金".to_string())?;
    holding.shares = shares.and_then(decimal_from_f64_input);
    holding.cost_per_share = cost
        .filter(|value| *value > 0.0)
        .and_then(decimal_from_f64_input);
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn save_settings(state: &AppState, theme: &str, interval: i32) -> Result<BoardView, String> {
    if !matches!(theme, "system" | "light" | "dark") {
        return Err("未知主题".to_string());
    }
    if ![5, 10, 30, 60].contains(&interval) {
        return Err("刷新间隔不在允许范围".to_string());
    }
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    board.appearance_theme = Some(theme.to_string());
    board.refresh_interval = Some(interval);
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn save_menu_bar(
    state: &AppState,
    visible: bool,
    items: &[String],
) -> Result<BoardView, String> {
    let mut selected = Vec::new();
    for value in items {
        let item = MenuBarItem::parse(value).ok_or_else(|| "未知菜单栏选项".to_string())?;
        if !selected.contains(&item) {
            selected.push(item);
        }
    }
    if visible && selected.is_empty() {
        return Err("请至少选择一项显示内容，或关闭菜单栏信息".to_string());
    }
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    board.menu_bar_visible = Some(visible);
    board.menu_bar_items = Some(
        selected
            .into_iter()
            .map(|item| item.raw().to_string())
            .collect(),
    );
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

fn columns_from_raw(values: &[String]) -> Option<Vec<FundTableColumn>> {
    values
        .iter()
        .map(|value| value.parse::<FundTableColumn>().ok())
        .collect()
}

pub fn save_visible_columns(state: &AppState, visible: &[String]) -> Result<BoardView, String> {
    let columns = columns_from_raw(visible).ok_or_else(|| "未知表格列".to_string())?;
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    let columns = columns.into_iter().collect::<HashSet<FundTableColumn>>();
    board.set_visible_fund_columns(&columns);
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn reorder_columns(state: &AppState, visible: &[String]) -> Result<BoardView, String> {
    let columns = columns_from_raw(visible).ok_or_else(|| "未知表格列".to_string())?;
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    if !board.reorder_visible_fund_columns(&columns) {
        return Ok(build_view(&board, &state.storage, chrono::Utc::now()));
    }
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn move_fund(
    state: &AppState,
    code: &str,
    target: &str,
    after: bool,
    visible: &[String],
) -> Result<BoardView, String> {
    let codes = visible.iter().cloned().collect::<HashSet<_>>();
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    let moved = board.move_holding(
        code,
        target,
        if after {
            HoldingPlacement::After
        } else {
            HoldingPlacement::Before
        },
        &codes,
    );
    if !moved {
        return Ok(build_view(&board, &state.storage, chrono::Utc::now()));
    }
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn set_groups(state: &AppState, code: &str, groups: &[String]) -> Result<BoardView, String> {
    let mut values = Vec::new();
    for group in groups {
        match group.as_str() {
            "macd" if !values.contains(&FundGroup::Macd) => values.push(FundGroup::Macd),
            "red" if !values.contains(&FundGroup::Red) => values.push(FundGroup::Red),
            "macd" | "red" => {}
            _ => return Err("未知基金分组".to_string()),
        }
    }
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    let holding = board
        .holdings
        .iter_mut()
        .find(|holding| holding.id() == code)
        .ok_or_else(|| "未找到基金".to_string())?;
    holding.groups = if values.is_empty() {
        None
    } else {
        Some(values)
    };
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

pub fn move_detail_tab(state: &AppState, source: &str, target: &str) -> Result<BoardView, String> {
    let source = source
        .parse::<FundDetailTab>()
        .map_err(|_| "未知详情标签".to_string())?;
    let target = target
        .parse::<FundDetailTab>()
        .map_err(|_| "未知详情标签".to_string())?;
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    board.move_fund_detail_tab(source, target, true);
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    Ok(build_view(&board, &state.storage, chrono::Utc::now()))
}

const OBSERVATION_CACHE_SECONDS: f64 = 6.0 * 60.0 * 60.0;
const BENCHMARK_CACHE_SECONDS: f64 = 6.0 * 60.0 * 60.0;
const HISTORY_CACHE_SECONDS: f64 = 6.0 * 60.0 * 60.0;
const THEME_NEWS_CACHE_SECONDS: f64 = 10.0 * 60.0;
const THEME_NEWS_LIMIT: usize = 12;

fn observation_cache_key(holding: &Holding) -> String {
    let groups = holding
        .group_values()
        .iter()
        .map(|group| match group {
            FundGroup::Macd => "macd",
            FundGroup::Red => "red",
        })
        .collect::<Vec<_>>()
        .join("-");
    let version = if holding.group_values().contains(&FundGroup::Macd) {
        3
    } else {
        2
    };
    format!("fund-observation-v{version}/{}/{}", holding.id(), groups)
}

fn parse_percent(value: Option<&str>) -> Option<Decimal> {
    value?
        .trim()
        .trim_end_matches('%')
        .parse::<Decimal>()
        .ok()
        .filter(|value| *value >= Decimal::ZERO)
}

fn accumulated_points(history: &FundHistory) -> Vec<ObservationPoint> {
    history
        .accumulated
        .iter()
        .filter_map(|point| {
            point.time.to_utc().map(|instant| ObservationPoint {
                day: day(instant),
                value: point.value,
            })
        })
        .collect()
}

fn build_auto_observation(
    holding: &Holding,
    history: &FundHistory,
    profile: Option<&FundProfile>,
    benchmark: Option<&[Nav]>,
) -> Option<FundObservation> {
    let groups = holding.group_values();
    if groups.is_empty() || history.is_degraded() {
        return None;
    }
    let accumulated = accumulated_points(history);
    observation::build(&ObservationInput {
        groups: &groups,
        history: &history.navs,
        accumulated: &accumulated,
        benchmark,
        fund_size: profile.and_then(|profile| profile.size),
        purchase_fee: profile.and_then(|profile| {
            parse_percent(profile.original_fee.as_deref())
                .or_else(|| parse_percent(profile.purchase_fee.as_deref()))
        }),
    })
}

async fn benchmark_history(state: &AppState) -> Option<Vec<Nav>> {
    cached(
        &state.cache,
        "market-daily-v1/sh000300",
        BENCHMARK_CACHE_SECONDS,
        async {
            state
                .market
                .index_daily_history(MarketIndex::Csi300, 1500)
                .await
                .map_err(|error| error.to_string())
        },
    )
    .await
    .ok()
}

async fn load_auto_observation(
    state: &AppState,
    holding: &Holding,
    benchmark: Option<&[Nav]>,
) -> Option<FundObservation> {
    if holding.group_values().is_empty() {
        return None;
    }
    let key = observation_cache_key(holding);
    if let Some(cached) = state.cache.read::<FundObservation>(&key) {
        if cached.age_seconds(funddesk_core::cache::now_seconds()) <= OBSERVATION_CACHE_SECONDS {
            return Some(cached.payload);
        }
    }
    let code = holding.id().to_string();
    let history = cached(
        &state.cache,
        &format!("fund-history/{code}"),
        HISTORY_CACHE_SECONDS,
        async {
            state
                .market
                .fund_history(&holding.fund)
                .await
                .map_err(|error| error.to_string())
        },
    )
    .await
    .ok()?;
    let profile = cached(
        &state.cache,
        &format!("fund-profile/{code}"),
        604_800.0,
        async {
            state
                .market
                .fund_profile(&code)
                .await
                .map_err(|error| error.to_string())
        },
    )
    .await
    .ok();
    let observation = build_auto_observation(holding, &history, profile.as_ref(), benchmark)?;
    let _ = state.cache.write(&key, &observation);
    Some(observation)
}

fn store_observation(state: &AppState, holding: &Holding, observation: FundObservation) -> bool {
    let mut board = state.board.lock().unwrap();
    let code = holding.id();
    if !board
        .holdings
        .iter()
        .any(|current| current.id() == code && current.group_values() == holding.group_values())
    {
        return false;
    }
    let observations = board.observations.get_or_insert_with(HashMap::new);
    if observations.get(code) == Some(&observation) {
        return false;
    }
    observations.insert(code.to_string(), observation);
    let _ = state.storage.save(&board);
    true
}

pub async fn refresh_observations(state: &AppState) -> bool {
    let holdings = state
        .board
        .lock()
        .unwrap()
        .holdings
        .iter()
        .filter(|holding| !holding.group_values().is_empty())
        .cloned()
        .collect::<Vec<_>>();
    if holdings.is_empty() {
        return false;
    }
    let benchmark = if holdings
        .iter()
        .any(|holding| holding.group_values().contains(&FundGroup::Red))
    {
        benchmark_history(state).await
    } else {
        None
    };
    let mut changed = false;
    for holding in holdings {
        let Some(observation) = load_auto_observation(state, &holding, benchmark.as_deref()).await
        else {
            continue;
        };
        changed |= store_observation(state, &holding, observation);
    }
    changed
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundDetailView {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub snapshot: Snapshot,
    pub history: Option<FundHistory>,
    pub returns: HashMap<String, Vec<funddesk_core::market::PlotPoint>>,
    pub estimate_series: Vec<Estimate>,
    pub estimate_source: Option<String>,
    pub estimate_failed: bool,
    pub stock_quotes: HashMap<String, StockQuote>,
    pub stock_quote_failed: bool,
    pub profile: Option<FundProfile>,
    pub disclosure: Option<FundDisclosure>,
    pub managers: Option<FundManagerHistory>,
    pub observation: Option<FundObservation>,
    /// 主题基金的行业主题；非主题基金为 None，详情页据此隐藏「主题新闻」。
    pub theme: Option<String>,
    pub errors: Vec<String>,
}

pub async fn fund_temperature(
    state: &AppState,
    code: &str,
    force: bool,
) -> Result<crate::temperature::TemperatureCard, String> {
    use crate::temperature::{reading, TemperatureCard};
    use funddesk_core::clock::latest_trading_day;

    let fund = state
        .board
        .lock()
        .unwrap()
        .holdings
        .iter()
        .find(|holding| holding.id() == code && holding.group_values().contains(&FundGroup::Red))
        .map(|holding| holding.fund.clone())
        .ok_or_else(|| "基金不在红利观察分组".to_string())?;
    let now = chrono::Utc::now();
    let today = day(now);
    let expected_day = latest_trading_day(now);
    if fund.is_money() {
        return Ok(TemperatureCard {
            expected_day,
            reading: None,
            message: Some("该基金使用万份收益口径，无法计算净值温度".into()),
        });
    }

    let key = format!("fund-history/{code}");
    let (history, refresh_failed) = cached_with_status(&state.cache, &key, 120.0, force, async {
        let history = state
            .market
            .fund_history(&fund)
            .await
            .map_err(|error| error.to_string())?;
        if history.is_degraded() {
            return Err("完整历史净值暂不可用".into());
        }
        Ok(history)
    })
    .await?;

    let (reading, message) = match reading(&history.navs, &today) {
        Ok(reading) => (
            Some(reading),
            refresh_failed.then(|| "净值刷新失败 · 显示最近缓存".into()),
        ),
        Err(reason) => (None, Some(reason.into())),
    };
    Ok(TemperatureCard {
        expected_day,
        reading,
        message,
    })
}

pub async fn fund_detail(
    state: &AppState,
    code: &str,
    force: bool,
) -> Result<FundDetailView, String> {
    let board = state.board.lock().unwrap().clone();
    let holding = board
        .holdings
        .iter()
        .find(|holding| holding.id() == code)
        .cloned()
        .ok_or_else(|| "未找到基金".to_string())?;
    let mut snapshot = board.snapshots.get(code).cloned().unwrap_or_default();
    let history_key = format!("fund-history/{code}");
    let profile_key = format!("fund-profile/{code}");
    let disclosure_key = format!("fund-disclosure/{code}");
    let managers_key = format!("fund-managers/{code}");
    let wants_red = holding.group_values().contains(&FundGroup::Red);
    let (history, profile, disclosure, managers, benchmark) = tokio::join!(
        cached(&state.cache, &history_key, HISTORY_CACHE_SECONDS, async {
            state
                .market
                .fund_history(&holding.fund)
                .await
                .map_err(|error| error.to_string())
        }),
        cached(&state.cache, &profile_key, 604_800.0, async {
            state
                .market
                .fund_profile(code)
                .await
                .map_err(|error| error.to_string())
        }),
        cached(&state.cache, &disclosure_key, 604_800.0, async {
            state
                .market
                .fund_disclosure(code)
                .await
                .map_err(|error| error.to_string())
        }),
        cached(&state.cache, &managers_key, 604_800.0, async {
            state
                .market
                .fund_managers(code)
                .await
                .map_err(|error| error.to_string())
        }),
        async {
            if wants_red {
                benchmark_history(state).await
            } else {
                None
            }
        }
    );
    let symbols = disclosure
        .as_ref()
        .ok()
        .map(|report| {
            report
                .holdings
                .iter()
                .filter_map(|holding| holding.stock_quote_symbol())
                .collect::<HashSet<_>>()
        })
        .unwrap_or_default();
    let estimate_key = format!("fund-estimate/{code}");
    let quotes_key = format!("stock-quotes/{code}");
    let (estimate_series, stock_quotes) = tokio::join!(
        cached_with_status(&state.cache, &estimate_key, 90.0, force, async {
            if holding.fund.is_money() {
                Ok(Vec::new())
            } else {
                state
                    .market
                    .sina_snapshot(&holding.fund)
                    .await
                    .map(|snapshot| snapshot.series)
                    .map_err(|error| error.to_string())
            }
        }),
        async {
            if symbols.is_empty() {
                Ok((HashMap::new(), false))
            } else {
                cached_with_status(&state.cache, &quotes_key, 60.0, force, async {
                    state
                        .market
                        .stock_quotes(&symbols)
                        .await
                        .map_err(|error| error.to_string())
                })
                .await
            }
        }
    );
    let mut errors = Vec::new();
    if let Err(error) = &history {
        errors.push(format!("历史净值: {error}"));
    }
    if let Err(error) = &profile {
        errors.push(format!("基金档案: {error}"));
    }
    if let Err(error) = &disclosure {
        errors.push(format!("披露持仓: {error}"));
    }
    if let Err(error) = &managers {
        errors.push(format!("基金经理: {error}"));
    }
    let history = history.ok();
    let profile = profile.ok();
    let target_series = if is_etf_feeder(&holding.fund) {
        let target_code = snapshot.target_etf_code.clone().or_else(|| {
            disclosure
                .as_ref()
                .ok()
                .and_then(|report| report.target_code.clone())
        });
        let base = snapshot.nav().cloned().or_else(|| {
            history
                .as_ref()
                .and_then(|history| history.navs.last().cloned())
        });
        match (target_code, base) {
            (Some(target_code), Some(base)) => {
                let key = format!("fund-target-estimate/{code}/{target_code}/{}", base.day);
                cached_with_status(&state.cache, &key, 90.0, force, async {
                    target_etf_series(
                        state,
                        &base,
                        &target_code,
                        chrono::Utc::now(),
                        target_etf_passthrough(),
                    )
                    .await
                })
                .await
                .ok()
                .map(|(series, _)| series)
                .filter(|series| !series.is_empty())
            }
            _ => None,
        }
    } else {
        None
    };
    let auto_observation = history.as_ref().and_then(|history| {
        build_auto_observation(&holding, history, profile.as_ref(), benchmark.as_deref())
    });
    let observation = if let Some(observation) = auto_observation {
        let _ = state
            .cache
            .write(&observation_cache_key(&holding), &observation);
        store_observation(state, &holding, observation.clone());
        Some(observation)
    } else {
        board
            .observations
            .as_ref()
            .and_then(|observations| observations.get(code))
            .cloned()
    };
    let returns = history
        .as_ref()
        .map(|history| {
            HistoryPeriod::ALL
                .iter()
                .map(|period| {
                    (
                        period.title().to_string(),
                        history.returns(*period, holding.fund.is_money()),
                    )
                })
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default();
    let (mut estimate_series, estimate_source, estimate_failed) = target_series
        .map(|series| (series, Some("目标 ETF".to_string()), false))
        .unwrap_or_else(|| {
            let (series, failed) = estimate_series.unwrap_or((Vec::new(), true));
            let source = (!series.is_empty()).then(|| "新浪财经".to_string());
            (series, source, failed)
        });
    let snapshot_nav_day = snapshot.nav().map(|nav| nav.day.clone());
    estimate_series =
        filter_estimate_series_for_nav_day(estimate_series, snapshot_nav_day.as_deref());
    let estimate_source = estimate_source.filter(|_| !estimate_series.is_empty());
    if let Some(nav) = snapshot.nav() {
        let mismatched = snapshot
            .estimate
            .as_ref()
            .is_some_and(|estimate| estimate.base_day.as_deref() != Some(nav.day.as_str()));
        if mismatched {
            snapshot.estimate = None;
            snapshot.estimate_source = None;
        }
    }
    let (stock_quotes, stock_quote_failed) = stock_quotes.unwrap_or((HashMap::new(), true));
    let theme = news::theme_label(&holding.fund.name, &holding.fund.kind).map(str::to_string);
    Ok(FundDetailView {
        code: code.to_string(),
        name: holding.fund.name.clone(),
        kind: holding.fund.kind.clone(),
        snapshot,
        history,
        returns,
        estimate_series,
        estimate_source,
        estimate_failed,
        stock_quote_failed,
        stock_quotes,
        profile,
        disclosure: disclosure.ok(),
        managers: managers.ok(),
        observation,
        theme,
        errors,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeNewsView {
    /// 识别出的主题，例如「半导体」。
    pub theme: String,
    /// 实际用于检索的资讯关键词。
    pub keyword: String,
    pub items: Vec<ThemeNewsItem>,
    /// 刷新失败但回退了缓存时置真，界面提示「显示上次结果」。
    pub refresh_failed: bool,
}

/// 缓存文件名只保留 ASCII，中文关键词必须先编码；
/// 直接交给缓存层会把每个汉字替换成下划线，等长主题会互相覆盖。
fn theme_news_cache_key(keyword: &str) -> String {
    let encoded = keyword
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("theme-news/{encoded}")
}

pub async fn fund_theme_news(
    state: &AppState,
    code: &str,
    force: bool,
) -> Result<ThemeNewsView, String> {
    let holding = state
        .board
        .lock()
        .unwrap()
        .holdings
        .iter()
        .find(|holding| holding.id() == code)
        .cloned()
        .ok_or_else(|| "未找到基金".to_string())?;
    let theme = news::theme_for_fund(&holding.fund.name, &holding.fund.kind)
        .ok_or_else(|| "该基金不是主题基金".to_string())?;
    let cache_key = theme_news_cache_key(theme.keyword);
    let (items, refresh_failed) = cached_with_status(
        &state.cache,
        &cache_key,
        THEME_NEWS_CACHE_SECONDS,
        force,
        async {
            state
                .market
                .theme_news(theme.keyword, theme.terms, THEME_NEWS_LIMIT)
                .await
                .map_err(|error| error.to_string())
        },
    )
    .await?;
    Ok(ThemeNewsView {
        theme: theme.label.to_string(),
        keyword: theme.keyword.to_string(),
        items,
        refresh_failed,
    })
}

pub async fn fund_disclosure(state: &AppState, code: &str) -> Result<FundDisclosure, String> {
    let key = format!("fund-disclosure/{code}");
    cached(&state.cache, &key, 604_800.0, async {
        state
            .market
            .fund_disclosure(code)
            .await
            .map_err(|error| error.to_string())
    })
    .await
}

/// 定投「预计费率」采用的公开申购费率来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FundFeeSource {
    /// 公开优惠申购费率（基金概况 RATE，通常与支付宝等平台的折扣费率一致）。
    Purchase,
    /// 基金公司原申购费率（基金概况 SOURCERATE）。
    Original,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundFeeRateView {
    pub code: String,
    /// 公开优惠申购费率原文，例如 "0.12%"。
    pub purchase_fee: Option<String>,
    /// 基金公司原申购费率原文，例如 "1.20%"。
    pub original_fee: Option<String>,
    /// 定投「预计费率」可直接填写的小数比率，例如 "0.0012"；无公开费率时为 None。
    pub fee_rate: Option<String>,
    /// feeRate 采用的费率来源。
    pub fee_source: Option<FundFeeSource>,
}

fn percent_text_to_ratio(raw: &str) -> Option<Decimal> {
    let text = raw.trim().trim_end_matches('%').trim();
    if text.is_empty() {
        return None;
    }
    let percent = Decimal::from_str(text).ok()?;
    if percent < Decimal::ZERO {
        return None;
    }
    let ratio = (percent / Decimal::from(100)).round_dp(6).normalize();
    if ratio < Decimal::ONE {
        Some(ratio)
    } else {
        None
    }
}

pub fn fund_fee_rate_from_profile(code: &str, profile: &FundProfile) -> FundFeeRateView {
    let purchase = profile
        .purchase_fee
        .as_deref()
        .and_then(percent_text_to_ratio);
    let original = profile
        .original_fee
        .as_deref()
        .and_then(percent_text_to_ratio);
    let (ratio, source) = match (purchase, original) {
        (Some(ratio), _) => (Some(ratio), Some(FundFeeSource::Purchase)),
        (None, Some(ratio)) => (Some(ratio), Some(FundFeeSource::Original)),
        (None, None) => (None, None),
    };
    FundFeeRateView {
        code: code.to_string(),
        purchase_fee: profile.purchase_fee.clone(),
        original_fee: profile.original_fee.clone(),
        fee_rate: ratio.map(|value| value.to_string()),
        fee_source: source,
    }
}

/// 公开申购费率查询：不要求基金在当前看板中，供定投新建表单默认预填「预计费率」。
pub async fn fund_fee_rate(state: &AppState, code: &str) -> Result<FundFeeRateView, String> {
    let code = code.trim();
    if !Fund::valid_code(code) {
        return Err("基金代码需为 6 位数字。".to_string());
    }
    let key = format!("fund-profile/{code}");
    let profile = cached(&state.cache, &key, 604_800.0, async {
        state
            .market
            .fund_profile(code)
            .await
            .map_err(|error| error.to_string())
    })
    .await?;
    Ok(fund_fee_rate_from_profile(code, &profile))
}

fn cache_key_part(value: &str) -> String {
    value.bytes().map(|byte| format!("{byte:02x}")).collect()
}

fn fetch_lock(key: &str) -> Arc<tokio::sync::Mutex<()>> {
    use std::sync::OnceLock;
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
    let locks = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut locks = locks.lock().unwrap();
    locks
        .entry(key.to_string())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn failure_cooldowns() -> &'static Mutex<HashMap<String, Instant>> {
    use std::sync::OnceLock;
    static COOLDOWNS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn failure_cooldown_remaining(key: &str) -> Option<Duration> {
    let mut cooldowns = failure_cooldowns().lock().unwrap();
    let now = Instant::now();
    let until = *cooldowns.get(key)?;
    if until > now {
        Some(until - now)
    } else {
        cooldowns.remove(key);
        None
    }
}

fn mark_failure(key: &str) {
    mark_failure_for(key, Duration::from_secs(UPSTREAM_FAILURE_COOLDOWN_SECONDS));
}

fn mark_failure_for(key: &str, cooldown: Duration) {
    let mut cooldowns = failure_cooldowns().lock().unwrap();
    let now = Instant::now();
    if cooldowns.len() > 4096 {
        cooldowns.retain(|_, until| *until > now);
    }
    cooldowns.insert(key.to_string(), now + cooldown);
}

fn clear_failure(key: &str) {
    failure_cooldowns().lock().unwrap().remove(key);
}

async fn cached<T, F>(
    cache: &ResearchCache,
    key: &str,
    max_age_seconds: f64,
    fetch: F,
) -> Result<T, String>
where
    T: Serialize + DeserializeOwned + Clone,
    F: Future<Output = Result<T, String>>,
{
    cached_with_status(cache, key, max_age_seconds, false, fetch)
        .await
        .map(|(value, _)| value)
}

// The second return value reports a failed fetch that fell back to a cached value.
async fn cached_with_status<T, F>(
    cache: &ResearchCache,
    key: &str,
    max_age_seconds: f64,
    force: bool,
    fetch: F,
) -> Result<(T, bool), String>
where
    T: Serialize + DeserializeOwned + Clone,
    F: Future<Output = Result<T, String>>,
{
    let stored = cache.read::<T>(key);
    if let Some(cached) = &stored {
        if !force && cached.age_seconds(funddesk_core::cache::now_seconds()) <= max_age_seconds {
            return Ok((cached.payload.clone(), false));
        }
    }
    if let Some(remaining) = failure_cooldown_remaining(key) {
        return match stored {
            Some(cached) => Ok((cached.payload, true)),
            None => Err(format!(
                "上游请求失败，{} 秒内不再重试",
                remaining.as_secs().max(1)
            )),
        };
    }
    match fetch.await {
        Ok(value) => {
            let _ = cache.write(key, &value);
            clear_failure(key);
            Ok((value, false))
        }
        Err(error) => {
            mark_failure(key);
            stored.map(|cached| (cached.payload, true)).ok_or(error)
        }
    }
}

/// 专用净值历史缓存：已确认的最新净值长缓存，待发布净值短检查并指数退避。
///
/// 手动刷新（`force = true`）会在 10 秒共享窗口内合并重复请求；
/// 窗口之外才真正绕过缓存。该逻辑与网页端 `QuoteHub` 保持一致。
async fn cached_nav_history<F>(
    cache: &ResearchCache,
    fund: &Fund,
    force: bool,
    fetch: F,
) -> Result<(Vec<Nav>, bool), String>
where
    F: Future<Output = Result<Vec<Nav>, String>>,
{
    let key = format!("{NAV_HISTORY_CACHE_VERSION}/{}", fund.code);
    let stored = cache.read::<NavHistoryCache>(&key);
    let now = chrono::Utc::now();
    if let Some(cached) = &stored {
        let age = cached.age_seconds(now_seconds());
        if force {
            if age <= NAV_FORCE_DEDUPE_SECONDS {
                return Ok((cached.payload.navs.clone(), false));
            }
        } else {
            let ttl = nav_history_cache_seconds(
                fund.is_cross_border(),
                latest_nav_day(&cached.payload.navs),
                cached.payload.pending_attempts,
                now,
            );
            if age <= ttl {
                return Ok((cached.payload.navs.clone(), false));
            }
        }
    }
    if let Some(remaining) = failure_cooldown_remaining(&key) {
        return match stored {
            Some(cached) => Ok((cached.payload.navs, true)),
            None => Err(format!(
                "上游请求失败，{} 秒内不再重试",
                remaining.as_secs().max(1)
            )),
        };
    }
    match fetch.await {
        Ok(navs) => {
            let pending_attempts = if nav_history_confirmed(fund, &navs, now) {
                0
            } else {
                stored
                    .as_ref()
                    .map(|cached| cached.payload.pending_attempts)
                    .unwrap_or(0)
                    .saturating_add(1)
            };
            let _ = cache.write(
                &key,
                &NavHistoryCache {
                    navs: navs.clone(),
                    pending_attempts,
                },
            );
            clear_failure(&key);
            Ok((navs, false))
        }
        Err(error) => {
            mark_failure(&key);
            stored
                .map(|cached| (cached.payload.navs, true))
                .ok_or(error)
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketCenterView {
    pub breadth: Option<MarketBreadth>,
    pub flows: Option<MarketFlowSeries>,
    pub sectors: Option<Vec<SectorFlow>>,
    pub errors: Vec<String>,
}

pub async fn market_center(state: &AppState, category: &str, period: &str) -> MarketCenterView {
    let key = format!("market-center-v1/{category}/{period}");
    if let Some(cached) = state.cache.read::<MarketCenterView>(&key) {
        if cached.age_seconds(funddesk_core::cache::now_seconds()) <= 30.0 {
            return cached.payload;
        }
    }
    let mut view = MarketCenterView {
        breadth: None,
        flows: None,
        sectors: None,
        errors: Vec::new(),
    };
    if category == "overview" {
        let (breadth, flows) =
            tokio::join!(state.market.market_breadth(), market_flows_cached(state));
        match breadth {
            Ok(value) => view.breadth = Some(value),
            Err(error) => view.errors.push(format!("两市统计: {error}")),
        }
        match flows {
            Ok(value) => view.flows = Some(value),
            Err(error) => view.errors.push(format!("资金流: {error}")),
        }
    } else {
        let category = match category {
            "style" => SectorCategory::Style,
            "concept" => SectorCategory::Concept,
            "region" => SectorCategory::Region,
            _ => SectorCategory::Industry,
        };
        let period = match period {
            "five" => SectorPeriod::FiveDays,
            "ten" => SectorPeriod::TenDays,
            _ => SectorPeriod::Today,
        };
        match state.market.sector_flows(category, period).await {
            Ok(value) => view.sectors = Some(value),
            Err(error) => view.errors.push(format!("板块: {error}")),
        }
    }
    let _ = state.cache.write(&key, &view);
    view
}

async fn market_flows_cached(state: &AppState) -> Result<MarketFlowSeries, String> {
    const KEY: &str = "market-flows-fallback-v1";
    if let Some(cached) = state.cache.read::<MarketFlowSeries>(KEY) {
        if cached.age_seconds(funddesk_core::cache::now_seconds()) < 600.0
            && cached.payload.source.contains("备用")
        {
            return Ok(cached.payload);
        }
    }
    let series = state
        .market
        .market_flows()
        .await
        .map_err(|error| error.to_string())?;
    if series.source.contains("备用") {
        let _ = state.cache.write(KEY, &series);
    }
    Ok(series)
}

pub async fn index_trend(state: &AppState, index: MarketIndex) -> Result<IndexTrendData, String> {
    let key = format!("index-trend-v1/{}", index.raw());
    cached(&state.cache, &key, 60.0, async {
        state
            .market
            .index_trend(index)
            .await
            .map_err(|error| error.to_string())
    })
    .await
}

pub async fn asian_indices(state: &AppState) -> Vec<IndexQuote> {
    cached(&state.cache, "asian-indices-v1", 60.0, async {
        Ok(state.market.asian_indices().await)
    })
    .await
    .unwrap_or_default()
}

pub async fn index_history(
    state: &AppState,
    index: MarketIndex,
    months: u32,
    force: bool,
) -> Result<Vec<Nav>, String> {
    let interval =
        IndexHistoryInterval::for_months(months).ok_or_else(|| "未知指数历史周期".to_string())?;
    let key = format!("index-history-v1/{}/{}", index.raw(), interval.key());
    let fetch = async {
        state
            .market
            .index_history(index, interval)
            .await
            .map_err(|error| error.to_string())
    };
    let rows = if force {
        let rows = fetch.await?;
        let _ = state.cache.write(&key, &rows);
        rows
    } else {
        cached(&state.cache, &key, 300.0, fetch).await?
    };
    Ok(filter_index_history(rows, months))
}

pub async fn index_bars(
    state: &AppState,
    index: MarketIndex,
    months: u32,
    force: bool,
) -> Result<IndexHistorySeries, String> {
    let interval =
        IndexHistoryInterval::for_months(months).ok_or_else(|| "未知指数历史周期".to_string())?;
    let key = format!("index-bars-v1/{}/{}", index.raw(), interval.key());
    let fetch = async {
        state
            .market
            .index_bars(index, interval)
            .await
            .map_err(|error| error.to_string())
    };
    let mut series = if force {
        let series = fetch.await?;
        let _ = state.cache.write(&key, &series);
        series
    } else {
        cached(&state.cache, &key, 300.0, fetch).await?
    };
    series.bars = filter_index_bars(series.bars, months);
    Ok(series)
}

pub async fn stock_history(
    state: &AppState,
    symbol: &str,
    range: StockHistoryRange,
) -> Result<StockHistory, String> {
    let (period, max_age_seconds) = match range {
        StockHistoryRange::Recent => ("recent", 5.0 * 60.0),
        StockHistoryRange::FiveYears => ("five-years", 6.0 * 60.0 * 60.0),
        StockHistoryRange::All => ("all", 6.0 * 60.0 * 60.0),
    };
    let key = format!("stock-history-v1/{symbol}/{period}");
    cached(&state.cache, &key, max_age_seconds, async {
        state
            .market
            .stock_history(symbol, range)
            .await
            .map_err(|error| error.to_string())
    })
    .await
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesQuoteView {
    pub instrument: String,
    pub title: String,
    pub kind: String,
    pub builtin: bool,
    pub price: f64,
    pub reference: Option<f64>,
    pub time: f64,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub open_interest: Option<f64>,
}

fn builtin_futures_view(quote: FuturesQuote) -> FuturesQuoteView {
    let instrument = quote.instrument;
    FuturesQuoteView {
        instrument: instrument.raw().to_string(),
        title: instrument.title().to_string(),
        kind: instrument.quote_kind().to_string(),
        builtin: true,
        price: quote.price.to_f64().unwrap_or_default(),
        reference: to_f64(quote.reference),
        time: quote.time.0,
        open: to_f64(quote.open),
        high: to_f64(quote.high),
        low: to_f64(quote.low),
        open_interest: to_f64(quote.open_interest),
    }
}

fn custom_futures_view(quote: CustomFuturesQuote, title: &str) -> FuturesQuoteView {
    FuturesQuoteView {
        instrument: quote.symbol,
        title: if title.trim().is_empty() {
            quote.name
        } else {
            title.to_string()
        },
        kind: "外盘期货 · 新浪".to_string(),
        builtin: false,
        price: quote.price.to_f64().unwrap_or_default(),
        reference: to_f64(quote.reference),
        time: quote.time.0,
        open: to_f64(quote.open),
        high: to_f64(quote.high),
        low: to_f64(quote.low),
        open_interest: to_f64(quote.open_interest),
    }
}

async fn futures_quotes_via_hub(
    state: &AppState,
    hub: &QuoteHub,
) -> Result<Vec<FuturesQuoteView>, String> {
    let custom_items = state.custom_futures.lock().unwrap().clone();
    let hidden = state
        .futures_hidden
        .lock()
        .unwrap()
        .iter()
        .cloned()
        .collect::<HashSet<_>>();
    let order = state.futures_order.lock().unwrap().clone();
    if custom_items.is_empty()
        && FuturesInstrument::ALL
            .iter()
            .all(|instrument| hidden.contains(instrument.raw()))
    {
        return Ok(Vec::new());
    }
    let builtin = hub.futures_quotes().await;
    let symbols = custom_items
        .iter()
        .map(|item| item.symbol.clone())
        .collect::<Vec<_>>();
    let custom = if symbols.is_empty() {
        Vec::new()
    } else {
        hub.custom_futures_quotes(&symbols).await
    };
    let mut views = builtin
        .into_iter()
        .filter(|quote| !hidden.contains(quote.instrument.raw()))
        .map(builtin_futures_view)
        .collect::<Vec<_>>();
    for item in &custom_items {
        if let Some(quote) = custom
            .iter()
            .find(|quote| quote.symbol == item.symbol)
            .cloned()
        {
            views.push(custom_futures_view(quote, &item.title));
        }
    }
    apply_futures_order(&mut views, &order);
    if views.is_empty() {
        return Err("暂无期货报价".to_string());
    }
    Ok(views)
}

pub async fn futures_quotes(state: &AppState) -> Result<Vec<FuturesQuoteView>, String> {
    if let Some(hub) = &state.quote_hub {
        return futures_quotes_via_hub(state, hub).await;
    }
    if let Some(views) = cached_futures(state) {
        return Ok(views);
    }
    let _guard = state.futures_fetch.lock().await;
    if let Some(views) = cached_futures(state) {
        return Ok(views);
    }
    let custom_items = state.custom_futures.lock().unwrap().clone();
    let hidden = state
        .futures_hidden
        .lock()
        .unwrap()
        .iter()
        .cloned()
        .collect::<HashSet<_>>();
    let order = state.futures_order.lock().unwrap().clone();
    if custom_items.is_empty()
        && FuturesInstrument::ALL
            .iter()
            .all(|instrument| hidden.contains(instrument.raw()))
    {
        return Ok(Vec::new());
    }
    let builtin_result = state.market.futures_quotes().await;
    let symbols = custom_items
        .iter()
        .map(|item| item.symbol.clone())
        .collect::<Vec<_>>();
    let custom = if symbols.is_empty() {
        Vec::new()
    } else {
        state
            .market
            .custom_futures_quotes(&symbols)
            .await
            .unwrap_or_default()
    };
    let mut views = builtin_result
        .as_ref()
        .map(|quotes| {
            quotes
                .iter()
                .filter(|quote| !hidden.contains(quote.instrument.raw()))
                .cloned()
                .map(builtin_futures_view)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for item in &custom_items {
        if let Some(quote) = custom
            .iter()
            .find(|quote| quote.symbol == item.symbol)
            .cloned()
        {
            views.push(custom_futures_view(quote, &item.title));
        }
    }
    if views.is_empty() {
        if let Err(error) = builtin_result {
            return Err(error.to_string());
        }
        if !custom_items.is_empty() {
            return Err("暂无期货报价".to_string());
        }
        return Ok(Vec::new());
    }
    apply_futures_order(&mut views, &order);
    if let Ok(mut cached) = state.futures_cache.lock() {
        *cached = Some((Instant::now(), views.clone()));
    }
    Ok(views)
}

fn cached_futures(state: &AppState) -> Option<Vec<FuturesQuoteView>> {
    let cached = state.futures_cache.lock().ok()?;
    let (saved_at, views) = cached.as_ref()?;
    (saved_at.elapsed() < Duration::from_secs(10)).then(|| views.clone())
}

fn clear_futures_cache(state: &AppState) {
    if let Ok(mut cached) = state.futures_cache.lock() {
        *cached = None;
    }
}

pub fn reorder_futures(state: &AppState, order: Vec<String>) -> Result<(), String> {
    let mut known = state
        .custom_futures
        .lock()
        .unwrap()
        .iter()
        .map(|item| item.symbol.clone())
        .collect::<HashSet<_>>();
    known.extend(
        FuturesInstrument::ALL
            .iter()
            .map(|instrument| instrument.raw().to_string()),
    );
    let order = normalize_futures_symbols(order)
        .into_iter()
        .filter(|symbol| known.contains(symbol))
        .collect::<Vec<_>>();
    if order.is_empty() {
        return Err("期货排序中没有可调整的品种".to_string());
    }
    save_futures_order(&state.storage, &order);
    *state.futures_order.lock().unwrap() = order;
    clear_futures_cache(state);
    Ok(())
}

pub async fn futures_intraday(state: &AppState, raw: &str) -> Result<FuturesIntraday, String> {
    state
        .market
        .futures_intraday_raw(raw)
        .await
        .map_err(|error| error.to_string())
}

pub async fn search_futures(
    state: &AppState,
    keyword: &str,
) -> Result<Vec<FuturesSuggestion>, String> {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("futures-search-v1/{}", cache_key_part(keyword));
    cached(&state.cache, &key, 600.0, async {
        state
            .market
            .search_futures(keyword)
            .await
            .map_err(|error| error.to_string())
    })
    .await
}

pub async fn add_futures(
    state: &AppState,
    symbol: &str,
    title: &str,
) -> Result<Vec<FuturesQuoteView>, String> {
    let symbol = symbol.trim().to_ascii_uppercase();
    if symbol.is_empty()
        || symbol.len() > 12
        || !symbol.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err("期货代码只能包含字母和数字".to_string());
    }
    if let Some(instrument) = FuturesInstrument::ALL
        .iter()
        .find(|instrument| instrument.raw() == symbol)
    {
        {
            let mut hidden = state.futures_hidden.lock().unwrap();
            let Some(index) = hidden.iter().position(|item| item == &symbol) else {
                return Err("该品种已在列表中".to_string());
            };
            hidden.remove(index);
            save_hidden_futures(&state.storage, &hidden);
        }
        {
            let mut order = state.futures_order.lock().unwrap();
            if !order.is_empty() && !order.iter().any(|item| item == instrument.raw()) {
                order.push(symbol);
                save_futures_order(&state.storage, &order);
            }
        }
        clear_futures_cache(state);
        return futures_quotes(state).await;
    }
    if state
        .custom_futures
        .lock()
        .unwrap()
        .iter()
        .any(|item| item.symbol == symbol)
    {
        return Err("该品种已在自选期货中".to_string());
    }
    let quote = state
        .market
        .custom_futures_quotes(std::slice::from_ref(&symbol))
        .await
        .map_err(|_| "未找到该期货代码，或当前没有报价".to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| "未找到该期货代码".to_string())?;
    let title = if title.trim().is_empty() {
        quote.name
    } else {
        title.trim().to_string()
    };
    {
        let mut items = state.custom_futures.lock().unwrap();
        items.push(CustomFutures { symbol, title });
        save_custom_futures(&state.storage, &items);
    }
    clear_futures_cache(state);
    futures_quotes(state).await
}

pub async fn remove_futures(
    state: &AppState,
    symbol: &str,
) -> Result<Vec<FuturesQuoteView>, String> {
    let symbol = symbol.trim().to_ascii_uppercase();
    let builtin = FuturesInstrument::ALL
        .iter()
        .any(|instrument| instrument.raw() == symbol);
    if builtin {
        let mut hidden = state.futures_hidden.lock().unwrap();
        if hidden.iter().any(|item| item == &symbol) {
            return Err("该品种已移除".to_string());
        }
        hidden.push(symbol.clone());
        save_hidden_futures(&state.storage, &hidden);
    } else {
        let mut items = state.custom_futures.lock().unwrap();
        let before = items.len();
        items.retain(|item| item.symbol != symbol);
        if items.len() == before {
            return Err("未找到该期货品种".to_string());
        }
        save_custom_futures(&state.storage, &items);
    }
    {
        let mut order = state.futures_order.lock().unwrap();
        let before = order.len();
        order.retain(|item| item != &symbol);
        if order.len() != before {
            save_futures_order(&state.storage, &order);
        }
    }
    clear_futures_cache(state);
    futures_quotes(state).await
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesDetailView {
    pub instrument: String,
    pub title: String,
    pub quote: Option<FuturesQuoteView>,
    pub intraday: Option<FuturesIntraday>,
    pub daily: Vec<FuturesCandle>,
    pub weekly: Vec<FuturesCandle>,
    pub monthly: Vec<FuturesCandle>,
    pub five: Option<FuturesFiveSessions>,
    pub errors: Vec<String>,
}

pub async fn futures_detail(state: &AppState, raw: &str) -> Result<FuturesDetailView, String> {
    let custom_title = state
        .custom_futures
        .lock()
        .unwrap()
        .iter()
        .find(|item| item.symbol == raw)
        .map(|item| item.title.clone());
    let title_key = custom_title
        .as_deref()
        .map(cache_key_part)
        .unwrap_or_else(|| "builtin".to_string());
    let key = format!("futures-detail-v1/{raw}/{title_key}");
    cached(&state.cache, &key, 30.0, futures_detail_fetch(state, raw)).await
}

async fn futures_detail_fetch(state: &AppState, raw: &str) -> Result<FuturesDetailView, String> {
    let instrument = FuturesInstrument::ALL
        .into_iter()
        .find(|instrument| instrument.raw() == raw);
    let custom = state
        .custom_futures
        .lock()
        .unwrap()
        .iter()
        .find(|item| item.symbol == raw)
        .cloned();
    let title = instrument
        .map(|instrument| instrument.title().to_string())
        .or_else(|| custom.as_ref().map(|item| item.title.clone()))
        .ok_or_else(|| "未知期货品种".to_string())?;
    if let Some(instrument) = instrument {
        let quotes = state.market.futures_quotes().await;
        let (quotes, intraday, daily, five) = tokio::join!(
            async { quotes },
            state.market.futures_intraday(instrument),
            state.market.futures_daily(instrument),
            state.market.futures_five_sessions(instrument, None)
        );
        let mut errors = Vec::new();
        if let Err(error) = &intraday {
            errors.push(format!("分时: {error}"));
        }
        if let Err(error) = &daily {
            errors.push(format!("日 K: {error}"));
        }
        if let Err(error) = &five {
            errors.push(format!("五日: {error}"));
        }
        if let Err(error) = &quotes {
            errors.push(format!("报价: {error}"));
        }
        let daily = daily.unwrap_or_default();
        let weekly = FuturesCandle::aggregate(&daily, funddesk_core::market::CandlePeriod::Weekly);
        let monthly =
            FuturesCandle::aggregate(&daily, funddesk_core::market::CandlePeriod::Monthly);
        return Ok(FuturesDetailView {
            instrument: instrument.raw().to_string(),
            title,
            quote: quotes
                .ok()
                .unwrap_or_default()
                .into_iter()
                .find(|quote| quote.instrument == instrument)
                .map(builtin_futures_view),
            intraday: intraday.ok(),
            daily,
            weekly,
            monthly,
            five: five.ok(),
            errors,
        });
    }
    let custom_symbol = vec![raw.to_string()];
    let (quote, intraday, daily) = tokio::join!(
        state.market.custom_futures_quotes(&custom_symbol),
        state.market.futures_intraday_raw(raw),
        state.market.futures_daily_raw(raw)
    );
    let mut errors = Vec::new();
    if let Err(error) = &intraday {
        errors.push(format!("分时: {error}"));
    }
    if let Err(error) = &daily {
        errors.push(format!("日 K: {error}"));
    }
    if let Err(error) = &quote {
        errors.push(format!("报价: {error}"));
    }
    let daily = daily.unwrap_or_default();
    let weekly = FuturesCandle::aggregate(&daily, funddesk_core::market::CandlePeriod::Weekly);
    let monthly = FuturesCandle::aggregate(&daily, funddesk_core::market::CandlePeriod::Monthly);
    let five = five_sessions_from_daily(&daily);
    let quote = quote
        .ok()
        .and_then(|quotes| quotes.into_iter().next())
        .map(|quote| custom_futures_view(quote, &title));
    Ok(FuturesDetailView {
        instrument: raw.to_string(),
        title,
        quote,
        intraday: intraday.ok(),
        daily,
        weekly,
        monthly,
        five,
        errors,
    })
}

fn five_sessions_from_daily(candles: &[FuturesCandle]) -> Option<FuturesFiveSessions> {
    if candles.len() < 5 {
        return None;
    }
    let sessions = candles
        .iter()
        .rev()
        .take(5)
        .rev()
        .map(|candle| FuturesSessionPrices {
            day: candle.day,
            prices: vec![candle.close],
        })
        .collect::<Vec<_>>();
    Some(FuturesFiveSessions {
        sessions,
        is_minute_series: false,
        reference: candles.iter().rev().nth(5).map(|candle| candle.close),
    })
}

fn board_refresh_interval(state: &AppState) -> Duration {
    Duration::from_secs(state.board.lock().unwrap().refresh_interval_value().max(5) as u64)
}

pub fn board_refresh_remaining(state: &AppState) -> Option<u64> {
    let interval = board_refresh_interval(state);
    let refresh = state.refresh.lock().unwrap();
    (!refresh.busy).then(|| {
        let remaining = refresh.remaining(interval);
        remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0)
    })
}

/// 自动刷新触发的落盘最小间隔；用户主动修改（加删基金、改设置等）不受此限制。
const REFRESH_SAVE_MIN_INTERVAL: Duration = Duration::from_secs(60);

fn refresh_save_due(state: &AppState) -> bool {
    let mut last = state.last_refresh_save.lock().unwrap();
    refresh_save_allowed(&mut last, Instant::now())
}

fn refresh_save_allowed(slot: &mut Option<Instant>, now: Instant) -> bool {
    match *slot {
        Some(at) if now.duration_since(at) < REFRESH_SAVE_MIN_INTERVAL => false,
        _ => {
            *slot = Some(now);
            true
        }
    }
}

/// 清理可安全再生的无用文件（临时文件、过期研究缓存、过大日志）。
pub fn cleanup_useless_files(state: &AppState) -> funddesk_core::storage::CleanupReport {
    funddesk_core::storage::cleanup_useless_files(state.storage.directory())
}

/// 追加前端错误日志到数据目录 frontend.log，文件有大小上限。
pub fn append_frontend_log(
    state: &AppState,
    entries: &[funddesk_core::storage::FrontendLogEntry],
) -> Result<(), String> {
    funddesk_core::storage::append_frontend_log(state.storage.directory(), entries)
        .map_err(|error| error.to_string())
}

/// 读取数据目录 frontend.log 的最近内容（最多 16 KB），供 App 内“查看错误日志”使用。
pub fn read_frontend_log(state: &AppState) -> String {
    funddesk_core::storage::read_frontend_log(state.storage.directory(), 16 * 1024)
}

pub fn try_begin_refresh(state: &AppState, automatic: bool) -> bool {
    let interval = board_refresh_interval(state);
    let mut refresh = state.refresh.lock().unwrap();
    if refresh.busy || (automatic && !refresh.remaining(interval).is_zero()) {
        return false;
    }
    refresh.busy = true;
    true
}

pub fn finish_refresh(state: &AppState, checked_quotes: bool) {
    let mut refresh = state.refresh.lock().unwrap();
    if checked_quotes {
        refresh.completed_at = Some(Instant::now());
    }
    refresh.busy = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn red_index_test_board(as_of: &str) -> RedIndexBoard {
        RedIndexBoard {
            as_of: as_of.to_string(),
            updated_at: "2026-12-13 10:30".to_string(),
            bond_yield: Some(1.8),
            source: "test".to_string(),
            indices: vec![funddesk_core::red_index::RedIndexValuation {
                code: "000922".to_string(),
                name: "中证红利".to_string(),
                as_of: as_of.to_string(),
                rsi: Some(55.0),
                rsi_history: vec![funddesk_core::red_index::RedIndexRsiPoint {
                    day: as_of.to_string(),
                    close: 1.0,
                    rsi: 55.0,
                    provisional: false,
                }],
                ..Default::default()
            }],
            warnings: Vec::new(),
        }
    }

    fn shanghai_at(text: &str) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&chrono::Utc)
    }

    #[test]
    fn save_menu_bar_preserves_requested_order() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-menu-bar-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let state = AppState {
            storage: BoardStorage::new(&directory),
            market: MarketClient::new().unwrap(),
            cache: ResearchCache::new(&directory),
            board: Mutex::new(Board::default()),
            save_on_refresh: true,
            quote_ttl_seconds: 5.0,
            quote_hub: None,
            max_holdings: None,
            catalog: Arc::default(),
            custom_futures: Mutex::default(),
            futures_hidden: Mutex::default(),
            futures_order: Mutex::default(),
            index_quotes: Mutex::default(),
            index_refresh: tokio::sync::Mutex::default(),
            futures_cache: Mutex::default(),
            futures_fetch: tokio::sync::Mutex::default(),
            refresh: Mutex::default(),
            last_refresh_save: Mutex::default(),
        };
        let view = save_menu_bar(
            &state,
            true,
            &[
                "dayProfit".to_string(),
                "change".to_string(),
                "points".to_string(),
                "rate".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(
            view.settings.menu_bar_items,
            vec!["dayProfit", "change", "points", "rate"]
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn completed_trading_day_tracks_close_and_holidays() {
        assert_eq!(
            completed_trading_day_key(shanghai_at("2026-12-11T15:30:00+08:00")),
            "20261211"
        );
        assert_eq!(
            completed_trading_day_key(shanghai_at("2026-12-11T14:30:00+08:00")),
            "20261210"
        );
        assert_eq!(
            completed_trading_day_key(shanghai_at("2026-12-12T10:00:00+08:00")),
            "20261211"
        );
        assert_eq!(
            completed_trading_day_key(shanghai_at("2026-12-14T08:00:00+08:00")),
            "20261211"
        );
        assert_eq!(
            completed_trading_day_key(shanghai_at("2026-10-01T16:00:00+08:00")),
            "20260930"
        );
    }

    #[test]
    fn red_index_cache_freshness_follows_daily_data() {
        let now = shanghai_at("2026-12-11T16:00:00+08:00");
        let current = red_index_test_board("20261211");
        assert!(red_index_cache_is_fresh(
            &current,
            Duration::from_secs(48 * 60 * 60),
            now
        ));

        let lagging = red_index_test_board("20261210");
        assert!(red_index_cache_is_fresh(
            &lagging,
            Duration::from_secs(5 * 60),
            now
        ));
        assert!(!red_index_cache_is_fresh(
            &lagging,
            Duration::from_secs(11 * 60),
            now
        ));

        let mut without_rsi = current.clone();
        without_rsi.indices[0].rsi = None;
        assert!(!red_index_cache_is_fresh(
            &without_rsi,
            Duration::from_secs(5 * 60),
            now
        ));
    }

    #[test]
    fn legacy_red_index_cache_is_read_with_file_age() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-red-index-legacy-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        std::fs::create_dir_all(cache.root()).unwrap();
        let board = red_index_test_board("20261211");
        std::fs::write(
            cache.path(RED_INDEX_CACHE_KEY),
            serde_json::to_vec(&board).unwrap(),
        )
        .unwrap();
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            cache,
            Arc::new(Mutex::new(None)),
        );

        let cached = read_red_index_cache(&state).unwrap();
        assert_eq!(cached.payload.as_of, "20261211");
        assert!(red_index_cache_age(&cached) < Duration::from_secs(5));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn red_index_valuation_returns_fresh_daily_cache_without_upstream() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-red-index-fresh-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let board = red_index_test_board(&completed_trading_day_key(chrono::Utc::now()));
        cache.write(RED_INDEX_CACHE_KEY, &board).unwrap();
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            cache,
            Arc::new(Mutex::new(None)),
        );

        let result = red_index_valuation(&state, false).await.unwrap();
        assert_eq!(result.as_of, board.as_of);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn red_index_cache_is_shared_across_web_user_directories() {
        let root = std::env::temp_dir().join(format!(
            "funddesk-red-index-shared-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&root);
        let board = red_index_test_board(&completed_trading_day_key(chrono::Utc::now()));
        cache.write(RED_INDEX_CACHE_KEY, &board).unwrap();
        let state_a = AppState::open_with(
            root.join("users/a"),
            MarketClient::new().unwrap(),
            cache.clone(),
            Arc::new(Mutex::new(None)),
        );
        let state_b = AppState::open_with(
            root.join("users/b"),
            MarketClient::new().unwrap(),
            cache,
            Arc::new(Mutex::new(None)),
        );

        assert_eq!(state_a.cache.root(), state_b.cache.root());
        let first = red_index_valuation(&state_a, false).await.unwrap();
        let second = red_index_valuation(&state_b, false).await.unwrap();
        assert_eq!(first.as_of, second.as_of);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn red_index_force_refresh_is_debounced() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-red-index-force-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let board = red_index_test_board("20260101");
        cache.write(RED_INDEX_CACHE_KEY, &board).unwrap();
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            cache,
            Arc::new(Mutex::new(None)),
        );

        let result =
            tokio::time::timeout(Duration::from_secs(2), red_index_valuation(&state, true))
                .await
                .expect("force refresh should reuse a just-written cache")
                .unwrap();
        assert_eq!(result.as_of, board.as_of);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn stock_history_uses_shared_cache_without_upstream() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-stock-history-cache-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let history = StockHistory {
            adjusted: true,
            prices: Vec::new(),
        };
        cache
            .write("stock-history-v1/sh600150/recent", &history)
            .unwrap();
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            cache,
            Arc::new(Mutex::new(None)),
        );

        let result = stock_history(&state, "sh600150", StockHistoryRange::Recent)
            .await
            .unwrap();
        assert!(result.adjusted);
        assert!(result.prices.is_empty());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn futures_detail_uses_shared_cache_without_upstream() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-futures-detail-cache-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let detail = FuturesDetailView {
            instrument: "VX".to_string(),
            title: "VIX".to_string(),
            quote: None,
            intraday: None,
            daily: Vec::new(),
            weekly: Vec::new(),
            monthly: Vec::new(),
            five: None,
            errors: Vec::new(),
        };
        cache
            .write("futures-detail-v1/VX/builtin", &detail)
            .unwrap();
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            cache,
            Arc::new(Mutex::new(None)),
        );

        let result = futures_detail(&state, "VX").await.unwrap();
        assert_eq!(result.title, "VIX");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn target_etf_estimate_applies_feeder_passthrough() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-08T06:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let base = Nav {
            day: "2026-12-07".to_string(),
            value: Decimal::ONE,
            rate: None,
            annualized_rate: None,
            cumulative_value: None,
            source: "test".to_string(),
        };
        let quote = EtfQuote {
            rate: Decimal::new(100, 1),
            nav_rate: Some(Decimal::new(100, 1)),
            time: SwiftDate::from_utc(now),
        };

        let estimate = etf_estimate(&base, &quote, now, target_etf_passthrough()).unwrap();
        assert_eq!(estimate.percent, Decimal::new(95, 1));
        assert_eq!(estimate.value, Decimal::new(1095, 3));

        let fallback = EtfQuote {
            nav_rate: None,
            ..quote
        };
        let estimate = etf_estimate(&base, &fallback, now, target_etf_passthrough()).unwrap();
        assert_eq!(estimate.percent, Decimal::new(95, 1));
    }

    #[test]
    fn theme_news_cache_keys_stay_distinct_after_ascii_encoding() {
        let semiconductor = theme_news_cache_key("半导体");
        let new_energy = theme_news_cache_key("新能源");
        assert_ne!(semiconductor, new_energy);
        assert!(semiconductor
            .chars()
            .all(|character| character.is_ascii_alphanumeric()
                || matches!(character, '-' | '/' | '_')));
    }

    #[test]
    fn index_refresh_preserves_last_quotes_on_failed_and_partial_responses() {
        let quote = |index: MarketIndex, value: i64| IndexQuote {
            index,
            value: Decimal::from(value),
            previous_close: None,
            open: None,
            high: None,
            low: None,
            change: Decimal::ZERO,
            rate: Decimal::ZERO,
            timestamp: "2026-12-01 11:06:00".to_string(),
            turnover: None,
            volume: None,
            amount: None,
        };
        let full_snapshot = || {
            MarketIndex::DISPLAY_ORDER
                .into_iter()
                .map(|index| quote(index, 100))
                .collect()
        };
        let mut latest = IndexRefreshView::default();
        latest.record(full_snapshot());
        assert!(!latest.failed && !latest.incomplete);
        let checked_at = latest.checked_at.clone();
        assert!(checked_at.is_some());

        latest.record(Vec::new());
        assert!(latest.failed && !latest.incomplete);
        assert_eq!(latest.checked_at, checked_at);
        assert_eq!(latest.quotes.len(), MarketIndex::DISPLAY_ORDER.len());

        latest.record(vec![quote(MarketIndex::ShanghaiComposite, 101)]);
        assert!(!latest.failed && latest.incomplete);
        assert_eq!(latest.quotes.len(), MarketIndex::DISPLAY_ORDER.len());
        for datum in &latest.quotes {
            let expected = if datum.index == MarketIndex::ShanghaiComposite {
                101
            } else {
                100
            };
            assert_eq!(datum.value, Decimal::from(expected));
        }

        latest.record(full_snapshot());
        assert!(!latest.failed && !latest.incomplete);
        assert!(latest
            .quotes
            .iter()
            .all(|datum| datum.value == Decimal::from(100)));
    }

    fn quote_view(symbol: &str) -> FuturesQuoteView {
        FuturesQuoteView {
            instrument: symbol.to_string(),
            title: symbol.to_string(),
            kind: "CFD".to_string(),
            builtin: true,
            price: 1.0,
            reference: None,
            time: 0.0,
            open: None,
            high: None,
            low: None,
            open_interest: None,
        }
    }

    #[tokio::test]
    async fn manual_detail_refresh_bypasses_fresh_cache_and_reports_fallback() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-detail-cache-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let key = "fund-estimate/110020";
        cache.write(key, &1).unwrap();

        let cached = cached_with_status::<i32, _>(&cache, key, 90.0, false, async {
            panic!("fresh cache should be used on open");
        })
        .await;
        assert_eq!(cached, Ok((1, false)));

        let fresh = cached_with_status(&cache, key, 90.0, true, async { Ok(2) }).await;
        assert_eq!(fresh, Ok((2, false)));
        let stored = cache.read::<i32>(key).unwrap();

        let fallback = cached_with_status::<i32, _>(&cache, key, 90.0, true, async {
            Err("offline".to_string())
        })
        .await;
        assert_eq!(fallback, Ok((2, true)));
        assert_eq!(cache.read::<i32>(key).unwrap().saved_at, stored.saved_at);

        let missing = cached_with_status::<i32, _>(&cache, "missing", 90.0, true, async {
            Err("offline".to_string())
        })
        .await;
        assert_eq!(missing, Err("offline".to_string()));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn failure_cooldown_serves_stale_without_retrying_upstream() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let directory = std::env::temp_dir().join(format!(
            "funddesk-cooldown-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let key = format!(
            "cooldown-test/{}",
            funddesk_core::cache::now_seconds().to_bits()
        );
        cache.write(&key, &7).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));

        let first_calls = calls.clone();
        let first = cached_with_status::<i32, _>(&cache, &key, 0.0, true, async move {
            first_calls.fetch_add(1, Ordering::SeqCst);
            Err("offline".to_string())
        })
        .await;
        assert_eq!(first, Ok((7, true)));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(failure_cooldown_remaining(&key).is_some());

        let second_calls = calls.clone();
        let second = cached_with_status::<i32, _>(&cache, &key, 0.0, true, async move {
            second_calls.fetch_add(1, Ordering::SeqCst);
            Ok(9)
        })
        .await;
        assert_eq!(second, Ok((7, true)));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        clear_failure(&key);
        assert!(failure_cooldown_remaining(&key).is_none());
        let _ = std::fs::remove_dir_all(directory);
    }

    fn test_nav(day: &str, value: &str, rate: &str) -> Nav {
        Nav {
            day: day.to_string(),
            value: Decimal::from_str(value).unwrap(),
            rate: Some(Decimal::from_str(rate).unwrap()),
            annualized_rate: None,
            cumulative_value: None,
            source: "test".to_string(),
        }
    }

    fn test_estimate(
        market_day: &str,
        base_day: &str,
        percent: &str,
        timestamp: SwiftDate,
    ) -> Estimate {
        Estimate {
            timestamp,
            market_day: market_day.to_string(),
            base_day: Some(base_day.to_string()),
            value: Decimal::from_str("0.71555").unwrap(),
            percent: Decimal::from_str(percent).unwrap(),
        }
    }

    fn write_nav_cache(
        cache: &ResearchCache,
        fund: &Fund,
        navs: &[Nav],
        saved_at: f64,
        pending_attempts: u32,
    ) {
        let key = format!("{NAV_HISTORY_CACHE_VERSION}/{}", fund.code);
        std::fs::create_dir_all(cache.root()).unwrap();
        let cached = Cached {
            saved_at,
            payload: NavHistoryCache {
                navs: navs.to_vec(),
                pending_attempts,
            },
        };
        std::fs::write(cache.path(&key), serde_json::to_vec(&cached).unwrap()).unwrap();
    }

    #[tokio::test]
    async fn nav_cache_reuses_confirmed_history_and_coalesces_forced_refresh() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let directory = std::env::temp_dir().join(format!(
            "funddesk-nav-cache-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let fund = Fund {
            code: "006327".to_string(),
            name: "易方达中证海外互联网50ETF联接(QDII)A".to_string(),
            kind: "指数型-海外股票".to_string(),
            initials: String::new(),
            pinyin: String::new(),
        };
        let today = day(chrono::Utc::now());
        let navs = vec![test_nav(&today, "0.7078", "0.51")];
        write_nav_cache(&cache, &fund, &navs, now_seconds() - 3600.0, 0);

        let calls = Arc::new(AtomicUsize::new(0));
        let first_calls = calls.clone();
        let first_navs = navs.clone();
        let first = cached_nav_history(&cache, &fund, false, async move {
            first_calls.fetch_add(1, Ordering::SeqCst);
            Ok(first_navs)
        })
        .await
        .unwrap();
        assert_eq!(first.0[0].day, today);
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        let forced_calls = calls.clone();
        let forced_navs = navs.clone();
        let forced = cached_nav_history(&cache, &fund, true, async move {
            forced_calls.fetch_add(1, Ordering::SeqCst);
            Ok(forced_navs)
        })
        .await
        .unwrap();
        assert_eq!(forced.0[0].day, today);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let deduped_calls = calls.clone();
        cached_nav_history(&cache, &fund, true, async move {
            deduped_calls.fetch_add(1, Ordering::SeqCst);
            Ok(navs)
        })
        .await
        .unwrap();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "10 秒共享窗口应合并重复强制刷新"
        );

        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn pending_nav_cache_expires_and_increments_backoff() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-nav-pending-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let cache = ResearchCache::new(&directory);
        let fund = Fund {
            code: "006327".to_string(),
            name: "易方达中证海外互联网50ETF联接(QDII)A".to_string(),
            kind: "指数型-海外股票".to_string(),
            initials: String::new(),
            pinyin: String::new(),
        };
        let stale = vec![test_nav("2000-01-01", "0.6500", "0.10")];
        write_nav_cache(&cache, &fund, &stale, now_seconds() - 2.0 * 60.0 * 60.0, 0);

        let navs = cached_nav_history(&cache, &fund, false, async { Ok(stale.clone()) })
            .await
            .unwrap();
        assert_eq!(navs.0[0].day, "2000-01-01");
        let stored = cache
            .read::<NavHistoryCache>(&format!("{NAV_HISTORY_CACHE_VERSION}/{}", fund.code))
            .unwrap();
        assert_eq!(stored.payload.pending_attempts, 1);

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn estimate_series_drops_points_from_a_previous_nav_base() {
        let now = SwiftDate::from_utc(chrono::Utc::now());
        let series = vec![
            test_estimate("2026-12-14", "2026-12-10", "1.6122", now),
            test_estimate("2026-12-14", "2026-12-11", "0.5616", now),
        ];
        let filtered = filter_estimate_series_for_nav_day(series, Some("2026-12-11"));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].base_day.as_deref(), Some("2026-12-11"));
    }

    #[test]
    fn build_view_hides_estimate_that_does_not_match_latest_nav() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-build-view-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let storage = BoardStorage::new(&directory);
        let now = funddesk_core::clock::timestamp("2026-12-14", "17:45").unwrap();
        let holding = Holding {
            fund: Fund {
                code: "006327".to_string(),
                name: "易方达中证海外互联网50ETF联接(QDII)A".to_string(),
                kind: "指数型-海外股票".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from(142_552)),
            cost_per_share: None,
            groups: None,
        };
        let mut snapshot = Snapshot {
            history: vec![test_nav("2026-12-11", "0.7078", "0.51")],
            ..Snapshot::default()
        };
        snapshot.estimate = Some(test_estimate(
            "2026-12-14",
            "2026-12-10",
            "1.6122",
            SwiftDate::from_utc(funddesk_core::clock::timestamp("2026-12-14", "16:04").unwrap()),
        ));
        snapshot.estimate_source = Some("新浪财经".to_string());
        let mut board = Board {
            holdings: vec![holding],
            ..Board::default()
        };
        board.snapshots.insert("006327".to_string(), snapshot);

        let view = build_view(&board, &storage, now);
        let row = &view.rows[0];
        assert_eq!(row.estimate_rate, None);
        assert_eq!(row.estimate_source, None);
        assert_eq!(row.day_profit, None);
        assert_eq!(
            row.exclusion.as_deref(),
            Some("估值基准日与正式净值日不一致")
        );

        // 今日官方净值公布后，保留最近估算，但标记为失效供界面置灰。
        board.snapshots.get_mut("006327").unwrap().history = vec![
            test_nav("2026-12-11", "0.7078", "0.51"),
            test_nav("2026-12-14", "0.7100", "0.31"),
        ];
        let view = build_view(&board, &storage, now);
        let row = &view.rows[0];
        assert_eq!(row.estimate_rate, Some(1.6122));
        assert!(!row.estimate_fresh);
        assert_eq!(row.estimate_base_day.as_deref(), Some("2026-12-10"));

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn failure_cooldown_can_be_cleared() {
        let key = format!(
            "cooldown-clear/{}",
            funddesk_core::cache::now_seconds().to_bits()
        );
        mark_failure(&key);
        assert!(failure_cooldown_remaining(&key).is_some());
        clear_failure(&key);
        assert!(failure_cooldown_remaining(&key).is_none());
    }

    #[test]
    fn failure_cooldown_accepts_red_index_duration() {
        let key = format!(
            "red-index-cooldown/{}",
            funddesk_core::cache::now_seconds().to_bits()
        );
        mark_failure_for(&key, RED_INDEX_FAILURE_COOLDOWN);
        let remaining = failure_cooldown_remaining(&key).expect("cooldown should be active");
        assert!(remaining > Duration::from_secs(4 * 60));
        clear_failure(&key);
    }

    fn test_holding(code: &str) -> Holding {
        Holding {
            fund: Fund {
                code: code.to_string(),
                name: code.to_string(),
                kind: "股票型".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: None,
            cost_per_share: None,
            groups: None,
        }
    }

    #[derive(Clone)]
    struct ValuationMock {
        state: Arc<Mutex<ValuationMockState>>,
    }

    struct ValuationMockState {
        nav_day: String,
        nav_value: String,
    }

    async fn valuation_mock(
        axum::extract::State(mock): axum::extract::State<ValuationMock>,
        uri: axum::http::Uri,
    ) -> String {
        let path = uri.path();
        if path.contains("f10/lsjz") {
            let state = mock.state.lock().unwrap();
            return serde_json::json!({
                "Data": {
                    "LSJZList": [{
                        "FSRQ": state.nav_day,
                        "DWJZ": state.nav_value,
                        "LJJZ": state.nav_value,
                        "JZZZL": "0.51"
                    }]
                }
            })
            .to_string();
        }
        if path.contains("getEstimateNetworthPic") {
            let now = chrono::Utc::now().with_timezone(&shanghai());
            let today = now.format("%Y-%m-%d").to_string();
            let min_time = now.format("%H:%M:%S").to_string();
            let older = mock.state.lock().unwrap().nav_day.clone();
            return serde_json::json!({
                "result": {
                    "status": { "code": 0 },
                    "data": {
                        "worth": 0.7042,
                        "worth_date": older.replace('-', ""),
                        "worth_rate": 0.0015645,
                        "networth": [{
                            "symbol": "006327",
                            "min_time": min_time,
                            "pre_date": today,
                            "pre_nav": "0.7148",
                            "nav_pct": "1.5082",
                            "pre_nav2": "0.7163",
                            "nav2_pct": "1.7162"
                        }]
                    }
                }
            })
            .to_string();
        }

        let mut fields = vec!["0".to_string(); 88];
        fields[1] = "中概互联网ETF易方达".to_string();
        fields[3] = "0.889".to_string();
        fields[4] = "0.874".to_string();
        fields[30] = chrono::Utc::now()
            .with_timezone(&shanghai())
            .format("%Y%m%d%H%M%S")
            .to_string();
        fields[32] = "1.72".to_string();
        fields[78] = "0.8849".to_string();
        fields[81] = "0.8797".to_string();
        format!("v_sh513050=\"{}\";", fields.join("~"))
    }

    async fn start_valuation_mock(
        nav_day: String,
        nav_value: String,
    ) -> (u16, Arc<Mutex<ValuationMockState>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(ValuationMockState { nav_day, nav_value }));
        let app = axum::Router::new()
            .route("/{*path}", axum::routing::get(valuation_mock))
            .with_state(ValuationMock {
                state: state.clone(),
            });
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (port, state)
    }

    fn valuation_sources(port: u16) -> Sources {
        let base = format!("http://127.0.0.1:{port}");
        let mut sources = Sources::default();
        sources.eastmoney.fund_api = base.clone();
        sources.sina.stock = base.clone();
        sources.tencent.qt = base;
        sources
    }

    #[tokio::test]
    async fn stale_nav_then_new_nav_converges_to_target_etf_estimate() {
        let now = chrono::Utc::now();
        let expected_day = previous_trading_day(now);
        let older_day =
            previous_trading_day(funddesk_core::clock::timestamp(&expected_day, "12:00").unwrap());
        let (port, mock_state) =
            start_valuation_mock(older_day.clone(), "0.7042".to_string()).await;
        let market = MarketClient::with_sources(valuation_sources(port)).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "funddesk-valuation-e2e-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let hub = Arc::new(QuoteHub::new(
            market.clone(),
            QuoteHubConfig {
                nav_force_dedupe: Duration::ZERO,
                ..QuoteHubConfig::default()
            },
        ));
        let mut state = AppState::open_with(
            directory.clone(),
            market,
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        state.save_on_refresh = false;
        state.quote_hub = Some(hub);
        let mut board = Board::default();
        board.holdings.push(Holding {
            fund: Fund {
                code: "006327".to_string(),
                name: "易方达中证海外互联网50ETF联接(QDII)A".to_string(),
                kind: "指数型-海外股票".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from_str("142552.56").unwrap()),
            cost_per_share: Some(Decimal::from_str("1.0929").unwrap()),
            groups: None,
        });
        board.snapshots.insert(
            "006327".to_string(),
            Snapshot {
                history: vec![test_nav(&older_day, "0.7042", "0.16")],
                target_etf_code: Some("513050".to_string()),
                ..Snapshot::default()
            },
        );
        *state.board.lock().unwrap() = board;

        let stale = refresh_board(&state, true).await;
        let stale_row = &stale.rows[0];
        assert_eq!(stale_row.nav, Some(0.7042));
        assert_eq!(stale_row.estimate_source.as_deref(), Some("新浪财经"));
        assert_eq!(
            stale_row.estimate_base_day.as_deref(),
            Some(older_day.as_str())
        );
        assert!((stale_row.estimate_rate.unwrap() - 1.6122).abs() < 0.0001);
        assert!((stale_row.estimate_value.unwrap() - 0.71555).abs() < 0.00001);
        assert!((stale_row.value.unwrap() - 100385.51).abs() < 0.01);
        assert!((stale_row.day_profit.unwrap() - 1617.97).abs() < 0.05);

        {
            let mut mocked = mock_state.lock().unwrap();
            mocked.nav_day = expected_day.clone();
            mocked.nav_value = "0.7078".to_string();
        }

        let fresh = refresh_board(&state, true).await;
        let fresh_row = &fresh.rows[0];
        assert_eq!(fresh_row.nav, Some(0.7078));
        assert_eq!(fresh_row.estimate_source.as_deref(), Some("目标 ETF"));
        assert_eq!(
            fresh_row.estimate_base_day.as_deref(),
            Some(expected_day.as_str())
        );
        assert!((fresh_row.estimate_rate.unwrap() - 0.5616).abs() < 0.0001);
        assert!((fresh_row.value.unwrap() - 100898.70).abs() < 0.01);
        // QDII 按最新已确认净值的实际涨跌计收益：(0.7078 - 0.7042) × 142552.56
        assert!((fresh_row.day_profit.unwrap() - 513.19).abs() < 0.02);

        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn web_account_rejects_adding_more_than_twenty_funds() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-holding-limit-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        let mut board = Board::default();
        for index in 0..MAX_HOLDINGS {
            board
                .holdings
                .push(test_holding(&format!("990{:03}", index + 1)));
        }
        *state.board.lock().unwrap() = board;

        let error = add_fund(&state, "999999", None).await.unwrap_err();
        assert!(error.contains("最多 20 只"));
        assert_eq!(state.board.lock().unwrap().holdings.len(), MAX_HOLDINGS);

        add_fund(&state, "990001", Some("macd")).await.unwrap();
        assert_eq!(state.board.lock().unwrap().holdings.len(), MAX_HOLDINGS);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[tokio::test]
    async fn web_account_rejects_import_that_exceeds_holding_limit() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-import-limit-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        let mut board = Board::default();
        for index in 0..MAX_HOLDINGS - 1 {
            board
                .holdings
                .push(test_holding(&format!("991{:03}", index + 1)));
        }
        *state.board.lock().unwrap() = board;
        *state.catalog.lock().unwrap() = Some(vec![
            Fund {
                code: "992001".to_string(),
                name: "导入基金一".to_string(),
                kind: "股票型".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            Fund {
                code: "992002".to_string(),
                name: "导入基金二".to_string(),
                kind: "股票型".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
        ]);
        let rows = vec![
            serde_json::from_value(serde_json::json!({
                "code": "992001",
                "shares": "100",
                "cost": "1.0"
            }))
            .unwrap(),
            serde_json::from_value(serde_json::json!({
                "code": "992002",
                "shares": "100",
                "cost": "1.0"
            }))
            .unwrap(),
        ];
        let error = import_holdings(&state, rows, false).await.err().unwrap();
        assert!(error.contains("最多 20 只") || error.contains("超过每账号 20 只"));
        assert_eq!(state.board.lock().unwrap().holdings.len(), MAX_HOLDINGS - 1);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn observation_write_rejects_removed_fund_and_changed_groups() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-observation-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let holding = Holding {
            fund: Fund {
                code: "990001".into(),
                name: "测试基金".into(),
                kind: "指数型".into(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: None,
            cost_per_share: None,
            groups: Some(vec![FundGroup::Macd]),
        };
        let state = AppState {
            storage: BoardStorage::new(&directory),
            market: MarketClient::new().unwrap(),
            cache: ResearchCache::new(&directory),
            board: Mutex::new(Board {
                holdings: vec![holding.clone()],
                ..Board::default()
            }),
            save_on_refresh: true,
            quote_ttl_seconds: 5.0,
            quote_hub: None,
            max_holdings: None,
            catalog: Arc::default(),
            custom_futures: Mutex::default(),
            futures_hidden: Mutex::default(),
            futures_order: Mutex::default(),
            index_quotes: Mutex::default(),
            index_refresh: tokio::sync::Mutex::default(),
            futures_cache: Mutex::default(),
            futures_fetch: tokio::sync::Mutex::default(),
            refresh: Mutex::default(),
            last_refresh_save: Mutex::default(),
        };
        let observation = FundObservation {
            updated_day: "2026-11-30".into(),
            source: "测试".into(),
            metrics: Vec::new(),
            series: None,
            macd: None,
            valuation: None,
        };
        assert!(store_observation(&state, &holding, observation.clone()));
        set_groups(&state, holding.id(), &["red".into()]).unwrap();
        assert!(!store_observation(&state, &holding, observation.clone()));
        remove_fund(&state, holding.id()).unwrap();
        assert!(!store_observation(&state, &holding, observation));
        assert!(!state
            .storage
            .open()
            .board
            .observations
            .unwrap_or_default()
            .contains_key(holding.id()));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn refresh_save_is_throttled_to_one_per_minute() {
        let start = Instant::now();
        let mut slot = None;
        assert!(refresh_save_allowed(&mut slot, start));
        assert!(!refresh_save_allowed(
            &mut slot,
            start + std::time::Duration::from_secs(59)
        ));
        assert!(refresh_save_allowed(
            &mut slot,
            start + std::time::Duration::from_secs(60)
        ));
    }

    #[test]
    fn cleanup_and_frontend_log_round_trip() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-service-cleanup-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let state = AppState {
            storage: BoardStorage::new(&directory),
            market: MarketClient::new().unwrap(),
            cache: ResearchCache::new(&directory),
            board: Mutex::new(Board::default()),
            save_on_refresh: true,
            quote_ttl_seconds: 5.0,
            quote_hub: None,
            max_holdings: None,
            catalog: Arc::default(),
            custom_futures: Mutex::default(),
            futures_hidden: Mutex::default(),
            futures_order: Mutex::default(),
            index_quotes: Mutex::default(),
            index_refresh: tokio::sync::Mutex::default(),
            futures_cache: Mutex::default(),
            futures_fetch: tokio::sync::Mutex::default(),
            refresh: Mutex::default(),
            last_refresh_save: Mutex::default(),
        };
        append_frontend_log(
            &state,
            &[funddesk_core::storage::FrontendLogEntry {
                level: "error".into(),
                source: "react.render".into(),
                message: "boom".into(),
                detail: "stack".into(),
            }],
        )
        .unwrap();
        let log = std::fs::read_to_string(directory.join("frontend.log")).unwrap();
        assert!(log.contains("boom"));
        assert_eq!(read_frontend_log(&state), log);
        let report = cleanup_useless_files(&state);
        assert_eq!(report.removed_temp_files, 0);
        assert!(std::fs::remove_dir_all(&directory).is_ok());
    }

    #[test]
    fn sorts_futures_views_by_saved_order() {
        let mut views = vec![
            quote_view("VX"),
            quote_view("CL"),
            quote_view("GC"),
            quote_view("NID"),
        ];
        apply_futures_order(
            &mut views,
            &["GC".to_string(), "VX".to_string(), "NID".to_string()],
        );
        let symbols = views
            .iter()
            .map(|view| view.instrument.as_str())
            .collect::<Vec<_>>();
        assert_eq!(symbols, ["GC", "VX", "NID", "CL"]);
    }

    #[test]
    fn keeps_natural_order_without_saved_order() {
        let mut views = vec![quote_view("VX"), quote_view("CL")];
        apply_futures_order(&mut views, &[]);
        let symbols = views
            .iter()
            .map(|view| view.instrument.as_str())
            .collect::<Vec<_>>();
        assert_eq!(symbols, ["VX", "CL"]);
    }

    #[test]
    fn normalizes_futures_symbols() {
        let order = normalize_futures_symbols(vec![
            " cl ".to_string(),
            "CL".to_string(),
            "".to_string(),
            "bad symbol".to_string(),
            "NID".to_string(),
        ]);
        assert_eq!(order, ["CL", "NID"]);
    }

    #[test]
    fn loads_hidden_futures_only_for_builtin_symbols() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-hidden-futures-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let storage = BoardStorage::new(&directory);
        save_hidden_futures(
            &storage,
            &[" cl ".to_string(), "NID".to_string(), "CL".to_string()],
        );
        assert_eq!(load_hidden_futures(&storage), ["CL"]);
        std::fs::remove_dir_all(directory).unwrap();
    }

    fn fee_profile(purchase_fee: Option<&str>, original_fee: Option<&str>) -> FundProfile {
        FundProfile {
            category: None,
            company: None,
            manager_names: None,
            size: None,
            cumulative_nav: None,
            subscription: None,
            redemption: None,
            original_fee: original_fee.map(str::to_string),
            purchase_fee: purchase_fee.map(str::to_string),
            recent: Vec::new(),
        }
    }

    #[test]
    fn fund_fee_rate_prefers_discounted_purchase_fee() {
        let profile = fee_profile(Some("0.12%"), Some("1.20%"));
        let view = fund_fee_rate_from_profile("008163", &profile);
        assert_eq!(view.code, "008163");
        assert_eq!(view.purchase_fee.as_deref(), Some("0.12%"));
        assert_eq!(view.original_fee.as_deref(), Some("1.20%"));
        assert_eq!(view.fee_rate.as_deref(), Some("0.0012"));
        assert_eq!(view.fee_source, Some(FundFeeSource::Purchase));
    }

    #[test]
    fn fund_fee_rate_falls_back_to_original_fee() {
        let profile = fee_profile(None, Some("1.20%"));
        let view = fund_fee_rate_from_profile("008163", &profile);
        assert_eq!(view.fee_rate.as_deref(), Some("0.012"));
        assert_eq!(view.fee_source, Some(FundFeeSource::Original));
    }

    #[test]
    fn fund_fee_rate_keeps_zero_fee_for_zero_fee_funds() {
        let profile = fee_profile(Some("0.00%"), Some("0.00%"));
        let view = fund_fee_rate_from_profile("007339", &profile);
        assert_eq!(view.fee_rate.as_deref(), Some("0"));
        assert_eq!(view.fee_source, Some(FundFeeSource::Purchase));
    }

    #[test]
    fn fund_fee_rate_returns_none_without_public_fee() {
        let view = fund_fee_rate_from_profile("000198", &fee_profile(None, None));
        assert_eq!(view.fee_rate, None);
        assert_eq!(view.fee_source, None);
        let invalid = fee_profile(Some("--"), Some("abc"));
        assert_eq!(
            fund_fee_rate_from_profile("000198", &invalid).fee_rate,
            None
        );
        let too_large = fee_profile(Some("100.00%"), None);
        assert_eq!(
            fund_fee_rate_from_profile("000198", &too_large).fee_rate,
            None
        );
    }

    #[test]
    fn fund_fee_rate_rounds_to_six_decimal_places() {
        let profile = fee_profile(Some("0.1234567%"), None);
        let view = fund_fee_rate_from_profile("008163", &profile);
        assert_eq!(view.fee_rate.as_deref(), Some("0.001235"));
    }

    #[tokio::test]
    async fn cloud_board_view_fills_value_from_public_nav_without_touching_board() {
        let (port, _mock_state) =
            start_valuation_mock("2026-12-18".to_string(), "0.7042".to_string()).await;
        let market = MarketClient::with_sources(valuation_sources(port)).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "funddesk-cloud-board-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let hub = Arc::new(QuoteHub::new(market.clone(), QuoteHubConfig::default()));
        let mut state = AppState::open_with(
            directory.clone(),
            market,
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        state.save_on_refresh = false;
        state.quote_hub = Some(hub);
        let mut board = Board::default();
        board.holdings.push(Holding {
            fund: Fund {
                code: "006327".to_string(),
                name: "易方达中证海外互联网50ETF联接(QDII)A".to_string(),
                kind: "指数型-海外股票".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from_str("1000").unwrap()),
            cost_per_share: Some(Decimal::from_str("1").unwrap()),
            groups: None,
        });
        assert!(board.snapshots.is_empty());

        let view = cloud_board_view(&state, &board).await;

        assert!(board.snapshots.is_empty(), "原始云端看板不应被写入快照");
        assert!(state.board.lock().unwrap().snapshots.is_empty());
        assert_eq!(view.rows.len(), 1);
        assert_eq!(view.rows[0].nav, Some(0.7042));
        assert_eq!(view.rows[0].nav_day.as_deref(), Some("2026-12-18"));
        let value = view.rows[0].value.expect("持有金额应由最新净值算出");
        assert!((value - 704.2).abs() < 0.001, "value = {value}");
        let summary_value = view.summary.value.expect("汇总持有金额应存在");
        assert!((summary_value - 704.2).abs() < 0.001);
        let total_cost = view.summary.total_cost.expect("总成本应存在");
        assert!((total_cost - 1000.0).abs() < 0.001);
        assert!(view.data_dir.is_empty());
    }

    #[tokio::test]
    #[ignore = "hits public fund NAV endpoints"]
    async fn cloud_board_view_live_fills_value() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-cloud-board-live-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let sources = Sources::from_json(include_str!(
            "../../../src-tauri/resources/data-sources.json"
        ))
        .unwrap();
        let market = MarketClient::with_sources(sources).unwrap();
        let state = AppState::open_with(
            directory.clone(),
            market,
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        let mut board = Board::default();
        board.holdings.push(Holding {
            fund: Fund {
                code: "008163".to_string(),
                name: "测试基金".to_string(),
                kind: "混合型".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from_str("100").unwrap()),
            cost_per_share: Some(Decimal::from_str("1").unwrap()),
            groups: None,
        });
        let view = cloud_board_view(&state, &board).await;
        let row = &view.rows[0];
        assert!(row.nav.is_some(), "应拉取到公开最新净值");
        assert!(row.value.is_some_and(|value| value > 0.0), "应算出持有金额");
        assert!(view.summary.value.is_some_and(|value| value > 0.0));
        assert!(board.snapshots.is_empty());
    }

    #[test]
    fn set_holding_cleans_binary_float_noise() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-set-holding-decimal-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        let mut board = Board::default();
        board.holdings.push(test_holding("008701"));
        *state.board.lock().unwrap() = board;

        let view = set_holding(&state, "008701", Some(8111.36), Some(1.8579)).unwrap();
        assert_eq!(view.rows[0].shares, Some(8111.36));
        assert_eq!(view.rows[0].cost, Some(1.8579));

        let stored: Board =
            serde_json::from_slice(&std::fs::read(directory.join("board.json")).unwrap()).unwrap();
        assert_eq!(stored.holdings[0].shares.unwrap().to_string(), "8111.36");
        assert_eq!(
            stored.holdings[0].cost_per_share.unwrap().to_string(),
            "1.8579"
        );

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn opening_board_cleans_legacy_holding_decimal_noise() {
        let directory = std::env::temp_dir().join(format!(
            "funddesk-open-holding-decimal-{}-{}",
            std::process::id(),
            funddesk_core::cache::now_seconds().to_bits()
        ));
        let mut legacy = test_holding("008701");
        legacy.shares = Some(Decimal::from_f64_retain(8111.36).unwrap());
        legacy.cost_per_share = Some(Decimal::from_f64_retain(1.8579).unwrap());
        let mut board = Board::default();
        board.holdings.push(legacy);
        BoardStorage::new(&directory).save(&board).unwrap();

        let state = AppState::open_with(
            directory.clone(),
            MarketClient::new().unwrap(),
            ResearchCache::new(&directory),
            Arc::new(Mutex::new(None)),
        );
        {
            let cleaned = state.board.lock().unwrap();
            assert_eq!(cleaned.holdings[0].shares.unwrap().to_string(), "8111.36");
            assert_eq!(
                cleaned.holdings[0].cost_per_share.unwrap().to_string(),
                "1.8579"
            );
        }
        let view = build_view(
            &state.board.lock().unwrap(),
            &state.storage,
            chrono::Utc::now(),
        );
        assert_eq!(view.rows[0].shares, Some(8111.36));
        assert_eq!(view.rows[0].cost, Some(1.8579));

        let stored: Board =
            serde_json::from_slice(&std::fs::read(directory.join("board.json")).unwrap()).unwrap();
        assert_eq!(stored.holdings[0].shares.unwrap().to_string(), "8111.36");
        assert_eq!(
            stored.holdings[0].cost_per_share.unwrap().to_string(),
            "1.8579"
        );

        let _ = std::fs::remove_dir_all(directory);
    }
}
