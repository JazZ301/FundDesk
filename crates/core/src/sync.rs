use crate::model::Board;
use std::collections::HashSet;

/// Board data shared between devices through account sync.
///
/// Holdings (including fund groups) and the futures files are the only data
/// that should follow the account. Appearance, column order, hidden columns,
/// detail-tab order, menu-bar options and other local preferences stay on the
/// device where they were set.
pub fn sync_payload(board: &Board) -> Board {
    Board {
        holdings: board.holdings.clone(),
        ..Board::default()
    }
}

/// Applies a sync payload without touching the local board's preferences.
///
/// Snapshots and observations are local caches: keep the ones that still match
/// a synced fund, but never copy the other device's cache over.
pub fn merge_sync_payload(current: &Board, payload: &Board) -> Board {
    let mut merged = current.clone();
    merged.holdings = payload.holdings.clone();
    let codes = payload
        .holdings
        .iter()
        .map(|holding| holding.id().to_string())
        .collect::<HashSet<_>>();
    merged.snapshots.retain(|code, _| codes.contains(code));
    if let Some(observations) = &mut merged.observations {
        observations.retain(|code, _| codes.contains(code));
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::{merge_sync_payload, sync_payload};
    use crate::model::{Board, Fund, Holding, Snapshot};
    use rust_decimal::Decimal;
    use std::collections::HashMap;
    use std::str::FromStr;

    fn holding(code: &str, name: &str) -> Holding {
        Holding {
            fund: Fund {
                code: code.to_string(),
                name: name.to_string(),
                kind: String::new(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(Decimal::from_str("100").unwrap()),
            cost_per_share: Some(Decimal::from_str("1.2").unwrap()),
            groups: None,
        }
    }

    fn local_board() -> Board {
        let mut snapshots = HashMap::new();
        snapshots.insert("007339".to_string(), Snapshot::default());
        snapshots.insert("016843".to_string(), Snapshot::default());
        Board {
            holdings: vec![holding("007339", "易方达沪深300ETF联接C")],
            snapshots,
            refresh_interval: Some(30),
            appearance_theme: Some("dark".to_string()),
            fund_column_order: Some(vec!["name".to_string(), "value".to_string()]),
            hidden_fund_column_ids: Some(vec!["estimateTime".to_string()]),
            fund_detail_tab_order: Some(vec!["history".to_string(), "estimate".to_string()]),
            menu_bar_visible: Some(false),
            menu_bar_items: Some(vec!["rate".to_string()]),
            ..Board::default()
        }
    }

    #[test]
    fn sync_payload_contains_holdings_only() {
        let board = local_board();
        let payload = sync_payload(&board);
        assert_eq!(payload.holdings, board.holdings);
        assert!(payload.snapshots.is_empty());
        assert_eq!(payload.refresh_interval, None);
        assert_eq!(payload.appearance_theme, None);
        assert_eq!(payload.fund_column_order, None);
        assert_eq!(payload.hidden_fund_column_ids, None);
        assert_eq!(payload.fund_detail_tab_order, None);
        assert_eq!(payload.menu_bar_visible, None);
        assert_eq!(payload.menu_bar_items, None);
    }

    #[test]
    fn merge_keeps_local_preferences_and_prunes_caches() {
        let current = local_board();
        let mut incoming = Board::default();
        incoming.holdings = vec![
            holding("007339", "易方达沪深300ETF联接C"),
            holding("016843", "嘉实中证全指证券公司ETF发起联接C"),
        ];
        incoming.appearance_theme = Some("light".to_string());
        incoming.fund_column_order = Some(vec!["name".to_string(), "code".to_string()]);
        incoming.hidden_fund_column_ids = Some(Vec::new());
        incoming.refresh_interval = Some(5);

        let merged = merge_sync_payload(&current, &incoming);
        assert_eq!(merged.holdings, incoming.holdings);
        assert_eq!(merged.appearance_theme.as_deref(), Some("dark"));
        assert_eq!(merged.refresh_interval, Some(30));
        assert_eq!(
            merged.fund_column_order.as_deref(),
            Some(["name".to_string(), "value".to_string()].as_slice())
        );
        assert_eq!(
            merged.hidden_fund_column_ids.as_deref(),
            Some(["estimateTime".to_string()].as_slice())
        );
        assert!(merged.snapshots.contains_key("007339"));
        assert!(merged.snapshots.contains_key("016843"));
    }

    #[test]
    fn merge_drops_cache_for_removed_funds() {
        let current = local_board();
        let mut incoming = Board::default();
        incoming.holdings = vec![holding("007339", "易方达沪深300ETF联接C")];
        let merged = merge_sync_payload(&current, &incoming);
        assert!(merged.snapshots.contains_key("007339"));
        assert!(!merged.snapshots.contains_key("016843"));
    }
}
