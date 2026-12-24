use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use funddesk_core::clock::{exchange_holiday_closed_dates, has_exchange_holiday_calendar};
use funddesk_core::market::FundUnitNavHistory;
use funddesk_core::model::{Fund, Nav};
use funddesk_core::provider::ProviderError;
use funddesk_core::sip::SipCalendar;
use funddesk_core::MarketClient;
use rust_decimal::Decimal;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub const SIP_NAV_SOURCE_LIMIT: usize = 20_000;
pub const SIP_CALENDAR_CACHE_TTL_SECONDS: i64 = 24 * 60 * 60;
pub const SIP_NAV_DOMESTIC_WAIT_BASE_SECONDS: i64 = 5 * 60;
pub const SIP_NAV_QDII_WAIT_BASE_SECONDS: i64 = 30 * 60;
pub const SIP_NAV_WAIT_MAX_SECONDS: i64 = 24 * 60 * 60;
/// 等待官方净值时的单次重试间隔上限：封顶 1 小时，避免净值在深夜披露后
/// 因指数退避拉长到二十多小时，拖到次日傍晚才重新探测。
pub const SIP_NAV_WAIT_RETRY_CAP_SECONDS: i64 = 60 * 60;
pub const SIP_NAV_FAILURE_BASE_SECONDS: i64 = 60;
pub const SIP_NAV_FAILURE_MAX_SECONDS: i64 = 60 * 60;
pub const SIP_NAV_INVALID_SOURCE_COOLDOWN_SECONDS: i64 = 6 * 60 * 60;
pub const SIP_NAV_CONFIGURATION_COOLDOWN_SECONDS: i64 = 60 * 60;
pub const SIP_NAV_LONG_WAIT_PROBES: u32 = 8;
pub const SIP_NAV_LONG_WAIT_SECONDS: i64 = 7 * 24 * 60 * 60;

const CALENDAR_SOURCE_NAME: &str = "上海证券交易所";

pub type SipNavSourceFuture<'a> =
    Pin<Box<dyn Future<Output = Result<SipNavSourceSeries, SipNavSourceError>> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipNavSourceRequest {
    pub fund_code: String,
    pub cross_border: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SipNavSourceSeries {
    pub fund_code: String,
    pub navs: Vec<Nav>,
    pub source_name: String,
    pub source_ref: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SipExternalFailure {
    Timeout,
    RateLimited,
    ServerError,
    Network,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SipNavSourceError {
    Retryable {
        kind: SipExternalFailure,
        retry_after_seconds: Option<i64>,
        message: String,
    },
    InvalidData(String),
    Configuration(String),
}

pub trait SipNavSource: Send + Sync {
    fn fetch_history(&self, request: SipNavSourceRequest) -> SipNavSourceFuture<'_>;
}

#[derive(Clone)]
pub struct MarketSipNavSource {
    market: MarketClient,
}

impl MarketSipNavSource {
    pub fn new(market: MarketClient) -> Self {
        Self { market }
    }
}

fn map_provider_error(error: ProviderError) -> SipNavSourceError {
    match error {
        ProviderError::Request(error) => {
            let status = error.status().map(|status| status.as_u16());
            if error.is_timeout() || status == Some(408) {
                SipNavSourceError::Retryable {
                    kind: SipExternalFailure::Timeout,
                    retry_after_seconds: Some(5 * 60),
                    message: "官方净值请求超时".to_string(),
                }
            } else if status == Some(429) {
                SipNavSourceError::Retryable {
                    kind: SipExternalFailure::RateLimited,
                    retry_after_seconds: Some(60),
                    message: "官方净值来源限频".to_string(),
                }
            } else if let Some(code) = status.filter(|code| *code >= 500) {
                SipNavSourceError::Retryable {
                    kind: SipExternalFailure::ServerError,
                    retry_after_seconds: Some(5 * 60),
                    message: format!("官方净值来源返回 HTTP {code}"),
                }
            } else if status.is_none() && (error.is_connect() || error.is_request()) {
                SipNavSourceError::Retryable {
                    kind: SipExternalFailure::Network,
                    retry_after_seconds: Some(60),
                    message: "官方净值来源网络连接失败".to_string(),
                }
            } else {
                SipNavSourceError::InvalidData(format!(
                    "官方净值来源返回不可接受状态：{}",
                    status.map_or_else(|| error.to_string(), |code| code.to_string())
                ))
            }
        }
        ProviderError::Parse(message) => {
            SipNavSourceError::InvalidData(format!("官方净值响应格式异常：{message}"))
        }
        ProviderError::ResponseTooLarge(limit) => {
            SipNavSourceError::InvalidData(format!("官方净值响应超过 {limit} 字节"))
        }
        ProviderError::MissingSource(name) => {
            SipNavSourceError::Configuration(format!("官方净值来源未配置：{name}"))
        }
        ProviderError::Missing(_) => {
            SipNavSourceError::InvalidData("官方净值响应缺少必要字段".into())
        }
    }
}

impl SipNavSource for MarketSipNavSource {
    fn fetch_history(&self, request: SipNavSourceRequest) -> SipNavSourceFuture<'_> {
        let market = self.market.clone();
        Box::pin(async move {
            let fund = Fund {
                code: request.fund_code.clone(),
                name: String::new(),
                kind: if request.cross_border {
                    "QDII".to_string()
                } else {
                    "股票型".to_string()
                },
                initials: String::new(),
                pinyin: String::new(),
            };
            match market
                .official_fund_unit_nav_history(&fund, SIP_NAV_SOURCE_LIMIT)
                .await
            {
                Ok(FundUnitNavHistory { navs, source_ref }) => Ok(SipNavSourceSeries {
                    fund_code: request.fund_code,
                    navs,
                    source_name: "天天基金".to_string(),
                    source_ref,
                }),
                Err(ProviderError::Missing(_)) => Ok(SipNavSourceSeries {
                    fund_code: request.fund_code,
                    navs: Vec::new(),
                    source_name: "天天基金".to_string(),
                    source_ref: "eastmoney.fund-history".to_string(),
                }),
                Err(error) => Err(map_provider_error(error)),
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipCalendarSourceRequest {
    pub fund_code: String,
    pub date: NaiveDate,
    pub cross_border: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipCalendarSourceSeries {
    pub fund_code: String,
    pub calendar: SipCalendar,
    pub source_name: String,
    pub valid_from: NaiveDate,
    pub valid_through: NaiveDate,
}

pub trait SipCalendarSource: Send + Sync {
    fn calendar_for(
        &self,
        request: SipCalendarSourceRequest,
    ) -> Result<Option<SipCalendarSourceSeries>, SipNavSourceError>;
}

#[derive(Clone, Copy, Debug)]
pub struct ChinaExchangeCalendarSource {
    auto_fetch: bool,
}

impl Default for ChinaExchangeCalendarSource {
    fn default() -> Self {
        Self { auto_fetch: true }
    }
}

impl ChinaExchangeCalendarSource {
    /// 只使用内置休市日表，不访问网络（测试和离线场景使用）。
    pub fn bundled_only() -> Self {
        Self { auto_fetch: false }
    }
}

impl SipCalendarSource for ChinaExchangeCalendarSource {
    fn calendar_for(
        &self,
        request: SipCalendarSourceRequest,
    ) -> Result<Option<SipCalendarSourceSeries>, SipNavSourceError> {
        let year = request.date.year();
        // 内置表未登记的年份先尝试从上海证券交易所年度休市安排公告自动获取；
        // 获取不到时不猜：宁可让计划停在"日历不可用"并告警，也不能把节假日当成交易日。
        if !has_exchange_holiday_calendar(year) {
            if self.auto_fetch {
                let _ = crate::sip_holiday::ensure_exchange_holiday_calendar_blocking(year);
            }
            if !has_exchange_holiday_calendar(year) {
                return Ok(None);
            }
        }
        let Some(closed_dates) = exchange_holiday_closed_dates(year) else {
            return Ok(None);
        };
        let start = NaiveDate::from_ymd_opt(year, 1, 1).expect("valid calendar year");
        let end = NaiveDate::from_ymd_opt(year, 12, 31).expect("valid calendar year end");
        let mut calendar = SipCalendar::standard(u64::try_from(year).unwrap_or(0) * 10_000 + 101);
        for date in closed_dates {
            calendar.closed_dates.insert(date);
        }
        Ok(Some(SipCalendarSourceSeries {
            fund_code: request.fund_code,
            calendar,
            source_name: CALENDAR_SOURCE_NAME.to_string(),
            valid_from: start,
            valid_through: end,
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipCalendarCacheRecord {
    pub fund_code: String,
    pub calendar: SipCalendar,
    pub source_name: String,
    pub valid_from: Option<NaiveDate>,
    pub valid_through: Option<NaiveDate>,
    pub fetched_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipOfficialNavRecord {
    pub fund_code: String,
    pub nav_date: NaiveDate,
    pub unit_nav: Decimal,
    pub source_name: String,
    pub source_ref: String,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SipOfficialNavWindow {
    pub exact: Option<SipOfficialNavRecord>,
    pub previous: Option<SipOfficialNavRecord>,
    pub next: Option<SipOfficialNavRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SipNavArchiveWrite {
    Inserted,
    Unchanged { archived: SipOfficialNavRecord },
    Conflict { archived: SipOfficialNavRecord },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SipCalendarCacheWrite {
    Inserted,
    Updated,
    Unchanged,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipNavStoreError {
    pub retryable: bool,
    pub message: String,
}

impl SipNavStoreError {
    pub fn retryable(message: impl Into<String>) -> Self {
        Self {
            retryable: true,
            message: message.into(),
        }
    }

    pub fn corrupt(message: impl Into<String>) -> Self {
        Self {
            retryable: false,
            message: message.into(),
        }
    }
}

pub trait SipNavStore: Send + Sync {
    fn load_calendar(
        &self,
        fund_code: &str,
        date: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Option<SipCalendarCacheRecord>, SipNavStoreError>;

    fn write_calendar(
        &self,
        record: &SipCalendarCacheRecord,
    ) -> Result<SipCalendarCacheWrite, SipNavStoreError>;

    fn lookup_nav_window(
        &self,
        fund_code: &str,
        nav_date: NaiveDate,
    ) -> Result<SipOfficialNavWindow, SipNavStoreError>;

    fn archive_navs(
        &self,
        records: &[SipOfficialNavRecord],
    ) -> Result<Vec<SipNavArchiveWrite>, SipNavStoreError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipNavAlert {
    pub fund_code: String,
    pub effective_date: NaiveDate,
    pub reason: String,
    pub consecutive_probes: u32,
    pub first_seen_at: DateTime<Utc>,
    pub next_check_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SipNavMetricsSnapshot {
    pub upstream_fetches: u64,
    pub archive_hits: u64,
    pub probe_suppressed: u64,
    pub waiting: u64,
    pub retryable_failures: u64,
    pub invalid_source: u64,
    pub source_conflicts: u64,
    pub storage_failures: u64,
    pub calendar_cache_hits: u64,
    pub calendar_reloads: u64,
    pub alerts: Vec<SipNavAlert>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SipNavLookupOutcome {
    Available {
        nav: SipOfficialNavRecord,
        archive_hit: bool,
    },
    WaitingForNav {
        effective_date: NaiveDate,
        retry_after_seconds: i64,
        next_check_at: DateTime<Utc>,
        alert: Option<SipNavAlert>,
    },
    RetryableFailure {
        kind: SipExternalFailure,
        retry_after_seconds: i64,
        next_check_at: DateTime<Utc>,
        alert: Option<SipNavAlert>,
    },
    InvalidSourceData {
        message: String,
        retry_after_seconds: i64,
        next_check_at: DateTime<Utc>,
        alert: Option<SipNavAlert>,
    },
    InvalidSourceConfiguration {
        message: String,
        retry_after_seconds: i64,
        next_check_at: DateTime<Utc>,
        alert: Option<SipNavAlert>,
    },
    SourceConflict {
        nav_date: NaiveDate,
        archived_unit_nav: Decimal,
        observed_unit_nav: Decimal,
    },
    InvalidRequest {
        message: String,
    },
    UnsupportedFund,
    StorageFailure {
        retryable: bool,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipNavLookupRequest {
    pub request_id: String,
    pub fund_code: String,
    pub effective_date: NaiveDate,
    pub cross_border: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipNavBatchItem {
    pub request_id: String,
    pub outcome: SipNavLookupOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipNavBatchResult {
    pub items: Vec<SipNavBatchItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SipCalendarResolution {
    Open {
        requested_date: NaiveDate,
        effective_date: NaiveDate,
        calendar: SipCalendarCacheRecord,
        cache_hit: bool,
    },
    Deferred {
        requested_date: NaiveDate,
        effective_date: NaiveDate,
        calendar: SipCalendarCacheRecord,
        cache_hit: bool,
    },
    Unavailable {
        requested_date: NaiveDate,
    },
    UnsupportedFund,
    StorageFailure {
        retryable: bool,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ProbeKey {
    fund_code: String,
    effective_date: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CachedProbeKind {
    Waiting,
    Retryable(SipExternalFailure),
    InvalidSource(String),
    Configuration(String),
    SourceConflict {
        nav_date: NaiveDate,
        archived_unit_nav: Decimal,
        observed_unit_nav: Decimal,
    },
}

#[derive(Clone, Debug)]
struct ProbeState {
    kind: CachedProbeKind,
    next_check_at: DateTime<Utc>,
    waiting_probes: u32,
    failure_probes: u32,
    first_seen_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
struct MetricCounters {
    upstream_fetches: u64,
    archive_hits: u64,
    probe_suppressed: u64,
    waiting: u64,
    retryable_failures: u64,
    invalid_source: u64,
    source_conflicts: u64,
    storage_failures: u64,
    calendar_cache_hits: u64,
    calendar_reloads: u64,
}

#[derive(Clone)]
pub struct SipOfficialNavService {
    source: Arc<dyn SipNavSource>,
    calendar_source: Arc<dyn SipCalendarSource>,
    store: Arc<dyn SipNavStore>,
    probes: Arc<Mutex<HashMap<ProbeKey, ProbeState>>>,
    counters: Arc<Mutex<MetricCounters>>,
}

impl SipOfficialNavService {
    pub fn new(
        source: Arc<dyn SipNavSource>,
        calendar_source: Arc<dyn SipCalendarSource>,
        store: Arc<dyn SipNavStore>,
    ) -> Self {
        Self {
            source,
            calendar_source,
            store,
            probes: Arc::new(Mutex::new(HashMap::new())),
            counters: Arc::new(Mutex::new(MetricCounters::default())),
        }
    }

    pub fn resolve_execution_date(
        &self,
        fund_code: &str,
        requested_date: NaiveDate,
        cross_border: bool,
        now: DateTime<Utc>,
    ) -> SipCalendarResolution {
        if !valid_sip_fund_code(fund_code) {
            return SipCalendarResolution::UnsupportedFund;
        }
        let (calendar, cache_hit) = match self.store.load_calendar(fund_code, requested_date, now) {
            Ok(Some(record)) => {
                self.increment(|counters| counters.calendar_cache_hits += 1);
                (record, true)
            }
            Ok(None) => {
                let source = match self.calendar_source.calendar_for(SipCalendarSourceRequest {
                    fund_code: fund_code.to_string(),
                    date: requested_date,
                    cross_border,
                }) {
                    Ok(Some(source)) => source,
                    Ok(None) => return SipCalendarResolution::Unavailable { requested_date },
                    Err(_) => return SipCalendarResolution::Unavailable { requested_date },
                };
                if source.fund_code != fund_code {
                    return SipCalendarResolution::StorageFailure {
                        retryable: false,
                        message: "基金日历来源返回了不同基金代码".to_string(),
                    };
                }
                let record = SipCalendarCacheRecord {
                    fund_code: fund_code.to_string(),
                    calendar: source.calendar,
                    source_name: source.source_name,
                    valid_from: Some(source.valid_from),
                    valid_through: Some(source.valid_through),
                    fetched_at: now,
                    expires_at: now
                        .checked_add_signed(Duration::seconds(SIP_CALENDAR_CACHE_TTL_SECONDS)),
                };
                match self.store.write_calendar(&record) {
                    Ok(SipCalendarCacheWrite::Conflict) => {
                        self.increment(|counters| counters.storage_failures += 1);
                        return SipCalendarResolution::StorageFailure {
                            retryable: false,
                            message: "日历版本号相同但日历内容冲突".to_string(),
                        };
                    }
                    Ok(_) => {}
                    Err(error) => {
                        self.increment(|counters| counters.storage_failures += 1);
                        return SipCalendarResolution::StorageFailure {
                            retryable: error.retryable,
                            message: error.message,
                        };
                    }
                }
                self.increment(|counters| counters.calendar_reloads += 1);
                (record, false)
            }
            Err(error) => {
                self.increment(|counters| counters.storage_failures += 1);
                return SipCalendarResolution::StorageFailure {
                    retryable: error.retryable,
                    message: error.message,
                };
            }
        };
        let effective_date = if calendar.calendar.is_open(requested_date) {
            requested_date
        } else {
            match calendar.calendar.next_open_day(requested_date) {
                Ok(date) => date,
                Err(_) => return SipCalendarResolution::Unavailable { requested_date },
            }
        };
        if effective_date == requested_date {
            SipCalendarResolution::Open {
                requested_date,
                effective_date,
                calendar,
                cache_hit,
            }
        } else {
            SipCalendarResolution::Deferred {
                requested_date,
                effective_date,
                calendar,
                cache_hit,
            }
        }
    }

    pub async fn lookup_batch(
        &self,
        requests: Vec<SipNavLookupRequest>,
        now: DateTime<Utc>,
    ) -> SipNavBatchResult {
        let mut outcomes: Vec<Option<SipNavLookupOutcome>> = vec![None; requests.len()];
        let mut groups: BTreeMap<(String, bool), Vec<usize>> = BTreeMap::new();
        for (index, request) in requests.iter().enumerate() {
            if !valid_sip_fund_code(&request.fund_code) {
                outcomes[index] = Some(SipNavLookupOutcome::UnsupportedFund);
            } else {
                groups
                    .entry((request.fund_code.clone(), request.cross_border))
                    .or_default()
                    .push(index);
            }
        }
        for ((fund_code, cross_border), indices) in groups {
            self.lookup_fund_group(
                &fund_code,
                cross_border,
                &indices,
                &requests,
                now,
                &mut outcomes,
            )
            .await;
        }
        SipNavBatchResult {
            items: requests
                .into_iter()
                .zip(outcomes)
                .map(|(request, outcome)| SipNavBatchItem {
                    request_id: request.request_id,
                    outcome: outcome.unwrap_or_else(|| SipNavLookupOutcome::InvalidRequest {
                        message: "批量净值请求未完成".to_string(),
                    }),
                })
                .collect(),
        }
    }

    /// 只读官方净值归档，命中即返回 `Available`，不访问上游、不改变退避状态。
    /// 扫描器每轮先调用它，把净值已被同基金其他任务归档的等待批次立即唤醒。
    pub fn lookup_archived_batch(&self, requests: &[SipNavLookupRequest]) -> Vec<SipNavBatchItem> {
        let mut items = Vec::new();
        for request in requests {
            if !valid_sip_fund_code(&request.fund_code) {
                continue;
            }
            let window = match self
                .store
                .lookup_nav_window(&request.fund_code, request.effective_date)
            {
                Ok(window) => window,
                Err(_) => continue,
            };
            let Some(nav) = resolve_archive_window(&window, request.effective_date) else {
                continue;
            };
            self.increment(|counters| counters.archive_hits += 1);
            items.push(SipNavBatchItem {
                request_id: request.request_id.clone(),
                outcome: SipNavLookupOutcome::Available {
                    nav,
                    archive_hit: true,
                },
            });
        }
        items
    }

    pub async fn lookup_unit_nav(
        &self,
        request: SipNavLookupRequest,
        now: DateTime<Utc>,
    ) -> SipNavLookupOutcome {
        self.lookup_batch(vec![request], now)
            .await
            .items
            .into_iter()
            .next()
            .map(|item| item.outcome)
            .unwrap_or_else(|| SipNavLookupOutcome::InvalidRequest {
                message: "净值请求为空".to_string(),
            })
    }

    async fn lookup_fund_group(
        &self,
        fund_code: &str,
        cross_border: bool,
        indices: &[usize],
        requests: &[SipNavLookupRequest],
        now: DateTime<Utc>,
        outcomes: &mut [Option<SipNavLookupOutcome>],
    ) {
        let mut by_date: BTreeMap<NaiveDate, Vec<usize>> = BTreeMap::new();
        for index in indices {
            by_date
                .entry(requests[*index].effective_date)
                .or_default()
                .push(*index);
        }
        let mut due: Vec<(NaiveDate, Vec<usize>)> = Vec::new();
        for (date, date_indices) in by_date {
            let window = match self.store.lookup_nav_window(fund_code, date) {
                Ok(window) => window,
                Err(error) => {
                    self.increment(|counters| counters.storage_failures += 1);
                    let outcome = SipNavLookupOutcome::StorageFailure {
                        retryable: error.retryable,
                        message: error.message,
                    };
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                    continue;
                }
            };
            if let Some(nav) = resolve_archive_window(&window, date) {
                self.increment(|counters| counters.archive_hits += date_indices.len() as u64);
                let outcome = SipNavLookupOutcome::Available {
                    nav,
                    archive_hit: true,
                };
                for index in date_indices {
                    outcomes[index] = Some(outcome.clone());
                }
                continue;
            }
            let key = ProbeKey {
                fund_code: fund_code.to_string(),
                effective_date: date,
            };
            if let Some(outcome) = self.cached_probe(&key, now) {
                self.increment(|counters| counters.probe_suppressed += date_indices.len() as u64);
                for index in date_indices {
                    outcomes[index] = Some(outcome.clone());
                }
            } else {
                due.push((date, date_indices));
            }
        }
        if due.is_empty() {
            return;
        }

        self.increment(|counters| counters.upstream_fetches += 1);
        let fetched = self
            .source
            .fetch_history(SipNavSourceRequest {
                fund_code: fund_code.to_string(),
                cross_border,
            })
            .await;
        let source = match fetched {
            Ok(source) => source,
            Err(SipNavSourceError::Retryable {
                kind,
                retry_after_seconds,
                ..
            }) => {
                self.increment(|counters| counters.retryable_failures += due.len() as u64);
                for (date, date_indices) in due {
                    let outcome = self.record_retryable(
                        ProbeKey {
                            fund_code: fund_code.to_string(),
                            effective_date: date,
                        },
                        now,
                        kind,
                        retry_after_seconds,
                    );
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                }
                return;
            }
            Err(SipNavSourceError::InvalidData(message)) => {
                self.increment(|counters| counters.invalid_source += due.len() as u64);
                for (date, date_indices) in due {
                    let outcome = self.record_invalid(
                        ProbeKey {
                            fund_code: fund_code.to_string(),
                            effective_date: date,
                        },
                        now,
                        message.clone(),
                    );
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                }
                return;
            }
            Err(SipNavSourceError::Configuration(message)) => {
                for (date, date_indices) in due {
                    let outcome = self.record_configuration(
                        ProbeKey {
                            fund_code: fund_code.to_string(),
                            effective_date: date,
                        },
                        now,
                        message.clone(),
                    );
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                }
                return;
            }
        };
        let records = match normalize_source_series(fund_code, source, now) {
            Ok(records) => records,
            Err(message) => {
                self.increment(|counters| counters.invalid_source += due.len() as u64);
                for (date, date_indices) in due {
                    let outcome = self.record_invalid(
                        ProbeKey {
                            fund_code: fund_code.to_string(),
                            effective_date: date,
                        },
                        now,
                        message.clone(),
                    );
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                }
                return;
            }
        };
        let writes = match self.store.archive_navs(&records) {
            Ok(writes) if writes.len() == records.len() => writes,
            Ok(_) => {
                self.increment(|counters| counters.storage_failures += due.len() as u64);
                let outcome = SipNavLookupOutcome::StorageFailure {
                    retryable: false,
                    message: "净值归档返回条数与输入不一致".to_string(),
                };
                for (_, date_indices) in due {
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                }
                return;
            }
            Err(error) => {
                self.increment(|counters| counters.storage_failures += due.len() as u64);
                let outcome = SipNavLookupOutcome::StorageFailure {
                    retryable: error.retryable,
                    message: error.message,
                };
                for (_, date_indices) in due {
                    for index in date_indices {
                        outcomes[index] = Some(outcome.clone());
                    }
                }
                return;
            }
        };
        let writes_by_date: HashMap<NaiveDate, &SipNavArchiveWrite> = records
            .iter()
            .zip(writes.iter())
            .map(|(record, write)| (record.nav_date, write))
            .collect();
        for (date, date_indices) in due {
            let key = ProbeKey {
                fund_code: fund_code.to_string(),
                effective_date: date,
            };
            let outcome = match resolve_source_rows(&records, date) {
                Some(observed) => match writes_by_date.get(&observed.nav_date) {
                    Some(SipNavArchiveWrite::Conflict { archived }) => {
                        self.increment(|counters| counters.source_conflicts += 1);
                        self.record_conflict(
                            key,
                            now,
                            observed.nav_date,
                            archived.unit_nav,
                            observed.unit_nav,
                        )
                    }
                    Some(write) => {
                        self.clear_probe(&key);
                        let nav = match write {
                            SipNavArchiveWrite::Unchanged { archived } => archived.clone(),
                            SipNavArchiveWrite::Inserted | SipNavArchiveWrite::Conflict { .. } => {
                                observed.clone()
                            }
                        };
                        SipNavLookupOutcome::Available {
                            nav,
                            archive_hit: false,
                        }
                    }
                    None => SipNavLookupOutcome::StorageFailure {
                        retryable: false,
                        message: "净值归档结果缺少对应日期".to_string(),
                    },
                },
                None => {
                    self.increment(|counters| counters.waiting += date_indices.len() as u64);
                    self.record_waiting(key, now, cross_border)
                }
            };
            for index in date_indices {
                outcomes[index] = Some(outcome.clone());
            }
        }
    }

    pub fn metrics(&self) -> SipNavMetricsSnapshot {
        let counters = self
            .counters
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default();
        let mut alerts: Vec<SipNavAlert> = self
            .probes
            .lock()
            .map(|probes| {
                probes
                    .iter()
                    .filter_map(|(key, state)| probe_alert(key, state))
                    .collect()
            })
            .unwrap_or_default();
        alerts.sort_by(|left, right| {
            left.fund_code
                .cmp(&right.fund_code)
                .then(left.effective_date.cmp(&right.effective_date))
        });
        SipNavMetricsSnapshot {
            upstream_fetches: counters.upstream_fetches,
            archive_hits: counters.archive_hits,
            probe_suppressed: counters.probe_suppressed,
            waiting: counters.waiting,
            retryable_failures: counters.retryable_failures,
            invalid_source: counters.invalid_source,
            source_conflicts: counters.source_conflicts,
            storage_failures: counters.storage_failures,
            calendar_cache_hits: counters.calendar_cache_hits,
            calendar_reloads: counters.calendar_reloads,
            alerts,
        }
    }

    fn cached_probe(&self, key: &ProbeKey, now: DateTime<Utc>) -> Option<SipNavLookupOutcome> {
        let state = self
            .probes
            .lock()
            .ok()?
            .get(key)
            .filter(|state| state.next_check_at > now)
            .cloned()?;
        Some(cached_probe_outcome(key, &state, now))
    }

    fn clear_probe(&self, key: &ProbeKey) {
        if let Ok(mut probes) = self.probes.lock() {
            probes.remove(key);
        }
    }

    fn record_waiting(
        &self,
        key: ProbeKey,
        now: DateTime<Utc>,
        cross_border: bool,
    ) -> SipNavLookupOutcome {
        let mut probes = self
            .probes
            .lock()
            .expect("SIP NAV probe state mutex poisoned");
        let state = probes.entry(key.clone()).or_insert_with(|| ProbeState {
            kind: CachedProbeKind::Waiting,
            next_check_at: now,
            waiting_probes: 0,
            failure_probes: 0,
            first_seen_at: now,
        });
        state.kind = CachedProbeKind::Waiting;
        state.waiting_probes = state.waiting_probes.saturating_add(1);
        state.failure_probes = 0;
        let delay = waiting_delay(cross_border, state.waiting_probes);
        state.next_check_at = now + Duration::seconds(delay);
        cached_probe_outcome(&key, state, now)
    }

    fn record_retryable(
        &self,
        key: ProbeKey,
        now: DateTime<Utc>,
        kind: SipExternalFailure,
        suggested_delay: Option<i64>,
    ) -> SipNavLookupOutcome {
        let mut probes = self
            .probes
            .lock()
            .expect("SIP NAV probe state mutex poisoned");
        let state = probes.entry(key.clone()).or_insert_with(|| ProbeState {
            kind: CachedProbeKind::Retryable(kind),
            next_check_at: now,
            waiting_probes: 0,
            failure_probes: 0,
            first_seen_at: now,
        });
        state.kind = CachedProbeKind::Retryable(kind);
        state.failure_probes = state.failure_probes.saturating_add(1);
        let delay = failure_delay(state.failure_probes)
            .max(suggested_delay.unwrap_or(0))
            .clamp(0, SIP_NAV_WAIT_MAX_SECONDS);
        state.next_check_at = now + Duration::seconds(delay);
        cached_probe_outcome(&key, state, now)
    }

    fn record_invalid(
        &self,
        key: ProbeKey,
        now: DateTime<Utc>,
        message: String,
    ) -> SipNavLookupOutcome {
        let mut probes = self
            .probes
            .lock()
            .expect("SIP NAV probe state mutex poisoned");
        let state = probes.entry(key.clone()).or_insert_with(|| ProbeState {
            kind: CachedProbeKind::InvalidSource(message.clone()),
            next_check_at: now,
            waiting_probes: 0,
            failure_probes: 0,
            first_seen_at: now,
        });
        state.kind = CachedProbeKind::InvalidSource(message);
        state.failure_probes = state.failure_probes.saturating_add(1);
        state.next_check_at = now + Duration::seconds(SIP_NAV_INVALID_SOURCE_COOLDOWN_SECONDS);
        cached_probe_outcome(&key, state, now)
    }

    fn record_conflict(
        &self,
        key: ProbeKey,
        now: DateTime<Utc>,
        nav_date: NaiveDate,
        archived_unit_nav: Decimal,
        observed_unit_nav: Decimal,
    ) -> SipNavLookupOutcome {
        let mut probes = self
            .probes
            .lock()
            .expect("SIP NAV probe state mutex poisoned");
        let state = probes.entry(key.clone()).or_insert_with(|| ProbeState {
            kind: CachedProbeKind::SourceConflict {
                nav_date,
                archived_unit_nav,
                observed_unit_nav,
            },
            next_check_at: now,
            waiting_probes: 0,
            failure_probes: 0,
            first_seen_at: now,
        });
        state.kind = CachedProbeKind::SourceConflict {
            nav_date,
            archived_unit_nav,
            observed_unit_nav,
        };
        state.failure_probes = state.failure_probes.saturating_add(1);
        state.next_check_at = now + Duration::seconds(SIP_NAV_INVALID_SOURCE_COOLDOWN_SECONDS);
        cached_probe_outcome(&key, state, now)
    }

    fn record_configuration(
        &self,
        key: ProbeKey,
        now: DateTime<Utc>,
        message: String,
    ) -> SipNavLookupOutcome {
        let mut probes = self
            .probes
            .lock()
            .expect("SIP NAV probe state mutex poisoned");
        let state = ProbeState {
            kind: CachedProbeKind::Configuration(message),
            next_check_at: now + Duration::seconds(SIP_NAV_CONFIGURATION_COOLDOWN_SECONDS),
            waiting_probes: 0,
            failure_probes: 1,
            first_seen_at: now,
        };
        probes.insert(key.clone(), state.clone());
        cached_probe_outcome(&key, &state, now)
    }

    fn increment(&self, operation: impl FnOnce(&mut MetricCounters)) {
        if let Ok(mut counters) = self.counters.lock() {
            operation(&mut counters);
        }
    }
}

fn valid_sip_fund_code(value: &str) -> bool {
    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// 生效日没有净值时，允许顺延到之后最近一个净值日的最大天数。
///
/// 生效日本身已由交易日历对齐到开市日，正常情况下顺延只会跨周末或数据晚到；
/// 超过这个距离更像是基金长期停牌或数据缺口，此时按"尚未披露"继续等待并告警，
/// 而不是拿一个明显不对应本期日期的净值入账。
pub const SIP_NAV_FORWARD_MAX_DAYS: i64 = 10;

fn within_forward_limit(nav_date: NaiveDate, effective_date: NaiveDate) -> bool {
    (nav_date - effective_date).num_days() <= SIP_NAV_FORWARD_MAX_DAYS
}

fn resolve_archive_window(
    window: &SipOfficialNavWindow,
    effective_date: NaiveDate,
) -> Option<SipOfficialNavRecord> {
    if let Some(exact) = window.exact.as_ref() {
        return Some(exact.clone());
    }
    if window.previous.is_some() {
        if let Some(next) = window
            .next
            .as_ref()
            .filter(|next| next.nav_date > effective_date)
            .filter(|next| within_forward_limit(next.nav_date, effective_date))
        {
            return Some(next.clone());
        }
    }
    None
}

fn resolve_source_rows(
    records: &[SipOfficialNavRecord],
    effective_date: NaiveDate,
) -> Option<SipOfficialNavRecord> {
    let index = records.partition_point(|record| record.nav_date < effective_date);
    if let Some(record) = records
        .get(index)
        .filter(|record| record.nav_date == effective_date)
    {
        return Some(record.clone());
    }
    if index > 0 {
        return records
            .get(index)
            .filter(|record| within_forward_limit(record.nav_date, effective_date))
            .cloned();
    }
    None
}

fn normalize_source_series(
    requested_code: &str,
    source: SipNavSourceSeries,
    fetched_at: DateTime<Utc>,
) -> Result<Vec<SipOfficialNavRecord>, String> {
    if source.fund_code != requested_code {
        return Err(format!(
            "基金代码不匹配：请求 {requested_code}，来源返回 {}",
            source.fund_code
        ));
    }
    if source.source_name.trim().is_empty() || source.source_name.chars().count() > 64 {
        return Err("来源名称不能为空且最多 64 个字符".to_string());
    }
    if source.source_ref.trim().is_empty() || source.source_ref.chars().count() > 255 {
        return Err("来源引用不能为空且最多 255 个字符".to_string());
    }
    let mut by_date: BTreeMap<NaiveDate, Decimal> = BTreeMap::new();
    for nav in source.navs {
        let date = NaiveDate::parse_from_str(&nav.day, "%Y-%m-%d")
            .map_err(|_| format!("净值日期无效：{}", nav.day))?;
        if nav.value <= Decimal::ZERO {
            return Err(format!("{date} 的单位净值必须大于零"));
        }
        if let Some(existing) = by_date.insert(date, nav.value) {
            if existing != nav.value {
                return Err(format!("{date} 出现冲突的单位净值"));
            }
        }
    }
    Ok(by_date
        .into_iter()
        .map(|(nav_date, unit_nav)| SipOfficialNavRecord {
            fund_code: requested_code.to_string(),
            nav_date,
            unit_nav,
            source_name: source.source_name.clone(),
            source_ref: source.source_ref.clone(),
            fetched_at,
        })
        .collect())
}

fn waiting_delay(cross_border: bool, probes: u32) -> i64 {
    let base = if cross_border {
        SIP_NAV_QDII_WAIT_BASE_SECONDS
    } else {
        SIP_NAV_DOMESTIC_WAIT_BASE_SECONDS
    };
    let exponent = probes.saturating_sub(1).min(20);
    let multiplier = 1_i64
        .checked_shl(exponent)
        .unwrap_or(SIP_NAV_WAIT_MAX_SECONDS);
    base.saturating_mul(multiplier)
        .min(SIP_NAV_WAIT_RETRY_CAP_SECONDS)
}

fn failure_delay(failures: u32) -> i64 {
    let exponent = failures.saturating_sub(1).min(20);
    let multiplier = 1_i64
        .checked_shl(exponent)
        .unwrap_or(SIP_NAV_FAILURE_MAX_SECONDS);
    SIP_NAV_FAILURE_BASE_SECONDS
        .saturating_mul(multiplier)
        .min(SIP_NAV_FAILURE_MAX_SECONDS)
}

fn probe_alert(key: &ProbeKey, state: &ProbeState) -> Option<SipNavAlert> {
    let probes = state.waiting_probes.max(state.failure_probes);
    let long_time =
        state.next_check_at - state.first_seen_at >= Duration::seconds(SIP_NAV_LONG_WAIT_SECONDS);
    if probes < SIP_NAV_LONG_WAIT_PROBES && !long_time {
        return None;
    }
    Some(SipNavAlert {
        fund_code: key.fund_code.clone(),
        effective_date: key.effective_date,
        reason: match &state.kind {
            CachedProbeKind::Waiting => "waiting_for_nav",
            CachedProbeKind::Retryable(_) => "retryable_external",
            CachedProbeKind::InvalidSource(_) => "invalid_source_data",
            CachedProbeKind::Configuration(_) => "source_configuration",
            CachedProbeKind::SourceConflict { .. } => "source_conflict",
        }
        .to_string(),
        consecutive_probes: probes,
        first_seen_at: state.first_seen_at,
        next_check_at: state.next_check_at,
    })
}

fn cached_probe_outcome(
    key: &ProbeKey,
    state: &ProbeState,
    now: DateTime<Utc>,
) -> SipNavLookupOutcome {
    let retry_after_seconds = (state.next_check_at - now).num_seconds().max(0);
    let alert = probe_alert(key, state);
    match &state.kind {
        CachedProbeKind::Waiting => SipNavLookupOutcome::WaitingForNav {
            effective_date: key.effective_date,
            retry_after_seconds,
            next_check_at: state.next_check_at,
            alert,
        },
        CachedProbeKind::Retryable(kind) => SipNavLookupOutcome::RetryableFailure {
            kind: *kind,
            retry_after_seconds,
            next_check_at: state.next_check_at,
            alert,
        },
        CachedProbeKind::InvalidSource(message) => SipNavLookupOutcome::InvalidSourceData {
            message: message.clone(),
            retry_after_seconds,
            next_check_at: state.next_check_at,
            alert,
        },
        CachedProbeKind::Configuration(message) => {
            SipNavLookupOutcome::InvalidSourceConfiguration {
                message: message.clone(),
                retry_after_seconds,
                next_check_at: state.next_check_at,
                alert,
            }
        }
        CachedProbeKind::SourceConflict {
            nav_date,
            archived_unit_nav,
            observed_unit_nav,
        } => SipNavLookupOutcome::SourceConflict {
            nav_date: *nav_date,
            archived_unit_nav: *archived_unit_nav,
            observed_unit_nav: *observed_unit_nav,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::routing::get;
    use axum::{Json, Router};
    use funddesk_core::sources::Sources;
    use serde_json::json;
    use std::str::FromStr;
    use tokio::net::TcpListener;

    async fn serve(app: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        format!("http://{address}")
    }

    fn market(base: &str) -> MarketClient {
        let mut sources = Sources::default();
        sources.eastmoney.fund_api = base.to_string();
        sources.eastmoney.fund = base.to_string();
        MarketClient::with_sources(sources).unwrap()
    }

    #[test]
    fn exchange_calendar_source_covers_registered_years_only() {
        let source = ChinaExchangeCalendarSource::bundled_only();
        let series = source
            .calendar_for(SipCalendarSourceRequest {
                fund_code: "000001".to_string(),
                date: NaiveDate::from_ymd_opt(2027, 2, 8).unwrap(),
                cross_border: false,
            })
            .unwrap()
            .expect("2027 已登记交易日历");
        assert_eq!(
            series.valid_from,
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
        );
        assert_eq!(
            series.valid_through,
            NaiveDate::from_ymd_opt(2027, 12, 31).unwrap()
        );
        assert_eq!(series.calendar.version, 2027_0101);
        // 春节 2/5（周五）至 2/13（周六）：工作日全部休市
        for day in [5, 8, 9, 10, 11, 12] {
            assert!(
                series
                    .calendar
                    .closed_dates
                    .contains(&NaiveDate::from_ymd_opt(2027, 2, day).unwrap()),
                "2027-02-{day} 应为休市日"
            );
        }
        assert!(series
            .calendar
            .is_open(NaiveDate::from_ymd_opt(2027, 2, 15).unwrap()));
        // 2026 行为保持不变
        let series_2026 = source
            .calendar_for(SipCalendarSourceRequest {
                fund_code: "000001".to_string(),
                date: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                cross_border: false,
            })
            .unwrap()
            .expect("2026 已登记交易日历");
        assert_eq!(series_2026.calendar.version, 2026_0101);
        assert!(series_2026
            .calendar
            .closed_dates
            .contains(&NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()));
        // 未登记年份不猜
        assert!(source
            .calendar_for(SipCalendarSourceRequest {
                fund_code: "000001".to_string(),
                date: NaiveDate::from_ymd_opt(2028, 1, 4).unwrap(),
                cross_border: false,
            })
            .unwrap()
            .is_none());
    }

    #[test]
    fn calendar_source_uses_runtime_installed_holiday_dates() {
        let dates: Vec<NaiveDate> = ["2097-05-01", "2097-10-01"]
            .iter()
            .map(|text| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap())
            .collect();
        funddesk_core::clock::install_exchange_holiday_calendar(2097, &dates).unwrap();
        let source = ChinaExchangeCalendarSource::bundled_only();
        let series = source
            .calendar_for(SipCalendarSourceRequest {
                fund_code: "000001".to_string(),
                date: dates[0],
                cross_border: false,
            })
            .unwrap()
            .expect("自动获取的年份应可生成日历");
        assert_eq!(series.calendar.version, 2097_0101);
        assert!(!series.calendar.is_open(dates[0]));
        assert!(!series.calendar.is_open(dates[1]));
        assert!(series
            .calendar
            .is_open(NaiveDate::from_ymd_opt(2097, 5, 6).unwrap()));
        assert_eq!(series.calendar.closed_dates.len(), 2);
    }

    #[test]
    fn forward_nav_fallback_is_capped_at_ten_days() {
        let effective = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let record = |nav_date: NaiveDate, unit_nav: &str| SipOfficialNavRecord {
            fund_code: "000001".to_string(),
            nav_date,
            unit_nav: Decimal::from_str(unit_nav).unwrap(),
            source_name: "官方测试源".to_string(),
            source_ref: "fixture:000001".to_string(),
            fetched_at: Utc::now(),
        };
        let previous = record(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap(), "1.0000");
        let window = |next_date: NaiveDate| SipOfficialNavWindow {
            exact: None,
            previous: Some(previous.clone()),
            next: Some(record(next_date, "1.2345")),
        };

        // 3 天后（跨周末/节假日）仍可顺延
        let near = window(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        assert_eq!(
            resolve_archive_window(&near, effective).map(|nav| nav.nav_date),
            Some(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap())
        );
        // 恰好 10 天仍可顺延
        let edge = window(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap());
        assert!(resolve_archive_window(&edge, effective).is_some());
        // 11 天起视为尚未披露，继续等待并告警
        let far = window(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap());
        assert!(resolve_archive_window(&far, effective).is_none());

        let rows = vec![
            record(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap(), "1.0000"),
            record(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap(), "1.2345"),
        ];
        assert!(resolve_source_rows(&rows, effective).is_none());
        let rows = vec![
            record(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap(), "1.0000"),
            record(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(), "1.2345"),
        ];
        assert_eq!(
            resolve_source_rows(&rows, effective).map(|nav| nav.nav_date),
            Some(NaiveDate::from_ymd_opt(2026, 12, 21).unwrap())
        );
        // 精确命中不受距离限制影响
        let exact_rows = vec![record(effective, "1.1111")];
        assert_eq!(
            resolve_source_rows(&exact_rows, effective).map(|nav| nav.unit_nav),
            Some(Decimal::from_str("1.1111").unwrap())
        );
    }

    #[test]
    fn waiting_delay_is_capped_at_one_hour() {
        assert_eq!(waiting_delay(false, 1), SIP_NAV_DOMESTIC_WAIT_BASE_SECONDS);
        assert_eq!(
            waiting_delay(false, 2),
            SIP_NAV_DOMESTIC_WAIT_BASE_SECONDS * 2
        );
        assert_eq!(
            waiting_delay(false, 4),
            SIP_NAV_DOMESTIC_WAIT_BASE_SECONDS * 8
        );
        for probes in 1..=20 {
            assert!(
                waiting_delay(false, probes) <= SIP_NAV_WAIT_RETRY_CAP_SECONDS,
                "domestic probes={probes}"
            );
            assert!(
                waiting_delay(true, probes) <= SIP_NAV_WAIT_RETRY_CAP_SECONDS,
                "qdii probes={probes}"
            );
        }
        assert_eq!(waiting_delay(false, 4), 40 * 60);
        assert_eq!(waiting_delay(false, 5), SIP_NAV_WAIT_RETRY_CAP_SECONDS);
        assert_eq!(waiting_delay(false, 12), SIP_NAV_WAIT_RETRY_CAP_SECONDS);
        assert_eq!(waiting_delay(true, 1), SIP_NAV_QDII_WAIT_BASE_SECONDS);
        assert_eq!(waiting_delay(true, 2), SIP_NAV_WAIT_RETRY_CAP_SECONDS);
        assert_eq!(waiting_delay(true, 9), SIP_NAV_WAIT_RETRY_CAP_SECONDS);
    }

    #[tokio::test]
    async fn market_source_maps_server_and_rate_limit_status_to_retryable_failures() {
        let base = serve(Router::new().route(
            "/{*path}",
            get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        ))
        .await;
        let source = MarketSipNavSource::new(market(&base));
        let error = source
            .fetch_history(SipNavSourceRequest {
                fund_code: "910101".to_string(),
                cross_border: false,
            })
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            SipNavSourceError::Retryable {
                kind: SipExternalFailure::ServerError,
                ..
            }
        ));

        let base =
            serve(Router::new().route("/{*path}", get(|| async { StatusCode::TOO_MANY_REQUESTS })))
                .await;
        let source = MarketSipNavSource::new(market(&base));
        let error = source
            .fetch_history(SipNavSourceRequest {
                fund_code: "910102".to_string(),
                cross_border: false,
            })
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            SipNavSourceError::Retryable {
                kind: SipExternalFailure::RateLimited,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn market_source_keeps_exact_code_and_unit_nav_from_official_payload() {
        let base = serve(Router::new().route(
            "/{*path}",
            get(|| async {
                Json(json!({
                    "Data": {
                        "FundType": "001",
                        "LSJZList": [{
                            "FSRQ": "2026-12-18",
                            "DWJZ": "1.2345",
                            "LJJZ": "9.8765",
                            "JZZZL": "3.21"
                        }]
                    }
                }))
            }),
        ))
        .await;
        let source = MarketSipNavSource::new(market(&base));
        let series = source
            .fetch_history(SipNavSourceRequest {
                fund_code: "910103".to_string(),
                cross_border: false,
            })
            .await
            .unwrap();
        assert_eq!(series.fund_code, "910103");
        assert_eq!(series.navs.len(), 1);
        assert_eq!(series.navs[0].value, Decimal::from_str("1.2345").unwrap());
        assert_eq!(
            series.navs[0].cumulative_value,
            Some(Decimal::from_str("9.8765").unwrap())
        );
        assert_eq!(series.source_ref, "eastmoney.lsjz:910103");
    }

    #[tokio::test]
    async fn market_source_marks_malformed_payload_as_invalid_data() {
        let base =
            serve(Router::new().route("/{*path}", get(|| async { "not-json-or-script" }))).await;
        let source = MarketSipNavSource::new(market(&base));
        let error = source
            .fetch_history(SipNavSourceRequest {
                fund_code: "910104".to_string(),
                cross_border: false,
            })
            .await
            .unwrap_err();
        assert!(matches!(error, SipNavSourceError::InvalidData(_)));
    }
}
