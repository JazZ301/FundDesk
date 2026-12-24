use funddesk_core::model::{Board, Fund, Holding};
use funddesk_core::sip::{SipHoldingProjection, SipManualBaseline};
use mysql::prelude::Queryable;
use mysql::{Pool, Transaction, TxOpts};
use rust_decimal::Decimal;
use std::collections::HashMap;

use crate::sip_repo::{account_projections_in_tx, SipFundProjection};

#[derive(Clone, Debug)]
pub(crate) struct SnapshotRestore {
    pub(crate) snapshot_version: u64,
    pub(crate) sip_section: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipBoardMergeConflict {
    HoldingChanged { fund_code: String },
    FundRemoved { fund_code: String },
}

impl SipBoardMergeConflict {
    pub(crate) fn code(&self) -> &'static str {
        "sip_snapshot_conflict"
    }

    pub(crate) fn fund_code(&self) -> &str {
        match self {
            Self::HoldingChanged { fund_code } | Self::FundRemoved { fund_code } => fund_code,
        }
    }

    pub(crate) fn reason(&self) -> &'static str {
        match self {
            Self::HoldingChanged { .. } => "holding_changed",
            Self::FundRemoved { .. } => "fund_removed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SyncSaveError {
    Conflict(u64),
    SipConflict(SipBoardMergeConflict),
    Invalid(String),
}

impl From<mysql::Error> for SyncSaveError {
    fn from(error: mysql::Error) -> Self {
        Self::Invalid(error.to_string())
    }
}

impl From<crate::sip_repo::SipRepoError> for SyncSaveError {
    fn from(error: crate::sip_repo::SipRepoError) -> Self {
        Self::Invalid(error.to_string())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedSync {
    pub(crate) version: u64,
    pub(crate) board: Board,
    pub(crate) board_json: String,
    pub(crate) files: HashMap<String, String>,
    pub(crate) payload_sha256: String,
    pub(crate) payload_bytes: usize,
    pub(crate) sip_revision: u64,
}

/// 与客户端 `HOLDING_DECIMAL_SCALE` 一致的持仓最多小数位。
const HOLDING_DECIMAL_SCALE: u32 = 8;

pub(crate) fn clean_board_decimal(value: Decimal) -> Decimal {
    if value.scale() > HOLDING_DECIMAL_SCALE {
        value.round_dp(HOLDING_DECIMAL_SCALE).normalize()
    } else {
        value
    }
}

/// 看板持仓的份额/成本统一按客户端一致的 8 位小数落库与下发，
/// 避免云端 28 位投影与本地清理后的 8 位值产生假冲突。
fn projection_values(projection: &SipHoldingProjection) -> (Decimal, Option<Decimal>) {
    (
        clean_board_decimal(projection.shares),
        projection.cost_per_share.map(clean_board_decimal),
    )
}

fn holding_values(holding: &Holding) -> (Option<Decimal>, Option<Decimal>) {
    (
        holding.shares.map(clean_board_decimal),
        holding.cost_per_share.map(clean_board_decimal),
    )
}

fn holding_from_projection(fund_code: &str, projection: &SipHoldingProjection) -> Holding {
    let (shares, cost_per_share) = projection_values(projection);
    Holding {
        fund: Fund {
            code: fund_code.to_string(),
            name: fund_code.to_string(),
            kind: String::new(),
            initials: String::new(),
            pinyin: String::new(),
        },
        shares: Some(shares),
        cost_per_share,
        groups: None,
    }
}

/// 把 SIP 投影覆盖到云端看板；用于只读看板与旧快照恢复。
pub(crate) fn apply_sip_projections(board: &Board, projections: &[SipFundProjection]) -> Board {
    if projections.is_empty() {
        return board.clone();
    }
    let mut merged = board.clone();
    for entry in projections {
        match merged
            .holdings
            .iter_mut()
            .find(|holding| holding.id() == entry.fund_code)
        {
            Some(holding) => {
                let (shares, cost_per_share) = projection_values(&entry.projection);
                holding.shares = Some(shares);
                holding.cost_per_share = cost_per_share;
            }
            None => {
                if !Fund::valid_code(&entry.fund_code) {
                    continue;
                }
                merged
                    .holdings
                    .push(holding_from_projection(&entry.fund_code, &entry.projection));
            }
        }
    }
    merged
}

/// 旧客户端整份工作区上传时的自动合并。
///
/// 非定投字段与其它基金沿用 incoming；已受 SIP 管理的基金只能接受
/// “与基线快照相同”的旧值，或已经是当前投影的值；其它改动视为不可自动合并。
pub(crate) fn merge_sync_board_with_sip(
    current: &Board,
    incoming: &Board,
    base: Option<&Board>,
    projections: &[SipFundProjection],
) -> Result<Board, SipBoardMergeConflict> {
    merge_with_adopt(current, incoming, base, projections, false).map(|(board, _)| board)
}

/// 与 [`merge_sync_board_with_sip`] 相同，但 `adopt` 为 true 时把"本机改了受管基金持仓"
/// 的冲突收集起来交给调用方处理（转成手动底稿），而不是直接报错。
///
/// `FundRemoved`（本机删除了受管基金）仍然报错：删除无法用底稿表达，
/// 需要用户先停止该基金的定投计划。
fn merge_with_adopt(
    current: &Board,
    incoming: &Board,
    base: Option<&Board>,
    projections: &[SipFundProjection],
    adopt: bool,
) -> Result<(Board, Vec<SipBoardMergeConflict>), SipBoardMergeConflict> {
    let mut conflicts = Vec::new();
    let mut merged = funddesk_core::sync::merge_sync_payload(current, incoming);
    for entry in projections {
        let code = entry.fund_code.as_str();
        let incoming_holding = incoming
            .holdings
            .iter()
            .find(|holding| holding.id() == code);
        let base_holding =
            base.and_then(|board| board.holdings.iter().find(|holding| holding.id() == code));
        let current_holding = current.holdings.iter().find(|holding| holding.id() == code);
        let (projected_shares, projected_cost) = projection_values(&entry.projection);
        match incoming_holding {
            Some(holding) => {
                let incoming_fields = holding_values(holding);
                let matches_projection =
                    incoming_fields == (Some(projected_shares), projected_cost);
                let unchanged_from_base = match base {
                    Some(base_board) => {
                        let base_fields = base_board
                            .holdings
                            .iter()
                            .find(|item| item.id() == code)
                            .map(holding_values)
                            .unwrap_or((None, None));
                        base_fields == incoming_fields
                    }
                    None => {
                        current_holding.is_some_and(|item| holding_values(item) == incoming_fields)
                    }
                };
                if !matches_projection && !unchanged_from_base {
                    let conflict = SipBoardMergeConflict::HoldingChanged {
                        fund_code: code.to_string(),
                    };
                    if !adopt {
                        return Err(conflict);
                    }
                    conflicts.push(conflict);
                }
                let target = merged
                    .holdings
                    .iter_mut()
                    .find(|item| item.id() == code)
                    .expect("merged holdings already contain incoming holding");
                target.shares = Some(projected_shares);
                target.cost_per_share = projected_cost;
            }
            None => {
                let base_had_fund =
                    base.is_some_and(|board| board.holdings.iter().any(|item| item.id() == code));
                if base.is_some() {
                    if base_had_fund {
                        return Err(SipBoardMergeConflict::FundRemoved {
                            fund_code: code.to_string(),
                        });
                    }
                } else if current_holding.is_some() {
                    return Err(SipBoardMergeConflict::FundRemoved {
                        fund_code: code.to_string(),
                    });
                }
                let template = current_holding.or(base_holding);
                if template.is_none() && !Fund::valid_code(code) {
                    continue;
                }
                let mut holding = template
                    .cloned()
                    .unwrap_or_else(|| holding_from_projection(code, &entry.projection));
                holding.shares = Some(projected_shares);
                holding.cost_per_share = projected_cost;
                merged.holdings.push(holding);
            }
        }
    }
    Ok((merged, conflicts))
}

/// 用户明确选择"以本机为准"时，把本机持仓转成该基金的手动底稿。
///
/// 底稿水位取账号当前水位，因此所有已入账期次都会被并入底稿；
/// 之后的投影 = 底稿 + 水位之后的新期次，本机值不会被覆盖。
pub(crate) fn adopt_local_holding_as_baseline(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
    holding: &Holding,
) -> Result<(), SyncSaveError> {
    let shares = holding
        .shares
        .map(clean_board_decimal)
        .unwrap_or(Decimal::ZERO);
    let cost_basis = if shares > Decimal::ZERO {
        holding
            .cost_per_share
            .map(clean_board_decimal)
            .and_then(|cost_per_share| shares.checked_mul(cost_per_share))
            .filter(|cost_basis| *cost_basis > Decimal::ZERO)
            .map(clean_board_decimal)
    } else {
        Some(Decimal::ZERO)
    };
    transaction.exec_drop(
        "INSERT INTO sip_account_state (user_id, committed_watermark) \
         VALUES (?, 0) \
         ON DUPLICATE KEY UPDATE committed_watermark = committed_watermark",
        (user_id,),
    )?;
    let watermark: u64 = transaction
        .exec_first(
            "SELECT committed_watermark FROM sip_account_state \
             WHERE user_id = ? FOR UPDATE",
            (user_id,),
        )?
        .ok_or_else(|| SyncSaveError::Invalid("missing account watermark".to_string()))?;
    let baseline = SipManualBaseline::new(shares, cost_basis, watermark)
        .map_err(|error| SyncSaveError::Invalid(error.to_string()))?;
    crate::sip_repo::upsert_manual_baseline(transaction, user_id, fund_code, &baseline)?;
    Ok(())
}

/// 恢复云端旧快照：不改计划/批次，只把当前 SIP 投影叠加到旧快照的工作区内容上。
pub(crate) fn restore_snapshot_board_with_sip(
    current: &Board,
    snapshot: &Board,
    projections: &[SipFundProjection],
) -> Board {
    let mut merged = funddesk_core::sync::merge_sync_payload(current, snapshot);
    for entry in projections {
        match merged
            .holdings
            .iter_mut()
            .find(|holding| holding.id() == entry.fund_code)
        {
            Some(holding) => {
                let (shares, cost_per_share) = projection_values(&entry.projection);
                holding.shares = Some(shares);
                holding.cost_per_share = cost_per_share;
            }
            None => {
                if !Fund::valid_code(&entry.fund_code)
                    && !current
                        .holdings
                        .iter()
                        .any(|holding| holding.id() == entry.fund_code)
                {
                    continue;
                }
                let mut holding = current
                    .holdings
                    .iter()
                    .find(|holding| holding.id() == entry.fund_code)
                    .cloned()
                    .unwrap_or_else(|| {
                        holding_from_projection(&entry.fund_code, &entry.projection)
                    });
                let (shares, cost_per_share) = projection_values(&entry.projection);
                holding.shares = Some(shares);
                holding.cost_per_share = cost_per_share;
                merged.holdings.push(holding);
            }
        }
    }
    merged
}

fn load_base_board(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    base_version: Option<u64>,
) -> Result<Option<Board>, SyncSaveError> {
    let Some(version) = base_version.filter(|version| *version > 0) else {
        return Ok(None);
    };
    let payload: Option<Vec<u8>> = transaction.exec_first(
        "SELECT payload FROM app_snapshots WHERE user_id = ? AND version = ? LIMIT 1",
        (user_id, version),
    )?;
    let Some(payload) = payload else {
        return Ok(None);
    };
    let decoded = crate::gunzip(&payload).map_err(SyncSaveError::Invalid)?;
    let envelope: crate::SyncEnvelope = serde_json::from_slice(&decoded)
        .map_err(|error| SyncSaveError::Invalid(format!("invalid base snapshot: {error}")))?;
    if envelope.format != "funddesk-sync-v1" {
        return Ok(None);
    }
    Ok(Some(envelope.board))
}

pub(crate) fn prepare_restore_merge(
    pool: &Pool,
    user_id: u64,
    base_version: Option<u64>,
    current_board: &Board,
    incoming_board: &Board,
) -> Result<Board, SyncSaveError> {
    let mut transaction = pool.start_transaction(TxOpts::default())?;
    // 与 worker 入账、总持仓命令、快照恢复保持同一账号首锁。
    let locked: Option<u8> = transaction.exec_first(
        "SELECT 1 FROM app_users WHERE id = ? FOR UPDATE",
        (user_id,),
    )?;
    if locked.is_none() {
        return Err(SyncSaveError::Invalid("account missing".to_string()));
    }
    let base_board = load_base_board(&mut transaction, user_id, base_version)?;
    let projections = account_projections_in_tx(&mut transaction, user_id)?;
    let merged = merge_sync_board_with_sip(
        current_board,
        incoming_board,
        base_board.as_ref(),
        &projections,
    )
    .map_err(SyncSaveError::SipConflict)?;
    let _ = transaction.rollback();
    Ok(merged)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn save_sync_merged(
    pool: &Pool,
    user_id: u64,
    board_key: &str,
    current_board: &Board,
    incoming_board: &Board,
    files: &HashMap<String, String>,
    base_version: Option<u64>,
    force: bool,
    adopt_sip_baseline: bool,
    restore: Option<&SnapshotRestore>,
    keep_versions: u64,
) -> Result<SavedSync, SyncSaveError> {
    let mut transaction = pool.start_transaction(TxOpts::default())?;
    let current_row: Option<(u64, String)> = transaction.exec_first(
        "SELECT board_version, last_sync_hash FROM app_users WHERE id = ? FOR UPDATE",
        (user_id,),
    )?;
    let Some((current_version, last_sync_hash)) = current_row else {
        return Err(SyncSaveError::Invalid("account missing".to_string()));
    };
    if !force {
        if let Some(base) = base_version {
            if base != current_version {
                return Err(SyncSaveError::Conflict(current_version));
            }
        }
    }
    let mut baseline_changed = false;
    let merged_board = if let Some(restore) = restore {
        let snapshot_exists: Option<u8> = transaction.exec_first(
            "SELECT 1 FROM app_snapshots WHERE user_id = ? AND version = ? LIMIT 1",
            (user_id, restore.snapshot_version),
        )?;
        if snapshot_exists.is_none() {
            return Err(SyncSaveError::Conflict(current_version));
        }
        baseline_changed = crate::sip_backup::restore_snapshot_baselines(
            &mut transaction,
            user_id,
            restore.snapshot_version,
            restore.sip_section.as_ref(),
            incoming_board,
        )?;
        let projections = account_projections_in_tx(&mut transaction, user_id)?;
        restore_snapshot_board_with_sip(current_board, incoming_board, &projections)
    } else {
        let base_board = load_base_board(&mut transaction, user_id, base_version)?;
        let projections = account_projections_in_tx(&mut transaction, user_id)?;
        if adopt_sip_baseline {
            let (_, conflicts) = merge_with_adopt(
                current_board,
                incoming_board,
                base_board.as_ref(),
                &projections,
                true,
            )
            .map_err(SyncSaveError::SipConflict)?;
            let mut adopted: Vec<String> = Vec::new();
            for conflict in &conflicts {
                let fund_code = conflict.fund_code();
                let holding = incoming_board
                    .holdings
                    .iter()
                    .find(|holding| holding.id() == fund_code)
                    .ok_or_else(|| {
                        SyncSaveError::Invalid(format!("missing incoming holding {fund_code}"))
                    })?;
                adopt_local_holding_as_baseline(&mut transaction, user_id, fund_code, holding)?;
                adopted.push(fund_code.to_string());
                baseline_changed = true;
            }
            if adopted.is_empty() {
                // 没有需要转底稿的基金：与普通合并完全等价。
                merge_sync_board_with_sip(
                    current_board,
                    incoming_board,
                    base_board.as_ref(),
                    &projections,
                )
                .map_err(SyncSaveError::SipConflict)?
            } else {
                // 底稿写入后重算投影再合并一次。已采纳的基金即使仍被判为冲突
                // （例如本机成本为 0 无法表达成底稿、或除不尽的每份成本舍入差异），
                // 也以"底稿 + 新投影"为准落库，避免用户反复点"以本机为准"却一直冲突。
                let projections = account_projections_in_tx(&mut transaction, user_id)?;
                let (merged, remaining) = merge_with_adopt(
                    current_board,
                    incoming_board,
                    base_board.as_ref(),
                    &projections,
                    true,
                )
                .map_err(SyncSaveError::SipConflict)?;
                if let Some(conflict) = remaining
                    .iter()
                    .find(|conflict| !adopted.iter().any(|code| code == conflict.fund_code()))
                {
                    return Err(SyncSaveError::SipConflict(conflict.clone()));
                }
                merged
            }
        } else {
            merge_sync_board_with_sip(
                current_board,
                incoming_board,
                base_board.as_ref(),
                &projections,
            )
            .map_err(SyncSaveError::SipConflict)?
        }
    };
    let sip_section = crate::sip_backup::snapshot_section_in_tx(&mut transaction, user_id)?;
    let sip_section_value = serde_json::to_value(&sip_section)
        .map_err(|error| SyncSaveError::Invalid(error.to_string()))?;
    let board_json = serde_json::to_string(&merged_board)
        .map_err(|error| SyncSaveError::Invalid(error.to_string()))?;
    let envelope = crate::SyncEnvelope {
        format: "funddesk-sync-v1".to_string(),
        board: funddesk_core::sync::sync_payload(&merged_board),
        files: files.clone(),
        sip: Some(sip_section_value),
    };
    let text = serde_json::to_string(&envelope)
        .map_err(|error| SyncSaveError::Invalid(error.to_string()))?;
    if text.len() > crate::SYNC_MAX_BYTES {
        return Err(SyncSaveError::Invalid(
            "看板同步数据超过 8 MB，请先导出完整备份并精简持仓。".to_string(),
        ));
    }
    let payload_sha256 = crate::sha256_hex(text.as_bytes());
    let payload_bytes = text.len();
    let sip_revision: u64 = transaction
        .exec_first(
            "SELECT projection_revision FROM sip_account_state WHERE user_id = ?",
            (user_id,),
        )?
        .unwrap_or(0);
    if !baseline_changed && current_version > 0 && last_sync_hash == payload_sha256 {
        let _ = transaction.rollback();
        return Ok(SavedSync {
            version: current_version,
            board: merged_board,
            board_json,
            files: files.clone(),
            payload_sha256,
            payload_bytes,
            sip_revision,
        });
    }
    let compressed = crate::gzip(text.as_bytes()).map_err(SyncSaveError::Invalid)?;
    let version = current_version.saturating_add(1);
    transaction.exec_drop(
        "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?) \
         ON DUPLICATE KEY UPDATE board_json = VALUES(board_json), \
         board_bytes = VALUES(board_bytes), updated_at = NOW(3), last_seen_at = NOW(3)",
        (board_key, board_json.as_str(), board_json.len() as u64),
    )?;
    transaction.exec_drop(
        "DELETE FROM web_user_files WHERE BINARY token_hash = BINARY ?",
        (board_key,),
    )?;
    let mut file_items: Vec<(&String, &String)> = files.iter().collect();
    file_items.sort_by(|left, right| left.0.cmp(right.0));
    for (name, content) in file_items {
        transaction.exec_drop(
            "INSERT INTO web_user_files (token_hash, name, content) VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE content = VALUES(content), \
             updated_at = CURRENT_TIMESTAMP(3)",
            (board_key, name.as_str(), content.as_str()),
        )?;
    }
    transaction.exec_drop(
        "INSERT INTO app_snapshots (user_id, version, payload, payload_bytes, \
         payload_sha256, source, created_at) VALUES (?, ?, ?, ?, ?, 'web', NOW(3)) \
         ON DUPLICATE KEY UPDATE payload = VALUES(payload), \
         payload_bytes = VALUES(payload_bytes), payload_sha256 = VALUES(payload_sha256), \
         created_at = VALUES(created_at)",
        (
            user_id,
            version,
            compressed,
            payload_bytes as u64,
            payload_sha256.as_str(),
        ),
    )?;
    let cutoff = version.saturating_sub(keep_versions.saturating_sub(1));
    transaction.exec_drop(
        "DELETE FROM app_snapshots WHERE user_id = ? AND version < ?",
        (user_id, cutoff.max(1)),
    )?;
    transaction.exec_drop(
        "UPDATE app_users SET board_version = ?, last_sync_at = NOW(3), \
         last_sync_hash = ?, updated_at = NOW(3) WHERE id = ?",
        (version, payload_sha256.as_str(), user_id),
    )?;
    transaction.commit()?;
    Ok(SavedSync {
        version,
        board: merged_board,
        board_json,
        files: files.clone(),
        payload_sha256,
        payload_bytes,
        sip_revision,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        apply_sip_projections, merge_sync_board_with_sip, merge_with_adopt,
        restore_snapshot_board_with_sip, SipBoardMergeConflict,
    };
    use crate::sip_repo::SipFundProjection;
    use funddesk_core::model::{Board, Fund, FundGroup, Holding};
    use funddesk_core::sip::SipHoldingProjection;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn dec(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    fn holding(code: &str, shares: Option<&str>, cost_per_share: Option<&str>) -> Holding {
        Holding {
            fund: Fund {
                code: code.to_string(),
                name: format!("基金{code}"),
                kind: String::new(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: shares.map(dec),
            cost_per_share: cost_per_share.map(dec),
            groups: None,
        }
    }

    fn board(holdings: Vec<Holding>) -> Board {
        Board {
            holdings,
            ..Board::default()
        }
    }

    fn projection(fund_code: &str, shares: &str, cost_basis: Option<&str>) -> SipFundProjection {
        let shares = dec(shares);
        let cost_basis = cost_basis.map(dec);
        let cost_per_share = cost_basis.and_then(|value| {
            if shares.is_zero() {
                None
            } else {
                value.checked_div(shares)
            }
        });
        SipFundProjection {
            fund_code: fund_code.to_string(),
            projection: SipHoldingProjection {
                shares,
                cost_basis,
                cost_per_share,
            },
        }
    }

    #[test]
    fn stale_draft_keeps_auto_projection_and_other_fund_changes() {
        let current = board(vec![
            holding("900001", Some("100"), Some("1")),
            holding("900002", Some("10"), Some("2")),
        ]);
        let incoming = board(vec![
            holding("900001", Some("100"), Some("1")),
            holding("900002", Some("20"), Some("2")),
        ]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let merged =
            merge_sync_board_with_sip(&current, &incoming, Some(&current), &projections).unwrap();
        assert_eq!(merged.holdings[0].shares, Some(dec("150")));
        assert_eq!(merged.holdings[0].cost_per_share, Some(dec("1")));
        assert_eq!(merged.holdings[1].shares, Some(dec("20")));
    }

    #[test]
    fn changed_sip_fund_holding_is_rejected_explicitly() {
        let current = board(vec![holding("900001", Some("100"), Some("1"))]);
        let incoming = board(vec![holding("900001", Some("101"), Some("1"))]);
        let projections = vec![projection("900001", "150", Some("150"))];
        assert_eq!(
            merge_sync_board_with_sip(&current, &incoming, Some(&current), &projections),
            Err(SipBoardMergeConflict::HoldingChanged {
                fund_code: "900001".to_string()
            })
        );
        assert_eq!(
            merge_sync_board_with_sip(&current, &incoming, Some(&current), &projections)
                .unwrap_err()
                .reason(),
            "holding_changed"
        );
    }

    #[test]
    fn adopt_mode_collects_holding_changes_instead_of_failing() {
        let current = board(vec![holding("900001", Some("100"), Some("1"))]);
        let incoming = board(vec![holding("900001", Some("120"), Some("1.5"))]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let (merged, conflicts) =
            merge_with_adopt(&current, &incoming, Some(&current), &projections, true).unwrap();
        assert_eq!(
            conflicts,
            vec![SipBoardMergeConflict::HoldingChanged {
                fund_code: "900001".to_string()
            }]
        );
        assert_eq!(conflicts[0].reason(), "holding_changed");
        // 合并结果仍以投影为准；调用方把本机值转成底稿后会重算投影再合并一次。
        assert_eq!(merged.holdings[0].shares, Some(dec("150")));
        assert_eq!(merged.holdings[0].cost_per_share, Some(dec("1")));
    }

    #[test]
    fn adopt_mode_keeps_fund_removed_as_hard_error() {
        let current = board(vec![holding("900001", Some("150"), Some("1"))]);
        let removed = board(vec![]);
        let projections = vec![projection("900001", "150", Some("150"))];
        assert_eq!(
            merge_with_adopt(&current, &removed, Some(&current), &projections, true),
            Err(SipBoardMergeConflict::FundRemoved {
                fund_code: "900001".to_string()
            })
        );
    }

    #[test]
    fn adopt_mode_reports_no_conflict_when_incoming_matches_projection() {
        let current = board(vec![holding("900001", Some("100"), Some("1"))]);
        let incoming = board(vec![holding("900001", Some("150"), Some("1"))]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let (merged, conflicts) =
            merge_with_adopt(&current, &incoming, Some(&current), &projections, true).unwrap();
        assert!(conflicts.is_empty());
        assert_eq!(merged.holdings[0].shares, Some(dec("150")));
    }

    #[test]
    fn current_projection_value_is_accepted_as_already_merged() {
        let current = board(vec![holding("900001", Some("150"), Some("1"))]);
        let incoming = board(vec![holding("900001", Some("150"), Some("1"))]);
        let old_base = board(vec![holding("900001", Some("100"), Some("1"))]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let merged =
            merge_sync_board_with_sip(&current, &incoming, Some(&old_base), &projections).unwrap();
        assert_eq!(merged.holdings[0].shares, Some(dec("150")));
    }

    #[test]
    fn removing_sip_fund_is_rejected_but_missing_in_old_snapshot_is_readded() {
        let current = board(vec![holding("900001", Some("150"), Some("1"))]);
        let removed = board(vec![]);
        let projections = vec![projection("900001", "150", Some("150"))];
        assert_eq!(
            merge_sync_board_with_sip(&current, &removed, Some(&current), &projections),
            Err(SipBoardMergeConflict::FundRemoved {
                fund_code: "900001".to_string()
            })
        );
        let old_base = board(vec![]);
        let merged =
            merge_sync_board_with_sip(&current, &removed, Some(&old_base), &projections).unwrap();
        assert_eq!(merged.holdings.len(), 1);
        assert_eq!(merged.holdings[0].shares, Some(dec("150")));
    }

    #[test]
    fn groups_and_other_fields_are_preserved_while_sip_shares_are_overlaid() {
        let current = board(vec![holding("900001", Some("100"), Some("1"))]);
        let mut incoming_holding = holding("900001", Some("100"), Some("1"));
        incoming_holding.groups = Some(vec![FundGroup::Macd]);
        let incoming = board(vec![incoming_holding]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let merged =
            merge_sync_board_with_sip(&current, &incoming, Some(&current), &projections).unwrap();
        assert_eq!(merged.holdings[0].groups, Some(vec![FundGroup::Macd]));
        assert_eq!(merged.holdings[0].shares, Some(dec("150")));
        assert_eq!(merged.holdings[0].fund.name, "基金900001");
    }

    #[test]
    fn snapshot_restore_keeps_current_sip_projection() {
        let current = board(vec![
            holding("900001", Some("150"), Some("1")),
            holding("900002", Some("5"), Some("3")),
        ]);
        let snapshot = board(vec![holding("900001", Some("100"), Some("1"))]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let restored = restore_snapshot_board_with_sip(&current, &snapshot, &projections);
        assert_eq!(restored.holdings.len(), 1);
        assert_eq!(restored.holdings[0].shares, Some(dec("150")));
        assert_eq!(restored.holdings[0].id(), "900001");
    }

    #[test]
    fn read_overlay_adds_missing_sip_fund() {
        let current = board(vec![holding("900002", Some("5"), Some("3"))]);
        let projections = vec![projection("900001", "150", Some("150"))];
        let merged = apply_sip_projections(&current, &projections);
        assert_eq!(merged.holdings.len(), 2);
        assert_eq!(
            merged
                .holdings
                .iter()
                .find(|holding| holding.id() == "900001")
                .map(|holding| holding.shares),
            Some(Some(dec("150")))
        );
    }

    #[test]
    fn sip_projection_is_rounded_to_eight_decimals_and_roundtrips_without_conflict() {
        let projections = vec![projection(
            "005693",
            "49770.7989264839700000000000",
            Some("49791.80"),
        )];
        let old_base = board(vec![holding(
            "005693",
            Some("49557.22"),
            Some("1.0006977792539613"),
        )]);
        let overlaid = apply_sip_projections(&old_base, &projections);
        assert_eq!(overlaid.holdings[0].shares, Some(dec("49770.79892648")));
        assert_eq!(overlaid.holdings[0].cost_per_share, Some(dec("1.00042196")));
        let incoming = board(vec![holding(
            "005693",
            Some("49770.79892648"),
            Some("1.00042196"),
        )]);
        let merged =
            merge_sync_board_with_sip(&old_base, &incoming, Some(&old_base), &projections).unwrap();
        assert_eq!(merged.holdings[0].shares, Some(dec("49770.79892648")));
        assert_eq!(merged.holdings[0].cost_per_share, Some(dec("1.00042196")));
    }
}
