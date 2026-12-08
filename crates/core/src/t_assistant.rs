//! 做T相关的持久化数据结构。
//!
//! 2026-12-08 起「成本管理 / 做T」功能已从产品中移除，本模块只保留 `Board` 仍在
//! 读写的三个结构（`TPlan` / `TCashEntry` / `TTrade`），以便历史 `board.json`
//! 能继续反序列化与回写。全部视图、评分、建议、网格、摊薄与漂移逻辑已删除。

use crate::swift::decimal;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use super::*;

    /// 历史 board.json 必须仍能反序列化并回写，不能因功能下线而丢数据。
    #[test]
    fn legacy_plan_and_trade_round_trip() {
        let plan: TPlan = serde_json::from_str(
            r#"{"fundCode":"004857","baseShares":98758.3,"baseCost":1.0716,"cashInitial":20000,"rangeSource":"manual","gridCount":4}"#,
        )
        .expect("plan");
        assert_eq!(plan.fund_code, "004857");
        assert_eq!(plan.grid_count, 4);
        assert_eq!(plan.range_source, "manual");
        // 缺省字段必须被补齐
        assert_eq!(plan.min_spread, 0.015);

        let trade: TTrade = serde_json::from_str(
            r#"{"id":"t1","fundCode":"004857","direction":"sell","shares":9800,"amount":8033.06,"nav":0.8197,"pairId":"T-01","legRole":"open"}"#,
        )
        .expect("trade");
        assert_eq!(trade.pair_id, "T-01");
        assert_eq!(trade.status, "confirmed");

        let back = serde_json::to_string(&trade).expect("serialize");
        assert!(back.contains("\"pairId\":\"T-01\""));
    }

    /// 未知字段不应导致反序列化失败。
    #[test]
    fn unknown_fields_are_tolerated() {
        let trade: TTrade =
            serde_json::from_str(r#"{"id":"x","fundCode":"004857","legacyField":123}"#)
                .expect("tolerate unknown field");
        assert_eq!(trade.id, "x");
    }
}
