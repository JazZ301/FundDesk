use chrono::Utc;
use funddesk_core::clock::{expected_published_nav_day, nav_history_cache_seconds};
use funddesk_core::market::{CustomFuturesQuote, EtfQuote, FuturesInstrument, FuturesQuote};
use funddesk_core::model::{Estimate, Fund, Nav};
use funddesk_core::provider::MarketClient;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex as AsyncMutex, Semaphore};
use tokio::task::JoinSet;

#[derive(Clone, Debug)]
pub struct QuoteHubConfig {
    pub snapshot_ttl: Duration,
    pub nav_ttl: Duration,
    pub nav_force_dedupe: Duration,
    pub etf_ttl: Duration,
    pub futures_ttl: Duration,
    pub failure_cooldown: Duration,
    pub concurrency: usize,
}

impl Default for QuoteHubConfig {
    fn default() -> Self {
        Self {
            snapshot_ttl: Duration::from_secs(25),
            nav_ttl: Duration::from_secs(4 * 60 * 60),
            nav_force_dedupe: Duration::from_secs(10),
            etf_ttl: Duration::from_secs(25),
            futures_ttl: Duration::from_secs(10),
            failure_cooldown: Duration::from_secs(30),
            concurrency: 16,
        }
    }
}

/// 只保留看板刷新需要的字段；分时曲线仍由基金详情按需拉取。
#[derive(Clone, Debug, Default)]
pub struct QuoteSnapshot {
    pub nav: Option<Nav>,
    pub estimate: Option<Estimate>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct QuoteHubStats {
    pub funds: usize,
    pub snapshot_hits: u64,
    pub snapshot_misses: u64,
    pub nav_hits: u64,
    pub nav_misses: u64,
}

#[derive(Clone, Default)]
struct Entry {
    snapshot: Option<QuoteSnapshot>,
    snapshot_at: Option<Instant>,
    nav: Option<Vec<Nav>>,
    nav_at: Option<Instant>,
    nav_pending_attempts: u32,
    snapshot_failed_until: Option<Instant>,
    nav_failed_until: Option<Instant>,
}

#[derive(Clone)]
struct EtfEntry {
    quote: EtfQuote,
    at: Instant,
    failed_until: Option<Instant>,
}

#[derive(Clone, Default)]
struct BuiltinFuturesCache {
    quotes: HashMap<String, FuturesQuote>,
    at: Option<Instant>,
    failed_until: Option<Instant>,
}

/// 全局报价中心：后台统一刷新所有用户持仓的并集，用户刷新只读内存。
pub struct QuoteHub {
    market: MarketClient,
    config: QuoteHubConfig,
    entries: RwLock<HashMap<String, Entry>>,
    etfs: RwLock<HashMap<String, EtfEntry>>,
    futures_builtin: RwLock<BuiltinFuturesCache>,
    futures_custom: RwLock<HashMap<String, (CustomFuturesQuote, Instant)>>,
    futures_custom_failed: RwLock<HashMap<String, Instant>>,
    snapshot_hits: AtomicU64,
    snapshot_misses: AtomicU64,
    nav_hits: AtomicU64,
    nav_misses: AtomicU64,
    locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    etf_lock: AsyncMutex<()>,
    futures_lock: AsyncMutex<()>,
    semaphore: Arc<Semaphore>,
}

impl QuoteHub {
    pub fn new(market: MarketClient, config: QuoteHubConfig) -> Self {
        let concurrency = config.concurrency.max(1);
        Self {
            market,
            config,
            entries: RwLock::new(HashMap::new()),
            etfs: RwLock::new(HashMap::new()),
            futures_builtin: RwLock::new(BuiltinFuturesCache::default()),
            futures_custom: RwLock::new(HashMap::new()),
            futures_custom_failed: RwLock::new(HashMap::new()),
            snapshot_hits: AtomicU64::new(0),
            snapshot_misses: AtomicU64::new(0),
            nav_hits: AtomicU64::new(0),
            nav_misses: AtomicU64::new(0),
            locks: Mutex::new(HashMap::new()),
            etf_lock: AsyncMutex::new(()),
            futures_lock: AsyncMutex::new(()),
            semaphore: Arc::new(Semaphore::new(concurrency)),
        }
    }

    pub fn stats(&self) -> QuoteHubStats {
        QuoteHubStats {
            funds: self.entries.read().unwrap().len(),
            snapshot_hits: self.snapshot_hits.load(Ordering::Relaxed),
            snapshot_misses: self.snapshot_misses.load(Ordering::Relaxed),
            nav_hits: self.nav_hits.load(Ordering::Relaxed),
            nav_misses: self.nav_misses.load(Ordering::Relaxed),
        }
    }

    fn lock_for(&self, key: &str) -> Arc<AsyncMutex<()>> {
        let mut locks = self.locks.lock().unwrap();
        locks
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    fn fresh_snapshot(&self, code: &str) -> Option<QuoteSnapshot> {
        let now = Instant::now();
        let entries = self.entries.read().unwrap();
        let entry = entries.get(code)?;
        let at = entry.snapshot_at?;
        (now.duration_since(at) <= self.config.snapshot_ttl)
            .then(|| entry.snapshot.clone())
            .flatten()
    }

    fn cached_snapshot(&self, code: &str) -> Option<QuoteSnapshot> {
        self.entries
            .read()
            .unwrap()
            .get(code)
            .and_then(|entry| entry.snapshot.clone())
    }

    fn snapshot_blocked(&self, code: &str) -> bool {
        let now = Instant::now();
        self.entries
            .read()
            .unwrap()
            .get(code)
            .and_then(|entry| entry.snapshot_failed_until)
            .is_some_and(|until| until > now)
    }

    fn recent_nav(&self, code: &str, max_age: Duration) -> Option<Vec<Nav>> {
        let now = Instant::now();
        let entries = self.entries.read().unwrap();
        let entry = entries.get(code)?;
        let at = entry.nav_at?;
        (now.duration_since(at) <= max_age)
            .then(|| entry.nav.clone())
            .flatten()
    }

    fn fresh_nav(&self, fund: &Fund) -> Option<Vec<Nav>> {
        let now = Instant::now();
        let entries = self.entries.read().unwrap();
        let entry = entries.get(&fund.code)?;
        let at = entry.nav_at?;
        let navs = entry.nav.as_deref()?;
        let latest = navs.iter().map(|nav| nav.day.as_str()).max();
        let current = Utc::now();
        let expected = expected_published_nav_day(fund.is_cross_border(), current);
        let ttl = if latest.is_some_and(|latest| latest >= expected.as_str()) {
            self.config.nav_ttl
        } else {
            Duration::from_secs_f64(nav_history_cache_seconds(
                fund.is_cross_border(),
                latest,
                entry.nav_pending_attempts,
                current,
            ))
        };
        (now.duration_since(at) <= ttl)
            .then(|| entry.nav.clone())
            .flatten()
    }

    fn cached_nav(&self, code: &str) -> Option<Vec<Nav>> {
        self.entries
            .read()
            .unwrap()
            .get(code)
            .and_then(|entry| entry.nav.clone())
    }

    fn nav_blocked(&self, code: &str) -> bool {
        let now = Instant::now();
        self.entries
            .read()
            .unwrap()
            .get(code)
            .and_then(|entry| entry.nav_failed_until)
            .is_some_and(|until| until > now)
    }

    pub async fn snapshot(&self, fund: &Fund) -> Option<QuoteSnapshot> {
        if let Some(snapshot) = self.fresh_snapshot(&fund.code) {
            self.snapshot_hits.fetch_add(1, Ordering::Relaxed);
            return Some(snapshot);
        }
        if self.snapshot_blocked(&fund.code) {
            self.snapshot_hits.fetch_add(1, Ordering::Relaxed);
            return self.cached_snapshot(&fund.code);
        }
        let lock = self.lock_for(&format!("snapshot/{}", fund.code));
        let _guard = lock.lock().await;
        if let Some(snapshot) = self.fresh_snapshot(&fund.code) {
            self.snapshot_hits.fetch_add(1, Ordering::Relaxed);
            return Some(snapshot);
        }
        if self.snapshot_blocked(&fund.code) {
            self.snapshot_hits.fetch_add(1, Ordering::Relaxed);
            return self.cached_snapshot(&fund.code);
        }
        self.snapshot_misses.fetch_add(1, Ordering::Relaxed);
        match self.market.sina_snapshot(fund).await {
            Ok(snapshot) => {
                let quote = QuoteSnapshot {
                    nav: snapshot.nav,
                    estimate: snapshot.estimate,
                };
                let mut entries = self.entries.write().unwrap();
                let entry = entries.entry(fund.code.clone()).or_default();
                entry.snapshot = Some(quote.clone());
                entry.snapshot_at = Some(Instant::now());
                entry.snapshot_failed_until = None;
                Some(quote)
            }
            Err(_) => {
                let mut entries = self.entries.write().unwrap();
                let entry = entries.entry(fund.code.clone()).or_default();
                entry.snapshot_failed_until = Some(Instant::now() + self.config.failure_cooldown);
                entry.snapshot.clone()
            }
        }
    }

    /// 读取净值历史。`force` 仅用于用户手动刷新，并受 10 秒共享窗口去重；
    /// 自动刷新使用按最新净值日驱动的动态 TTL。
    pub async fn nav_history(&self, fund: &Fund, force: bool) -> Option<Vec<Nav>> {
        if force {
            if let Some(nav) = self.recent_nav(&fund.code, self.config.nav_force_dedupe) {
                self.nav_hits.fetch_add(1, Ordering::Relaxed);
                return Some(nav);
            }
        } else if let Some(nav) = self.fresh_nav(fund) {
            self.nav_hits.fetch_add(1, Ordering::Relaxed);
            return Some(nav);
        }
        if self.nav_blocked(&fund.code) {
            self.nav_hits.fetch_add(1, Ordering::Relaxed);
            return self.cached_nav(&fund.code);
        }
        let lock = self.lock_for(&format!("nav/{}", fund.code));
        let _guard = lock.lock().await;
        if force {
            if let Some(nav) = self.recent_nav(&fund.code, self.config.nav_force_dedupe) {
                self.nav_hits.fetch_add(1, Ordering::Relaxed);
                return Some(nav);
            }
        } else if let Some(nav) = self.fresh_nav(fund) {
            self.nav_hits.fetch_add(1, Ordering::Relaxed);
            return Some(nav);
        }
        if self.nav_blocked(&fund.code) {
            self.nav_hits.fetch_add(1, Ordering::Relaxed);
            return self.cached_nav(&fund.code);
        }
        self.nav_misses.fetch_add(1, Ordering::Relaxed);
        match self.market.nav_history(fund, 20).await {
            Ok(nav) => {
                let now = Utc::now();
                let latest = nav.iter().map(|row| row.day.as_str()).max();
                let expected = expected_published_nav_day(fund.is_cross_border(), now);
                let confirmed = latest.is_some_and(|day| day >= expected.as_str());
                let mut entries = self.entries.write().unwrap();
                let entry = entries.entry(fund.code.clone()).or_default();
                entry.nav_pending_attempts = if confirmed {
                    0
                } else {
                    entry.nav_pending_attempts.saturating_add(1)
                };
                entry.nav = Some(nav.clone());
                entry.nav_at = Some(Instant::now());
                entry.nav_failed_until = None;
                Some(nav)
            }
            Err(_) => {
                let mut entries = self.entries.write().unwrap();
                let entry = entries.entry(fund.code.clone()).or_default();
                entry.nav_failed_until = Some(Instant::now() + self.config.failure_cooldown);
                entry.nav.clone()
            }
        }
    }

    /// 后台调度：只刷新过期的基金，同一只基金由 per-code 锁保证只打一次上游。
    pub async fn refresh(self: &Arc<Self>, funds: Vec<Fund>) {
        let mut seen = HashSet::new();
        let mut tasks = JoinSet::new();
        for fund in funds {
            if !seen.insert(fund.code.clone()) {
                continue;
            }
            if self.fresh_snapshot(&fund.code).is_some() && self.fresh_nav(&fund).is_some() {
                continue;
            }
            let hub = self.clone();
            tasks.spawn(async move {
                let _permit = hub.semaphore.acquire().await.ok();
                hub.nav_history(&fund, false).await;
                hub.snapshot(&fund).await;
            });
        }
        while tasks.join_next().await.is_some() {}
    }

    pub async fn etf_quotes(&self, symbols: &HashSet<String>) -> HashMap<String, EtfQuote> {
        let mut result = HashMap::new();
        let mut missing = HashSet::new();
        {
            let now = Instant::now();
            let entries = self.etfs.read().unwrap();
            for symbol in symbols {
                if let Some(entry) = entries.get(symbol) {
                    if now.duration_since(entry.at) <= self.config.etf_ttl {
                        result.insert(symbol.clone(), entry.quote.clone());
                        continue;
                    }
                }
                missing.insert(symbol.clone());
            }
        }
        if missing.is_empty() {
            return result;
        }

        let _guard = self.etf_lock.lock().await;
        let now = Instant::now();
        let mut to_fetch = HashSet::new();
        {
            let entries = self.etfs.read().unwrap();
            for symbol in &missing {
                if let Some(entry) = entries.get(symbol) {
                    if now.duration_since(entry.at) <= self.config.etf_ttl {
                        result.insert(symbol.clone(), entry.quote.clone());
                        continue;
                    }
                    if entry.failed_until.is_some_and(|until| until > now) {
                        result.insert(symbol.clone(), entry.quote.clone());
                        continue;
                    }
                }
                to_fetch.insert(symbol.clone());
            }
        }
        if to_fetch.is_empty() {
            return result;
        }

        match self.market.etf_quotes(&to_fetch).await {
            Ok(quotes) => {
                let at = Instant::now();
                let mut entries = self.etfs.write().unwrap();
                for (symbol, quote) in &quotes {
                    entries.insert(
                        symbol.clone(),
                        EtfEntry {
                            quote: quote.clone(),
                            at,
                            failed_until: None,
                        },
                    );
                    result.insert(symbol.clone(), quote.clone());
                }
                for symbol in &to_fetch {
                    if !quotes.contains_key(symbol) {
                        if let Some(entry) = entries.get_mut(symbol) {
                            entry.failed_until = Some(at + self.config.failure_cooldown);
                        }
                    }
                }
            }
            Err(_) => {
                let until = Instant::now() + self.config.failure_cooldown;
                let mut entries = self.etfs.write().unwrap();
                for symbol in &to_fetch {
                    if let Some(entry) = entries.get_mut(symbol) {
                        entry.failed_until = Some(until);
                        result.insert(symbol.clone(), entry.quote.clone());
                    }
                }
            }
        }
        result
    }

    pub async fn refresh_etfs(&self, symbols: HashSet<String>) {
        if !symbols.is_empty() {
            let _ = self.etf_quotes(&symbols).await;
        }
    }

    fn builtin_futures_cached(&self) -> Vec<FuturesQuote> {
        let cache = self.futures_builtin.read().unwrap();
        FuturesInstrument::ALL
            .iter()
            .filter_map(|instrument| cache.quotes.get(instrument.raw()).cloned())
            .collect()
    }

    fn builtin_futures_fresh(&self, now: Instant) -> Option<Vec<FuturesQuote>> {
        let cache = self.futures_builtin.read().unwrap();
        let at = cache.at?;
        (now.duration_since(at) <= self.config.futures_ttl).then(|| {
            FuturesInstrument::ALL
                .iter()
                .filter_map(|instrument| cache.quotes.get(instrument.raw()).cloned())
                .collect()
        })
    }

    fn builtin_futures_blocked(&self, now: Instant) -> bool {
        self.futures_builtin
            .read()
            .unwrap()
            .failed_until
            .is_some_and(|until| until > now)
    }

    /// 内置期货：一次请求覆盖全部品种，只缓存原始报价，隐藏/排序仍按用户处理。
    pub async fn futures_quotes(&self) -> Vec<FuturesQuote> {
        let now = Instant::now();
        if let Some(quotes) = self.builtin_futures_fresh(now) {
            return quotes;
        }
        if self.builtin_futures_blocked(now) {
            return self.builtin_futures_cached();
        }
        let _guard = self.futures_lock.lock().await;
        let now = Instant::now();
        if let Some(quotes) = self.builtin_futures_fresh(now) {
            return quotes;
        }
        if self.builtin_futures_blocked(now) {
            return self.builtin_futures_cached();
        }
        match self.market.futures_quotes().await {
            Ok(quotes) => {
                let mut cache = self.futures_builtin.write().unwrap();
                cache.quotes = quotes
                    .iter()
                    .map(|quote| (quote.instrument.raw().to_string(), quote.clone()))
                    .collect();
                cache.at = Some(Instant::now());
                cache.failed_until = None;
                drop(cache);
                self.builtin_futures_cached()
            }
            Err(_) => {
                let mut cache = self.futures_builtin.write().unwrap();
                cache.failed_until = Some(Instant::now() + self.config.failure_cooldown);
                drop(cache);
                self.builtin_futures_cached()
            }
        }
    }

    /// 自定义期货：按品种代码共享；只请求缺失或过期的品种。
    pub async fn custom_futures_quotes(&self, symbols: &[String]) -> Vec<CustomFuturesQuote> {
        let mut unique = Vec::new();
        let mut seen = HashSet::new();
        for symbol in symbols {
            if seen.insert(symbol.clone()) {
                unique.push(symbol.clone());
            }
        }
        if unique.is_empty() {
            return Vec::new();
        }

        let now = Instant::now();
        let mut fetch = Vec::new();
        {
            let cache = self.futures_custom.read().unwrap();
            let failed = self.futures_custom_failed.read().unwrap();
            for symbol in &unique {
                if let Some((_, at)) = cache.get(symbol) {
                    if now.duration_since(*at) <= self.config.futures_ttl {
                        continue;
                    }
                }
                if failed.get(symbol).is_some_and(|until| *until > now) {
                    continue;
                }
                fetch.push(symbol.clone());
            }
        }
        if !fetch.is_empty() {
            let _guard = self.futures_lock.lock().await;
            let now = Instant::now();
            let mut retry = Vec::new();
            {
                let cache = self.futures_custom.read().unwrap();
                let failed = self.futures_custom_failed.read().unwrap();
                for symbol in &fetch {
                    if let Some((_, at)) = cache.get(symbol) {
                        if now.duration_since(*at) <= self.config.futures_ttl {
                            continue;
                        }
                    }
                    if failed.get(symbol).is_some_and(|until| *until > now) {
                        continue;
                    }
                    retry.push(symbol.clone());
                }
            }
            if !retry.is_empty() {
                match self.market.custom_futures_quotes(&retry).await {
                    Ok(quotes) => {
                        let at = Instant::now();
                        let received = quotes
                            .iter()
                            .map(|quote| quote.symbol.clone())
                            .collect::<HashSet<_>>();
                        let mut cache = self.futures_custom.write().unwrap();
                        let mut failed = self.futures_custom_failed.write().unwrap();
                        for quote in quotes {
                            failed.remove(&quote.symbol);
                            cache.insert(quote.symbol.clone(), (quote, at));
                        }
                        for symbol in retry {
                            if !received.contains(&symbol) {
                                failed.insert(symbol, at + self.config.failure_cooldown);
                            }
                        }
                    }
                    Err(_) => {
                        let until = Instant::now() + self.config.failure_cooldown;
                        let mut failed = self.futures_custom_failed.write().unwrap();
                        for symbol in retry {
                            failed.insert(symbol, until);
                        }
                    }
                }
            }
        }

        let cache = self.futures_custom.read().unwrap();
        unique
            .iter()
            .filter_map(|symbol| cache.get(symbol).map(|(quote, _)| quote.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::State, routing::get, Json, Router};
    use funddesk_core::clock::day;
    use funddesk_core::sources::Sources;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;

    const SYMBOLS: [&str; 11] = [
        "VX", "CL", "OIL", "GC", "XAU", "SI", "HG", "CAD", "CHA50CFD", "ES", "YM",
    ];

    fn payload() -> String {
        let mut text = String::new();
        for symbol in SYMBOLS {
            text.push_str(&format!(
                "var hq_str_hf_{symbol}=\"20.5,0,0,0,21.0,20.0,14:30:00,20.8,20.1,1000,0,0,2026-12-12,Test\";\n"
            ));
        }
        text.push_str(
            "var hq_str_hf_ABC=\"30.5,0,0,0,31.0,30.0,14:30:00,30.8,30.1,2000,0,0,2026-12-12,ABC\";\n",
        );
        text
    }

    async fn start_mock(calls: Arc<AtomicUsize>) -> u16 {
        #[derive(Clone)]
        struct Mock {
            calls: Arc<AtomicUsize>,
        }
        async fn handler(State(mock): State<Mock>) -> String {
            mock.calls.fetch_add(1, Ordering::SeqCst);
            payload()
        }
        let app = Router::new()
            .route("/{*path}", get(handler))
            .with_state(Mock { calls });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        port
    }

    fn sources(port: u16) -> Sources {
        let mut sources = Sources::default();
        sources.sina.hq = format!("http://127.0.0.1:{port}");
        sources
    }

    async fn start_nav_mock(calls: Arc<AtomicUsize>, nav_day: String) -> u16 {
        #[derive(Clone)]
        struct Mock {
            calls: Arc<AtomicUsize>,
            nav_day: String,
        }
        async fn handler(State(mock): State<Mock>) -> Json<serde_json::Value> {
            mock.calls.fetch_add(1, Ordering::SeqCst);
            Json(json!({
                "Data": {
                    "FundType": "001",
                    "LSJZList": [{
                        "FSRQ": mock.nav_day,
                        "DWJZ": "1.234",
                        "JZZZL": "0.5",
                        "LJJZ": "2.345"
                    }]
                }
            }))
        }
        let app = Router::new()
            .route("/{*path}", get(handler))
            .with_state(Mock { calls, nav_day });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        port
    }

    fn nav_sources(port: u16) -> Sources {
        let mut sources = Sources::default();
        sources.eastmoney.fund_api = format!("http://127.0.0.1:{port}");
        sources
    }

    #[tokio::test]
    async fn futures_quotes_are_shared_by_symbol() {
        let calls = Arc::new(AtomicUsize::new(0));
        let port = start_mock(calls.clone()).await;
        let market = MarketClient::with_sources(sources(port)).unwrap();
        let hub = QuoteHub::new(market, QuoteHubConfig::default());

        let first = hub.futures_quotes().await;
        assert_eq!(first.len(), SYMBOLS.len());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let second = hub.futures_quotes().await;
        assert_eq!(second.len(), SYMBOLS.len());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let custom = hub.custom_futures_quotes(&["ABC".to_string()]).await;
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].symbol, "ABC");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let cached = hub.custom_futures_quotes(&["ABC".to_string()]).await;
        assert_eq!(cached.len(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn nav_history_is_shared_and_manual_refresh_is_coalesced() {
        let calls = Arc::new(AtomicUsize::new(0));
        let port = start_nav_mock(calls.clone(), day(Utc::now())).await;
        let market = MarketClient::with_sources(nav_sources(port)).unwrap();
        let hub = QuoteHub::new(market.clone(), QuoteHubConfig::default());
        let fund = Fund {
            code: "006327".to_string(),
            name: "测试基金".to_string(),
            kind: "股票型".to_string(),
            initials: String::new(),
            pinyin: String::new(),
        };

        let first = hub.nav_history(&fund, false).await.unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 自动刷新命中共享缓存。
        hub.nav_history(&fund, false).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 同一轮手动刷新共享刚完成的结果。
        hub.nav_history(&fund, true).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 关闭强制刷新去重后，手动刷新才会真正绕过缓存。
        let force_hub = QuoteHub::new(
            market,
            QuoteHubConfig {
                nav_force_dedupe: Duration::ZERO,
                ..QuoteHubConfig::default()
            },
        );
        force_hub.nav_history(&fund, false).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        tokio::time::sleep(Duration::from_millis(5)).await;
        force_hub.nav_history(&fund, true).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }
}
