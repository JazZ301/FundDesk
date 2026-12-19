use funddesk_core::model::Board;
use funddesk_core::sip::SipManualBaseline;
use mysql::prelude::Queryable;
use mysql::Transaction;
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::HashSet;

use crate::sip_repo::SipRepoError;

/// 账号云快照内 `sip` 字段的当前版本。
pub(crate) const SIP_BACKUP_VERSION: u32 = 1;

const SIP_BACKUP_MAX_BASELINES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SipBackupBaseline {
    pub(crate) fund_code: String,
    #[serde(with = "decimal_string")]
    pub(crate) shares: Decimal,
    #[serde(default, with = "decimal_string_option")]
    pub(crate) cost_basis: Option<Decimal>,
    pub(crate) watermark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SipBackupSection {
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) baselines: Vec<SipBackupBaseline>,
}

mod decimal_string {
    use super::*;

    pub(super) fn serialize<S: Serializer>(
        value: &Decimal,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.normalize().to_string())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Decimal, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse_exact_decimal(&text).map_err(serde::de::Error::custom)
    }
}

mod decimal_string_option {
    use super::*;

    pub(super) fn serialize<S: Serializer>(
        value: &Option<Decimal>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => serializer.serialize_str(&value.normalize().to_string()),
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Decimal>, D::Error> {
        let text = Option::<String>::deserialize(deserializer)?;
        text.map(|text| parse_exact_decimal(&text).map_err(serde::de::Error::custom))
            .transpose()
    }
}

fn parse_exact_decimal(text: &str) -> Result<Decimal, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed != text || trimmed.starts_with('+') {
        return Err("invalid decimal string".to_string());
    }
    Decimal::from_str_exact(trimmed).map_err(|error| error.to_string())
}

fn valid_backup_fund_code(fund_code: &str) -> bool {
    !fund_code.is_empty() && fund_code.len() <= 16 && fund_code.is_ascii()
}

/// 解析快照里的 `sip` 字段；缺失、版本未知或结构非法时都返回 `None`，
/// 由调用方按“旧版无水位字段”的保守迁移规则处理，绝不复用未知语义。
pub(crate) fn parse_snapshot_section(value: Option<&Value>) -> Option<SipBackupSection> {
    let value = value?;
    let section: SipBackupSection = serde_json::from_value(value.clone()).ok()?;
    if section.version != SIP_BACKUP_VERSION || section.baselines.len() > SIP_BACKUP_MAX_BASELINES {
        return None;
    }
    let mut seen = HashSet::new();
    let mut baselines = Vec::with_capacity(section.baselines.len());
    for baseline in section.baselines {
        if !valid_backup_fund_code(&baseline.fund_code) || !seen.insert(baseline.fund_code.clone())
        {
            return None;
        }
        let normalized =
            SipManualBaseline::new(baseline.shares, baseline.cost_basis, baseline.watermark)
                .ok()?;
        baselines.push(SipBackupBaseline {
            fund_code: baseline.fund_code,
            shares: normalized.shares,
            cost_basis: normalized.cost_basis,
            watermark: normalized.watermark,
        });
    }
    Some(SipBackupSection {
        version: section.version,
        baselines,
    })
}

fn managed_fund_codes(
    transaction: &mut Transaction<'_>,
    user_id: u64,
) -> Result<Vec<String>, SipRepoError> {
    let fund_codes: Vec<String> = transaction.exec(
        "SELECT fund_code FROM sip_manual_baselines WHERE user_id = ? \
         UNION \
         SELECT fund_code FROM sip_batches WHERE user_id = ? AND sequence IS NOT NULL \
         ORDER BY fund_code",
        (user_id, user_id),
    )?;
    Ok(fund_codes)
}

fn load_account_watermark(
    transaction: &mut Transaction<'_>,
    user_id: u64,
) -> Result<u64, SipRepoError> {
    let row: Option<u64> = transaction.exec_first(
        "SELECT committed_watermark FROM sip_account_state WHERE user_id = ? FOR UPDATE",
        (user_id,),
    )?;
    Ok(row.unwrap_or(0))
}

/// 旧版快照没有水位字段时，用快照创建时刻之前已入账的最大账号批次序号
/// 作为保守水位：这些批次视为已包含在快照看板里，不会在恢复后再加一次。
fn snapshot_time_watermark(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    snapshot_version: u64,
) -> Result<u64, SipRepoError> {
    let watermark: Option<u64> = transaction.exec_first(
        "SELECT COALESCE(MAX(b.sequence), 0) FROM sip_batches b \
         JOIN app_snapshots s ON s.user_id = b.user_id AND s.version = ? \
         WHERE b.user_id = ? AND b.sequence IS NOT NULL \
           AND b.applied_at IS NOT NULL AND b.applied_at <= s.created_at",
        (snapshot_version, user_id),
    )?;
    Ok(watermark.unwrap_or(0))
}

fn legacy_baseline_from_board(
    holding: &funddesk_core::model::Holding,
    watermark: u64,
) -> Option<SipManualBaseline> {
    let shares = holding.shares?;
    let cost_basis = if shares == Decimal::ZERO {
        Some(Decimal::ZERO)
    } else {
        holding
            .cost_per_share
            .and_then(|cost_per_share| shares.checked_mul(cost_per_share))
            .filter(|value| *value > Decimal::ZERO)
    };
    SipManualBaseline::new(shares, cost_basis, watermark).ok()
}

/// 在云快照恢复事务内恢复手动底稿水位。
///
/// - 带 `sip.version = 1` 的快照：只恢复快照里列出的底稿（份额、成本基数、
///   水位），水位按当前账号水位封顶；其余底稿保持不变。
/// - 无 `sip` 字段 / 版本未知 / 结构非法的旧快照：对当前受 SIP 管理且在快照
///   看板中存在的基金，按快照看板份额/每份成本换算底稿，并使用快照创建时刻
///   的账号批次序号作为保守水位。
///
/// 只写 `sip_manual_baselines` 与 `projection_revision`，不修改计划、版本、
/// 状态时间线、批次和账号水位。
pub(crate) fn restore_snapshot_baselines(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    snapshot_version: u64,
    sip_section: Option<&Value>,
    snapshot_board: &Board,
) -> Result<bool, SipRepoError> {
    let section = parse_snapshot_section(sip_section);
    let current_watermark = load_account_watermark(transaction, user_id)?;
    let mut targets: Vec<(String, SipManualBaseline)> = Vec::new();
    match section {
        Some(section) => {
            for entry in section.baselines {
                let baseline = SipManualBaseline::new(
                    entry.shares,
                    entry.cost_basis,
                    entry.watermark.min(current_watermark),
                )?;
                targets.push((entry.fund_code, baseline));
            }
        }
        None => {
            let watermark = snapshot_time_watermark(transaction, user_id, snapshot_version)?
                .min(current_watermark);
            for fund_code in managed_fund_codes(transaction, user_id)? {
                let Some(holding) = snapshot_board
                    .holdings
                    .iter()
                    .find(|holding| holding.id() == fund_code)
                else {
                    continue;
                };
                let Some(baseline) = legacy_baseline_from_board(holding, watermark) else {
                    continue;
                };
                targets.push((fund_code, baseline));
            }
        }
    }
    if targets.is_empty() {
        return Ok(false);
    }
    transaction.exec_drop(
        "INSERT INTO sip_account_state (user_id, committed_watermark) VALUES (?, 0) \
         ON DUPLICATE KEY UPDATE committed_watermark = committed_watermark",
        (user_id,),
    )?;
    let mut changed = false;
    for (fund_code, baseline) in targets {
        let current =
            crate::sip_repo::load_manual_baseline(transaction, user_id, &fund_code, true)?;
        if current == baseline {
            continue;
        }
        crate::sip_repo::upsert_manual_baseline(transaction, user_id, &fund_code, &baseline)?;
        changed = true;
    }
    Ok(changed)
}

/// 为即将写入的账号云快照生成 `sip` 字段：记录每个受管基金当前的手动底稿
/// （含水位；没有底稿行的自动批次基金记为 0/0/0）。不包含计划、批次或队列。
pub(crate) fn snapshot_section_in_tx(
    transaction: &mut Transaction<'_>,
    user_id: u64,
) -> Result<SipBackupSection, SipRepoError> {
    let mut baselines = Vec::new();
    for fund_code in managed_fund_codes(transaction, user_id)? {
        let baseline =
            crate::sip_repo::load_manual_baseline(transaction, user_id, &fund_code, false)?;
        baselines.push(SipBackupBaseline {
            fund_code,
            shares: baseline.shares,
            cost_basis: baseline.cost_basis,
            watermark: baseline.watermark,
        });
    }
    Ok(SipBackupSection {
        version: SIP_BACKUP_VERSION,
        baselines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::str::FromStr;

    #[test]
    fn section_roundtrip_uses_decimal_strings_and_camel_case() {
        let section = SipBackupSection {
            version: SIP_BACKUP_VERSION,
            baselines: vec![SipBackupBaseline {
                fund_code: "900001".to_string(),
                shares: Decimal::from_str("150.50").unwrap(),
                cost_basis: Some(Decimal::from_str("150.25").unwrap()),
                watermark: 3,
            }],
        };
        let value = serde_json::to_value(&section).unwrap();
        assert_eq!(value["version"], json!(1));
        assert_eq!(value["baselines"][0]["fundCode"], json!("900001"));
        assert_eq!(value["baselines"][0]["shares"], json!("150.5"));
        assert_eq!(value["baselines"][0]["costBasis"], json!("150.25"));
        assert_eq!(value["baselines"][0]["watermark"], json!(3));
        assert_eq!(parse_snapshot_section(Some(&value)), Some(section));
    }

    #[test]
    fn unknown_version_malformed_or_invalid_section_is_treated_as_legacy() {
        let valid = json!({
            "version": 1,
            "baselines": [{"fundCode": "900001", "shares": "1", "costBasis": "1", "watermark": 0}]
        });
        let mut future = valid.clone();
        future["version"] = json!(2);
        assert_eq!(parse_snapshot_section(Some(&future)), None);

        let mut invalid_decimal = valid.clone();
        invalid_decimal["baselines"][0]["shares"] = json!(1);
        assert_eq!(parse_snapshot_section(Some(&invalid_decimal)), None);

        let mut negative = valid.clone();
        negative["baselines"][0]["shares"] = json!("-1");
        assert_eq!(parse_snapshot_section(Some(&negative)), None);

        let mut zero_cost = valid.clone();
        zero_cost["baselines"][0]["costBasis"] = json!("0");
        assert_eq!(parse_snapshot_section(Some(&zero_cost)), None);

        let mut duplicate = valid;
        let first = duplicate["baselines"][0].clone();
        duplicate["baselines"].as_array_mut().unwrap().push(first);
        assert_eq!(parse_snapshot_section(Some(&duplicate)), None);

        assert_eq!(parse_snapshot_section(None), None);
    }

    #[test]
    fn legacy_baseline_derives_cost_basis_from_snapshot_board() {
        use funddesk_core::model::{Fund, Holding};

        let holding = Holding {
            fund: Fund {
                code: "900001".to_string(),
                name: "A".to_string(),
                kind: String::new(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from_str("150").unwrap()),
            cost_per_share: Some(Decimal::from_str("1.2").unwrap()),
            groups: None,
        };
        let baseline = legacy_baseline_from_board(&holding, 2).unwrap();
        assert_eq!(baseline.shares, Decimal::from_str("150").unwrap());
        assert_eq!(baseline.cost_basis, Some(Decimal::from_str("180").unwrap()));
        assert_eq!(baseline.watermark, 2);
    }
}
