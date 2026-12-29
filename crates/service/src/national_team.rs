//! 国家队（汇金重仓宽基 ETF）净申购估算。
//!
//! 交易所不披露国家队账户的每日买卖金额，这里用公开的 ETF 每日份额变化 × 单位净值
//! 做近似估算：份额数据来自上交所（可按日期回溯）与深交所（仅最新快照，需要每日留存），
//! 净值来自天天基金历史净值接口。结果只是“汇金重仓样本 ETF 的净申购估算”，
//! 不代表国家队实际买卖金额。

use chrono::{DateTime, NaiveDate, Utc};
use funddesk_core::cache::{now_seconds, ResearchCache};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const SSE_QUERY_URL: &str = "https://query.sse.com.cn/commonQuery.do";
const SSE_SQL_ID: &str = "COMMON_SSE_ZQPZ_ETFZL_XXPL_ETFGM_SEARCH_L";
const SSE_REFERER: &str = "https://www.sse.com.cn/";
const SZSE_LIST_URL: &str = "https://fund.szse.cn/api/report/ShowReport/data";
const SZSE_REFERER: &str = "https://www.szse.cn/";
const NAV_URL: &str = "https://api.fund.eastmoney.com/f10/lsjz";
const NAV_REFERER: &str = "https://fundf10.eastmoney.com/";
const USER_AGENT: &str = "Mozilla/5.0 (compatible; FundDesk national team estimator)";
const FETCH_TIMEOUT: Duration = Duration::from_secs(20);
const FETCH_CONCURRENCY: usize = 4;

/// 趋势展示的交易日数量（含计算首日涨跌所需的 1 个前置交易日）。
pub const TREND_TRADING_DAYS: usize = 60;
const REQUIRED_TRADING_DAYS: usize = TREND_TRADING_DAYS + 1;
/// 视图缓存：数据已覆盖最新交易日时缓存 6 小时；等当日份额/净值发布时 5 分钟重试一次。
const VIEW_TTL_SETTLED_SECONDS: f64 = 6.0 * 3600.0;
const VIEW_TTL_PENDING_SECONDS: f64 = 5.0 * 60.0;
/// 最新交易日份额一般在收盘后（约 17:00 之后）才发布，此前视为“当日待发布”。
const SHARES_PUBLISH_MINUTE: i64 = 17 * 60;
const VIEW_CACHE_KEY: &str = "national-team-view-v1";
const STORE_FILE_NAME: &str = "national-team-shares-v1.json";
const STORE_VERSION: u32 = 1;
/// 东方财富历史净值单页最多返回 20 条。
const NAV_PAGE_SIZE: usize = 20;
const NAV_MAX_PAGES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchange {
    Sse,
    Szse,
}

impl Exchange {
    pub fn as_str(self) -> &'static str {
        match self {
            Exchange::Sse => "sh",
            Exchange::Szse => "sz",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SampleFund {
    pub code: &'static str,
    pub name: &'static str,
    pub index: &'static str,
    pub exchange: Exchange,
}

/// 汇金重仓的 23 只宽基 ETF（中泰证券按 2025 年中报/年报整理的口径，2026 年 12 月媒体沿用）。
/// 沪市 15 只份额可按日回溯；深市 8 只交易所只提供最新快照。
pub const SAMPLE_FUNDS: &[SampleFund] = &[
    SampleFund {
        code: "510300",
        name: "华泰柏瑞沪深300ETF",
        index: "沪深300",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "510310",
        name: "易方达沪深300ETF",
        index: "沪深300",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "510330",
        name: "华夏沪深300ETF",
        index: "沪深300",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "159919",
        name: "嘉实沪深300ETF",
        index: "沪深300",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "510050",
        name: "华夏上证50ETF",
        index: "上证50",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "510500",
        name: "南方中证500ETF",
        index: "中证500",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "512100",
        name: "南方中证1000ETF",
        index: "中证1000",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "159915",
        name: "易方达创业板ETF",
        index: "创业板指",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "159845",
        name: "华夏中证1000ETF",
        index: "中证1000",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "560010",
        name: "广发中证1000ETF",
        index: "中证1000",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "588080",
        name: "易方达上证科创板50ETF",
        index: "科创50",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "510180",
        name: "华安上证180ETF",
        index: "上证180",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "159629",
        name: "富国中证1000ETF",
        index: "中证1000",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "512500",
        name: "华夏中证500ETF",
        index: "中证500",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "159922",
        name: "嘉实中证500ETF",
        index: "中证500",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "510230",
        name: "国泰上证180金融ETF",
        index: "180金融",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "159901",
        name: "易方达深证100ETF",
        index: "深证100",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "159952",
        name: "广发创业板ETF",
        index: "创业板指",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "515800",
        name: "汇添富中证800ETF",
        index: "中证800",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "588050",
        name: "工银上证科创板50ETF",
        index: "科创50",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "159977",
        name: "天弘创业板ETF",
        index: "创业板指",
        exchange: Exchange::Szse,
    },
    SampleFund {
        code: "560050",
        name: "汇添富MSCI中国A50ETF",
        index: "MSCI中国A50",
        exchange: Exchange::Sse,
    },
    SampleFund {
        code: "510100",
        name: "易方达上证50ETF",
        index: "上证50",
        exchange: Exchange::Sse,
    },
];

pub fn sample_fund(code: &str) -> Option<&'static SampleFund> {
    SAMPLE_FUNDS.iter().find(|fund| fund.code == code)
}

/// 持久化的份额与净值底表：份额单位万份，净值单位元/份，均按交易日字符串索引。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharesStore {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub shares: BTreeMap<String, BTreeMap<String, f64>>,
    #[serde(default)]
    pub navs: BTreeMap<String, BTreeMap<String, f64>>,
    #[serde(default)]
    pub szse_snapshot_day: Option<String>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NationalTeamDay {
    pub day: String,
    /// 样本 ETF 当日净申购估算合计（元）。
    pub net_inflow: f64,
    /// 当日参与计算的样本数（需要当日与前一交易日份额、当日净值齐全）。
    pub fund_count: usize,
    /// 是否 23 只样本全部参与计算。
    pub complete: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NationalTeamFund {
    pub code: String,
    pub name: String,
    pub index: String,
    pub exchange: String,
    /// 最新交易日份额（万份）。
    pub shares: Option<f64>,
    /// 较前一交易日份额变动（万份）。
    pub share_delta: Option<f64>,
    /// 最新交易日单位净值（元/份）。
    pub nav: Option<f64>,
    /// 当日净申购估算（元）。
    pub net_inflow: Option<f64>,
    /// 近 5 个交易日净申购估算合计（元）。
    pub five_day: Option<f64>,
    /// 近 20 个交易日净申购估算合计（元）。
    pub twenty_day: Option<f64>,
    /// 数据覆盖起始日：深市 ETF 自接入日起才有逐日份额。
    pub first_day: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NationalTeamView {
    /// 最新有数据的交易日。
    pub as_of: Option<String>,
    /// 最新有数据的交易日是否已经完整覆盖 23 只样本。
    pub complete: bool,
    /// 最新交易日（按交易日历推算）的份额/净值尚未发布。
    pub pending: bool,
    pub updated_at: String,
    pub sample_count: usize,
    pub covered_count: usize,
    pub latest: Option<NationalTeamDay>,
    pub five_day: Option<f64>,
    pub twenty_day: Option<f64>,
    pub sixty_day: Option<f64>,
    pub trend: Vec<NationalTeamDay>,
    pub funds: Vec<NationalTeamFund>,
    pub sources: Vec<String>,
    pub notes: Vec<String>,
    pub errors: Vec<String>,
}

impl NationalTeamView {
    pub fn as_of_is_settled(&self, latest_trading_day: &str) -> bool {
        self.as_of.as_deref() == Some(latest_trading_day) && !self.pending
    }
}

fn build_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(FETCH_TIMEOUT)
                .user_agent(USER_AGENT)
                .build()
                .map_err(|error| format!("创建请求客户端失败：{error}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// 份额底表与视图缓存同在数据目录：`<data_dir>/national-team-shares-v1.json`。
/// 缓存根目录为 `<data_dir>/research-v1`，因此放在它的上一级，避免被“清理无用缓存”误删。
pub fn store_path(cache: &ResearchCache) -> PathBuf {
    cache
        .root()
        .parent()
        .map(|parent| parent.join(STORE_FILE_NAME))
        .unwrap_or_else(|| cache.root().join(STORE_FILE_NAME))
}

fn load_store(path: &PathBuf) -> SharesStore {
    let Ok(data) = std::fs::read(path) else {
        return SharesStore::default();
    };
    serde_json::from_slice::<SharesStore>(&data)
        .map(|mut store| {
            store.version = STORE_VERSION;
            store
        })
        .unwrap_or_default()
}

fn save_store(path: &PathBuf, store: &SharesStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("创建数据目录失败：{error}"))?;
    }
    let bytes =
        serde_json::to_vec(store).map_err(|error| format!("序列化份额底表失败：{error}"))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let temp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), nanos));
    std::fs::write(&temp, bytes).map_err(|error| format!("写入份额底表失败：{error}"))?;
    std::fs::rename(&temp, path).map_err(|error| format!("替换份额底表失败：{error}"))
}

/// 从 `now` 向前取 `count` 个交易日（升序，最后一个是 `latest_trading_day(now)`）。
pub fn recent_trading_days(now: DateTime<Utc>, count: usize) -> Vec<String> {
    if count == 0 {
        return Vec::new();
    }
    let latest = funddesk_core::clock::latest_trading_day(now);
    let mut days = vec![latest.clone()];
    let mut date = NaiveDate::parse_from_str(&latest, "%Y-%m-%d").ok();
    while days.len() < count {
        let Some(current) = date else { break };
        let Some(noon) = current.and_hms_opt(12, 0, 0) else {
            break;
        };
        let previous = funddesk_core::clock::previous_trading_day(
            DateTime::<Utc>::from_naive_utc_and_offset(noon, Utc),
        );
        let Ok(parsed) = NaiveDate::parse_from_str(&previous, "%Y-%m-%d") else {
            break;
        };
        if parsed >= current {
            break;
        }
        days.push(previous);
        date = Some(parsed);
    }
    days.reverse();
    days
}

fn parse_number(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Number(number) => number.as_f64(),
        serde_json::Value::String(text) => text.replace(',', "").trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|number| number.is_finite())
}

/// 解析上交所 ETF 规模查询结果：返回 代码 -> 份额（万份），只保留样本内代码。
pub fn parse_sse_shares(value: &serde_json::Value) -> BTreeMap<String, f64> {
    let mut result = BTreeMap::new();
    let rows = value
        .pointer("/pageHelp/data")
        .and_then(|rows| rows.as_array())
        .cloned()
        .unwrap_or_default();
    for row in rows {
        let code = row
            .get("SEC_CODE")
            .and_then(|item| item.as_str())
            .unwrap_or("");
        if sample_fund(code).is_none() {
            continue;
        }
        let Some(shares) = row.get("TOT_VOL").and_then(parse_number) else {
            continue;
        };
        if shares >= 0.0 {
            result.insert(code.to_string(), shares);
        }
    }
    result
}

/// 深交所「基金列表」单页解析结果：（数据日期、总页数、该页样本份额 万份）。
pub type SzsePage = (Option<String>, usize, BTreeMap<String, f64>);

/// 解析深交所「基金列表」单页：返回（数据日期、总页数、该页样本份额 万份）。
pub fn parse_szse_page(value: &serde_json::Value) -> Result<SzsePage, String> {
    let entry = value
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| "深交所返回格式异常".to_string())?;
    let day = entry
        .pointer("/metadata/subname")
        .and_then(|item| item.as_str())
        .map(|text| text.trim().to_string())
        .filter(|text| NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok());
    let page_count = entry
        .pointer("/metadata/pagecount")
        .and_then(parse_number)
        .map(|value| value.max(1.0) as usize)
        .unwrap_or(1);
    let mut shares = BTreeMap::new();
    for row in entry
        .get("data")
        .and_then(|rows| rows.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[])
    {
        let Some(key) = row.get("sys_key").and_then(|item| item.as_str()) else {
            continue;
        };
        let Some(code) = extract_szse_code(key) else {
            continue;
        };
        if sample_fund(code).is_none() {
            continue;
        }
        let Some(amount) = row.get("dqgm").and_then(parse_number) else {
            continue;
        };
        if amount >= 0.0 {
            shares.insert(code.to_string(), amount);
        }
    }
    Ok((day, page_count, shares))
}

fn extract_szse_code(key: &str) -> Option<&str> {
    let start = key.find("code=")? + "code=".len();
    let candidate = key.get(start..start + 6)?;
    if candidate
        .chars()
        .all(|character| character.is_ascii_digit())
    {
        Some(candidate)
    } else {
        None
    }
}

/// 解析天天基金历史净值：返回 日期 -> 单位净值。
pub fn parse_nav_history(value: &serde_json::Value) -> BTreeMap<String, f64> {
    let mut result = BTreeMap::new();
    let rows = value
        .pointer("/Data/LSJZList")
        .and_then(|rows| rows.as_array())
        .cloned()
        .unwrap_or_default();
    for row in rows {
        let day = row.get("FSRQ").and_then(|item| item.as_str()).unwrap_or("");
        if NaiveDate::parse_from_str(day, "%Y-%m-%d").is_err() {
            continue;
        }
        if let Some(nav) = row.get("DWJZ").and_then(parse_number) {
            if nav > 0.0 {
                result.insert(day.to_string(), nav);
            }
        }
    }
    result
}

fn nav_on<'a>(navs: &'a BTreeMap<String, f64>, day: &str) -> Option<(&'a String, f64)> {
    if let Some(value) = navs.get(day) {
        return Some((navs.get_key_value(day)?.0, *value));
    }
    navs.range(..=day.to_string())
        .next_back()
        .map(|(key, value)| (key, *value))
}

/// 用份额底表计算视图（纯函数，便于测试）。`days` 为升序交易日（最后一个是 `latest_trading_day`）。
pub fn compute_view(
    store: &SharesStore,
    days: &[String],
    latest_trading_day: &str,
    updated_at: String,
    errors: Vec<String>,
) -> NationalTeamView {
    let available: Vec<&String> = days
        .iter()
        .filter(|day| {
            store
                .shares
                .get(*day)
                .is_some_and(|row| SAMPLE_FUNDS.iter().any(|fund| row.contains_key(fund.code)))
        })
        .collect();

    // 逐日、逐样本计算净申购估算；同时记录每只样本每日金额用于 5/20 日累计。
    let mut per_day_funds: Vec<(String, Vec<(usize, f64)>)> = Vec::new();
    let mut trend: Vec<NationalTeamDay> = Vec::new();
    for window in available.windows(2) {
        let prev_day = window[0];
        let day = window[1];
        let prev_row = &store.shares[prev_day];
        let row = &store.shares[day];
        let mut amounts: Vec<(usize, f64)> = Vec::new();
        let mut total = 0.0;
        for (index, fund) in SAMPLE_FUNDS.iter().enumerate() {
            let (Some(current), Some(previous)) = (row.get(fund.code), prev_row.get(fund.code))
            else {
                continue;
            };
            let navs = store.navs.get(fund.code);
            let Some(nav) = navs
                .and_then(|map| nav_on(map, day))
                .map(|(_, value)| value)
            else {
                continue;
            };
            let delta = current - previous;
            let amount = delta * 10_000.0 * nav;
            amounts.push((index, amount));
            total += amount;
        }
        if amounts.is_empty() {
            continue;
        }
        let fund_count = amounts.len();
        per_day_funds.push((day.clone(), amounts));
        trend.push(NationalTeamDay {
            day: day.clone(),
            net_inflow: total,
            fund_count,
            complete: fund_count == SAMPLE_FUNDS.len(),
        });
    }

    let latest = trend.last().cloned();
    let sum_recent = |count: usize| -> Option<f64> {
        if trend.is_empty() {
            return None;
        }
        let start = trend.len().saturating_sub(count);
        Some(trend[start..].iter().map(|item| item.net_inflow).sum())
    };
    let five_day = sum_recent(5);
    let twenty_day = sum_recent(20);
    let sixty_day = sum_recent(TREND_TRADING_DAYS);

    let latest_day = latest.as_ref().map(|item| item.day.clone());
    let previous_day = latest_day.as_ref().and_then(|day| {
        if !per_day_funds.iter().any(|(candidate, _)| candidate == day) {
            return None;
        }
        let position = available.iter().position(|item| *item == day)?;
        position
            .checked_sub(1)
            .and_then(|index| available.get(index).map(|item| (*item).clone()))
    });

    let mut funds: Vec<NationalTeamFund> = SAMPLE_FUNDS
        .iter()
        .enumerate()
        .map(|(index, fund)| {
            let first_day = store
                .shares
                .iter()
                .find(|(_, row)| row.contains_key(fund.code))
                .map(|(day, _)| day.clone());
            let shares = latest_day
                .as_ref()
                .and_then(|day| store.shares.get(day))
                .and_then(|row| row.get(fund.code))
                .copied();
            let share_delta = match (&latest_day, &previous_day, shares) {
                (Some(day), Some(prev), Some(current)) => store
                    .shares
                    .get(prev)
                    .and_then(|row| row.get(fund.code))
                    .filter(|_| {
                        store
                            .shares
                            .get(day)
                            .is_some_and(|row| row.contains_key(fund.code))
                    })
                    .map(|previous| current - previous),
                _ => None,
            };
            let nav = latest_day
                .as_ref()
                .and_then(|day| store.navs.get(fund.code).and_then(|map| nav_on(map, day)))
                .map(|(_, value)| value);
            let day_amount = latest_day.as_ref().and_then(|day| {
                per_day_funds
                    .iter()
                    .rev()
                    .find(|(candidate, _)| candidate == day)
                    .and_then(|(_, amounts)| {
                        amounts
                            .iter()
                            .find(|(position, _)| *position == index)
                            .map(|(_, amount)| *amount)
                    })
            });
            let window_sum = |count: usize| -> Option<f64> {
                if per_day_funds.is_empty() {
                    return None;
                }
                let start = per_day_funds.len().saturating_sub(count);
                let mut found = false;
                let mut total = 0.0;
                for (_, amounts) in &per_day_funds[start..] {
                    if let Some((_, amount)) =
                        amounts.iter().find(|(position, _)| *position == index)
                    {
                        total += amount;
                        found = true;
                    }
                }
                found.then_some(total)
            };
            NationalTeamFund {
                code: fund.code.to_string(),
                name: fund.name.to_string(),
                index: fund.index.to_string(),
                exchange: fund.exchange.as_str().to_string(),
                shares,
                share_delta,
                nav,
                net_inflow: day_amount,
                five_day: window_sum(5),
                twenty_day: window_sum(20),
                first_day,
            }
        })
        .collect();
    funds.sort_by(|left, right| {
        let left_amount = left.net_inflow.map(f64::abs).unwrap_or(-1.0);
        let right_amount = right.net_inflow.map(f64::abs).unwrap_or(-1.0);
        right_amount
            .partial_cmp(&left_amount)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let covered_count = latest.as_ref().map(|item| item.fund_count).unwrap_or(0);
    let complete = covered_count == SAMPLE_FUNDS.len();
    let pending = latest
        .as_ref()
        .map(|item| item.day.as_str() != latest_trading_day)
        .unwrap_or(true);

    let mut notes = vec![
        "估算口径：样本 ETF 当日份额变动（万份）× 10,000 × 当日单位净值，合计为净申购估算金额；不代表国家队实际买卖金额。".to_string(),
        "份额来自上交所（可按日回溯 60 个交易日）与深交所（仅最新快照，接入后逐日留存）；净值来自天天基金。".to_string(),
    ];
    if funds.iter().any(|fund| fund.exchange == "sz") {
        notes.push(
            "深市 8 只样本 ETF 自接入日起才有逐日份额，此前历史交易日按当时可得样本计算（见每日样本数）。"
                .to_string(),
        );
    }
    if per_day_funds
        .iter()
        .any(|(_, amounts)| amounts.len() < SAMPLE_FUNDS.len())
    {
        notes.push("样本不满 23 只的交易日只汇总已有样本，不与完整样本直接可比。".to_string());
    }

    NationalTeamView {
        as_of: latest_day,
        complete,
        pending,
        updated_at,
        sample_count: SAMPLE_FUNDS.len(),
        covered_count,
        latest,
        five_day,
        twenty_day,
        sixty_day,
        trend,
        funds,
        sources: vec![
            "上海证券交易所 ETF 份额（日度）".to_string(),
            "深圳证券交易所 基金列表（最新份额）".to_string(),
            "天天基金 历史单位净值".to_string(),
        ],
        notes,
        errors,
    }
}

fn view_ttl_seconds(view: &NationalTeamView, now: DateTime<Utc>) -> f64 {
    let latest = funddesk_core::clock::latest_trading_day(now);
    let minute = funddesk_core::clock::minutes_of_day(now);
    if view.as_of_is_settled(&latest) && minute >= SHARES_PUBLISH_MINUTE {
        VIEW_TTL_SETTLED_SECONDS
    } else {
        VIEW_TTL_PENDING_SECONDS
    }
}

async fn map_concurrent<F, Fut, T>(limit: usize, jobs: Vec<F>) -> Vec<Result<T, String>>
where
    F: FnOnce(reqwest::Client) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<T, String>> + Send + 'static,
    T: Send + 'static,
{
    let Ok(client) = http_client().cloned() else {
        return jobs
            .into_iter()
            .map(|_| Err("创建请求客户端失败".to_string()))
            .collect();
    };
    let semaphore = Arc::new(tokio::sync::Semaphore::new(limit.max(1)));
    let mut handles = Vec::with_capacity(jobs.len());
    for job in jobs {
        let permit = semaphore.clone();
        let request_client = client.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = permit.acquire_owned().await else {
                return Err("并发控制失败".to_string());
            };
            job(request_client).await
        }));
    }
    let mut output = Vec::with_capacity(handles.len());
    for handle in handles {
        output.push(match handle.await {
            Ok(result) => result,
            Err(error) => Err(format!("请求任务异常：{error}")),
        });
    }
    output
}

async fn fetch_sse_day(
    client: reqwest::Client,
    day: String,
) -> Result<(String, BTreeMap<String, f64>), String> {
    let response = client
        .get(SSE_QUERY_URL)
        .header(reqwest::header::REFERER, SSE_REFERER)
        .query(&[
            ("sqlId", SSE_SQL_ID),
            ("STAT_DATE", day.as_str()),
            ("isPagination", "true"),
            ("pageHelp.pageSize", "3000"),
            ("pageHelp.pageNo", "1"),
            ("pageHelp.beginPage", "1"),
            ("pageHelp.cacheSize", "1"),
            ("pageHelp.endPage", "1"),
        ])
        .send()
        .await
        .map_err(|error| format!("上交所请求失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("上交所返回 HTTP {status}"));
    }
    let value: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("上交所响应解析失败：{error}"))?;
    Ok((day, parse_sse_shares(&value)))
}

async fn fetch_szse_page(client: reqwest::Client, page: usize) -> Result<SzsePage, String> {
    let response = client
        .get(SZSE_LIST_URL)
        .header(reqwest::header::REFERER, SZSE_REFERER)
        .query(&[
            ("SHOWTYPE", "JSON"),
            ("CATALOGID", "1105"),
            ("loading", "first"),
            ("PAGENO", page.to_string().as_str()),
        ])
        .send()
        .await
        .map_err(|error| format!("深交所第 {page} 页请求失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("深交所第 {page} 页返回 HTTP {status}"));
    }
    let value: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("深交所第 {page} 页解析失败：{error}"))?;
    parse_szse_page(&value)
}

/// 抓取深交所基金列表最新快照：先取第 1 页得到数据日期与总页数，再并发抓其余页。
async fn fetch_szse_snapshot() -> Result<(String, BTreeMap<String, f64>), String> {
    let client = http_client()?.clone();
    let (day, page_count, mut shares) = tokio::spawn({
        let client = client.clone();
        async move { fetch_szse_page(client, 1).await }
    })
    .await
    .map_err(|error| format!("深交所第 1 页任务异常：{error}"))??;
    let day = day.ok_or_else(|| "深交所快照缺少数据日期".to_string())?;
    if page_count > 1 {
        let jobs: Vec<_> = (2..=page_count)
            .map(|page| move |client: reqwest::Client| fetch_szse_page(client, page))
            .collect();
        let pages = map_concurrent(FETCH_CONCURRENCY, jobs).await;
        let mut failed_pages = 0usize;
        for page in pages {
            match page {
                Ok((_, _, rows)) => {
                    for (code, amount) in rows {
                        shares.insert(code, amount);
                    }
                }
                Err(_) => failed_pages += 1,
            }
        }
        if failed_pages > 0 {
            return Err(format!(
                "深交所快照 {page_count} 页中有 {failed_pages} 页失败，已保留已取得的部分"
            ));
        }
    }
    Ok((day, shares))
}

async fn fetch_nav_page(
    client: reqwest::Client,
    code: String,
    page: usize,
) -> Result<BTreeMap<String, f64>, String> {
    let page_size_text = NAV_PAGE_SIZE.to_string();
    let page_index_text = page.to_string();
    let response = client
        .get(NAV_URL)
        .header(reqwest::header::REFERER, NAV_REFERER)
        .query(&[
            ("fundCode", code.as_str()),
            ("pageIndex", page_index_text.as_str()),
            ("pageSize", page_size_text.as_str()),
        ])
        .send()
        .await
        .map_err(|error| format!("{code} 净值请求失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{code} 净值返回 HTTP {status}"));
    }
    let value: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("{code} 净值解析失败：{error}"))?;
    Ok(parse_nav_history(&value))
}

async fn refresh_store(cache: &ResearchCache, now: DateTime<Utc>) -> (SharesStore, Vec<String>) {
    let path = store_path(cache);
    let mut store = load_store(&path);
    let days = recent_trading_days(now, REQUIRED_TRADING_DAYS);
    let latest_day = days.last().cloned().unwrap_or_default();
    let mut errors: Vec<String> = Vec::new();

    // 需要补齐的上交所交易日
    let missing_days: Vec<String> = days
        .iter()
        .filter(|day| !store.shares.contains_key(*day))
        .cloned()
        .collect();
    // 需要补齐净值的（样本 × 交易日）
    let nav_jobs: Vec<(&'static str, bool)> = SAMPLE_FUNDS
        .iter()
        .map(|fund| {
            let map = store.navs.get(fund.code);
            let missing = days
                .iter()
                .any(|day| map.map(|map| !map.contains_key(day)).unwrap_or(true));
            (fund.code, missing)
        })
        .collect();
    let nav_codes: Vec<&'static str> = nav_jobs
        .iter()
        .filter(|(_, missing)| *missing)
        .map(|(code, _)| *code)
        .collect();
    let need_szse = store.szse_snapshot_day.as_deref() != Some(latest_day.as_str());

    let sse_jobs: Vec<_> = missing_days
        .iter()
        .map(|day| {
            let day = day.clone();
            move |client: reqwest::Client| fetch_sse_day(client, day)
        })
        .collect();
    let szse_task = async {
        if need_szse {
            Some(fetch_szse_snapshot().await)
        } else {
            None
        }
    };
    let first_nav_jobs: Vec<_> = nav_codes
        .iter()
        .map(|code| {
            let code = code.to_string();
            move |client: reqwest::Client| fetch_nav_page(client, code, 1)
        })
        .collect();

    let (sse_results, szse_result, first_nav_results) = tokio::join!(
        map_concurrent(FETCH_CONCURRENCY, sse_jobs),
        szse_task,
        map_concurrent(FETCH_CONCURRENCY, first_nav_jobs),
    );

    let mut dirty = false;
    for (day, result) in missing_days.iter().zip(sse_results) {
        match result {
            Ok((_, rows)) if !rows.is_empty() => {
                store.shares.insert(day.clone(), rows);
                dirty = true;
            }
            Ok(_) => {}
            Err(error) => errors.push(format!("上交所 {day} 份额：{error}")),
        }
    }
    if let Some(result) = szse_result {
        match result {
            Ok((day, rows)) => {
                if !rows.is_empty() {
                    let entry = store.shares.entry(day.clone()).or_default();
                    for (code, amount) in rows {
                        entry.insert(code, amount);
                    }
                    store.szse_snapshot_day = Some(day);
                    dirty = true;
                }
            }
            Err(error) => errors.push(format!("深交所份额快照：{error}")),
        }
    }
    let mut nav_with_gaps: Vec<String> = Vec::new();
    for (code, result) in nav_codes.iter().zip(first_nav_results) {
        match result {
            Ok(rows) => {
                if rows.is_empty() {
                    continue;
                }
                let entry = store.navs.entry(code.to_string()).or_default();
                let before = entry.len();
                for (day, value) in rows {
                    entry.insert(day, value);
                }
                if entry.len() != before {
                    dirty = true;
                }
                let still_missing = days.iter().any(|day| {
                    !store
                        .navs
                        .get(*code)
                        .is_some_and(|map| map.contains_key(day))
                });
                if still_missing {
                    nav_with_gaps.push(code.to_string());
                }
            }
            Err(error) => errors.push(error),
        }
    }
    if !nav_with_gaps.is_empty() {
        // 第 1 页只覆盖最近 20 个交易日；跨多日未打开时按基金串行补后续页（最多 3 页）。
        for code in nav_with_gaps {
            for page in 2..=NAV_MAX_PAGES {
                let still_missing = days.iter().any(|day| {
                    !store
                        .navs
                        .get(&code)
                        .is_some_and(|map| map.contains_key(day))
                });
                if !still_missing {
                    break;
                }
                let client = match http_client() {
                    Ok(client) => client.clone(),
                    Err(error) => {
                        errors.push(error);
                        break;
                    }
                };
                match fetch_nav_page(client, code.clone(), page).await {
                    Ok(rows) if !rows.is_empty() => {
                        let entry = store.navs.entry(code.clone()).or_default();
                        for (day, value) in rows {
                            entry.insert(day, value);
                        }
                        dirty = true;
                    }
                    Ok(_) => break,
                    Err(error) => {
                        errors.push(error);
                        break;
                    }
                }
            }
        }
    }

    // 只保留所需窗口内的交易日，避免底表无限增长。
    if let Some(first_day) = days.first() {
        let before = store.shares.len();
        store.shares = store.shares.split_off(first_day);
        if store.shares.len() != before {
            dirty = true;
        }
        for map in store.navs.values_mut() {
            *map = map.split_off(first_day);
        }
    }
    if dirty {
        store.version = STORE_VERSION;
        store.updated_at = funddesk_core::provider::now_text();
        if let Err(error) = save_store(&path, &store) {
            errors.push(error);
        }
    }
    (store, errors)
}

/// 获取国家队（汇金重仓宽基 ETF）净申购估算视图，并展示近 60 个交易日趋势。
pub async fn national_team(cache: &ResearchCache, force: bool) -> NationalTeamView {
    let now = Utc::now();
    if !force {
        if let Some(cached) = cache.read::<NationalTeamView>(VIEW_CACHE_KEY) {
            if cached.age_seconds(now_seconds()) <= view_ttl_seconds(&cached.payload, now) {
                return cached.payload;
            }
        }
    }
    let _guard = build_lock().lock().await;
    if !force {
        if let Some(cached) = cache.read::<NationalTeamView>(VIEW_CACHE_KEY) {
            if cached.age_seconds(now_seconds()) <= view_ttl_seconds(&cached.payload, now) {
                return cached.payload;
            }
        }
    }
    let days = recent_trading_days(now, REQUIRED_TRADING_DAYS);
    let latest_day = days.last().cloned().unwrap_or_default();
    let (store, errors) = refresh_store(cache, now).await;
    let view = compute_view(
        &store,
        &days,
        &latest_day,
        funddesk_core::provider::now_text(),
        errors,
    );
    if view.as_of.is_some() {
        let _ = cache.write(VIEW_CACHE_KEY, &view);
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn shanghai(day: &str, hour: u32, minute: u32) -> DateTime<Utc> {
        let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").expect("valid test date");
        let local = chrono::FixedOffset::east_opt(8 * 3600)
            .expect("offset")
            .from_local_datetime(&date.and_hms_opt(hour, minute, 0).expect("valid time"))
            .single()
            .expect("unambiguous");
        local.with_timezone(&Utc)
    }

    #[test]
    fn sample_universe_has_23_funds_with_unique_codes() {
        assert_eq!(SAMPLE_FUNDS.len(), 23);
        let mut codes: Vec<&str> = SAMPLE_FUNDS.iter().map(|fund| fund.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 23);
        let szse = SAMPLE_FUNDS
            .iter()
            .filter(|fund| fund.exchange == Exchange::Szse)
            .count();
        assert_eq!(szse, 8);
    }

    #[test]
    fn recent_trading_days_ends_at_latest_completed_session() {
        // 2026-12-27 是周日：最新交易日应为周五 12-25。
        let days = recent_trading_days(shanghai("2026-12-27", 16, 0), 5);
        assert_eq!(
            days,
            vec![
                "2026-12-21",
                "2026-12-22",
                "2026-12-23",
                "2026-12-24",
                "2026-12-25"
            ]
        );
        // 周一开盘前仍视为上周五。
        let early = recent_trading_days(shanghai("2026-12-28", 8, 30), 2);
        assert_eq!(early, vec!["2026-12-24", "2026-12-25"]);
    }

    #[test]
    fn parses_sse_rows_and_filters_unknown_codes() {
        let value = json!({
            "pageHelp": {
                "data": [
                    {"STAT_DATE": "2026-12-25", "SEC_CODE": "510300", "SEC_NAME": "300ETF", "TOT_VOL": "6814668.77"},
                    {"STAT_DATE": "2026-12-25", "SEC_CODE": "510310", "SEC_NAME": "HS300ETF", "TOT_VOL": 3746584.4},
                    {"STAT_DATE": "2026-12-25", "SEC_CODE": "999999", "SEC_NAME": "其他", "TOT_VOL": "100"}
                ]
            }
        });
        let shares = parse_sse_shares(&value);
        assert_eq!(shares.len(), 2);
        assert!((shares["510300"] - 6_814_668.77).abs() < 1e-6);
        assert!((shares["510310"] - 3_746_584.4).abs() < 1e-6);
        assert!(!shares.contains_key("999999"));
    }

    #[test]
    fn parses_szse_page_metadata_and_shares() {
        let value = json!([{
            "metadata": {"subname": "2026-12-25 ", "pagecount": 56},
            "data": [
                {"sys_key": "<a href='http://www.szse.cn/market/trend/index.html?code=159919'><u>159919</u></a>", "dqgm": "2,125,101.66"},
                {"sys_key": "<a href='http://www.szse.cn/market/trend/index.html?code=159915'><u>159915</u></a>", "dqgm": "6,515,645.49"},
                {"sys_key": "<a href='http://www.szse.cn/market/trend/index.html?code=158000'><u>158000</u></a>", "dqgm": "10"}
            ]
        }]);
        let (day, pages, shares) = parse_szse_page(&value).expect("parse");
        assert_eq!(day.as_deref(), Some("2026-12-25"));
        assert_eq!(pages, 56);
        assert_eq!(shares.len(), 2);
        assert!((shares["159919"] - 2_125_101.66).abs() < 1e-6);
        assert!(!shares.contains_key("158000"));
    }

    #[test]
    fn parses_nav_rows() {
        let value = json!({"Data": {"LSJZList": [
            {"FSRQ": "2026-12-25", "DWJZ": "3.9802"},
            {"FSRQ": "2026-12-24", "DWJZ": "4.0073"},
            {"FSRQ": "", "DWJZ": "1.0"}
        ]}});
        let navs = parse_nav_history(&value);
        assert_eq!(navs.len(), 2);
        assert!((navs["2026-12-25"] - 3.9802).abs() < 1e-9);
    }

    fn sample_store() -> (SharesStore, Vec<String>) {
        let days: Vec<String> = vec![
            "2026-12-23".to_string(),
            "2026-12-24".to_string(),
            "2026-12-25".to_string(),
        ];
        let mut store = SharesStore::default();
        let sse_codes = ["510300", "510310"];
        for (position, day) in days.iter().enumerate() {
            let mut row = BTreeMap::new();
            for (offset, code) in sse_codes.iter().enumerate() {
                let base = 100_000.0 + offset as f64 * 10_000.0;
                row.insert(
                    code.to_string(),
                    base + position as f64 * 1_000.0 * (offset as f64 + 1.0),
                );
            }
            store.shares.insert(day.clone(), row);
            for (offset, code) in sse_codes.iter().enumerate() {
                store
                    .navs
                    .entry(code.to_string())
                    .or_default()
                    .insert(day.clone(), if offset == 0 { 4.0 } else { 2.0 });
            }
        }
        (store, days)
    }

    #[test]
    fn computes_daily_net_inflow_from_share_delta_times_nav() {
        let (mut store, days) = sample_store();
        // 深市 159919 只在最后一天出现：最后一天应计入但样本不满 23 只。
        store
            .shares
            .get_mut("2026-12-25")
            .unwrap()
            .insert("159919".to_string(), 50_000.0);
        store.navs.insert(
            "159919".to_string(),
            BTreeMap::from([("2026-12-25".to_string(), 4.0)]),
        );
        let view = compute_view(
            &store,
            &days,
            "2026-12-25",
            "2026-12-27 16:00:00".to_string(),
            Vec::new(),
        );
        assert_eq!(view.as_of.as_deref(), Some("2026-12-25"));
        assert_eq!(view.sample_count, 23);
        assert_eq!(
            view.covered_count, 2,
            "159919 缺少前一交易日份额，不参与当日汇总"
        );
        assert!(!view.complete);
        assert!(!view.pending);
        assert_eq!(view.trend.len(), 2);
        // 510300: +1000 万份 × 4 元 = +4000 万元；510310: +2000 万份 × 2 元 = +4000 万元。
        let thursday = &view.trend[0];
        assert_eq!(thursday.day, "2026-12-24");
        assert!((thursday.net_inflow - 80_000_000.0).abs() < 1.0);
        let friday = view.latest.clone().expect("latest");
        assert_eq!(friday.day, "2026-12-25");
        assert_eq!(friday.fund_count, 2);
        assert!((friday.net_inflow - 80_000_000.0).abs() < 1.0);
        assert!((view.five_day.unwrap() - 160_000_000.0).abs() < 1.0);
        assert!((view.twenty_day.unwrap() - 160_000_000.0).abs() < 1.0);
        // 明细按当日净流入绝对值排序，缺少前值的 159919 排在后面。
        let first = &view.funds[0];
        assert_eq!(first.code, "510300");
        assert!((first.share_delta.unwrap() - 1_000.0).abs() < 1e-6);
        assert!((first.net_inflow.unwrap() - 40_000_000.0).abs() < 1.0);
        let last = view
            .funds
            .iter()
            .find(|fund| fund.code == "159919")
            .unwrap();
        assert!(last.net_inflow.is_none());
        assert_eq!(last.first_day.as_deref(), Some("2026-12-25"));
    }

    #[test]
    fn pending_when_latest_trading_day_has_no_shares_yet() {
        let (store, days) = sample_store();
        let view = compute_view(
            &store,
            &days,
            "2026-12-28",
            "2026-12-28 10:00:00".to_string(),
            Vec::new(),
        );
        assert_eq!(view.as_of.as_deref(), Some("2026-12-25"));
        assert!(view.pending);
        assert_eq!(view.trend.len(), 2);
    }

    #[test]
    fn nav_falls_back_to_latest_known_value_before_the_day() {
        let (mut store, days) = sample_store();
        store.navs.get_mut("510300").unwrap().remove("2026-12-25");
        let view = compute_view(
            &store,
            &days,
            "2026-12-25",
            "2026-12-27 16:00:00".to_string(),
            Vec::new(),
        );
        assert_eq!(view.covered_count, 2);
        let fund = view
            .funds
            .iter()
            .find(|fund| fund.code == "510300")
            .unwrap();
        assert!((fund.nav.unwrap() - 4.0).abs() < 1e-9);
        assert!((fund.net_inflow.unwrap() - 40_000_000.0).abs() < 1.0);
    }

    #[tokio::test]
    #[ignore = "联网测试：访问上交所、深交所与天天基金"]
    async fn live_national_team_fetch_builds_view() {
        let dir = std::env::temp_dir().join(format!(
            "funddesk-national-team-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = ResearchCache::new(&dir);
        let started = std::time::Instant::now();
        let view = national_team(&cache, true).await;
        println!(
            "elapsed={:.1}s as_of={:?} complete={} covered={}/{} pending={} errors={:?}",
            started.elapsed().as_secs_f32(),
            view.as_of,
            view.complete,
            view.covered_count,
            view.sample_count,
            view.pending,
            view.errors
        );
        println!(
            "latest={:?} five={:?} twenty={:?} sixty={:?}",
            view.latest
                .as_ref()
                .map(|day| (day.day.clone(), day.net_inflow / 1e8, day.fund_count)),
            view.five_day.map(|value| value / 1e8),
            view.twenty_day.map(|value| value / 1e8),
            view.sixty_day.map(|value| value / 1e8),
        );
        for day in &view.trend {
            println!(
                "trend {} {:+.2}亿 n={} complete={}",
                day.day,
                day.net_inflow / 1e8,
                day.fund_count,
                day.complete
            );
        }
        for fund in &view.funds {
            println!(
                "fund {} {} {} 份额={:?} 变动={:?} 净值={:?} 净流入={:?}",
                fund.code,
                fund.name,
                fund.exchange,
                fund.shares,
                fund.share_delta,
                fund.nav,
                fund.net_inflow.map(|value| value / 1e8)
            );
        }
        // 第二次调用应命中视图缓存，不再访问上游。
        let cached_started = std::time::Instant::now();
        let cached = national_team(&cache, false).await;
        println!(
            "cached call took {:.3}s",
            cached_started.elapsed().as_secs_f32()
        );
        assert_eq!(cached.as_of, view.as_of);
        assert!(
            view.as_of.is_some(),
            "应取得至少一个交易日数据: {:?}",
            view.errors
        );
        assert!(
            view.trend.len() >= 30,
            "应能回溯至少 30 个交易日: {}",
            view.trend.len()
        );
        assert!(
            view.covered_count >= 15,
            "至少沪市 15 只样本应有数据: {}",
            view.covered_count
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
