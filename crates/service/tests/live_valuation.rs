use funddesk_core::cache::ResearchCache;
use funddesk_core::model::{Board, Fund, Holding};
use funddesk_core::sources::Sources;
use funddesk_core::MarketClient;
use funddesk_service::{refresh_board, AppState};
use rust_decimal::Decimal;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

/// 真实上游验证；用 `FUND_DESK_SOURCES_FILE` 指向数据源配置后运行：
/// `FUND_DESK_SOURCES_FILE=... cargo test -p funddesk-service --test live_valuation -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn live_006327_estimate_uses_the_current_nav_base() {
    let path = std::env::var("FUND_DESK_SOURCES_FILE")
        .expect("请用 FUND_DESK_SOURCES_FILE 指向数据源配置");
    let sources = Sources::load(Path::new(&path)).expect("读取数据源配置");
    let market = MarketClient::with_sources(sources).expect("创建行情客户端");
    let directory = std::env::temp_dir().join(format!(
        "funddesk-live-valuation-{}-{}",
        std::process::id(),
        funddesk_core::cache::now_seconds().to_bits()
    ));
    let mut state = AppState::open_with(
        directory.clone(),
        market,
        ResearchCache::new(&directory),
        Arc::new(Mutex::new(None)),
    );
    state.save_on_refresh = false;
    let mut board = Board::default();
    board.holdings.push(Holding {
        fund: Fund {
            code: "006327".to_string(),
            name: "易方达中证海外互联网50ETF联接(QDII)A".to_string(),
            kind: "指数型-海外股票".to_string(),
            initials: String::new(),
            pinyin: String::new(),
        },
        shares: Some(Decimal::from_str("142552.56").unwrap()),
        cost_per_share: None,
        groups: None,
    });
    *state.board.lock().unwrap() = board;

    let view = refresh_board(&state, true).await;
    let row = &view.rows[0];
    println!(
        "006327 nav={:?} navDay={:?} estimate={:?} rate={:?} baseDay={:?} source={:?} fresh={}",
        row.nav,
        row.nav_day,
        row.estimate_value,
        row.estimate_rate,
        row.estimate_base_day,
        row.estimate_source,
        row.estimate_fresh
    );
    assert!(row.nav.is_some(), "应取得最新正式净值");
    assert!(row.nav_day.is_some(), "应带有正式净值日期");
    if row.estimate_value.is_some() {
        assert_eq!(
            row.estimate_base_day, row.nav_day,
            "估算必须使用当前最新净值作为基准"
        );
        assert!(row.estimate_fresh, "可用估算必须是有效估算");
    }
    if let (Some(value), Some(nav)) = (row.value, row.nav) {
        let expected = 142552.56 * nav;
        assert!(
            (value - expected).abs() < 0.02,
            "持有金额应使用正式净值计算：{value} vs {expected}"
        );
    }

    let _ = std::fs::remove_dir_all(directory);
}
