use funddesk_core::clock::timestamp;
use funddesk_core::market::{
    decode_breadth, decode_catalog, decode_custom_futures_quotes, decode_etf_intraday,
    decode_etf_quotes, decode_flows, decode_futures_daily, decode_futures_five_minutes,
    decode_futures_intraday, decode_futures_quotes, decode_futures_suggest, decode_history,
    decode_index_daily, decode_indices, decode_search, decode_sectors, decode_sina,
    decode_sina_breadth_on, decode_stock_quotes, decode_tencent_daily, etf_quote_symbol,
    index_session, CandlePeriod, FuturesCandle, FuturesInstrument, MarketIndex, SectorCategory,
    SectorPeriod,
};
use funddesk_core::model::Fund;
use funddesk_core::swift::SwiftDate;
use rust_decimal::Decimal;
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::str::FromStr;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/http")
        .join(name)
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&read(name)).unwrap()
}

fn dec(text: &str) -> Decimal {
    Decimal::from_str(text).unwrap()
}

#[test]
fn decodes_fund_catalog_and_search() {
    let funds = decode_catalog(&read("catalog.js")).unwrap();
    assert!(funds.len() >= 23);
    let fund = funds.iter().find(|fund| fund.code == "007339").unwrap();
    assert_eq!(fund.name, "易方达沪深300ETF联接C");
    assert!(fund.kind.contains("指数"));
    assert!(!fund.pinyin.is_empty());

    let results = decode_search(&json("search.json")).unwrap();
    assert_eq!(results[0].code, "007339");
    assert_eq!(results[0].name, "易方达沪深300ETF联接C");
    assert!(!results[0].kind.is_empty());
}

#[test]
fn decodes_eastmoney_history() {
    let navs = decode_history(&json("history.json"), false).unwrap();
    assert_eq!(navs.len(), 20);
    let latest = &navs[0];
    assert_eq!(latest.day, "2026-11-25");
    assert_eq!(latest.value, dec("1.5947"));
    assert_eq!(latest.rate, Some(dec("-1.58")));
    assert_eq!(latest.cumulative_value, Some(dec("1.5947")));
    assert!(latest.annualized_rate.is_none());
    assert_eq!(latest.source, "天天基金");
}

#[test]
fn decodes_index_daily_klines() {
    let value: Value = serde_json::from_str(
        r#"{"data":{"klines":[
            "2026-11-21,4500.00,4520.50,4530.00,4480.00,1000,2000,1.00,0.50,0.10,0.20",
            "2026-11-20,4480.00,4498.20,4505.00,4470.00,900,1800,0.90,0.40,0.08,0.18"
        ]}}"#,
    )
    .unwrap();
    let rows = decode_index_daily(&value).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].day, "2026-11-20");
    assert_eq!(rows[0].value, dec("4498.20"));
    assert_eq!(rows[1].value, dec("4520.50"));
    assert_eq!(rows[1].source, "东方财富指数");
}

#[test]
fn decodes_tencent_index_daily() {
    let value: Value = serde_json::from_str(
        r#"{"data":{"sh000300":{"day":[
            ["2026-11-20","4480.00","4498.20","4505.00","4470.00","900"],
            ["2026-11-21","4500.00","4520.50","4530.00","4480.00","1000"]
        ]}}}"#,
    )
    .unwrap();
    let rows = decode_tencent_daily(&value, "sh000300").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].value, dec("4498.20"));
    assert_eq!(rows[1].value, dec("4520.50"));
    assert_eq!(rows[1].source, "腾讯指数");
}

#[test]
fn decodes_sina_nav_and_intraday_estimates() {
    let fund = Fund {
        code: "007339".to_string(),
        name: "易方达沪深300ETF联接C".to_string(),
        kind: "指数型".to_string(),
        initials: String::new(),
        pinyin: String::new(),
    };
    let snapshot = decode_sina(&json("sina.json"), &fund).unwrap();
    let nav = snapshot.nav.unwrap();
    assert_eq!(nav.day, "2026-11-25");
    assert_eq!(nav.value, dec("1.5947"));
    let rate = nav.rate.unwrap();
    assert!((rate.to_string().parse::<f64>().unwrap() + 1.5799543294452).abs() < 1e-9);

    assert_eq!(snapshot.series.len(), 12);
    let estimate = snapshot.estimate.unwrap();
    assert_eq!(estimate.market_day, "2026-11-26");
    assert_eq!(estimate.base_day.as_deref(), Some("2026-11-25"));
    // 两条序列都可用且分歧在阈值内，取均值：(1.5956 + 1.5910) / 2 与 (+0.0595% - 0.2347%) / 2。
    assert_eq!(estimate.value, dec("1.5933"));
    assert_eq!(estimate.percent, dec("-0.0876"));
    let instant = estimate.timestamp.to_utc().unwrap();
    assert_eq!(instant, timestamp("2026-11-26", "16:04:00").unwrap());
}

#[test]
fn filters_single_minute_estimate_spikes() {
    let fund = Fund {
        code: "007339".to_string(),
        name: "易方达沪深300ETF联接C".to_string(),
        kind: "指数型".to_string(),
        initials: String::new(),
        pinyin: String::new(),
    };
    let payload: Value = serde_json::from_str(
        r#"{"result":{"status":{"code":0},"data":{
            "worth":"1.6326","worth_date":"20261207","worth_rate":-0.0028096,
            "networth":[
                {"symbol":"007339","min_time":"09:30:00","pre_date":"2026-12-08","pre_nav":"1.6327","nav_pct":"0.0084","pre_nav2":"1.6326","nav2_pct":"-0.0005"},
                {"symbol":"007339","min_time":"09:31:00","pre_date":"2026-12-08","pre_nav":"1.6290","nav_pct":"-0.2216","pre_nav2":"1.6322","nav2_pct":"-0.0264"},
                {"symbol":"007339","min_time":"09:36:00","pre_date":"2026-12-08","pre_nav":"1.6244","nav_pct":"-0.5000","pre_nav2":"1.5910","nav2_pct":"-2.5465"},
                {"symbol":"007339","min_time":"09:39:00","pre_date":"2026-12-08","pre_nav":"1.6268","nav_pct":"-0.3560","pre_nav2":"1.6268","nav2_pct":"-0.3563"},
                {"symbol":"007339","min_time":"09:47:00","pre_date":"2026-12-08","pre_nav":"1.6263","nav_pct":"-0.3900","pre_nav2":"1.5970","nav2_pct":"-2.1836"}
            ]}}}"#,
    )
    .unwrap();
    let snapshot = decode_sina(&payload, &fund).unwrap();
    assert_eq!(snapshot.series.len(), 5);
    // 第三行（09:36）的 nav_pct 是坏点，中位数取 09:31 的 -0.50% 与 1.6244。
    assert_eq!(snapshot.series[2].percent, dec("-0.5000"));
    assert_eq!(snapshot.series[2].value, dec("1.6244"));
    // 末点正常，保持原值；整段不再出现 ±2% 级别的跳变。
    let estimate = snapshot.estimate.unwrap();
    assert_eq!(estimate.percent, dec("-0.3900"));
    assert_eq!(estimate.value, dec("1.6263"));
    let widest = snapshot
        .series
        .iter()
        .map(|row| row.percent.abs())
        .max()
        .unwrap();
    assert_eq!(widest, dec("0.5000"));
}

#[test]
fn skips_placeholder_estimate_records() {
    // 008282 在 2026-12-08 的真实形态：算不出估值的分钟里，pre_nav2 恰好等于基准净值、nav2_pct 恒为 0。
    let fund = Fund {
        code: "008282".to_string(),
        name: "国泰CES半导体芯片行业ETF联接C".to_string(),
        kind: "指数型".to_string(),
        initials: String::new(),
        pinyin: String::new(),
    };
    let payload: Value = serde_json::from_str(
        r#"{"result":{"status":{"code":0},"data":{
            "worth":"1.9877","worth_date":"20261207","worth_rate":-0.0236,
            "networth":[
                {"symbol":"008282","min_time":"09:34:00","pre_date":"2026-12-08","pre_nav":"1.9514","nav_pct":"-1.8255","pre_nav2":"1.9575","nav2_pct":"-1.5169"},
                {"symbol":"008282","min_time":"09:39:00","pre_date":"2026-12-08","pre_nav":"1.9880","nav_pct":"0.0132","pre_nav2":"1.9877","nav2_pct":"0.0000"},
                {"symbol":"008282","min_time":"09:53:00","pre_date":"2026-12-08","pre_nav":"1.9621","nav_pct":"-1.2894","pre_nav2":"1.9691","nav2_pct":"-0.9335"},
                {"symbol":"008282","min_time":"10:01:00","pre_date":"2026-12-08","pre_nav":"1.9879","nav_pct":"0.0111","pre_nav2":"1.9877","nav2_pct":"0.0000"}
            ]}}}"#,
    )
    .unwrap();
    let snapshot = decode_sina(&payload, &fund).unwrap();
    // 两条占位记录被丢弃，只剩两条真实估值，各自是两路均值。
    assert_eq!(snapshot.series.len(), 2);
    assert_eq!(snapshot.series[0].percent, dec("-1.6712"));
    assert_eq!(
        snapshot.series[0].timestamp.to_utc().unwrap(),
        timestamp("2026-12-08", "09:34:00").unwrap()
    );
    let estimate = snapshot.estimate.unwrap();
    assert_eq!(estimate.percent, dec("-1.11145"));
    assert_eq!(estimate.value, dec("1.9656"));
    assert_eq!(
        estimate.timestamp.to_utc().unwrap(),
        timestamp("2026-12-08", "09:53:00").unwrap()
    );
}

#[test]
fn falls_back_to_placeholder_when_whole_day_is_flat() {
    let fund = Fund {
        code: "008282".to_string(),
        name: "国泰CES半导体芯片行业ETF联接C".to_string(),
        kind: "指数型".to_string(),
        initials: String::new(),
        pinyin: String::new(),
    };
    let payload: Value = serde_json::from_str(
        r#"{"result":{"status":{"code":0},"data":{
            "worth":"1.9877","worth_date":"20261207","worth_rate":-0.0236,
            "networth":[
                {"symbol":"008282","min_time":"09:30:00","pre_date":"2026-12-08","pre_nav":"1.9880","nav_pct":"0.0132","pre_nav2":"1.9877","nav2_pct":"0.0000"},
                {"symbol":"008282","min_time":"09:33:00","pre_date":"2026-12-08","pre_nav":"1.9879","nav_pct":"0.0111","pre_nav2":"1.9877","nav2_pct":"0.0000"}
            ]}}}"#,
    )
    .unwrap();
    let snapshot = decode_sina(&payload, &fund).unwrap();
    // 全天只有占位记录时仍要给出一条估算，不能让行变成空白（取最后一条占位值）。
    assert_eq!(snapshot.series.len(), 1);
    let estimate = snapshot.estimate.unwrap();
    assert_eq!(estimate.percent, dec("0.0111"));
}

#[test]
fn drops_frozen_sina_channel_and_filters_persistent_bad_patch() {
    // 005693 在 2026-12-08 下午的真实形态：指数穿透一路经常冻结在 0.01%，
    // 重仓一路在 3.2% 与 1.1% 之间跳；目标 ETF 当日实际约 +3.5%。
    let fund = Fund {
        code: "005693".to_string(),
        name: "广发中证军工ETF联接C".to_string(),
        kind: "指数型".to_string(),
        initials: String::new(),
        pinyin: String::new(),
    };
    let payload: Value = serde_json::from_str(
        r#"{"result":{"status":{"code":0},"data":{
            "worth":"0.9257","worth_date":"20261207","worth_rate":-0.030376,
            "networth":[
                {"symbol":"005693","min_time":"14:16:00","pre_date":"2026-12-08","pre_nav":"0.9551","nav_pct":"3.1756","pre_nav2":"0.9568","nav2_pct":"3.3608"},
                {"symbol":"005693","min_time":"14:19:00","pre_date":"2026-12-08","pre_nav":"0.9258","nav_pct":"0.0080","pre_nav2":"0.9559","nav2_pct":"3.2596"},
                {"symbol":"005693","min_time":"14:21:00","pre_date":"2026-12-08","pre_nav":"0.9258","nav_pct":"0.0076","pre_nav2":"0.9383","nav2_pct":"1.3624"},
                {"symbol":"005693","min_time":"14:24:00","pre_date":"2026-12-08","pre_nav":"0.9572","nav_pct":"3.4014","pre_nav2":"0.9587","nav2_pct":"3.5625"}
            ]}}}"#,
    )
    .unwrap();
    let snapshot = decode_sina(&payload, &fund).unwrap();
    let estimate = snapshot.estimate.unwrap();
    assert_eq!(estimate.percent, dec("3.48195"));
    assert_eq!(estimate.value, dec("0.95795"));
    assert_eq!(
        estimate.timestamp.to_utc().unwrap(),
        timestamp("2026-12-08", "14:24:00").unwrap()
    );
    assert!(
        snapshot.series.iter().all(|row| row.percent > dec("3.0")),
        "冻结的 0.0% 与 1.36% 坏点都不应留在序列里"
    );
}

#[test]
fn decodes_etf_iopv_quote_and_symbol() {
    let mut fields = vec!["0".to_string(); 83];
    fields[1] = "军工ETF广发".to_string();
    fields[3] = "0.996".to_string();
    fields[30] = "20261208142502".to_string();
    fields[32] = "3.53".to_string();
    fields[78] = "0.9973".to_string();
    fields[81] = "0.9631".to_string();
    let text = format!("v_sh512680=\"{}\";", fields.join("~"));
    let quotes = decode_etf_quotes(&text, &HashSet::from(["sh512680".to_string()]));
    let quote = quotes.get("sh512680").unwrap();
    assert_eq!(quote.rate, dec("3.53"));
    let nav_rate = quote.nav_rate.unwrap().to_string().parse::<f64>().unwrap();
    assert!((nav_rate - 3.5506).abs() < 0.001);
    assert_eq!(
        quote.time.to_utc().unwrap(),
        timestamp("2026-12-08", "14:25:02").unwrap()
    );
    assert_eq!(etf_quote_symbol("512680").as_deref(), Some("sh512680"));
    assert_eq!(etf_quote_symbol("159201").as_deref(), Some("sz159201"));
    assert_eq!(etf_quote_symbol("abc"), None);
}

#[test]
fn drops_etf_nav_rate_after_latest_nav_rolls_to_today() {
    // 2026-12-09 16:14 的 512050：价格 -0.39%，字段 81 已是今日净值 1.0301。
    // 若继续按 IOPV/字段 81 计算，会得到 +0.04% 的收盘溢价，方向与当日涨跌相反。
    let fields = etf_fields("-0.39", "1.0305", "1.0301");
    let text = format!("v_sh512050=\"{}\";", fields.join("~"));
    let quotes = decode_etf_quotes(&text, &HashSet::from(["sh512050".to_string()]));
    let quote = quotes.get("sh512050").unwrap();
    assert_eq!(quote.rate, dec("-0.39"));
    assert_eq!(quote.nav_rate, None);
}

#[test]
fn keeps_etf_nav_rate_while_field_81_is_previous_nav() {
    let fields = etf_fields("-0.39", "1.0305", "1.0350");
    let text = format!("v_sh512050=\"{}\";", fields.join("~"));
    let quotes = decode_etf_quotes(&text, &HashSet::from(["sh512050".to_string()]));
    let quote = quotes.get("sh512050").unwrap();
    let nav_rate = quote.nav_rate.unwrap();
    assert!((nav_rate - dec("-0.4348")).abs() < dec("0.001"));
}

#[test]
fn drops_etf_intraday_previous_nav_after_latest_nav_rolls_to_today() {
    let fields = etf_fields("-0.39", "1.0305", "1.0301");
    let value = serde_json::json!({
        "data": {
            "sh512050": {
                "data": {
                    "date": "20261209",
                    "data": ["0930 1.031", "1500 1.030"]
                },
                "qt": { "sh512050": fields }
            }
        }
    });
    let intraday = decode_etf_intraday(&value, "sh512050").unwrap();
    assert_eq!(intraday.day, "2026-12-09");
    assert_eq!(intraday.previous_nav, None);
}

fn etf_fields(rate: &str, iopv: &str, latest_nav: &str) -> Vec<String> {
    let mut fields = vec!["0".to_string(); 83];
    fields[1] = "A500ETF华夏".to_string();
    fields[3] = "1.030".to_string();
    fields[4] = "1.034".to_string();
    fields[30] = "20261209161441".to_string();
    fields[32] = rate.to_string();
    fields[78] = iopv.to_string();
    fields[81] = latest_nav.to_string();
    fields
}

#[test]
fn decodes_seven_index_quotes() {
    let bytes = read("indices.txt");
    let text = String::from_utf8_lossy(&bytes);
    let quotes = decode_indices(&text).unwrap();
    assert_eq!(quotes.len(), 7);
    let sh = quotes
        .iter()
        .find(|quote| quote.index == MarketIndex::ShanghaiComposite)
        .unwrap();
    assert_eq!(sh.value, dec("3476.88"));
    assert_eq!(sh.change, dec("0.41"));
    assert_eq!(sh.rate, dec("0.01"));
    assert_eq!(sh.timestamp, "2026-11-26 16:14:27");
    assert_eq!(sh.turnover, Some(dec("613332810452")));
    assert_eq!(sh.previous_close, Some(dec("3476.47")));
    assert_eq!(sh.open, Some(dec("3490.14")));
    assert_eq!(sh.high, Some(dec("3497.81")));
    assert_eq!(sh.low, Some(dec("3455.04")));
    assert_eq!(sh.volume, Some(dec("454062959")));
    assert_eq!(sh.amount, Some(dec("613332810452")));
    assert!(quotes
        .iter()
        .any(|quote| quote.index == MarketIndex::HangSeng));
}

#[test]
fn decodes_stock_quotes() {
    let symbols = ["sh600519", "sz000001", "hk00700", "usAAPL"]
        .into_iter()
        .map(str::to_string)
        .collect::<HashSet<_>>();
    let quotes = decode_stock_quotes(&String::from_utf8_lossy(&read("stocks.txt")), &symbols);
    assert_eq!(quotes.len(), 4);
    let moutai = &quotes["sh600519"];
    assert_eq!(moutai.rate, dec("-0.40"));
    assert_eq!(
        moutai.time.to_utc().unwrap(),
        timestamp("2026-11-26", "16:15:00").unwrap()
    );
}

#[test]
fn decodes_futures_quotes() {
    let quotes = decode_futures_quotes(&String::from_utf8_lossy(&read("futures.txt"))).unwrap();
    assert!(quotes.len() >= 10);
    let gold = quotes
        .iter()
        .find(|quote| quote.instrument == FuturesInstrument::Gold)
        .unwrap();
    assert_eq!(gold.price, dec("3591.616"));
    assert_eq!(gold.reference, Some(dec("3564.600")));
    assert_eq!(gold.high, Some(dec("3634.700")));
    assert_eq!(gold.low, Some(dec("3578.800")));
    assert_eq!(
        gold.time.to_utc().unwrap(),
        timestamp("2026-11-26", "20:53:16").unwrap()
    );
    assert!(gold.rate().unwrap() > Decimal::ZERO);
}

#[test]
fn decodes_futures_intraday_and_history() {
    let intraday = decode_futures_intraday(&json("futures-intraday.json")).unwrap();
    assert_eq!(intraday.reference, Some(dec("3564.600")));
    assert_eq!(intraday.points.len(), 25);
    assert_eq!(intraday.points[0].value, dec("3614.145"));
    assert_eq!(intraday.averages.as_ref().unwrap().len(), 25);

    let daily = decode_futures_daily(&json("futures-daily.json")).unwrap();
    assert_eq!(daily.len(), 40);
    assert_eq!(daily.last().unwrap().close, dec("3593.500"));

    let five = decode_futures_five_minutes(
        &json("futures-five.json"),
        FuturesInstrument::Gold,
        Some(timestamp("2026-11-21", "12:00").unwrap()),
    )
    .unwrap();
    assert!(five.is_minute_series);
    assert_eq!(five.sessions.len(), 5);
    assert_eq!(five.reference, Some(dec("3501.000")));
    assert_eq!(five.sessions[0].prices.len(), 3);
    assert_eq!(five.sessions[4].prices.len(), 2);
    assert_eq!(five.sessions[4].prices[0], dec("3508.8"));
}

#[test]
fn decodes_breadth_flows_and_sectors() {
    let breadth = decode_breadth(&json("breadth.json"), "东方财富").unwrap();
    assert_eq!(breadth.turnover, dec("1346332810453"));
    assert_eq!(breadth.advancing, Some(2100));
    assert_eq!(breadth.flat, Some(150));
    assert_eq!(breadth.declining, Some(1800));
    assert!(breadth.as_of.is_some());
    assert!(breadth.has_counts());

    let flows = decode_flows(&json("flows.json"), true).unwrap();
    assert_eq!(flows.len(), 3);
    assert_eq!(flows[0].main, dec("-100"));
    assert_eq!(flows[2].huge, dec("-20"));
    assert_eq!(
        flows[0].time.to_utc().unwrap(),
        timestamp("2026-11-26", "09:31").unwrap()
    );

    let sectors = decode_sectors(&json("sectors.json"), SectorPeriod::Today).unwrap();
    assert_eq!(sectors.len(), 128);
    assert_eq!(sectors[0].code, "BK0459");
    assert_eq!(sectors[0].amount, dec("4527079936"));
    assert!(sectors[0].amount >= sectors[1].amount);

    let style = decode_sectors(&json("sectors.json"), SectorPeriod::FiveDays);
    assert!(style.is_err(), "缺少 f164 时应报错");
    assert_eq!(SectorCategory::Industry.provider_code(), "m:90+s:4");
}

#[test]
fn decodes_sina_market_breadth_backup() {
    let value: Value = serde_json::from_str(
        r#"[
            {"symbol":"sh600000","trade":"8.98","changepercent":"1.23","amount":1200000000,"ticktime":"15:00:03"},
            {"symbol":"sh600001","trade":"5.00","changepercent":"0.000","amount":800000000,"ticktime":"15:00:01"},
            {"symbol":"sz000001","trade":"11.20","changepercent":"-0.88","amount":1500000000,"ticktime":"15:00:02"},
            {"symbol":"sz000002","trade":"0.000","changepercent":"-100.000","amount":0,"ticktime":"15:00:00"},
            {"symbol":"bj920000","trade":"8.98","changepercent":"5.00","amount":900000000,"ticktime":"15:30:01"}
        ]"#,
    )
    .unwrap();
    let breadth = decode_sina_breadth_on(&value, "2026-11-27").unwrap();
    assert_eq!(breadth.turnover, dec("3500000000"));
    assert_eq!(breadth.advancing, Some(1));
    assert_eq!(breadth.flat, Some(1));
    assert_eq!(breadth.declining, Some(1));
    assert_eq!(breadth.source, "新浪财经 · 全市场");
    assert_eq!(
        breadth.as_of.and_then(|value| value.to_utc()),
        timestamp("2026-11-27", "15:00:03")
    );
}

#[test]
fn decodes_custom_futures_quotes_from_sina() {
    let text = concat!(
        "var hq_str_hf_NG=\"3.617,,3.621,3.622,3.696,3.577,22:59:34,3.658,3.675,0,2,7,2026-11-26,美国天然气,0\";\n",
        "var hq_str_hf_HO=\"3.700,,3.698,3.700,3.709,3.623,22:59:25,3.653,3.653,0,2,1,2026-11-26,美燃油,0\";"
    );
    let quotes = decode_custom_futures_quotes(text, &["NG".to_string()]);
    assert_eq!(quotes.len(), 1);
    let gas = &quotes[0];
    assert_eq!(gas.symbol, "NG");
    assert_eq!(gas.name, "美国天然气");
    assert_eq!(gas.price, dec("3.617"));
    assert_eq!(gas.reference, Some(dec("3.658")));
    assert_eq!(gas.open, Some(dec("3.675")));
    assert_eq!(gas.high, Some(dec("3.696")));
    assert_eq!(gas.low, Some(dec("3.577")));
    assert!(gas.open_interest.is_none());
    assert_eq!(
        gas.time.to_utc().unwrap(),
        timestamp("2026-11-26", "22:59:34").unwrap()
    );
}

#[test]
fn decodes_foreign_futures_suggestions_from_sina() {
    let text = concat!(
        "var suggestvalue=\"纽约原油,86,cl,cl,纽约原油,,纽约原油,99,1,,,,;",
        "纽约原油2701,86,cl2701,cl2701,纽约原油2701,,纽约原油2701,99,1,,,,;",
        "黄金,87,au0,au0,黄金,,黄金,99,1,,,,;",
        "伦镍,86,nid,nid,伦镍,,伦镍,99,1,,,,\""
    );
    let suggestions = decode_futures_suggest(&text);
    assert_eq!(suggestions.len(), 3);
    assert_eq!(suggestions[0].symbol, "CL");
    assert_eq!(suggestions[0].title, "纽约原油");
    assert_eq!(suggestions[1].symbol, "CL2701");
    assert_eq!(suggestions[2].symbol, "NID");
    assert_eq!(suggestions[2].title, "伦镍");
    assert_eq!(suggestions[2].kind, "外盘期货");
}

#[test]
fn index_sessions_map_lunch_and_axes() {
    let mainland = index_session(MarketIndex::ShanghaiComposite);
    assert_eq!(mainland.total_minutes(), 240);
    assert_eq!(
        mainland.position(timestamp("2026-11-26", "10:00").unwrap()),
        Some(30)
    );
    assert_eq!(
        mainland.position(timestamp("2026-11-26", "13:30").unwrap()),
        Some(150)
    );
    assert_eq!(
        mainland.position(timestamp("2026-11-26", "12:00").unwrap()),
        None
    );
    assert_eq!(mainland.axis_marks[2].title, "11:30/13:00");

    let us = index_session(MarketIndex::Sp500);
    assert_eq!(us.total_minutes(), 390);
    assert_eq!(us.time_zone, "America/New_York");
    assert_eq!(
        us.timestamp("2026-11-26", "09:30").unwrap(),
        timestamp("2026-11-26", "22:30").unwrap()
    );
}

#[test]
fn aggregates_futures_candles_by_week_and_month() {
    let candle = |day_text: &str, open: &str, high: &str, low: &str, close: &str| FuturesCandle {
        day: SwiftDate::from_utc(timestamp(day_text, "00:00").unwrap()),
        open: dec(open),
        high: dec(high),
        low: dec(low),
        close: dec(close),
    };
    let daily = vec![
        candle("2026-11-23", "10", "12", "9", "11"),
        candle("2026-11-24", "11", "15", "10", "14"),
        candle("2026-11-30", "14", "16", "13", "15"),
    ];
    let weekly = FuturesCandle::aggregate(&daily, CandlePeriod::Weekly);
    assert_eq!(weekly.len(), 2);
    assert_eq!(weekly[0].open, dec("10"));
    assert_eq!(weekly[0].high, dec("15"));
    assert_eq!(weekly[0].close, dec("14"));
    let monthly = FuturesCandle::aggregate(&daily, CandlePeriod::Monthly);
    assert_eq!(monthly.len(), 1);
    assert_eq!(monthly[0].high, dec("16"));
    assert_eq!(monthly[0].low, dec("9"));
}
