use chrono::{DateTime, NaiveDate, Utc};
use funddesk_core::sip::{SipBatchPosting, SipBatchStatus, SipManualBaseline};
use serde::Serialize;

pub(crate) const SIP_DEFAULT_LEASE_TTL_SECONDS: i64 = 60;
pub(crate) const SIP_MIN_LEASE_TTL_SECONDS: i64 = 1;
pub(crate) const SIP_MAX_LEASE_TTL_SECONDS: i64 = 3_600;
pub(crate) const SIP_NAV_WAIT_SECONDS: i64 = 60;
pub(crate) const SIP_RETRY_BASE_SECONDS: i64 = 5;
pub(crate) const SIP_RETRY_MAX_SECONDS: i64 = 3_600;
pub(crate) const SIP_MAX_RETRY_DELAY_SECONDS: i64 = 604_800;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipJobKey {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) effective_date: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipJobState {
    Ready,
    Leased,
    Waiting,
    RetryScheduled,
    Completed,
    Blocked,
    Cancelled,
}

impl SipJobState {
    pub(crate) fn as_sql(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Leased => "leased",
            Self::Waiting => "waiting",
            Self::RetryScheduled => "retry_scheduled",
            Self::Completed => "completed",
            Self::Blocked => "blocked",
            Self::Cancelled => "cancelled",
        }
    }

    pub(crate) fn from_sql(value: &str) -> Option<Self> {
        match value {
            "ready" => Some(Self::Ready),
            "leased" => Some(Self::Leased),
            "waiting" => Some(Self::Waiting),
            "retry_scheduled" => Some(Self::RetryScheduled),
            "completed" => Some(Self::Completed),
            "blocked" => Some(Self::Blocked),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipJobReason {
    WaitingForNav,
    RetryableExternal,
    RetryableDatabase,
    LeaseExpired,
    PermanentInput,
    PlanStopped,
    ManualHoldingConflict,
    CompletedSubmission,
    BatchClosed,
    ManualRetry,
}

impl SipJobReason {
    pub(crate) fn as_sql(self) -> &'static str {
        match self {
            Self::WaitingForNav => "waiting_for_nav",
            Self::RetryableExternal => "retryable_external",
            Self::RetryableDatabase => "retryable_database",
            Self::LeaseExpired => "lease_expired",
            Self::PermanentInput => "permanent_input",
            Self::PlanStopped => "plan_stopped",
            Self::ManualHoldingConflict => "manual_holding_conflict",
            Self::CompletedSubmission => "completed_submission",
            Self::BatchClosed => "batch_closed",
            Self::ManualRetry => "manual_retry",
        }
    }

    pub(crate) fn from_sql(value: &str) -> Option<Self> {
        match value {
            "waiting_for_nav" => Some(Self::WaitingForNav),
            "retryable_external" => Some(Self::RetryableExternal),
            "retryable_database" => Some(Self::RetryableDatabase),
            "lease_expired" => Some(Self::LeaseExpired),
            "permanent_input" => Some(Self::PermanentInput),
            "plan_stopped" => Some(Self::PlanStopped),
            "manual_holding_conflict" => Some(Self::ManualHoldingConflict),
            "completed_submission" => Some(Self::CompletedSubmission),
            "batch_closed" => Some(Self::BatchClosed),
            "manual_retry" => Some(Self::ManualRetry),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipJobDisposition {
    WaitingForNav,
    RetryableExternal,
    RetryableDatabase,
    PermanentInput,
    PlanStopped,
    ManualHoldingConflict,
    BatchClosed,
}

impl SipJobDisposition {
    pub(crate) fn reason(self) -> SipJobReason {
        match self {
            Self::WaitingForNav => SipJobReason::WaitingForNav,
            Self::RetryableExternal => SipJobReason::RetryableExternal,
            Self::RetryableDatabase => SipJobReason::RetryableDatabase,
            Self::PermanentInput => SipJobReason::PermanentInput,
            Self::PlanStopped => SipJobReason::PlanStopped,
            Self::ManualHoldingConflict => SipJobReason::ManualHoldingConflict,
            Self::BatchClosed => SipJobReason::BatchClosed,
        }
    }

    pub(crate) fn state(self) -> SipJobState {
        match self {
            Self::WaitingForNav => SipJobState::Waiting,
            Self::RetryableExternal | Self::RetryableDatabase | Self::ManualHoldingConflict => {
                SipJobState::RetryScheduled
            }
            Self::PermanentInput => SipJobState::Blocked,
            Self::PlanStopped | Self::BatchClosed => SipJobState::Cancelled,
        }
    }

    pub(crate) fn is_retry_due(self) -> bool {
        matches!(
            self,
            Self::WaitingForNav
                | Self::RetryableExternal
                | Self::RetryableDatabase
                | Self::ManualHoldingConflict
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipJobLease {
    pub(crate) key: SipJobKey,
    pub(crate) worker_id: String,
    pub(crate) token: u64,
    pub(crate) claimed_manual_baseline: SipManualBaseline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipClaimedJob {
    pub(crate) lease: SipJobLease,
    pub(crate) attempt: u32,
    pub(crate) lease_expires_at: DateTime<Utc>,
    pub(crate) batch_status: SipBatchStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipJobSnapshot {
    pub(crate) key: SipJobKey,
    pub(crate) state: SipJobState,
    pub(crate) reason: Option<SipJobReason>,
    pub(crate) attempts: u32,
    pub(crate) lease_owner: Option<String>,
    pub(crate) lease_token: u64,
    pub(crate) lease_expires_at: Option<DateTime<Utc>>,
    pub(crate) next_attempt_at: Option<DateTime<Utc>>,
    pub(crate) completed_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipClaimJobCommand {
    pub(crate) worker_id: String,
    pub(crate) now: DateTime<Utc>,
    pub(crate) lease_ttl_seconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipRenewJobCommand {
    pub(crate) lease: SipJobLease,
    pub(crate) now: DateTime<Utc>,
    pub(crate) lease_ttl_seconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipReleaseJobCommand {
    pub(crate) lease: SipJobLease,
    pub(crate) now: DateTime<Utc>,
    pub(crate) disposition: SipJobDisposition,
    pub(crate) retry_after_seconds: Option<i64>,
    pub(crate) message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipCompleteJobCommand {
    pub(crate) lease: SipJobLease,
    pub(crate) now: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipSubmitLeasedPostingCommand {
    pub(crate) lease: SipJobLease,
    pub(crate) posting: SipBatchPosting,
    pub(crate) now: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct SipFundBacklog {
    pub(crate) fund_code: String,
    pub(crate) pending_batches: u64,
    pub(crate) ready_jobs: u64,
    pub(crate) waiting_jobs: u64,
    pub(crate) retry_jobs: u64,
    pub(crate) leased_jobs: u64,
    pub(crate) due_jobs: u64,
    pub(crate) oldest_waiting_date: Option<String>,
    pub(crate) oldest_waiting_age_seconds: Option<i64>,
    pub(crate) oldest_pending_date: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct SipQueueSnapshot {
    pub(crate) total_jobs: u64,
    pub(crate) ready_jobs: u64,
    pub(crate) waiting_jobs: u64,
    pub(crate) retry_jobs: u64,
    pub(crate) leased_jobs: u64,
    pub(crate) expired_leases: u64,
    pub(crate) due_jobs: u64,
    pub(crate) backlog_jobs: u64,
    pub(crate) blocked_jobs: u64,
    pub(crate) cancelled_jobs: u64,
    pub(crate) completed_jobs: u64,
    pub(crate) pending_batches: u64,
    pub(crate) oldest_waiting_batch: Option<String>,
    pub(crate) oldest_waiting_age_seconds: Option<i64>,
    pub(crate) oldest_pending_batch: Option<String>,
    pub(crate) plans_scanned_total: u64,
    pub(crate) plans_with_scan_lag: u64,
    pub(crate) scan_cursor_min: Option<String>,
    pub(crate) scan_cursor_max: Option<String>,
    pub(crate) funds: Vec<SipFundBacklog>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipWorkerFaultPoint {
    BeforeBatchWrite,
    AfterBatchWriteBeforeCommit,
    AfterCommitBeforeJobCompletion,
}

impl SipWorkerFaultPoint {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::BeforeBatchWrite => "before_batch_write",
            Self::AfterBatchWriteBeforeCommit => "after_batch_write_before_commit",
            Self::AfterCommitBeforeJobCompletion => "after_commit_before_job_completion",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SipJobDisposition, SipJobReason, SipJobState};

    #[test]
    fn job_states_and_reasons_round_trip_and_dispositions_are_non_terminal_where_expected() {
        for state in [
            SipJobState::Ready,
            SipJobState::Leased,
            SipJobState::Waiting,
            SipJobState::RetryScheduled,
            SipJobState::Completed,
            SipJobState::Blocked,
            SipJobState::Cancelled,
        ] {
            assert_eq!(SipJobState::from_sql(state.as_sql()), Some(state));
        }
        for reason in [
            SipJobReason::WaitingForNav,
            SipJobReason::RetryableExternal,
            SipJobReason::RetryableDatabase,
            SipJobReason::LeaseExpired,
            SipJobReason::PermanentInput,
            SipJobReason::PlanStopped,
            SipJobReason::ManualHoldingConflict,
            SipJobReason::CompletedSubmission,
            SipJobReason::BatchClosed,
        ] {
            assert_eq!(SipJobReason::from_sql(reason.as_sql()), Some(reason));
        }
        assert_eq!(
            SipJobDisposition::WaitingForNav.state(),
            SipJobState::Waiting
        );
        for disposition in [
            SipJobDisposition::RetryableExternal,
            SipJobDisposition::RetryableDatabase,
            SipJobDisposition::ManualHoldingConflict,
        ] {
            assert_eq!(disposition.state(), SipJobState::RetryScheduled);
        }
        assert_eq!(
            SipJobDisposition::PermanentInput.state(),
            SipJobState::Blocked
        );
        assert_eq!(
            SipJobDisposition::PlanStopped.state(),
            SipJobState::Cancelled
        );
        assert_eq!(
            SipJobDisposition::BatchClosed.state(),
            SipJobState::Cancelled
        );
    }
}
