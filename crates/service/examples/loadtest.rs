//! 行情刷新压测：本地 mock 上游 + 多用户共享缓存。
//!
//! 运行示例：
//! cargo run --release -p funddesk-service --example loadtest -- \
//!   --users 100,200,400 --funds-per-user 10 --pool 200
//!
//! 这不是替代真实第三方接口的容量证明，而是验证：
//! 1. 同一轮刷新中，上游请求数是否按“唯一基金数”而不是“用户数”增长；
//! 2. 第二轮在 TTL 内是否全部命中共享缓存；
//! 3. 用户数增加时，服务端任务调度和延迟在哪里开始变差。

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use funddesk_core::cache::ResearchCache;
use funddesk_core::model::{Board, Fund, Holding};
use funddesk_core::provider::MarketClient;
use funddesk_core::sources::Sources;
use funddesk_service::{refresh_board, AppState, QuoteHub, QuoteHubConfig};
use rust_decimal::Decimal;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Clone)]
struct Mock {
    latency: Duration,
    limit: Arc<Semaphore>,
    fail_code: Option<String>,
    nav_calls: Arc<AtomicUsize>,
    snapshot_calls: Arc<AtomicUsize>,
    nav_by_code: Arc<Mutex<HashMap<String, usize>>>,
    snapshot_by_code: Arc<Mutex<HashMap<String, usize>>>,
    inflight: Arc<AtomicUsize>,
    max_inflight: Arc<AtomicUsize>,
}

impl Mock {
    fn new(latency: Duration, concurrency: usize, fail_code: Option<String>) -> Self {
        Self {
            latency,
            limit: Arc::new(Semaphore::new(concurrency.max(1))),
            fail_code,
            nav_calls: Arc::default(),
            snapshot_calls: Arc::default(),
            nav_by_code: Arc::default(),
            snapshot_by_code: Arc::default(),
            inflight: Arc::default(),
            max_inflight: Arc::default(),
        }
    }

    fn reset(&self) {
        self.nav_calls.store(0, Ordering::SeqCst);
        self.snapshot_calls.store(0, Ordering::SeqCst);
        self.nav_by_code.lock().unwrap().clear();
        self.snapshot_by_code.lock().unwrap().clear();
        self.max_inflight.store(0, Ordering::SeqCst);
    }

    fn record_nav(&self, code: &str) {
        self.nav_calls.fetch_add(1, Ordering::SeqCst);
        *self
            .nav_by_code
            .lock()
            .unwrap()
            .entry(code.to_string())
            .or_default() += 1;
    }

    fn record_snapshot(&self, code: &str) {
        self.snapshot_calls.fetch_add(1, Ordering::SeqCst);
        *self
            .snapshot_by_code
            .lock()
            .unwrap()
            .entry(code.to_string())
            .or_default() += 1;
    }

    fn should_fail(&self, code: &str) -> bool {
        self.fail_code.as_deref() == Some(code)
    }

    async fn wait(&self) {
        let _permit = self.limit.clone().acquire_owned().await.unwrap();
        let current = self.inflight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_inflight.fetch_max(current, Ordering::SeqCst);
        tokio::time::sleep(self.latency).await;
        self.inflight.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn nav_handler(
    State(mock): State<Mock>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let code = query.get("fundCode").cloned().unwrap_or_default();
    mock.record_nav(&code);
    if mock.should_fail(&code) {
        return (StatusCode::BAD_GATEWAY, "mock nav failure").into_response();
    }
    mock.wait().await;
    Json(json!({
        "Data": {
            "FundType": "001",
            "LSJZList": [
                {
                    "FSRQ": "2026-12-12",
                    "DWJZ": "1.234",
                    "JZZZL": "0.5",
                    "LJJZ": "2.345"
                }
            ]
        }
    }))
    .into_response()
}

async fn snapshot_handler(
    State(mock): State<Mock>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let code = query.get("symbol").cloned().unwrap_or_default();
    mock.record_snapshot(&code);
    if mock.should_fail(&code) {
        return (StatusCode::BAD_GATEWAY, "mock snapshot failure").into_response();
    }
    mock.wait().await;
    Json(json!({
        "result": {
            "status": { "code": 0 },
            "data": {
                "worth_date": "2026-12-12",
                "worth": 1.234,
                "worth_rate": 0.5,
                "networth": [
                    {
                        "symbol": code,
                        "pre_date": "2026-12-12",
                        "min_time": "14:30",
                        "pre_nav": 1.24,
                        "nav_pct": 0.8
                    }
                ]
            }
        }
    }))
    .into_response()
}

async fn start_mock(mock: Mock) -> u16 {
    let app = Router::new()
        .route("/f10/lsjz", get(nav_handler))
        .route(
            "/fundInfo/api/openapi.php/FdFundService.getEstimateNetworthPic",
            get(snapshot_handler),
        )
        .with_state(mock);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    port
}

fn mock_sources(port: u16) -> Sources {
    let base = format!("http://127.0.0.1:{port}");
    let mut sources = Sources::default();
    sources.eastmoney.fund_api = base.clone();
    sources.sina.stock = base;
    sources
}

fn build_board(user: usize, funds_per_user: usize, pool: usize, fail_code: Option<&str>) -> Board {
    let pool = pool.max(funds_per_user.max(1));
    let start = user.saturating_mul(17) % pool;
    let mut holdings = Vec::with_capacity(funds_per_user);
    for slot in 0..funds_per_user {
        let index = (start + slot) % pool;
        let code = if slot == 0 {
            fail_code
                .map(str::to_string)
                .unwrap_or_else(|| format!("{:06}", index + 1))
        } else {
            format!("{:06}", index + 1)
        };
        holdings.push(Holding {
            fund: Fund {
                code,
                name: format!("压测基金{:04}", index + 1),
                kind: "股票型".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from(1000)),
            cost_per_share: Some(Decimal::new(100, 2)),
            groups: None,
        });
    }
    Board {
        holdings,
        ..Board::default()
    }
}

#[derive(Default)]
struct Counts {
    nav: usize,
    snapshot: usize,
    max_inflight: usize,
    nav_by_code: HashMap<String, usize>,
    snapshot_by_code: HashMap<String, usize>,
}

impl Mock {
    fn counts(&self) -> Counts {
        Counts {
            nav: self.nav_calls.load(Ordering::SeqCst),
            snapshot: self.snapshot_calls.load(Ordering::SeqCst),
            max_inflight: self.max_inflight.load(Ordering::SeqCst),
            nav_by_code: self.nav_by_code.lock().unwrap().clone(),
            snapshot_by_code: self.snapshot_by_code.lock().unwrap().clone(),
        }
    }
}

fn percentile(values: &[Duration], p: f64) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    let index = ((sorted.len() as f64 * p).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[index]
}

fn millis(value: Duration) -> f64 {
    value.as_secs_f64() * 1000.0
}

struct CaseResult {
    unique_funds: usize,
    rounds: Vec<RoundResult>,
}

struct RoundResult {
    wall: Duration,
    p50: Duration,
    p95: Duration,
    max: Duration,
    errors: usize,
    nav_failed_funds: usize,
    estimate_missing_funds: usize,
    counts: Counts,
    attempts: usize,
}

async fn run_case(
    mock: &Mock,
    port: u16,
    users: usize,
    funds_per_user: usize,
    pool: usize,
    quote_ttl: f64,
    rounds: usize,
    round_gap_ms: u64,
    use_hub: bool,
    prewarm: bool,
    fail_code: Option<&str>,
) -> CaseResult {
    let root = std::env::temp_dir().join(format!(
        "funddesk-loadtest-{}-{}-{}",
        std::process::id(),
        users,
        funddesk_core::cache::now_seconds().to_bits()
    ));
    let cache_dir = root.join("cache");
    std::fs::create_dir_all(&cache_dir).unwrap();
    let market = MarketClient::with_sources(mock_sources(port)).unwrap();
    let cache = ResearchCache::new(&cache_dir);
    let hub = Arc::new(QuoteHub::new(
        market.clone(),
        QuoteHubConfig {
            snapshot_ttl: Duration::from_secs_f64(quote_ttl),
            nav_ttl: Duration::from_secs(4 * 60 * 60),
            nav_force_dedupe: Duration::from_secs(10),
            etf_ttl: Duration::from_secs(25),
            futures_ttl: Duration::from_secs(10),
            failure_cooldown: Duration::from_secs(30),
            concurrency: 16,
        },
    ));
    let catalog = Arc::new(Mutex::new(None));
    let mut states = Vec::with_capacity(users);
    let mut unique_funds = std::collections::HashSet::new();
    let mut unique_fund_list = Vec::new();

    for user in 0..users {
        let directory = root.join("users").join(format!("u{user}"));
        std::fs::create_dir_all(&directory).unwrap();
        let mut state =
            AppState::open_with(directory, market.clone(), cache.clone(), catalog.clone());
        state.save_on_refresh = false;
        state.quote_ttl_seconds = quote_ttl;
        if use_hub {
            state.quote_hub = Some(hub.clone());
        }
        let board = build_board(user, funds_per_user, pool, fail_code);
        for holding in &board.holdings {
            if unique_funds.insert(holding.fund.code.clone()) {
                unique_fund_list.push(holding.fund.clone());
            }
        }
        *state.board.lock().unwrap() = board;
        states.push(Arc::new(state));
    }

    if use_hub && prewarm {
        mock.reset();
        let started = Instant::now();
        hub.refresh(unique_fund_list).await;
        let counts = mock.counts();
        println!(
            "prewarm: wall={:.0}ms upstream nav={} snapshot={} total={} max_inflight={}",
            millis(started.elapsed()),
            counts.nav,
            counts.snapshot,
            counts.nav + counts.snapshot,
            counts.max_inflight
        );
    }

    let mut results = Vec::with_capacity(rounds);
    for round in 0..rounds {
        if round > 0 {
            // 模拟一批“新用户”：每个用户的本地快照为空，但共享缓存仍在。
            for state in &states {
                state.board.lock().unwrap().snapshots.clear();
            }
            if round_gap_ms > 0 {
                tokio::time::sleep(Duration::from_millis(round_gap_ms)).await;
            }
        }
        mock.reset();
        let started = Instant::now();
        let mut tasks = JoinSet::new();
        for state in &states {
            let state = state.clone();
            tasks.spawn(async move {
                let user_started = Instant::now();
                let result = refresh_board(&state, true).await;
                (user_started.elapsed(), result.rows.len())
            });
        }
        let mut durations = Vec::with_capacity(users);
        let mut errors = 0;
        let mut rows = 0;
        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok((elapsed, count)) => {
                    durations.push(elapsed);
                    rows += count;
                }
                Err(_) => errors += 1,
            }
        }
        let wall = started.elapsed();
        if rows != users * funds_per_user {
            errors += 1;
        }
        let mut nav_failed = std::collections::HashSet::new();
        let mut estimate_missing = std::collections::HashSet::new();
        for state in &states {
            let board = state.board.lock().unwrap();
            for (code, snapshot) in &board.snapshots {
                if snapshot.nav_history_failed == Some(true) {
                    nav_failed.insert(code.clone());
                }
                if snapshot.estimate_checked_at.is_none() {
                    estimate_missing.insert(code.clone());
                }
            }
        }
        results.push(RoundResult {
            wall,
            p50: percentile(&durations, 0.50),
            p95: percentile(&durations, 0.95),
            max: durations.iter().copied().max().unwrap_or_default(),
            errors,
            nav_failed_funds: nav_failed.len(),
            estimate_missing_funds: estimate_missing.len(),
            counts: mock.counts(),
            attempts: users * funds_per_user,
        });
    }
    let _ = std::fs::remove_dir_all(&root);
    CaseResult {
        unique_funds: unique_funds.len(),
        rounds: results,
    }
}

struct Options {
    users: Vec<usize>,
    funds_per_user: usize,
    pool: usize,
    latency_ms: u64,
    upstream_concurrency: usize,
    quote_ttl: f64,
    rounds: usize,
    round_gap_ms: u64,
    use_hub: bool,
    prewarm: bool,
    fail_code: Option<String>,
}

fn parse_options() -> Options {
    let mut options = Options {
        users: vec![100],
        funds_per_user: 10,
        pool: 200,
        latency_ms: 50,
        upstream_concurrency: 32,
        quote_ttl: 25.0,
        rounds: 2,
        round_gap_ms: 0,
        use_hub: true,
        prewarm: false,
        fail_code: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--users" => {
                options.users = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|value| value.trim().parse().ok())
                    .collect();
            }
            "--funds-per-user" => {
                options.funds_per_user = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.funds_per_user);
            }
            "--pool" => {
                options.pool = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.pool);
            }
            "--latency-ms" => {
                options.latency_ms = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.latency_ms);
            }
            "--upstream-concurrency" => {
                options.upstream_concurrency = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.upstream_concurrency);
            }
            "--quote-ttl" => {
                options.quote_ttl = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.quote_ttl);
            }
            "--rounds" => {
                options.rounds = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.rounds);
            }
            "--round-gap-ms" => {
                options.round_gap_ms = args
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(options.round_gap_ms);
            }
            "--no-hub" => options.use_hub = false,
            "--prewarm" => options.prewarm = true,
            "--fail-code" => options.fail_code = args.next(),
            other => eprintln!("忽略未知参数：{other}"),
        }
    }
    if options.users.is_empty() {
        options.users.push(100);
    }
    options
}

#[tokio::main]
async fn main() {
    let options = parse_options();
    let mock = Mock::new(
        Duration::from_millis(options.latency_ms),
        options.upstream_concurrency,
        options.fail_code.clone(),
    );
    let port = start_mock(mock.clone()).await;

    println!(
        "mock upstream: latency={}ms concurrency={} quote_ttl={}s rounds={} pool={} hub={} prewarm={}",
        options.latency_ms,
        options.upstream_concurrency,
        options.quote_ttl,
        options.rounds,
        options.pool,
        options.use_hub,
        options.prewarm
    );
    for users in options.users {
        let result = run_case(
            &mock,
            port,
            users,
            options.funds_per_user,
            options.pool,
            options.quote_ttl,
            options.rounds,
            options.round_gap_ms,
            options.use_hub,
            options.prewarm,
            options.fail_code.as_deref(),
        )
        .await;
        println!(
            "\n=== users={} funds/user={} unique={} ===",
            users, options.funds_per_user, result.unique_funds
        );
        for (index, round) in result.rounds.iter().enumerate() {
            let hit = if round.attempts == 0 {
                0.0
            } else {
                (1.0 - round.counts.snapshot as f64 / round.attempts as f64) * 100.0
            };
            println!(
                "round {}: wall={:.0}ms p50={:.0}ms p95={:.0}ms max={:.0}ms errors={} rows={} nav_failed_funds={} estimate_missing_funds={}",
                index + 1,
                millis(round.wall),
                millis(round.p50),
                millis(round.p95),
                millis(round.max),
                round.errors,
                round.attempts,
                round.nav_failed_funds,
                round.estimate_missing_funds
            );
            println!(
                "  upstream: nav={} snapshot={} total={} max_inflight={} snapshot_hit={:.1}%",
                round.counts.nav,
                round.counts.snapshot,
                round.counts.nav + round.counts.snapshot,
                round.counts.max_inflight,
                hit
            );
            if let Some(code) = &options.fail_code {
                let nav_hits = round.counts.nav_by_code.get(code).copied().unwrap_or(0);
                let snapshot_hits = round
                    .counts
                    .snapshot_by_code
                    .get(code)
                    .copied()
                    .unwrap_or(0);
                println!(
                    "  failure cooldown {}: nav_hits={} snapshot_hits={}",
                    code, nav_hits, snapshot_hits
                );
            }
        }
    }
}
