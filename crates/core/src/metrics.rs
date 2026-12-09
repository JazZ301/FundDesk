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

    /// 返回是否采纳了这条估值；只有真正采纳时才应更新估值来源。
    pub fn merge_estimate(&mut self, quote: &Estimate) -> bool {
        if self
            .estimate
            .as_ref()
            .is_some_and(|existing| existing.timestamp.0 > quote.timestamp.0)
        {
            return false;
        }
        self.estimate = Some(quote.clone());
        true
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
                    nav.rate
                        .map(|nav_rate| previous.value * nav_rate / Decimal::ONE_HUNDRED * shares)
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
        } else if snapshot
            .estimate
            .as_ref()
            .is_some_and(|estimate| estimate.market_day != today)
        {
            exclusion = Some(DayProfitExclusion::DifferentMarketDay);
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
            let snapshot = board
                .snapshots
                .get(holding.id())
                .cloned()
                .unwrap_or_default();
            let metrics = FundMetrics::new(holding, &snapshot, now);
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
                day_profit_days.insert(portfolio.day.clone());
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
}
