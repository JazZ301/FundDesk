use crate::clock::{day, estimate_market_closure, is_fresh_estimate};
use crate::model::{Board, Estimate, Holding, Nav, Snapshot};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DayProfitExclusion {
    MissingNav,
    MoneyFund,
    IncompletePublishedNav,
    MissingEstimate,
    DifferentMarketDay,
    StaleEstimate,
    MismatchedBase,
}

impl DayProfitExclusion {
    pub fn title(self) -> &'static str {
        match self {
            Self::MissingNav => "缺少正式净值",
            Self::MoneyFund => "货币基金",
            Self::IncompletePublishedNav => "已披露，缺少涨跌幅或前一净值",
            Self::MissingEstimate => "暂无可用估值",
            Self::DifferentMarketDay => "估值归属其他交易日",
            Self::StaleEstimate => "估值时间超出有效范围",
            Self::MismatchedBase => "估值基准日与正式净值日不一致",
        }
    }

    pub fn display_title(self) -> &'static str {
        match self {
            Self::MissingNav => "缺少最新净值",
            Self::MoneyFund => self.title(),
            Self::IncompletePublishedNav => "最新净值缺少涨跌幅或前一净值",
            Self::MissingEstimate => "暂无可用估算",
            Self::DifferentMarketDay => "估算属于其他交易日",
            Self::StaleEstimate => "估算时间已过期",
            Self::MismatchedBase => "估算基准日与最新净值日不一致",
        }
    }
}

impl Snapshot {
    pub fn effective_estimate(&self, now: DateTime<Utc>) -> Option<&Estimate> {
        if self.estimate_available == Some(false) {
            return None;
        }
        let estimate = self.estimate.as_ref()?;
        if !is_fresh_estimate(estimate, now) {
            return None;
        }
        if let Some(nav) = self.nav() {
            if estimate.market_day <= nav.day {
                return None;
            }
            if estimate.base_day.as_deref() != Some(nav.day.as_str()) {
                return None;
            }
        }
        Some(estimate)
    }

    pub fn merge_history(&mut self, rows: &[Nav]) {
        let mut by_day = std::collections::HashMap::new();
        for row in &self.history {
            by_day.insert(row.day.clone(), row.clone());
        }
        for row in rows {
            if let Some(existing) = by_day.get(&row.day) {
                if existing.source == "天天基金" && row.source != "天天基金" {
                    continue;
                }
            }
            by_day.insert(row.day.clone(), row.clone());
        }
        let mut values = by_day.into_values().collect::<Vec<_>>();
        values.sort_by(|left, right| left.day.cmp(&right.day));
        let start = values.len().saturating_sub(365);
        self.history = values[start..].to_vec();
    }

    /// 估值是否以当前最新官方净值为基准。
    pub fn estimate_matches_nav_day(&self, quote: &Estimate) -> bool {
        self.nav()
            .is_none_or(|nav| quote.base_day.as_deref() == Some(nav.day.as_str()))
    }

    /// 按来源优先级合并估值，返回是否采纳。
    ///
    /// 目标 ETF 的 IOPV 口径优先于新浪财经的模型估算。只要已有一条仍然有效的
    /// 目标 ETF 估值，就不能被时间戳更新的新浪估值覆盖；反过来，目标 ETF 可以
    /// 替换有效的新浪估值，即使它的采样时间略早，避免来源在两个刷新周期之间摇摆。
    pub fn merge_estimate(
        &mut self,
        quote: &Estimate,
        source: &str,
        existing_usable: bool,
    ) -> bool {
        if let Some(existing) = &self.estimate {
            let incoming_priority = estimate_source_priority(Some(source));
            let current_priority = estimate_source_priority(self.estimate_source.as_deref());
            if existing_usable {
                if incoming_priority < current_priority {
                    return false;
                }
                if incoming_priority == current_priority && existing.timestamp.0 > quote.timestamp.0
                {
                    return false;
                }
            }
        }
        self.estimate = Some(quote.clone());
        self.estimate_source = Some(source.to_string());
        true
    }
}

fn estimate_source_priority(source: Option<&str>) -> u8 {
    match source {
        Some("目标 ETF") => 2,
        Some("新浪财经") => 1,
        _ => 0,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FundMetrics {
    pub value: Option<Decimal>,
    pub rate: Option<Decimal>,
    pub profit: Option<Decimal>,
    pub estimated_day_profit: Option<Decimal>,
    pub published_day_profit: Option<Decimal>,
    pub latest_published_day_profit: Option<Decimal>,
    pub latest_published_day: Option<String>,
    pub day_profit_exclusion: Option<DayProfitExclusion>,
}

impl FundMetrics {
    pub fn display_day_profit(&self, closure: bool) -> Option<Decimal> {
        self.published_day_profit
            .or(self.estimated_day_profit)
            .or(if closure {
                self.latest_published_day_profit
            } else {
                None
            })
    }

    pub fn display_day(&self, today: &str, closure: bool) -> Option<String> {
        if self.estimated_day_profit.is_some() && self.published_day_profit.is_none() {
            return Some(today.to_string());
        }
        if self.published_day_profit.is_some() {
            return self.latest_published_day.clone();
        }
        if closure {
            return self.latest_published_day.clone();
        }
        None
    }

    pub fn new(holding: &Holding, snapshot: &Snapshot, now: DateTime<Utc>) -> Self {
        let Some(shares) = holding.shares.filter(|shares| *shares > Decimal::ZERO) else {
            return Self {
                day_profit_exclusion: if holding.shares.unwrap_or_default() > Decimal::ZERO {
                    Some(DayProfitExclusion::MissingNav)
                } else {
                    None
                },
                ..Self::default()
            };
        };
        let Some(nav) = snapshot.nav() else {
            return Self {
                day_profit_exclusion: Some(DayProfitExclusion::MissingNav),
                ..Self::default()
            };
        };

        let is_money = holding.fund.is_money() || nav.annualized_rate.is_some();
        let unit_value = if is_money { Decimal::ONE } else { nav.value };
        let value = shares * unit_value;
        let (profit, rate) = match holding.cost_per_share {
            Some(cost) if cost > Decimal::ZERO && !is_money => {
                let profit = (unit_value - cost) * shares;
                let rate = (unit_value - cost) / cost * Decimal::ONE_HUNDRED;
                (Some(profit), Some(rate))
            }
            _ => (None, None),
        };
        let latest_published_day_profit = if is_money {
            None
        } else {
            snapshot
                .history
                .iter()
                .rev()
                .nth(1)
                .filter(|previous| previous.day < nav.day && previous.annualized_rate.is_none())
                .and_then(|previous| {
                    let nav_rate = nav.rate?;
                    if nav.value > Decimal::ZERO && previous.value > Decimal::ZERO {
                        // 涨跌幅通常只保留两位小数，直接乘 rate 会把舍入误差放大成几元甚至几十元。
                        // 正常情况下用净值差计算精确收益；若与披露涨跌幅偏差超过舍入范围
                        // （分红、拆分等导致净值口径变化），退回按披露涨跌幅计算。
                        let implied =
                            (nav.value - previous.value) / previous.value * Decimal::ONE_HUNDRED;
                        if (implied - nav_rate).abs() <= Decimal::new(2, 2) {
                            return Some((nav.value - previous.value) * shares);
                        }
                    }
                    Some(previous.value * nav_rate / Decimal::ONE_HUNDRED * shares)
                })
        };
        let latest_published_day = latest_published_day_profit
            .as_ref()
            .map(|_| nav.day.clone());

        let today = day(now);
        let mut estimated = None;
        let mut published = None;
        let mut exclusion = None;

        if is_money {
            exclusion = Some(DayProfitExclusion::MoneyFund);
        } else if nav.day == today {
            match latest_published_day_profit {
                Some(profit) => published = Some(profit),
                None => exclusion = Some(DayProfitExclusion::IncompletePublishedNav),
            }
        } else if holding.fund.is_cross_border() && latest_published_day_profit.is_some() {
            // QDII 净值按收益到账日确认（通常滞后一天）：当日收益按最新已确认净值日的
            // 实际涨跌计，不拿目标 ETF 的盘中预测值替代。与养基宝/基金 App 的收益明细一致。
            published = latest_published_day_profit;
        } else if snapshot
            .estimate
            .as_ref()
            .is_some_and(|estimate| estimate.market_day != today)
        {
            exclusion = Some(DayProfitExclusion::DifferentMarketDay);
        } else if snapshot
            .estimate
            .as_ref()
            .is_some_and(|estimate| estimate.base_day.as_deref() != Some(nav.day.as_str()))
        {
            exclusion = Some(DayProfitExclusion::MismatchedBase);
        } else if let Some(quote) = snapshot.effective_estimate(now) {
            if quote.base_day.as_deref() == Some(nav.day.as_str()) {
                estimated = Some((quote.value - nav.value) * shares);
            } else {
                exclusion = Some(DayProfitExclusion::MismatchedBase);
            }
        } else {
            exclusion = Some(
                if snapshot.estimate.is_none() || snapshot.estimate_available == Some(false) {
                    DayProfitExclusion::MissingEstimate
                } else {
                    DayProfitExclusion::StaleEstimate
                },
            );
        }

        Self {
            value: Some(value),
            rate,
            profit,
            estimated_day_profit: estimated,
            published_day_profit: published,
            latest_published_day_profit,
            latest_published_day,
            day_profit_exclusion: exclusion,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portfolio {
    pub day: String,
    pub day_profit_day: Option<String>,
    pub value: Option<Decimal>,
    pub estimated_day_profit: Option<Decimal>,
    pub published_day_profit: Option<Decimal>,
    pub estimated_day_count: usize,
    pub published_day_count: usize,
    pub holding_count: usize,
    pub day_profit_exclusions: HashMap<DayProfitExclusion, usize>,
    pub profit: Option<Decimal>,
    pub total_cost: Option<Decimal>,
    pub cost_count: usize,
    pub profit_count: usize,
    pub profit_rate: Option<Decimal>,
    pub estimated_coverage: Option<Decimal>,
    pub missing_valuation_count: usize,
}

impl Portfolio {
    pub fn new(board: &Board, now: DateTime<Utc>) -> Self {
        let mut portfolio = Self {
            day: day(now),
            ..Self::default()
        };
        let closure = estimate_market_closure(now).is_some();
        let mut day_profit_days = std::collections::HashSet::new();
        let mut estimated_value = Decimal::ZERO;
        let mut comparable_cost = Decimal::ZERO;
        for holding in board
            .holdings
            .iter()
            .filter(|holding| holding.shares.unwrap_or_default() > Decimal::ZERO)
        {
            portfolio.holding_count += 1;
            let empty = Snapshot::default();
            let snapshot = board.snapshots.get(holding.id()).unwrap_or(&empty);
            let metrics = FundMetrics::new(holding, snapshot, now);
            match metrics.value {
                Some(value) => {
                    portfolio.value = Some(portfolio.value.unwrap_or_default() + value);
                    if metrics.estimated_day_profit.is_some() {
                        estimated_value += value;
                    }
                }
                None => portfolio.missing_valuation_count += 1,
            }
            if let Some(profit) = metrics.published_day_profit {
                portfolio.published_day_profit =
                    Some(portfolio.published_day_profit.unwrap_or_default() + profit);
                portfolio.published_day_count += 1;
                if let Some(day) = &metrics.latest_published_day {
                    day_profit_days.insert(day.clone());
                }
            } else if let Some(profit) = metrics.estimated_day_profit {
                portfolio.estimated_day_profit =
                    Some(portfolio.estimated_day_profit.unwrap_or_default() + profit);
                portfolio.estimated_day_count += 1;
                day_profit_days.insert(portfolio.day.clone());
            } else if closure {
                if let Some(profit) = metrics.latest_published_day_profit {
                    portfolio.published_day_profit =
                        Some(portfolio.published_day_profit.unwrap_or_default() + profit);
                    portfolio.published_day_count += 1;
                    if let Some(day) = &metrics.latest_published_day {
                        day_profit_days.insert(day.clone());
                    }
                } else if let Some(exclusion) = metrics.day_profit_exclusion {
                    *portfolio
                        .day_profit_exclusions
                        .entry(exclusion)
                        .or_default() += 1;
                }
            } else if let Some(exclusion) = metrics.day_profit_exclusion {
                *portfolio
                    .day_profit_exclusions
                    .entry(exclusion)
                    .or_default() += 1;
            }
            if let Some(cost) = holding.cost_per_share.filter(|cost| *cost > Decimal::ZERO) {
                let cost = holding.shares.unwrap_or_default() * cost;
                portfolio.total_cost = Some(portfolio.total_cost.unwrap_or_default() + cost);
                portfolio.cost_count += 1;
                if let Some(profit) = metrics.profit {
                    portfolio.profit = Some(portfolio.profit.unwrap_or_default() + profit);
                    portfolio.profit_count += 1;
                    comparable_cost += cost;
                }
            }
        }
        if let Some(value) = portfolio.value {
            if value > Decimal::ZERO && portfolio.missing_valuation_count == 0 {
                portfolio.estimated_coverage = Some(estimated_value / value * Decimal::ONE_HUNDRED);
            }
        }
        if comparable_cost > Decimal::ZERO {
            portfolio.profit_rate = portfolio
                .profit
                .map(|profit| profit / comparable_cost * Decimal::ONE_HUNDRED);
        }
        if day_profit_days.len() == 1 {
            portfolio.day_profit_day = day_profit_days.into_iter().next();
        }
        portfolio
    }

    pub fn day_profit(&self) -> Option<Decimal> {
        match (&self.published_day_profit, &self.estimated_day_profit) {
            (None, None) => None,
            (published, estimated) => {
                Some(published.unwrap_or_default() + estimated.unwrap_or_default())
            }
        }
    }

    pub fn covered_day_count(&self) -> usize {
        self.estimated_day_count + self.published_day_count
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EstimateHealth {
    pub fresh_count: usize,
    pub stale_count: usize,
    pub failed_count: usize,
    pub missing_count: usize,
}

impl EstimateHealth {
    pub fn new(
        board: &Board,
        failures: &std::collections::HashSet<String>,
        now: DateTime<Utc>,
    ) -> Self {
        let mut health = Self::default();
        for holding in board
            .holdings
            .iter()
            .filter(|holding| !holding.fund.is_money())
        {
            if failures.contains(holding.id()) {
                health.failed_count += 1;
                continue;
            }
            let snapshot = board
                .snapshots
                .get(holding.id())
                .cloned()
                .unwrap_or_default();
            if snapshot.effective_estimate(now).is_some() {
                health.fresh_count += 1;
            } else if snapshot.estimate.is_some() {
                health.stale_count += 1;
            } else {
                health.missing_count += 1;
            }
        }
        health
    }

    pub fn issue_count(&self) -> usize {
        self.stale_count + self.failed_count
    }

    pub fn has_issue(&self) -> bool {
        self.issue_count() > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::timestamp;
    use crate::model::{Fund, Nav};
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn dec(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    fn nav(day: &str, value: &str, rate: &str) -> Nav {
        Nav {
            day: day.to_string(),
            value: dec(value),
            rate: Some(dec(rate)),
            annualized_rate: None,
            cumulative_value: None,
            source: "test".to_string(),
        }
    }

    fn board_with_navs() -> Board {
        let mut board = Board::default();
        board.holdings.push(Holding {
            fund: Fund {
                code: "000001".to_string(),
                name: "测试基金".to_string(),
                kind: "指数型-股票".to_string(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(dec("100")),
            cost_per_share: None,
            groups: None,
        });
        board.snapshots.insert(
            "000001".to_string(),
            Snapshot {
                history: vec![
                    nav("2026-11-26", "1.0", "1.0"),
                    nav("2026-11-27", "1.1", "10.0"),
                ],
                ..Snapshot::default()
            },
        );
        board
    }

    #[test]
    fn portfolio_return_uses_only_costs_with_computable_profit() {
        let mut board = board_with_navs();
        board.holdings[0].cost_per_share = Some(dec("1"));
        let mut missing_nav = board.holdings[0].clone();
        missing_nav.fund.code = "000002".to_string();
        missing_nav.cost_per_share = Some(dec("2"));
        let mut missing_cost = board.holdings[0].clone();
        missing_cost.fund.code = "000003".to_string();
        missing_cost.cost_per_share = None;
        let mut zero_cost = missing_cost.clone();
        zero_cost.fund.code = "000004".to_string();
        zero_cost.cost_per_share = Some(Decimal::ZERO);
        let snapshot = board.snapshots["000001"].clone();
        board
            .snapshots
            .insert("000003".to_string(), snapshot.clone());
        board.snapshots.insert("000004".to_string(), snapshot);
        board
            .holdings
            .extend([missing_nav, missing_cost, zero_cost]);

        let portfolio = Portfolio::new(&board, timestamp("2026-11-29", "12:23").unwrap());
        assert_eq!(portfolio.holding_count, 4);
        assert_eq!(portfolio.total_cost, Some(dec("300")));
        assert_eq!(portfolio.cost_count, 2);
        assert_eq!(portfolio.profit_count, 1);
        assert_eq!(portfolio.profit, Some(dec("10")));
        assert_eq!(portfolio.profit_rate, Some(dec("10")));
    }

    #[test]
    fn weekend_uses_latest_published_day_profit() {
        let now = timestamp("2026-11-29", "12:23").unwrap();
        let portfolio = Portfolio::new(&board_with_navs(), now);
        assert_eq!(portfolio.day_profit(), Some(dec("10.0")));
        assert_eq!(portfolio.published_day_count, 1);
        assert_eq!(portfolio.day_profit_day.as_deref(), Some("2026-11-27"));
    }

    #[test]
    fn trading_day_does_not_backfill_previous_session_as_today() {
        let now = timestamp("2026-11-30", "10:00").unwrap();
        let portfolio = Portfolio::new(&board_with_navs(), now);
        assert_eq!(portfolio.day_profit(), None);
        assert_eq!(portfolio.published_day_count, 0);
    }

    fn estimate(
        day: &str,
        base_day: Option<&str>,
        percent: &str,
        timestamp_value: DateTime<Utc>,
    ) -> Estimate {
        Estimate {
            timestamp: crate::swift::SwiftDate::from_utc(timestamp_value),
            market_day: day.to_string(),
            base_day: base_day.map(str::to_string),
            value: dec("1.2"),
            percent: dec(percent),
        }
    }

    #[test]
    fn effective_estimate_requires_current_nav_as_base() {
        let now = timestamp("2026-11-30", "10:00").unwrap();
        let mut snapshot = Snapshot {
            history: vec![nav("2026-11-27", "1.1", "10.0")],
            ..Snapshot::default()
        };
        snapshot.estimate = Some(estimate(
            "2026-11-30",
            Some("2026-11-26"),
            "1.0",
            now - chrono::Duration::minutes(5),
        ));
        assert!(snapshot.effective_estimate(now).is_none());
        assert!(!snapshot.estimate_matches_nav_day(snapshot.estimate.as_ref().unwrap()));

        snapshot.estimate = Some(estimate(
            "2026-11-30",
            Some("2026-11-27"),
            "1.0",
            now - chrono::Duration::minutes(5),
        ));
        assert!(snapshot.effective_estimate(now).is_some());
        assert!(snapshot.estimate_matches_nav_day(snapshot.estimate.as_ref().unwrap()));
    }

    #[test]
    fn day_profit_reports_mismatched_estimate_base() {
        let now = timestamp("2026-11-30", "10:00").unwrap();
        let mut board = board_with_navs();
        let snapshot = board.snapshots.get_mut("000001").unwrap();
        snapshot.estimate = Some(estimate(
            "2026-11-30",
            Some("2026-11-26"),
            "1.0",
            now - chrono::Duration::minutes(5),
        ));

        let metrics = FundMetrics::new(&board.holdings[0], snapshot, now);
        assert_eq!(metrics.estimated_day_profit, None);
        assert_eq!(
            metrics.day_profit_exclusion,
            Some(DayProfitExclusion::MismatchedBase)
        );
    }

    #[test]
    fn published_day_profit_uses_exact_nav_difference_over_rounded_rate() {
        let now = timestamp("2026-12-15", "21:05").unwrap();
        let mut holding = board_with_navs().holdings.remove(0);
        holding.shares = Some(dec("140704.49"));
        let snapshot = Snapshot {
            history: vec![
                nav("2026-12-11", "1.1378", "0.85"),
                // 涨跌幅四舍五入为 0.03%，实际变化为 +0.0003（0.0264%）
                nav("2026-12-15", "1.1381", "0.03"),
            ],
            ..Snapshot::default()
        };

        let metrics = FundMetrics::new(&holding, &snapshot, now);
        assert_eq!(metrics.published_day_profit, Some(dec("42.211347")));
        assert_eq!(metrics.latest_published_day.as_deref(), Some("2026-12-15"));
        // 按两位小数的 0.03% 计算会得到 48.03，误差 5.82 元。
        let rounded = dec("1.1378") * dec("0.03") / dec("100") * dec("140704.49");
        assert!((rounded - dec("42.211347")).abs() > dec("5"));
    }

    #[test]
    fn published_day_profit_falls_back_to_rate_when_nav_diff_looks_like_dividend() {
        let now = timestamp("2026-12-15", "21:05").unwrap();
        let mut holding = board_with_navs().holdings.remove(0);
        holding.shares = Some(dec("100"));
        let snapshot = Snapshot {
            history: vec![
                nav("2026-12-11", "1.2000", "0.0"),
                // 除息日：净值下降但披露涨跌幅为正
                nav("2026-12-15", "1.1000", "0.5"),
            ],
            ..Snapshot::default()
        };

        let metrics = FundMetrics::new(&holding, &snapshot, now);
        assert_eq!(metrics.published_day_profit, Some(dec("0.600000")));
    }

    #[test]
    fn qdii_day_profit_uses_latest_confirmed_nav_gain_instead_of_estimate() {
        let now = timestamp("2026-12-15", "21:05").unwrap();
        let mut board = board_with_navs();
        board.holdings[0].fund.name = "易方达中证海外互联网50ETF联接(QDII)A".to_string();
        board.holdings[0].fund.kind = "指数型-海外股票".to_string();
        board.holdings[0].shares = Some(dec("142552.56"));
        let snapshot = board.snapshots.get_mut("000001").unwrap();
        snapshot.history = vec![
            nav("2026-12-11", "0.7078", "0.51"),
            nav("2026-12-14", "0.7123", "0.64"),
        ];
        snapshot.estimate = Some(Estimate {
            timestamp: crate::swift::SwiftDate::from_utc(now - chrono::Duration::minutes(5)),
            market_day: "2026-12-15".to_string(),
            base_day: Some("2026-12-14".to_string()),
            value: dec("0.7017"),
            percent: dec("-1.4915"),
        });

        let metrics = FundMetrics::new(&board.holdings[0], snapshot, now);
        // 12-14 已确认收益：0.0045 × 142552.56 = 641.49，而不是 12-15 的预测值 -1514。
        assert_eq!(metrics.published_day_profit, Some(dec("641.48652")));
        assert_eq!(metrics.estimated_day_profit, None);
        assert_eq!(metrics.day_profit_exclusion, None);
        assert_eq!(
            metrics.display_day("2026-12-15", false).as_deref(),
            Some("2026-12-14")
        );
        assert_eq!(metrics.display_day_profit(false), Some(dec("641.48652")));
    }

    #[test]
    fn non_qdii_day_profit_still_uses_estimate_while_nav_is_pending() {
        let now = timestamp("2026-12-15", "21:05").unwrap();
        let mut board = board_with_navs();
        board.holdings[0].shares = Some(dec("100"));
        let snapshot = board.snapshots.get_mut("000001").unwrap();
        snapshot.history = vec![
            nav("2026-12-11", "1.0000", "0.1"),
            nav("2026-12-14", "1.0100", "1.0"),
        ];
        snapshot.estimate = Some(Estimate {
            timestamp: crate::swift::SwiftDate::from_utc(now - chrono::Duration::minutes(5)),
            market_day: "2026-12-15".to_string(),
            base_day: Some("2026-12-14".to_string()),
            value: dec("1.0150"),
            percent: dec("0.49505"),
        });

        let metrics = FundMetrics::new(&board.holdings[0], snapshot, now);
        assert_eq!(metrics.estimated_day_profit, Some(dec("0.5000")));
        assert_eq!(metrics.published_day_profit, None);
    }

    #[test]
    fn estimate_source_priority_prevents_source_flapping() {
        let now = timestamp("2026-11-30", "10:00").unwrap();
        let mut snapshot = Snapshot {
            history: vec![nav("2026-11-27", "1.1", "10.0")],
            ..Snapshot::default()
        };
        let target = estimate(
            "2026-11-30",
            Some("2026-11-27"),
            "2.0",
            now - chrono::Duration::minutes(5),
        );
        let sina_newer = estimate(
            "2026-11-30",
            Some("2026-11-27"),
            "1.5",
            now - chrono::Duration::minutes(2),
        );
        let target_older = estimate(
            "2026-11-30",
            Some("2026-11-27"),
            "1.8",
            now - chrono::Duration::minutes(4),
        );

        assert!(snapshot.merge_estimate(&sina_newer, "新浪财经", true));
        assert!(snapshot.merge_estimate(&target, "目标 ETF", true));
        assert_eq!(snapshot.estimate_source.as_deref(), Some("目标 ETF"));
        assert!(!snapshot.merge_estimate(&sina_newer, "新浪财经", true));
        assert_eq!(snapshot.estimate.as_ref().unwrap().percent, dec("2.0"));

        // 目标 ETF 估值的采样时间略早于新浪，也应优先替换有效的新浪估值。
        let mut snapshot = Snapshot {
            history: vec![nav("2026-11-27", "1.1", "10.0")],
            ..Snapshot::default()
        };
        assert!(snapshot.merge_estimate(&sina_newer, "新浪财经", true));
        assert!(snapshot.merge_estimate(&target_older, "目标 ETF", true));
        assert_eq!(snapshot.estimate_source.as_deref(), Some("目标 ETF"));

        // 原目标 ETF 已失效时，允许新浪重新接管。
        assert!(snapshot.merge_estimate(&sina_newer, "新浪财经", false));
        assert_eq!(snapshot.estimate_source.as_deref(), Some("新浪财经"));
    }
}
