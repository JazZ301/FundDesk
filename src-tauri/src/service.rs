use funddesk_core::board_ops::{FundDetailTab, FundTableColumn, HoldingPlacement};
use funddesk_core::cache::ResearchCache;
use funddesk_core::clock::{
    can_poll_estimates, day, estimate_market_closure, is_a_share_after_close, is_a_share_trading,
};
use funddesk_core::import::{HoldingsImport, HoldingsImportReport, HoldingsImportRow};
use funddesk_core::market::{
    filter_index_history, CustomFuturesQuote, FuturesCandle, FuturesFiveSessions,
    FuturesInstrument, FuturesIntraday, FuturesQuote, FuturesSessionPrices, FuturesSuggestion,
    IndexHistoryInterval, IndexQuote, IndexTrendData, MarketBreadth, MarketFlowSeries, MarketIndex,
    SectorCategory, SectorFlow, SectorPeriod, StockQuote,
};
use funddesk_core::metrics::{DayProfitExclusion, EstimateHealth, FundMetrics, Portfolio};
use funddesk_core::model::{
    Board, Estimate, Fund, FundGroup, FundObservation, Holding, MenuBarItem, Nav, ObservationPoint,
    Snapshot,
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
use funddesk_core::t_assistant::{self, AveragingRow, TPlan, TTrade, TView};
use funddesk_core::{BoardStorage, MarketClient};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub struct AppState {
    pub storage: BoardStorage,
    pub market: MarketClient,
    pub cache: ResearchCache,
    pub board: Mutex<Board>,
    pub catalog: Mutex<Option<Vec<Fund>>>,
    pub custom_futures: Mutex<Vec<CustomFutures>>,
    pub futures_order: Mutex<Vec<String>>,
    pub index_quotes: Mutex<IndexRefreshView>,
    pub index_refresh: tokio::sync::Mutex<()>,
    refresh: Mutex<BoardRefresh>,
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
    pub fn new() -> Self {
        let storage = BoardStorage::from_env();
        let board = storage.open().board;
        let custom_futures = load_custom_futures(&storage);
        let futures_order = load_futures_order(&storage);
        let cache = ResearchCache::new(storage.directory());
        let sources = Sources::from_json(include_str!("../resources/data-sources.json"))
            .expect("内置数据源配置无效");
        assert!(sources.is_configured(), "内置数据源配置缺少必要地址");
        Self {
            storage,
            market: MarketClient::with_sources(sources).expect("创建行情客户端"),
            cache,
            board: Mutex::new(board),
            catalog: Mutex::new(None),
            custom_futures: Mutex::new(custom_futures),
            futures_order: Mutex::new(futures_order),
            index_quotes: Mutex::default(),
            index_refresh: tokio::sync::Mutex::default(),
            refresh: Mutex::default(),
        }
    }
}

const RED_INDEX_CACHE_TTL: Duration = Duration::from_secs(6 * 60 * 60);

fn red_index_cache_path(state: &AppState) -> std::path::PathBuf {
    state.storage.directory().join("research-v1/red-index.json")
}

fn read_red_index_cache(state: &AppState) -> Option<(RedIndexBoard, Duration)> {
    let path = red_index_cache_path(state);
    let age = std::fs::metadata(&path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .unwrap_or(Duration::MAX);
    let data = std::fs::read(path).ok()?;
    let board = serde_json::from_slice(&data).ok()?;
    Some((board, age))
}

fn write_red_index_cache(state: &AppState, board: &RedIndexBoard) {
    let path = red_index_cache_path(state);
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(data) = serde_json::to_vec_pretty(board) else {
        return;
    };
    let temp = path.with_extension("json.tmp");
    if std::fs::write(&temp, data).is_ok() {
        let _ = std::fs::rename(temp, path);
    }
}

fn red_index_cache_has_rsi(board: &RedIndexBoard) -> bool {
    board
        .indices
        .iter()
        .any(|index| index.rsi.is_some() && !index.rsi_history.is_empty())
}

pub async fn red_index_valuation(state: &AppState, force: bool) -> Result<RedIndexBoard, String> {
    let cached = read_red_index_cache(state);
    if !force {
        if let Some((board, _age)) = cached
            .as_ref()
            .filter(|(_, age)| *age < RED_INDEX_CACHE_TTL)
            .filter(|(board, _)| red_index_cache_has_rsi(board))
        {
            return Ok(board.clone());
        }
    }
    match state.market.red_index_board().await {
        Ok(mut board) => {
            if let Some((cached_board, _)) = cached.as_ref() {
                for index in &cached_board.indices {
                    if !board.indices.iter().any(|item| item.code == index.code) {
                        board.indices.push(index.clone());
                        board
                            .warnings
                            .push(format!("{}本次刷新失败，显示上次数据", index.name));
                    }
                }
            }
            write_red_index_cache(state, &board);
            Ok(board)
        }
        Err(error) => {
            if let Some((mut board, _)) = cached {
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
    /// 近一年年化收益（持有 vs 现金对比用）。
    pub drift_cagr: Option<f64>,
    /// 年化收益相对现金基准的超额。
    pub drift_excess: Option<f64>,
    /// 参与计算的交易日数。
    pub drift_days: Option<usize>,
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

fn sw_date_text(value: Option<SwiftDate>) -> Option<String> {
    let instant = value?.to_utc()?;
    Some(
        instant
            .with_timezone(&funddesk_core::clock::shanghai())
            .format("%H:%M:%S")
            .to_string(),
    )
}

/// 持有 vs 现金：按可用净值历史计算标的年化及相对现金基准的超额。
fn drift_assess_holding(
    board: &Board,
    holding: &Holding,
) -> (Option<f64>, Option<f64>, Option<usize>) {
    let Some(snapshot) = board.snapshots.get(holding.id()) else {
        return (None, None, None);
    };
    let values: Vec<f64> = snapshot
        .history
        .iter()
        .filter_map(|nav| nav.value.to_f64())
        .collect();
    match t_assistant::drift_vs_cash(&values) {
        Some(drift) => (Some(drift.cagr), Some(drift.excess), Some(drift.days)),
        None => (None, None, None),
    }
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
            let snapshot = board
                .snapshots
                .get(holding.id())
                .cloned()
                .unwrap_or_default();
            let metrics = FundMetrics::new(holding, &snapshot, now);
            let nav = snapshot.nav();
            let effective = snapshot.effective_estimate(now);
            let estimate = snapshot.estimate.as_ref();
            let observation = board
                .observations
                .as_ref()
                .and_then(|observations| observations.get(holding.id()));
            let today = day(now);
            let (drift_cagr, drift_excess, drift_days) = drift_assess_holding(board, holding);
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
                shares: to_f64(holding.shares),
                cost: to_f64(holding.cost_per_share),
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
                drift_cagr,
                drift_excess,
                drift_days,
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

pub fn bootstrap(state: &AppState) -> BootstrapView {
    let board = state.board.lock().unwrap().clone();
    BootstrapView {
        board: build_view(&board, &state.storage, chrono::Utc::now()),
        platform: std::env::consts::OS.to_string(),
        tray_mode: if cfg!(target_os = "macos") {
            "menu-bar-title".to_string()
        } else {
            "tray-tooltip".to_string()
        },
    }
}

pub async fn refresh_board(state: &AppState, manual: bool) -> BoardView {
    let board = state.board.lock().unwrap().clone();
    let now = chrono::Utc::now();
    let semaphore = Arc::new(Semaphore::new(4));
    let mut tasks = JoinSet::new();
    for holding in board.holdings.clone() {
        let market = state.market.clone();
        let snapshot = board
            .snapshots
            .get(holding.id())
            .cloned()
            .unwrap_or_default();
        let nav_due = snapshot
            .nav_checked_at
            .and_then(|value| value.to_utc())
            .is_none_or(|checked| now - checked > chrono::Duration::minutes(20));
        let want_estimate = manual || can_poll_estimates(now);
        let semaphore = semaphore.clone();
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await.ok();
            let navs = if nav_due {
                market.nav_history(&holding.fund, 20).await.ok()
            } else {
                None
            };
            let sina = if want_estimate {
                market.sina_snapshot(&holding.fund).await.ok()
            } else {
                None
            };
            (holding.id().to_string(), nav_due, navs, sina)
        });
    }
    let mut updates = Vec::new();
    while let Some(result) = tasks.join_next().await {
        if let Ok(update) = result {
            updates.push(update);
        }
    }
    {
        let mut board = state.board.lock().unwrap();
        let mut changed = false;
        for (code, nav_due, navs, sina) in updates {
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
                    snapshot.merge_estimate(&estimate);
                    snapshot.estimate_available = Some(true);
                }
                snapshot.estimate_checked_at = Some(SwiftDate::now());
                changed = true;
            }
        }
        if changed {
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
    let remote = state.market.search(keyword).await.unwrap_or_default();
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
    holding.shares = shares.and_then(Decimal::from_f64_retain);
    holding.cost_per_share = cost
        .filter(|value| *value > 0.0)
        .and_then(Decimal::from_f64_retain);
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
    selected.sort_by_key(|item| {
        MenuBarItem::ALL
            .iter()
            .position(|candidate| candidate == item)
            .unwrap_or(usize::MAX)
    });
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
) -> Result<crate::temperature_card::TemperatureCard, String> {
    use crate::temperature_card::{self, TemperatureCard};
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

    let (reading, message) = match temperature_card::reading(&history.navs, &today) {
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
    let snapshot = board.snapshots.get(code).cloned().unwrap_or_default();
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
    let (estimate_series, estimate_failed) = estimate_series.unwrap_or((Vec::new(), true));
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
    match fetch.await {
        Ok(value) => {
            let _ = cache.write(key, &value);
            Ok((value, false))
        }
        Err(error) => stored.map(|cached| (cached.payload, true)).ok_or(error),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketCenterView {
    pub breadth: Option<MarketBreadth>,
    pub flows: Option<MarketFlowSeries>,
    pub sectors: Option<Vec<SectorFlow>>,
    pub errors: Vec<String>,
}

pub async fn market_center(state: &AppState, category: &str, period: &str) -> MarketCenterView {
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
    state
        .market
        .index_trend(index)
        .await
        .map_err(|error| error.to_string())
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

#[derive(Clone, Debug, Serialize)]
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

pub async fn futures_quotes(state: &AppState) -> Result<Vec<FuturesQuoteView>, String> {
    let custom_items = state.custom_futures.lock().unwrap().clone();
    let order = state.futures_order.lock().unwrap().clone();
    let builtin = state.market.futures_quotes().await;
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
    let mut views = builtin
        .as_ref()
        .map(|quotes| {
            quotes
                .iter()
                .cloned()
                .map(builtin_futures_view)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for item in custom_items {
        if let Some(quote) = custom
            .iter()
            .find(|quote| quote.symbol == item.symbol)
            .cloned()
        {
            views.push(custom_futures_view(quote, &item.title));
        }
    }
    if views.is_empty() {
        return Err(builtin
            .err()
            .map(|error| error.to_string())
            .unwrap_or_else(|| "暂无期货报价".to_string()));
    }
    apply_futures_order(&mut views, &order);
    Ok(views)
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
    state
        .market
        .search_futures(keyword)
        .await
        .map_err(|error| error.to_string())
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
    if FuturesInstrument::ALL
        .iter()
        .any(|instrument| instrument.raw() == symbol)
    {
        return Err("该品种已在默认列表中".to_string());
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
    futures_quotes(state).await
}

pub async fn remove_futures(
    state: &AppState,
    symbol: &str,
) -> Result<Vec<FuturesQuoteView>, String> {
    if FuturesInstrument::ALL
        .iter()
        .any(|instrument| instrument.raw() == symbol)
    {
        return Err("默认品种不能移除".to_string());
    }
    {
        let mut items = state.custom_futures.lock().unwrap();
        let before = items.len();
        items.retain(|item| item.symbol != symbol);
        if items.len() == before {
            return Err("未找到该自选期货".to_string());
        }
        save_custom_futures(&state.storage, &items);
    }
    {
        let mut order = state.futures_order.lock().unwrap();
        let before = order.len();
        order.retain(|item| item != symbol);
        if order.len() != before {
            save_futures_order(&state.storage, &order);
        }
    }
    futures_quotes(state).await
}

#[derive(Serialize)]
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

fn t_pair_is_closed(pair_id: &str, trades: &[TTrade]) -> bool {
    trades
        .iter()
        .any(|trade| trade.pair_id == pair_id && trade.leg_role == "close")
}

fn t_next_pair_id(trades: &[TTrade]) -> String {
    let count = trades
        .iter()
        .filter(|trade| !trade.pair_id.is_empty())
        .map(|trade| trade.pair_id.as_str())
        .collect::<HashSet<_>>()
        .len();
    format!("T-{:02}", count + 1)
}

pub fn t_view(state: &AppState, code: &str) -> Result<TView, String> {
    let board = state.board.lock().unwrap();
    let holding = board
        .holdings
        .iter()
        .find(|holding| holding.id() == code)
        .ok_or_else(|| "未找到基金".to_string())?;
    let shares = holding
        .shares
        .and_then(|value| value.to_f64())
        .unwrap_or(0.0);
    let cost = holding
        .cost_per_share
        .and_then(|value| value.to_f64())
        .unwrap_or(0.0);
    let plan = board.t_plans.as_ref().and_then(|plans| plans.get(code));
    let trades = board
        .t_trades
        .as_ref()
        .map(|all| {
            all.iter()
                .filter(|trade| trade.fund_code == code)
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let history = board
        .snapshots
        .get(code)
        .map(|snapshot| {
            snapshot
                .history
                .iter()
                .filter_map(|nav| nav.value.to_f64().map(|value| (nav.day.clone(), value)))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(t_assistant::build_view(
        code,
        plan,
        shares,
        cost,
        &trades,
        &history,
        &funddesk_core::clock::today(),
    ))
}

pub fn t_averaging(state: &AppState, code: &str, amount: f64) -> Result<AveragingRow, String> {
    if !amount.is_finite() || amount < 0.0 {
        return Err("加仓金额必须为非负数".to_string());
    }
    let board = state.board.lock().unwrap();
    let holding = board
        .holdings
        .iter()
        .find(|holding| holding.id() == code)
        .ok_or_else(|| "未找到基金".to_string())?;
    let trades: Vec<TTrade> = board
        .t_trades
        .as_ref()
        .map(|all| {
            all.iter()
                .filter(|trade| trade.fund_code == code)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let mut plan = board
        .t_plans
        .as_ref()
        .and_then(|plans| plans.get(code))
        .cloned()
        .unwrap_or_default();
    if plan.base_shares <= Decimal::ZERO {
        plan.base_shares = holding.shares.unwrap_or_default();
    }
    if plan.base_cost <= Decimal::ZERO {
        plan.base_cost = holding.cost_per_share.unwrap_or_default();
    }
    let (avg_cost, total_shares) = t_assistant::diluted_cost(&plan, &trades);
    let nav = board
        .snapshots
        .get(code)
        .and_then(|snapshot| snapshot.history.last())
        .and_then(|nav| nav.value.to_f64())
        .unwrap_or(0.0);
    if total_shares <= 0.0 || avg_cost <= 0.0 || nav <= 0.0 {
        return Err("份额、成本或净值缺失，无法测算".to_string());
    }
    Ok(t_assistant::averaging_row(
        total_shares,
        avg_cost,
        nav,
        amount,
    ))
}

pub fn t_save_plan(state: &AppState, code: &str, mut plan: TPlan) -> Result<TView, String> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("基金代码无效".to_string());
    }
    if plan.base_shares <= Decimal::ZERO || plan.base_cost <= Decimal::ZERO {
        return Err("份额与成本必须大于 0".to_string());
    }
    if plan.cash_initial < Decimal::ZERO {
        return Err("额度不能为负数".to_string());
    }
    if !(2..=8).contains(&plan.grid_count) {
        return Err("网格档数需在 2 到 8 之间".to_string());
    }
    if !(0.0..=1.0).contains(&plan.unit_ratio)
        || !(0.0..=1.0).contains(&plan.max_position_ratio)
        || !(0.0..=1.0).contains(&plan.free_sellable_ratio)
    {
        return Err("比例参数需在 0 到 1 之间".to_string());
    }
    if !(0.0..=0.2).contains(&plan.min_spread) {
        return Err("最小价差需在 0 到 20% 之间".to_string());
    }
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    if !board.holdings.iter().any(|holding| holding.id() == code) {
        return Err("未找到基金持仓".to_string());
    }
    let nav = board
        .snapshots
        .get(code)
        .and_then(|snapshot| snapshot.history.last())
        .and_then(|nav| nav.value.to_f64())
        .unwrap_or(0.0);
    if plan.base_nav <= Decimal::ZERO && nav > 0.0 {
        plan.base_nav = Decimal::from_f64_retain(nav).unwrap_or(Decimal::ZERO);
    }
    plan.fund_code = code.to_string();
    plan.updated_at = now_text();
    board
        .t_plans
        .get_or_insert_with(HashMap::new)
        .insert(code.to_string(), plan);
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    t_view(state, code)
}

pub fn t_add_trade(state: &AppState, mut trade: TTrade) -> Result<TView, String> {
    if trade.fund_code.len() != 6 {
        return Err("基金代码无效".to_string());
    }
    if !matches!(trade.direction.as_str(), "buy" | "sell") {
        return Err("方向只能是买入或卖出".to_string());
    }
    if !matches!(trade.intent.as_str(), "t_leg" | "add_on") {
        return Err("用途只能是做T腿或加仓".to_string());
    }
    if trade.shares <= Decimal::ZERO || trade.amount <= Decimal::ZERO {
        return Err("份额与金额必须大于 0".to_string());
    }
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    if !board
        .holdings
        .iter()
        .any(|holding| holding.id() == trade.fund_code)
    {
        return Err("未找到基金持仓".to_string());
    }
    let today = funddesk_core::clock::today();
    if trade.trade_date.is_empty() {
        trade.trade_date = today.clone();
    }
    if trade.nav_date.is_empty() {
        trade.nav_date = trade.trade_date.clone();
    }
    if trade.status.is_empty() {
        trade.status = "confirmed".to_string();
    }
    if trade.created_at.is_empty() {
        trade.created_at = now_text();
    }
    if trade.id.is_empty() {
        trade.id = format!("t-{}", chrono::Utc::now().timestamp_millis());
    }
    let existing = board.t_trades.clone().unwrap_or_default();
    if trade.intent == "t_leg" && trade.pair_id.is_empty() {
        let opposite = if trade.direction == "buy" {
            "sell"
        } else {
            "buy"
        };
        let open = existing
            .iter()
            .filter(|item| {
                item.fund_code == trade.fund_code
                    && item.intent == "t_leg"
                    && item.direction == opposite
                    && item.leg_role == "open"
                    && item.status != "cancelled"
                    && !t_pair_is_closed(&item.pair_id, &existing)
            })
            .min_by_key(|item| item.created_at.clone());
        if let Some(item) = open {
            trade.pair_id = item.pair_id.clone();
            trade.leg_role = "close".to_string();
        } else {
            trade.pair_id = t_next_pair_id(&existing);
            trade.leg_role = "open".to_string();
        }
    }
    if trade.leg_role.is_empty() {
        trade.leg_role = "open".to_string();
    }
    board.t_trades.get_or_insert_with(Vec::new).push(trade);
    persist_board(&state.storage, &mut current, &board)?;
    let code = board
        .t_trades
        .as_ref()
        .and_then(|all| all.last())
        .map(|item| item.fund_code.clone())
        .unwrap_or_default();
    drop(current);
    t_view(state, &code)
}

pub fn t_delete_trade(state: &AppState, id: &str) -> Result<TView, String> {
    let mut current = state.board.lock().unwrap();
    let mut board = current.clone();
    let code = board
        .t_trades
        .as_ref()
        .and_then(|trades| trades.iter().find(|trade| trade.id == id))
        .map(|trade| trade.fund_code.clone())
        .ok_or_else(|| "未找到记录".to_string())?;
    if let Some(trades) = board.t_trades.as_mut() {
        trades.retain(|trade| trade.id != id);
    }
    persist_board(&state.storage, &mut current, &board)?;
    drop(current);
    t_view(state, &code)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            change: Decimal::ZERO,
            rate: Decimal::ZERO,
            timestamp: "2026-12-01 11:06:00".to_string(),
            turnover: None,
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
            catalog: Mutex::default(),
            custom_futures: Mutex::default(),
            futures_order: Mutex::default(),
            index_quotes: Mutex::default(),
            index_refresh: tokio::sync::Mutex::default(),
            refresh: Mutex::default(),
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
}
