use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, Utc};
use funddesk_core::sip::schedule_date_in_shanghai;
use funddesk_service::sip_holiday::ExchangeHolidaySyncOutcome;
use funddesk_service::sip_nav::SipNavAlert;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Notify};

use crate::sip_job::{SipFundBacklog, SipJobKey, SipQueueSnapshot};
use crate::sip_posting::{
    SipCandidatePostingOutcome, SipCompletionRecoveryOutcome, SipPostingEngine, SipPostingError,
    SipPostingRunCounts, SipPostingRunOptions, SipPostingRunReport,
};
use crate::sip_repo::{SipRepoError, SipRepository};
use crate::sip_scan::{SipScanError, SipScanIssueKind, SipScanReport, SipScheduleScanner};

pub(crate) const SIP_WORKER_DEFAULT_POLL_SECONDS: u64 = 15;
pub(crate) const SIP_WORKER_DEFAULT_IDLE_MAX_SECONDS: u64 = 300;
pub(crate) const SIP_WORKER_DEFAULT_WAITING_MAX_SECONDS: u64 = 300;
pub(crate) const SIP_WORKER_DEFAULT_BACKLOG_INTERVAL_SECONDS: u64 = 2;
pub(crate) const SIP_WORKER_DEFAULT_BACKLOG_MAX_SECONDS: u64 = 30;
pub(crate) const SIP_WORKER_DEFAULT_BACKLOG_THRESHOLD: u64 = 100;
pub(crate) const SIP_WORKER_DEFAULT_RETRY_BASE_SECONDS: u64 = 5;
pub(crate) const SIP_WORKER_DEFAULT_RETRY_MAX_SECONDS: u64 = 300;
pub(crate) const SIP_WORKER_DEFAULT_LEASE_TTL_SECONDS: i64 = 60;
pub(crate) const SIP_WORKER_DEFAULT_FUND_ALERT_AGE_SECONDS: i64 = 7 * 24 * 60 * 60;
pub(crate) const SIP_WORKER_DEFAULT_FUND_FAILURE_ROUNDS: u32 = 3;
pub(crate) const SIP_WORKER_DEFAULT_ALERT_COOLDOWN_SECONDS: i64 = 6 * 60 * 60;
pub(crate) const SIP_WORKER_DEFAULT_METRICS_INTERVAL_SECONDS: u64 = 60;
const SIP_RETENTION_CHECK_INTERVAL_SECONDS: i64 = 6 * 60 * 60;

pub(crate) trait SipClock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SystemSipClock;

impl SipClock for SystemSipClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

pub(crate) trait SipLogSink: Send + Sync {
    fn emit(&self, line: &str);
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StderrSipLogSink;

impl SipLogSink for StderrSipLogSink {
    fn emit(&self, line: &str) {
        eprintln!("{line}");
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipWorkerConfig {
    pub(crate) worker_id: String,
    pub(crate) poll_interval_seconds: u64,
    pub(crate) idle_max_seconds: u64,
    pub(crate) waiting_max_seconds: u64,
    pub(crate) backlog_interval_seconds: u64,
    pub(crate) backlog_max_seconds: u64,
    pub(crate) backlog_threshold: u64,
    pub(crate) retry_base_seconds: u64,
    pub(crate) retry_max_seconds: u64,
    pub(crate) lease_ttl_seconds: i64,
    pub(crate) fund_alert_age_seconds: i64,
    pub(crate) fund_failure_alert_rounds: u32,
    pub(crate) alert_cooldown_seconds: i64,
    pub(crate) metrics_interval_seconds: u64,
    pub(crate) max_consecutive_errors: u32,
    pub(crate) qdii_fund_codes: Vec<String>,
}

impl Default for SipWorkerConfig {
    fn default() -> Self {
        Self {
            worker_id: default_worker_id(),
            poll_interval_seconds: SIP_WORKER_DEFAULT_POLL_SECONDS,
            idle_max_seconds: SIP_WORKER_DEFAULT_IDLE_MAX_SECONDS,
            waiting_max_seconds: SIP_WORKER_DEFAULT_WAITING_MAX_SECONDS,
            backlog_interval_seconds: SIP_WORKER_DEFAULT_BACKLOG_INTERVAL_SECONDS,
            backlog_max_seconds: SIP_WORKER_DEFAULT_BACKLOG_MAX_SECONDS,
            backlog_threshold: SIP_WORKER_DEFAULT_BACKLOG_THRESHOLD,
            retry_base_seconds: SIP_WORKER_DEFAULT_RETRY_BASE_SECONDS,
            retry_max_seconds: SIP_WORKER_DEFAULT_RETRY_MAX_SECONDS,
            lease_ttl_seconds: SIP_WORKER_DEFAULT_LEASE_TTL_SECONDS,
            fund_alert_age_seconds: SIP_WORKER_DEFAULT_FUND_ALERT_AGE_SECONDS,
            fund_failure_alert_rounds: SIP_WORKER_DEFAULT_FUND_FAILURE_ROUNDS,
            alert_cooldown_seconds: SIP_WORKER_DEFAULT_ALERT_COOLDOWN_SECONDS,
            metrics_interval_seconds: SIP_WORKER_DEFAULT_METRICS_INTERVAL_SECONDS,
            max_consecutive_errors: 0,
            qdii_fund_codes: Vec::new(),
        }
    }
}

impl SipWorkerConfig {
    pub(crate) fn from_env() -> Self {
        let mut config = Self::default();
        if let Some(value) = env_string("FUNDDESK_SIP_WORKER_ID") {
            config.worker_id = value;
        }
        config.poll_interval_seconds = env_u64(
            "FUNDDESK_SIP_POLL_INTERVAL_SECONDS",
            config.poll_interval_seconds,
        );
        config.idle_max_seconds = env_u64("FUNDDESK_SIP_IDLE_MAX_SECONDS", config.idle_max_seconds);
        config.waiting_max_seconds = env_u64(
            "FUNDDESK_SIP_WAITING_MAX_SECONDS",
            config.waiting_max_seconds,
        );
        config.backlog_interval_seconds = env_u64(
            "FUNDDESK_SIP_BACKLOG_INTERVAL_SECONDS",
            config.backlog_interval_seconds,
        );
        config.backlog_max_seconds = env_u64(
            "FUNDDESK_SIP_BACKLOG_MAX_SECONDS",
            config.backlog_max_seconds,
        );
        config.backlog_threshold =
            env_u64("FUNDDESK_SIP_BACKLOG_THRESHOLD", config.backlog_threshold);
        config.retry_base_seconds =
            env_u64("FUNDDESK_SIP_RETRY_BASE_SECONDS", config.retry_base_seconds);
        config.retry_max_seconds =
            env_u64("FUNDDESK_SIP_RETRY_MAX_SECONDS", config.retry_max_seconds);
        config.lease_ttl_seconds =
            env_i64("FUNDDESK_SIP_LEASE_TTL_SECONDS", config.lease_ttl_seconds);
        config.fund_alert_age_seconds = env_i64(
            "FUNDDESK_SIP_FUND_ALERT_AGE_SECONDS",
            config.fund_alert_age_seconds,
        );
        config.fund_failure_alert_rounds = env_u32(
            "FUNDDESK_SIP_FUND_FAILURE_ROUNDS",
            config.fund_failure_alert_rounds,
        );
        config.alert_cooldown_seconds = env_i64(
            "FUNDDESK_SIP_ALERT_COOLDOWN_SECONDS",
            config.alert_cooldown_seconds,
        );
        config.metrics_interval_seconds = env_u64(
            "FUNDDESK_SIP_METRICS_INTERVAL_SECONDS",
            config.metrics_interval_seconds,
        );
        config.max_consecutive_errors = env_u32(
            "FUNDDESK_SIP_MAX_CONSECUTIVE_ERRORS",
            config.max_consecutive_errors,
        );
        if let Some(value) = env_string("FUNDDESK_SIP_QDII_FUND_CODES") {
            config.qdii_fund_codes = value
                .split(',')
                .map(str::trim)
                .filter(|code| !code.is_empty())
                .map(ToOwned::to_owned)
                .collect();
        }
        config.normalize()
    }

    pub(crate) fn normalize(mut self) -> Self {
        self.poll_interval_seconds = self.poll_interval_seconds.max(1);
        self.idle_max_seconds = self.idle_max_seconds.max(self.poll_interval_seconds);
        self.waiting_max_seconds = self.waiting_max_seconds.max(self.poll_interval_seconds);
        self.backlog_interval_seconds = self.backlog_interval_seconds.max(1);
        self.backlog_max_seconds = self.backlog_max_seconds.max(self.backlog_interval_seconds);
        self.backlog_threshold = self.backlog_threshold.max(1);
        self.retry_base_seconds = self.retry_base_seconds.max(1);
        self.retry_max_seconds = self.retry_max_seconds.max(self.retry_base_seconds);
        self.lease_ttl_seconds = self.lease_ttl_seconds.clamp(1, 3_600);
        self.fund_alert_age_seconds = self.fund_alert_age_seconds.max(0);
        self.fund_failure_alert_rounds = self.fund_failure_alert_rounds.max(1);
        self.alert_cooldown_seconds = self.alert_cooldown_seconds.max(0);
        if !valid_worker_id(&self.worker_id) {
            self.worker_id = default_worker_id();
        }
        self.qdii_fund_codes.sort();
        self.qdii_fund_codes.dedup();
        self
    }

    fn policy_view(&self) -> SipWorkerPolicyView {
        SipWorkerPolicyView {
            poll_interval_seconds: self.poll_interval_seconds,
            idle_max_seconds: self.idle_max_seconds,
            waiting_max_seconds: self.waiting_max_seconds,
            backlog_interval_seconds: self.backlog_interval_seconds,
            backlog_max_seconds: self.backlog_max_seconds,
            backlog_threshold: self.backlog_threshold,
            retry_base_seconds: self.retry_base_seconds,
            retry_max_seconds: self.retry_max_seconds,
            lease_ttl_seconds: self.lease_ttl_seconds,
            fund_alert_age_seconds: self.fund_alert_age_seconds,
            fund_failure_alert_rounds: self.fund_failure_alert_rounds,
            alert_cooldown_seconds: self.alert_cooldown_seconds,
            metrics_interval_seconds: self.metrics_interval_seconds,
            max_consecutive_errors: self.max_consecutive_errors,
            qdii_fund_count: self.qdii_fund_codes.len(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SipWorkerPolicyView {
    pub(crate) poll_interval_seconds: u64,
    pub(crate) idle_max_seconds: u64,
    pub(crate) waiting_max_seconds: u64,
    pub(crate) backlog_interval_seconds: u64,
    pub(crate) backlog_max_seconds: u64,
    pub(crate) backlog_threshold: u64,
    pub(crate) retry_base_seconds: u64,
    pub(crate) retry_max_seconds: u64,
    pub(crate) lease_ttl_seconds: i64,
    pub(crate) fund_alert_age_seconds: i64,
    pub(crate) fund_failure_alert_rounds: u32,
    pub(crate) alert_cooldown_seconds: i64,
    pub(crate) metrics_interval_seconds: u64,
    pub(crate) max_consecutive_errors: u32,
    pub(crate) qdii_fund_count: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct SipRoundScanView {
    pub(crate) accounts_scanned: usize,
    pub(crate) plans_scanned: usize,
    pub(crate) batches_created: usize,
    pub(crate) idempotent_hits: usize,
    pub(crate) nav_available: usize,
    pub(crate) waiting_for_nav: usize,
    pub(crate) waiting_for_confirmation: usize,
    pub(crate) retry_scheduled: usize,
    pub(crate) issues: usize,
    pub(crate) retryable_issues: usize,
}

impl From<&SipScanReport> for SipRoundScanView {
    fn from(report: &SipScanReport) -> Self {
        Self {
            accounts_scanned: report.counts.accounts_scanned,
            plans_scanned: report.counts.plans_scanned,
            batches_created: report.counts.batches_created,
            idempotent_hits: report.counts.idempotent_hits,
            nav_available: report.counts.nav_available,
            waiting_for_nav: report.counts.waiting_for_nav,
            waiting_for_confirmation: report.counts.waiting_for_confirmation,
            retry_scheduled: report.counts.retry_scheduled,
            issues: report.issues.len(),
            retryable_issues: report.issues.iter().filter(|issue| issue.retryable).count(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct SipRoundPostingView {
    pub(crate) candidates_considered: usize,
    pub(crate) applied: usize,
    pub(crate) already_applied: usize,
    pub(crate) finalized_batches: usize,
    pub(crate) not_claimed: usize,
    pub(crate) retry_scheduled: usize,
    pub(crate) lease_lost: usize,
    pub(crate) completion_pending: usize,
    pub(crate) recovery_pending: usize,
    pub(crate) rejected: usize,
    pub(crate) recovered_completions: usize,
    pub(crate) cache_warnings: usize,
}

impl From<&SipPostingRunCounts> for SipRoundPostingView {
    fn from(counts: &SipPostingRunCounts) -> Self {
        Self {
            candidates_considered: counts.candidates_considered,
            applied: counts.applied,
            already_applied: counts.already_applied,
            finalized_batches: counts.finalized_batches,
            not_claimed: counts.not_claimed,
            retry_scheduled: counts.retry_scheduled,
            lease_lost: counts.lease_lost,
            completion_pending: counts.completion_pending,
            recovery_pending: counts.recovery_pending,
            rejected: counts.rejected,
            recovered_completions: counts.recovered_completions,
            cache_warnings: counts.cache_warnings,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SipWorkerAlert {
    pub(crate) kind: String,
    pub(crate) fund_code: Option<String>,
    pub(crate) reason: String,
    pub(crate) waiting_jobs: u64,
    pub(crate) retry_jobs: u64,
    pub(crate) due_jobs: u64,
    pub(crate) backlog_jobs: u64,
    pub(crate) oldest_effective_date: Option<String>,
    pub(crate) age_seconds: Option<i64>,
    pub(crate) threshold: u64,
    pub(crate) emitted_at: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct SipWorkerMetrics {
    pub(crate) rounds_total: u64,
    pub(crate) successful_rounds_total: u64,
    pub(crate) errors_total: u64,
    pub(crate) scan_errors_total: u64,
    pub(crate) posting_errors_total: u64,
    pub(crate) monitoring_errors_total: u64,
    pub(crate) consecutive_errors: u32,
    pub(crate) scan_plans_total: u64,
    pub(crate) scan_batches_created_total: u64,
    pub(crate) scan_idempotent_hits_total: u64,
    pub(crate) scan_nav_available_total: u64,
    pub(crate) scan_waiting_total: u64,
    pub(crate) scan_retry_scheduled_total: u64,
    pub(crate) scan_issues_total: u64,
    pub(crate) scan_retryable_issues_total: u64,
    pub(crate) postings_applied_total: u64,
    pub(crate) postings_already_applied_total: u64,
    pub(crate) postings_idempotent_total: u64,
    pub(crate) postings_finalized_total: u64,
    pub(crate) postings_not_claimed_total: u64,
    pub(crate) postings_retry_scheduled_total: u64,
    pub(crate) postings_lease_lost_total: u64,
    pub(crate) postings_completion_pending_total: u64,
    pub(crate) postings_recovery_pending_total: u64,
    pub(crate) postings_rejected_total: u64,
    pub(crate) postings_cache_warnings_total: u64,
    pub(crate) recoveries_completed_total: u64,
    pub(crate) alerts_emitted_total: u64,
    pub(crate) alerts_suppressed_total: u64,
    pub(crate) detail_logs_suppressed_total: u64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SipRoundReport {
    pub(crate) as_of_date: String,
    pub(crate) duration_ms: u64,
    pub(crate) scan: SipRoundScanView,
    pub(crate) posting: SipRoundPostingView,
    pub(crate) queue: SipQueueSnapshot,
    pub(crate) alerts: Vec<SipWorkerAlert>,
    pub(crate) next_poll_delay_seconds: u64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SipWorkerHealth {
    pub(crate) worker_id: String,
    pub(crate) running: bool,
    pub(crate) now: String,
    pub(crate) started_at: Option<String>,
    pub(crate) metrics: SipWorkerMetrics,
    pub(crate) queue: SipQueueSnapshot,
    pub(crate) last_round: Option<SipRoundReport>,
    pub(crate) next_poll_delay_seconds: u64,
    pub(crate) active_alerts: Vec<SipWorkerAlert>,
    pub(crate) last_error: Option<String>,
    pub(crate) policy: SipWorkerPolicyView,
}

impl SipWorkerHealth {
    pub(crate) fn to_prometheus(&self) -> String {
        let mut output = String::new();
        let mut metric = |name: &str, value: i64| {
            output.push_str(name);
            output.push(' ');
            output.push_str(&value.to_string());
            output.push('\n');
        };
        metric("funddesk_sip_worker_up", 1);
        metric("funddesk_sip_worker_running", i64::from(self.running));
        let m = &self.metrics;
        metric("funddesk_sip_worker_rounds_total", m.rounds_total as i64);
        metric(
            "funddesk_sip_worker_rounds_success_total",
            m.successful_rounds_total as i64,
        );
        metric("funddesk_sip_worker_errors_total", m.errors_total as i64);
        metric(
            "funddesk_sip_worker_scan_errors_total",
            m.scan_errors_total as i64,
        );
        metric(
            "funddesk_sip_worker_posting_errors_total",
            m.posting_errors_total as i64,
        );
        metric(
            "funddesk_sip_worker_consecutive_errors",
            i64::from(m.consecutive_errors),
        );
        metric(
            "funddesk_sip_worker_next_poll_delay_seconds",
            self.next_poll_delay_seconds as i64,
        );
        metric(
            "funddesk_sip_worker_detail_logs_suppressed_total",
            m.detail_logs_suppressed_total as i64,
        );
        let q = &self.queue;
        metric("funddesk_sip_queue_due_jobs", q.due_jobs as i64);
        metric("funddesk_sip_queue_backlog_jobs", q.backlog_jobs as i64);
        metric(
            "funddesk_sip_queue_pending_batches",
            q.pending_batches as i64,
        );
        metric("funddesk_sip_queue_waiting_jobs", q.waiting_jobs as i64);
        metric("funddesk_sip_queue_retry_jobs", q.retry_jobs as i64);
        metric("funddesk_sip_queue_leased_jobs", q.leased_jobs as i64);
        metric("funddesk_sip_queue_expired_leases", q.expired_leases as i64);
        metric(
            "funddesk_sip_oldest_waiting_batch_age_seconds",
            q.oldest_waiting_age_seconds.unwrap_or(-1),
        );
        metric(
            "funddesk_sip_oldest_waiting_batch_timestamp_seconds",
            date_timestamp(q.oldest_waiting_batch.as_deref()),
        );
        metric("funddesk_sip_plans_total", q.plans_scanned_total as i64);
        metric(
            "funddesk_sip_plans_with_scan_lag",
            q.plans_with_scan_lag as i64,
        );
        metric(
            "funddesk_sip_scan_cursor_min_timestamp_seconds",
            date_timestamp(q.scan_cursor_min.as_deref()),
        );
        metric(
            "funddesk_sip_scan_cursor_max_timestamp_seconds",
            date_timestamp(q.scan_cursor_max.as_deref()),
        );
        metric("funddesk_sip_scan_plans_total", m.scan_plans_total as i64);
        metric(
            "funddesk_sip_scan_batches_created_total",
            m.scan_batches_created_total as i64,
        );
        metric(
            "funddesk_sip_scan_nav_available_total",
            m.scan_nav_available_total as i64,
        );
        metric(
            "funddesk_sip_scan_waiting_total",
            m.scan_waiting_total as i64,
        );
        metric(
            "funddesk_sip_scan_retry_scheduled_total",
            m.scan_retry_scheduled_total as i64,
        );
        metric("funddesk_sip_scan_issues_total", m.scan_issues_total as i64);
        metric(
            "funddesk_sip_postings_applied_total",
            m.postings_applied_total as i64,
        );
        metric(
            "funddesk_sip_postings_idempotent_total",
            m.postings_idempotent_total as i64,
        );
        metric(
            "funddesk_sip_postings_already_applied_total",
            m.postings_already_applied_total as i64,
        );
        metric(
            "funddesk_sip_postings_retry_scheduled_total",
            m.postings_retry_scheduled_total as i64,
        );
        metric(
            "funddesk_sip_postings_lease_lost_total",
            m.postings_lease_lost_total as i64,
        );
        metric(
            "funddesk_sip_postings_completion_pending_total",
            m.postings_completion_pending_total as i64,
        );
        metric(
            "funddesk_sip_postings_recovery_pending_total",
            m.postings_recovery_pending_total as i64,
        );
        metric(
            "funddesk_sip_postings_rejected_total",
            m.postings_rejected_total as i64,
        );
        metric(
            "funddesk_sip_postings_not_claimed_total",
            m.postings_not_claimed_total as i64,
        );
        metric(
            "funddesk_sip_postings_finalized_total",
            m.postings_finalized_total as i64,
        );
        metric(
            "funddesk_sip_postings_cache_warnings_total",
            m.postings_cache_warnings_total as i64,
        );
        metric(
            "funddesk_sip_recoveries_completed_total",
            m.recoveries_completed_total as i64,
        );
        metric(
            "funddesk_sip_alerts_emitted_total",
            m.alerts_emitted_total as i64,
        );
        metric(
            "funddesk_sip_alerts_suppressed_total",
            m.alerts_suppressed_total as i64,
        );
        let mut active_by_kind: BTreeMap<&str, i64> = BTreeMap::new();
        for alert in &self.active_alerts {
            *active_by_kind.entry(alert.kind.as_str()).or_default() += 1;
        }
        for (kind, count) in active_by_kind {
            output.push_str("funddesk_sip_active_alerts{kind=\"");
            output.push_str(kind);
            output.push_str("\"} ");
            output.push_str(&count.to_string());
            output.push('\n');
        }
        output
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SipWorkerRunSummary {
    pub(crate) worker_id: String,
    pub(crate) rounds: u64,
    pub(crate) clean_shutdown: bool,
    pub(crate) consecutive_errors: u32,
    pub(crate) started_at: String,
    pub(crate) finished_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct SipWorkerResetSummary {
    pub(crate) worker_id: String,
    pub(crate) reset_at: String,
    pub(crate) reset_backoff: bool,
    pub(crate) reset_alerts: bool,
}

#[derive(Debug)]
pub(crate) enum SipWorkerError {
    Scan(SipScanError),
    Posting(SipPostingError),
    Repository(SipRepoError),
    RoundInProgress,
    Join(String),
    MaxConsecutiveErrors(u32),
}

impl std::fmt::Display for SipWorkerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scan(error) => error.fmt(formatter),
            Self::Posting(error) => error.fmt(formatter),
            Self::Repository(error) => error.fmt(formatter),
            Self::RoundInProgress => write!(formatter, "SIP worker round is already running"),
            Self::Join(message) => write!(formatter, "SIP worker task failed: {message}"),
            Self::MaxConsecutiveErrors(count) => {
                write!(formatter, "SIP worker exceeded {count} consecutive errors")
            }
        }
    }
}

impl std::error::Error for SipWorkerError {}

impl From<SipScanError> for SipWorkerError {
    fn from(error: SipScanError) -> Self {
        Self::Scan(error)
    }
}

impl From<SipPostingError> for SipWorkerError {
    fn from(error: SipPostingError) -> Self {
        Self::Posting(error)
    }
}

impl From<SipRepoError> for SipWorkerError {
    fn from(error: SipRepoError) -> Self {
        Self::Repository(error)
    }
}

#[derive(Default)]
struct SipWorkerState {
    metrics: SipWorkerMetrics,
    last_round: Option<SipRoundReport>,
    last_queue: SipQueueSnapshot,
    last_as_of_date: Option<NaiveDate>,
    next_poll_delay_seconds: u64,
    idle_streak: u32,
    waiting_streak: u32,
    backlog_static_streak: u32,
    retry_streak: u32,
    alert_last_emitted: HashMap<String, DateTime<Utc>>,
    active_alerts: Vec<SipWorkerAlert>,
    fund_issue_streaks: HashMap<String, u32>,
    detail_log_last_emitted: HashMap<String, DateTime<Utc>>,
    started_at: Option<DateTime<Utc>>,
    last_metrics_log_at: Option<DateTime<Utc>>,
    last_retention_at: Option<DateTime<Utc>>,
    last_error: Option<String>,
}

struct RoundGuard<'a>(&'a AtomicBool);

impl Drop for RoundGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct LeaseHeartbeat {
    stop: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}

pub(crate) struct SipWorker {
    scanner: SipScheduleScanner,
    posting: SipPostingEngine,
    repository: SipRepository,
    config: SipWorkerConfig,
    clock: Arc<dyn SipClock>,
    logs: Arc<dyn SipLogSink>,
    state: Mutex<SipWorkerState>,
    round_in_progress: AtomicBool,
    running: AtomicBool,
    wake: Notify,
}

impl SipWorker {
    pub(crate) fn new(
        scanner: SipScheduleScanner,
        posting: SipPostingEngine,
        repository: SipRepository,
        config: SipWorkerConfig,
        clock: Arc<dyn SipClock>,
        logs: Arc<dyn SipLogSink>,
    ) -> Self {
        Self {
            scanner,
            posting,
            repository,
            config: config.normalize(),
            clock,
            logs,
            state: Mutex::new(SipWorkerState::default()),
            round_in_progress: AtomicBool::new(false),
            running: AtomicBool::new(false),
            wake: Notify::new(),
        }
    }

    pub(crate) fn worker_id(&self) -> &str {
        &self.config.worker_id
    }

    pub(crate) async fn run_round(&self) -> Result<SipRoundReport, SipWorkerError> {
        if self
            .round_in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(SipWorkerError::RoundInProgress);
        }
        let _guard = RoundGuard(&self.round_in_progress);
        let called_at = Instant::now();
        let now = self.clock.now();
        let as_of_date = schedule_date_in_shanghai(now);
        {
            let mut state = self.lock_state();
            state.metrics.rounds_total += 1;
        }
        self.maybe_run_retention(now);
        self.ensure_holiday_calendar(as_of_date, now).await;

        let pre_queue = match self.repository.queue_snapshot(now, as_of_date) {
            Ok(queue) => Some(queue),
            Err(error) => {
                self.record_monitoring_error(now, "pre_queue_snapshot", &error.to_string());
                None
            }
        };

        let scan_report = match self.scanner.scan_once(now).await {
            Ok(report) => report,
            Err(error) => {
                self.record_round_error(now, "scan", &error.to_string());
                return Err(error.into());
            }
        };
        self.record_scan_report(&scan_report);
        self.log_scan_issues(&scan_report, now);
        self.update_fund_issue_streaks(&scan_report);

        let posting_options = SipPostingRunOptions {
            worker_id: self.config.worker_id.clone(),
            now,
            lease_ttl_seconds: self.config.lease_ttl_seconds,
        };
        let posting_report = match self
            .run_posting_with_heartbeat(&scan_report, &posting_options, now)
            .await
        {
            Ok(report) => report,
            Err(error) => {
                self.record_round_error(now, "posting", &error.to_string());
                return Err(error);
            }
        };
        self.record_posting_report(&posting_report);
        self.log_posting_report(&posting_report, now);

        let queue = match self.repository.queue_snapshot(now, as_of_date) {
            Ok(queue) => queue,
            Err(error) => {
                self.record_monitoring_error(now, "post_queue_snapshot", &error.to_string());
                pre_queue
                    .clone()
                    .unwrap_or_else(|| self.snapshot_last_queue())
            }
        };

        let nav_alerts = self.scanner.nav_metrics().alerts;
        let (alerts, next_delay) = {
            let mut state = self.lock_state();
            let conditions = alert_conditions(
                now,
                as_of_date,
                &self.config,
                &queue,
                pre_queue.as_ref(),
                &nav_alerts,
                &state.fund_issue_streaks,
            );
            let emitted = apply_alerts(&mut state, now, conditions, &self.config);
            let retryable_issues = scan_report
                .issues
                .iter()
                .filter(|issue| issue.retryable)
                .count()
                + scan_report.counts.retry_scheduled
                + posting_report.counts.retry_scheduled
                + posting_report.counts.lease_lost
                + posting_report.counts.completion_pending
                + posting_report.counts.recovery_pending;
            let progress = scan_report.counts.batches_created > 0
                || posting_report.counts.applied > 0
                || posting_report.counts.finalized_batches > 0
                || posting_report.counts.recovered_completions > 0;
            let has_backlog = queue.due_jobs > 0
                || queue.backlog_jobs >= self.config.backlog_threshold
                || !scan_report.candidates.is_empty()
                || posting_report.counts.candidates_considered > 0;
            let waiting_only = !has_backlog
                && retryable_issues == 0
                && (queue.waiting_jobs > 0
                    || scan_report.counts.waiting_for_nav > 0
                    || scan_report.counts.waiting_for_confirmation > 0);
            let delay = next_poll_delay(
                &self.config,
                &mut state,
                retryable_issues,
                progress,
                has_backlog,
                waiting_only,
            );
            state.metrics.consecutive_errors = 0;
            state.metrics.successful_rounds_total += 1;
            state.metrics.postings_idempotent_total = state
                .metrics
                .postings_already_applied_total
                .saturating_add(state.metrics.recoveries_completed_total);
            state.last_error = None;
            (emitted, delay)
        };
        for alert in &alerts {
            self.log_alert(alert, now);
        }

        let duration_ms = called_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        let report = SipRoundReport {
            as_of_date: as_of_date.format("%Y-%m-%d").to_string(),
            duration_ms,
            scan: SipRoundScanView::from(&scan_report),
            posting: SipRoundPostingView::from(&posting_report.counts),
            queue: queue.clone(),
            alerts,
            next_poll_delay_seconds: next_delay,
        };
        {
            let mut state = self.lock_state();
            state.last_round = Some(report.clone());
            state.last_queue = queue;
            state.last_as_of_date = Some(as_of_date);
            state.next_poll_delay_seconds = next_delay;
        }
        self.maybe_log_metrics(now);
        Ok(report)
    }

    async fn ensure_holiday_calendar(&self, today: NaiveDate, now: DateTime<Utc>) {
        for outcome in
            funddesk_service::sip_holiday::ensure_upcoming_exchange_holiday_calendars(today).await
        {
            match outcome {
                ExchangeHolidaySyncOutcome::Loaded(calendar) => self.log_json(
                    "sip_holiday_calendar_loaded",
                    json!({
                        "year": calendar.year,
                        "closed_dates": calendar.closed_dates.len(),
                        "source": calendar.source_name,
                        "source_url": calendar.source_url,
                    }),
                    now,
                ),
                ExchangeHolidaySyncOutcome::Failed { year, message } => self.log_json(
                    "sip_holiday_calendar_sync_failed",
                    json!({"year": year, "message": sanitize_log_text(&message)}),
                    now,
                ),
                ExchangeHolidaySyncOutcome::NotPublished { .. } => {}
            }
        }
    }

    fn maybe_run_retention(&self, now: DateTime<Utc>) {
        let due = {
            let mut state = self.lock_state();
            let due = state.last_retention_at.is_none_or(|last| {
                now >= last + ChronoDuration::seconds(SIP_RETENTION_CHECK_INTERVAL_SECONDS)
            });
            if due {
                state.last_retention_at = Some(now);
            }
            due
        };
        if !due {
            return;
        }
        let policy = crate::sip_retention::SipRetentionPolicy::from_env();
        if policy.terminal_job_days == 0 && policy.calendar_cache_days == 0 {
            return;
        }
        if let Err(error) = self.repository.purge_expired(now, policy) {
            self.record_monitoring_error(now, "retention", &error);
        }
    }

    pub(crate) fn health(&self) -> Result<SipWorkerHealth, SipWorkerError> {
        let now = self.clock.now();
        let as_of_date = schedule_date_in_shanghai(now);
        let queue = self.repository.queue_snapshot(now, as_of_date)?;
        let state = self.lock_state();
        Ok(SipWorkerHealth {
            worker_id: self.config.worker_id.clone(),
            running: self.running.load(Ordering::Acquire),
            now: rfc3339(now),
            started_at: state.started_at.map(rfc3339),
            metrics: state.metrics.clone(),
            queue,
            last_round: state.last_round.clone(),
            next_poll_delay_seconds: state.next_poll_delay_seconds,
            active_alerts: state.active_alerts.clone(),
            last_error: state.last_error.clone(),
            policy: self.config.policy_view(),
        })
    }

    pub(crate) fn backlog(&self) -> Result<SipQueueSnapshot, SipWorkerError> {
        let now = self.clock.now();
        let as_of_date = schedule_date_in_shanghai(now);
        Ok(self.repository.queue_snapshot(now, as_of_date)?)
    }

    pub(crate) fn metrics_text(&self) -> Result<String, SipWorkerError> {
        Ok(self.health()?.to_prometheus())
    }

    pub(crate) fn reset_runtime_state(&self) -> SipWorkerResetSummary {
        let now = self.clock.now();
        {
            let mut state = self.lock_state();
            state.metrics.consecutive_errors = 0;
            state.idle_streak = 0;
            state.waiting_streak = 0;
            state.backlog_static_streak = 0;
            state.retry_streak = 0;
            state.next_poll_delay_seconds = 0;
            state.alert_last_emitted.clear();
            state.active_alerts.clear();
            state.fund_issue_streaks.clear();
            state.detail_log_last_emitted.clear();
            state.last_error = None;
        }
        self.log_json(
            "sip_worker_runtime_reset",
            json!({"reset_backoff": true, "reset_alerts": true}),
            now,
        );
        self.wake.notify_one();
        SipWorkerResetSummary {
            worker_id: self.config.worker_id.clone(),
            reset_at: rfc3339(now),
            reset_backoff: true,
            reset_alerts: true,
        }
    }

    pub(crate) async fn run_until(
        self: &Arc<Self>,
        mut shutdown: watch::Receiver<bool>,
    ) -> Result<SipWorkerRunSummary, SipWorkerError> {
        let started_at = self.clock.now();
        self.running.store(true, Ordering::Release);
        let _running_guard = RunningGuard(&self.running);
        {
            let mut state = self.lock_state();
            state.started_at = Some(started_at);
        }
        self.log_json(
            "sip_worker_started",
            json!({"policy": self.config.policy_view()}),
            started_at,
        );

        let mut rounds = 0u64;
        let mut clean_shutdown = true;
        let error = loop {
            if *shutdown.borrow() {
                break None;
            }
            let result = self.run_round().await;
            rounds += 1;
            match result {
                Ok(report) => {
                    if self
                        .wait_for_next(&mut shutdown, report.next_poll_delay_seconds)
                        .await
                    {
                        break None;
                    }
                }
                Err(error) => {
                    let consecutive = self.lock_state().metrics.consecutive_errors;
                    let max = self.config.max_consecutive_errors;
                    if max > 0 && consecutive >= max {
                        self.log_json(
                            "sip_worker_exit_error",
                            json!({
                                "consecutive_errors": consecutive,
                                "message": sanitize_log_text(&error.to_string()),
                            }),
                            self.clock.now(),
                        );
                        clean_shutdown = false;
                        break Some(SipWorkerError::MaxConsecutiveErrors(max));
                    }
                    let delay = self.lock_state().next_poll_delay_seconds;
                    if self.wait_for_next(&mut shutdown, delay).await {
                        break None;
                    }
                }
            }
        };

        let finished_at = self.clock.now();
        self.log_json(
            "sip_worker_stopped",
            json!({"rounds": rounds, "clean_shutdown": clean_shutdown}),
            finished_at,
        );
        if let Some(error) = error {
            return Err(error);
        }
        Ok(SipWorkerRunSummary {
            worker_id: self.config.worker_id.clone(),
            rounds,
            clean_shutdown,
            consecutive_errors: self.lock_state().metrics.consecutive_errors,
            started_at: rfc3339(started_at),
            finished_at: rfc3339(finished_at),
        })
    }

    async fn wait_for_next(
        &self,
        shutdown: &mut watch::Receiver<bool>,
        delay_seconds: u64,
    ) -> bool {
        if *shutdown.borrow() {
            return true;
        }
        let delay = Duration::from_secs(delay_seconds.max(1));
        tokio::select! {
            _ = tokio::time::sleep(delay) => false,
            changed = shutdown.changed() => match changed {
                Ok(()) => *shutdown.borrow(),
                Err(_) => true,
            },
            _ = self.wake.notified() => false,
        }
    }

    async fn run_posting_with_heartbeat(
        &self,
        scan_report: &SipScanReport,
        options: &SipPostingRunOptions,
        now: DateTime<Utc>,
    ) -> Result<SipPostingRunReport, SipWorkerError> {
        let heartbeat = self.start_lease_heartbeat(now);
        let posting = self.posting.clone();
        let report = scan_report.clone();
        let options = options.clone();
        let result =
            tokio::task::spawn_blocking(move || posting.post_scan_report(&report, &options)).await;
        heartbeat.stop.notify_one();
        heartbeat.task.abort();
        let _ = heartbeat.task.await;
        match result {
            Ok(Ok(report)) => Ok(report),
            Ok(Err(error)) => Err(error.into()),
            Err(error) => Err(SipWorkerError::Join(error.to_string())),
        }
    }

    fn start_lease_heartbeat(&self, acquired_since: DateTime<Utc>) -> LeaseHeartbeat {
        let repository = self.repository.clone();
        let worker_id = self.config.worker_id.clone();
        let clock = self.clock.clone();
        let logs = self.logs.clone();
        let ttl = self.config.lease_ttl_seconds;
        let interval = Duration::from_secs(((ttl / 3).max(1)) as u64);
        let stop = Arc::new(Notify::new());
        let stop_signal = stop.clone();
        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(interval) => {
                        let heartbeat_now = clock.now();
                        if let Err(error) = repository.renew_worker_leases_since(
                            &worker_id,
                            acquired_since,
                            heartbeat_now,
                            ttl,
                        ) {
                            logs.emit(
                                &json!({
                                    "event": "sip_worker_lease_heartbeat_error",
                                    "worker_id": worker_id,
                                    "ts": rfc3339(heartbeat_now),
                                    "message": sanitize_log_text(&error.to_string()),
                                })
                                .to_string(),
                            );
                        }
                    }
                    _ = stop_signal.notified() => break,
                }
            }
        });
        LeaseHeartbeat { stop, task }
    }

    fn record_scan_report(&self, report: &SipScanReport) {
        let mut state = self.lock_state();
        let metrics = &mut state.metrics;
        metrics.scan_plans_total += report.counts.plans_scanned as u64;
        metrics.scan_batches_created_total += report.counts.batches_created as u64;
        metrics.scan_idempotent_hits_total += report.counts.idempotent_hits as u64;
        metrics.scan_nav_available_total += report.counts.nav_available as u64;
        metrics.scan_waiting_total +=
            (report.counts.waiting_for_nav + report.counts.waiting_for_confirmation) as u64;
        metrics.scan_retry_scheduled_total += report.counts.retry_scheduled as u64;
        metrics.scan_issues_total += report.issues.len() as u64;
        metrics.scan_retryable_issues_total +=
            report.issues.iter().filter(|issue| issue.retryable).count() as u64;
    }

    fn record_posting_report(&self, report: &SipPostingRunReport) {
        let mut state = self.lock_state();
        let metrics = &mut state.metrics;
        metrics.postings_applied_total += report.counts.applied as u64;
        metrics.postings_already_applied_total += report.counts.already_applied as u64;
        metrics.postings_finalized_total += report.counts.finalized_batches as u64;
        metrics.postings_not_claimed_total += report.counts.not_claimed as u64;
        metrics.postings_retry_scheduled_total += report.counts.retry_scheduled as u64;
        metrics.postings_lease_lost_total += report.counts.lease_lost as u64;
        metrics.postings_completion_pending_total += report.counts.completion_pending as u64;
        metrics.postings_recovery_pending_total += report.counts.recovery_pending as u64;
        metrics.postings_rejected_total += report.counts.rejected as u64;
        metrics.postings_cache_warnings_total += report.counts.cache_warnings as u64;
        metrics.recoveries_completed_total += report.counts.recovered_completions as u64;
        metrics.postings_idempotent_total = metrics
            .postings_already_applied_total
            .saturating_add(metrics.recoveries_completed_total);
    }

    fn record_round_error(&self, now: DateTime<Utc>, stage: &str, message: &str) {
        let sanitized = sanitize_log_text(message);
        let delay = {
            let mut state = self.lock_state();
            state.metrics.errors_total += 1;
            state.metrics.consecutive_errors = state.metrics.consecutive_errors.saturating_add(1);
            if stage == "scan" {
                state.metrics.scan_errors_total += 1;
            } else if stage == "posting" {
                state.metrics.posting_errors_total += 1;
            }
            state.last_error = Some(sanitized.clone());
            let streak = state.metrics.consecutive_errors;
            let delay = exponential_seconds(
                self.config.retry_base_seconds,
                self.config.retry_max_seconds,
                streak,
            );
            state.next_poll_delay_seconds = delay;
            delay
        };
        self.log_json(
            "sip_worker_round_error",
            json!({
                "stage": stage,
                "consecutive_errors": self.lock_state().metrics.consecutive_errors,
                "next_poll_delay_seconds": delay,
                "message": sanitized,
            }),
            now,
        );
    }

    fn record_monitoring_error(&self, now: DateTime<Utc>, stage: &str, message: &str) {
        let sanitized = sanitize_log_text(message);
        {
            let mut state = self.lock_state();
            state.metrics.monitoring_errors_total += 1;
            state.metrics.errors_total += 1;
            state.last_error = Some(sanitized.clone());
        }
        self.log_json(
            "sip_worker_monitoring_error",
            json!({"stage": stage, "message": sanitized}),
            now,
        );
    }

    fn update_fund_issue_streaks(&self, report: &SipScanReport) {
        let mut seen = HashSet::new();
        for issue in &report.issues {
            if !issue.retryable && !issue.fund_code.is_empty() {
                seen.insert(issue.fund_code.clone());
            }
        }
        let mut state = self.lock_state();
        for fund_code in &seen {
            *state
                .fund_issue_streaks
                .entry(fund_code.clone())
                .or_insert(0) += 1;
        }
        state
            .fund_issue_streaks
            .retain(|fund_code, _| seen.contains(fund_code));
    }

    fn log_scan_issues(&self, report: &SipScanReport, now: DateTime<Utc>) {
        for issue in &report.issues {
            let kind = scan_issue_kind_label(issue.kind);
            let key = format!(
                "scan:{}:{}:{}:{}",
                kind,
                short_hash(issue.user_id),
                short_hash(&issue.plan_id),
                issue.fund_code
            );
            if !self.allow_detail_log(&key, now) {
                continue;
            }
            self.log_json(
                "sip_worker_scan_issue",
                json!({
                    "kind": kind,
                    "retryable": issue.retryable,
                    "fund_code": issue.fund_code,
                    "user_ref": short_hash(issue.user_id),
                    "plan_ref": short_hash(&issue.plan_id),
                    "message": sanitize_log_text(&issue.message),
                }),
                now,
            );
        }
    }

    fn log_posting_report(&self, report: &SipPostingRunReport, now: DateTime<Utc>) {
        for record in &report.outcomes {
            let (label, message, cache_warning) = match &record.outcome {
                SipCandidatePostingOutcome::Completed { cache_warning, .. } => {
                    ("completed", None, cache_warning.clone())
                }
                SipCandidatePostingOutcome::Finalized { message, .. } => {
                    ("finalized", message.clone(), None)
                }
                SipCandidatePostingOutcome::NotClaimed { .. } => ("not_claimed", None, None),
                SipCandidatePostingOutcome::RetryScheduled { .. } => (
                    "retry_scheduled",
                    Some("job released for retry".to_string()),
                    None,
                ),
                SipCandidatePostingOutcome::LeaseLost { message } => {
                    ("lease_lost", Some(message.clone()), None)
                }
                SipCandidatePostingOutcome::CompletionPending {
                    message,
                    cache_warning,
                    ..
                } => (
                    "completion_pending",
                    Some(message.clone()),
                    cache_warning.clone(),
                ),
                SipCandidatePostingOutcome::RecoveryPending { message } => {
                    ("recovery_pending", Some(message.clone()), None)
                }
                SipCandidatePostingOutcome::Rejected { message, .. } => {
                    ("rejected", Some(message.clone()), None)
                }
            };
            let should_log = cache_warning.is_some()
                && matches!(
                    &record.outcome,
                    SipCandidatePostingOutcome::Completed { .. }
                )
                || matches!(
                    &record.outcome,
                    SipCandidatePostingOutcome::RetryScheduled { .. }
                        | SipCandidatePostingOutcome::LeaseLost { .. }
                        | SipCandidatePostingOutcome::CompletionPending { .. }
                        | SipCandidatePostingOutcome::RecoveryPending { .. }
                        | SipCandidatePostingOutcome::Rejected { .. }
                );
            if !should_log {
                continue;
            }
            let batch = batch_ref(&record.key);
            if !self.allow_detail_log(&format!("post:{}:{}", label, batch), now) {
                continue;
            }
            self.log_json(
                "sip_worker_job_issue",
                json!({
                    "outcome": label,
                    "batch_ref": batch,
                    "effective_date": record.key.effective_date.format("%Y-%m-%d").to_string(),
                    "message": message
                        .as_deref()
                        .map(sanitize_log_text)
                        .or_else(|| cache_warning.as_deref().map(sanitize_log_text)),
                }),
                now,
            );
        }
        for recovery in &report.recoveries {
            let (label, message) = match &recovery.outcome {
                SipCompletionRecoveryOutcome::Completed { .. } => ("completed", None),
                SipCompletionRecoveryOutcome::NotClaimed => ("not_claimed", None),
                SipCompletionRecoveryOutcome::LeaseLost { message } => {
                    ("lease_lost", Some(message.clone()))
                }
                SipCompletionRecoveryOutcome::CompletionPending { message } => {
                    ("completion_pending", Some(message.clone()))
                }
            };
            if matches!(recovery.outcome, SipCompletionRecoveryOutcome::NotClaimed) {
                continue;
            }
            let batch = batch_ref(&recovery.key);
            if !self.allow_detail_log(&format!("recovery:{}:{}", label, batch), now) {
                continue;
            }
            self.log_json(
                if label == "completed" {
                    "sip_worker_recovery_completed"
                } else {
                    "sip_worker_recovery_issue"
                },
                json!({
                    "outcome": label,
                    "batch_ref": batch,
                    "effective_date": recovery.key.effective_date.format("%Y-%m-%d").to_string(),
                    "message": message.as_deref().map(sanitize_log_text),
                }),
                now,
            );
        }
    }

    fn log_alert(&self, alert: &SipWorkerAlert, now: DateTime<Utc>) {
        self.log_json(
            "sip_worker_alert",
            json!({
                "kind": alert.kind,
                "fund_code": alert.fund_code,
                "reason": alert.reason,
                "waiting_jobs": alert.waiting_jobs,
                "retry_jobs": alert.retry_jobs,
                "due_jobs": alert.due_jobs,
                "backlog_jobs": alert.backlog_jobs,
                "oldest_effective_date": alert.oldest_effective_date,
                "age_seconds": alert.age_seconds,
                "threshold": alert.threshold,
            }),
            now,
        );
    }

    fn maybe_log_metrics(&self, now: DateTime<Utc>) {
        let interval = self.config.metrics_interval_seconds;
        if interval == 0 {
            return;
        }
        let should_log = {
            let mut state = self.lock_state();
            let due = state.last_metrics_log_at.is_none_or(|last| {
                now.signed_duration_since(last) >= ChronoDuration::seconds(interval as i64)
            });
            if due {
                state.last_metrics_log_at = Some(now);
            }
            due
        };
        if should_log {
            if let Ok(health) = self.health() {
                if let Ok(value) = serde_json::to_value(&health.metrics) {
                    self.log_json("sip_worker_metrics", value, now);
                }
            }
        }
    }

    fn allow_detail_log(&self, key: &str, now: DateTime<Utc>) -> bool {
        let cooldown = self.config.alert_cooldown_seconds;
        let mut state = self.lock_state();
        let suppressed = state
            .detail_log_last_emitted
            .get(key)
            .is_some_and(|last| *last + ChronoDuration::seconds(cooldown) > now);
        if suppressed {
            state.metrics.detail_logs_suppressed_total += 1;
            return false;
        }
        state.detail_log_last_emitted.insert(key.to_string(), now);
        true
    }

    fn snapshot_last_queue(&self) -> SipQueueSnapshot {
        self.lock_state().last_queue.clone()
    }

    fn log_json(&self, event: &str, fields: Value, now: DateTime<Utc>) {
        let mut value = match fields {
            Value::Object(map) => map,
            _ => serde_json::Map::new(),
        };
        value.insert("event".to_string(), Value::String(event.to_string()));
        value.insert(
            "worker_id".to_string(),
            Value::String(sanitize_log_text(&self.config.worker_id)),
        );
        value.insert("ts".to_string(), Value::String(rfc3339(now)));
        self.logs.emit(&Value::Object(value).to_string());
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, SipWorkerState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }
}

fn alert_conditions(
    now: DateTime<Utc>,
    as_of_date: NaiveDate,
    config: &SipWorkerConfig,
    queue: &SipQueueSnapshot,
    pre_queue: Option<&SipQueueSnapshot>,
    nav_alerts: &[SipNavAlert],
    fund_issue_streaks: &HashMap<String, u32>,
) -> Vec<SipWorkerAlert> {
    let emitted_at = rfc3339(now);
    let mut conditions = Vec::new();
    for fund in &queue.funds {
        if fund.waiting_jobs == 0 {
            continue;
        }
        if fund.oldest_waiting_age_seconds.unwrap_or(0) >= config.fund_alert_age_seconds {
            conditions.push(alert_from_fund(
                "long_waiting_nav",
                fund,
                "waiting_for_nav_age",
                config.fund_alert_age_seconds.max(0) as u64,
                &emitted_at,
            ));
        }
    }
    for (fund_code, streak) in fund_issue_streaks {
        if *streak < config.fund_failure_alert_rounds {
            continue;
        }
        let fallback = SipFundBacklog {
            fund_code: fund_code.clone(),
            ..SipFundBacklog::default()
        };
        let fund = queue
            .funds
            .iter()
            .find(|fund| fund.fund_code == *fund_code)
            .unwrap_or(&fallback);
        conditions.push(alert_from_fund(
            "fund_unavailable",
            fund,
            "non_retryable_scan_issue",
            u64::from(config.fund_failure_alert_rounds),
            &emitted_at,
        ));
    }
    let mut nav_by_fund: BTreeMap<&str, (usize, u32, String, Option<String>)> = BTreeMap::new();
    for alert in nav_alerts {
        let entry = nav_by_fund
            .entry(alert.fund_code.as_str())
            .or_insert_with(|| (0, 0, alert.reason.clone(), None));
        entry.0 += 1;
        entry.1 = entry.1.max(alert.consecutive_probes);
        let effective_date = alert.effective_date.format("%Y-%m-%d").to_string();
        if entry
            .3
            .as_deref()
            .is_none_or(|current| effective_date.as_str() < current)
        {
            entry.3 = Some(effective_date);
        }
    }
    for (fund_code, (alert_count, probes, reason, oldest)) in nav_by_fund {
        let fallback = SipFundBacklog {
            fund_code: fund_code.to_string(),
            ..SipFundBacklog::default()
        };
        let fund = queue
            .funds
            .iter()
            .find(|fund| fund.fund_code == fund_code)
            .unwrap_or(&fallback);
        let age_seconds = oldest
            .as_deref()
            .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
            .map(|date| (as_of_date - date).num_days().max(0).saturating_mul(86_400));
        conditions.push(SipWorkerAlert {
            kind: "fund_nav_probe_alert".to_string(),
            fund_code: Some(fund_code.to_string()),
            reason: format!("{reason}; alerts={alert_count}; probes={probes}"),
            waiting_jobs: fund.waiting_jobs,
            retry_jobs: fund.retry_jobs,
            due_jobs: fund.due_jobs,
            backlog_jobs: fund.ready_jobs.saturating_add(fund.retry_jobs),
            oldest_effective_date: oldest,
            age_seconds,
            threshold: u64::from(probes),
            emitted_at: emitted_at.clone(),
        });
    }
    let backlog = queue.backlog_jobs.max(queue.due_jobs).max(
        pre_queue
            .map(|pre| pre.backlog_jobs.max(pre.due_jobs))
            .unwrap_or(0),
    );
    if backlog >= config.backlog_threshold {
        conditions.push(SipWorkerAlert {
            kind: "queue_backlog".to_string(),
            fund_code: None,
            reason: "backlog_threshold".to_string(),
            waiting_jobs: queue.waiting_jobs,
            retry_jobs: queue.retry_jobs,
            due_jobs: queue
                .due_jobs
                .max(pre_queue.map(|pre| pre.due_jobs).unwrap_or(0)),
            backlog_jobs: backlog,
            oldest_effective_date: queue.oldest_pending_batch.clone(),
            age_seconds: queue.oldest_waiting_age_seconds,
            threshold: config.backlog_threshold,
            emitted_at,
        });
    }
    conditions
}

fn alert_from_fund(
    kind: &str,
    fund: &SipFundBacklog,
    reason: &str,
    threshold: u64,
    emitted_at: &str,
) -> SipWorkerAlert {
    SipWorkerAlert {
        kind: kind.to_string(),
        fund_code: Some(fund.fund_code.clone()),
        reason: reason.to_string(),
        waiting_jobs: fund.waiting_jobs,
        retry_jobs: fund.retry_jobs,
        due_jobs: fund.due_jobs,
        backlog_jobs: fund.ready_jobs.saturating_add(fund.retry_jobs),
        oldest_effective_date: fund
            .oldest_waiting_date
            .clone()
            .or_else(|| fund.oldest_pending_date.clone()),
        age_seconds: fund.oldest_waiting_age_seconds,
        threshold,
        emitted_at: emitted_at.to_string(),
    }
}

fn apply_alerts(
    state: &mut SipWorkerState,
    now: DateTime<Utc>,
    conditions: Vec<SipWorkerAlert>,
    config: &SipWorkerConfig,
) -> Vec<SipWorkerAlert> {
    let mut emitted = Vec::new();
    let cooldown = ChronoDuration::seconds(config.alert_cooldown_seconds);
    for alert in &conditions {
        let key = format!(
            "{}:{}",
            alert.kind,
            alert.fund_code.as_deref().unwrap_or("queue")
        );
        let suppressed = state
            .alert_last_emitted
            .get(&key)
            .is_some_and(|last| *last + cooldown > now);
        if suppressed {
            state.metrics.alerts_suppressed_total += 1;
        } else {
            state.metrics.alerts_emitted_total += 1;
            state.alert_last_emitted.insert(key, now);
            emitted.push(alert.clone());
        }
    }
    state.active_alerts = conditions;
    emitted
}

fn next_poll_delay(
    config: &SipWorkerConfig,
    state: &mut SipWorkerState,
    retryable_issues: usize,
    progress: bool,
    has_backlog: bool,
    waiting_only: bool,
) -> u64 {
    if retryable_issues > 0 {
        if progress {
            state.retry_streak = 0;
        } else {
            state.retry_streak = state.retry_streak.saturating_add(1);
        }
    } else {
        state.retry_streak = 0;
    }
    if has_backlog {
        state.backlog_static_streak = if progress {
            0
        } else {
            state.backlog_static_streak.saturating_add(1)
        };
        state.idle_streak = 0;
        state.waiting_streak = 0;
    } else {
        state.backlog_static_streak = 0;
        if waiting_only {
            state.waiting_streak = state.waiting_streak.saturating_add(1);
            state.idle_streak = 0;
        } else if retryable_issues > 0 {
            state.idle_streak = 0;
            state.waiting_streak = 0;
        } else {
            state.waiting_streak = 0;
            state.idle_streak = state.idle_streak.saturating_add(1);
        }
    }
    if retryable_issues > 0 && !progress {
        return exponential_seconds(
            config.retry_base_seconds,
            config.retry_max_seconds,
            state.retry_streak.max(1),
        );
    }
    if has_backlog {
        if progress {
            return config.backlog_interval_seconds;
        }
        return exponential_seconds(
            config.backlog_interval_seconds,
            config.backlog_max_seconds,
            state.backlog_static_streak.max(1),
        );
    }
    if waiting_only {
        return exponential_seconds(
            config.poll_interval_seconds,
            config.waiting_max_seconds,
            state.waiting_streak.max(1),
        );
    }
    if state.idle_streak > 0 {
        return exponential_seconds(
            config.poll_interval_seconds,
            config.idle_max_seconds,
            state.idle_streak,
        );
    }
    config.poll_interval_seconds
}

fn exponential_seconds(base: u64, max: u64, streak: u32) -> u64 {
    let exponent = streak.saturating_sub(1).min(20);
    base.saturating_mul(1u64 << exponent).min(max)
}

fn env_string(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn env_u64(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(value) => match value.trim().parse() {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!("SIP worker 配置 {name} 无效，使用默认值 {default}");
                default
            }
        },
        Err(_) => default,
    }
}

fn env_i64(name: &str, default: i64) -> i64 {
    match std::env::var(name) {
        Ok(value) => match value.trim().parse() {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!("SIP worker 配置 {name} 无效，使用默认值 {default}");
                default
            }
        },
        Err(_) => default,
    }
}

fn env_u32(name: &str, default: u32) -> u32 {
    match std::env::var(name) {
        Ok(value) => match value.trim().parse() {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!("SIP worker 配置 {name} 无效，使用默认值 {default}");
                default
            }
        },
        Err(_) => default,
    }
}

fn default_worker_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!(
        "sip-worker-{}-{:08x}",
        std::process::id(),
        (nanos & 0xffff_ffff) as u32
    )
}

fn valid_worker_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.bytes().all(|byte| byte.is_ascii_graphic())
}

fn scan_issue_kind_label(kind: SipScanIssueKind) -> &'static str {
    match kind {
        SipScanIssueKind::CalendarUnavailable => "calendar_unavailable",
        SipScanIssueKind::ScheduleUnavailable => "schedule_unavailable",
        SipScanIssueKind::PlanChanged => "plan_changed",
        SipScanIssueKind::Repository => "repository",
        SipScanIssueKind::NavigationResultMissing => "navigation_result_missing",
    }
}

fn batch_ref(key: &SipJobKey) -> String {
    format!(
        "u{}:p{}:{}",
        short_hash(key.user_id),
        short_hash(&key.plan_id),
        key.effective_date.format("%Y-%m-%d")
    )
}

fn short_hash<T: ToString>(value: T) -> String {
    let value = value.to_string();
    let digest = Sha256::digest(value.as_bytes());
    hex::encode(digest).chars().take(12).collect()
}

pub(crate) fn sanitize_log_text(input: &str) -> String {
    let mut text = input.replace(['\r', '\n'], " ");
    text = redact_bearer(&text);
    text = redact_segments(&text);
    text = redact_url_credentials(&text);
    text = redact_phone_numbers(&text);
    if text.chars().count() > 300 {
        text = text.chars().take(300).collect();
        text.push_str("...");
    }
    text
}

fn redact_bearer(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let Some(index) = lower.find("bearer ") else {
        return input.to_string();
    };
    let start = index + "bearer ".len();
    let rest = &input[start..];
    let end = rest
        .find(|character: char| character.is_whitespace())
        .unwrap_or(rest.len());
    format!("{}[redacted]{}", &input[..start], &rest[end..])
}

fn redact_segments(input: &str) -> String {
    const SENSITIVE_KEYS: &[&str] = &[
        "token=",
        "password=",
        "passwd=",
        "secret=",
        "cookie=",
        "authorization=",
    ];
    input
        .split_whitespace()
        .map(|segment| {
            let lower = segment.to_ascii_lowercase();
            if let Some(marker) = SENSITIVE_KEYS.iter().find(|key| lower.contains(**key)) {
                if let Some(position) = lower.find(marker) {
                    let value_start = position + marker.len();
                    return format!("{}[redacted]", &segment[..value_start]);
                }
            }
            segment.to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn redact_url_credentials(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(scheme) = rest.find("://") {
        output.push_str(&rest[..scheme + 3]);
        let after = &rest[scheme + 3..];
        let at = after
            .find('@')
            .filter(|at| !after[..*at].chars().any(char::is_whitespace));
        if let Some(at) = at {
            output.push_str("[redacted]@");
            rest = &after[at + 1..];
        } else {
            rest = after;
        }
    }
    output.push_str(rest);
    output
}

fn redact_phone_numbers(input: &str) -> String {
    let characters: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len());
    let mut index = 0;
    while index < characters.len() {
        if characters[index].is_ascii_digit() {
            let mut end = index;
            while end < characters.len() && characters[end].is_ascii_digit() {
                end += 1;
            }
            let digits: String = characters[index..end].iter().collect();
            if digits.len() == 11 && digits.starts_with('1') {
                output.push_str("[redacted-phone]");
            } else {
                output.push_str(&digits);
            }
            index = end;
        } else {
            output.push(characters[index]);
            index += 1;
        }
    }
    output
}

fn rfc3339(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn date_timestamp(value: Option<&str>) -> i64 {
    value
        .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|date| date.and_utc().timestamp())
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipWorkerCliMode {
    Run,
    Once,
    Status,
    Metrics,
}

pub(crate) async fn run_cli_if_requested(args: &[String]) -> Option<i32> {
    let mut mode = None;
    let mut duplicate = false;
    for (flag, candidate) in [
        ("--sip-worker", SipWorkerCliMode::Run),
        ("--sip-once", SipWorkerCliMode::Once),
        ("--sip-status", SipWorkerCliMode::Status),
        ("--sip-metrics", SipWorkerCliMode::Metrics),
    ] {
        if args.iter().any(|arg| arg == flag) && mode.replace(candidate).is_some() {
            duplicate = true;
        }
    }
    let mode = mode?;
    if duplicate {
        eprintln!("一次只能指定一个 SIP worker 运维模式参数");
        return Some(2);
    }
    Some(run_cli_mode(mode).await)
}

async fn run_cli_mode(mode: SipWorkerCliMode) -> i32 {
    let worker = match build_worker_from_env() {
        Ok(worker) => worker,
        Err(error) => {
            eprintln!("{}", sanitize_log_text(&error));
            return 2;
        }
    };
    match mode {
        SipWorkerCliMode::Run => {
            let shutdown = install_shutdown_channel().await;
            match worker.run_until(shutdown).await {
                Ok(summary) => {
                    println!(
                        "{}",
                        serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string())
                    );
                    0
                }
                Err(error) => {
                    eprintln!("{}", sanitize_log_text(&error.to_string()));
                    1
                }
            }
        }
        SipWorkerCliMode::Once => match worker.run_round().await {
            Ok(report) => {
                println!(
                    "{}",
                    serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string())
                );
                0
            }
            Err(error) => {
                eprintln!("{}", sanitize_log_text(&error.to_string()));
                1
            }
        },
        SipWorkerCliMode::Status => match worker.health() {
            Ok(health) => {
                println!(
                    "{}",
                    serde_json::to_string(&health).unwrap_or_else(|_| "{}".to_string())
                );
                0
            }
            Err(error) => {
                eprintln!("{}", sanitize_log_text(&error.to_string()));
                1
            }
        },
        SipWorkerCliMode::Metrics => match worker.metrics_text() {
            Ok(metrics) => {
                print!("{metrics}");
                0
            }
            Err(error) => {
                eprintln!("{}", sanitize_log_text(&error.to_string()));
                1
            }
        },
    }
}

fn build_worker_from_env() -> Result<Arc<SipWorker>, String> {
    let url = env_string("FUNDDESK_MYSQL_URL")
        .or_else(|| env_string("FUNDDSK_MYSQL_URL"))
        .ok_or_else(|| "未配置 FUNDDESK_MYSQL_URL".to_string())?;
    let options =
        mysql::Opts::from_url(&url).map_err(|error| format!("FUNDDESK_MYSQL_URL 无效：{error}"))?;
    let options = mysql::OptsBuilder::from_opts(options).pool_opts(
        mysql::PoolOpts::default()
            .with_constraints(mysql::PoolConstraints::new(2, 8).expect("valid pool")),
    );
    let pool = mysql::Pool::new(options).map_err(|error| format!("连接 MySQL 失败：{error}"))?;
    {
        let mut connection = pool
            .get_conn()
            .map_err(|error| format!("连接 MySQL 失败：{error}"))?;
        crate::sip_store::ensure_schema(&mut connection)?;
    }

    let config = SipWorkerConfig::from_env();
    let sources = funddesk_core::sources::Sources::from_json(include_str!(
        "../../../src-tauri/resources/data-sources.json"
    ))
    .map_err(|error| format!("内置数据源配置无效：{error}"))?;
    let market = funddesk_core::provider::MarketClient::with_sources(sources)
        .map_err(|error| format!("创建行情客户端失败：{error}"))?;
    let nav = funddesk_service::sip_nav::SipOfficialNavService::new(
        Arc::new(funddesk_service::sip_nav::MarketSipNavSource::new(market)),
        Arc::new(funddesk_service::sip_nav::ChinaExchangeCalendarSource::default()),
        Arc::new(crate::sip_nav_store::MySqlSipNavStore::new(pool.clone())),
    );
    let repository = SipRepository::new(pool);
    let qdii_codes: HashSet<String> = config.qdii_fund_codes.iter().cloned().collect();
    let policy: Arc<dyn crate::sip_scan::SipScanFundPolicy> =
        Arc::new(move |fund_code: &str| qdii_codes.contains(fund_code));
    let scanner = SipScheduleScanner::new(repository.clone(), nav, policy);
    let posting = SipPostingEngine::new(repository.clone());
    Ok(Arc::new(SipWorker::new(
        scanner,
        posting,
        repository,
        config,
        Arc::new(SystemSipClock),
        Arc::new(StderrSipLogSink),
    )))
}

async fn install_shutdown_channel() -> watch::Receiver<bool> {
    let (sender, receiver) = watch::channel(false);
    tokio::spawn(async move {
        wait_for_shutdown_signal().await;
        let _ = sender.send(true);
    });
    receiver
}

#[cfg(unix)]
async fn wait_for_shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut terminate = match signal(SignalKind::terminate()) {
        Ok(signal) => signal,
        Err(_) => {
            let _ = tokio::signal::ctrl_c().await;
            return;
        }
    };
    let mut interrupt = match signal(SignalKind::interrupt()) {
        Ok(signal) => signal,
        Err(_) => {
            let _ = tokio::signal::ctrl_c().await;
            return;
        }
    };
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
}

#[cfg(not(unix))]
async fn wait_for_shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod unit_tests {
    use super::{
        batch_ref, exponential_seconds, sanitize_log_text, SipWorkerConfig,
        SIP_WORKER_DEFAULT_LEASE_TTL_SECONDS,
    };
    use crate::sip_job::SipJobKey;
    use chrono::NaiveDate;

    #[test]
    fn config_normalizes_unsafe_intervals_and_validates_worker_id() {
        let config = SipWorkerConfig {
            worker_id: "bad worker id".to_string(),
            poll_interval_seconds: 0,
            idle_max_seconds: 0,
            waiting_max_seconds: 0,
            backlog_interval_seconds: 0,
            backlog_max_seconds: 0,
            backlog_threshold: 0,
            retry_base_seconds: 0,
            retry_max_seconds: 0,
            lease_ttl_seconds: 99_999,
            fund_alert_age_seconds: -1,
            fund_failure_alert_rounds: 0,
            alert_cooldown_seconds: -1,
            metrics_interval_seconds: 0,
            max_consecutive_errors: 0,
            qdii_fund_codes: vec!["b".into(), "a".into(), "a".into()],
        }
        .normalize();
        assert!(config.poll_interval_seconds >= 1);
        assert_eq!(config.lease_ttl_seconds, 3_600);
        assert!(config.worker_id.starts_with("sip-worker-"));
        assert_eq!(config.qdii_fund_codes, vec!["a", "b"]);
        assert_eq!(SIP_WORKER_DEFAULT_LEASE_TTL_SECONDS, 60);
    }

    #[test]
    fn exponential_backoff_is_bounded() {
        assert_eq!(exponential_seconds(5, 300, 1), 5);
        assert_eq!(exponential_seconds(5, 300, 2), 10);
        assert_eq!(exponential_seconds(5, 300, 99), 300);
    }

    #[test]
    fn log_sanitizer_removes_credentials_phones_and_url_passwords() {
        let url = ["mysql://user:", "pass123", "@db.local/funddesk"].concat();
        let input = format!("phone=13800138000 token=abc123 Bearer secret-value {url}");
        let sanitized = sanitize_log_text(&input);
        assert!(!sanitized.contains("13800138000"));
        assert!(!sanitized.contains("abc123"));
        assert!(!sanitized.contains("secret-value"));
        assert!(!sanitized.contains("pass123"));
        assert!(sanitized.contains("[redacted-phone]"));
        assert!(sanitized.contains("token=[redacted]"));
        assert!(sanitized.contains("[redacted]@db.local"));
    }

    #[test]
    fn batch_reference_hashes_user_and_plan_ids() {
        let batching = batch_ref(&SipJobKey {
            user_id: 42,
            plan_id: "plan-secret-token".to_string(),
            effective_date: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
        });
        assert!(batching.starts_with("u"));
        assert!(batching.contains(":p"));
        assert!(batching.ends_with(":2026-12-18"));
        assert!(!batching.contains("plan-secret-token"));
        assert!(!batching.contains("42"));
    }
}

#[cfg(test)]
#[path = "sip_worker_tests.rs"]
mod worker_tests;
