use crate::model::Estimate;
use crate::swift::SwiftDate;
use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Asia::Shanghai;

pub fn shanghai() -> chrono_tz::Tz {
    Shanghai
}

pub fn day(date: DateTime<Utc>) -> String {
    date.with_timezone(&Shanghai).format("%Y-%m-%d").to_string()
}

pub fn today() -> String {
    day(Utc::now())
}

/// Parses `YYYY-MM-DD` + `HH:MM[:SS]` in Asia/Shanghai, rejecting impossible dates.
pub fn timestamp(day_text: &str, time: &str) -> Option<DateTime<Utc>> {
    let date = NaiveDate::parse_from_str(day_text, "%Y-%m-%d").ok()?;
    let mut parts = time.split(':');
    let hour: u32 = parts.next()?.parse().ok()?;
    let minute: u32 = parts.next()?.parse().ok()?;
    let second: u32 = parts.next().unwrap_or("0").parse().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let local = date.and_time(NaiveTime::from_hms_opt(hour, minute, second)?);
    let instant = Shanghai.from_local_datetime(&local).single()?;
    let utc = instant.with_timezone(&Utc);
    (day(utc) == day_text).then_some(utc)
}

pub fn minutes_of_day(date: DateTime<Utc>) -> i64 {
    let local = date.with_timezone(&Shanghai);
    i64::from(local.hour()) * 60 + i64::from(local.minute())
}

pub fn estimate_market_closure(date: DateTime<Utc>) -> Option<&'static str> {
    let local = date.with_timezone(&Shanghai);
    if local.weekday().num_days_from_monday() >= 5 {
        return Some("weekend");
    }
    // SSE 2026 calendar: https://www.sse.com.cn/disclosure/dealinstruc/closed/c/c_20251222_10802510.shtml
    if local.year() == 2026
        && matches!(
            (local.month(), local.day()),
            (1, 1..=3)
                | (2, 15..=23)
                | (4, 4..=6)
                | (5, 1..=5)
                | (6, 19..=21)
                | (9, 25..=27)
                | (10, 1..=7)
        )
    {
        return Some("holiday");
    }
    None
}

/// Returns the latest Shanghai trading date that can have a completed session.
///
/// Before the opening auction the previous trading day is still the latest
/// complete session; weekends and exchange holidays are skipped.
pub fn latest_trading_day(date: DateTime<Utc>) -> String {
    let local = date.with_timezone(&Shanghai);
    let mut candidate = local.date_naive();
    if minutes_of_day(date) < 570 {
        candidate = candidate.pred_opt().unwrap_or(candidate);
    }
    for _ in 0..14 {
        let noon = Shanghai
            .from_local_datetime(&candidate.and_hms_opt(12, 0, 0).expect("valid noon"))
            .single()
            .expect("unambiguous Shanghai noon")
            .with_timezone(&Utc);
        if estimate_market_closure(noon).is_none() {
            return candidate.format("%Y-%m-%d").to_string();
        }
        candidate = candidate.pred_opt().unwrap_or(candidate);
    }
    candidate.format("%Y-%m-%d").to_string()
}

/// The most recent trading day strictly before `date`'s Shanghai calendar day.
pub fn previous_trading_day(date: DateTime<Utc>) -> String {
    let local = date.with_timezone(&Shanghai);
    let mut candidate = local
        .date_naive()
        .pred_opt()
        .unwrap_or_else(|| local.date_naive());
    for _ in 0..14 {
        let noon = Shanghai
            .from_local_datetime(&candidate.and_hms_opt(12, 0, 0).expect("valid noon"))
            .single()
            .expect("unambiguous Shanghai noon")
            .with_timezone(&Utc);
        if estimate_market_closure(noon).is_none() {
            return candidate.format("%Y-%m-%d").to_string();
        }
        candidate = candidate.pred_opt().unwrap_or(candidate);
    }
    candidate.format("%Y-%m-%d").to_string()
}

pub fn is_a_share_trading(date: DateTime<Utc>) -> bool {
    let minute = minutes_of_day(date);
    estimate_market_closure(date).is_none()
        && ((570..690).contains(&minute) || (780..900).contains(&minute))
}

pub fn is_a_share_after_close(date: DateTime<Utc>) -> bool {
    estimate_market_closure(date).is_none() && minutes_of_day(date) >= 900
}

pub fn can_poll_estimates(date: DateTime<Utc>) -> bool {
    let local = date.with_timezone(&Shanghai);
    let weekday = local.weekday().num_days_from_monday();
    let minute = minutes_of_day(date);
    weekday < 5 && ((550..=705).contains(&minute) || (775..=975).contains(&minute))
}

/// 已确认拿到应得的最新净值后，可以较长时间复用历史净值。
/// QDII 净值可能延迟一两个工作日，不能用固定 1 小时缓存等待它发布。
pub const NAV_CONFIRMED_CACHE_SECONDS: i64 = 4 * 60 * 60;

/// 净值尚未发布时的首次检查间隔。发布日晚间会在这个间隔附近重试，
/// 但连续未发布时按指数退避，避免整晚高频请求上游。
pub const NAV_PENDING_CACHE_SECONDS: i64 = 5 * 60;

/// 非晚间发布窗口的待发布检查间隔。避免凌晨和白天对 QDII 净值高频轮询。
pub const NAV_PENDING_OFF_WINDOW_SECONDS: i64 = 30 * 60;

/// “应得的最新净值日”只用于判断缓存是否还需要继续等待，不用于伪造数据。
///
/// 国内基金在交易日 20:00 后预期当天净值；20:00 前、周末和节假日仍预期上一交易日。
/// QDII/海外基金的净值通常滞后，因此始终以上一交易日作为最低预期，避免把正常延迟
/// 误判为“净值过期”。
pub fn expected_published_nav_day(cross_border: bool, date: DateTime<Utc>) -> String {
    let local = date.with_timezone(&Shanghai);
    let minute = i64::from(local.hour()) * 60 + i64::from(local.minute());
    if !cross_border && estimate_market_closure(date).is_none() && minute >= 20 * 60 {
        day(date)
    } else {
        previous_trading_day(date)
    }
}

/// 净值发布日晚间的快速重试窗口。
pub fn nav_pending_probe_window(date: DateTime<Utc>) -> bool {
    let local = date.with_timezone(&Shanghai);
    let weekday = local.weekday().num_days_from_monday();
    let minute = i64::from(local.hour()) * 60 + i64::from(local.minute());
    weekday < 5 && (15 * 60..=23 * 60 + 30).contains(&minute)
}

/// 返回历史净值缓存应使用的 TTL（秒）。
///
/// `pending_attempts` 由缓存层维护：已确认时归零，未发布时递增。
/// 晚间窗口内从 5 分钟逐步退避到 40 分钟，窗口外从 30 分钟逐步退避到 2 小时。
pub fn nav_history_cache_seconds(
    cross_border: bool,
    latest_nav_day: Option<&str>,
    pending_attempts: u32,
    date: DateTime<Utc>,
) -> f64 {
    let expected = expected_published_nav_day(cross_border, date);
    if latest_nav_day.is_some_and(|latest| latest >= expected.as_str()) {
        return NAV_CONFIRMED_CACHE_SECONDS as f64;
    }

    let base = if nav_pending_probe_window(date) {
        NAV_PENDING_CACHE_SECONDS
    } else {
        NAV_PENDING_OFF_WINDOW_SECONDS
    };
    let shift = pending_attempts.min(3);
    (base * (1_i64 << shift)) as f64
}

/// Mirrors `Snapshot.effectiveEstimate(now:)` in the Swift app.
pub fn is_fresh_estimate(quote: &Estimate, now: DateTime<Utc>) -> bool {
    if quote.market_day != day(now) {
        return false;
    }
    let Some(timestamp) = quote.timestamp.to_utc() else {
        return false;
    };
    if timestamp > now + chrono::Duration::seconds(120) {
        return false;
    }
    let minute = minutes_of_day(now);
    let moving_market = (570..=690).contains(&minute) || (780..=900).contains(&minute);
    let max_age = if moving_market {
        chrono::Duration::minutes(25)
    } else {
        chrono::Duration::hours(9)
    };
    now.signed_duration_since(timestamp) <= max_age
}

pub fn swift_now() -> SwiftDate {
    SwiftDate::now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Estimate;
    use chrono::TimeZone;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn at(day_text: &str, time_text: &str) -> DateTime<Utc> {
        timestamp(day_text, time_text).unwrap()
    }

    #[test]
    fn shanghai_day_crosses_utc_midnight() {
        let utc = Utc.with_ymd_and_hms(2026, 11, 25, 16, 30, 0).unwrap();
        assert_eq!(day(utc), "2026-11-26");
    }

    #[test]
    fn rejects_invalid_calendar_days() {
        assert!(timestamp("2026-02-30", "00:00").is_none());
        assert!(timestamp("2026-11-26", "24:00").is_none());
        assert!(timestamp("2026-11-26", "15:43:57").is_some());
    }

    #[test]
    fn poll_window_matches_swift() {
        assert!(can_poll_estimates(at("2026-11-26", "09:10")));
        assert!(can_poll_estimates(at("2026-11-26", "16:15")));
        assert!(!can_poll_estimates(at("2026-11-26", "09:09")));
        assert!(!can_poll_estimates(at("2026-11-28", "10:00")));
    }

    #[test]
    fn board_market_status_tracks_trading_sessions_and_close() {
        for time in ["09:30", "11:29", "13:00", "14:59"] {
            let date = at("2026-11-30", time);
            assert!(is_a_share_trading(date));
            assert!(!is_a_share_after_close(date));
        }
        for time in ["09:29", "11:30", "12:59"] {
            let date = at("2026-11-30", time);
            assert!(!is_a_share_trading(date));
            assert!(!is_a_share_after_close(date));
        }
        for time in ["15:00", "22:30"] {
            let date = at("2026-11-30", time);
            assert!(!is_a_share_trading(date));
            assert!(is_a_share_after_close(date));
        }
        for day in ["2026-11-28", "2026-10-07"] {
            assert!(!is_a_share_trading(at(day, "10:00")));
            assert!(!is_a_share_after_close(at(day, "22:30")));
        }
    }

    #[test]
    fn estimate_market_closure_distinguishes_non_trading_days() {
        assert_eq!(
            estimate_market_closure(at("2026-11-28", "10:00")),
            Some("weekend")
        );
        assert_eq!(
            estimate_market_closure(at("2026-10-07", "10:00")),
            Some("holiday")
        );
        assert_eq!(estimate_market_closure(at("2026-10-08", "08:00")), None);
    }

    #[test]
    fn latest_trading_day_skips_weekends_and_before_open() {
        assert_eq!(latest_trading_day(at("2026-11-29", "12:23")), "2026-11-27");
        assert_eq!(latest_trading_day(at("2026-11-30", "08:00")), "2026-11-27");
        assert_eq!(latest_trading_day(at("2026-11-30", "10:00")), "2026-11-30");
        assert_eq!(latest_trading_day(at("2026-10-07", "10:00")), "2026-09-30");
    }

    #[test]
    fn previous_trading_day_skips_weekends_and_holidays() {
        assert_eq!(
            previous_trading_day(at("2026-12-08", "14:00")),
            "2026-12-07"
        );
        assert_eq!(
            previous_trading_day(at("2026-12-07", "14:00")),
            "2026-12-04"
        );
        assert_eq!(
            previous_trading_day(at("2026-10-08", "14:00")),
            "2026-09-30"
        );
    }

    #[test]
    fn estimate_freshness_uses_market_hours() {
        let now = at("2026-11-26", "10:00");
        let fresh = Estimate {
            timestamp: SwiftDate::from_utc(now - chrono::Duration::minutes(10)),
            market_day: "2026-11-26".to_string(),
            base_day: Some("2026-11-25".to_string()),
            value: Decimal::from_str("1.6").unwrap(),
            percent: Decimal::from_str("-0.5").unwrap(),
        };
        assert!(is_fresh_estimate(&fresh, now));
        let stale = Estimate {
            timestamp: SwiftDate::from_utc(now - chrono::Duration::minutes(30)),
            ..fresh.clone()
        };
        assert!(!is_fresh_estimate(&stale, now));
    }

    #[test]
    fn expected_nav_day_tracks_close_and_qdii_lag() {
        // 周一 17:00：国内基金仍预期上周五净值；QDII 也至少预期上周五。
        assert_eq!(
            expected_published_nav_day(false, at("2026-12-14", "17:00")),
            "2026-12-11"
        );
        assert_eq!(
            expected_published_nav_day(true, at("2026-12-14", "17:00")),
            "2026-12-11"
        );

        // 国内基金 20:00 后预期当天净值；QDII 仍按上一交易日判断。
        assert_eq!(
            expected_published_nav_day(false, at("2026-12-14", "20:01")),
            "2026-12-14"
        );
        assert_eq!(
            expected_published_nav_day(true, at("2026-12-14", "20:01")),
            "2026-12-11"
        );

        // 周末和节假日不把休市日当成应发布日。
        assert_eq!(
            expected_published_nav_day(false, at("2026-12-19", "12:00")),
            "2026-12-18"
        );
        assert_eq!(
            expected_published_nav_day(false, at("2026-10-07", "22:00")),
            "2026-09-30"
        );
    }

    #[test]
    fn nav_cache_ttl_uses_confirmed_pending_and_backoff_windows() {
        // 已确认：12-11 净值在周一晚间是应得数据，缓存 4 小时。
        assert_eq!(
            nav_history_cache_seconds(true, Some("2026-12-11"), 0, at("2026-12-14", "20:01")),
            NAV_CONFIRMED_CACHE_SECONDS as f64
        );

        // 待发布：晚间从 5 分钟开始，连续未发布按 5/10/20/40 分钟退避。
        for (attempts, expected) in [(0, 5 * 60), (1, 10 * 60), (2, 20 * 60), (3, 40 * 60)] {
            assert_eq!(
                nav_history_cache_seconds(
                    true,
                    Some("2026-12-10"),
                    attempts,
                    at("2026-12-14", "17:00")
                ),
                expected as f64
            );
        }

        // 非晚间窗口：待发布检查间隔更长，避免凌晨和白天高频轮询。
        assert_eq!(
            nav_history_cache_seconds(true, Some("2026-12-10"), 0, at("2026-12-14", "10:00")),
            NAV_PENDING_OFF_WINDOW_SECONDS as f64
        );
    }
}
