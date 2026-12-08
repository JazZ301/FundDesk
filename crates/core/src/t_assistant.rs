use crate::swift::decimal;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const DEFAULT_LOOKBACK: usize = 60;
/// 现金端基准年化，用于「持有 vs 现金」对比。
pub const CASH_BENCHMARK: f64 = 0.015;
/// 回测结论：标的长期年化高出现金基准这个幅度以上时，网格做T系统性亏损。
pub const DRIFT_VETO_MARGIN: f64 = 0.02;
const MIN_RANGE_AMPLITUDE: f64 = 0.04;
const MAX_RANGE_AMPLITUDE: f64 = 0.30;
const MAX_RANGE_SLOPE: f64 = 0.08;
/// 加仓摊薄测算的默认金额阶梯（元）。
pub const AVERAGING_LADDER: [f64; 9] = [
    0.0, 10_000.0, 20_000.0, 30_000.0, 50_000.0, 80_000.0, 100_000.0, 150_000.0, 200_000.0,
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TPlan {
    pub fund_code: String,
    pub enabled: bool,
    #[serde(with = "decimal")]
    pub base_shares: Decimal,
    #[serde(with = "decimal")]
    pub base_cost: Decimal,
    #[serde(with = "decimal")]
    pub base_nav: Decimal,
    #[serde(with = "decimal")]
    pub cash_initial: Decimal,
    pub cash_entries: Vec<TCashEntry>,
    #[serde(with = "decimal::option", skip_serializing_if = "Option::is_none")]
    pub range_low: Option<Decimal>,
    #[serde(with = "decimal::option", skip_serializing_if = "Option::is_none")]
    pub range_high: Option<Decimal>,
    pub range_source: String,
    pub grid_count: i32,
    pub unit_ratio: f64,
    pub max_position_ratio: f64,
    pub min_spread: f64,
    pub free_sellable_ratio: f64,
    pub updated_at: String,
}

impl Default for TPlan {
    fn default() -> Self {
        Self {
            fund_code: String::new(),
            enabled: true,
            base_shares: Decimal::ZERO,
            base_cost: Decimal::ZERO,
            base_nav: Decimal::ZERO,
            cash_initial: Decimal::ZERO,
            cash_entries: Vec::new(),
            range_low: None,
            range_high: None,
            range_source: "auto".to_string(),
            grid_count: 4,
            unit_ratio: 0.10,
            max_position_ratio: 0.30,
            min_spread: 0.015,
            free_sellable_ratio: 1.0,
            updated_at: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TCashEntry {
    pub id: String,
    pub date: String,
    pub kind: String,
    #[serde(with = "decimal")]
    pub amount: Decimal,
    pub note: String,
}

impl Default for TCashEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            date: String::new(),
            kind: "deposit".to_string(),
            amount: Decimal::ZERO,
            note: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TTrade {
    pub id: String,
    pub fund_code: String,
    pub direction: String,
    pub intent: String,
    pub trade_date: String,
    pub nav_date: String,
    #[serde(with = "decimal")]
    pub shares: Decimal,
    #[serde(with = "decimal")]
    pub amount: Decimal,
    #[serde(with = "decimal::option", skip_serializing_if = "Option::is_none")]
    pub nav: Option<Decimal>,
    #[serde(with = "decimal")]
    pub fee: Decimal,
    pub pair_id: String,
    pub leg_role: String,
    pub status: String,
    pub note: String,
    pub created_at: String,
}

impl Default for TTrade {
    fn default() -> Self {
        Self {
            id: String::new(),
            fund_code: String::new(),
            direction: "buy".to_string(),
            intent: "t_leg".to_string(),
            trade_date: String::new(),
            nav_date: String::new(),
            shares: Decimal::ZERO,
            amount: Decimal::ZERO,
            nav: None,
            fee: Decimal::ZERO,
            pair_id: String::new(),
            leg_role: "open".to_string(),
            status: "confirmed".to_string(),
            note: String::new(),
            created_at: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TPoint {
    pub day: String,
    pub value: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct THoldingView {
    pub shares: f64,
    pub cost: f64,
    pub value: f64,
    pub profit: f64,
    pub profit_rate: f64,
    pub payback: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TRangeView {
    pub low: f64,
    pub high: f64,
    pub amplitude: f64,
    pub slope_pct: f64,
    pub position: f64,
    pub touches_low: i32,
    pub touches_high: i32,
    pub days: usize,
    pub valid: bool,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TScoreView {
    pub total: f64,
    /// 日均波动率得分。
    pub b1: f64,
    /// 波动对最小价差的覆盖倍数得分。
    pub b2: f64,
    /// 长期漂移方向得分：正漂移资产做T系统性亏损。
    pub b3: f64,
    /// 费用与可卖资源得分。
    pub b4: f64,
    /// 近 20 日平均绝对日收益。
    pub atr: f64,
    /// atr / min_spread。
    pub coverage: f64,
    pub verdict: String,
    pub veto: Vec<String>,
    pub reasons: Vec<String>,
}

/// 加仓摊薄测算的一行。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AveragingRow {
    /// 加仓金额（元）。
    pub amount: f64,
    /// 按当前净值折算的新增份额。
    pub new_shares: f64,
    pub total_shares: f64,
    /// 摊薄后的持仓成本价。
    pub cost: f64,
    /// 摊薄后回本所需涨幅。
    pub payback: f64,
    /// 相对不加仓，回本涨幅的下降幅度。
    pub payback_drop: f64,
}

/// 「持有 vs 现金」对比。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftView {
    pub days: usize,
    pub years: f64,
    /// 标的区间年化收益。
    pub cagr: f64,
    /// 现金基准年化。
    pub cash: f64,
    /// cagr - cash，正数表示持有优于现金。
    pub excess: f64,
    pub beat_cash: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TGridView {
    pub levels: Vec<f64>,
    pub sell: Vec<f64>,
    pub buy: Vec<f64>,
    pub width: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TAdviceView {
    pub action: String,
    pub title: String,
    pub sub: String,
    pub trigger_nav: f64,
    pub shares: f64,
    pub amount: f64,
    pub fee: f64,
    pub target_nav: f64,
    pub target_amount: f64,
    pub expected_profit: f64,
    pub reasons: Vec<String>,
    pub basis: Vec<String>,
    pub conditions: Vec<String>,
    pub risk: String,
    pub date: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TLevelPlan {
    pub index: i32,
    pub side: String,
    pub nav: f64,
    pub shares: f64,
    pub amount: f64,
    pub target_nav: f64,
    pub target_amount: f64,
    pub profit: f64,
    pub distance: f64,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TStatsView {
    pub rounds: usize,
    pub net: f64,
    pub fees: f64,
    pub cost: f64,
    pub cost_before: f64,
    pub payback: f64,
    pub payback_before: f64,
    pub open_legs: usize,
    pub loss_amount: f64,
    pub avg_round_profit: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TCashView {
    pub initial: f64,
    pub balance: f64,
    pub used: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TView {
    pub plan: Option<TPlan>,
    pub holding: THoldingView,
    pub range: Option<TRangeView>,
    pub score: TScoreView,
    pub grid: Option<TGridView>,
    pub levels: Vec<TLevelPlan>,
    pub advice: TAdviceView,
    pub trades: Vec<TTrade>,
    pub stats: TStatsView,
    pub cash: TCashView,
    pub history: Vec<TPoint>,
    pub nav: f64,
    pub nav_day: String,
    /// 加仓摊薄测算表（默认金额阶梯）。
    pub averaging: Vec<AveragingRow>,
    /// 持有 vs 现金对比。
    pub drift: Option<DriftView>,
}

#[derive(Clone, Copy, Debug)]
pub struct RangeInfo {
    pub low: f64,
    pub high: f64,
    pub amplitude: f64,
    pub slope_pct: f64,
    pub position: f64,
    pub touches_low: i32,
    pub touches_high: i32,
    pub days: usize,
    pub valid: bool,
}

pub fn detect_range(values: &[f64], lookback: usize) -> Option<RangeInfo> {
    let take = lookback.min(values.len());
    if take < 20 {
        return None;
    }
    let slice = &values[values.len() - take..];
    let low = slice.iter().cloned().fold(f64::INFINITY, f64::min);
    let high = slice.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if !low.is_finite() || !high.is_finite() || low <= 0.0 {
        return None;
    }
    let amplitude = high / low - 1.0;
    let mean = slice.iter().sum::<f64>() / take as f64;
    let mid = (take as f64 - 1.0) / 2.0;
    let slope = slice
        .iter()
        .enumerate()
        .map(|(index, value)| (index as f64 - mid) * (value - mean))
        .sum::<f64>()
        / slice
            .iter()
            .enumerate()
            .map(|(index, _)| (index as f64 - mid).powi(2))
            .sum::<f64>();
    let slope_pct = if mean > 0.0 {
        slope / mean * 100.0
    } else {
        0.0
    };
    let last = *slice.last().unwrap_or(&mean);
    let position = if high > low {
        (last - low) / (high - low)
    } else {
        0.5
    };
    let touches_low = slice.iter().filter(|value| **value <= low * 1.01).count() as i32;
    let touches_high = slice.iter().filter(|value| **value >= high * 0.99).count() as i32;
    let valid = amplitude >= MIN_RANGE_AMPLITUDE
        && amplitude <= MAX_RANGE_AMPLITUDE
        && touches_low >= 2
        && touches_high >= 2
        && slope_pct.abs() <= MAX_RANGE_SLOPE
        && take >= 30;
    Some(RangeInfo {
        low,
        high,
        amplitude,
        slope_pct,
        position,
        touches_low,
        touches_high,
        days: take,
        valid,
    })
}

fn clamp01(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

/// 近 window 日的平均绝对日收益（ATR 百分比）。
fn atr_pct(values: &[f64], window: usize) -> f64 {
    if values.len() < 3 {
        return 0.0;
    }
    let take = window.min(values.len() - 1);
    let start = values.len() - take - 1;
    let total: f64 = (start + 1..values.len())
        .map(|index| (values[index] / values[index - 1] - 1.0).abs())
        .sum();
    total / take as f64
}

/// 加仓摊薄测算：按当前净值加 amount 元后，成本价与回本涨幅如何变化。
pub fn averaging_row(shares: f64, cost: f64, nav: f64, amount: f64) -> AveragingRow {
    let base_payback = if nav > 0.0 && cost > 0.0 {
        cost / nav - 1.0
    } else {
        0.0
    };
    let new_shares = if nav > 0.0 {
        amount.max(0.0) / nav
    } else {
        0.0
    };
    let total_shares = shares + new_shares;
    let diluted = if total_shares > 0.0 {
        (shares * cost + amount.max(0.0)) / total_shares
    } else {
        0.0
    };
    let payback = if nav > 0.0 && diluted > 0.0 {
        diluted / nav - 1.0
    } else {
        0.0
    };
    AveragingRow {
        amount: round2(amount.max(0.0)),
        new_shares: round2(new_shares),
        total_shares: round2(total_shares),
        cost: round4(diluted),
        payback: round4(payback),
        payback_drop: round4(payback - base_payback),
    }
}

/// 默认金额阶梯的加仓摊薄测算表。
pub fn averaging_table(shares: f64, cost: f64, nav: f64) -> Vec<AveragingRow> {
    AVERAGING_LADDER
        .iter()
        .map(|amount| averaging_row(shares, cost, nav, *amount))
        .collect()
}

/// 持有 vs 现金：按可用净值历史计算标的年化，并与现金基准对比。
///
/// 年化需要至少 250 个交易日（约一年），否则短期涨跌会被放大成误导性的年化数字。
pub fn drift_vs_cash(values: &[f64]) -> Option<DriftView> {
    const MIN_DAYS: usize = 250;
    if values.len() < MIN_DAYS {
        return None;
    }
    let first = *values.first()?;
    let last = *values.last()?;
    if first <= 0.0 || last <= 0.0 {
        return None;
    }
    let years = (values.len() - 1) as f64 / 252.0;
    if years <= 0.0 {
        return None;
    }
    let cagr = (last / first).powf(1.0 / years) - 1.0;
    let excess = cagr - CASH_BENCHMARK;
    Some(DriftView {
        days: values.len(),
        years: round2(years),
        cagr: round4(cagr),
        cash: round4(CASH_BENCHMARK),
        excess: round4(excess),
        beat_cash: excess > 0.0,
    })
}

fn linear(value: f64, from: f64, to: f64, low: f64, high: f64) -> f64 {
    if (to - from).abs() < f64::EPSILON {
        return low;
    }
    low + (high - low) * clamp01((value - from) / (to - from))
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn round4(value: f64) -> f64 {
    (value * 10000.0).round() / 10000.0
}

pub fn cash_balance(plan: &TPlan, trades: &[TTrade]) -> f64 {
    let mut balance = dec(plan.cash_initial);
    for entry in &plan.cash_entries {
        let amount = dec(entry.amount);
        match entry.kind.as_str() {
            "withdraw" => balance -= amount.abs(),
            _ => balance += amount,
        }
    }
    for trade in trades.iter().filter(|trade| trade.status != "cancelled") {
        let amount = dec(trade.amount);
        let fee = dec(trade.fee);
        if trade.direction == "sell" {
            balance += amount - fee;
        } else {
            balance -= amount + fee;
        }
    }
    round2(balance)
}

pub fn diluted_cost(plan: &TPlan, trades: &[TTrade]) -> (f64, f64) {
    let mut shares = dec(plan.base_shares);
    let mut cost_amount = dec(plan.base_shares) * dec(plan.base_cost);
    for trade in trades.iter().filter(|trade| trade.status != "cancelled") {
        let trade_shares = dec(trade.shares);
        let amount = dec(trade.amount);
        if trade.direction == "sell" {
            shares -= trade_shares;
            cost_amount -= amount;
        } else {
            shares += trade_shares;
            cost_amount += amount;
        }
    }
    if shares <= 0.0 {
        return (0.0, 0.0);
    }
    (cost_amount / shares, shares)
}

fn dec(value: Decimal) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(0.0)
}

fn dec_from(value: f64) -> Decimal {
    Decimal::from_f64_retain(value).unwrap_or(Decimal::ZERO)
}

pub fn score_plan(
    plan: &TPlan,
    _range: Option<RangeInfo>,
    values: &[f64],
    nav: f64,
    cash: f64,
) -> TScoreView {
    let mut veto = Vec::new();
    let atr = atr_pct(values, 20);
    let min_spread = plan.min_spread.max(0.0001);
    let coverage = atr / min_spread;
    let drift = drift_vs_cash(values);

    if values.len() < 60 {
        veto.push(format!(
            "历史净值不足 60 个交易日（当前 {} 日）",
            values.len()
        ));
    }
    if atr < min_spread * 0.5 {
        veto.push(format!(
            "日均波动 {:.2}%，不足最小价差 {:.2}% 的一半，扣费后无空间",
            atr * 100.0,
            min_spread * 100.0
        ));
    }
    if let Some(drift) = &drift {
        if drift.cagr > CASH_BENCHMARK + DRIFT_VETO_MARGIN {
            veto.push(format!(
                "该基金年化 {:+.1}%，长期跑赢现金；做T 放弃趋势收益，实测系统性亏损",
                drift.cagr * 100.0
            ));
        }
    }

    let b1 = if atr <= 0.004 {
        0.0
    } else if atr < 0.010 {
        linear(atr, 0.004, 0.010, 20.0, 80.0)
    } else {
        100.0
    };

    let b2 = if coverage < 0.5 {
        0.0
    } else if coverage < 1.0 {
        linear(coverage, 0.5, 1.0, 20.0, 70.0)
    } else {
        100.0
    };

    let b3 = match &drift {
        None => 50.0,
        Some(drift) => {
            let margin = drift.cagr - CASH_BENCHMARK;
            if margin <= -DRIFT_VETO_MARGIN {
                100.0
            } else if margin >= DRIFT_VETO_MARGIN {
                0.0
            } else {
                linear(margin, -DRIFT_VETO_MARGIN, DRIFT_VETO_MARGIN, 100.0, 0.0)
            }
        }
    };

    let b4 = {
        let free_score = 50.0 * clamp01(plan.free_sellable_ratio / 0.60);
        let unit_amount = nav * dec(plan.base_shares) * plan.unit_ratio.max(0.0);
        let cash_score = if cash >= unit_amount && unit_amount > 0.0 {
            30.0
        } else if cash > 0.0 {
            15.0
        } else {
            0.0
        };
        let fee_score = if plan.min_spread >= 0.015 { 20.0 } else { 10.0 };
        (free_score + cash_score + fee_score).clamp(0.0, 100.0)
    };

    let total = (b1 * 0.30 + b2 * 0.25 + b3 * 0.30 + b4 * 0.15).clamp(0.0, 100.0);
    let verdict = if !veto.is_empty() {
        "不适合"
    } else if total >= 75.0 {
        "适合"
    } else if total >= 60.0 {
        "谨慎"
    } else if total >= 45.0 {
        "观察"
    } else {
        "不适合"
    };

    let mut reasons = Vec::new();
    reasons.push(format!(
        "日均波动 {:.2}%，为最小价差的 {:.2} 倍",
        atr * 100.0,
        coverage
    ));
    if let Some(drift) = &drift {
        reasons.push(format!(
            "近 {} 个交易日年化 {:+.1}%，对比现金基准 {:+.1}%：{}",
            drift.days,
            drift.cagr * 100.0,
            drift.cash * 100.0,
            if drift.beat_cash {
                "持有优于现金"
            } else {
                "持有不如现金"
            }
        ));
    } else {
        reasons.push("净值历史不足，无法比较持有与现金".to_string());
    }
    reasons.push(format!(
        "可用余额 ¥{:.0}，满 30 天可卖比例 {:.0}%",
        cash,
        plan.free_sellable_ratio * 100.0
    ));

    TScoreView {
        total: round2(total),
        b1: round2(b1),
        b2: round2(b2),
        b3: round2(b3),
        b4: round2(b4),
        atr: round4(atr),
        coverage: round2(coverage),
        verdict: verdict.to_string(),
        veto,
        reasons,
    }
}

pub fn build_grid(low: f64, high: f64, count: i32) -> TGridView {
    let count = count.clamp(2, 8);
    let mut levels = Vec::with_capacity(count as usize + 1);
    for index in 0..=count {
        levels.push(round4(low + (high - low) * index as f64 / count as f64));
    }
    let sell = levels.iter().skip(1).cloned().collect();
    let buy = levels.iter().take(levels.len() - 1).cloned().collect();
    TGridView {
        width: round4((high - low) / count as f64),
        levels,
        sell,
        buy,
    }
}

fn open_sell_legs(trades: &[TTrade]) -> Vec<&TTrade> {
    let mut open: Vec<&TTrade> = Vec::new();
    for trade in trades.iter().filter(|trade| trade.status != "cancelled") {
        if trade.intent != "t_leg" {
            continue;
        }
        if trade.direction == "sell" {
            open.push(trade);
        } else if !open.is_empty() {
            open.remove(0);
        }
    }
    open
}

fn open_buy_legs(trades: &[TTrade]) -> Vec<&TTrade> {
    let mut open: Vec<&TTrade> = Vec::new();
    for trade in trades.iter().filter(|trade| trade.status != "cancelled") {
        if trade.intent != "t_leg" {
            continue;
        }
        if trade.direction == "buy" {
            open.push(trade);
        } else if !open.is_empty() {
            open.remove(0);
        }
    }
    open
}

fn advice_conditions(plan: &TPlan, range: RangeInfo) -> Vec<String> {
    vec![
        "只用持有满 30 天的份额：7–30 天赎回费 0.1%，不足 7 天 1.5%".to_string(),
        "15:00 前在销售渠道下单，按当日收盘净值成交，T+1 确认份额".to_string(),
        format!(
            "区间 {:.4}–{:.4} 连续 2 日跌破则暂停买入并重估",
            range.low, range.high
        ),
        format!(
            "单轮价差至少 {:.1}%，否则费用与误判不划算",
            plan.min_spread * 100.0
        ),
        format!(
            "T 仓不超过持仓市值的 {:.0}%，同时最多 2 条腿",
            plan.max_position_ratio * 100.0
        ),
    ]
}

fn build_levels(plan: &TPlan, grid: &TGridView, nav: f64, cash: f64) -> Vec<TLevelPlan> {
    let holding_value = nav * dec(plan.base_shares);
    let unit_budget = holding_value * plan.unit_ratio.max(0.0);
    let free_shares = dec(plan.base_shares) * plan.free_sellable_ratio;
    let mut rows = Vec::new();
    for (index, level) in grid.sell.iter().enumerate() {
        if *level <= 0.0 {
            continue;
        }
        let shares = (unit_budget / level).min(free_shares);
        let target = level * (1.0 - plan.min_spread);
        rows.push(TLevelPlan {
            index: index as i32 + 1,
            side: "sell".to_string(),
            nav: round4(*level),
            shares: round2(shares),
            amount: round2(shares * level),
            target_nav: round4(target),
            target_amount: round2(shares * target),
            profit: round2(shares * level * plan.min_spread),
            distance: round4(level / nav.max(0.0001) - 1.0),
            active: false,
        });
    }
    if cash > 0.0 {
        for (index, level) in grid.buy.iter().enumerate() {
            if *level <= 0.0 {
                continue;
            }
            let budget = cash.min(unit_budget);
            let shares = budget / level;
            let target = level * (1.0 + plan.min_spread);
            rows.push(TLevelPlan {
                index: index as i32 + 1,
                side: "buy".to_string(),
                nav: round4(*level),
                shares: round2(shares),
                amount: round2(shares * level),
                target_nav: round4(target),
                target_amount: round2(shares * target),
                profit: round2(shares * level * plan.min_spread),
                distance: round4(level / nav.max(0.0001) - 1.0),
                active: false,
            });
        }
    }
    for row in rows.iter_mut() {
        row.active = row.distance.abs() <= 0.02;
    }
    rows.sort_by(|a, b| {
        a.nav
            .partial_cmp(&b.nav)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows
}

pub fn build_advice(
    plan: Option<&TPlan>,
    range: Option<RangeInfo>,
    grid: Option<&TGridView>,
    nav: f64,
    cash: f64,
    trades: &[TTrade],
    date: &str,
    verdict: &str,
    veto: &[String],
) -> TAdviceView {
    let default_risk = "跌破区间下沿连续 2 日则区间失效，暂停买入并重估。".to_string();
    let mut out = TAdviceView {
        action: "pause".to_string(),
        date: date.to_string(),
        risk: default_risk.clone(),
        ..Default::default()
    };

    let Some(plan) = plan else {
        out.title = "先完成参数设置".to_string();
        out.sub = "录入份额、成本后，系统会自动评估；额度只影响买入腿。".to_string();
        out.reasons = vec!["尚未建立做T计划".to_string()];
        return out;
    };
    let Some(range) = range else {
        out.title = "不操作".to_string();
        out.sub = "历史净值不足，无法判断区间。".to_string();
        out.reasons = vec!["净值数据不足 60 个交易日".to_string()];
        return out;
    };
    if !plan.enabled {
        out.title = "已暂停".to_string();
        out.sub = "做T计划已关闭，不会生成新建议。".to_string();
        out.reasons = vec!["计划已关闭".to_string()];
        return out;
    }

    let conditions = advice_conditions(plan, range);
    let holding_value = nav * dec(plan.base_shares);
    let unit_budget = holding_value * plan.unit_ratio.max(0.0);
    let free_shares = dec(plan.base_shares) * plan.free_sellable_ratio;
    let sell_shares = (unit_budget / nav.max(0.0001)).min(free_shares);
    let buy_budget = cash.min(unit_budget);
    let buy_shares = buy_budget / nav.max(0.0001);

    let open = open_sell_legs(trades);
    if let Some(leg) = open.first() {
        let sell_nav = leg
            .nav
            .map(dec)
            .unwrap_or_else(|| dec(leg.amount) / dec(leg.shares).max(0.0001));
        let target = sell_nav * (1.0 - plan.min_spread);
        let shares = dec(leg.shares);
        if nav <= target {
            out.action = "buyback".to_string();
            out.title = "回补 1 档".to_string();
            out.sub = format!(
                "卖出腿 {:.4}，已回落至 {:.4}，价差覆盖费用。",
                sell_nav, nav
            );
            out.trigger_nav = round4(nav);
            out.shares = round2(shares);
            out.amount = round2(shares * nav);
            out.target_nav = round4(target);
            out.expected_profit = round2(shares * (sell_nav - nav));
            out.reasons = vec![
                format!(
                    "存在未回补卖出腿 {} 份，卖出价 {:.4}",
                    round2(shares),
                    sell_nav
                ),
                format!(
                    "当前 {:.4}，回落 {:.1}%，达到最小价差 {:.1}%",
                    nav,
                    (sell_nav / nav - 1.0) * 100.0,
                    plan.min_spread * 100.0
                ),
                format!("回补后成本下降约 ¥{:.0}", shares * (sell_nav - nav)),
            ];
            out.basis = vec![
                format!(
                    "卖出腿金额 ¥{:.0}，回补金额 ¥{:.0}",
                    shares * sell_nav,
                    shares * nav
                ),
                format!(
                    "价差 = {:.4} − {:.4} = {:.4}",
                    sell_nav,
                    nav,
                    sell_nav - nav
                ),
                format!(
                    "本轮毛利 ≈ ¥{:.0}；成本下降 ≈ {:.4} 元/份",
                    shares * (sell_nav - nav),
                    shares * (sell_nav - nav) / dec(plan.base_shares).max(0.0001)
                ),
            ];
            out.conditions = conditions;
            return out;
        }
        out.action = "hold".to_string();
        out.title = format!("等待回补 {:.4}", target);
        out.sub = format!("已有卖出腿 {:.4}，未到回补价。", sell_nav);
        out.trigger_nav = round4(target);
        out.shares = round2(shares);
        out.amount = round2(shares * target);
        out.target_nav = round4(target);
        out.expected_profit = round2(shares * (sell_nav - target));
        out.reasons = vec![
            format!("未回补卖出腿 {} 份，卖出价 {:.4}", round2(shares), sell_nav),
            format!(
                "回补目标 {:.4}，当前 {:.4}，还差 {:.1}%",
                target,
                nav,
                (nav / target - 1.0) * 100.0
            ),
            format!("回补需准备约 ¥{:.0}", shares * target),
        ];
        out.basis = vec![
            format!("回补目标 = 卖出价 × (1 − {:.1}%)", plan.min_spread * 100.0),
            format!("回补份额 = 卖出份额 {} 份", round2(shares)),
            format!(
                "回补金额 = {:.4} × {:.0} = ¥{:.0}",
                target,
                shares,
                shares * target
            ),
        ];
        out.conditions = conditions;
        return out;
    }

    if verdict == "不适合" || !veto.is_empty() || !range.valid {
        out.action = "pause".to_string();
        out.title = "不操作".to_string();
        out.sub = "当前不满足做T条件，等待区间确认。".to_string();
        out.trigger_nav = round4(nav);
        out.reasons = veto.iter().take(3).cloned().collect::<Vec<_>>();
        if out.reasons.len() < 3 {
            out.reasons.push(format!(
                "区间位置 {:.0}%，振幅 {:.1}%",
                range.position * 100.0,
                range.amplitude * 100.0
            ));
        }
        out.basis = vec![
            format!(
                "区间 {:.4}–{:.4}，振幅 {:.1}%，60 日斜率 {:+.3}%/日",
                range.low,
                range.high,
                range.amplitude * 100.0,
                range.slope_pct
            ),
            format!(
                "上下沿各触及 {} / {} 次，位置 {:.0}%",
                range.touches_low,
                range.touches_high,
                range.position * 100.0
            ),
            format!(
                "持仓成本 {:.4}，回本所需涨幅 {:+.1}%",
                dec(plan.base_cost),
                (dec(plan.base_cost) / nav.max(0.0001) - 1.0) * 100.0
            ),
        ];
        out.conditions = vec![
            "重新评估条件：连续 15 个交易日不再创新低".to_string(),
            "60 日斜率回到 ±0.08%/日以内".to_string(),
            format!(
                "净值在 {:.4}–{:.4} 区间内至少运行 40 个交易日，上下沿各触及 2 次",
                range.low, range.high
            ),
            "满足后再看做T建议；不满足时只记录观察，不投入新资金".to_string(),
        ];
        return out;
    }

    let Some(grid) = grid else {
        out.title = "不操作".to_string();
        out.sub = "网格未建立。".to_string();
        out.reasons = vec!["网格未建立".to_string()];
        return out;
    };

    let anchor = trades
        .iter()
        .filter(|trade| trade.intent == "t_leg" && trade.status != "cancelled")
        .last()
        .and_then(|trade| trade.nav.map(dec))
        .filter(|value| *value > 0.0)
        .unwrap_or_else(|| {
            let base = dec(plan.base_nav);
            if base > 0.0 {
                base
            } else {
                range.low
            }
        });

    if let Some(level) = grid.sell.iter().cloned().find(|level| *level > anchor) {
        if nav >= level && sell_shares > 0.0 {
            let target = nav * (1.0 - plan.min_spread);
            let amount = sell_shares * nav;
            let target_amount = sell_shares * target;
            let profit = amount - target_amount;
            let cost_delta = profit / dec(plan.base_shares).max(0.0001);
            let payback_now = if nav > 0.0 {
                dec(plan.base_cost) / nav - 1.0
            } else {
                0.0
            };
            let payback_after = if nav > 0.0 {
                (dec(plan.base_cost) - cost_delta) / nav - 1.0
            } else {
                0.0
            };
            out.action = "sell".to_string();
            out.title = "卖出 1 档".to_string();
            out.sub = format!(
                "参考净值 {:.4} 触及卖出档 {:.4}，卖出后等回落回补。",
                nav, level
            );
            out.trigger_nav = round4(level);
            out.shares = round2(sell_shares);
            out.amount = round2(amount);
            out.target_nav = round4(target);
            out.target_amount = round2(target_amount);
            out.expected_profit = round2(profit);
            out.reasons = vec![
                format!(
                    "区间 {:.4}–{:.4}，位置 {:.0}%，已到第 {} 档卖出价",
                    range.low,
                    range.high,
                    range.position * 100.0,
                    grid.sell
                        .iter()
                        .position(|item| *item == level)
                        .map(|index| index + 1)
                        .unwrap_or(1)
                ),
                format!(
                    "卖出 {:.0} 份，金额约 ¥{:.0}；回补目标 {:.4}",
                    sell_shares, amount, target
                ),
                format!(
                    "价差收益约 ¥{:.0}，可把成本降低 {:.4} 元/份",
                    profit, cost_delta
                ),
            ];
            out.basis = vec![
                format!(
                    "区间 {:.4}–{:.4}，{} 档，档宽 {:.4}（{:.1}%）",
                    range.low,
                    range.high,
                    plan.grid_count,
                    grid.width,
                    grid.width / nav.max(0.0001) * 100.0
                ),
                format!(
                    "单次金额 = 持仓市值 ¥{:.0} × {:.0}% = ¥{:.0}",
                    holding_value,
                    plan.unit_ratio * 100.0,
                    unit_budget
                ),
                format!(
                    "卖出份额 = ¥{:.0} ÷ {:.4} = {:.0} 份（满 30 天份额 {:.0} 份）",
                    unit_budget, nav, sell_shares, free_shares
                ),
                format!(
                    "回补目标 = 卖出价 × (1 − {:.1}%) = {:.4}，预计投入 ¥{:.0}",
                    plan.min_spread * 100.0,
                    target,
                    target_amount
                ),
                format!(
                    "价差收益 ≈ ¥{:.0}；成本下降 ≈ {:.4} 元/份，回本所需涨幅 {:.1}% → {:.1}%",
                    profit,
                    cost_delta,
                    payback_now * 100.0,
                    payback_after * 100.0
                ),
            ];
            out.conditions = conditions;
            out.risk = format!(
                "若卖出后继续上涨不回落，需更高价回补，仓位会永久减少。跌破 {:.4} 则区间失效。",
                range.low
            );
            return out;
        }
    }

    if let Some(level) = grid.buy.iter().rev().cloned().find(|level| *level < anchor) {
        if nav <= level {
            if cash <= 0.0 {
                out.action = "hold".to_string();
                out.title = "额度未设置".to_string();
                out.sub =
                    "已触及买入档，但可用余额为 0；正T（先卖后买）不需要额外资金。".to_string();
                out.trigger_nav = round4(level);
                out.reasons = vec![
                    format!("触及买入档 {:.4}", level),
                    "买入腿需要现金；可在参数设置里填初始额度".to_string(),
                    "若不想追加资金，等价格到卖出档先做正T".to_string(),
                ];
                out.basis = vec![format!(
                    "买入金额 = min(持仓市值 × {:.0}%, 可用余额) = min(¥{:.0}, ¥0)",
                    plan.unit_ratio * 100.0,
                    unit_budget
                )];
                out.conditions = conditions;
                return out;
            }
            let position_value: f64 = open_buy_legs(trades)
                .iter()
                .map(|trade| dec(trade.shares))
                .sum::<f64>()
                * nav;
            let position_limit = dec(plan.base_shares) * nav * plan.max_position_ratio;
            if position_value >= position_limit - 1.0 {
                out.action = "hold".to_string();
                out.title = "T 仓已满".to_string();
                out.sub = format!(
                    "T 仓占用 {:.0}%，已达上限，暂停买入。",
                    plan.max_position_ratio * 100.0
                );
                out.trigger_nav = round4(level);
                out.reasons = vec![
                    format!("T 仓市值约 ¥{:.0}", position_value),
                    format!(
                        "上限 ¥{:.0}（持仓的 {:.0}%）",
                        position_limit,
                        plan.max_position_ratio * 100.0
                    ),
                    "先回补或等仓位下降，再开新腿".to_string(),
                ];
                out.basis = vec![format!(
                    "T 仓占用 = 未了结买入腿市值 ¥{:.0} ÷ 持仓市值 ¥{:.0}",
                    position_value, holding_value
                )];
                out.conditions = conditions;
                return out;
            }
            let budget = buy_budget.min((position_limit - position_value).max(0.0));
            let shares = budget / nav.max(0.0001);
            if shares <= 0.0 {
                out.action = "hold".to_string();
                out.title = "余额不足".to_string();
                out.sub = "已触及买入档，但可用余额不足一档。".to_string();
                out.trigger_nav = round4(level);
                out.reasons = vec!["可用余额不足一档".to_string()];
                out.basis = vec![format!(
                    "可用余额 ¥{:.0}，单次上限 ¥{:.0}",
                    cash, unit_budget
                )];
                out.conditions = conditions;
                return out;
            }
            let target = nav * (1.0 + plan.min_spread);
            let amount = shares * nav;
            let target_amount = shares * target;
            let profit = target_amount - amount;
            let cost_delta = profit / dec(plan.base_shares).max(0.0001);
            out.action = "buy".to_string();
            out.title = "买入 1 档".to_string();
            out.sub = format!(
                "参考净值 {:.4} 触及买入档 {:.4}，反弹后卖出等量老份额。",
                nav, level
            );
            out.trigger_nav = round4(level);
            out.shares = round2(shares);
            out.amount = round2(amount);
            out.target_nav = round4(target);
            out.target_amount = round2(target_amount);
            out.expected_profit = round2(profit);
            out.reasons = vec![
                format!(
                    "区间 {:.4}–{:.4}，位置 {:.0}%，已到第 {} 档买入价",
                    range.low,
                    range.high,
                    range.position * 100.0,
                    grid.buy
                        .iter()
                        .position(|item| *item == level)
                        .map(|index| index + 1)
                        .unwrap_or(1)
                ),
                format!(
                    "买入 {:.0} 份，投入约 ¥{:.0}；反弹目标 {:.4}",
                    shares, amount, target
                ),
                format!(
                    "价差收益约 ¥{:.0}，成本降低 {:.4} 元/份",
                    profit, cost_delta
                ),
            ];
            out.basis = vec![
                format!(
                    "单次金额 = min(持仓市值 ¥{:.0} × {:.0}%, 可用余额 ¥{:.0}) = ¥{:.0}",
                    holding_value,
                    plan.unit_ratio * 100.0,
                    cash,
                    budget
                ),
                format!("买入份额 = ¥{:.0} ÷ {:.4} = {:.0} 份", budget, nav, shares),
                format!(
                    "反弹目标 = 买入价 × (1 + {:.1}%) = {:.4}，预计卖出 ¥{:.0}",
                    plan.min_spread * 100.0,
                    target,
                    target_amount
                ),
                format!(
                    "价差收益 ≈ ¥{:.0}；成本下降 ≈ {:.4} 元/份",
                    profit, cost_delta
                ),
            ];
            out.conditions = conditions;
            out.risk = format!(
                "买入后继续下跌会被套；跌破 {:.4} 连续 2 日暂停买入。",
                range.low
            );
            return out;
        }
    }

    let next_sell = grid
        .sell
        .iter()
        .cloned()
        .find(|level| *level > nav)
        .unwrap_or(range.high);
    let next_buy = grid
        .buy
        .iter()
        .rev()
        .cloned()
        .find(|level| *level < nav)
        .unwrap_or(range.low);
    let sell_distance = (next_sell / nav.max(0.0001) - 1.0).abs();
    let buy_distance = (nav / next_buy.max(0.0001) - 1.0).abs();
    let plan_sell = sell_distance <= buy_distance;
    let level = if plan_sell { next_sell } else { next_buy };
    if plan_sell && sell_shares > 0.0 {
        let target = level * (1.0 - plan.min_spread);
        out.shares = round2(sell_shares);
        out.amount = round2(sell_shares * level);
        out.target_nav = round4(target);
        out.target_amount = round2(sell_shares * target);
        out.expected_profit = round2(sell_shares * level * plan.min_spread);
    } else if !plan_sell && buy_shares > 0.0 {
        let target = level * (1.0 + plan.min_spread);
        out.shares = round2(buy_shares);
        out.amount = round2(buy_shares * level);
        out.target_nav = round4(target);
        out.target_amount = round2(buy_shares * target);
        out.expected_profit = round2(buy_shares * level * plan.min_spread);
    }
    out.action = "hold".to_string();
    out.title = format!("等待 {:.4}", level);
    out.sub = format!(
        "距卖出档 {:.1}%，距买入档 {:.1}%，今日不动。",
        (next_sell / nav.max(0.0001) - 1.0) * 100.0,
        (nav / next_buy.max(0.0001) - 1.0) * 100.0
    );
    out.trigger_nav = round4(level);
    out.reasons = vec![
        format!(
            "区间 {:.4}–{:.4}，振幅 {:.1}%，60 日斜率 {:+.3}%/日",
            range.low,
            range.high,
            range.amplitude * 100.0,
            range.slope_pct
        ),
        format!(
            "当前 {:.4}，位置 {:.0}%，未触及任何档位",
            nav,
            range.position * 100.0
        ),
        format!(
            "下一笔{}：{} 份，约 ¥{:.0}；触发价 {:.4}",
            if plan_sell { "卖出" } else { "买入" },
            round0(out.shares),
            out.amount,
            level
        ),
    ];
    out.basis = vec![
        format!(
            "单次金额 = 持仓市值 ¥{:.0} × {:.0}% = ¥{:.0}",
            holding_value,
            plan.unit_ratio * 100.0,
            unit_budget
        ),
        format!(
            "{}份额 = ¥{:.0} ÷ {:.4} = {:.0} 份",
            if plan_sell { "卖出" } else { "买入" },
            if plan_sell { unit_budget } else { buy_budget },
            nav,
            out.shares
        ),
        format!(
            "目标价 = 触发价 × (1 {} {:.1}%) = {:.4}",
            if plan_sell { "−" } else { "+" },
            plan.min_spread * 100.0,
            target_or(out.target_nav, level)
        ),
    ];
    out.conditions = conditions;
    out.risk = default_risk;
    out
}

fn round0(value: f64) -> f64 {
    value.round()
}

fn target_or(value: f64, fallback: f64) -> f64 {
    if value > 0.0 {
        value
    } else {
        fallback
    }
}

pub fn build_view(
    code: &str,
    plan: Option<&TPlan>,
    shares: f64,
    cost: f64,
    trades: &[TTrade],
    history: &[(String, f64)],
    today: &str,
) -> TView {
    let nav = history.last().map(|(_, value)| *value).unwrap_or(0.0);
    let nav_day = history
        .last()
        .map(|(day, _)| day.clone())
        .unwrap_or_default();
    let values: Vec<f64> = history.iter().map(|(_, value)| *value).collect();
    let detected = detect_range(&values, DEFAULT_LOOKBACK);
    let detected_or_manual = match (plan, detected) {
        (Some(plan), Some(mut info)) => {
            if plan.range_source == "manual" {
                if let (Some(low), Some(high)) = (plan.range_low, plan.range_high) {
                    let low = dec(low);
                    let high = dec(high);
                    if high > low && low > 0.0 {
                        info.low = low;
                        info.high = high;
                        info.amplitude = high / low - 1.0;
                        info.position = if high > low {
                            (nav - low) / (high - low)
                        } else {
                            0.5
                        };
                        info.valid = info.amplitude >= MIN_RANGE_AMPLITUDE
                            && info.amplitude <= MAX_RANGE_AMPLITUDE;
                    }
                }
            }
            Some(info)
        }
        (_, detected) => detected,
    };
    let plan_ref = plan.cloned().unwrap_or_else(|| {
        let mut fallback = TPlan::default();
        fallback.fund_code = code.to_string();
        fallback.base_shares = dec_from(shares);
        fallback.base_cost = dec_from(cost);
        fallback
    });
    let cash = cash_balance(&plan_ref, trades);
    let score = score_plan(&plan_ref, detected_or_manual, &values, nav, cash);
    let (avg_cost, total_shares) = diluted_cost(&plan_ref, trades);
    let value = total_shares * nav;
    let profit = value - total_shares * avg_cost;
    let profit_rate = if avg_cost > 0.0 {
        nav / avg_cost - 1.0
    } else {
        0.0
    };
    let payback = if nav > 0.0 { avg_cost / nav - 1.0 } else { 0.0 };
    let payback_before = if nav > 0.0 && cost > 0.0 {
        cost / nav - 1.0
    } else {
        0.0
    };

    let grid = detected_or_manual.map(|info| build_grid(info.low, info.high, plan_ref.grid_count));
    let levels = if score.verdict == "不适合" {
        Vec::new()
    } else {
        grid.as_ref()
            .map(|grid| build_levels(&plan_ref, grid, nav, cash))
            .unwrap_or_default()
    };
    let advice = build_advice(
        Some(&plan_ref),
        detected_or_manual,
        grid.as_ref(),
        nav,
        cash,
        trades,
        today,
        &score.verdict,
        &score.veto,
    );

    let mut pair_net: HashMap<String, f64> = HashMap::new();
    for trade in trades
        .iter()
        .filter(|trade| trade.intent == "t_leg" && trade.status != "cancelled")
    {
        let amount = dec(trade.amount);
        let fee = dec(trade.fee);
        let value = if trade.direction == "sell" {
            amount - fee
        } else {
            -(amount + fee)
        };
        *pair_net.entry(trade.pair_id.clone()).or_insert(0.0) += value;
    }
    let completed: Vec<f64> = pair_net
        .iter()
        .filter(|(pair_id, _)| {
            let id = pair_id.as_str();
            trades
                .iter()
                .any(|item| item.pair_id == id && item.leg_role == "open")
                && trades
                    .iter()
                    .any(|item| item.pair_id == id && item.leg_role == "close")
        })
        .map(|(_, value)| *value)
        .collect();
    let rounds = completed.len();
    let net = trades
        .iter()
        .filter(|trade| trade.intent == "t_leg" && trade.status != "cancelled")
        .map(|trade| {
            let amount = dec(trade.amount);
            let fee = dec(trade.fee);
            if trade.direction == "sell" {
                amount - fee
            } else {
                -(amount + fee)
            }
        })
        .sum::<f64>();
    let fees = trades.iter().map(|trade| dec(trade.fee)).sum::<f64>();
    let open_legs = open_sell_legs(trades).len();
    let used = trades
        .iter()
        .filter(|trade| trade.direction == "buy" && trade.status != "cancelled")
        .map(|trade| dec(trade.amount))
        .sum::<f64>();

    let loss_amount = ((avg_cost - nav) * total_shares).max(0.0);
    let avg_round_profit = if rounds > 0 {
        completed.iter().sum::<f64>() / rounds as f64
    } else {
        0.0
    };

    let history_view: Vec<TPoint> = history
        .iter()
        .rev()
        .take(250)
        .rev()
        .map(|(day, value)| TPoint {
            day: day.clone(),
            value: *value,
        })
        .collect();

    TView {
        plan: plan.cloned(),
        holding: THoldingView {
            shares: round2(total_shares),
            cost: round4(avg_cost),
            value: round2(value),
            profit: round2(profit),
            profit_rate: round4(profit_rate),
            payback: round4(payback),
        },
        range: detected_or_manual.map(|info| TRangeView {
            low: round4(info.low),
            high: round4(info.high),
            amplitude: round4(info.amplitude),
            slope_pct: round4(info.slope_pct),
            position: round4(info.position),
            touches_low: info.touches_low,
            touches_high: info.touches_high,
            days: info.days,
            valid: info.valid,
            source: plan
                .map(|plan| plan.range_source.clone())
                .unwrap_or_else(|| "auto".to_string()),
        }),
        score,
        grid,
        levels,
        advice,
        trades: trades.to_vec(),
        stats: TStatsView {
            rounds,
            net: round2(net),
            fees: round2(fees),
            cost: round4(avg_cost),
            cost_before: round4(cost),
            payback: round4(payback),
            payback_before: round4(payback_before),
            open_legs,
            loss_amount: round2(loss_amount),
            avg_round_profit: round2(avg_round_profit),
        },
        cash: TCashView {
            initial: round2(dec(plan_ref.cash_initial)),
            balance: cash,
            used: round2(used),
        },
        history: history_view,
        nav: round4(nav),
        nav_day,
        averaging: averaging_table(total_shares, avg_cost, nav),
        drift: drift_vs_cash(&values),
    }
}

pub fn auto_range(values: &[f64]) -> Option<(f64, f64)> {
    detect_range(values, DEFAULT_LOOKBACK)
        .filter(|info| info.valid)
        .map(|info| (round4(info.low), round4(info.high)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 零净漂移震荡序列：首尾同值，围绕 0.80 摆动，振幅约 7.8%。
    fn flat_series(days: usize) -> Vec<f64> {
        let cycles = 4.0;
        let step = cycles * 2.0 * std::f64::consts::PI / (days as f64 - 1.0);
        (0..days)
            .map(|index| 0.80 + (index as f64 * step).sin() * 0.03)
            .collect()
    }

    fn falling_series(days: usize) -> Vec<f64> {
        (0..days).map(|index| 1.10 - index as f64 * 0.002).collect()
    }

    /// 先跌后震荡：整体负漂移（做T 的适用场景），最后一天触及区间上沿。
    fn decline_then_range_at_upper() -> Vec<f64> {
        let mut values: Vec<f64> = (0..40).map(|index| 0.90 - index as f64 * 0.0025).collect();
        values.extend(flat_series(60));
        values.push(0.825);
        values
    }

    fn to_history(values: Vec<f64>) -> Vec<(String, f64)> {
        values
            .into_iter()
            .enumerate()
            .map(|(index, value)| (format!("2026-01-{index:02}"), value))
            .collect()
    }

    #[test]
    fn detects_flat_range() {
        let info = detect_range(&flat_series(60), 60).expect("range");
        assert!(info.valid, "flat series should be a valid range");
        assert!(info.amplitude > 0.04 && info.amplitude < 0.12);
        assert!(info.slope_pct.abs() < 0.05);
    }

    #[test]
    fn rejects_falling_trend() {
        let info = detect_range(&falling_series(60), 60).expect("range");
        assert!(!info.valid, "falling series must not be a valid range");
    }

    #[test]
    fn grid_has_expected_levels() {
        let grid = build_grid(0.70, 0.80, 4);
        assert_eq!(grid.levels.len(), 5);
        assert_eq!(grid.sell.len(), 4);
        assert_eq!(grid.buy.len(), 4);
        assert!((grid.width - 0.025).abs() < 1e-9);
    }

    #[test]
    fn diluted_cost_reflects_sell_then_buyback() {
        let mut plan = TPlan::default();
        plan.base_shares = Decimal::from(1000);
        plan.base_cost = Decimal::from_f64_retain(1.0).unwrap();
        plan.cash_initial = Decimal::from(10000);
        let trades = vec![
            TTrade {
                direction: "sell".into(),
                shares: Decimal::from(100),
                amount: Decimal::from_f64_retain(80.0).unwrap(),
                ..Default::default()
            },
            TTrade {
                direction: "buy".into(),
                shares: Decimal::from(100),
                amount: Decimal::from_f64_retain(70.0).unwrap(),
                ..Default::default()
            },
        ];
        let (cost, shares) = diluted_cost(&plan, &trades);
        assert!((shares - 1000.0).abs() < 1e-6);
        assert!((cost - 0.99).abs() < 1e-6, "cost was {cost}");
    }

    #[test]
    fn cancelled_trade_is_ignored() {
        let plan = TPlan {
            base_shares: Decimal::from(1000),
            base_cost: Decimal::from_f64_retain(1.0).unwrap(),
            cash_initial: Decimal::from(1000),
            ..Default::default()
        };
        let trade = TTrade {
            direction: "buy".into(),
            shares: Decimal::from(100),
            amount: Decimal::from(100),
            status: "cancelled".into(),
            ..Default::default()
        };
        assert_eq!(cash_balance(&plan, &[trade]), 1000.0);
    }

    // ---------- 加仓摊薄 ----------

    #[test]
    fn averaging_row_dilutes_cost() {
        // 004857 实测口径：98758.30 份，成本 1.0716，净值 0.6946
        let row = averaging_row(98_758.30, 1.0716, 0.6946, 100_000.0);
        assert!(
            (row.new_shares - 143_967.9).abs() < 1.0,
            "{}",
            row.new_shares
        );
        assert!((row.total_shares - 242_726.2).abs() < 1.0);
        assert!((row.cost - 0.8480).abs() < 0.0005, "cost {}", row.cost);
        // 回本需涨 54.3% → 22.1%，降幅约 -32.2pp
        assert!(
            (row.payback - 0.221).abs() < 0.002,
            "payback {}",
            row.payback
        );
        assert!(
            (row.payback_drop + 0.322).abs() < 0.002,
            "drop {}",
            row.payback_drop
        );
    }

    #[test]
    fn averaging_row_zero_amount_keeps_cost() {
        let row = averaging_row(10_000.0, 1.20, 0.80, 0.0);
        assert!((row.new_shares).abs() < 1e-9);
        assert!((row.cost - 1.20).abs() < 1e-9);
        assert!((row.payback - 0.5).abs() < 1e-9, "payback {}", row.payback);
        assert!((row.payback_drop).abs() < 1e-9);
    }

    #[test]
    fn averaging_row_handles_zero_nav() {
        let row = averaging_row(1000.0, 1.0, 0.0, 10_000.0);
        assert_eq!(row.new_shares, 0.0);
        assert_eq!(row.total_shares, 1000.0);
    }

    #[test]
    fn averaging_table_covers_ladder() {
        let table = averaging_table(98_758.30, 1.0716, 0.6946);
        assert_eq!(table.len(), AVERAGING_LADDER.len());
        assert_eq!(table[0].amount, 0.0);
        // 加仓越多，成本越低，回本涨幅越小
        for pair in table.windows(2) {
            assert!(pair[1].cost <= pair[0].cost);
            assert!(pair[1].payback <= pair[0].payback);
        }
    }

    // ---------- 持有 vs 现金 ----------

    #[test]
    fn drift_flags_falling_fund_below_cash() {
        let drift = drift_vs_cash(&falling_series(300)).expect("drift");
        assert!(!drift.beat_cash);
        assert!(drift.cagr < CASH_BENCHMARK);
        assert!((drift.excess - (drift.cagr - CASH_BENCHMARK)).abs() < 1e-9);
    }

    #[test]
    fn drift_flags_rising_fund_above_cash() {
        let values: Vec<f64> = (0..300).map(|index| 1.0 + index as f64 * 0.001).collect();
        let drift = drift_vs_cash(&values).expect("drift");
        assert!(drift.beat_cash);
        assert!(drift.cagr > CASH_BENCHMARK + DRIFT_VETO_MARGIN);
    }

    #[test]
    fn drift_needs_enough_history() {
        assert!(drift_vs_cash(&[1.0, 1.01, 1.02]).is_none());
        // 不足一年不年化，避免短期涨跌被放大成误导性数字
        assert!(drift_vs_cash(&flat_series(120)).is_none());
        assert!(drift_vs_cash(&flat_series(249)).is_none());
        assert!(drift_vs_cash(&flat_series(250)).is_some());
    }

    // ---------- 新评分规则 ----------

    #[test]
    fn positive_drift_is_vetoed() {
        let values: Vec<f64> = (0..300).map(|index| 1.0 + index as f64 * 0.001).collect();
        let plan = TPlan::default();
        let score = score_plan(&plan, None, &values, 1.299, 0.0);
        assert_eq!(score.verdict, "不适合");
        assert!(
            score.veto.iter().any(|item| item.contains("长期跑赢现金")),
            "veto: {:?}",
            score.veto
        );
        assert_eq!(score.b3, 0.0, "正漂移资产漂移得分应为 0");
    }

    #[test]
    fn low_volatility_is_vetoed() {
        let values: Vec<f64> = (0..120).map(|index| 1.0 + index as f64 * 0.00002).collect();
        let plan = TPlan::default();
        let score = score_plan(&plan, None, &values, 1.002, 0.0);
        assert_eq!(score.verdict, "不适合");
        assert!(
            score.veto.iter().any(|item| item.contains("日均波动")),
            "veto: {:?}",
            score.veto
        );
    }

    #[test]
    fn insufficient_history_is_vetoed() {
        let values = flat_series(40);
        let plan = TPlan::default();
        let score = score_plan(&plan, None, &values, 0.80, 0.0);
        assert!(
            score.veto.iter().any(|item| item.contains("历史净值不足")),
            "veto: {:?}",
            score.veto
        );
    }

    // ---------- build_view 集成 ----------

    #[test]
    fn view_exposes_averaging_and_drift() {
        let history = to_history(falling_series(300));
        let view = build_view(
            "000000",
            None,
            98_758.30,
            1.0716,
            &[],
            &history,
            "2026-12-07",
        );
        assert_eq!(view.averaging.len(), AVERAGING_LADDER.len());
        let drift = view.drift.expect("drift");
        assert!(!drift.beat_cash, "falling series must not beat cash");
    }

    #[test]
    fn advice_pauses_without_valid_range() {
        let plan = TPlan {
            base_shares: Decimal::from(1000),
            base_cost: Decimal::from_f64_retain(1.0).unwrap(),
            cash_initial: Decimal::from(10000),
            ..Default::default()
        };
        let history = to_history(falling_series(80));
        let view = build_view(
            "000000",
            Some(&plan),
            1000.0,
            1.0,
            &[],
            &history,
            "2026-12-07",
        );
        assert_eq!(view.advice.action, "pause");
        assert_eq!(view.score.verdict, "不适合");
        assert!(!view.score.veto.is_empty());
    }

    #[test]
    fn advice_sells_at_upper_band() {
        let plan = TPlan {
            base_shares: Decimal::from(10000),
            base_cost: Decimal::from_f64_retain(0.80).unwrap(),
            cash_initial: Decimal::ZERO,
            base_nav: Decimal::from_f64_retain(0.80).unwrap(),
            ..Default::default()
        };
        let history = to_history(decline_then_range_at_upper());
        let view = build_view(
            "000000",
            Some(&plan),
            10000.0,
            0.80,
            &[],
            &history,
            "2026-12-07",
        );
        assert_eq!(view.advice.action, "sell", "advice: {:?}", view.advice);
        assert!(view.advice.shares > 0.0);
    }

    #[test]
    fn auto_assessment_without_plan_gives_actionable_levels() {
        let history = to_history(decline_then_range_at_upper());
        let view = build_view("000000", None, 10000.0, 0.80, &[], &history, "2026-12-07");
        assert!(view.plan.is_none(), "no plan should still evaluate");
        assert_ne!(view.advice.action, "setup", "should not gate behind setup");
        assert!(view.score.total > 0.0);
        assert!(view.advice.basis.len() >= 3);
        assert!(!view.advice.conditions.is_empty());
        if view.score.verdict != "不适合" {
            assert!(!view.levels.is_empty());
            assert!(view
                .levels
                .iter()
                .any(|level| { level.side == "sell" && level.shares > 0.0 && level.amount > 0.0 }));
        }
    }

    #[test]
    fn pause_advice_explains_basis_and_conditions() {
        let plan = TPlan {
            base_shares: Decimal::from(1000),
            base_cost: Decimal::from_f64_retain(1.0).unwrap(),
            cash_initial: Decimal::from(10000),
            ..Default::default()
        };
        let history = to_history(falling_series(80));
        let view = build_view(
            "000000",
            Some(&plan),
            1000.0,
            1.0,
            &[],
            &history,
            "2026-12-07",
        );
        assert_eq!(view.advice.action, "pause");
        assert!(view.advice.basis.len() >= 3);
        assert!(view
            .advice
            .conditions
            .iter()
            .any(|item| item.contains("重新评估")));
        assert!(view.levels.is_empty(), "no level plan when unsuitable");
    }
}
