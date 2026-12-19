use crate::clock::{day, latest_trading_day, timestamp};
use crate::csv::decimal;
use crate::model::{Estimate, Fund, Nav};
use crate::provider::MarketClient;
use crate::provider::ProviderError;
use crate::sources::Sources;
use crate::swift::SwiftDate;
use chrono::{DateTime, Datelike, Months, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use chrono_tz::Asia::Shanghai;
use encoding_rs::GBK;
use futures::future::join_all;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MarketIndex {
    #[serde(rename = "sh000001")]
    ShanghaiComposite,
    #[serde(rename = "sh000300")]
    Csi300,
    #[serde(rename = "sz399001")]
    ShenzhenComposite,
    #[serde(rename = "sz399006")]
    Chinext,
    #[serde(rename = "hkHSI")]
    HangSeng,
    #[serde(rename = "usINX")]
    Sp500,
    #[serde(rename = "usIXIC")]
    Nasdaq,
    #[serde(rename = "jpN225")]
    Nikkei225,
    #[serde(rename = "krKS11")]
    Kospi,
}

impl MarketIndex {
    pub const DISPLAY_ORDER: [Self; 7] = [
        Self::ShanghaiComposite,
        Self::Csi300,
        Self::ShenzhenComposite,
        Self::Chinext,
        Self::HangSeng,
        Self::Sp500,
        Self::Nasdaq,
    ];

    const EAST_ASIAN_INDICES: [Self; 2] = [Self::Nikkei225, Self::Kospi];

    pub fn raw(self) -> &'static str {
        match self {
            Self::ShanghaiComposite => "sh000001",
            Self::Csi300 => "sh000300",
            Self::ShenzhenComposite => "sz399001",
            Self::Chinext => "sz399006",
            Self::HangSeng => "hkHSI",
            Self::Sp500 => "usINX",
            Self::Nasdaq => "usIXIC",
            Self::Nikkei225 => "jpN225",
            Self::Kospi => "krKS11",
        }
    }

    pub fn quote_key(self) -> &'static str {
        if self == Self::HangSeng {
            "r_hkHSI"
        } else {
            self.raw()
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::ShanghaiComposite => "上证指数",
            Self::Csi300 => "沪深300",
            Self::ShenzhenComposite => "深证成指",
            Self::Chinext => "创业板指",
            Self::HangSeng => "恒生指数",
            Self::Sp500 => "标普500",
            Self::Nasdaq => "纳斯达克综合",
            Self::Nikkei225 => "日经225",
            Self::Kospi => "韩国综合指数",
        }
    }

    pub fn is_us(self) -> bool {
        matches!(self, Self::Sp500 | Self::Nasdaq)
    }

    fn yahoo_symbol(self) -> Option<&'static str> {
        match self {
            Self::Sp500 => Some("^GSPC"),
            Self::Nasdaq => Some("^IXIC"),
            Self::Nikkei225 => Some("^N225"),
            Self::Kospi => Some("^KS11"),
            _ => None,
        }
    }

    fn naver_code(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Nikkei225 => Some(("foreign", ".N225")),
            Self::Kospi => Some(("domestic", "KOSPI")),
            _ => None,
        }
    }

    pub fn from_raw(value: &str) -> Option<Self> {
        Self::DISPLAY_ORDER
            .into_iter()
            .chain(Self::EAST_ASIAN_INDICES)
            .find(|index| index.raw() == value)
    }
}

#[derive(Clone, Copy)]
pub enum IndexHistoryInterval {
    Day,
    Week,
    Month,
}

impl IndexHistoryInterval {
    pub fn for_months(months: u32) -> Option<Self> {
        match months {
            1 | 3 => Some(Self::Day),
            6 | 12 => Some(Self::Week),
            36 | 60 => Some(Self::Month),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    fn naver_key(self) -> &'static str {
        match self {
            Self::Day => "dayCandle",
            Self::Week => "weekCandle",
            Self::Month => "monthCandle",
        }
    }
}

pub fn filter_index_history(mut rows: Vec<Nav>, months: u32) -> Vec<Nav> {
    if let Some(cutoff) = rows
        .last()
        .and_then(|row| NaiveDate::parse_from_str(&row.day, "%Y-%m-%d").ok())
        .and_then(|day| day.checked_sub_months(Months::new(months)))
    {
        let cutoff = cutoff.to_string();
        rows.retain(|row| row.day >= cutoff);
    }
    rows
}

pub fn filter_index_bars(mut bars: Vec<IndexBar>, months: u32) -> Vec<IndexBar> {
    if let Some(cutoff) = bars
        .last()
        .and_then(|bar| NaiveDate::parse_from_str(&bar.day, "%Y-%m-%d").ok())
        .and_then(|day| day.checked_sub_months(Months::new(months)))
    {
        let cutoff = cutoff.to_string();
        bars.retain(|bar| bar.day >= cutoff);
    }
    bars
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexQuote {
    pub index: MarketIndex,
    #[serde(with = "crate::swift::decimal")]
    pub value: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_close: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub open: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub high: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub low: Option<Decimal>,
    #[serde(with = "crate::swift::decimal")]
    pub change: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub rate: Decimal,
    pub timestamp: String,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub turnover: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub volume: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub amount: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlotPoint {
    pub time: SwiftDate,
    #[serde(with = "crate::swift::decimal")]
    pub value: Decimal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexTrendData {
    pub source: String,
    pub points: Vec<PlotPoint>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_close: Option<Decimal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volumes: Option<Vec<PlotPoint>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexBar {
    pub day: String,
    #[serde(with = "crate::swift::decimal")]
    pub open: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub high: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub low: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub close: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub volume: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub amount: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexHistorySeries {
    pub bars: Vec<IndexBar>,
    pub source: String,
    pub interval: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexTradingWindow {
    pub start_minute: i32,
    pub end_minute: i32,
}

impl IndexTradingWindow {
    pub fn duration(self) -> i32 {
        self.end_minute - self.start_minute
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexAxisMark {
    pub position: i32,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndexTradingSession {
    pub time_zone: String,
    pub time_zone_label: String,
    pub windows: Vec<IndexTradingWindow>,
    pub axis_marks: Vec<IndexAxisMark>,
}

impl IndexTradingSession {
    pub fn total_minutes(&self) -> i32 {
        self.windows.iter().map(|window| window.duration()).sum()
    }

    pub fn position(&self, date: DateTime<Utc>) -> Option<i32> {
        let zone: chrono_tz::Tz = self.time_zone.parse().ok()?;
        let local = date.with_timezone(&zone);
        let minute = local.hour() as i32 * 60 + local.minute() as i32;
        let mut offset = 0;
        for window in &self.windows {
            if (window.start_minute..=window.end_minute).contains(&minute) {
                return Some(offset + minute - window.start_minute);
            }
            offset += window.duration();
        }
        None
    }

    pub fn time_label(&self, date: DateTime<Utc>) -> String {
        self.formatted(date, "%H:%M")
    }

    pub fn date_time_label(&self, date: DateTime<Utc>) -> String {
        self.formatted(date, "%m-%d %H:%M")
    }

    pub fn timestamp(&self, day_text: &str, time_text: &str) -> Option<DateTime<Utc>> {
        let zone: chrono_tz::Tz = self.time_zone.parse().ok()?;
        let date = NaiveDate::parse_from_str(day_text, "%Y-%m-%d").ok()?;
        let mut parts = time_text.split(':');
        let hour: u32 = parts.next()?.parse().ok()?;
        let minute: u32 = parts.next()?.parse().ok()?;
        let second: u32 = parts.next().unwrap_or("0").parse().ok()?;
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        let local = date.and_hms_opt(hour, minute, second)?;
        Some(
            zone.from_local_datetime(&local)
                .single()?
                .with_timezone(&Utc),
        )
    }

    fn formatted(&self, date: DateTime<Utc>, format: &str) -> String {
        let Ok(zone) = self.time_zone.parse::<chrono_tz::Tz>() else {
            return String::new();
        };
        date.with_timezone(&zone).format(format).to_string()
    }
}

fn mainland_session() -> IndexTradingSession {
    IndexTradingSession {
        time_zone: "Asia/Shanghai".to_string(),
        time_zone_label: "北京时间".to_string(),
        windows: vec![
            IndexTradingWindow {
                start_minute: 570,
                end_minute: 690,
            },
            IndexTradingWindow {
                start_minute: 780,
                end_minute: 900,
            },
        ],
        axis_marks: vec![
            IndexAxisMark {
                position: 0,
                title: "09:30".to_string(),
            },
            IndexAxisMark {
                position: 60,
                title: "10:30".to_string(),
            },
            IndexAxisMark {
                position: 120,
                title: "11:30/13:00".to_string(),
            },
            IndexAxisMark {
                position: 180,
                title: "14:00".to_string(),
            },
            IndexAxisMark {
                position: 240,
                title: "15:00".to_string(),
            },
        ],
    }
}

fn hong_kong_session() -> IndexTradingSession {
    IndexTradingSession {
        time_zone: "Asia/Hong_Kong".to_string(),
        time_zone_label: "香港时间".to_string(),
        windows: vec![
            IndexTradingWindow {
                start_minute: 570,
                end_minute: 720,
            },
            IndexTradingWindow {
                start_minute: 780,
                end_minute: 960,
            },
        ],
        axis_marks: vec![
            (0, "09:30"),
            (60, "10:30"),
            (120, "11:30"),
            (150, "12:00/13:00"),
            (210, "14:00"),
            (270, "15:00"),
            (330, "16:00"),
        ]
        .into_iter()
        .map(|(position, title)| IndexAxisMark {
            position,
            title: title.to_string(),
        })
        .collect(),
    }
}

fn united_states_session() -> IndexTradingSession {
    IndexTradingSession {
        time_zone: "America/New_York".to_string(),
        time_zone_label: "美东时间".to_string(),
        windows: vec![IndexTradingWindow {
            start_minute: 570,
            end_minute: 960,
        }],
        axis_marks: [
            (0, "09:30"),
            (60, "10:30"),
            (120, "11:30"),
            (180, "12:30"),
            (240, "13:30"),
            (300, "14:30"),
            (360, "15:30"),
            (390, "16:00"),
        ]
        .into_iter()
        .map(|(position, title)| IndexAxisMark {
            position,
            title: title.to_string(),
        })
        .collect(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StockQuote {
    #[serde(with = "crate::swift::decimal")]
    pub rate: Decimal,
    pub time: SwiftDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtfQuote {
    /// 二级市场涨跌幅（%），用于 IOPV 缺失时兜底。
    pub rate: Decimal,
    /// 按 IOPV 相对上一交易日单位净值计算的涨跌幅（%）。
    ///
    /// 腾讯字段 81 是「最新净值」：ETF 公布今日净值后该字段会滚到今日，
    /// 此时 IOPV / 字段 81 得到的是收盘溢价，不能再当作当日涨跌，置为 `None`。
    pub nav_rate: Option<Decimal>,
    pub time: SwiftDate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EtfIntraday {
    pub day: String,
    pub points: Vec<PlotPoint>,
    pub previous_nav: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StockHistory {
    pub adjusted: bool,
    pub prices: Vec<Nav>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StockHistoryRange {
    #[default]
    Recent,
    FiveYears,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FuturesInstrument {
    #[serde(rename = "VX")]
    Vix,
    #[serde(rename = "CL")]
    WtiOil,
    #[serde(rename = "OIL")]
    BrentOil,
    #[serde(rename = "GC")]
    Gold,
    #[serde(rename = "XAU")]
    SpotGold,
    #[serde(rename = "SI")]
    Silver,
    #[serde(rename = "HG")]
    Copper,
    #[serde(rename = "CAD")]
    LondonCopper,
    #[serde(rename = "CHA50CFD")]
    ChinaA50,
    #[serde(rename = "ES")]
    Sp500,
    #[serde(rename = "YM")]
    Dow,
}

impl FuturesInstrument {
    pub const ALL: [Self; 11] = [
        Self::Vix,
        Self::WtiOil,
        Self::BrentOil,
        Self::Gold,
        Self::SpotGold,
        Self::Silver,
        Self::Copper,
        Self::LondonCopper,
        Self::ChinaA50,
        Self::Sp500,
        Self::Dow,
    ];

    pub fn raw(self) -> &'static str {
        match self {
            Self::Vix => "VX",
            Self::WtiOil => "CL",
            Self::BrentOil => "OIL",
            Self::Gold => "GC",
            Self::SpotGold => "XAU",
            Self::Silver => "SI",
            Self::Copper => "HG",
            Self::LondonCopper => "CAD",
            Self::ChinaA50 => "CHA50CFD",
            Self::Sp500 => "ES",
            Self::Dow => "YM",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Vix => "VIX 恐慌指数期货",
            Self::WtiOil => "纽约原油",
            Self::BrentOil => "布伦特原油",
            Self::Gold => "纽约黄金",
            Self::SpotGold => "伦敦金（现货黄金）",
            Self::Silver => "纽约白银",
            Self::Copper => "美铜",
            Self::LondonCopper => "伦铜",
            Self::ChinaA50 => "富时中国 A50 期货",
            Self::Sp500 => "标普 500 指数期货",
            Self::Dow => "道琼斯指数期货",
        }
    }

    pub fn quote_kind(self) -> &'static str {
        if self == Self::SpotGold {
            "现货报价（CFD）"
        } else {
            "CFD"
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesQuote {
    pub instrument: FuturesInstrument,
    #[serde(with = "crate::swift::decimal")]
    pub price: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub reference: Option<Decimal>,
    pub time: SwiftDate,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub open: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub high: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub low: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub open_interest: Option<Decimal>,
}

impl FuturesQuote {
    pub fn change(&self) -> Option<Decimal> {
        self.reference.map(|reference| self.price - reference)
    }

    pub fn rate(&self) -> Option<Decimal> {
        let reference = self.reference?;
        (reference != Decimal::ZERO)
            .then(|| (self.price - reference) / reference.abs() * Decimal::ONE_HUNDRED)
    }

    pub fn amplitude(&self) -> Option<Decimal> {
        let (high, low, reference) = (self.high?, self.low?, self.reference?);
        (reference != Decimal::ZERO).then(|| (high - low) / reference.abs() * Decimal::ONE_HUNDRED)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomFuturesQuote {
    pub symbol: String,
    pub name: String,
    #[serde(with = "crate::swift::decimal")]
    pub price: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub reference: Option<Decimal>,
    pub time: SwiftDate,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub open: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub high: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub low: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub open_interest: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesSuggestion {
    pub symbol: String,
    pub title: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesIntraday {
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub reference: Option<Decimal>,
    pub points: Vec<PlotPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub averages: Option<Vec<PlotPoint>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_end: Option<SwiftDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesCandle {
    pub day: SwiftDate,
    #[serde(with = "crate::swift::decimal")]
    pub open: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub high: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub low: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub close: Decimal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandlePeriod {
    Daily,
    Weekly,
    Monthly,
}

impl FuturesCandle {
    pub fn aggregate(daily: &[Self], period: CandlePeriod) -> Vec<Self> {
        if period == CandlePeriod::Daily {
            return daily.to_vec();
        }
        let mut candles: Vec<Self> = Vec::new();
        let mut bucket: Option<(i32, u32)> = None;
        for bar in daily {
            let Some(local) = bar.day.to_utc().map(|date| date.with_timezone(&Shanghai)) else {
                continue;
            };
            let key = match period {
                CandlePeriod::Weekly => (local.iso_week().year(), local.iso_week().week()),
                CandlePeriod::Monthly => (local.year(), local.month()),
                CandlePeriod::Daily => unreachable!(),
            };
            if bucket == Some(key) {
                if let Some(prior) = candles.last_mut() {
                    *prior = Self {
                        day: bar.day,
                        open: prior.open,
                        high: prior.high.max(bar.high),
                        low: prior.low.min(bar.low),
                        close: bar.close,
                    };
                }
            } else {
                candles.push(bar.clone());
                bucket = Some(key);
            }
        }
        candles
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesSessionPrices {
    pub day: SwiftDate,
    pub prices: Vec<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FuturesFiveSessions {
    pub sessions: Vec<FuturesSessionPrices>,
    pub is_minute_series: bool,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub reference: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketBreadth {
    #[serde(with = "crate::swift::decimal")]
    pub turnover: Decimal,
    pub advancing: Option<i64>,
    pub flat: Option<i64>,
    pub declining: Option<i64>,
    pub as_of: Option<SwiftDate>,
    pub source: String,
    pub cached_counts_as_of: Option<SwiftDate>,
}

impl MarketBreadth {
    pub fn has_counts(&self) -> bool {
        self.advancing.is_some() && self.flat.is_some() && self.declining.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowKind {
    Main,
    Huge,
    Large,
    Medium,
    Small,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketFlow {
    pub time: SwiftDate,
    #[serde(with = "crate::swift::decimal")]
    pub main: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub small: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub medium: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub large: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub huge: Decimal,
}

impl MarketFlow {
    pub fn amount(&self, kind: FlowKind) -> Decimal {
        match kind {
            FlowKind::Main => self.main,
            FlowKind::Huge => self.huge,
            FlowKind::Large => self.large,
            FlowKind::Medium => self.medium,
            FlowKind::Small => self.small,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarketFlowSeries {
    pub points: Vec<MarketFlow>,
    pub intraday: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectorCategory {
    Industry,
    Style,
    Concept,
    Region,
}

impl SectorCategory {
    pub const ALL: [Self; 4] = [Self::Industry, Self::Style, Self::Concept, Self::Region];

    pub fn provider_code(self) -> &'static str {
        match self {
            Self::Industry => "m:90+s:4",
            Self::Style => "m:90+e:4",
            Self::Concept => "m:90+t:3",
            Self::Region => "m:90+t:1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectorPeriod {
    Today,
    FiveDays,
    TenDays,
}

impl SectorPeriod {
    pub fn provider_field(self) -> &'static str {
        match self {
            Self::Today => "f62",
            Self::FiveDays => "f164",
            Self::TenDays => "f174",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectorFlow {
    pub code: String,
    pub name: String,
    #[serde(with = "crate::swift::decimal")]
    pub amount: Decimal,
}

impl IndexTradingSession {
    pub fn new(
        time_zone: &str,
        time_zone_label: &str,
        windows: &[(i32, i32)],
        marks: &[(i32, &str)],
    ) -> Self {
        Self {
            time_zone: time_zone.to_string(),
            time_zone_label: time_zone_label.to_string(),
            windows: windows
                .iter()
                .map(|(start, end)| IndexTradingWindow {
                    start_minute: *start,
                    end_minute: *end,
                })
                .collect(),
            axis_marks: marks
                .iter()
                .map(|(position, title)| IndexAxisMark {
                    position: *position,
                    title: (*title).to_string(),
                })
                .collect(),
        }
    }
}

pub fn index_session(index: MarketIndex) -> IndexTradingSession {
    let (time_zone, time_zone_label, windows, axis_marks): (_, _, &[(i32, i32)], &[(i32, &str)]) =
        match index {
            MarketIndex::Nikkei225 => (
                "Asia/Tokyo",
                "日本时间",
                &[(540, 690), (750, 930)],
                &[
                    (0, "09:00"),
                    (60, "10:00"),
                    (150, "11:30/12:30"),
                    (240, "14:00"),
                    (330, "15:30"),
                ],
            ),
            MarketIndex::Kospi => (
                "Asia/Seoul",
                "韩国时间",
                &[(540, 930)],
                &[
                    (0, "09:00"),
                    (90, "10:30"),
                    (180, "12:00"),
                    (270, "13:30"),
                    (390, "15:30"),
                ],
            ),
            MarketIndex::Sp500 | MarketIndex::Nasdaq => return united_states_session(),
            MarketIndex::HangSeng => return hong_kong_session(),
            _ => return mainland_session(),
        };
    IndexTradingSession {
        time_zone: time_zone.to_string(),
        time_zone_label: time_zone_label.to_string(),
        windows: windows
            .iter()
            .map(|&(start_minute, end_minute)| IndexTradingWindow {
                start_minute,
                end_minute,
            })
            .collect(),
        axis_marks: axis_marks
            .iter()
            .map(|&(position, title)| IndexAxisMark {
                position,
                title: title.to_string(),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Parsers
// ---------------------------------------------------------------------------

pub fn decode_catalog(data: &[u8]) -> Result<Vec<Fund>, ProviderError> {
    let text = String::from_utf8_lossy(data);
    let start = text
        .find('[')
        .ok_or_else(|| ProviderError::Parse("目录缺少数组".to_string()))?;
    let end = text
        .rfind(']')
        .ok_or_else(|| ProviderError::Parse("目录缺少数组结尾".to_string()))?;
    let rows: Vec<Vec<String>> = serde_json::from_str(&text[start..=end])
        .map_err(|error| ProviderError::Parse(error.to_string()))?;
    let funds = rows
        .into_iter()
        .filter_map(|row| {
            if row.len() < 5 || !Fund::valid_code(&row[0]) || row[2].is_empty() {
                return None;
            }
            Some(Fund {
                code: row[0].clone(),
                name: row[2].clone(),
                kind: row[3].clone(),
                initials: row[1].clone(),
                pinyin: row[4].clone(),
            })
        })
        .collect::<Vec<_>>();
    if funds.is_empty() {
        return Err(ProviderError::Missing("基金目录"));
    }
    Ok(funds)
}

pub fn decode_search(value: &Value) -> Result<Vec<Fund>, ProviderError> {
    let rows = value
        .get("Datas")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("Datas"))?;
    let funds = rows
        .iter()
        .filter_map(|row| {
            let code = row.get("CODE")?.as_str()?;
            if !Fund::valid_code(code) {
                return None;
            }
            let name = row.get("NAME").and_then(Value::as_str)?;
            let kind = row
                .get("FundBaseInfo")
                .and_then(|base| base.get("FTYPE"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(Fund {
                code: code.to_string(),
                name: name.to_string(),
                kind: kind.to_string(),
                initials: row
                    .get("JP")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                pinyin: String::new(),
            })
        })
        .collect::<Vec<_>>();
    Ok(funds)
}

pub fn decode_history(value: &Value, money: bool) -> Result<Vec<Nav>, ProviderError> {
    let data = value.get("Data").ok_or(ProviderError::Missing("Data"))?;
    let money = money
        || data
            .get("FundType")
            .and_then(|value| value.as_str())
            .is_some_and(|kind| kind == "005");
    let rows = data
        .get("LSJZList")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("LSJZList"))?;
    let mut result = Vec::new();
    for row in rows {
        let Some(day_text) = row.get("FSRQ").and_then(Value::as_str) else {
            continue;
        };
        if timestamp(day_text, "00:00").is_none() {
            continue;
        }
        let Some(value) = row.get("DWJZ").and_then(number) else {
            continue;
        };
        if !money && value <= Decimal::ZERO {
            continue;
        }
        result.push(Nav {
            day: day_text.to_string(),
            value,
            rate: if money {
                None
            } else {
                row.get("JZZZL").and_then(number)
            },
            annualized_rate: if money {
                row.get("LJJZ").and_then(number)
            } else {
                None
            },
            cumulative_value: if money {
                None
            } else {
                row.get("LJJZ").and_then(number)
            },
            source: "天天基金".to_string(),
        });
    }
    if result.is_empty() {
        return Err(ProviderError::Missing("历史净值"));
    }
    Ok(result)
}

pub fn decode_index_daily(value: &Value) -> Result<Vec<Nav>, ProviderError> {
    let rows = value
        .get("data")
        .and_then(|data| data.get("klines"))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("klines"))?;
    let mut result = Vec::new();
    for row in rows {
        let Some(row) = row.as_str() else {
            continue;
        };
        let cells = row.split(',').collect::<Vec<_>>();
        if cells.len() < 3 || timestamp(cells[0], "00:00").is_none() {
            continue;
        }
        let Some(value) = decimal(cells[2]).filter(|value| *value > Decimal::ZERO) else {
            continue;
        };
        result.push(Nav {
            day: cells[0].to_string(),
            value,
            rate: None,
            annualized_rate: None,
            cumulative_value: None,
            source: "东方财富指数".to_string(),
        });
    }
    result.sort_by(|left, right| left.day.cmp(&right.day));
    if result.is_empty() {
        return Err(ProviderError::Missing("指数日线"));
    }
    Ok(result)
}

pub fn decode_tencent_daily(value: &Value, symbol: &str) -> Result<Vec<Nav>, ProviderError> {
    decode_tencent_index_history(value, symbol, IndexHistoryInterval::Day)
}

fn decode_tencent_index_history(
    value: &Value,
    symbol: &str,
    interval: IndexHistoryInterval,
) -> Result<Vec<Nav>, ProviderError> {
    let period = interval.key();
    let node = value
        .get("data")
        .and_then(|data| data.get(symbol))
        .ok_or(ProviderError::Missing("腾讯指数历史走势"))?;
    let rows = node
        .get(period)
        .or_else(|| node.get(format!("qfq{period}")))
        .or_else(|| node.get(format!("hfq{period}")))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("腾讯指数历史走势"))?;
    let result = decode_tencent_closes(rows, "腾讯指数", false);
    if result.is_empty() {
        return Err(ProviderError::Missing("腾讯指数历史走势"));
    }
    Ok(result)
}

fn decode_tencent_index_bars(
    value: &Value,
    symbol: &str,
    interval: IndexHistoryInterval,
) -> Result<IndexHistorySeries, ProviderError> {
    let period = interval.key();
    let node = value
        .get("data")
        .and_then(|data| data.get(symbol))
        .ok_or(ProviderError::Missing("腾讯指数 K 线"))?;
    let rows = node
        .get(period)
        .or_else(|| node.get(format!("qfq{period}")))
        .or_else(|| node.get(format!("hfq{period}")))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("腾讯指数 K 线"))?;
    let mut bars = BTreeMap::new();
    for row in rows {
        let Some(cells) = row.as_array() else {
            continue;
        };
        let Some(day) = cells.first().and_then(Value::as_str) else {
            continue;
        };
        if NaiveDate::parse_from_str(day, "%Y-%m-%d").is_err() {
            continue;
        }
        let Some(open) = cells
            .get(1)
            .and_then(number)
            .filter(|price| *price > Decimal::ZERO)
        else {
            continue;
        };
        let Some(close) = cells
            .get(2)
            .and_then(number)
            .filter(|price| *price > Decimal::ZERO)
        else {
            continue;
        };
        let Some(high) = cells
            .get(3)
            .and_then(number)
            .filter(|price| *price > Decimal::ZERO)
        else {
            continue;
        };
        let Some(low) = cells
            .get(4)
            .and_then(number)
            .filter(|price| *price > Decimal::ZERO)
        else {
            continue;
        };
        if high < low {
            continue;
        }
        let sixth = cells
            .get(5)
            .and_then(number)
            .filter(|value| *value >= Decimal::ZERO);
        let hong_kong_amount = symbol.starts_with("hk");
        bars.insert(
            day.to_string(),
            IndexBar {
                day: day.to_string(),
                open,
                high,
                low,
                close,
                volume: (!hong_kong_amount).then_some(sixth).flatten(),
                amount: if hong_kong_amount {
                    sixth
                } else {
                    cells
                        .get(6)
                        .and_then(number)
                        .filter(|value| *value > Decimal::ZERO)
                },
            },
        );
    }
    if bars.is_empty() {
        return Err(ProviderError::Missing("腾讯指数 K 线"));
    }
    Ok(IndexHistorySeries {
        bars: bars.into_values().collect(),
        source: "腾讯指数".to_string(),
        interval: period.to_string(),
    })
}

fn decode_tencent_stock_history(
    value: &Value,
    symbol: &str,
) -> Result<Option<StockHistory>, ProviderError> {
    if value["code"].as_i64() != Some(0) {
        return Err(ProviderError::Parse("腾讯个股日线请求未成功".into()));
    }
    let mut empty = false;
    for (key, adjusted) in [("qfqday", true), ("day", false)] {
        if let Some(rows) = value["data"][symbol][key].as_array() {
            if rows.is_empty() {
                empty = true;
                continue;
            }
            let mut prices = decode_tencent_closes(rows, "腾讯行情", adjusted);
            if prices.is_empty() {
                return Err(ProviderError::Parse("腾讯个股日线日期或价格无效".into()));
            }
            prices.dedup_by(|left, right| left.day == right.day);
            return Ok(Some(StockHistory { adjusted, prices }));
        }
    }
    if empty {
        return Ok(None);
    }
    Err(ProviderError::Missing("个股日线"))
}

fn stock_history_date(day: &str) -> Result<NaiveDate, ProviderError> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map_err(|error| ProviderError::Parse(error.to_string()))
}

fn decode_tencent_closes(rows: &[Value], source: &str, adjusted: bool) -> Vec<Nav> {
    let mut result = Vec::new();
    for row in rows {
        let Some(cells) = row.as_array() else {
            continue;
        };
        let Some(day) = cells.first().and_then(Value::as_str) else {
            continue;
        };
        if timestamp(day, "00:00").is_none() {
            continue;
        }
        let Some(value) = cells
            .get(2)
            .and_then(number)
            .filter(|value| adjusted || *value > Decimal::ZERO)
        else {
            continue;
        };
        result.push(Nav {
            day: day.to_string(),
            value,
            rate: None,
            annualized_rate: None,
            cumulative_value: None,
            source: source.to_string(),
        });
    }
    result.sort_by(|left, right| left.day.cmp(&right.day));
    result
}

#[cfg(test)]
#[test]
fn stock_history_prefers_adjusted_prices_and_falls_back_to_unadjusted_prices() {
    let payload = serde_json::json!({
        "code": 0,
        "data": {
            "sh600150": {
                "qfqday": [
                    ["2026-11-27", "34.60", "35.29"],
                    ["2026-11-26", "35.20", "35.01"],
                    ["invalid", "36.00", "37.00"]
                ],
                "day": [["2026-11-27", "30.00", "31.00"]]
            },
            "sh688825": {
                "qfqday": [],
                "day": [["2026-11-27", "32.89", "36.93"]]
            },
            "hk00700": {"day": []}
        }
    });
    let adjusted = decode_tencent_stock_history(&payload, "sh600150")
        .unwrap()
        .unwrap();
    assert!(adjusted.adjusted);
    assert_eq!(adjusted.prices.len(), 2);
    assert_eq!(adjusted.prices[0].day, "2026-11-26");
    assert_eq!(adjusted.prices[1].value, Decimal::new(3529, 2));
    let unadjusted = decode_tencent_stock_history(&payload, "sh688825")
        .unwrap()
        .unwrap();
    assert!(!unadjusted.adjusted);
    assert_eq!(unadjusted.prices[0].value, Decimal::new(3693, 2));
    assert!(decode_tencent_stock_history(&payload, "sz002179").is_err());
    assert!(decode_tencent_stock_history(&payload, "hk00700")
        .unwrap()
        .is_none());
    assert!(decode_tencent_stock_history(&serde_json::json!({"code": 1}), "hk00700").is_err());
}

#[cfg(test)]
#[tokio::test]
async fn all_stock_history_follows_cursor_past_a_short_page() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut sources = Sources::default();
    sources.tencent.ifzq = format!("http://{}", listener.local_addr().unwrap());
    let client = MarketClient::with_sources(sources).unwrap();
    let server = std::thread::spawn(move || {
        for (end, rows) in [
            ("", r#"[["2024-03-18","30","31"],["2026-11-27","34","35"]]"#),
            ("2024-03-17", r#"[["1998-05-20","-1.30","-1.09"]]"#),
            ("1998-05-19", "[]"),
        ] {
            let (mut connection, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&connection);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.contains(&format!("param=sh600150%2Cday%2C%2C{end}%2C640%2Cqfq")));
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let body = format!(r#"{{"code":0,"data":{{"sh600150":{{"qfqday":{rows}}}}}}}"#);
            write!(
                connection,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let history = client
        .stock_history("sh600150", StockHistoryRange::All)
        .await
        .unwrap();
    server.join().unwrap();
    assert_eq!(
        history
            .prices
            .iter()
            .map(|price| price.day.as_str())
            .collect::<Vec<_>>(),
        ["1998-05-20", "2024-03-18", "2026-11-27"]
    );
    assert_eq!(history.prices[0].value, Decimal::new(-109, 2));
}

pub fn decode_history_script(
    script: &str,
    money: bool,
    limit: usize,
) -> Result<Vec<Nav>, ProviderError> {
    if money || script.contains("var Data_millionCopiesIncome") {
        let incomes = currency_series(script, "Data_millionCopiesIncome")?;
        let annualized = currency_series(script, "Data_sevenDaysYearIncome").unwrap_or_default();
        let mut rows = incomes
            .into_iter()
            .map(|(day, value)| Nav {
                annualized_rate: annualized.get(&day).copied(),
                day,
                value,
                rate: None,
                cumulative_value: None,
                source: "天天基金".to_string(),
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| left.day.cmp(&right.day));
        let rows = rows.split_off(rows.len().saturating_sub(limit));
        if rows.is_empty() {
            return Err(ProviderError::Missing("货币基金收益"));
        }
        return Ok(rows);
    }
    let payload = script_json(script, "Data_netWorthTrend")?;
    let rows = payload
        .as_array()
        .ok_or(ProviderError::Missing("Data_netWorthTrend"))?;
    let mut result = Vec::new();
    for row in rows
        .iter()
        .rev()
        .take(limit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let Some(millis) = row.get("x").and_then(Value::as_f64) else {
            continue;
        };
        let Some(value) = row.get("y").and_then(number) else {
            continue;
        };
        if value <= Decimal::ZERO {
            continue;
        }
        let Some(date) = DateTime::<Utc>::from_timestamp_millis(millis as i64) else {
            continue;
        };
        result.push(Nav {
            day: day(date),
            value,
            rate: row.get("equityReturn").and_then(number),
            annualized_rate: None,
            cumulative_value: None,
            source: "天天基金".to_string(),
        });
    }
    if result.is_empty() {
        return Err(ProviderError::Missing("历史净值序列"));
    }
    Ok(result)
}

pub fn decode_sina(value: &Value, fund: &Fund) -> Result<SinaSnapshot, ProviderError> {
    let status = value
        .get("result")
        .and_then(|result| result.get("status"))
        .and_then(|status| status.get("code"))
        .and_then(Value::as_i64);
    if status != Some(0) {
        return Err(ProviderError::Missing("新浪估值状态"));
    }
    let data = value
        .get("result")
        .and_then(|result| result.get("data"))
        .ok_or(ProviderError::Missing("新浪估值"))?;
    let base_day = data
        .get("worth_date")
        .and_then(Value::as_str)
        .and_then(normalized_day);
    let official = match (
        base_day.as_deref(),
        data.get("worth").and_then(number),
        data.get("worth_rate").and_then(number),
    ) {
        (Some(day_text), Some(worth), rate) if worth > Decimal::ZERO && !fund.is_money() => {
            Some(Nav {
                day: day_text.to_string(),
                value: worth,
                rate: rate.map(|rate| rate * Decimal::ONE_HUNDRED),
                annualized_rate: None,
                cumulative_value: None,
                source: "新浪财经".to_string(),
            })
        }
        _ => None,
    };
    // 新浪对同一只基金并行给两套盘中估值，两者都以「前一净值日」为基准：
    //   pre_nav / nav_pct   指数穿透模型，曲线平滑，与跟踪指数基本同步；
    //   pre_nav2 / nav2_pct 上一季度前十大重仓加权（官方口径即「存在滞后性」），
    //                       偶发单分钟坏点，个别日期整段冻结在陈旧净值上。
    // 实测 007339（2026-12-08 盘中）nav2_pct 在 09:36 落到 -2.55%、09:47 落到 -2.18%，
    // 相邻分钟分别是 -0.36% / -0.15%，而同期沪深300 仅 -0.30%；nav_pct 始终在 -0.4% 附近。
    //
    // 另有第三种情况：算不出估值的时刻，接口不返回空，而是塞一条「零变动」占位记录
    // （pre_nav2 恰好等于基准净值、nav2_pct 恒为 0，pre_nav 约为基准 1.0001 倍）。
    // 008282 在 2026-12-08 的 12 条记录里有 7 条是这种占位，界面就会一直停在 +0.01%。
    // 这类记录直接丢掉，宁可显示上一条真实估值及其时间，也不要显示假的 0。
    let base_value = official.as_ref().map(|nav| nav.value);
    let mut points = Vec::new();
    let mut standby = None;
    if let Some(rows) = data.get("networth").and_then(Value::as_array) {
        for row in rows {
            if row.get("symbol").and_then(Value::as_str) != Some(fund.code.as_str()) {
                continue;
            }
            let Some(day_text) = row
                .get("pre_date")
                .and_then(Value::as_str)
                .and_then(normalized_day)
            else {
                continue;
            };
            let Some(time_text) = row.get("min_time").and_then(Value::as_str) else {
                continue;
            };
            let Some(mut instant) = timestamp(&day_text, time_text) else {
                continue;
            };
            let market_day = if fund.is_cross_border() && time_text < "09:00" {
                instant -= chrono::Duration::days(1);
                day(instant)
            } else {
                day_text
            };
            let quote = |value_key: &str, rate_key: &str| -> Option<(Decimal, Decimal)> {
                let value = row
                    .get(value_key)
                    .and_then(number)
                    .filter(|value| *value > Decimal::ZERO)?;
                let percent = row
                    .get(rate_key)
                    .and_then(number)
                    .filter(|percent| *percent > -Decimal::ONE_HUNDRED)?;
                Some((value, percent))
            };
            let primary = quote("pre_nav", "nav_pct");
            let fallback = quote("pre_nav2", "nav2_pct");
            let Some(raw) = primary.or(fallback) else {
                continue;
            };
            let placeholder = base_value.is_some_and(|base| {
                row.get("pre_nav2").and_then(number) == Some(base)
                    && row
                        .get("nav2_pct")
                        .and_then(number)
                        .is_some_and(|percent| percent == Decimal::ZERO)
            });
            if placeholder {
                standby = Some((instant, market_day, raw));
                continue;
            }
            // 新浪有时只冻结其中一路：数值贴住基准净值、涨跌幅接近 0，
            // 另一路仍在正常跳动。此时把冻结的一路当作缺失，避免 0.0% 被合成进来。
            let primary = primary.filter(|(value, percent)| {
                !base_value.is_some_and(|base| {
                    frozen_at_base(*value, *percent, base)
                        && fallback.is_some_and(|(right_value, right_percent)| {
                            !frozen_at_base(right_value, right_percent, base)
                        })
                })
            });
            let fallback = fallback.filter(|(value, percent)| {
                !base_value.is_some_and(|base| {
                    frozen_at_base(*value, *percent, base)
                        && primary.is_some_and(|(left_value, left_percent)| {
                            !frozen_at_base(left_value, left_percent, base)
                        })
                })
            });
            if primary.is_none() && fallback.is_none() {
                continue;
            }
            points.push((instant, market_day, primary, fallback));
        }
    }
    points.sort_by(|left, right| left.0.cmp(&right.0));

    // 两条序列一致时取均值：两个模型误差部分独立，均值比任一单边更靠近真实净值。
    // 明显打架时只信更接近近期中枢的一方，避免单通道坏点把估值带偏。
    // 最后再做一次中位数滤波，兜住只持续一个采样点的尖刺；连续两次被否就说明是真行情，直接接受。
    const AGREE_PERCENT: &str = "0.8";
    const SPIKE_PERCENT: &str = "1.2";
    let agree_threshold = decimal(AGREE_PERCENT).unwrap_or_default();
    let spike_threshold = decimal(SPIKE_PERCENT).unwrap_or_default();
    let mut series = Vec::with_capacity(points.len());
    let mut window: Vec<(Decimal, Decimal)> = Vec::new();
    let mut window_day = String::new();
    let mut strikes = 0_u32;
    for (instant, market_day, primary, fallback) in points {
        if market_day != window_day {
            window.clear();
            strikes = 0;
            window_day = market_day.clone();
        }
        let picked = match (primary, fallback) {
            (Some((left_value, left_percent)), Some((right_value, right_percent))) => {
                if (left_percent - right_percent).abs() <= agree_threshold {
                    (
                        (left_value + right_value) / Decimal::TWO,
                        (left_percent + right_percent) / Decimal::TWO,
                    )
                } else if {
                    let reference = window.last().map_or(left_percent, |pair| pair.0);
                    (left_percent - reference).abs() <= (right_percent - reference).abs()
                } {
                    (left_value, left_percent)
                } else {
                    (right_value, right_percent)
                }
            }
            (Some(quote), None) | (None, Some(quote)) => quote,
            (None, None) => continue,
        };
        let (value, percent) = picked;
        let mut sample = window.clone();
        sample.push(picked);
        if sample.len() > 3 {
            sample.remove(0);
        }
        sample.sort_by(|left, right| left.0.cmp(&right.0));
        let median = sample[sample.len() / 2];
        // 比较的必须是涨跌幅，不能拿涨跌幅去减中位数的净值（两者单位不同）。
        let (value, percent) = if (percent - median.1).abs() > spike_threshold && strikes < 2 {
            strikes += 1;
            median
        } else {
            strikes = 0;
            window.push(picked);
            if window.len() > 3 {
                window.remove(0);
            }
            (value, percent)
        };
        series.push(Estimate {
            timestamp: SwiftDate::from_utc(instant),
            market_day,
            base_day: base_day.clone(),
            value,
            percent,
        });
    }
    // 全天都是占位记录时不能什么都不给，保留最后一条占位值兜底（此时约等于零变动）。
    if series.is_empty() {
        if let Some((instant, market_day, (value, percent))) = standby {
            series.push(Estimate {
                timestamp: SwiftDate::from_utc(instant),
                market_day,
                base_day: base_day.clone(),
                value,
                percent,
            });
        }
    }
    let estimate = series.last().cloned();
    Ok(SinaSnapshot {
        nav: official,
        estimate,
        series,
    })
}

fn frozen_at_base(value: Decimal, percent: Decimal, base: Decimal) -> bool {
    base > Decimal::ZERO
        && (value - base).abs() <= base * Decimal::new(4, 4)
        && percent.abs() <= Decimal::new(6, 2)
}

pub fn decode_indices(text: &str) -> Result<Vec<IndexQuote>, ProviderError> {
    let mut by_index = HashMap::new();
    for chunk in text.split(';') {
        let Some((key, payload)) = chunk.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let index = MarketIndex::DISPLAY_ORDER
            .into_iter()
            .find(|index| key == format!("v_{}", index.quote_key()));
        let Some(index) = index else {
            continue;
        };
        let fields = payload
            .trim_matches(|character| character == '"' || character == '\n' || character == '\r')
            .split('~')
            .collect::<Vec<_>>();
        if fields.len() < 34 {
            continue;
        }
        let (Some(value), Some(change), Some(rate)) =
            (decimal(fields[3]), decimal(fields[31]), decimal(fields[32]))
        else {
            continue;
        };
        if value <= Decimal::ZERO {
            continue;
        }
        let timestamp = normalized_timestamp(fields[30]);
        let turnover = if fields.len() > 35
            && matches!(
                index,
                MarketIndex::ShanghaiComposite | MarketIndex::ShenzhenComposite
            ) {
            fields[35].split('/').next_back().and_then(decimal)
        } else {
            None
        };
        let amount = fields
            .get(35)
            .and_then(|field| field.split('/').nth(2))
            .and_then(decimal)
            .filter(|value| *value > Decimal::ZERO);
        by_index.insert(
            index,
            IndexQuote {
                index,
                value,
                previous_close: decimal(fields[4]).filter(|value| *value > Decimal::ZERO),
                open: decimal(fields[5]).filter(|value| *value > Decimal::ZERO),
                high: decimal(fields[33]).filter(|value| *value > Decimal::ZERO),
                low: decimal(fields[34]).filter(|value| *value > Decimal::ZERO),
                change,
                rate,
                timestamp,
                turnover,
                volume: decimal(fields[6]).filter(|value| *value > Decimal::ZERO),
                amount,
            },
        );
    }
    let results = MarketIndex::DISPLAY_ORDER
        .into_iter()
        .filter_map(|index| by_index.remove(&index))
        .collect::<Vec<_>>();
    if results.is_empty() {
        return Err(ProviderError::Missing("指数报价"));
    }
    Ok(results)
}

pub fn decode_stock_quotes(text: &str, symbols: &HashSet<String>) -> HashMap<String, StockQuote> {
    let mut quotes = HashMap::new();
    for row in text.split(';') {
        let Some((key, payload)) = row.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let Some(symbol) = key.strip_prefix("v_") else {
            continue;
        };
        if !symbols.contains(symbol) {
            continue;
        }
        let fields = payload
            .trim_matches(|character| character == '"' || character == '\n' || character == '\r')
            .split('~')
            .collect::<Vec<_>>();
        if fields.len() < 33 {
            continue;
        }
        let (Some(price), Some(rate)) = (decimal(fields[3]), decimal(fields[32])) else {
            continue;
        };
        if price <= Decimal::ZERO {
            continue;
        }
        let Some(instant) = stock_timestamp(fields[30], symbol) else {
            continue;
        };
        quotes.insert(
            symbol.to_string(),
            StockQuote {
                rate,
                time: SwiftDate::from_utc(instant),
            },
        );
    }
    quotes
}

pub fn decode_etf_quotes(text: &str, symbols: &HashSet<String>) -> HashMap<String, EtfQuote> {
    let mut quotes = HashMap::new();
    for row in text.split(';') {
        let Some((key, payload)) = row.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let Some(symbol) = key.strip_prefix("v_") else {
            continue;
        };
        if !symbols.contains(symbol) {
            continue;
        }
        let fields = payload
            .trim_matches(|character| character == '"' || character == '\n' || character == '\r')
            .split('~')
            .collect::<Vec<_>>();
        if fields.len() < 83 {
            continue;
        }
        let (Some(price), Some(rate)) = (decimal(fields[3]), decimal(fields[32])) else {
            continue;
        };
        if price <= Decimal::ZERO {
            continue;
        }
        let Some(instant) = stock_timestamp(fields[30], symbol) else {
            continue;
        };
        let iopv = decimal(fields[78]).filter(|value| *value > Decimal::ZERO);
        let latest_nav = decimal(fields[81]).filter(|value| *value > Decimal::ZERO);
        let nav_rate = match (iopv, latest_nav) {
            (Some(iopv), Some(nav))
                if iopv >= nav * Decimal::new(5, 1) && iopv <= nav * Decimal::new(15, 1) =>
            {
                let nav_rate = (iopv / nav - Decimal::ONE) * Decimal::ONE_HUNDRED;
                (!nav_field_rolled_to_today(nav_rate, rate)).then_some(nav_rate)
            }
            _ => None,
        };
        quotes.insert(
            symbol.to_string(),
            EtfQuote {
                rate,
                nav_rate,
                time: SwiftDate::from_utc(instant),
            },
        );
    }
    quotes
}

/// 腾讯字段 81 在 ETF 公布当日净值前是昨日净值，公布后变成今日净值。
/// 滚动后 IOPV / 字段 81 只剩收盘溢价，幅度接近 0，会与二级市场涨跌明显背离。
fn nav_field_rolled_to_today(nav_rate: Decimal, price_rate: Decimal) -> bool {
    nav_rate.abs() <= Decimal::new(50, 2) && (nav_rate - price_rate).abs() >= Decimal::new(30, 2)
}

pub fn decode_futures_quotes(text: &str) -> Result<Vec<FuturesQuote>, ProviderError> {
    let mut by_instrument: HashMap<FuturesInstrument, FuturesQuote> = HashMap::new();
    for assignment in text.split(';') {
        let Some((key, payload)) = assignment.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let Some(raw) = key.strip_prefix("var hq_str_hf_") else {
            continue;
        };
        let Some(instrument) = FuturesInstrument::ALL
            .into_iter()
            .find(|instrument| instrument.raw() == raw)
        else {
            continue;
        };
        let Some(start) = payload.find('"') else {
            continue;
        };
        let Some(end) = payload.rfind('"') else {
            continue;
        };
        if start >= end {
            continue;
        }
        let fields = payload[start + 1..end].split(',').collect::<Vec<_>>();
        if fields.len() <= 12 {
            continue;
        }
        let Some(price) = decimal(fields[0]) else {
            continue;
        };
        let Some(instant) = timestamp(fields[12].trim(), fields[6].trim()) else {
            continue;
        };
        let quote = FuturesQuote {
            instrument,
            price,
            reference: decimal(fields[7]),
            time: SwiftDate::from_utc(instant),
            open: decimal(fields[8]),
            high: decimal(fields[4]),
            low: decimal(fields[5]),
            open_interest: decimal(fields[9]).filter(|value| *value > Decimal::ZERO),
        };
        match by_instrument.get(&instrument) {
            Some(existing) if existing.time.0 > quote.time.0 => {}
            _ => {
                by_instrument.insert(instrument, quote);
            }
        }
    }
    let results = FuturesInstrument::ALL
        .into_iter()
        .filter_map(|instrument| by_instrument.remove(&instrument))
        .collect::<Vec<_>>();
    if results.is_empty() {
        return Err(ProviderError::Missing("期货报价"));
    }
    Ok(results)
}

pub fn decode_custom_futures_quotes(text: &str, wanted: &[String]) -> Vec<CustomFuturesQuote> {
    let wanted = wanted.iter().cloned().collect::<HashSet<_>>();
    let mut quotes = Vec::new();
    for assignment in text.split(';') {
        let Some((key, payload)) = assignment.split_once('=') else {
            continue;
        };
        let Some(symbol) = key.trim().strip_prefix("var hq_str_hf_") else {
            continue;
        };
        if !wanted.contains(symbol) {
            continue;
        }
        let Some(start) = payload.find('"') else {
            continue;
        };
        let Some(end) = payload.rfind('"') else {
            continue;
        };
        if start >= end {
            continue;
        }
        let fields = payload[start + 1..end].split(',').collect::<Vec<_>>();
        if fields.len() <= 13 {
            continue;
        }
        let Some(price) = decimal(fields[0]) else {
            continue;
        };
        let Some(instant) = timestamp(fields[12].trim(), fields[6].trim()) else {
            continue;
        };
        quotes.push(CustomFuturesQuote {
            symbol: symbol.to_string(),
            name: fields[13].trim().to_string(),
            price,
            reference: decimal(fields[7]),
            time: SwiftDate::from_utc(instant),
            open: decimal(fields[8]),
            high: decimal(fields[4]),
            low: decimal(fields[5]),
            open_interest: decimal(fields[9]).filter(|value| *value > Decimal::ZERO),
        });
    }
    quotes.sort_by(|left, right| left.symbol.cmp(&right.symbol));
    quotes
}

pub fn decode_futures_suggest(text: &str) -> Vec<FuturesSuggestion> {
    let Some(start) = text.find('"') else {
        return Vec::new();
    };
    let Some(end) = text.rfind('"') else {
        return Vec::new();
    };
    if start >= end {
        return Vec::new();
    }
    let mut suggestions: Vec<FuturesSuggestion> = Vec::new();
    for entry in text[start + 1..end].split(';') {
        let fields = entry.split(',').collect::<Vec<_>>();
        if fields.len() < 7 || fields[1].trim() != "86" {
            continue;
        }
        let symbol = fields[3].trim().to_ascii_uppercase();
        if symbol.is_empty()
            || symbol.len() > 12
            || !symbol.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            continue;
        }
        let title = if fields[6].trim().is_empty() {
            fields[4].trim()
        } else {
            fields[6].trim()
        };
        if title.is_empty() || suggestions.iter().any(|item| item.symbol == symbol) {
            continue;
        }
        suggestions.push(FuturesSuggestion {
            symbol,
            title: title.to_string(),
            kind: "外盘期货".to_string(),
        });
    }
    suggestions
}

pub fn decode_futures_intraday(value: &Value) -> Result<FuturesIntraday, ProviderError> {
    let rows = value
        .get("result")
        .and_then(|result| result.get("data"))
        .and_then(|data| data.get("minLine_1d"))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("minLine_1d"))?;
    let first = rows
        .first()
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("首行"))?;
    if first.len() < 10 {
        return Err(ProviderError::Missing("首行字段"));
    }
    let reference = first.get(1).and_then(number);
    let mut points = BTreeMap::new();
    let mut averages = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(cells) = row.as_array() else {
            continue;
        };
        let offset = if index == 0 { 4 } else { 0 };
        if cells.len() < offset + 6 {
            continue;
        }
        let Some(price) = cells.get(offset + 1).and_then(number) else {
            continue;
        };
        let Some(stamp) = cells.get(offset + 5).and_then(Value::as_str) else {
            continue;
        };
        let parts = stamp.split(' ').collect::<Vec<_>>();
        if parts.len() != 2 {
            continue;
        }
        let Some(instant) = timestamp(parts[0], parts[1]) else {
            continue;
        };
        let key = instant.timestamp_millis();
        points.insert(
            key,
            PlotPoint {
                time: SwiftDate::from_utc(instant),
                value: price,
            },
        );
        if let Some(avg) = cells
            .get(offset + 4)
            .and_then(number)
            .filter(|value| *value != Decimal::ZERO)
        {
            averages.insert(
                key,
                PlotPoint {
                    time: SwiftDate::from_utc(instant),
                    value: avg,
                },
            );
        }
    }
    if points.is_empty() {
        return Err(ProviderError::Missing("期货分时"));
    }
    Ok(FuturesIntraday {
        reference,
        points: points.into_values().collect(),
        averages: Some(averages.into_values().collect()),
        session_end: None,
    })
}

fn futures_session_end(text: &str, symbol: &str, series: &FuturesIntraday) -> Option<SwiftDate> {
    let (key, payload) = text.trim().split_once('=')?;
    if key.trim() != format!("var hq_str_hf_{symbol}_i") {
        return None;
    }
    let mut fields = payload
        .trim()
        .strip_prefix('"')?
        .split('"')
        .next()?
        .split(',');
    let start = DateTime::from_timestamp(fields.nth(3)?.parse().ok()?, 0)?;
    let end = DateTime::from_timestamp(fields.next()?.parse().ok()?, 0)?;
    let first = series.points.first()?.time.to_utc()?;
    let last = series.points.last()?.time.to_utc()?;
    // The session metadata can roll over before the minute feed. Use it
    // only when it covers the same series (allow a closing-minute update).
    (first >= start
        && last <= end + chrono::Duration::minutes(1)
        && end > start
        && end - start <= chrono::Duration::days(4))
    .then(|| SwiftDate::from_utc(end))
}

pub fn decode_futures_daily(value: &Value) -> Result<Vec<FuturesCandle>, ProviderError> {
    let rows = value
        .get("result")
        .and_then(|result| result.get("data"))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("日 K"))?;
    let mut by_day: BTreeMap<i64, FuturesCandle> = BTreeMap::new();
    for row in rows {
        let Some(day_text) = row.get("date").and_then(Value::as_str) else {
            continue;
        };
        let Some(instant) = timestamp(day_text, "00:00") else {
            continue;
        };
        let (Some(open), Some(high), Some(low), Some(close)) = (
            row.get("open").and_then(number),
            row.get("high").and_then(number),
            row.get("low").and_then(number),
            row.get("close").and_then(number),
        ) else {
            continue;
        };
        if high < low {
            continue;
        }
        by_day.insert(
            instant.timestamp_millis(),
            FuturesCandle {
                day: SwiftDate::from_utc(instant),
                open,
                high,
                low,
                close,
            },
        );
    }
    if by_day.is_empty() {
        return Err(ProviderError::Missing("期货日 K"));
    }
    let values = by_day.into_values().collect::<Vec<_>>();
    Ok(values[values.len().saturating_sub(1500)..].to_vec())
}

pub fn decode_futures_five_minutes(
    value: &Value,
    instrument: FuturesInstrument,
    quote_day: Option<DateTime<Utc>>,
) -> Result<FuturesFiveSessions, ProviderError> {
    let days = value
        .get("result")
        .and_then(|result| result.get("data"))
        .and_then(|data| data.get(instrument.raw()))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("五日分时"))?;
    let mut sessions: Vec<FuturesSessionPrices> = Vec::new();
    let mut reference = None;
    for rows in days {
        let Some(rows) = rows.as_array() else {
            continue;
        };
        let Some(first) = rows.first().and_then(Value::as_array) else {
            continue;
        };
        if first.len() < 4 {
            continue;
        }
        let Some(day_text) = first[0].as_str() else {
            continue;
        };
        let Some(instant) = timestamp(day_text, "00:00") else {
            continue;
        };
        if sessions
            .last()
            .is_some_and(|session| session.day.0 >= SwiftDate::from_utc(instant).0)
        {
            continue;
        }
        let mut prices = Vec::new();
        if let Some(value) = first.get(first.len().saturating_sub(2)).and_then(number) {
            prices.push(value);
        }
        for row in rows.iter().skip(1) {
            let Some(cells) = row.as_array() else {
                continue;
            };
            if cells.len() < 3 {
                continue;
            }
            if let Some(value) = cells.get(1).and_then(number) {
                prices.push(value);
            }
        }
        if prices.len() < 2 {
            continue;
        }
        if sessions.is_empty() && first.len() >= 5 {
            reference = first.get(1).and_then(number);
        }
        sessions.push(FuturesSessionPrices {
            day: SwiftDate::from_utc(instant),
            prices,
        });
    }
    let cutoff_day = quote_day.unwrap_or_else(|| Utc::now() - chrono::Duration::days(3));
    let cutoff = day(cutoff_day);
    if sessions.len() < 5
        || sessions
            .last()
            .is_none_or(|session| day(session.day.to_utc().unwrap_or(cutoff_day)) < cutoff)
    {
        return Err(ProviderError::Missing("五日分时不足"));
    }
    let start = sessions.len() - 5;
    Ok(FuturesFiveSessions {
        sessions: sessions[start..].to_vec(),
        is_minute_series: true,
        reference,
    })
}

pub fn decode_breadth(value: &Value, source: &str) -> Result<MarketBreadth, ProviderError> {
    let rows = value
        .get("data")
        .and_then(|data| data.get("diff"))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("breadth.diff"))?;
    let sh = rows
        .iter()
        .find(|row| row.get("f12").and_then(Value::as_str) == Some("000001"))
        .ok_or(ProviderError::Missing("上证统计"))?;
    let sz = rows
        .iter()
        .find(|row| row.get("f12").and_then(Value::as_str) == Some("399001"))
        .ok_or(ProviderError::Missing("深证统计"))?;
    let sum = |field: &str| -> Option<Decimal> {
        let left = sh.get(field).and_then(number)?;
        let right = sz.get(field).and_then(number)?;
        if left < Decimal::ZERO || right < Decimal::ZERO {
            return None;
        }
        Some(left + right)
    };
    let turnover = sum("f6").ok_or(ProviderError::Missing("成交额"))?;
    if turnover <= Decimal::ZERO {
        return Err(ProviderError::Missing("成交额"));
    }
    let stamps = ["f124"]
        .into_iter()
        .flat_map(|field| {
            [sh, sz]
                .into_iter()
                .filter_map(move |row| row.get(field).and_then(number))
        })
        .filter_map(|value| DateTime::<Utc>::from_timestamp(value.to_i64()?, 0))
        .collect::<Vec<_>>();
    let as_of = shared_market_time(&stamps);
    if stamps.len() == 2 && as_of.is_none() {
        return Err(ProviderError::Missing("行情时间不一致"));
    }
    Ok(MarketBreadth {
        turnover,
        advancing: sum("f104").and_then(|value| value.to_i64()),
        flat: sum("f106").and_then(|value| value.to_i64()),
        declining: sum("f105").and_then(|value| value.to_i64()),
        as_of: as_of.map(SwiftDate::from_utc),
        source: source.to_string(),
        cached_counts_as_of: None,
    })
}

pub fn decode_sina_breadth(value: &Value) -> Result<MarketBreadth, ProviderError> {
    decode_sina_breadth_on(value, &latest_trading_day(Utc::now()))
}

pub fn decode_sina_breadth_on(
    value: &Value,
    as_of_day: &str,
) -> Result<MarketBreadth, ProviderError> {
    let rows = value
        .as_array()
        .ok_or(ProviderError::Missing("新浪全市场快照"))?;
    let mut advancing = 0_i64;
    let mut flat = 0_i64;
    let mut declining = 0_i64;
    let mut turnover = Decimal::ZERO;
    let mut latest_time = String::new();
    for row in rows {
        let Some(symbol) = row.get("symbol").and_then(Value::as_str) else {
            continue;
        };
        if !(symbol.starts_with("sh") || symbol.starts_with("sz")) {
            continue;
        }
        let Some(trade) = row.get("trade").and_then(number) else {
            continue;
        };
        if let Some(amount) = row.get("amount").and_then(number) {
            turnover += amount;
        }
        if trade <= Decimal::ZERO {
            continue;
        }
        let Some(change) = row.get("changepercent").and_then(number) else {
            continue;
        };
        if change > Decimal::ZERO {
            advancing += 1;
        } else if change < Decimal::ZERO {
            declining += 1;
        } else {
            flat += 1;
        }
        if let Some(ticktime) = row.get("ticktime").and_then(Value::as_str) {
            if ticktime > latest_time.as_str() {
                latest_time = ticktime.to_string();
            }
        }
    }
    if advancing + flat + declining == 0 {
        return Err(ProviderError::Missing("新浪涨跌家数"));
    }
    let as_of = if latest_time.is_empty() {
        None
    } else {
        timestamp(as_of_day, &latest_time).map(SwiftDate::from_utc)
    };
    Ok(MarketBreadth {
        turnover,
        advancing: Some(advancing),
        flat: Some(flat),
        declining: Some(declining),
        as_of,
        source: "新浪财经 · 全市场".to_string(),
        cached_counts_as_of: None,
    })
}

pub fn decode_flows(value: &Value, intraday: bool) -> Result<Vec<MarketFlow>, ProviderError> {
    let lines = value
        .get("data")
        .and_then(|data| data.get("klines"))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("klines"))?;
    let limit = Utc::now() + chrono::Duration::seconds(180);
    let mut flows = Vec::new();
    for line in lines {
        let Some(line) = line.as_str() else {
            continue;
        };
        let cells = line.split(',').collect::<Vec<_>>();
        if cells.len() < 6 {
            continue;
        }
        let stamp = cells[0].split(' ').collect::<Vec<_>>();
        let expected = if intraday { 2 } else { 1 };
        if stamp.len() != expected {
            continue;
        }
        let Some(instant) = timestamp(stamp[0], stamp.get(1).copied().unwrap_or("00:00")) else {
            continue;
        };
        if instant > limit {
            continue;
        }
        let amounts = cells[1..6]
            .iter()
            .map(|value| decimal(value))
            .collect::<Option<Vec<_>>>();
        let Some(amounts) = amounts.filter(|values| values.len() == 5) else {
            continue;
        };
        flows.push(MarketFlow {
            time: SwiftDate::from_utc(instant),
            main: amounts[0],
            small: amounts[1],
            medium: amounts[2],
            large: amounts[3],
            huge: amounts[4],
        });
    }
    if flows.is_empty() {
        return Err(ProviderError::Missing("资金流"));
    }
    flows.sort_by(|left, right| left.time.0.partial_cmp(&right.time.0).unwrap());
    Ok(flows)
}

pub fn decode_sectors(
    value: &Value,
    period: SectorPeriod,
) -> Result<Vec<SectorFlow>, ProviderError> {
    let rows = value
        .get("data")
        .and_then(|data| data.get("diff"))
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("sectors.diff"))?;
    let field = period.provider_field();
    let mut entries = rows
        .iter()
        .filter_map(|row| {
            Some(SectorFlow {
                code: row.get("f12")?.as_str()?.to_string(),
                name: row.get("f14")?.as_str()?.to_string(),
                amount: row.get(field).and_then(number)?,
            })
        })
        .collect::<Vec<_>>();
    if entries.is_empty() {
        return Err(ProviderError::Missing("板块资金"));
    }
    entries.sort_by(|left, right| {
        right
            .amount
            .cmp(&left.amount)
            .then_with(|| left.code.cmp(&right.code))
    });
    Ok(entries)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SinaSnapshot {
    pub nav: Option<Nav>,
    pub estimate: Option<Estimate>,
    pub series: Vec<Estimate>,
}

fn number(value: &Value) -> Option<Decimal> {
    match value {
        Value::String(text) => decimal(text),
        Value::Number(number) => Decimal::from_str(&number.to_string()).ok(),
        _ => None,
    }
}

fn normalized_day(input: &str) -> Option<String> {
    let cleaned = input.replace('-', "");
    if cleaned.len() != 8 || !cleaned.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let day_text = format!("{}-{}-{}", &cleaned[0..4], &cleaned[4..6], &cleaned[6..8]);
    timestamp(&day_text, "00:00").map(|_| day_text)
}

fn normalized_timestamp(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() == 14 && raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return format!(
            "{}-{}-{} {}:{}:{}",
            &raw[0..4],
            &raw[4..6],
            &raw[6..8],
            &raw[8..10],
            &raw[10..12],
            &raw[12..14]
        );
    }
    raw.replace('/', "-")
}

fn stock_timestamp(raw: &str, symbol: &str) -> Option<DateTime<Utc>> {
    let raw = raw.trim();
    if raw.len() == 14 && raw.bytes().all(|byte| byte.is_ascii_digit()) {
        let day_text = format!("{}-{}-{}", &raw[0..4], &raw[4..6], &raw[6..8]);
        let time = format!("{}:{}:{}", &raw[8..10], &raw[10..12], &raw[12..14]);
        return timestamp(&day_text, &time);
    }
    let parts = raw.split(' ').collect::<Vec<_>>();
    if parts.len() != 2 {
        return None;
    }
    let session = if symbol.starts_with("us") {
        united_states_session()
    } else if symbol.starts_with("hk") {
        hong_kong_session()
    } else {
        mainland_session()
    };
    session.timestamp(&parts[0].replace('/', "-"), parts[1])
}

fn shared_market_time(stamps: &[DateTime<Utc>]) -> Option<DateTime<Utc>> {
    if stamps.len() != 2 || day(stamps[0]) != day(stamps[1]) {
        return None;
    }
    stamps.iter().min().copied()
}

fn currency_series(
    script: &str,
    variable: &str,
) -> Result<BTreeMap<String, Decimal>, ProviderError> {
    let value = script_json(script, variable)?;
    let rows = value.as_array().ok_or(ProviderError::Missing("货币序列"))?;
    let mut result = BTreeMap::new();
    for row in rows {
        let Some(cells) = row.as_array() else {
            continue;
        };
        if cells.len() != 2 {
            continue;
        }
        let Some(millis) = cells[0].as_f64() else {
            continue;
        };
        let Some(value) = number(&cells[1]) else {
            continue;
        };
        let Some(date) = DateTime::<Utc>::from_timestamp_millis(millis as i64) else {
            continue;
        };
        result.insert(day(date), value);
    }
    Ok(result)
}

pub(crate) fn script_json(script: &str, variable: &str) -> Result<Value, ProviderError> {
    let marker = format!("var {variable}");
    let start = script
        .find(&marker)
        .ok_or_else(|| ProviderError::Missing("脚本变量"))?;
    let rest = &script[start + marker.len()..];
    let open = rest
        .find('[')
        .ok_or_else(|| ProviderError::Missing("脚本数组"))?;
    let mut depth = 0_i32;
    let mut quoted = false;
    let mut escaped = false;
    let mut end = None;
    for (offset, character) in rest[open..].char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                quoted = false;
            }
            continue;
        }
        match character {
            '"' => quoted = true,
            '[' | '{' => depth += 1,
            ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(open + offset + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end.ok_or_else(|| ProviderError::Missing("脚本数组结尾"))?;
    serde_json::from_str(&rest[open..end]).map_err(|error| ProviderError::Parse(error.to_string()))
}

// ---------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct FundUnitNavHistory {
    pub navs: Vec<Nav>,
    pub source_ref: String,
}

fn informative_nav_error(error: &ProviderError) -> bool {
    matches!(
        error,
        ProviderError::Request(_)
            | ProviderError::Parse(_)
            | ProviderError::ResponseTooLarge(_)
            | ProviderError::MissingSource(_)
    )
}

impl MarketClient {
    async fn fetch(
        &self,
        url: &str,
        query: &[(&str, &str)],
        referer: Option<&str>,
    ) -> Result<Vec<u8>, ProviderError> {
        let _permit = self.upstream_permit().await?;
        self.record_upstream_request();
        let mut request = self
            .http()
            .get(url)
            .header(reqwest::header::USER_AGENT, self.user_agent());
        if !query.is_empty() {
            request = request.query(query);
        }
        if let Some(referer) = referer {
            request = request.header(reqwest::header::REFERER, referer);
        }
        let result = async {
            let response = request.send().await?.error_for_status()?;
            crate::provider::read_response(response).await
        }
        .await;
        if result.is_err() {
            self.record_upstream_failure();
        }
        result
    }

    pub async fn catalog(&self) -> Result<Vec<Fund>, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.eastmoney.fund,
            "eastmoney.fund",
            "/js/fundcode_search.js",
        )?;
        let data = self.fetch(&url, &[], None).await?;
        decode_catalog(&data)
    }

    pub async fn search(&self, keyword: &str) -> Result<Vec<Fund>, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.eastmoney.fund_suggest,
            "eastmoney.fundSuggest",
            "/FundSearch/api/FundSearchAPI.ashx",
        )?;
        let data = self
            .fetch(&url, &[("key", keyword), ("m", "9")], None)
            .await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_search(&value)
    }

    pub async fn nav_history(&self, fund: &Fund, limit: usize) -> Result<Vec<Nav>, ProviderError> {
        let sources = self.sources();
        let api = self.endpoint(
            &sources.eastmoney.fund_api,
            "eastmoney.fundApi",
            "/f10/lsjz",
        )?;
        let referer = if sources.eastmoney.fund_f10.trim().is_empty() {
            None
        } else {
            Some(format!(
                "{}/jjjz_{}.html",
                sources.eastmoney.fund_f10.trim_end_matches('/'),
                fund.code
            ))
        };
        let primary = self
            .fetch(
                &api,
                &[
                    ("fundCode", &fund.code),
                    ("pageIndex", "1"),
                    ("pageSize", &limit.max(1).to_string()),
                ],
                referer.as_deref(),
            )
            .await
            .and_then(|data| {
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                decode_history(&value, fund.is_money())
            });
        if let Ok(navs) = primary {
            return Ok(navs);
        }
        let script_url = self.endpoint(
            &sources.eastmoney.fund,
            "eastmoney.fund",
            &format!("/pingzhongdata/{}.js", fund.code),
        )?;
        let script = self.fetch(&script_url, &[], None).await?;
        decode_history_script(&String::from_utf8_lossy(&script), fund.is_money(), limit)
    }

    pub async fn official_fund_unit_nav_history(
        &self,
        fund: &Fund,
        limit: usize,
    ) -> Result<FundUnitNavHistory, ProviderError> {
        if fund.is_money() {
            return Err(ProviderError::Missing("非货币基金单位净值"));
        }
        let sources = self.sources();
        let limit = limit.max(1);
        let archive = match self.endpoint(
            &sources.eastmoney.fund,
            "eastmoney.fund",
            &format!("/pingzhongdata/{}.js", fund.code),
        ) {
            Ok(url) => self
                .fetch(&url, &[], None)
                .await
                .and_then(|data| {
                    decode_history_script(&String::from_utf8_lossy(&data), false, limit)
                })
                .map(|navs| FundUnitNavHistory {
                    navs,
                    source_ref: format!("eastmoney.pingzhongdata:{}", fund.code),
                }),
            Err(error) => Err(error),
        };
        if let Ok(history) = archive {
            return Ok(history);
        }
        let archive_error = archive.err().expect("archive history is an error");
        let page = match self.endpoint(
            &sources.eastmoney.fund_api,
            "eastmoney.fundApi",
            "/f10/lsjz",
        ) {
            Ok(api) => {
                let referer = if sources.eastmoney.fund_f10.trim().is_empty() {
                    None
                } else {
                    Some(format!(
                        "{}/jjjz_{}.html",
                        sources.eastmoney.fund_f10.trim_end_matches('/'),
                        fund.code
                    ))
                };
                self.fetch(
                    &api,
                    &[
                        ("fundCode", &fund.code),
                        ("pageIndex", "1"),
                        ("pageSize", &limit.to_string()),
                    ],
                    referer.as_deref(),
                )
                .await
                .and_then(|data| {
                    let value: Value = serde_json::from_slice(&data)
                        .map_err(|error| ProviderError::Parse(error.to_string()))?;
                    decode_history(&value, false)
                })
                .map(|navs| FundUnitNavHistory {
                    navs,
                    source_ref: format!("eastmoney.lsjz:{}", fund.code),
                })
            }
            Err(error) => Err(error),
        };
        page.map_err(|page_error| {
            if informative_nav_error(&page_error) {
                page_error
            } else if informative_nav_error(&archive_error) {
                archive_error
            } else {
                page_error
            }
        })
    }

    pub async fn sina_snapshot(&self, fund: &Fund) -> Result<SinaSnapshot, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.sina.stock,
            "sina.stock",
            "/fundInfo/api/openapi.php/FdFundService.getEstimateNetworthPic",
        )?;
        let data = self.fetch(&url, &[("symbol", &fund.code)], None).await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_sina(&value, fund)
    }

    pub async fn indices(&self) -> Result<Vec<IndexQuote>, ProviderError> {
        let sources = self.sources();
        let codes = MarketIndex::DISPLAY_ORDER
            .iter()
            .map(|index| index.quote_key())
            .collect::<Vec<_>>()
            .join(",");
        let url = self.endpoint(&sources.tencent.qt, "tencent.qt", &format!("/q={codes}"))?;
        let data = self.fetch(&url, &[], None).await?;
        decode_indices(&String::from_utf8_lossy(&data))
    }

    pub async fn index_history(
        &self,
        index: MarketIndex,
        interval: IndexHistoryInterval,
    ) -> Result<Vec<Nav>, ProviderError> {
        let sources = self.sources();
        let naver = match index {
            MarketIndex::Sp500 => Some(("foreign", ".INX")),
            MarketIndex::Nasdaq => Some(("foreign", ".IXIC")),
            _ => index.naver_code(),
        };
        if let Some((market, code)) = naver {
            let url = self.endpoint(
                &sources.naver.stock,
                "naver.stock",
                &format!("/chart/{market}/index/{code}"),
            )?;
            let period = interval.naver_key();
            let data = self.fetch(&url, &[("periodType", period)], None).await?;
            let value: Value = serde_json::from_slice(&data)
                .map_err(|error| ProviderError::Parse(error.to_string()))?;
            return decode_naver_index_history(&value, code, period);
        }
        let url = self.endpoint(
            &sources.tencent.ifzq,
            "tencent.ifzq",
            "/appstock/app/fqkline/get",
        )?;
        let code = index.raw();
        let param = format!("{code},{},,,110,qfq", interval.key());
        let referer =
            (!sources.tencent.portal.trim().is_empty()).then_some(sources.tencent.portal.as_str());
        let data = self.fetch(&url, &[("param", &param)], referer).await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_tencent_index_history(&value, code, interval)
    }

    pub async fn index_bars(
        &self,
        index: MarketIndex,
        interval: IndexHistoryInterval,
    ) -> Result<IndexHistorySeries, ProviderError> {
        let sources = self.sources();
        let naver = match index {
            MarketIndex::Sp500 => Some(("foreign", ".INX")),
            MarketIndex::Nasdaq => Some(("foreign", ".IXIC")),
            _ => index.naver_code(),
        };
        if let Some((market, code)) = naver {
            let url = self.endpoint(
                &sources.naver.stock,
                "naver.stock",
                &format!("/chart/{market}/index/{code}"),
            )?;
            let period = interval.naver_key();
            let data = self.fetch(&url, &[("periodType", period)], None).await?;
            let value: Value = serde_json::from_slice(&data)
                .map_err(|error| ProviderError::Parse(error.to_string()))?;
            return decode_naver_index_bars(&value, code, interval);
        }
        let url = self.endpoint(
            &sources.tencent.ifzq,
            "tencent.ifzq",
            "/appstock/app/fqkline/get",
        )?;
        let code = index.raw();
        let param = format!("{code},{},,,110,qfq", interval.key());
        let referer =
            (!sources.tencent.portal.trim().is_empty()).then_some(sources.tencent.portal.as_str());
        let data = self.fetch(&url, &[("param", &param)], referer).await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_tencent_index_bars(&value, code, interval)
    }

    pub async fn index_daily_history(
        &self,
        index: MarketIndex,
        limit: usize,
    ) -> Result<Vec<Nav>, ProviderError> {
        let (secid, symbol) = match index {
            MarketIndex::ShanghaiComposite => ("1.000001", "sh000001"),
            MarketIndex::Csi300 => ("1.000300", "sh000300"),
            MarketIndex::ShenzhenComposite => ("0.399001", "sz399001"),
            MarketIndex::Chinext => ("0.399006", "sz399006"),
            _ => return Err(ProviderError::Missing("指数日线")),
        };
        let sources = self.sources();
        let url = self.endpoint(
            &sources.tencent.ifzq,
            "tencent.ifzq",
            "/appstock/app/fqkline/get",
        )?;
        let referer = if sources.tencent.portal.trim().is_empty() {
            None
        } else {
            Some(sources.tencent.portal.as_str())
        };
        let primary = self
            .fetch(
                &url,
                &[("param", &format!("{symbol},day,,,{limit},qfq"))],
                referer,
            )
            .await
            .and_then(|data| {
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                decode_tencent_daily(&value, symbol)
            });
        let mut rows = match primary {
            Ok(rows) => rows,
            Err(_) => {
                let data = self
                    .east_quote(
                        "/api/qt/stock/kline/get",
                        &[
                            ("secid", secid),
                            ("klt", "101"),
                            ("fqt", "1"),
                            ("lmt", &limit.max(1).to_string()),
                            ("end", "20500101"),
                            ("fields1", "f1,f2,f3,f4,f5,f6"),
                            ("fields2", "f51,f52,f53,f54,f55,f56,f57,f58,f59,f60,f61"),
                        ],
                        &["push2his", "push2", "push2delay"],
                    )
                    .await?;
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                decode_index_daily(&value)?
            }
        };
        if rows.len() > limit {
            rows = rows.split_off(rows.len() - limit);
        }
        Ok(rows)
    }

    async fn yahoo_index_chart(&self, symbol: &str) -> Result<Value, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.yahoo.query1,
            "yahoo.query1",
            &format!("/v8/finance/chart/{symbol}"),
        )?;
        let data = self
            .fetch(&url, &[("range", "1d"), ("interval", "5m")], None)
            .await?;
        serde_json::from_slice(&data).map_err(|error| ProviderError::Parse(error.to_string()))
    }

    async fn naver_index_trend(
        &self,
        index: MarketIndex,
        market: &str,
        code: &str,
    ) -> Result<IndexTrendData, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.naver.stock,
            "naver.stock",
            &format!("/chart/{market}/index/{code}"),
        )?;
        let data = self.fetch(&url, &[("periodType", "day")], None).await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_naver_index_trend(&value, index, code)
    }

    pub async fn asian_indices(&self) -> Vec<IndexQuote> {
        join_all(
            MarketIndex::EAST_ASIAN_INDICES
                .into_iter()
                .map(|index| async move {
                    if let Some((market, code)) = index.naver_code() {
                        if let Ok(trend) = self.naver_index_trend(index, market, code).await {
                            if let Some(quote) = index_quote_from_trend(index, &trend) {
                                return Some(quote);
                            }
                        }
                    }
                    let symbol = index.yahoo_symbol()?;
                    let chart = self.yahoo_index_chart(symbol).await.ok()?;
                    decode_yahoo_index_quote(&chart, index, symbol)
                }),
        )
        .await
        .into_iter()
        .flatten()
        .collect()
    }

    pub async fn index_trend(&self, index: MarketIndex) -> Result<IndexTrendData, ProviderError> {
        if let Some((market, code)) = index.naver_code() {
            if let Ok(trend) = self.naver_index_trend(index, market, code).await {
                return Ok(trend);
            }
        }
        if let Some(symbol) = index.yahoo_symbol() {
            let yahoo = self
                .yahoo_index_chart(symbol)
                .await
                .and_then(|chart| decode_yahoo_index_trend(&chart, symbol));
            if yahoo.is_ok() || !index.is_us() {
                return yahoo;
            }
            let secid = if index == MarketIndex::Sp500 {
                "100.SPX"
            } else {
                "100.NDX"
            };
            let data = self
                .east_quote(
                    "/api/qt/stock/trends2/get",
                    &[
                        ("secid", secid),
                        ("ndays", "1"),
                        ("fields1", "f1,f2,f3,f6,f7,f8"),
                        ("fields2", "f51,f53,f56"),
                    ],
                    &["push2his", "push2", "push2delay"],
                )
                .await?;
            let value: Value = serde_json::from_slice(&data)
                .map_err(|error| ProviderError::Parse(error.to_string()))?;
            return decode_eastmoney_index_trend(&value);
        }
        let sources = self.sources();
        let url = self.endpoint(
            &sources.tencent.ifzq,
            "tencent.ifzq",
            "/appstock/app/minute/query",
        )?;
        let data = self.fetch(&url, &[("code", index.raw())], None).await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_tencent_index_trend(&value, index)
    }

    pub async fn stock_history(
        &self,
        symbol: &str,
        range: StockHistoryRange,
    ) -> Result<StockHistory, ProviderError> {
        if !valid_quote_symbol(symbol) {
            return Err(ProviderError::Missing("可识别的股票市场和代码"));
        }
        let sources = self.sources();
        match self.tencent_stock_history(symbol, range, &sources).await {
            Ok(history) => Ok(history),
            Err(error) => match yahoo_stock_symbol(symbol) {
                Some(yahoo_symbol) if !sources.yahoo.query1.trim().is_empty() => {
                    self.yahoo_stock_history(&yahoo_symbol, range, &sources)
                        .await
                }
                _ => Err(error),
            },
        }
    }

    async fn tencent_stock_history(
        &self,
        symbol: &str,
        range: StockHistoryRange,
        sources: &Sources,
    ) -> Result<StockHistory, ProviderError> {
        const PATH: &str = "/appstock/app/fqkline/get";
        let mut url = self.endpoint(&sources.tencent.ifzq, "tencent.ifzq", PATH)?;
        let referer =
            (!sources.tencent.portal.trim().is_empty()).then_some(sources.tencent.portal.as_str());
        let limit = if matches!(range, StockHistoryRange::Recent) {
            300
        } else {
            640
        };
        let latest = match self
            .stock_history_page(&url, symbol, "", limit, referer)
            .await
        {
            Err(_) if sources.tencent.ifzq.trim_end_matches('/') == "https://web.ifzq.gtimg.cn" => {
                url = self.endpoint("https://ifzq.gtimg.cn", "tencent.ifzq", PATH)?;
                self.stock_history_page(&url, symbol, "", limit, referer)
                    .await?
            }
            result => result?,
        }
        .ok_or(ProviderError::Missing("个股日线"))?;
        if matches!(range, StockHistoryRange::Recent) {
            return Ok(latest);
        }

        let adjusted = latest.adjusted;
        let mut earliest = stock_history_date(&latest.prices[0].day)?;
        let cutoff = match range {
            StockHistoryRange::FiveYears => stock_history_date(&latest.prices.last().unwrap().day)?
                .checked_sub_months(Months::new(60)),
            _ => None,
        };
        let mut chunks = vec![latest.prices];
        while cutoff.is_none_or(|day| earliest > day) {
            let end = earliest
                .pred_opt()
                .ok_or_else(|| ProviderError::Parse("个股日线日期超出范围".into()))?;
            let Some(page) = self
                .stock_history_page(&url, symbol, &end.to_string(), limit, referer)
                .await?
            else {
                break;
            };
            if stock_history_date(&page.prices.last().unwrap().day)? > end {
                return Err(ProviderError::Parse("腾讯个股日线超出请求日期".into()));
            }
            if page.adjusted != adjusted {
                return Err(ProviderError::Parse("腾讯个股日线复权口径不一致".into()));
            }
            earliest = stock_history_date(&page.prices[0].day)?;
            chunks.push(page.prices);
        }
        Ok(StockHistory {
            adjusted,
            prices: chunks.into_iter().rev().flatten().collect(),
        })
    }

    async fn stock_history_page(
        &self,
        url: &str,
        symbol: &str,
        end: &str,
        limit: usize,
        referer: Option<&str>,
    ) -> Result<Option<StockHistory>, ProviderError> {
        let data = self
            .fetch(
                url,
                &[("param", &format!("{symbol},day,,{end},{limit},qfq"))],
                referer,
            )
            .await?;
        let value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_tencent_stock_history(&value, symbol)
    }

    async fn yahoo_stock_history(
        &self,
        symbol: &str,
        range: StockHistoryRange,
        sources: &Sources,
    ) -> Result<StockHistory, ProviderError> {
        let url = self.endpoint(
            &sources.yahoo.query1,
            "yahoo.query1",
            &format!("/v8/finance/chart/{symbol}"),
        )?;
        let now = Utc::now();
        let start = match range {
            StockHistoryRange::Recent => now.checked_sub_months(Months::new(13)),
            StockHistoryRange::FiveYears => now.checked_sub_months(Months::new(61)),
            StockHistoryRange::All => None,
        };
        // Explicit bounds keep Yahoo from returning monthly bars for its "max" range.
        let period1 = start
            .map_or(-2_208_988_800, |date| date.timestamp())
            .to_string();
        let period2 = (now.timestamp() + 86_400).to_string();
        let data = self
            .fetch(
                &url,
                &[
                    ("period1", &period1),
                    ("period2", &period2),
                    ("interval", "1d"),
                ],
                None,
            )
            .await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_yahoo_stock_history(&value, symbol)
    }

    pub async fn stock_quotes(
        &self,
        symbols: &HashSet<String>,
    ) -> Result<HashMap<String, StockQuote>, ProviderError> {
        let sources = self.sources();
        let mut symbols = symbols
            .iter()
            .filter(|symbol| valid_quote_symbol(symbol))
            .cloned()
            .collect::<Vec<_>>();
        symbols.sort();
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let mut quotes = HashMap::new();
        for batch in symbols.chunks(60) {
            let url = self.endpoint(
                &sources.tencent.qt,
                "tencent.qt",
                &format!("/q={}", batch.join(",")),
            )?;
            let data = self.fetch(&url, &[], None).await?;
            let text = String::from_utf8_lossy(&data);
            let wanted = batch.iter().cloned().collect::<HashSet<_>>();
            quotes.extend(decode_stock_quotes(&text, &wanted));
        }
        if quotes.is_empty() {
            return Err(ProviderError::Missing("个股报价"));
        }
        Ok(quotes)
    }

    pub async fn etf_quotes(
        &self,
        symbols: &HashSet<String>,
    ) -> Result<HashMap<String, EtfQuote>, ProviderError> {
        let sources = self.sources();
        let mut symbols = symbols
            .iter()
            .filter(|symbol| valid_quote_symbol(symbol))
            .cloned()
            .collect::<Vec<_>>();
        symbols.sort();
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let mut quotes = HashMap::new();
        for batch in symbols.chunks(60) {
            let url = self.endpoint(
                &sources.tencent.qt,
                "tencent.qt",
                &format!("/q={}", batch.join(",")),
            )?;
            let data = self.fetch(&url, &[], None).await?;
            let text = String::from_utf8_lossy(&data);
            let wanted = batch.iter().cloned().collect::<HashSet<_>>();
            quotes.extend(decode_etf_quotes(&text, &wanted));
        }
        if quotes.is_empty() {
            return Err(ProviderError::Missing("ETF 报价"));
        }
        Ok(quotes)
    }

    pub async fn etf_intraday(&self, symbol: &str) -> Result<EtfIntraday, ProviderError> {
        if !valid_quote_symbol(symbol) {
            return Err(ProviderError::Missing("ETF 代码"));
        }
        let sources = self.sources();
        let url = self.endpoint(
            &sources.tencent.ifzq,
            "tencent.ifzq",
            "/appstock/app/minute/query",
        )?;
        let data = self.fetch(&url, &[("code", symbol)], None).await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_etf_intraday(&value, symbol)
    }

    pub async fn futures_quotes(&self) -> Result<Vec<FuturesQuote>, ProviderError> {
        let sources = self.sources();
        let symbols = FuturesInstrument::ALL
            .iter()
            .map(|instrument| format!("hf_{}", instrument.raw()))
            .collect::<Vec<_>>()
            .join(",");
        let url = self.endpoint(&sources.sina.hq, "sina.hq", &format!("/list={symbols}"))?;
        let data = self.fetch(&url, &[], sina_referer(&sources)).await?;
        let (text, _, _) = GBK.decode(&data);
        decode_futures_quotes(&text)
    }

    pub async fn custom_futures_quotes(
        &self,
        symbols: &[String],
    ) -> Result<Vec<CustomFuturesQuote>, ProviderError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        let sources = self.sources();
        let list = symbols
            .iter()
            .map(|symbol| format!("hf_{symbol}"))
            .collect::<Vec<_>>()
            .join(",");
        let url = self.endpoint(&sources.sina.hq, "sina.hq", &format!("/list={list}"))?;
        let data = self.fetch(&url, &[], sina_referer(&sources)).await?;
        let (text, _, _) = GBK.decode(&data);
        let quotes = decode_custom_futures_quotes(&text, symbols);
        if quotes.is_empty() {
            return Err(ProviderError::Missing("期货报价"));
        }
        Ok(quotes)
    }

    pub async fn search_futures(
        &self,
        keyword: &str,
    ) -> Result<Vec<FuturesSuggestion>, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(&sources.sina.suggest, "sina.suggest", "/suggest/type=86")?;
        let data = self
            .fetch(&url, &[("key", keyword)], sina_referer(&sources))
            .await?;
        let (text, _, _) = GBK.decode(&data);
        Ok(decode_futures_suggest(&text))
    }

    pub async fn futures_intraday(
        &self,
        instrument: FuturesInstrument,
    ) -> Result<FuturesIntraday, ProviderError> {
        self.futures_intraday_raw(instrument.raw()).await
    }

    pub async fn futures_intraday_raw(
        &self,
        symbol: &str,
    ) -> Result<FuturesIntraday, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.sina.stock2,
            "sina.stock2",
            "/futures/api/openapi.php/GlobalFuturesService.getGlobalFuturesMinLine",
        )?;
        let quote_url = self.endpoint(&sources.sina.hq, "sina.hq", &format!("/list=hf_{symbol}_i"));
        let referer = sina_referer(&sources);
        let query = [("symbol", symbol)];
        let (data, session) = futures::join!(self.fetch(&url, &query, referer), async {
            self.fetch(&quote_url?, &[], referer).await
        });
        let value: Value = serde_json::from_slice(&data?)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        let mut series = decode_futures_intraday(&value)?;
        if let Ok(bytes) = session {
            let (text, _, _) = GBK.decode(&bytes);
            series.session_end = futures_session_end(&text, symbol, &series);
        }
        Ok(series)
    }

    pub async fn futures_daily(
        &self,
        instrument: FuturesInstrument,
    ) -> Result<Vec<FuturesCandle>, ProviderError> {
        self.futures_daily_raw(instrument.raw()).await
    }

    pub async fn futures_daily_raw(
        &self,
        symbol: &str,
    ) -> Result<Vec<FuturesCandle>, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.sina.stock2,
            "sina.stock2",
            "/futures/api/openapi.php/GlobalFuturesService.getGlobalFuturesDailyKLine",
        )?;
        let data = self
            .fetch(&url, &[("symbol", symbol)], sina_referer(&sources))
            .await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_futures_daily(&value)
    }

    pub async fn futures_five_sessions(
        &self,
        instrument: FuturesInstrument,
        quote_day: Option<DateTime<Utc>>,
    ) -> Result<FuturesFiveSessions, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.sina.stock2,
            "sina.stock2",
            "/futures/api/openapi.php/GlobalFuturesService.getGlobalFutures5MLine",
        )?;
        let data = self
            .fetch(
                &url,
                &[("symbol", instrument.raw())],
                sina_referer(&sources),
            )
            .await
            .and_then(|data| {
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                decode_futures_five_minutes(&value, instrument, quote_day)
            });
        if let Ok(sessions) = data {
            return Ok(sessions);
        }
        let candles = self.futures_daily(instrument).await?;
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
        if sessions.len() < 5 {
            return Err(ProviderError::Missing("五日行情"));
        }
        Ok(FuturesFiveSessions {
            reference: candles.iter().rev().nth(5).map(|candle| candle.close),
            sessions,
            is_minute_series: false,
        })
    }

    pub async fn market_breadth(&self) -> Result<MarketBreadth, ProviderError> {
        for host in ["push2", "push2delay"] {
            if let Ok(data) = self
                .east_quote(
                    "/api/qt/ulist.np/get",
                    &[
                        ("fltt", "2"),
                        ("fields", "f6,f12,f13,f104,f105,f106,f124"),
                        ("secids", "1.000001,0.399001"),
                    ],
                    &[host],
                )
                .await
            {
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                let label = if host == "push2" {
                    "东方财富"
                } else {
                    "东方财富 · 延时来源"
                };
                return decode_breadth(&value, label);
            }
        }
        if let Ok(breadth) = self.sina_market_breadth().await {
            return Ok(breadth);
        }
        let quotes = self.indices().await?;
        let sh = quotes
            .iter()
            .find(|quote| quote.index == MarketIndex::ShanghaiComposite)
            .and_then(|quote| quote.turnover)
            .ok_or(ProviderError::Missing("上证成交额"))?;
        let sz = quotes
            .iter()
            .find(|quote| quote.index == MarketIndex::ShenzhenComposite)
            .and_then(|quote| quote.turnover)
            .ok_or(ProviderError::Missing("深证成交额"))?;
        let mut stamps = Vec::new();
        for quote in quotes.iter().filter(|quote| {
            matches!(
                quote.index,
                MarketIndex::ShanghaiComposite | MarketIndex::ShenzhenComposite
            )
        }) {
            let parts = quote.timestamp.split(' ').collect::<Vec<_>>();
            if parts.len() == 2 {
                if let Some(instant) = timestamp(parts[0], parts[1]) {
                    stamps.push(instant);
                }
            }
        }
        Ok(MarketBreadth {
            turnover: sh + sz,
            advancing: None,
            flat: None,
            declining: None,
            as_of: shared_market_time(&stamps).map(SwiftDate::from_utc),
            source: "腾讯行情".to_string(),
            cached_counts_as_of: None,
        })
    }

    pub async fn sina_market_breadth(&self) -> Result<MarketBreadth, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.sina.vip,
            "sina.vip",
            "/quotes_service/api/json_v2.php/Market_Center.getHQNodeDataSimple",
        )?;
        let data = self
            .fetch(
                &url,
                &[
                    ("page", "1"),
                    ("num", "6000"),
                    ("sort", "symbol"),
                    ("asc", "1"),
                    ("node", "hs_a"),
                    ("symbol", ""),
                    ("_s_r_a", "page"),
                ],
                sina_referer(&sources),
            )
            .await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        let as_of_day = match self.indices().await {
            Ok(quotes) => quotes
                .iter()
                .filter(|quote| {
                    matches!(
                        quote.index,
                        MarketIndex::ShanghaiComposite | MarketIndex::ShenzhenComposite
                    )
                })
                .filter_map(|quote| quote.timestamp.split(' ').next())
                .max()
                .map(str::to_string),
            Err(_) => None,
        }
        .unwrap_or_else(|| latest_trading_day(Utc::now()));
        decode_sina_breadth_on(&value, &as_of_day)
    }

    pub async fn market_flows(&self) -> Result<MarketFlowSeries, ProviderError> {
        let intraday = self
            .east_quote(
                "/api/qt/stock/fflow/kline/get",
                &[
                    ("lmt", "0"),
                    ("klt", "1"),
                    ("secid", "1.000001"),
                    ("secid2", "0.399001"),
                    ("fields1", "f1,f2,f3,f7"),
                    (
                        "fields2",
                        "f51,f52,f53,f54,f55,f56,f57,f58,f59,f60,f61,f62,f63",
                    ),
                ],
                &["push2", "push2delay", "push2his"],
            )
            .await
            .and_then(|data| {
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                decode_flows(&value, true)
            });
        if let Ok(points) = intraday {
            return Ok(MarketFlowSeries {
                points,
                intraday: true,
                source: "东方财富".to_string(),
            });
        }
        let daily = self
            .east_quote(
                "/api/qt/stock/fflow/daykline/get",
                &[
                    ("lmt", "20"),
                    ("klt", "101"),
                    ("secid", "1.000001"),
                    ("secid2", "0.399001"),
                    ("fields1", "f1,f2,f3,f7"),
                    ("fields2", "f51,f52,f53,f54,f55,f56"),
                ],
                &["push2his", "push2", "push2delay"],
            )
            .await
            .and_then(|data| {
                let value: Value = serde_json::from_slice(&data)
                    .map_err(|error| ProviderError::Parse(error.to_string()))?;
                decode_flows(&value, false)
            });
        if let Ok(points) = daily {
            return Ok(MarketFlowSeries {
                points,
                intraday: false,
                source: "东方财富".to_string(),
            });
        }
        self.sina_market_flows().await
    }

    pub async fn sina_market_flows(&self) -> Result<MarketFlowSeries, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.sina.vip,
            "sina.vip",
            "/quotes_service/api/json_v2.php/MoneyFlow.ssl_bkzj_bk",
        )?;
        let snapshot = self
            .fetch(
                &url,
                &[
                    ("page", "1"),
                    ("num", "500"),
                    ("sort", "netamount"),
                    ("asc", "0"),
                    ("fenlei", "0"),
                ],
                sina_referer(&sources),
            )
            .await?;
        let snapshot: Value = serde_json::from_slice(&snapshot)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        let rows = snapshot
            .as_array()
            .ok_or(ProviderError::Missing("新浪行业资金流"))?;
        let sectors = rows
            .iter()
            .filter_map(|row| {
                Some((
                    row.get("category")?.as_str()?.to_string(),
                    row.get("netamount").and_then(number).unwrap_or_default(),
                ))
            })
            .collect::<Vec<_>>();
        if sectors.is_empty() {
            return Err(ProviderError::Missing("新浪行业资金流"));
        }
        let current = sectors.iter().map(|(_, amount)| *amount).sum::<Decimal>();
        let tasks = sectors.iter().map(|(category, _)| {
            let category = category.clone();
            async move { self.sina_sector_flow_history(&category).await }
        });
        let histories = join_all(tasks).await;
        let mut by_day: BTreeMap<String, Decimal> = BTreeMap::new();
        for history in histories.into_iter().flatten() {
            for (day_text, amount) in history {
                *by_day.entry(day_text).or_default() += amount;
            }
        }
        let now = Utc::now();
        let current_day = latest_trading_day(now);
        let current_time = if current_day == day(now) {
            now.with_timezone(&Shanghai).format("%H:%M").to_string()
        } else {
            "15:00".to_string()
        };
        by_day.insert(current_day.clone(), current);
        let mut points = by_day
            .into_iter()
            .filter_map(|(day_text, amount)| {
                let time_text = if day_text == current_day {
                    current_time.as_str()
                } else {
                    "15:00"
                };
                let instant = timestamp(&day_text, time_text)?;
                Some(MarketFlow {
                    time: SwiftDate::from_utc(instant),
                    main: amount,
                    small: Decimal::ZERO,
                    medium: Decimal::ZERO,
                    large: Decimal::ZERO,
                    huge: Decimal::ZERO,
                })
            })
            .collect::<Vec<_>>();
        if points.is_empty() {
            return Err(ProviderError::Missing("新浪资金流日期"));
        }
        let keep = points.len().saturating_sub(20);
        points.drain(..keep);
        Ok(MarketFlowSeries {
            points,
            intraday: false,
            source: "新浪财经 · 行业汇总（备用）".to_string(),
        })
    }

    async fn sina_sector_flow_history(&self, category: &str) -> Option<Vec<(String, Decimal)>> {
        let sources = self.sources();
        let url = self
            .endpoint(
                &sources.sina.vip,
                "sina.vip",
                "/quotes_service/api/json_v2.php/MoneyFlow.ssl_bkzj_zjlrqs",
            )
            .ok()?;
        let data = self
            .fetch(
                &url,
                &[
                    ("page", "1"),
                    ("num", "20"),
                    ("sort", "opendate"),
                    ("asc", "0"),
                    ("bankuai", category),
                ],
                sina_referer(&sources),
            )
            .await
            .ok()?;
        let value: Value = serde_json::from_slice(&data).ok()?;
        let rows = value.as_array()?;
        Some(
            rows.iter()
                .filter_map(|row| {
                    let day_text = row.get("opendate")?.as_str()?.to_string();
                    let amount = row
                        .get("r0_net")
                        .and_then(number)
                        .or_else(|| row.get("netamount").and_then(number))?;
                    Some((day_text, amount))
                })
                .collect(),
        )
    }

    pub async fn sector_flows(
        &self,
        category: SectorCategory,
        period: SectorPeriod,
    ) -> Result<Vec<SectorFlow>, ProviderError> {
        let sources = self.sources();
        let url = self.endpoint(
            &sources.eastmoney.data,
            "eastmoney.data",
            "/dataapi/bkzj/getbkzj",
        )?;
        let data = self
            .fetch(
                &url,
                &[
                    ("key", period.provider_field()),
                    ("code", category.provider_code()),
                ],
                None,
            )
            .await?;
        let value: Value = serde_json::from_slice(&data)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        decode_sectors(&value, period)
    }

    async fn east_quote(
        &self,
        path: &str,
        query: &[(&str, &str)],
        hosts: &[&str],
    ) -> Result<Vec<u8>, ProviderError> {
        let sources = self.sources();
        let mut last_error = ProviderError::Missing("东方财富接口");
        for host in hosts {
            let base = match *host {
                "push2" => &sources.eastmoney.push2,
                "push2his" => &sources.eastmoney.push2his,
                "push2delay" => &sources.eastmoney.push2delay,
                _ => continue,
            };
            let url = match self.endpoint(base, "eastmoney.push2", path) {
                Ok(url) => url,
                Err(error) => {
                    last_error = error;
                    continue;
                }
            };
            let referer = if sources.eastmoney.data.trim().is_empty() {
                None
            } else {
                Some(format!("{}/zjlx/dpzjlx.html", sources.eastmoney.data))
            };
            match self.fetch(&url, query, referer.as_deref()).await {
                Ok(data) => return Ok(data),
                Err(error) => last_error = error,
            }
        }
        Err(last_error)
    }
}

fn sina_referer(sources: &Sources) -> Option<&str> {
    if sources.sina.finance.trim().is_empty() {
        None
    } else {
        Some(sources.sina.finance.as_str())
    }
}

pub fn valid_quote_symbol(symbol: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if let Some(code) = symbol
        .strip_prefix("sh")
        .or_else(|| symbol.strip_prefix("sz"))
        .or_else(|| symbol.strip_prefix("bj"))
    {
        return code.len() == 6 && digits(code);
    }
    if let Some(code) = symbol.strip_prefix("hk") {
        return code.len() == 5 && digits(code);
    }
    if let Some(code) = symbol.strip_prefix("us") {
        let mut parts = code.split('.');
        let Some(ticker) = parts.next() else {
            return false;
        };
        if ticker.is_empty()
            || ticker.len() > 8
            || !ticker
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_uppercase())
            || !ticker
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        {
            return false;
        }
        return match parts.next() {
            None => true,
            Some(suffix) => {
                parts.next().is_none()
                    && !suffix.is_empty()
                    && suffix.len() <= 4
                    && suffix
                        .bytes()
                        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            }
        };
    }
    false
}

pub fn etf_quote_symbol(code: &str) -> Option<String> {
    if !Fund::valid_code(code) {
        return None;
    }
    match code.as_bytes().first().copied()? {
        b'5' | b'6' => Some(format!("sh{code}")),
        b'0' | b'1' | b'3' => Some(format!("sz{code}")),
        _ => None,
    }
}

pub fn decode_tencent_index_trend(
    value: &Value,
    index: MarketIndex,
) -> Result<IndexTrendData, ProviderError> {
    let source = value
        .get("data")
        .and_then(|data| data.get(index.raw()))
        .ok_or(ProviderError::Missing("腾讯指数分时"))?;
    let series = source
        .get("data")
        .ok_or(ProviderError::Missing("分时数据"))?;
    let raw_day = series
        .get("date")
        .and_then(Value::as_str)
        .filter(|day| day.len() == 8)
        .ok_or(ProviderError::Missing("分时日期"))?;
    let day_text = format!("{}-{}-{}", &raw_day[0..4], &raw_day[4..6], &raw_day[6..8]);
    let rows = series
        .get("data")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("分时行"))?;
    let mut points = Vec::new();
    let mut volumes = Vec::new();
    let mut previous_volume: Option<Decimal> = None;
    for row in rows {
        let Some(row) = row.as_str() else {
            continue;
        };
        let parts = row.split_whitespace().collect::<Vec<_>>();
        if parts.len() < 2 || parts[0].len() != 4 {
            continue;
        }
        let time = format!("{}:{}", &parts[0][0..2], &parts[0][2..4]);
        let Some(instant) = timestamp(&day_text, &time) else {
            continue;
        };
        let Some(price) = decimal(parts[1]) else {
            continue;
        };
        points.push(PlotPoint {
            time: SwiftDate::from_utc(instant),
            value: price,
        });
        if let Some(cumulative) = parts.get(2).and_then(|value| decimal(value)) {
            if cumulative >= Decimal::ZERO {
                let volume = previous_volume
                    .map(|previous| (cumulative - previous).max(Decimal::ZERO))
                    .unwrap_or(cumulative);
                previous_volume = Some(cumulative);
                volumes.push(PlotPoint {
                    time: SwiftDate::from_utc(instant),
                    value: volume,
                });
            }
        }
    }
    if points.is_empty() {
        return Err(ProviderError::Missing("指数分时"));
    }
    let previous_close = source
        .get("qt")
        .and_then(|quotes| quotes.get(index.raw()))
        .and_then(Value::as_array)
        .and_then(|quote| quote.get(4))
        .and_then(number);
    Ok(IndexTrendData {
        source: "腾讯行情".to_string(),
        points,
        previous_close,
        volumes: (!volumes.is_empty()).then_some(volumes),
    })
}

pub fn decode_etf_intraday(value: &Value, symbol: &str) -> Result<EtfIntraday, ProviderError> {
    let source = value
        .get("data")
        .and_then(|data| data.get(symbol))
        .ok_or(ProviderError::Missing("腾讯 ETF 分时"))?;
    let series = source
        .get("data")
        .ok_or(ProviderError::Missing("ETF 分时数据"))?;
    let raw_day = series
        .get("date")
        .and_then(Value::as_str)
        .filter(|day| day.len() == 8)
        .ok_or(ProviderError::Missing("ETF 分时日期"))?;
    let day_text = format!("{}-{}-{}", &raw_day[0..4], &raw_day[4..6], &raw_day[6..8]);
    let rows = series
        .get("data")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("ETF 分时行"))?;
    let mut points = Vec::new();
    for row in rows {
        let Some(row) = row.as_str() else {
            continue;
        };
        let parts = row.split_whitespace().collect::<Vec<_>>();
        if parts.len() < 2 || parts[0].len() != 4 {
            continue;
        }
        let time = format!("{}:{}", &parts[0][0..2], &parts[0][2..4]);
        let Some(instant) = timestamp(&day_text, &time) else {
            continue;
        };
        let Some(price) = decimal(parts[1]) else {
            continue;
        };
        if price <= Decimal::ZERO {
            continue;
        }
        points.push(PlotPoint {
            time: SwiftDate::from_utc(instant),
            value: price,
        });
    }
    if points.is_empty() {
        return Err(ProviderError::Missing("ETF 分时"));
    }
    let quote = source
        .get("qt")
        .and_then(|quotes| quotes.get(symbol))
        .and_then(Value::as_array);
    let previous_nav = quote
        .and_then(|quote| quote.get(81))
        .and_then(number)
        .filter(|value| *value > Decimal::ZERO);
    let price_rate = quote.and_then(|quote| quote.get(32)).and_then(number);
    let previous_nav = match (previous_nav, price_rate, points.last()) {
        (Some(nav), Some(price_rate), Some(last)) => {
            let implied = (last.value / nav - Decimal::ONE) * Decimal::ONE_HUNDRED;
            (!nav_field_rolled_to_today(implied, price_rate)).then_some(nav)
        }
        _ => previous_nav,
    };
    Ok(EtfIntraday {
        day: day_text,
        points,
        previous_nav,
    })
}

fn yahoo_stock_symbol(symbol: &str) -> Option<String> {
    if let Some(code) = symbol.strip_prefix("sh") {
        return Some(format!("{code}.SS"));
    }
    if let Some(code) = symbol.strip_prefix("sz") {
        return Some(format!("{code}.SZ"));
    }
    if let Some(code) = symbol.strip_prefix("hk") {
        return Some(format!("{:0>4}.HK", code.trim_start_matches('0')));
    }
    symbol.strip_prefix("us").map(|code| code.replace('.', "-"))
}

fn decode_yahoo_stock_history(value: &Value, symbol: &str) -> Result<StockHistory, ProviderError> {
    let result = &value["chart"]["result"][0];
    let meta = &result["meta"];
    if meta["symbol"].as_str() != Some(symbol) || meta["dataGranularity"].as_str() != Some("1d") {
        return Err(ProviderError::Missing("Yahoo 个股日线"));
    }
    let timezone = meta["exchangeTimezoneName"]
        .as_str()
        .and_then(|name| name.parse::<chrono_tz::Tz>().ok())
        .ok_or(ProviderError::Missing("Yahoo 交易所时区"))?;
    let times = result["timestamp"]
        .as_array()
        .ok_or(ProviderError::Missing("Yahoo timestamp"))?;
    let closes = result["indicators"]["quote"][0]["close"]
        .as_array()
        .ok_or(ProviderError::Missing("Yahoo close"))?;
    let mut prices = BTreeMap::new();
    for (time, close) in times.iter().zip(closes) {
        let Some(instant) = time
            .as_i64()
            .and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0))
        else {
            continue;
        };
        let Some(value) = number(close).filter(|price| *price > Decimal::ZERO) else {
            continue;
        };
        let day = instant.with_timezone(&timezone).date_naive();
        prices.insert(
            day,
            Nav {
                day: day.to_string(),
                value,
                rate: None,
                annualized_rate: None,
                cumulative_value: None,
                source: "Yahoo Finance".to_string(),
            },
        );
    }
    if prices.is_empty() {
        return Err(ProviderError::Missing("Yahoo 个股日线"));
    }
    Ok(StockHistory {
        adjusted: false,
        prices: prices.into_values().collect(),
    })
}

#[cfg(test)]
#[test]
fn yahoo_stock_history_uses_exchange_dates_and_rejects_monthly_bars() {
    let mut payload = serde_json::json!({"chart": {"result": [{
        "meta": {
            "symbol": "688825.SS",
            "dataGranularity": "1d",
            "exchangeTimezoneName": "Asia/Shanghai"
        },
        "timestamp": [0, -3600, 86400],
        "indicators": {"quote": [{"close": [49.0, 50.0, null]}]}
    }]}});
    let history = decode_yahoo_stock_history(&payload, "688825.SS").unwrap();
    assert_eq!(history.prices.len(), 1);
    assert_eq!(history.prices[0].day, "1970-01-01");
    assert_eq!(history.prices[0].value, Decimal::new(50, 0));
    assert_eq!(history.prices[0].source, "Yahoo Finance");
    assert!(!history.adjusted);
    assert!(decode_yahoo_stock_history(&payload, "600150.SS").is_err());
    payload["chart"]["result"][0]["meta"]["dataGranularity"] = serde_json::json!("1mo");
    assert!(decode_yahoo_stock_history(&payload, "688825.SS").is_err());
    assert_eq!(yahoo_stock_symbol("hk00700").as_deref(), Some("0700.HK"));
    assert_eq!(yahoo_stock_symbol("usBRK.B").as_deref(), Some("BRK-B"));
}

fn decode_naver_index_history(
    value: &Value,
    code: &str,
    period: &str,
) -> Result<Vec<Nav>, ProviderError> {
    if value["code"].as_str() != Some(code) || value["periodType"].as_str() != Some(period) {
        return Err(ProviderError::Missing("Naver 指数历史走势"));
    }
    let rows = value["priceInfos"]
        .as_array()
        .ok_or(ProviderError::Missing("Naver 指数历史点位"))?;
    let mut prices = BTreeMap::new();
    for row in rows {
        let Some(day) = row["localDate"]
            .as_str()
            .and_then(|day| NaiveDate::parse_from_str(day, "%Y%m%d").ok())
        else {
            continue;
        };
        if let Some(value) = number(&row["closePrice"]).filter(|price| *price > Decimal::ZERO) {
            prices.insert(day, value);
        }
    }
    if prices.is_empty() {
        return Err(ProviderError::Missing("Naver 指数历史点位"));
    }
    Ok(prices
        .into_iter()
        .map(|(day, value)| Nav {
            day: day.to_string(),
            value,
            rate: None,
            annualized_rate: None,
            cumulative_value: None,
            source: "Naver Finance".to_string(),
        })
        .collect())
}

fn decode_naver_index_bars(
    value: &Value,
    code: &str,
    interval: IndexHistoryInterval,
) -> Result<IndexHistorySeries, ProviderError> {
    if value["code"].as_str() != Some(code)
        || value["periodType"].as_str() != Some(interval.naver_key())
    {
        return Err(ProviderError::Missing("Naver 指数 K 线"));
    }
    let rows = value["priceInfos"]
        .as_array()
        .ok_or(ProviderError::Missing("Naver 指数 K 线"))?;
    let mut bars = BTreeMap::new();
    for row in rows {
        let Some(day) = row["localDate"]
            .as_str()
            .and_then(|day| NaiveDate::parse_from_str(day, "%Y%m%d").ok())
        else {
            continue;
        };
        let Some(close) = number(&row["closePrice"]).filter(|price| *price > Decimal::ZERO) else {
            continue;
        };
        let open = number(&row["openPrice"])
            .filter(|price| *price > Decimal::ZERO)
            .unwrap_or(close);
        let high = number(&row["highPrice"])
            .filter(|price| *price > Decimal::ZERO)
            .unwrap_or_else(|| open.max(close));
        let low = number(&row["lowPrice"])
            .filter(|price| *price > Decimal::ZERO)
            .unwrap_or_else(|| open.min(close));
        if high < low {
            continue;
        }
        bars.insert(
            day,
            IndexBar {
                day: day.to_string(),
                open,
                high,
                low,
                close,
                volume: number(&row["accumulatedTradingVolume"])
                    .filter(|value| *value >= Decimal::ZERO),
                amount: None,
            },
        );
    }
    if bars.is_empty() {
        return Err(ProviderError::Missing("Naver 指数 K 线"));
    }
    Ok(IndexHistorySeries {
        bars: bars.into_values().collect(),
        source: "Naver Finance".to_string(),
        interval: interval.key().to_string(),
    })
}

#[cfg(test)]
#[test]
fn index_history_uses_requested_frequency_and_calendar_cutoff() {
    let interval = IndexHistoryInterval::for_months(1).unwrap();
    let payload = serde_json::json!({
        "code": ".INX",
        "periodType": "dayCandle",
        "priceInfos": [
            {"localDate": "20240331", "closePrice": 103},
            {"localDate": "20240228", "closePrice": 99},
            {"localDate": "20240229", "closePrice": 100}
        ]
    });
    let rows = decode_naver_index_history(&payload, ".INX", interval.naver_key()).unwrap();
    let filtered = filter_index_history(rows, 1);
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].day, "2024-02-29");
    assert!(decode_naver_index_history(&payload, ".IXIC", interval.naver_key()).is_err());

    let interval = IndexHistoryInterval::for_months(60).unwrap();
    let payload = serde_json::json!({"data":{"sh000001":{
        "day":[["2024-02-28", 0, 98]],
        "month":[["2019-03-31", 0, 100], ["2024-03-31", 0, 120]]
    }}});
    let rows = decode_tencent_index_history(&payload, "sh000001", interval).unwrap();
    assert_eq!(filter_index_history(rows, 60).len(), 2);
}

#[cfg(test)]
#[test]
fn index_bars_decode_open_high_low_close_and_volume() {
    let dec = |value: &str| Decimal::from_str(value).unwrap();
    let interval = IndexHistoryInterval::for_months(1).unwrap();
    let naver = serde_json::json!({
        "code": ".INX",
        "periodType": "dayCandle",
        "priceInfos": [
            {
                "localDate": "20261211",
                "openPrice": 7035.73,
                "highPrice": 7124.74,
                "lowPrice": 7029.13,
                "closePrice": 7066.17,
                "accumulatedTradingVolume": 3638493087u64
            }
        ]
    });
    let series = decode_naver_index_bars(&naver, ".INX", interval).unwrap();
    assert_eq!(series.interval, "day");
    assert_eq!(series.bars.len(), 1);
    assert_eq!(series.bars[0].open, dec("7035.73"));
    assert_eq!(series.bars[0].high, dec("7124.74"));
    assert_eq!(series.bars[0].low, dec("7029.13"));
    assert_eq!(series.bars[0].close, dec("7066.17"));
    assert_eq!(series.bars[0].volume, Some(dec("3638493087")));

    let tencent = serde_json::json!({"data":{"sh000001":{
        "day": [
            ["2026-12-11", "3616.700", "3629.100", "3634.020", "3604.430", "558403534.000"],
            ["2026-12-14", "3630.060", "3632.590", "3648.410", "3622.700", "517912118"]
        ]
    }}});
    let series = decode_tencent_index_bars(&tencent, "sh000001", interval).unwrap();
    assert_eq!(series.bars.len(), 2);
    assert_eq!(series.bars[1].day, "2026-12-14");
    assert_eq!(series.bars[1].open, dec("3630.06"));
    assert_eq!(series.bars[1].close, dec("3632.59"));
    assert_eq!(series.bars[1].high, dec("3648.41"));
    assert_eq!(series.bars[1].low, dec("3622.70"));
    assert_eq!(series.bars[1].volume, Some(dec("517912118")));
}

fn decode_naver_index_trend(
    value: &Value,
    index: MarketIndex,
    code: &str,
) -> Result<IndexTrendData, ProviderError> {
    if value["code"].as_str() != Some(code) || value["periodType"].as_str() != Some("day") {
        return Err(ProviderError::Missing("Naver 指数分时"));
    }
    let trade_day = value["tradeBaseAt"]
        .as_str()
        .and_then(|day| NaiveDate::parse_from_str(day, "%Y%m%d").ok())
        .ok_or(ProviderError::Missing("Naver 分时日期"))?;
    let session = index_session(index);
    let zone: chrono_tz::Tz = session
        .time_zone
        .parse()
        .map_err(|_| ProviderError::Missing("指数交易所时区"))?;
    let rows = value["priceInfos"]
        .as_array()
        .ok_or(ProviderError::Missing("Naver 分时点位"))?;
    let mut points = BTreeMap::new();
    for row in rows {
        let Some(local) = row["localDateTime"]
            .as_str()
            .and_then(|raw| NaiveDateTime::parse_from_str(raw, "%Y%m%d%H%M%S").ok())
            .filter(|local| local.date() == trade_day)
        else {
            continue;
        };
        let Some(instant) = zone
            .from_local_datetime(&local)
            .single()
            .map(|date| date.with_timezone(&Utc))
        else {
            continue;
        };
        if session.position(instant).is_none() {
            continue;
        }
        if let Some(price) = number(&row["currentPrice"]).filter(|price| *price > Decimal::ZERO) {
            points.insert(instant, price);
        }
    }
    if points.is_empty() {
        return Err(ProviderError::Missing("Naver 分时点位"));
    }
    let previous_close = number(&value["lastClosePrice"]).filter(|price| *price > Decimal::ZERO);
    Ok(IndexTrendData {
        source: "Naver Finance · 1 分钟间隔".to_string(),
        points: points
            .into_iter()
            .map(|(instant, value)| PlotPoint {
                time: SwiftDate::from_utc(instant),
                value,
            })
            .collect(),
        previous_close,
        volumes: None,
    })
}

fn index_quote_from_trend(index: MarketIndex, trend: &IndexTrendData) -> Option<IndexQuote> {
    let latest = trend.points.last()?;
    let mut quote = index_quote(
        index,
        latest.value,
        trend.previous_close?,
        latest.time.to_utc()?,
    );
    quote.open = trend.points.first().map(|point| point.value);
    quote.high = trend.points.iter().map(|point| point.value).max();
    quote.low = trend.points.iter().map(|point| point.value).min();
    quote.volume = trend
        .volumes
        .as_ref()
        .filter(|points| !points.is_empty())
        .map(|points| points.iter().map(|point| point.value).sum());
    Some(quote)
}

fn index_quote(
    index: MarketIndex,
    value: Decimal,
    previous_close: Decimal,
    instant: DateTime<Utc>,
) -> IndexQuote {
    let change = value - previous_close;
    IndexQuote {
        index,
        value,
        previous_close: Some(previous_close),
        open: None,
        high: None,
        low: None,
        change,
        rate: change / previous_close * Decimal::from(100),
        timestamp: index_session(index).formatted(instant, "%Y-%m-%d %H:%M:%S"),
        turnover: None,
        volume: None,
        amount: None,
    }
}

fn decode_yahoo_index_quote(value: &Value, index: MarketIndex, symbol: &str) -> Option<IndexQuote> {
    let meta = &value["chart"]["result"][0]["meta"];
    if meta["symbol"].as_str() != Some(symbol) {
        return None;
    }
    let value = number(&meta["regularMarketPrice"]).filter(|price| *price > Decimal::ZERO)?;
    let previous_close = [&meta["previousClose"], &meta["chartPreviousClose"]]
        .into_iter()
        .filter_map(number)
        .find(|price| *price > Decimal::ZERO)?;
    let instant = DateTime::<Utc>::from_timestamp(meta["regularMarketTime"].as_i64()?, 0)?;
    Some(index_quote(index, value, previous_close, instant))
}

#[cfg(test)]
#[test]
fn naver_index_chart_uses_current_session_for_trend_and_quote() {
    let index = MarketIndex::Nikkei225;
    let payload = serde_json::json!({
        "code": ".N225",
        "periodType": "day",
        "tradeBaseAt": "20261127",
        "lastClosePrice": 50000,
        "priceInfos": [
            {"localDateTime": "20261127153000", "currentPrice": 51000},
            {"localDateTime": "20261126153000", "currentPrice": 49900},
            {"localDateTime": "20261127120000", "currentPrice": 51999},
            {"localDateTime": "20261127090000", "currentPrice": 50500}
        ]
    });
    let trend = decode_naver_index_trend(&payload, index, ".N225").unwrap();
    assert_eq!(trend.points.len(), 2);
    assert_eq!(trend.points[0].value, Decimal::from(50500));
    let quote = index_quote_from_trend(index, &trend).unwrap();
    assert_eq!(quote.timestamp, "2026-11-27 15:30:00");
    assert_eq!(quote.value, Decimal::from(51000));
    assert_eq!(quote.rate, Decimal::from(2));
    assert!(decode_naver_index_trend(&payload, MarketIndex::Kospi, "KOSPI").is_err());
}

#[cfg(test)]
#[test]
fn yahoo_asian_quotes_and_sessions_use_market_local_time() {
    let mut payload = serde_json::json!({"chart": {"result": [{"meta": {
        "symbol": "^N225",
        "regularMarketPrice": 51000,
        "chartPreviousClose": 50000,
        "regularMarketTime": 1795761000_i64
    }}]}});
    let japan = MarketIndex::from_raw("jpN225").unwrap();
    let quote = decode_yahoo_index_quote(&payload, japan, "^N225").unwrap();
    assert_eq!(quote.timestamp, "2026-11-27 15:30:00");
    assert_eq!(quote.change, Decimal::from(1000));
    assert_eq!(quote.rate, Decimal::from(2));
    let session = index_session(japan);
    let lunch = session.timestamp("2026-11-27", "12:00").unwrap();
    assert_eq!(session.position(lunch), None);
    assert_eq!(session.total_minutes(), 330);

    let korea = MarketIndex::from_raw("krKS11").unwrap();
    assert!(decode_yahoo_index_quote(&payload, korea, "^KS11").is_none());
    payload["chart"]["result"][0]["meta"]["symbol"] = serde_json::json!("^KS11");
    let quote = decode_yahoo_index_quote(&payload, korea, "^KS11").unwrap();
    assert_eq!(quote.timestamp, "2026-11-27 15:30:00");
    let session = index_session(korea);
    assert_eq!(session.position(lunch), Some(180));
    assert_eq!(session.total_minutes(), 390);
}

pub fn decode_yahoo_index_trend(
    value: &Value,
    symbol: &str,
) -> Result<IndexTrendData, ProviderError> {
    let result = value
        .get("chart")
        .and_then(|chart| chart.get("result"))
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .ok_or(ProviderError::Missing("Yahoo chart"))?;
    let meta = result
        .get("meta")
        .ok_or(ProviderError::Missing("Yahoo meta"))?;
    if meta.get("symbol").and_then(Value::as_str) != Some(symbol) {
        return Err(ProviderError::Missing("Yahoo symbol"));
    }
    let times = result
        .get("timestamp")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("Yahoo timestamp"))?;
    let quote = result
        .get("indicators")
        .and_then(|indicators| indicators.get("quote"))
        .and_then(Value::as_array)
        .and_then(|quotes| quotes.first())
        .ok_or(ProviderError::Missing("Yahoo quote"))?;
    let closes = quote
        .get("close")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("Yahoo close"))?;
    let volumes = quote.get("volume").and_then(Value::as_array);
    let mut points = Vec::new();
    let mut volume_points = Vec::new();
    for (position, time) in times.iter().enumerate() {
        let Some(seconds) = time.as_i64() else {
            continue;
        };
        if seconds <= 0 {
            continue;
        }
        let Some(date) = DateTime::<Utc>::from_timestamp(seconds, 0) else {
            continue;
        };
        if let Some(price) = closes
            .get(position)
            .and_then(number)
            .filter(|value| *value > Decimal::ZERO)
        {
            points.push(PlotPoint {
                time: SwiftDate::from_utc(date),
                value: price,
            });
        }
        if let Some(volume) = volumes
            .and_then(|values| values.get(position))
            .and_then(number)
            .filter(|value| *value > Decimal::ZERO)
        {
            volume_points.push(PlotPoint {
                time: SwiftDate::from_utc(date),
                value: volume,
            });
        }
    }
    if points.is_empty() {
        return Err(ProviderError::Missing("Yahoo 分时"));
    }
    let previous_close = meta
        .get("previousClose")
        .or_else(|| meta.get("chartPreviousClose"))
        .and_then(number);
    Ok(IndexTrendData {
        source: "Yahoo Finance · 5 分钟间隔".to_string(),
        points,
        previous_close,
        volumes: (!volume_points.is_empty()).then_some(volume_points),
    })
}

pub fn decode_eastmoney_index_trend(value: &Value) -> Result<IndexTrendData, ProviderError> {
    let data = value
        .get("data")
        .ok_or(ProviderError::Missing("东方财富分时"))?;
    let rows = data
        .get("trends")
        .and_then(Value::as_array)
        .ok_or(ProviderError::Missing("trends"))?;
    let mut points = Vec::new();
    let mut volumes = Vec::new();
    for row in rows {
        let Some(row) = row.as_str() else {
            continue;
        };
        let cells = row.split(',').collect::<Vec<_>>();
        if cells.len() < 3 {
            continue;
        }
        let stamp = cells[0].split(' ').collect::<Vec<_>>();
        if stamp.len() != 2 {
            continue;
        }
        let Some(instant) = timestamp(stamp[0], stamp[1]) else {
            continue;
        };
        let Some(price) = decimal(cells[1]) else {
            continue;
        };
        points.push(PlotPoint {
            time: SwiftDate::from_utc(instant),
            value: price,
        });
        if let Some(volume) = decimal(cells[2]).filter(|value| *value >= Decimal::ZERO) {
            volumes.push(PlotPoint {
                time: SwiftDate::from_utc(instant),
                value: volume,
            });
        }
    }
    if points.is_empty() {
        return Err(ProviderError::Missing("东方财富分时"));
    }
    Ok(IndexTrendData {
        source: "东方财富".to_string(),
        points,
        previous_close: data.get("preClose").and_then(number),
        volumes: (!volumes.is_empty()).then_some(volumes),
    })
}
