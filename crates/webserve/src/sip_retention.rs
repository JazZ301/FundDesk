use chrono::{DateTime, Duration, Utc};
use mysql::prelude::Queryable;
use mysql::{Pool, TxOpts};
use serde::Serialize;

pub(crate) const SIP_TERMINAL_JOB_RETENTION_DAYS_ENV: &str =
    "FUNDDESK_SIP_TERMINAL_JOB_RETENTION_DAYS";
pub(crate) const SIP_CALENDAR_CACHE_RETENTION_DAYS_ENV: &str =
    "FUNDDESK_SIP_CALENDAR_CACHE_RETENTION_DAYS";
pub(crate) const SIP_DEFAULT_TERMINAL_JOB_RETENTION_DAYS: u32 = 180;
pub(crate) const SIP_DEFAULT_CALENDAR_CACHE_RETENTION_DAYS: u32 = 90;
const PURGE_BATCH_SIZE: u64 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SipRetentionPolicy {
    pub(crate) terminal_job_days: u32,
    pub(crate) calendar_cache_days: u32,
}

impl Default for SipRetentionPolicy {
    fn default() -> Self {
        Self {
            terminal_job_days: SIP_DEFAULT_TERMINAL_JOB_RETENTION_DAYS,
            calendar_cache_days: SIP_DEFAULT_CALENDAR_CACHE_RETENTION_DAYS,
        }
    }
}

impl SipRetentionPolicy {
    pub(crate) fn from_env() -> Self {
        Self {
            terminal_job_days: env_days(
                SIP_TERMINAL_JOB_RETENTION_DAYS_ENV,
                SIP_DEFAULT_TERMINAL_JOB_RETENTION_DAYS,
            ),
            calendar_cache_days: env_days(
                SIP_CALENDAR_CACHE_RETENTION_DAYS_ENV,
                SIP_DEFAULT_CALENDAR_CACHE_RETENTION_DAYS,
            ),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SipRetentionReport {
    pub(crate) terminal_jobs_deleted: u64,
    pub(crate) calendar_entries_deleted: u64,
}

pub(crate) fn purge_expired(
    pool: &Pool,
    now: DateTime<Utc>,
    policy: SipRetentionPolicy,
) -> Result<SipRetentionReport, String> {
    let jobs_cutoff = cutoff(now, policy.terminal_job_days);
    let calendar_cutoff = cutoff(now, policy.calendar_cache_days);
    if jobs_cutoff.is_none() && calendar_cutoff.is_none() {
        return Ok(SipRetentionReport::default());
    }

    let mut report = SipRetentionReport::default();
    if let Some(cutoff) = jobs_cutoff {
        loop {
            let mut transaction = pool
                .start_transaction(TxOpts::default())
                .map_err(|error| error.to_string())?;
            let result = transaction
                .exec_iter(
                    "DELETE FROM sip_batch_jobs \
                 WHERE state IN ('completed', 'cancelled') \
                   AND ((completed_at IS NOT NULL AND completed_at < ?) \
                        OR (completed_at IS NULL AND updated_at < ?)) \
                 ORDER BY state, completed_at, updated_at LIMIT ?",
                    (cutoff.as_str(), cutoff.as_str(), PURGE_BATCH_SIZE),
                )
                .map_err(|error| error.to_string())?;
            let deleted = result.affected_rows();
            drop(result);
            transaction.commit().map_err(|error| error.to_string())?;
            report.terminal_jobs_deleted += deleted;
            if deleted < PURGE_BATCH_SIZE {
                break;
            }
        }
    }
    if let Some(cutoff) = calendar_cutoff {
        let cutoff_date = cutoff.get(..10).unwrap_or(&cutoff);
        loop {
            let mut transaction = pool
                .start_transaction(TxOpts::default())
                .map_err(|error| error.to_string())?;
            let result = transaction
                .exec_iter(
                    "DELETE FROM sip_fund_calendar_cache \
                 WHERE (expires_at IS NOT NULL AND expires_at < ?) \
                    OR (expires_at IS NULL AND valid_through IS NOT NULL \
                        AND valid_through < ?) \
                 ORDER BY expires_at, valid_through LIMIT ?",
                    (cutoff.as_str(), cutoff_date, PURGE_BATCH_SIZE),
                )
                .map_err(|error| error.to_string())?;
            let deleted = result.affected_rows();
            drop(result);
            transaction.commit().map_err(|error| error.to_string())?;
            report.calendar_entries_deleted += deleted;
            if deleted < PURGE_BATCH_SIZE {
                break;
            }
        }
    }
    Ok(report)
}

fn cutoff(now: DateTime<Utc>, days: u32) -> Option<String> {
    if days == 0 {
        return None;
    }
    let cutoff = now - Duration::days(i64::from(days));
    Some(
        cutoff
            .naive_utc()
            .format("%Y-%m-%d %H:%M:%S%.3f")
            .to_string(),
    )
}

fn env_days(name: &str, default: u32) -> u32 {
    match std::env::var(name) {
        Ok(value) => match value.trim().parse::<u32>() {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!("SIP 数据保留配置 {name} 无效，使用默认值 {default} 天");
                default
            }
        },
        Err(_) => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_days_disables_only_that_retention_class() {
        let now = DateTime::parse_from_rfc3339("2026-12-18T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(cutoff(now, 0), None);
        assert_eq!(cutoff(now, 1).as_deref(), Some("2026-12-17 00:00:00.000"));
    }
}
