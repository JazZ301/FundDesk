use chrono::NaiveDate;
use funddesk_core::model::Nav;
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::Serialize;
use std::collections::BTreeMap;

pub const DAYS: usize = 250;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureReading {
    pub(crate) temperature: u32,
    pub(crate) nav_day: String,
    pub(crate) window_start: String,
    pub(crate) rate: f64,
    pub(crate) from_high: f64,
    pub(crate) source: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureCard {
    pub expected_day: String,
    pub reading: Option<TemperatureReading>,
    pub message: Option<String>,
}

pub fn reading(navs: &[Nav], today: &str) -> Result<TemperatureReading, &'static str> {
    let distinct = navs
        .iter()
        .filter(|nav| {
            nav.day.as_str() <= today
                && nav.value > Decimal::ZERO
                && NaiveDate::parse_from_str(&nav.day, "%Y-%m-%d").is_ok()
        })
        .map(|nav| (nav.day.as_str(), nav))
        .collect::<BTreeMap<_, _>>();
    if distinct.len() < DAYS {
        return Err("有效历史净值不足 250 个交易日");
    }

    let mut window = distinct.values().rev().take(DAYS).rev();
    let first = window.next().expect("window size already checked");
    let mut value = 1.0_f64;
    let mut low = value;
    let mut high = value;
    let mut rate = 0.0;
    for nav in window {
        rate = nav
            .rate
            .and_then(|rate| rate.to_f64())
            .filter(|rate| *rate > -100.0)
            .ok_or("历史净值涨跌数据不完整，无法计算复权温度")?;
        value *= 1.0 + rate / 100.0;
        low = low.min(value);
        high = high.max(value);
    }
    if high - low <= f64::EPSILON {
        return Err("复权净值区间高点与低点相同");
    }
    let last = distinct.last_key_value().expect("window is nonempty").1;
    Ok(TemperatureReading {
        temperature: ((value - low) / (high - low) * 100.0).round() as u32,
        nav_day: last.day.clone(),
        window_start: first.day.clone(),
        rate,
        from_high: (value / high - 1.0) * 100.0,
        source: last.source.clone(),
    })
}
