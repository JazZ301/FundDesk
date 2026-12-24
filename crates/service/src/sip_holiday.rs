use chrono::{Datelike, NaiveDate};
use funddesk_core::clock::{has_exchange_holiday_calendar, install_exchange_holiday_calendar};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration as StdDuration, Instant};

/// 上海证券交易所「休市安排」公告列表页，按时间倒序列出各年度休市安排通知。
pub const SSE_CLOSED_INDEX_URL: &str = "https://www.sse.com.cn/disclosure/dealinstruc/closed/list/";
const SSE_ORIGIN: &str = "https://www.sse.com.cn";
const SSE_SOURCE_NAME: &str = "上海证券交易所";
const SSE_USER_AGENT: &str = "Mozilla/5.0 (compatible; FundDesk holiday calendar sync)";
const FETCH_TIMEOUT_SECONDS: u64 = 20;
/// 当年缺失时较急，每小时重试一次；下一年提前获取，失败后一天重试一次。
const CURRENT_YEAR_RETRY: StdDuration = StdDuration::from_secs(60 * 60);
const NEXT_YEAR_RETRY: StdDuration = StdDuration::from_secs(24 * 60 * 60);
const FESTIVALS: [&str; 7] = [
    "元旦",
    "春节",
    "清明节",
    "劳动节",
    "端午节",
    "中秋节",
    "国庆节",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeHolidayCalendar {
    pub year: i32,
    pub closed_dates: Vec<NaiveDate>,
    pub source_name: String,
    pub source_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeHolidaySyncOutcome {
    Loaded(ExchangeHolidayCalendar),
    NotPublished { year: i32 },
    Failed { year: i32, message: String },
}

static SYNC_ATTEMPTS: OnceLock<Mutex<HashMap<i32, Instant>>> = OnceLock::new();

fn sync_attempts() -> &'static Mutex<HashMap<i32, Instant>> {
    SYNC_ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn begin_attempt(year: i32, min_interval: StdDuration) -> bool {
    let Ok(mut attempts) = sync_attempts().lock() else {
        return false;
    };
    let now = Instant::now();
    if attempts
        .get(&year)
        .is_some_and(|last| now.duration_since(*last) < min_interval)
    {
        return false;
    }
    attempts.insert(year, now);
    true
}

fn holiday_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(StdDuration::from_secs(FETCH_TIMEOUT_SECONDS))
                .user_agent(SSE_USER_AGENT)
                .build()
                .map_err(|error| format!("创建交易日历请求客户端失败：{error}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("请求 {url} 失败：{error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("请求 {url} 返回 HTTP {status}"));
    }
    response
        .text()
        .await
        .map_err(|error| format!("读取 {url} 响应失败：{error}"))
}

/// 从上海证券交易所公告列表页中找到某年的年度休市安排通知链接。
pub fn parse_sse_closed_index(html: &str, year: i32) -> Option<String> {
    let year_marker = format!("{year}年");
    let annual_marker = format!("{year}年休市安排");
    let mut cursor = 0;
    while let Some(start) = next_anchor(html, cursor) {
        let open_end = start + html[start..].find('>')?;
        let close_start = find_ascii_ci(html, "</a>", open_end + 1)?;
        let tag = &html[start + 2..open_end];
        let inner = strip_html(&html[open_end + 1..close_start]);
        let title = extract_attribute(tag, "title").unwrap_or_default();
        let label = format!("{title} {inner}");
        let annual = label.contains("部分节假日休市安排") || label.contains(&annual_marker);
        if label.contains(&year_marker) && annual {
            if let Some(href) = extract_attribute(tag, "href") {
                let href = href.trim();
                if href.starts_with("/disclosure/") && !href.contains("..") {
                    return Some(href.to_string());
                }
            }
        }
        cursor = close_start + 4;
    }
    None
}

/// 解析上交所年度休市安排公告，返回该年工作日休市日（升序）。
pub fn parse_sse_holiday_notice(year: i32, html: &str) -> Result<Vec<NaiveDate>, String> {
    if !(1990..=2100).contains(&year) {
        return Err(format!("交易日历年份超出范围：{year}"));
    }
    let text = strip_html(html);
    let section_start = text
        .find("休市安排")
        .ok_or_else(|| format!("{year} 年休市安排公告缺少休市安排段落"))?;
    let section = &text[section_start..];
    let mut dates = BTreeSet::new();
    for festival in FESTIVALS {
        let position = section
            .find(festival)
            .ok_or_else(|| format!("{year} 年休市安排公告缺少{festival}安排"))?;
        let after_name = &section[position + festival.len()..];
        let after_colon = after_name
            .strip_prefix('：')
            .or_else(|| after_name.strip_prefix(':'))
            .ok_or_else(|| format!("{year} 年休市安排公告的{festival}缺少冒号"))?;
        let segment = match after_colon.find('。') {
            Some(end) => &after_colon[..end],
            None => after_colon,
        };
        let parsed = find_month_day_dates(segment);
        let Some((first_pos, first_month, first_day)) = parsed.first().copied() else {
            return Err(format!("{year} 年{festival}休市安排没有日期"));
        };
        let start = NaiveDate::from_ymd_opt(year, first_month, first_day).ok_or_else(|| {
            format!("{year} 年{festival}开始日期无效：{first_month}月{first_day}日")
        })?;
        let mut finish = start;
        if let Some((second_pos, second_month, second_day)) = parsed.get(1).copied() {
            if segment[first_pos..second_pos].contains('至') {
                finish =
                    NaiveDate::from_ymd_opt(year, second_month, second_day).ok_or_else(|| {
                        format!("{year} 年{festival}结束日期无效：{second_month}月{second_day}日")
                    })?;
            }
        }
        if finish < start {
            return Err(format!("{year} 年{festival}休市区间顺序错误"));
        }
        let mut cursor = start;
        while cursor <= finish {
            if cursor.weekday().num_days_from_monday() < 5 {
                dates.insert(cursor);
            }
            let Some(next) = cursor.succ_opt() else {
                break;
            };
            cursor = next;
        }
    }
    if !(5..=45).contains(&dates.len()) {
        return Err(format!(
            "{year} 年休市安排解析结果数量异常：{}",
            dates.len()
        ));
    }
    Ok(dates.into_iter().collect())
}

/// 拉取并解析上交所某年的年度休市安排；公告尚未发布时返回 `Ok(None)`。
pub async fn fetch_exchange_holiday_calendar(
    year: i32,
) -> Result<Option<ExchangeHolidayCalendar>, String> {
    if !(1990..=2100).contains(&year) {
        return Err(format!("交易日历年份超出范围：{year}"));
    }
    let client = holiday_http_client()?;
    let index_html = fetch_text(client, SSE_CLOSED_INDEX_URL).await?;
    let Some(href) = parse_sse_closed_index(&index_html, year) else {
        return Ok(None);
    };
    let url = format!("{SSE_ORIGIN}{href}");
    let notice_html = fetch_text(client, &url).await?;
    let closed_dates = parse_sse_holiday_notice(year, &notice_html)?;
    Ok(Some(ExchangeHolidayCalendar {
        year,
        closed_dates,
        source_name: SSE_SOURCE_NAME.to_string(),
        source_url: url,
    }))
}

/// 自动获取某年缺失的交易所休市日并登记到运行时日历；同一进程内按小时节流。
pub async fn ensure_exchange_holiday_calendar(
    year: i32,
) -> Result<Option<ExchangeHolidayCalendar>, String> {
    if has_exchange_holiday_calendar(year) {
        return Ok(None);
    }
    if !begin_attempt(year, CURRENT_YEAR_RETRY) {
        return Ok(None);
    }
    let Some(calendar) = fetch_exchange_holiday_calendar(year).await? else {
        return Ok(None);
    };
    install_exchange_holiday_calendar(year, &calendar.closed_dates)?;
    Ok(Some(calendar))
}

/// 同步链路（定投日历源）调用：在独立线程上运行异步抓取，避免在 tokio
/// 运行时线程里嵌套 `block_on`。
pub fn ensure_exchange_holiday_calendar_blocking(
    year: i32,
) -> Result<Option<ExchangeHolidayCalendar>, String> {
    if has_exchange_holiday_calendar(year) {
        return Ok(None);
    }
    if !begin_attempt(year, CURRENT_YEAR_RETRY) {
        return Ok(None);
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> Result<Option<ExchangeHolidayCalendar>, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| format!("创建交易日历请求运行时失败：{error}"))?;
            runtime.block_on(async {
                let Some(calendar) = fetch_exchange_holiday_calendar(year).await? else {
                    return Ok(None);
                };
                install_exchange_holiday_calendar(year, &calendar.closed_dates)?;
                Ok(Some(calendar))
            })
        })();
        let _ = sender.send(result);
    });
    receiver
        .recv_timeout(StdDuration::from_secs(FETCH_TIMEOUT_SECONDS + 5))
        .map_err(|_| format!("获取 {year} 年交易日历超时"))?
}

/// 定时调用：确保当年与下一年的休市安排已加载（下一年在公告发布后自动补上）。
pub async fn ensure_upcoming_exchange_holiday_calendars(
    today: NaiveDate,
) -> Vec<ExchangeHolidaySyncOutcome> {
    let mut outcomes = Vec::new();
    for (year, interval) in [
        (today.year(), CURRENT_YEAR_RETRY),
        (today.year() + 1, NEXT_YEAR_RETRY),
    ] {
        if has_exchange_holiday_calendar(year) {
            continue;
        }
        if !begin_attempt(year, interval) {
            continue;
        }
        match fetch_exchange_holiday_calendar(year).await {
            Ok(Some(calendar)) => {
                match install_exchange_holiday_calendar(year, &calendar.closed_dates) {
                    Ok(()) => outcomes.push(ExchangeHolidaySyncOutcome::Loaded(calendar)),
                    Err(message) => {
                        outcomes.push(ExchangeHolidaySyncOutcome::Failed { year, message })
                    }
                }
            }
            Ok(None) => outcomes.push(ExchangeHolidaySyncOutcome::NotPublished { year }),
            Err(message) => outcomes.push(ExchangeHolidaySyncOutcome::Failed { year, message }),
        }
    }
    outcomes
}

fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let haystack_bytes = haystack.as_bytes();
    let needle_bytes = needle.as_bytes();
    if needle_bytes.is_empty() || from >= haystack_bytes.len() {
        return None;
    }
    let mut index = from;
    while index + needle_bytes.len() <= haystack_bytes.len() {
        if haystack_bytes[index..index + needle_bytes.len()]
            .iter()
            .zip(needle_bytes)
            .all(|(left, right)| left.to_ascii_lowercase() == *right)
            && haystack.is_char_boundary(index)
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn next_anchor(html: &str, from: usize) -> Option<usize> {
    let mut cursor = from;
    while let Some(start) = find_ascii_ci(html, "<a", cursor) {
        let next = html.as_bytes().get(start + 2).copied();
        if matches!(
            next,
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'>')
        ) {
            return Some(start);
        }
        cursor = start + 2;
    }
    None
}

fn extract_attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=");
    let mut cursor = 0;
    while let Some(position) = find_ascii_ci(tag, &needle, cursor) {
        let previous_is_space = position == 0 || tag.as_bytes()[position - 1].is_ascii_whitespace();
        if previous_is_space {
            let rest = tag[position + needle.len()..].trim_start();
            let quote = rest.chars().next()?;
            if quote == '"' || quote == '\'' {
                let body = &rest[quote.len_utf8()..];
                let end = body.find(quote)?;
                return Some(decode_entities(&body[..end]).trim().to_string());
            }
        }
        cursor = position + needle.len();
    }
    None
}

fn strip_html(html: &str) -> String {
    let mut output = String::with_capacity(html.len());
    let mut cursor = 0;
    while cursor < html.len() {
        let Some(relative) = html[cursor..].find('<') else {
            output.push_str(&html[cursor..]);
            break;
        };
        let tag_start = cursor + relative;
        output.push_str(&html[cursor..tag_start]);
        let Some(close_relative) = html[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + close_relative + 1;
        let tag_body = html[tag_start + 1..tag_end - 1].trim_start_matches('/');
        let name: String = tag_body
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if name == "script" || name == "style" {
            let closing = format!("</{name}");
            if let Some(close_start) = find_ascii_ci(html, &closing, tag_end) {
                cursor = html[close_start..]
                    .find('>')
                    .map(|offset| close_start + offset + 1)
                    .unwrap_or(html.len());
            } else {
                break;
            }
            continue;
        }
        output.push(' ');
        cursor = tag_end;
    }
    decode_entities(&output)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn find_month_day_dates(segment: &str) -> Vec<(usize, u32, u32)> {
    let chars: Vec<(usize, char)> = segment.char_indices().collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if let Some((month, after_month)) = read_number_until(&chars, index, '月') {
            if let Some((day, after_day)) = read_number_until(&chars, after_month, '日') {
                found.push((chars[index].0, month, day));
                index = after_day;
                continue;
            }
        }
        index += 1;
    }
    found
}

fn read_number_until(chars: &[(usize, char)], start: usize, suffix: char) -> Option<(u32, usize)> {
    let mut index = start;
    let mut value = 0u32;
    let mut digits = 0usize;
    while index < chars.len() && chars[index].1.is_ascii_digit() && digits < 2 {
        value = value * 10 + chars[index].1.to_digit(10)?;
        index += 1;
        digits += 1;
    }
    if digits == 0 || index >= chars.len() || chars[index].1 != suffix {
        return None;
    }
    Some((value, index + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTICE_2027_HTML: &str = r#"<div class="allZoom"><p>关于上海证券交易所2027年部分节假日休市安排的通知</p>
<p>2026-12-23 上证函〔2026〕4229号</p>
<p>各市场参与人： 根据中国证监会有关通知要求，上海证券交易所（以下简称本所）现将2027年部分节假日休市安排通知如下。</p>
<p>一、休市安排：</p>
<p>（一）元旦：1月1日（星期五）至1月3日（星期日）休市，1月4日（星期一）起照常开市。</p>
<p>（二）春节：2月5日（星期五）至2月13日（星期六）休市，2月15日（星期一）起照常开市。另外，1月31日（星期日）、2月14日（星期日）为周末休市。</p>
<p>（三）清明节：4月3日（星期六）至4月5日（星期一）休市，4月6日（星期二）起照常开市。</p>
<p>（四）劳动节：5月1日（星期六）至5月5日（星期三）休市，5月6日（星期四）起照常开市。另外，5月8日（星期六）为周末休市。</p>
<p>（五）端午节：6月9日（星期三）休市，6月10日（星期四）起照常开市。</p>
<p>（六）中秋节：9月15日（星期三）休市，9月16日（星期四）起照常开市。</p>
<p>（七）国庆节：10月1日（星期五）至10月7日（星期四）休市，10月8日（星期五）起照常开市。另外，9月26日（星期日）、10月9日（星期六）为周末休市。</p>
<p>二、有关清算事宜，根据中国证券登记结算有限责任公司的安排进行。</p></div>"#;

    const INDEX_HTML: &str = r#"<dl>
<dd><a href="/disclosure/announcement/general/c/c_20261223_10841920.shtml" title="关于上海证券交易所2027年部分节假日休市安排的通知" target="_blank">关于上海证券交易所2027年部分节假日休市安排的通知</a><span>2026-12-23</span></dd>
<dd><a href="/disclosure/announcement/general/c/c_20260915_10832273.shtml" title="关于2026年中秋节、国庆节休市安排的公告">关于2026年中秋节、国庆节休市安排的公告</a></dd>
<dd><a href="/disclosure/announcement/general/c/c_20251222_10802507.shtml" title="关于上海证券交易所2026年部分节假日休市安排的通知">关于上海证券交易所2026年部分节假日休市安排的通知</a></dd>
<dd><a href="/disclosure/dealinstruc/closed/list/">更多</a></dd>
</dl>"#;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn index_parser_only_selects_annual_notice_for_the_requested_year() {
        assert_eq!(
            parse_sse_closed_index(INDEX_HTML, 2027).as_deref(),
            Some("/disclosure/announcement/general/c/c_20261223_10841920.shtml")
        );
        // 2026 年要选年度通知而不是月份公告
        assert_eq!(
            parse_sse_closed_index(INDEX_HTML, 2026).as_deref(),
            Some("/disclosure/announcement/general/c/c_20251222_10802507.shtml")
        );
        assert_eq!(parse_sse_closed_index(INDEX_HTML, 2028), None);
    }

    #[test]
    fn notice_parser_extracts_2027_weekday_closures() {
        let dates = parse_sse_holiday_notice(2027, NOTICE_2027_HTML).unwrap();
        let expected = vec![
            date(2027, 1, 1),
            date(2027, 2, 5),
            date(2027, 2, 8),
            date(2027, 2, 9),
            date(2027, 2, 10),
            date(2027, 2, 11),
            date(2027, 2, 12),
            date(2027, 4, 5),
            date(2027, 5, 3),
            date(2027, 5, 4),
            date(2027, 5, 5),
            date(2027, 6, 9),
            date(2027, 9, 15),
            date(2027, 10, 1),
            date(2027, 10, 4),
            date(2027, 10, 5),
            date(2027, 10, 6),
            date(2027, 10, 7),
        ];
        assert_eq!(dates, expected);
        assert_eq!(dates.len(), 18);
        assert_eq!(
            dates,
            funddesk_core::clock::exchange_holiday_closed_dates(2027).unwrap()
        );
    }

    #[test]
    fn notice_parser_rejects_incomplete_or_malformed_notices() {
        let missing_festival = NOTICE_2027_HTML.replace("春节：", "春季：");
        assert!(parse_sse_holiday_notice(2027, &missing_festival).is_err());
        let bad_date = NOTICE_2027_HTML.replace("6月9日", "6月39日");
        assert!(parse_sse_holiday_notice(2027, &bad_date).is_err());
        assert!(parse_sse_holiday_notice(2027, "<p>没有公告内容</p>").is_err());
    }

    #[test]
    fn entity_decoding_and_tag_stripping_roundtrip() {
        let text = strip_html("<div>沪深&amp;香港&nbsp;休市</div><script>hidden()</script>");
        assert_eq!(text, "沪深&香港 休市");
    }

    #[tokio::test]
    #[ignore = "访问上海证券交易所官网，需要联网"]
    async fn live_fetch_exchange_holiday_calendar_matches_bundled_2027() {
        let calendar = fetch_exchange_holiday_calendar(2027)
            .await
            .unwrap()
            .expect("2027 年休市安排已发布");
        assert_eq!(calendar.source_name, "上海证券交易所");
        assert!(calendar.source_url.starts_with("https://www.sse.com.cn/"));
        assert_eq!(
            calendar.closed_dates,
            funddesk_core::clock::exchange_holiday_closed_dates(2027).unwrap()
        );
    }
}
