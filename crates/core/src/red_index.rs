use crate::clock::shanghai;
use crate::provider::{read_response, MarketClient, ProviderError};
use calamine::{open_workbook_auto_from_rs, Data, Reader};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::future::Future;
use std::io::Cursor;

const CSINDEX_PERF: &str = "https://www.csindex.com.cn/csindex-home/perf/index-perf";
const CSINDEX_INDICATOR: &str =
    "https://oss-ch.csindex.com.cn/static/html/csindex/public/uploads/file/autofile/indicator";
const DANJUAN_DETAIL: &str = "https://danjuanfunds.com/djapi/index_eva/detail";
const CHINABOND_YIELD: &str = "https://yield.chinabond.com.cn/cbweb-mn/yc/queryYz";
const TEN_YEAR_CURVE: &str = "2c9081e50a2f9606010a3068cae70001";

const PERF_START: &str = "20140101";
const BOND_START: &str = "2015-01-01";

#[derive(Clone, Copy)]
struct IndexSpec {
    code: &'static str,
    name: &'static str,
    danjuan: Option<&'static str>,
}

const INDICES: [IndexSpec; 4] = [
    IndexSpec {
        code: "000922",
        name: "中证红利",
        danjuan: Some("SH000922"),
    },
    IndexSpec {
        code: "H30269",
        name: "红利低波",
        danjuan: Some("CSIH30269"),
    },
    IndexSpec {
        code: "930955",
        name: "红利低波100",
        danjuan: None,
    },
    IndexSpec {
        code: "931446",
        name: "东证红利低波",
        danjuan: None,
    },
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedIndexPercentiles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub one_year: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_year: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ten_year: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedIndexPoint {
    pub day: String,
    pub close: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pe: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedIndexValuation {
    pub code: String,
    pub name: String,
    pub as_of: String,
    pub history_start: String,
    pub ten_year_complete: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pe: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pb: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pb_percentile: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dividend_yield: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bond_yield: Option<f64>,
    pub pe_percentiles: RedIndexPercentiles,
    pub spread_percentiles: RedIndexPercentiles,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ma250_deviation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ma250_percentile: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_position: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_position_percentile: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_52w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawdown_52w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_52w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_52w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    pub temperature_label: String,
    pub temperature_coverage: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pb_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dividend_source: Option<String>,
    #[serde(default)]
    pub history: Vec<RedIndexPoint>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedIndexBoard {
    pub as_of: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bond_yield: Option<f64>,
    pub source: String,
    pub indices: Vec<RedIndexValuation>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct PerfRow {
    day: String,
    close: f64,
    change_pct: f64,
    pe: f64,
}

#[derive(Clone, Debug, Default)]
struct IndicatorRow {
    pe1: Option<f64>,
    pe2: Option<f64>,
    dp1: Option<f64>,
    dp2: Option<f64>,
}

#[derive(Clone, Debug, Default)]
struct DanjuanRow {
    pb: Option<f64>,
    pb_percentile: Option<f64>,
    dividend_yield: Option<f64>,
}

#[derive(Deserialize)]
struct PerfResponse {
    #[serde(default)]
    data: Vec<PerfResponseRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PerfResponseRow {
    trade_date: String,
    #[serde(default)]
    close: Option<f64>,
    #[serde(default)]
    change_pct: Option<f64>,
    #[serde(default)]
    peg: Option<f64>,
}

#[derive(Deserialize)]
struct DanjuanResponse {
    #[serde(default)]
    data: Option<DanjuanData>,
}

#[derive(Deserialize)]
struct DanjuanData {
    #[serde(default)]
    pb: Option<f64>,
    #[serde(default)]
    pb_percentile: Option<f64>,
    #[serde(default)]
    yeild: Option<f64>,
}

#[derive(Deserialize)]
struct BondResponse {
    #[serde(default, rename = "seriesData")]
    series_data: Vec<(i64, f64)>,
}

impl MarketClient {
    pub async fn red_index_board(&self) -> Result<RedIndexBoard, ProviderError> {
        let today = Utc::now()
            .with_timezone(&shanghai())
            .format("%Y%m%d")
            .to_string();

        let perf_futures = INDICES
            .iter()
            .map(|spec| retry(|| self.fetch_perf(spec.code, PERF_START, &today)));
        let indicator_futures = INDICES
            .iter()
            .map(|spec| retry(|| self.fetch_indicator(spec.code)));
        let danjuan_futures = INDICES
            .iter()
            .map(|spec| retry(|| self.fetch_danjuan(spec.danjuan)));
        let bond_future = self.fetch_bond_history();

        let (perf_results, indicator_results, danjuan_results, bond_result) = futures::join!(
            join_all(perf_futures),
            join_all(indicator_futures),
            join_all(danjuan_futures),
            bond_future,
        );

        let mut warnings = Vec::new();
        let bond = match bond_result {
            Ok(values) => values,
            Err(error) => {
                warnings.push(format!("中债十年期收益率：{error}"));
                Vec::new()
            }
        };
        let bond_yield = bond.last().map(|(_, value)| *value);
        let mut indices = Vec::new();
        for (position, spec) in INDICES.iter().enumerate() {
            let perf = perf_results[position].as_ref().map_err(Clone::clone);
            let Ok(rows) = perf else {
                warnings.push(format!("{}：{}", spec.name, perf.err().unwrap_or_default()));
                continue;
            };
            let indicator = indicator_results[position]
                .as_ref()
                .cloned()
                .unwrap_or_else(|error| {
                    warnings.push(format!("{}官方估值表：{error}", spec.name));
                    IndicatorRow::default()
                });
            let danjuan = danjuan_results[position]
                .as_ref()
                .cloned()
                .unwrap_or_else(|error| {
                    warnings.push(format!("{}蛋卷估值：{error}", spec.name));
                    DanjuanRow::default()
                });
            if indicator.dp1.is_none() && indicator.dp2.is_none() {
                warnings.push(format!("{}：官方股息率暂未取得", spec.name));
            }
            indices.push(build_index(spec, rows, &indicator, &danjuan, &bond));
        }
        if indices.is_empty() {
            return Err(ProviderError::Parse("红利指数数据全部获取失败".to_string()));
        }
        let as_of = indices
            .iter()
            .map(|index| index.as_of.as_str())
            .max()
            .unwrap_or_default()
            .to_string();
        Ok(RedIndexBoard {
            as_of,
            updated_at: Utc::now()
                .with_timezone(&shanghai())
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            bond_yield,
            source: "中证指数 · 中债 · 蛋卷基金".to_string(),
            indices,
            warnings,
        })
    }

    async fn fetch_perf(&self, code: &str, start: &str, end: &str) -> Result<Vec<PerfRow>, String> {
        let response = self
            .http()
            .get(CSINDEX_PERF)
            .query(&[("indexCode", code), ("startDate", start), ("endDate", end)])
            .header(reqwest::header::USER_AGENT, self.user_agent())
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?;
        let bytes = read_response(response)
            .await
            .map_err(|error| error.to_string())?;
        let parsed: PerfResponse =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let mut rows = BTreeMap::new();
        for row in parsed.data {
            let (Some(close), Some(pe)) = (row.close, row.peg) else {
                continue;
            };
            if close <= 0.0 || pe <= 0.0 || row.trade_date.len() != 8 {
                continue;
            }
            rows.insert(
                row.trade_date.clone(),
                PerfRow {
                    day: row.trade_date,
                    close,
                    change_pct: row.change_pct.unwrap_or_default(),
                    pe,
                },
            );
        }
        if rows.len() < 2 {
            return Err("官方指数日线为空".to_string());
        }
        Ok(rows.into_values().collect())
    }

    async fn fetch_indicator(&self, code: &str) -> Result<IndicatorRow, String> {
        let url = format!("{CSINDEX_INDICATOR}/{code}indicator.xls");
        let response = self
            .http()
            .get(url)
            .header(reqwest::header::USER_AGENT, self.user_agent())
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?;
        let bytes = read_response(response)
            .await
            .map_err(|error| error.to_string())?;
        parse_indicator(&bytes, code)
    }

    async fn fetch_danjuan(&self, code: Option<&str>) -> Result<DanjuanRow, String> {
        let Some(code) = code else {
            return Ok(DanjuanRow::default());
        };
        let response = self
            .http()
            .get(format!("{DANJUAN_DETAIL}/{code}"))
            .header(reqwest::header::USER_AGENT, self.user_agent())
            .send()
            .await
            .map_err(|error| error.to_string())?
            .error_for_status()
            .map_err(|error| error.to_string())?;
        let bytes = read_response(response)
            .await
            .map_err(|error| error.to_string())?;
        let parsed: DanjuanResponse =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let Some(data) = parsed.data else {
            return Err("蛋卷未收录".to_string());
        };
        Ok(DanjuanRow {
            pb: data.pb.filter(|value| *value > 0.0),
            pb_percentile: data
                .pb_percentile
                .filter(|value| value.is_finite())
                .map(|value| (value * 100.0).clamp(0.0, 100.0)),
            dividend_yield: data.yeild.filter(|value| *value > 0.0),
        })
    }

    async fn fetch_bond_history(&self) -> Result<Vec<(String, f64)>, ProviderError> {
        let today = Utc::now()
            .with_timezone(&shanghai())
            .format("%Y-%m-%d")
            .to_string();
        let response = self
            .http()
            .post(CHINABOND_YIELD)
            .query(&[
                ("bjlx", "no"),
                ("dcq", "10,10y;"),
                ("startTime", BOND_START),
                ("endTime", today.as_str()),
                ("qxlx", "0,"),
                ("yqqxN", "N"),
                ("yqqxK", "K"),
                ("par", "day"),
                ("ycDefIds", TEN_YEAR_CURVE),
                ("locale", "zh_CN"),
            ])
            .header(reqwest::header::USER_AGENT, self.user_agent())
            .header(reqwest::header::REFERER, "https://yield.chinabond.com.cn/")
            .send()
            .await?
            .error_for_status()?;
        let bytes = read_response(response).await?;
        let parsed: Vec<BondResponse> = serde_json::from_slice(&bytes)
            .map_err(|error| ProviderError::Parse(error.to_string()))?;
        let values = parsed
            .into_iter()
            .flat_map(|row| row.series_data)
            .filter_map(|(timestamp, value)| {
                DateTime::<Utc>::from_timestamp_millis(timestamp)
                    .map(|instant| (instant.with_timezone(&shanghai()), value))
            })
            .filter(|(_, value)| *value > 0.0)
            .map(|(instant, value)| (instant.format("%Y%m%d").to_string(), value))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect::<Vec<_>>();
        if values.is_empty() {
            return Err(ProviderError::Parse("中债十年期收益率为空".to_string()));
        }
        Ok(values)
    }
}

async fn retry<T, F, Fut>(mut operation: F) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, String>>,
{
    let mut last = String::new();
    for _ in 0..2 {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn parse_indicator(bytes: &[u8], code: &str) -> Result<IndicatorRow, String> {
    let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes))
        .map_err(|error| format!("官方估值表无法读取：{error}"))?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| "官方估值表没有工作表".to_string())?
        .map_err(|error| format!("官方估值表无法解析：{error}"))?;

    let mut rows = range.rows();
    let header = rows
        .next()
        .ok_or_else(|| "官方估值表没有表头".to_string())?;
    let header_text = header.iter().map(data_text).collect::<Vec<_>>();
    let column = |needle: &str| header_text.iter().position(|value| value.contains(needle));
    let code_index = column("指数代码").ok_or_else(|| "缺少指数代码列".to_string())?;
    let pe1_index = column("市盈率1").ok_or_else(|| "缺少 P/E1 列".to_string())?;
    let pe2_index = column("市盈率2").ok_or_else(|| "缺少 P/E2 列".to_string())?;
    let dp1_index = column("股息率1").ok_or_else(|| "缺少 D/P1 列".to_string())?;
    let dp2_index = column("股息率2").ok_or_else(|| "缺少 D/P2 列".to_string())?;

    for row in rows {
        if row.get(code_index).map(data_text).as_deref() != Some(code) {
            continue;
        }
        let value = IndicatorRow {
            pe1: row.get(pe1_index).and_then(data_f64),
            pe2: row.get(pe2_index).and_then(data_f64),
            dp1: row.get(dp1_index).and_then(data_f64),
            dp2: row.get(dp2_index).and_then(data_f64),
        };
        if value.pe1.is_some() || value.pe2.is_some() {
            return Ok(value);
        }
    }
    Err("官方估值表没有对应指数".to_string())
}

fn data_text(cell: &Data) -> String {
    match cell {
        Data::String(value) => value.trim().to_string(),
        Data::Float(value) => format!("{value:.0}"),
        Data::Int(value) => value.to_string(),
        Data::Bool(value) => value.to_string(),
        _ => String::new(),
    }
}

fn data_f64(cell: &Data) -> Option<f64> {
    match cell {
        Data::Float(value) => Some(*value),
        Data::Int(value) => Some(*value as f64),
        Data::String(value) => value.trim().parse().ok(),
        _ => None,
    }
}

fn build_index(
    spec: &IndexSpec,
    perf: &[PerfRow],
    indicator: &IndicatorRow,
    danjuan: &DanjuanRow,
    bond: &[(String, f64)],
) -> RedIndexValuation {
    let last = perf.last();
    let today = last.map(|row| row.day.clone()).unwrap_or_default();
    let history_start = perf.first().map(|row| row.day.clone()).unwrap_or_default();
    let ten_year_complete = NaiveDate::parse_from_str(&today, "%Y%m%d")
        .ok()
        .zip(NaiveDate::parse_from_str(&history_start, "%Y%m%d").ok())
        .is_some_and(|(end, start)| start <= end - Duration::days(365 * 10));
    let pe = last.map(|row| row.pe);
    let close = last.map(|row| row.close);
    let change_pct = last.map(|row| row.change_pct);
    let bond_yield = bond.last().map(|(_, value)| *value);

    let pe_percentiles = RedIndexPercentiles {
        one_year: period_percentile(perf, 1, &today, |row| Some(row.pe)),
        five_year: period_percentile(perf, 5, &today, |row| Some(row.pe)),
        ten_year: period_percentile(perf, 10, &today, |row| Some(row.pe)),
    };
    let spread_series = spread_series(perf, bond);
    let spread = pe.zip(bond_yield).map(|(pe, bond)| 100.0 / pe - bond);
    let spread_percentiles = RedIndexPercentiles {
        one_year: period_percentile(&spread_series, 1, &today, |row| Some(row.pe)),
        five_year: period_percentile(&spread_series, 5, &today, |row| Some(row.pe)),
        ten_year: period_percentile(&spread_series, 10, &today, |row| Some(row.pe)),
    };

    let ma = moving_average(perf, 250);
    let ma_deviation = close.zip(ma).map(|(close, ma)| (close / ma - 1.0) * 100.0);
    let ma_series = moving_average_series(perf, 250);
    let ma_percentile = ma_deviation.and_then(|value| {
        period_values(&ma_series, 10, &today, |row| Some(row.value))
            .and_then(|values| percentile(&values, value))
    });

    let (high_52w, low_52w, return_52w, drawdown_52w, position_52w) = price_window(perf, 250);
    let position_series = price_position_series(perf, 250);
    let price_position_percentile = position_52w.and_then(|value| {
        period_values(&position_series, 10, &today, |row| Some(row.value))
            .and_then(|values| percentile(&values, value))
    });

    let dividend_yield = indicator.dp1.or(indicator.dp2).or(danjuan.dividend_yield);
    let pb = danjuan.pb;
    let pb_percentile = danjuan.pb_percentile;
    let temperature = temperature(
        spread_percentiles.ten_year,
        pe_percentiles.ten_year,
        pb_percentile,
        ma_percentile,
        price_position_percentile,
    );
    let (temperature_value, temperature_label, temperature_coverage) = temperature
        .map(|(value, label, coverage)| (Some(value), label.to_string(), coverage))
        .unwrap_or((None, "数据不足".to_string(), 0.0));

    RedIndexValuation {
        code: spec.code.to_string(),
        name: spec.name.to_string(),
        as_of: today,
        history_start,
        ten_year_complete,
        close,
        change_pct,
        pe,
        pb,
        pb_percentile,
        dividend_yield,
        spread,
        bond_yield,
        pe_percentiles,
        spread_percentiles,
        ma250_deviation: ma_deviation,
        ma250_percentile: ma_percentile,
        price_position: position_52w,
        price_position_percentile,
        return_52w,
        drawdown_52w,
        high_52w,
        low_52w,
        temperature: temperature_value,
        temperature_label,
        temperature_coverage,
        pb_source: pb.map(|_| "蛋卷基金".to_string()),
        dividend_source: indicator
            .dp1
            .or(indicator.dp2)
            .map(|_| "中证指数官方估值表".to_string())
            .or_else(|| danjuan.dividend_yield.map(|_| "蛋卷基金".to_string())),
        history: sampled_history(perf, &spread_series),
    }
}

fn temperature(
    spread: Option<f64>,
    pe: Option<f64>,
    pb: Option<f64>,
    ma: Option<f64>,
    position: Option<f64>,
) -> Option<(f64, &'static str, f64)> {
    let spread = spread.map(|value| 100.0 - value);
    let components = [
        (spread, 35.0),
        (pe, 20.0),
        (pb, 15.0),
        (ma, 15.0),
        (position, 15.0),
    ];
    let mut weighted = 0.0;
    let mut weight = 0.0;
    for (value, item_weight) in components {
        if let Some(value) = value.filter(|value| value.is_finite()) {
            weighted += value.clamp(0.0, 100.0) * item_weight;
            weight += item_weight;
        }
    }
    if weight == 0.0 {
        return None;
    }
    let value = weighted / weight;
    let label = if value <= 20.0 {
        "低估"
    } else if value <= 40.0 {
        "偏低"
    } else if value <= 60.0 {
        "中性"
    } else if value <= 80.0 {
        "偏高"
    } else {
        "高估"
    };
    Some((value, label, weight / 100.0))
}

fn period_percentile<T, F>(rows: &[T], years: i64, end: &str, value: F) -> Option<f64>
where
    T: Dated,
    F: Fn(&T) -> Option<f64>,
{
    let values = period_values(rows, years, end, value)?;
    let current = values.last().copied()?;
    percentile(&values, current)
}

fn period_values<T, F>(rows: &[T], years: i64, end: &str, value: F) -> Option<Vec<f64>>
where
    T: Dated,
    F: Fn(&T) -> Option<f64>,
{
    let end = NaiveDate::parse_from_str(end, "%Y%m%d").ok()?;
    let start = end - Duration::days(365 * years);
    let start = start.format("%Y%m%d").to_string();
    let end = end.format("%Y%m%d").to_string();
    let values = rows
        .iter()
        .filter_map(|row| {
            let day = day_of(row)?;
            (day >= start.as_str() && day <= end.as_str())
                .then(|| value(row))
                .flatten()
        })
        .collect::<Vec<_>>();
    (!values.is_empty()).then_some(values)
}

fn day_of<T: Dated>(row: &T) -> Option<&str> {
    Some(row.day())
}

trait Dated {
    fn day(&self) -> &str;
}

impl Dated for PerfRow {
    fn day(&self) -> &str {
        &self.day
    }
}

impl Dated for ValuePoint {
    fn day(&self) -> &str {
        &self.day
    }
}

fn percentile(values: &[f64], current: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(
        values.iter().filter(|value| **value <= current).count() as f64 / values.len() as f64
            * 100.0,
    )
}

fn moving_average(perf: &[PerfRow], window: usize) -> Option<f64> {
    if perf.len() < window {
        return None;
    }
    Some(
        perf[perf.len() - window..]
            .iter()
            .map(|row| row.close)
            .sum::<f64>()
            / window as f64,
    )
}

#[derive(Clone, Debug)]
struct ValuePoint {
    day: String,
    value: f64,
}

fn moving_average_series(perf: &[PerfRow], window: usize) -> Vec<ValuePoint> {
    if perf.len() < window {
        return Vec::new();
    }
    let mut sum = perf[..window].iter().map(|row| row.close).sum::<f64>();
    let mut values = Vec::new();
    for index in window - 1..perf.len() {
        if index >= window {
            sum += perf[index].close - perf[index - window].close;
        }
        let ma = sum / window as f64;
        values.push(ValuePoint {
            day: perf[index].day.clone(),
            value: (perf[index].close / ma - 1.0) * 100.0,
        });
    }
    values
}

fn price_window(
    perf: &[PerfRow],
    window: usize,
) -> (
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
) {
    if perf.len() < 2 {
        return (None, None, None, None, None);
    }
    let current = perf.last().map(|row| row.close).unwrap_or_default();
    let start = perf.len().saturating_sub(window);
    let year = &perf[start..];
    let high = year
        .iter()
        .map(|row| row.close)
        .fold(f64::NEG_INFINITY, f64::max);
    let low = year
        .iter()
        .map(|row| row.close)
        .fold(f64::INFINITY, f64::min);
    let first = year.first().map(|row| row.close).unwrap_or(current);
    let position =
        (high > low).then_some(((current - low) / (high - low) * 100.0).clamp(0.0, 100.0));
    (
        Some(high),
        Some(low),
        Some((current / first - 1.0) * 100.0),
        Some((current / high - 1.0) * 100.0),
        position,
    )
}

fn price_position_series(perf: &[PerfRow], window: usize) -> Vec<ValuePoint> {
    if perf.len() < window {
        return Vec::new();
    }
    let mut values = Vec::new();
    for index in window - 1..perf.len() {
        let slice = &perf[index + 1 - window..=index];
        let current = perf[index].close;
        let high = slice
            .iter()
            .map(|row| row.close)
            .fold(f64::NEG_INFINITY, f64::max);
        let low = slice
            .iter()
            .map(|row| row.close)
            .fold(f64::INFINITY, f64::min);
        if high > low {
            values.push(ValuePoint {
                day: perf[index].day.clone(),
                value: ((current - low) / (high - low) * 100.0).clamp(0.0, 100.0),
            });
        }
    }
    values
}

fn spread_series(perf: &[PerfRow], bond: &[(String, f64)]) -> Vec<PerfRow> {
    let bond = bond.iter().cloned().collect::<BTreeMap<_, _>>();
    let mut previous = None;
    perf.iter()
        .filter_map(|row| {
            if let Some(value) = bond.get(&row.day) {
                previous = Some(*value);
            }
            let yield_value = previous?;
            Some(PerfRow {
                day: row.day.clone(),
                close: row.close,
                change_pct: row.change_pct,
                pe: 100.0 / row.pe - yield_value,
            })
        })
        .collect()
}

fn sampled_history(perf: &[PerfRow], spread: &[PerfRow]) -> Vec<RedIndexPoint> {
    let spread = spread
        .iter()
        .map(|row| (row.day.as_str(), row.pe))
        .collect::<BTreeMap<_, _>>();
    let step = (perf.len() / 520).max(1);
    perf.iter()
        .enumerate()
        .filter(|(index, _)| index % step == 0 || *index + 1 == perf.len())
        .map(|(_, row)| RedIndexPoint {
            day: row.day.clone(),
            close: row.close,
            pe: Some(row.pe),
            spread: spread.get(row.day.as_str()).copied(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_uses_inclusive_rank() {
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 2.0), Some(50.0));
        assert_eq!(percentile(&[], 2.0), None);
    }

    #[test]
    fn temperature_turns_high_spread_into_low_temperature() {
        let (value, label, coverage) =
            temperature(Some(10.0), Some(80.0), None, None, None).unwrap();
        assert!(value > 80.0);
        assert_eq!(label, "高估");
        assert!((coverage - 0.55).abs() < 1e-9);
    }
}
