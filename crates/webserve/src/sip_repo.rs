use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, NaiveDateTime, Utc};
use funddesk_core::sip::{
    SipApplyOutcome, SipBatch, SipBatchKey, SipBatchPosting, SipBatchStatus, SipCalendar, SipError,
    SipHoldingProjection, SipHoldingState, SipManualBaseline, SipOccurrence, SipPlan,
    SipPlanOccurrence, SipPlanStatus, SipPlanVersion, SipSchedule, SipStatusChange,
};
use mysql::prelude::{FromValue, Queryable};
use mysql::{Pool, Row, Transaction, TxOpts};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use crate::sip_job::{
    SipClaimJobCommand, SipClaimedJob, SipCompleteJobCommand, SipFundBacklog, SipJobDisposition,
    SipJobKey, SipJobLease, SipJobReason, SipJobSnapshot, SipJobState, SipQueueSnapshot,
    SipReleaseJobCommand, SipRenewJobCommand, SipSubmitLeasedPostingCommand, SipWorkerFaultPoint,
    SIP_MAX_LEASE_TTL_SECONDS, SIP_MAX_RETRY_DELAY_SECONDS, SIP_MIN_LEASE_TTL_SECONDS,
    SIP_NAV_WAIT_SECONDS, SIP_RETRY_BASE_SECONDS, SIP_RETRY_MAX_SECONDS,
};
use crate::sip_retention::{SipRetentionPolicy, SipRetentionReport};
use crate::sip_store::SipBatchRecord;

const SIP_DB_POOL_WAIT_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipRepoError {
    NotFound,
    AlreadyExists,
    RevisionConflict {
        current_revision: u64,
    },
    BatchKeyConflict {
        plan_id: String,
        effective_date: NaiveDate,
    },
    ScanStateConflict {
        plan_id: String,
        current_revision: u64,
        current_confirmed_through: Option<NaiveDate>,
        current_schedule_scanned_through: Option<NaiveDate>,
    },
    InvalidInput(String),
    CorruptData(String),
    Domain(SipError),
    RetryableDatabase(String),
    Database(String),
    JobNotFound,
    JobLeaseLost,
    JobLeaseExpired,
    JobManualHoldingConflict,
    JobStateConflict(String),
    InjectedWorkerFault(SipWorkerFaultPoint),
    InjectedScanFault,
}

impl SipRepoError {
    pub(crate) fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RevisionConflict { .. }
                | Self::RetryableDatabase(_)
                | Self::ScanStateConflict { .. }
        )
    }
}

impl fmt::Display for SipRepoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "SIP resource not found"),
            Self::AlreadyExists => write!(formatter, "SIP plan already exists"),
            Self::RevisionConflict { current_revision } => write!(
                formatter,
                "plan revision changed; current revision is {current_revision}; reload and retry"
            ),
            Self::BatchKeyConflict {
                plan_id,
                effective_date,
            } => write!(
                formatter,
                "batch {plan_id} on {effective_date} already exists with different values"
            ),
            Self::ScanStateConflict {
                plan_id,
                current_revision,
                current_confirmed_through,
                current_schedule_scanned_through,
            } => write!(
                formatter,
                "plan {plan_id} changed during scan (revision {current_revision}, confirmed {current_confirmed_through:?}, scanned {current_schedule_scanned_through:?})"
            ),
            Self::InvalidInput(message) => write!(formatter, "{message}"),
            Self::CorruptData(message) => write!(formatter, "invalid SIP data: {message}"),
            Self::Domain(error) => error.fmt(formatter),
            Self::RetryableDatabase(message) => write!(formatter, "{message}"),
            Self::Database(message) => write!(formatter, "{message}"),
            Self::JobNotFound => write!(formatter, "SIP job not found"),
            Self::JobLeaseLost => {
                write!(formatter, "SIP job lease is no longer owned by this worker")
            }
            Self::JobLeaseExpired => write!(formatter, "SIP job lease has expired"),
            Self::JobManualHoldingConflict => {
                write!(
                    formatter,
                    "manual SIP holding changed after the job was claimed"
                )
            }
            Self::JobStateConflict(message) => write!(formatter, "{message}"),
            Self::InjectedWorkerFault(point) => {
                write!(formatter, "injected SIP worker fault at {}", point.as_str())
            }
            Self::InjectedScanFault => write!(formatter, "injected SIP scan fault"),
        }
    }
}

impl std::error::Error for SipRepoError {}

impl From<SipError> for SipRepoError {
    fn from(error: SipError) -> Self {
        Self::Domain(error)
    }
}

impl From<mysql::Error> for SipRepoError {
    fn from(error: mysql::Error) -> Self {
        let retryable = matches!(
            &error,
            mysql::Error::MySqlError(mysql_error)
                if mysql_error.code == 1205 || mysql_error.code == 1213
        ) || matches!(
            &error,
            mysql::Error::DriverError(mysql::DriverError::Timeout)
        );
        let message = error.to_string();
        if retryable {
            Self::RetryableDatabase(message)
        } else {
            Self::Database(message)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipCacheKey {
    Account { user_id: u64 },
}

pub(crate) trait SipCacheInvalidator: Send + Sync {
    fn invalidate(&self, key: &SipCacheKey) -> Result<(), String>;
}

struct NoopSipCacheInvalidator;

impl SipCacheInvalidator for NoopSipCacheInvalidator {
    fn invalidate(&self, _key: &SipCacheKey) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct SipRepository {
    pool: Pool,
    cache: Arc<dyn SipCacheInvalidator>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipWriteResult<T> {
    pub(crate) value: T,
    pub(crate) cache_warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CreateSipPlanCommand {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) initial_version: SipPlanVersion,
    /// 创建计划时若账号看板已有该基金持仓，用它建立手动底稿（水位 0）。
    ///
    /// 没有底稿时，云端看板该基金会在首期入账后被"仅定投批次"的投影整体覆盖，
    /// 用户原有持仓会消失；因此创建计划时默认把现有持仓作为底稿播种。
    pub(crate) seed_baseline: Option<SipManualBaseline>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviseSipPlanCommand {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) expected_revision: u64,
    pub(crate) new_version: SipPlanVersion,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChangeSipPlanStatusCommand {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) expected_revision: u64,
    pub(crate) status: SipPlanStatus,
    pub(crate) effective_from: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegisterSipBatchCommand {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) plan_occurrence: SipPlanOccurrence,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MarkSipBatchNotDebitedCommand {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) effective_date: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ApplySipPostingCommand {
    pub(crate) user_id: u64,
    pub(crate) key: SipBatchKey,
    pub(crate) posting: SipBatchPosting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetSipHoldingCommand {
    pub(crate) user_id: u64,
    pub(crate) fund_code: String,
    pub(crate) shares: Decimal,
    pub(crate) cost_basis: Option<Decimal>,
    pub(crate) submitted_watermark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanSnapshot {
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) revision: u64,
    pub(crate) confirmed_through: Option<NaiveDate>,
    pub(crate) schedule_scanned_through: Option<NaiveDate>,
    pub(crate) plan: SipPlan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipHoldingSnapshot {
    pub(crate) fund_code: String,
    pub(crate) manual: SipManualBaseline,
    pub(crate) projection: SipHoldingProjection,
    pub(crate) account_watermark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegisterSipBatchResult {
    pub(crate) status: SipBatchStatus,
    pub(crate) created: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MaterializeSipScanCommand {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) expected_revision: u64,
    pub(crate) expected_confirmed_through: Option<NaiveDate>,
    pub(crate) expected_schedule_scanned_through: Option<NaiveDate>,
    pub(crate) new_schedule_scanned_through: NaiveDate,
    pub(crate) occurrences: Vec<SipPlanOccurrence>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MaterializeSipScanResult {
    pub(crate) batch_results: Vec<RegisterSipBatchResult>,
    pub(crate) schedule_scanned_through: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPendingNavCandidate {
    pub(crate) fund_code: String,
    pub(crate) job: SipJobSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipClaimSpecificJobCommand {
    pub(crate) key: SipJobKey,
    pub(crate) worker_id: String,
    pub(crate) now: DateTime<Utc>,
    pub(crate) lease_ttl_seconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipArchivedNavSnapshot {
    pub(crate) fund_code: String,
    pub(crate) nav_date: NaiveDate,
    pub(crate) unit_nav: Decimal,
    pub(crate) source_name: String,
    pub(crate) source_ref: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPostingSnapshot {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) plan_version: u64,
    pub(crate) calendar_version: u64,
    pub(crate) occurrence: SipOccurrence,
    pub(crate) planned_amount: Decimal,
    pub(crate) planned_fee_rate: Decimal,
    pub(crate) status: SipBatchStatus,
    pub(crate) sequence: Option<u64>,
    pub(crate) posting: Option<SipBatchPosting>,
    pub(crate) archived_nav: Option<SipArchivedNavSnapshot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipScannedNavObservation {
    Ready,
    WaitingForNav {
        next_check_at: DateTime<Utc>,
    },
    RetryScheduled {
        reason: SipJobReason,
        next_check_at: DateTime<Utc>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordSipScannedNavCommand {
    pub(crate) key: SipJobKey,
    pub(crate) now: DateTime<Utc>,
    pub(crate) observation: SipScannedNavObservation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ApplySipPostingResult {
    pub(crate) outcome: SipApplyOutcome,
    pub(crate) projection: SipHoldingProjection,
    pub(crate) account_watermark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipLeasedPostingResult {
    pub(crate) posting: ApplySipPostingResult,
    pub(crate) job: SipJobSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MarkSipBatchNotDebitedResult {
    pub(crate) status: SipBatchStatus,
    pub(crate) projection: SipHoldingProjection,
    pub(crate) account_watermark: u64,
    pub(crate) changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetSipHoldingResult {
    pub(crate) manual: SipManualBaseline,
    pub(crate) projection: SipHoldingProjection,
    pub(crate) account_watermark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetSipTotalHoldingCommand {
    pub(crate) user_id: u64,
    pub(crate) fund_code: String,
    pub(crate) shares: Decimal,
    pub(crate) cost_basis: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetSipTotalHoldingResult {
    pub(crate) fund_code: String,
    pub(crate) changed: bool,
    pub(crate) settled_watermark: u64,
    pub(crate) previous_manual_watermark: u64,
    pub(crate) absorbed_applied_batches: u64,
    pub(crate) manual: SipManualBaseline,
    pub(crate) projection: SipHoldingProjection,
    pub(crate) account_watermark: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipFundProjection {
    pub(crate) fund_code: String,
    pub(crate) projection: SipHoldingProjection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanRecordView {
    pub(crate) snapshot: SipPlanSnapshot,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipLatestBatchSummary {
    pub(crate) effective_date: NaiveDate,
    pub(crate) status: SipBatchStatus,
    pub(crate) applied_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipBatchExplanationRecord {
    pub(crate) batch: SipBatchRecord,
    pub(crate) nav_source: Option<String>,
    pub(crate) holding_before: Option<SipHoldingProjection>,
    pub(crate) holding_after: Option<SipHoldingProjection>,
    pub(crate) absorbed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanBatchesPage {
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) batches: Vec<SipBatchExplanationRecord>,
    pub(crate) has_more: bool,
    pub(crate) holding: SipHoldingSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanBatchDetail {
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) batch: SipBatchExplanationRecord,
    pub(crate) holding: SipHoldingSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAccountAdminSummary {
    pub(crate) committed_watermark: u64,
    pub(crate) projection_revision: u64,
    pub(crate) updated_at: Option<String>,
    pub(crate) applied_batches: u64,
    pub(crate) pending_batches: u64,
    pub(crate) latest_applied_date: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAdminPlanBatchesPage {
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) batches: Vec<SipBatchExplanationRecord>,
    pub(crate) total: u64,
    pub(crate) applied_count: u64,
    pub(crate) pending_count: u64,
    pub(crate) skipped_count: u64,
    pub(crate) reversed_count: u64,
    pub(crate) holding: SipHoldingSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAdminJobRow {
    pub(crate) state: String,
    pub(crate) reason: Option<String>,
    pub(crate) attempts: u32,
    pub(crate) next_attempt_at: Option<DateTime<Utc>>,
    pub(crate) updated_at: Option<String>,
}

pub(crate) const SIP_MONITOR_HIGH_ATTEMPT_THRESHOLD: u32 = 10;
pub(crate) const SIP_MONITOR_LONG_WAIT_DAYS: i64 = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAdminOverviewSummary {
    pub(crate) total_jobs: u64,
    pub(crate) ready_jobs: u64,
    pub(crate) waiting_jobs: u64,
    pub(crate) retry_jobs: u64,
    pub(crate) leased_jobs: u64,
    pub(crate) expired_leases: u64,
    pub(crate) blocked_jobs: u64,
    pub(crate) cancelled_jobs: u64,
    pub(crate) completed_jobs: u64,
    pub(crate) pending_batches: u64,
    pub(crate) affected_users: u64,
    pub(crate) attention_jobs: u64,
    pub(crate) high_attempt_retry_jobs: u64,
    pub(crate) long_waiting_jobs: u64,
    pub(crate) oldest_waiting_date: Option<NaiveDate>,
    pub(crate) oldest_waiting_age_seconds: Option<i64>,
    pub(crate) max_active_attempts: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAdminJobListRow {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) effective_date: NaiveDate,
    pub(crate) scheduled_dates: Vec<String>,
    pub(crate) planned_amount: Decimal,
    pub(crate) planned_fee_rate: Decimal,
    pub(crate) batch_status: String,
    pub(crate) state: String,
    pub(crate) reason: Option<String>,
    pub(crate) attempts: u32,
    pub(crate) next_attempt_at: Option<DateTime<Utc>>,
    pub(crate) lease_expires_at: Option<DateTime<Utc>>,
    pub(crate) updated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAdminJobEventRow {
    pub(crate) id: u64,
    pub(crate) event: String,
    pub(crate) from_state: Option<String>,
    pub(crate) to_state: Option<String>,
    pub(crate) reason: Option<String>,
    pub(crate) attempt: Option<u32>,
    pub(crate) actor_type: String,
    pub(crate) actor: String,
    pub(crate) message: Option<String>,
    pub(crate) created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAdminJobEventPage {
    pub(crate) events: Vec<SipAdminJobEventRow>,
    pub(crate) total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipCalendarPreviewRecord {
    pub(crate) calendar: SipCalendar,
    pub(crate) valid_from: Option<NaiveDate>,
    pub(crate) valid_through: Option<NaiveDate>,
}

#[derive(Clone, Debug)]
struct PlanHeader {
    plan_id: String,
    fund_code: String,
    revision: u64,
    confirmed_through: Option<NaiveDate>,
    schedule_scanned_through: Option<NaiveDate>,
}

type SipJobSnapshotRow = (
    String,
    Option<String>,
    u32,
    Option<String>,
    u64,
    Option<String>,
    Option<String>,
    Option<String>,
);

type PendingNavCandidateRow = (
    u64,
    String,
    String,
    String,
    u64,
    String,
    Option<String>,
    u32,
    Option<String>,
    Option<String>,
    Option<String>,
);

type FundBacklogRow = (
    String,
    u64,
    u64,
    u64,
    u64,
    u64,
    u64,
    Option<String>,
    Option<String>,
);

type SpecificJobRow = (u64, String, u32, u64, Option<String>, Option<String>);

type PlanRecordListRow = (
    String,
    String,
    u64,
    Option<String>,
    Option<String>,
    String,
    String,
);
type PlanRecordHeaderRow = (String, u64, Option<String>, Option<String>, String, String);

impl SipRepository {
    pub(crate) fn new(pool: Pool) -> Self {
        Self::with_cache(pool, Arc::new(NoopSipCacheInvalidator))
    }

    pub(crate) fn with_cache(pool: Pool, cache: Arc<dyn SipCacheInvalidator>) -> Self {
        Self { pool, cache }
    }

    pub(crate) fn purge_expired(
        &self,
        now: DateTime<Utc>,
        policy: SipRetentionPolicy,
    ) -> Result<SipRetentionReport, String> {
        crate::sip_retention::purge_expired(&self.pool, now, policy)
    }

    pub(crate) fn create_plan(
        &self,
        command: &CreateSipPlanCommand,
    ) -> Result<SipWriteResult<SipPlanSnapshot>, SipRepoError> {
        validate_plan_id(&command.plan_id)?;
        validate_fund_code(&command.fund_code)?;
        let plan = SipPlan::new(command.initial_version.clone())?;
        let snapshot = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            lock_fund_plans(
                transaction,
                command.user_id,
                &command.fund_code,
            )?;
            let exists: Option<u8> = transaction.exec_first(
                "SELECT 1 FROM sip_plans WHERE user_id = ? AND plan_id = ? FOR UPDATE",
                (command.user_id, command.plan_id.as_str()),
            )?;
            if exists.is_some() {
                return Err(SipRepoError::AlreadyExists);
            }
            transaction.exec_drop(
                "INSERT INTO sip_plans \
                 (user_id, plan_id, fund_code, revision, confirmed_through, schedule_scanned_through) \
                 VALUES (?, ?, ?, 1, NULL, NULL)",
                (
                    command.user_id,
                    command.plan_id.as_str(),
                    command.fund_code.as_str(),
                ),
            )?;
            for version in &plan.versions {
                insert_plan_version(
                    transaction,
                    command.user_id,
                    &command.plan_id,
                    version,
                )?;
            }
            if let Some(baseline) = command.seed_baseline.as_ref() {
                seed_manual_baseline_if_unmanaged(
                    transaction,
                    command.user_id,
                    &command.fund_code,
                    baseline,
                )?;
            }
            Ok(SipPlanSnapshot {
                plan_id: command.plan_id.clone(),
                fund_code: command.fund_code.clone(),
                revision: 1,
                confirmed_through: None,
                schedule_scanned_through: None,
                plan,
            })
        })?;
        Ok(self.after_write(snapshot, command.user_id))
    }

    pub(crate) fn revise_plan(
        &self,
        command: &ReviseSipPlanCommand,
    ) -> Result<SipWriteResult<SipPlanSnapshot>, SipRepoError> {
        validate_plan_id(&command.plan_id)?;
        let snapshot = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            let header = lock_plan(transaction, command.user_id, &command.plan_id)?;
            ensure_revision(&header, command.expected_revision)?;
            let current = load_plan_aggregate(transaction, command.user_id, &command.plan_id)?;
            let confirmed_through = header.confirmed_through.unwrap_or(NaiveDate::MIN);
            let updated =
                current.add_future_version(command.new_version.clone(), confirmed_through)?;
            let old_versions: BTreeMap<u64, &SipPlanVersion> = current
                .versions
                .iter()
                .map(|version| (version.version, version))
                .collect();
            let new_versions: BTreeMap<u64, &SipPlanVersion> = updated
                .versions
                .iter()
                .map(|version| (version.version, version))
                .collect();
            for old in &current.versions {
                if new_versions.get(&old.version) != Some(&old) {
                    transaction.exec_drop(
                        "DELETE FROM sip_plan_versions \
                         WHERE user_id = ? AND plan_id = ? AND version = ?",
                        (command.user_id, command.plan_id.as_str(), old.version),
                    )?;
                }
            }
            for new in &updated.versions {
                if old_versions.get(&new.version) != Some(&new) {
                    insert_plan_version(transaction, command.user_id, &command.plan_id, new)?;
                }
            }
            let revision = command
                .expected_revision
                .checked_add(1)
                .ok_or_else(|| SipRepoError::CorruptData("plan revision overflow".to_string()))?;
            update_plan_revision(
                transaction,
                command.user_id,
                &command.plan_id,
                command.expected_revision,
                revision,
            )?;
            Ok(snapshot_with_revision(header, revision, updated))
        })?;
        Ok(self.after_write(snapshot, command.user_id))
    }

    pub(crate) fn change_status(
        &self,
        command: &ChangeSipPlanStatusCommand,
    ) -> Result<SipWriteResult<SipPlanSnapshot>, SipRepoError> {
        validate_plan_id(&command.plan_id)?;
        let snapshot = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            let header = lock_plan(transaction, command.user_id, &command.plan_id)?;
            ensure_revision(&header, command.expected_revision)?;
            let current = load_plan_aggregate(transaction, command.user_id, &command.plan_id)?;
            let confirmed_through = header.confirmed_through.unwrap_or(NaiveDate::MIN);
            let updated =
                current.change_status(command.status, command.effective_from, confirmed_through)?;
            let change = updated
                .status_changes
                .last()
                .ok_or_else(|| SipRepoError::CorruptData("missing status change".into()))?;
            transaction.exec_drop(
                "INSERT INTO sip_plan_status_changes \
                 (user_id, plan_id, effective_from, status) VALUES (?, ?, ?, ?)",
                (
                    command.user_id,
                    command.plan_id.as_str(),
                    format_date(change.effective_from),
                    plan_status_to_sql(change.status),
                ),
            )?;
            let revision = command
                .expected_revision
                .checked_add(1)
                .ok_or_else(|| SipRepoError::CorruptData("plan revision overflow".to_string()))?;
            update_plan_revision(
                transaction,
                command.user_id,
                &command.plan_id,
                command.expected_revision,
                revision,
            )?;
            Ok(snapshot_with_revision(header, revision, updated))
        })?;
        Ok(self.after_write(snapshot, command.user_id))
    }

    pub(crate) fn register_batch(
        &self,
        command: &RegisterSipBatchCommand,
    ) -> Result<SipWriteResult<RegisterSipBatchResult>, SipRepoError> {
        validate_plan_id(&command.plan_id)?;
        validate_occurrence(&command.plan_id, &command.plan_occurrence.occurrence)?;
        let (result, changed) = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            let mut header = lock_plan(transaction, command.user_id, &command.plan_id)?;
            register_batch_locked(transaction, command, &mut header)
        })?;
        if changed {
            Ok(self.after_write(result, command.user_id))
        } else {
            Ok(SipWriteResult {
                value: result,
                cache_warning: None,
            })
        }
    }

    pub(crate) fn list_schedule_scan_plan_keys(
        &self,
        as_of_date: NaiveDate,
    ) -> Result<Vec<(u64, String)>, SipRepoError> {
        self.transaction(|transaction| {
            let rows: Vec<(u64, String)> = transaction.exec(
                "SELECT user_id, plan_id FROM sip_plans \
                 WHERE schedule_scanned_through IS NULL OR schedule_scanned_through < ? \
                 ORDER BY user_id, plan_id",
                (format_date(as_of_date),),
            )?;
            Ok(rows)
        })
    }

    pub(crate) fn materialize_scan(
        &self,
        command: &MaterializeSipScanCommand,
    ) -> Result<SipWriteResult<MaterializeSipScanResult>, SipRepoError> {
        self.materialize_scan_with_hook(command, |_| Ok(()))
    }

    #[cfg(test)]
    pub(crate) fn materialize_scan_failing_before_commit(
        &self,
        command: &MaterializeSipScanCommand,
    ) -> Result<SipWriteResult<MaterializeSipScanResult>, SipRepoError> {
        self.materialize_scan_with_hook(command, |_| Err(SipRepoError::InjectedScanFault))
    }

    fn materialize_scan_with_hook<H>(
        &self,
        command: &MaterializeSipScanCommand,
        before_commit: H,
    ) -> Result<SipWriteResult<MaterializeSipScanResult>, SipRepoError>
    where
        H: FnOnce(&mut Transaction<'_>) -> Result<(), SipRepoError>,
    {
        validate_plan_id(&command.plan_id)?;
        for occurrence in &command.occurrences {
            validate_occurrence(&command.plan_id, &occurrence.occurrence)?;
        }
        if command
            .occurrences
            .windows(2)
            .any(|pair| pair[0].occurrence.effective_date > pair[1].occurrence.effective_date)
        {
            return Err(SipRepoError::InvalidInput(
                "scan occurrences must be ordered by effective date".to_string(),
            ));
        }

        let (result, any_created) = self.transaction_with_hook(
            |transaction| {
                lock_account(transaction, command.user_id)?;
                let mut header = lock_plan(transaction, command.user_id, &command.plan_id)?;
                if header.revision != command.expected_revision
                    || header.confirmed_through != command.expected_confirmed_through
                    || header.schedule_scanned_through != command.expected_schedule_scanned_through
                {
                    return Err(SipRepoError::ScanStateConflict {
                        plan_id: command.plan_id.clone(),
                        current_revision: header.revision,
                        current_confirmed_through: header.confirmed_through,
                        current_schedule_scanned_through: header.schedule_scanned_through,
                    });
                }

                let mut batch_results = Vec::with_capacity(command.occurrences.len());
                let mut any_created = false;
                for occurrence in &command.occurrences {
                    let register_command = RegisterSipBatchCommand {
                        user_id: command.user_id,
                        plan_id: command.plan_id.clone(),
                        plan_occurrence: occurrence.clone(),
                    };
                    let (result, created) =
                        register_batch_locked(transaction, &register_command, &mut header)?;
                    any_created |= created;
                    batch_results.push(result);
                }

                let final_cursor = [
                    header.schedule_scanned_through,
                    header.confirmed_through,
                    Some(command.new_schedule_scanned_through),
                ]
                .into_iter()
                .flatten()
                .max();
                if final_cursor != header.schedule_scanned_through {
                    let cursor = final_cursor.ok_or_else(|| {
                        SipRepoError::CorruptData("scan cursor missing".to_string())
                    })?;
                    transaction.exec_drop(
                        "UPDATE sip_plans SET schedule_scanned_through = ?, updated_at = NOW(3) \
                             WHERE user_id = ? AND plan_id = ?",
                        (
                            format_date(cursor),
                            command.user_id,
                            command.plan_id.as_str(),
                        ),
                    )?;
                }
                Ok((
                    MaterializeSipScanResult {
                        batch_results,
                        schedule_scanned_through: final_cursor,
                    },
                    any_created,
                ))
            },
            before_commit,
        )?;
        if any_created {
            Ok(self.after_write(result, command.user_id))
        } else {
            Ok(SipWriteResult {
                value: result,
                cache_warning: None,
            })
        }
    }

    pub(crate) fn list_pending_nav_candidates(
        &self,
        through_date: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Vec<SipPendingNavCandidate>, SipRepoError> {
        let through = format_date(through_date);
        let now = format_timestamp(now);
        self.transaction(|transaction| {
            let rows: Vec<PendingNavCandidateRow> = transaction.exec(
                "SELECT * FROM (\
                   SELECT b.user_id, b.plan_id, b.fund_code, \
                     DATE_FORMAT(b.effective_date, '%Y-%m-%d') AS effective_date, \
                     j.lease_token, j.state, j.reason, j.attempts, \
                     DATE_FORMAT(j.next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f') \
                       AS next_attempt_at, \
                     j.lease_owner, \
                     DATE_FORMAT(j.lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                       AS lease_expires_at \
                   FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
                   INNER JOIN sip_batches b \
                     ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                    AND b.effective_date = j.effective_date \
                   WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                     AND j.next_attempt_at IS NOT NULL \
                     AND b.status = 'pending' AND b.effective_date <= ? \
                   UNION ALL \
                   SELECT b.user_id, b.plan_id, b.fund_code, \
                     DATE_FORMAT(b.effective_date, '%Y-%m-%d') AS effective_date, \
                     j.lease_token, j.state, j.reason, j.attempts, \
                     DATE_FORMAT(j.next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f') \
                       AS next_attempt_at, \
                     j.lease_owner, \
                     DATE_FORMAT(j.lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                       AS lease_expires_at \
                   FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
                   INNER JOIN sip_batches b \
                     ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                    AND b.effective_date = j.effective_date \
                   WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                     AND j.next_attempt_at IS NULL \
                     AND b.status = 'pending' AND b.effective_date <= ? \
                   UNION ALL \
                   SELECT b.user_id, b.plan_id, b.fund_code, \
                     DATE_FORMAT(b.effective_date, '%Y-%m-%d') AS effective_date, \
                     j.lease_token, j.state, j.reason, j.attempts, \
                     DATE_FORMAT(j.next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f') \
                       AS next_attempt_at, \
                     j.lease_owner, \
                     DATE_FORMAT(j.lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                       AS lease_expires_at \
                   FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
                   INNER JOIN sip_batches b \
                     ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                    AND b.effective_date = j.effective_date \
                   WHERE j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                     AND j.lease_expires_at <= ? \
                     AND b.status = 'pending' AND b.effective_date <= ? \
                 ) due \
                 ORDER BY user_id, plan_id, effective_date",
                (
                    through.as_str(),
                    through.as_str(),
                    now.as_str(),
                    through.as_str(),
                ),
            )?;
            rows.into_iter()
                .map(
                    |(
                        user_id,
                        plan_id,
                        fund_code,
                        effective_date,
                        lease_token,
                        state,
                        reason,
                        attempts,
                        next_attempt_at,
                        lease_owner,
                        lease_expires_at,
                    )| {
                        let state = SipJobState::from_sql(&state).ok_or_else(|| {
                            SipRepoError::CorruptData(format!("unknown SIP job state {state}"))
                        })?;
                        let reason = reason
                            .as_deref()
                            .map(|value| {
                                SipJobReason::from_sql(value).ok_or_else(|| {
                                    SipRepoError::CorruptData(format!(
                                        "unknown SIP job reason {value}"
                                    ))
                                })
                            })
                            .transpose()?;
                        Ok(SipPendingNavCandidate {
                            fund_code,
                            job: SipJobSnapshot {
                                key: SipJobKey {
                                    user_id,
                                    plan_id,
                                    effective_date: parse_db_date(
                                        &effective_date,
                                        "pending effective_date",
                                    )?,
                                },
                                state,
                                reason,
                                attempts,
                                lease_owner,
                                lease_token,
                                lease_expires_at: parse_optional_timestamp(
                                    lease_expires_at,
                                    "lease_expires_at",
                                )?,
                                next_attempt_at: parse_optional_timestamp(
                                    next_attempt_at,
                                    "next_attempt_at",
                                )?,
                                completed_at: None,
                            },
                        })
                    },
                )
                .collect()
        })
    }

    pub(crate) fn record_scanned_nav_observation(
        &self,
        command: &RecordSipScannedNavCommand,
    ) -> Result<Option<SipJobSnapshot>, SipRepoError> {
        self.transaction(|transaction| {
            lock_account(transaction, command.key.user_id)?;
            let status: Option<String> = transaction.exec_first(
                "SELECT status FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ? FOR UPDATE",
                (
                    command.key.user_id,
                    command.key.plan_id.as_str(),
                    format_date(command.key.effective_date),
                ),
            )?;
            let status = status.ok_or(SipRepoError::NotFound)?;
            if batch_status_from_sql(&status)? != SipBatchStatus::Pending {
                return Ok(None);
            }

            let current = lock_job_snapshot(transaction, &command.key)?;
            let expired_lease = current.state == SipJobState::Leased
                && current
                    .lease_expires_at
                    .is_some_and(|expires| expires <= command.now);
            if !matches!(
                current.state,
                SipJobState::Ready | SipJobState::Waiting | SipJobState::RetryScheduled
            ) && !expired_lease
            {
                return Ok(None);
            }

            let (state, reason, next_attempt_at) = match command.observation {
                SipScannedNavObservation::Ready => (SipJobState::Ready, None, None),
                SipScannedNavObservation::WaitingForNav { next_check_at } => (
                    SipJobState::Waiting,
                    Some(SipJobReason::WaitingForNav),
                    Some(next_check_at),
                ),
                SipScannedNavObservation::RetryScheduled {
                    reason,
                    next_check_at,
                } => {
                    if !matches!(
                        reason,
                        SipJobReason::RetryableExternal | SipJobReason::RetryableDatabase
                    ) {
                        return Err(SipRepoError::InvalidInput(
                            "scan retry observation requires a retryable reason".to_string(),
                        ));
                    }
                    (
                        SipJobState::RetryScheduled,
                        Some(reason),
                        Some(next_check_at),
                    )
                }
            };
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET state = ?, reason = ?, next_attempt_at = ?, \
                 lease_owner = NULL, lease_acquired_at = NULL, lease_expires_at = NULL, \
                 completed_at = NULL, updated_at = ? \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
                   AND (state IN ('ready', 'waiting', 'retry_scheduled') \
                        OR (state = 'leased' AND lease_expires_at IS NOT NULL \
                            AND lease_expires_at <= ?))",
                (
                    state.as_sql(),
                    reason.map(SipJobReason::as_sql),
                    next_attempt_at.map(format_timestamp),
                    format_timestamp(command.now),
                    command.key.user_id,
                    command.key.plan_id.as_str(),
                    format_date(command.key.effective_date),
                    format_timestamp(command.now),
                ),
            )?;
            if current.state != state || current.reason != reason {
                let event = match state {
                    SipJobState::Ready => "nav_ready",
                    SipJobState::Waiting => "waiting_nav",
                    SipJobState::RetryScheduled => "nav_retry",
                    _ => "scan_updated",
                };
                insert_job_event(
                    transaction,
                    &command.key,
                    event,
                    Some(current.state),
                    Some(state),
                    reason.map(SipJobReason::as_sql),
                    Some(current.attempts),
                    "system",
                    "sip_scanner",
                    None,
                    command.now,
                )?;
            }
            load_job_snapshot(transaction, &command.key, false).map(Some)
        })
    }

    pub(crate) fn queue_snapshot(
        &self,
        now: DateTime<Utc>,
        as_of_date: NaiveDate,
    ) -> Result<SipQueueSnapshot, SipRepoError> {
        let now_sql = format_timestamp(now);
        let as_of_sql = format_date(as_of_date);
        self.transaction(|transaction| {
            let mut snapshot = SipQueueSnapshot::default();
            let state_rows: Vec<(String, u64)> = transaction.exec(
                "SELECT state, COUNT(*) FROM sip_batch_jobs GROUP BY state",
                (),
            )?;
            for (state, count) in state_rows {
                snapshot.total_jobs += count;
                match state.as_str() {
                    "ready" => snapshot.ready_jobs = count,
                    "waiting" => snapshot.waiting_jobs = count,
                    "retry_scheduled" => snapshot.retry_jobs = count,
                    "leased" => snapshot.leased_jobs = count,
                    "blocked" => snapshot.blocked_jobs = count,
                    "cancelled" => snapshot.cancelled_jobs = count,
                    "completed" => snapshot.completed_jobs = count,
                    _ => {}
                }
            }
            snapshot.expired_leases = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batch_jobs \
                 WHERE state = 'leased' AND lease_expires_at IS NOT NULL \
                   AND lease_expires_at <= ?",
                    (now_sql.as_str(),),
                )?
                .unwrap_or(0);
            snapshot.due_jobs = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batch_jobs \
                 WHERE ((state IN ('ready', 'waiting', 'retry_scheduled') \
                         AND (next_attempt_at IS NULL OR next_attempt_at <= ?)) \
                        OR (state = 'leased' AND lease_expires_at IS NOT NULL \
                            AND lease_expires_at <= ?))",
                    (now_sql.as_str(), now_sql.as_str()),
                )?
                .unwrap_or(0);
            snapshot.backlog_jobs = snapshot
                .ready_jobs
                .saturating_add(snapshot.retry_jobs)
                .saturating_add(snapshot.expired_leases)
                .max(snapshot.due_jobs);
            snapshot.pending_batches = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batches WHERE status = 'pending'",
                    (),
                )?
                .unwrap_or(0);

            let oldest_waiting: Option<Option<String>> = transaction.exec_first(
                "SELECT DATE_FORMAT(MIN(b.effective_date), '%Y-%m-%d') \
                 FROM sip_batches b \
                 INNER JOIN sip_batch_jobs j \
                   ON j.user_id = b.user_id AND j.plan_id = b.plan_id \
                  AND j.effective_date = b.effective_date \
                 WHERE b.status = 'pending' AND j.state = 'waiting'",
                (),
            )?;
            let oldest_waiting = oldest_waiting.flatten();
            snapshot.oldest_waiting_age_seconds =
                waiting_age_seconds(as_of_date, oldest_waiting.as_deref())?;
            snapshot.oldest_waiting_batch = oldest_waiting;
            let oldest_pending: Option<Option<String>> = transaction.exec_first(
                "SELECT DATE_FORMAT(MIN(effective_date), '%Y-%m-%d') \
                 FROM sip_batches WHERE status = 'pending'",
                (),
            )?;
            snapshot.oldest_pending_batch = oldest_pending.flatten();

            let (plans_total, cursor_min, cursor_max): (u64, Option<String>, Option<String>) =
                transaction
                    .exec_first(
                        "SELECT COUNT(*), \
                     DATE_FORMAT(MIN(schedule_scanned_through), '%Y-%m-%d'), \
                     DATE_FORMAT(MAX(schedule_scanned_through), '%Y-%m-%d') \
                     FROM sip_plans",
                        (),
                    )?
                    .unwrap_or((0, None, None));
            snapshot.plans_scanned_total = plans_total;
            snapshot.scan_cursor_min = cursor_min;
            snapshot.scan_cursor_max = cursor_max;
            snapshot.plans_with_scan_lag = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_plans \
                 WHERE schedule_scanned_through IS NULL \
                    OR schedule_scanned_through < ?",
                    (as_of_sql.as_str(),),
                )?
                .unwrap_or(0);

            let fund_rows: Vec<FundBacklogRow> = transaction.exec(
                "SELECT b.fund_code, COUNT(*), \
                 COUNT(CASE WHEN j.state = 'ready' THEN 1 END), \
                 COUNT(CASE WHEN j.state = 'waiting' THEN 1 END), \
                 COUNT(CASE WHEN j.state = 'retry_scheduled' THEN 1 END), \
                 COUNT(CASE WHEN j.state = 'leased' THEN 1 END), \
                 COUNT(CASE WHEN ((j.state IN ('ready', 'waiting', 'retry_scheduled') \
                                   AND (j.next_attempt_at IS NULL OR j.next_attempt_at <= ?)) \
                                  OR (j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                                      AND j.lease_expires_at <= ?)) THEN 1 END), \
                 DATE_FORMAT(MIN(CASE WHEN j.state = 'waiting' THEN b.effective_date END), \
                             '%Y-%m-%d'), \
                 DATE_FORMAT(MIN(b.effective_date), '%Y-%m-%d') \
                 FROM sip_batches b \
                 INNER JOIN sip_batch_jobs j \
                   ON j.user_id = b.user_id AND j.plan_id = b.plan_id \
                  AND j.effective_date = b.effective_date \
                 WHERE b.status = 'pending' \
                   AND j.state IN ('ready', 'waiting', 'retry_scheduled', 'leased') \
                 GROUP BY b.fund_code ORDER BY b.fund_code",
                (now_sql.as_str(), now_sql.as_str()),
            )?;
            snapshot.funds = fund_rows
                .into_iter()
                .map(
                    |(
                        fund_code,
                        pending_batches,
                        ready_jobs,
                        waiting_jobs,
                        retry_jobs,
                        leased_jobs,
                        due_jobs,
                        oldest_waiting_date,
                        oldest_pending_date,
                    )| {
                        Ok(SipFundBacklog {
                            fund_code,
                            pending_batches,
                            ready_jobs,
                            waiting_jobs,
                            retry_jobs,
                            leased_jobs,
                            due_jobs,
                            oldest_waiting_age_seconds: waiting_age_seconds(
                                as_of_date,
                                oldest_waiting_date.as_deref(),
                            )?,
                            oldest_waiting_date,
                            oldest_pending_date,
                        })
                    },
                )
                .collect::<Result<Vec<_>, SipRepoError>>()?;
            Ok(snapshot)
        })
    }

    pub(crate) fn mark_not_debited(
        &self,
        command: &MarkSipBatchNotDebitedCommand,
    ) -> Result<SipWriteResult<MarkSipBatchNotDebitedResult>, SipRepoError> {
        validate_plan_id(&command.plan_id)?;
        let (result, changed) = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            let header = lock_plan(transaction, command.user_id, &command.plan_id)?;
            let mut state =
                load_holding_state(transaction, command.user_id, &header.fund_code, true)?;
            let key = SipBatchKey {
                plan_id: command.plan_id.clone(),
                effective_date: command.effective_date,
            };
            let previous = state
                .batch(&key)
                .map(|batch| batch.status)
                .ok_or(SipRepoError::NotFound)?;
            let status = state.mark_not_debited(&key)?;
            let projection = state.projection()?;
            let account_watermark = state.current_watermark();
            let changed = status != previous;
            if changed {
                update_batch_status(transaction, command.user_id, &key, status)?;
                close_jobs_for_batch(transaction, command.user_id, &key)?;
                bump_projection_revision(transaction, command.user_id)?;
            }
            Ok((
                MarkSipBatchNotDebitedResult {
                    status,
                    projection,
                    account_watermark,
                    changed,
                },
                changed,
            ))
        })?;
        if changed {
            Ok(self.after_write(result, command.user_id))
        } else {
            Ok(SipWriteResult {
                value: result,
                cache_warning: None,
            })
        }
    }

    pub(crate) fn set_manual_holding(
        &self,
        command: &SetSipHoldingCommand,
    ) -> Result<SipWriteResult<SetSipHoldingResult>, SipRepoError> {
        validate_fund_code(&command.fund_code)?;
        let result = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            lock_fund_plans(transaction, command.user_id, &command.fund_code)?;
            let mut state =
                load_holding_state(transaction, command.user_id, &command.fund_code, true)?;
            state.set_manual_holding(
                command.shares,
                command.cost_basis,
                command.submitted_watermark,
            )?;
            let manual = state.manual_baseline().clone();
            let projection = state.projection()?;
            let account_watermark = state.current_watermark();
            upsert_manual_baseline(transaction, command.user_id, &command.fund_code, &manual)?;
            Ok(SetSipHoldingResult {
                manual,
                projection,
                account_watermark,
            })
        })?;
        Ok(self.after_write(result, command.user_id))
    }

    pub(crate) fn set_total_holding(
        &self,
        command: &SetSipTotalHoldingCommand,
    ) -> Result<SipWriteResult<SetSipTotalHoldingResult>, SipRepoError> {
        validate_fund_code(&command.fund_code)?;
        let (result, changed) = self.transaction(|transaction| {
            lock_account(transaction, command.user_id)?;
            lock_fund_plans(transaction, command.user_id, &command.fund_code)?;
            let mut state =
                load_holding_state(transaction, command.user_id, &command.fund_code, true)?;
            let previous_manual = state.manual_baseline().clone();
            let watermark = state.current_watermark();
            let absorbed_applied_batches = state
                .batches()
                .filter(|batch| {
                    batch.status == SipBatchStatus::Applied
                        && batch.sequence.is_some_and(|sequence| {
                            sequence > previous_manual.watermark && sequence <= watermark
                        })
                })
                .count() as u64;
            state.set_manual_holding(command.shares, command.cost_basis, watermark)?;
            let manual = state.manual_baseline().clone();
            let projection = state.projection()?;
            let changed = manual != previous_manual;
            if changed {
                upsert_manual_baseline(transaction, command.user_id, &command.fund_code, &manual)?;
            }
            Ok((
                SetSipTotalHoldingResult {
                    fund_code: command.fund_code.clone(),
                    changed,
                    settled_watermark: watermark,
                    previous_manual_watermark: previous_manual.watermark,
                    absorbed_applied_batches,
                    manual,
                    projection,
                    account_watermark: watermark,
                },
                changed,
            ))
        })?;
        if changed {
            Ok(self.after_write(result, command.user_id))
        } else {
            Ok(SipWriteResult {
                value: result,
                cache_warning: None,
            })
        }
    }

    pub(crate) fn account_projections(
        &self,
        user_id: u64,
    ) -> Result<Vec<SipFundProjection>, SipRepoError> {
        self.transaction(|transaction| account_projections_in_tx(transaction, user_id))
    }

    pub(crate) fn projection_revision(&self, user_id: u64) -> Result<u64, SipRepoError> {
        self.transaction(|transaction| {
            let revision: Option<u64> = transaction.exec_first(
                "SELECT projection_revision FROM sip_account_state WHERE user_id = ?",
                (user_id,),
            )?;
            Ok(revision.unwrap_or(0))
        })
    }

    pub(crate) fn apply_posting(
        &self,
        command: &ApplySipPostingCommand,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError> {
        self.apply_posting_with_hook(command, |_| Ok(()))
    }

    fn apply_posting_with_hook<F>(
        &self,
        command: &ApplySipPostingCommand,
        before_commit: F,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<(), SipRepoError>,
    {
        validate_plan_id(&command.key.plan_id)?;
        let (result, wrote) = self.transaction_with_hook(
            |transaction| {
                lock_account(transaction, command.user_id)?;
                let header = lock_plan(transaction, command.user_id, &command.key.plan_id)?;
                let mut state =
                    load_holding_state(transaction, command.user_id, &header.fund_code, true)?;
                if state.batch(&command.key).is_none() {
                    return Err(SipRepoError::NotFound);
                }
                apply_posting_in_locked_state(
                    transaction,
                    command.user_id,
                    &header,
                    &mut state,
                    &command.key,
                    &command.posting,
                )
            },
            before_commit,
        )?;
        if wrote {
            Ok(self.after_write(result, command.user_id))
        } else {
            Ok(SipWriteResult {
                value: result,
                cache_warning: None,
            })
        }
    }

    pub(crate) fn load_posting_snapshot(
        &self,
        user_id: u64,
        plan_id: &str,
        effective_date: NaiveDate,
        nav_date: NaiveDate,
    ) -> Result<SipPostingSnapshot, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| {
            let header = load_plan_header(transaction, user_id, plan_id, false)?;
            let records = load_fund_batches(transaction, user_id, &header.fund_code, false)?;
            let record = records
                .iter()
                .find(|record| {
                    record.plan_id == plan_id
                        && record.plan_occurrence.occurrence.effective_date == effective_date
                })
                .ok_or(SipRepoError::NotFound)?;
            validate_plan_version_terms(transaction, user_id, plan_id, &record.plan_occurrence)?;
            let nav_row: Option<(String, String, String)> = transaction.exec_first(
                "SELECT CAST(unit_nav AS CHAR), source_name, source_ref \
                 FROM sip_official_nav_archive WHERE fund_code = ? AND nav_date = ?",
                (record.fund_code.as_str(), format_date(nav_date)),
            )?;
            let archived_nav = nav_row
                .map(
                    |(unit_nav, source_name, source_ref)| -> Result<_, SipRepoError> {
                        Ok(SipArchivedNavSnapshot {
                            fund_code: record.fund_code.clone(),
                            nav_date,
                            unit_nav: parse_db_decimal(&unit_nav, "archived unit_nav")?,
                            source_name,
                            source_ref,
                        })
                    },
                )
                .transpose()?;
            Ok(SipPostingSnapshot {
                user_id,
                plan_id: plan_id.to_string(),
                fund_code: record.fund_code.clone(),
                plan_version: record.plan_occurrence.plan_version,
                calendar_version: record.plan_occurrence.occurrence.calendar_version,
                occurrence: record.plan_occurrence.occurrence.clone(),
                planned_amount: record.plan_occurrence.amount,
                planned_fee_rate: record.plan_occurrence.fee_rate,
                status: record.status,
                sequence: record.sequence,
                posting: record.posting.clone(),
                archived_nav,
            })
        })
    }

    pub(crate) fn list_recoverable_completed_job_keys(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<SipJobKey>, SipRepoError> {
        let now = format_timestamp(now);
        self.transaction(|transaction| {
            let rows: Vec<(u64, String, String)> = transaction.exec(
                "SELECT * FROM (\
                   SELECT j.user_id, j.plan_id, \
                     DATE_FORMAT(j.effective_date, '%Y-%m-%d') AS effective_date \
                   FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
                   INNER JOIN sip_batches b \
                     ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                    AND b.effective_date = j.effective_date \
                   WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                     AND j.next_attempt_at IS NULL \
                     AND b.status IN ('applied', 'reversed') \
                   UNION ALL \
                   SELECT j.user_id, j.plan_id, \
                     DATE_FORMAT(j.effective_date, '%Y-%m-%d') AS effective_date \
                   FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
                   INNER JOIN sip_batches b \
                     ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                    AND b.effective_date = j.effective_date \
                   WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                     AND j.next_attempt_at IS NOT NULL AND j.next_attempt_at <= ? \
                     AND b.status IN ('applied', 'reversed') \
                   UNION ALL \
                   SELECT j.user_id, j.plan_id, \
                     DATE_FORMAT(j.effective_date, '%Y-%m-%d') AS effective_date \
                   FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
                   INNER JOIN sip_batches b \
                     ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                    AND b.effective_date = j.effective_date \
                   WHERE j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                     AND j.lease_expires_at <= ? \
                     AND b.status IN ('applied', 'reversed') \
                 ) recovery \
                 ORDER BY user_id, effective_date, plan_id",
                (now.as_str(), now.as_str()),
            )?;
            rows.into_iter()
                .map(|(user_id, plan_id, effective_date)| {
                    Ok(SipJobKey {
                        user_id,
                        plan_id,
                        effective_date: parse_db_date(
                            &effective_date,
                            "recoverable job effective_date",
                        )?,
                    })
                })
                .collect()
        })
    }

    pub(crate) fn claim_job(
        &self,
        command: &SipClaimSpecificJobCommand,
    ) -> Result<Option<SipClaimedJob>, SipRepoError> {
        validate_worker_id(&command.worker_id)?;
        validate_lease_ttl(command.lease_ttl_seconds)?;
        let now = format_timestamp(command.now);
        let lease_expires_at = command
            .now
            .checked_add_signed(ChronoDuration::seconds(command.lease_ttl_seconds))
            .ok_or_else(|| SipRepoError::InvalidInput("lease expiry overflow".to_string()))?;
        let lease_expires_at_sql = format_timestamp(lease_expires_at);
        self.transaction(|transaction| {
            let row: Option<SpecificJobRow> = transaction.exec_first(
                "SELECT id, state, attempts, lease_token, \
                     DATE_FORMAT(next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                     DATE_FORMAT(lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                     FROM sip_batch_jobs \
                     WHERE user_id = ? AND plan_id = ? AND effective_date = ? FOR UPDATE",
                (
                    command.key.user_id,
                    command.key.plan_id.as_str(),
                    format_date(command.key.effective_date),
                ),
            )?;
            let Some((
                id,
                previous_state,
                attempts,
                token,
                next_attempt_at,
                stored_lease_expires_at,
            )) = row
            else {
                return Err(SipRepoError::JobNotFound);
            };
            let previous_state = SipJobState::from_sql(&previous_state).ok_or_else(|| {
                SipRepoError::CorruptData(format!("unknown SIP job state {previous_state}"))
            })?;
            let next_attempt_at = parse_optional_timestamp(next_attempt_at, "next_attempt_at")?;
            let current_lease_expires_at =
                parse_optional_timestamp(stored_lease_expires_at, "lease_expires_at")?;
            let claimable = match previous_state {
                SipJobState::Ready | SipJobState::Waiting | SipJobState::RetryScheduled => {
                    next_attempt_at.is_none_or(|next| next <= command.now)
                }
                SipJobState::Leased => {
                    current_lease_expires_at.is_some_and(|expires| expires <= command.now)
                }
                SipJobState::Completed | SipJobState::Blocked | SipJobState::Cancelled => false,
            };
            if !claimable {
                return Ok(None);
            }
            let attempts = attempts
                .checked_add(1)
                .ok_or_else(|| SipRepoError::CorruptData("SIP job attempt overflow".to_string()))?;
            let next_token = token.checked_add(1).ok_or_else(|| {
                SipRepoError::CorruptData("SIP job lease token overflow".to_string())
            })?;
            let reason = (previous_state == SipJobState::Leased)
                .then(|| SipJobReason::LeaseExpired.as_sql());
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET state = 'leased', reason = ?, attempts = ?, \
                 lease_owner = ?, lease_token = ?, lease_acquired_at = ?, \
                 lease_expires_at = ?, next_attempt_at = NULL, completed_at = NULL, \
                 updated_at = ? WHERE id = ?",
                (
                    reason,
                    attempts,
                    command.worker_id.as_str(),
                    next_token,
                    now.as_str(),
                    lease_expires_at_sql.as_str(),
                    now.as_str(),
                    id,
                ),
            )?;
            insert_job_event(
                transaction,
                &command.key,
                "claimed",
                Some(previous_state),
                Some(SipJobState::Leased),
                reason,
                Some(attempts),
                "worker",
                &command.worker_id,
                None,
                command.now,
            )?;
            let batch: Option<(String, String)> = transaction.exec_first(
                "SELECT fund_code, status FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
                (
                    command.key.user_id,
                    command.key.plan_id.as_str(),
                    format_date(command.key.effective_date),
                ),
            )?;
            let (fund_code, batch_status) = batch.ok_or_else(|| {
                SipRepoError::CorruptData("SIP job references a missing batch".to_string())
            })?;
            let claimed_manual_baseline =
                load_manual_baseline(transaction, command.key.user_id, &fund_code, false)?;
            Ok(Some(SipClaimedJob {
                lease: SipJobLease {
                    key: command.key.clone(),
                    worker_id: command.worker_id.clone(),
                    token: next_token,
                    claimed_manual_baseline,
                },
                attempt: attempts,
                lease_expires_at,
                batch_status: batch_status_from_sql(&batch_status)?,
            }))
        })
    }

    pub(crate) fn claim_next_job(
        &self,
        command: &SipClaimJobCommand,
    ) -> Result<Option<SipClaimedJob>, SipRepoError> {
        validate_worker_id(&command.worker_id)?;
        validate_lease_ttl(command.lease_ttl_seconds)?;
        let now = format_timestamp(command.now);
        let lease_expires_at = command
            .now
            .checked_add_signed(ChronoDuration::seconds(command.lease_ttl_seconds))
            .ok_or_else(|| SipRepoError::InvalidInput("lease expiry overflow".to_string()))?;
        let lease_expires_at_sql = format_timestamp(lease_expires_at);
        self.transaction(|transaction| {
            let row: Option<(u64, u64, String, String, String, u32, u64)> = transaction
                .exec_first(
                    "SELECT id, user_id, plan_id, \
                     DATE_FORMAT(effective_date, '%Y-%m-%d'), state, attempts, lease_token \
                     FROM sip_batch_jobs \
                     WHERE ((state IN ('ready', 'waiting', 'retry_scheduled') \
                             AND (next_attempt_at IS NULL OR next_attempt_at <= ?)) \
                            OR (state = 'leased' AND lease_expires_at IS NOT NULL \
                                AND lease_expires_at <= ?)) \
                     ORDER BY COALESCE(next_attempt_at, lease_expires_at, created_at), id \
                     LIMIT 1 FOR UPDATE SKIP LOCKED",
                    (now.as_str(), now.as_str()),
                )?;
            let Some((id, user_id, plan_id, effective_date, previous_state, attempts, token)) = row
            else {
                return Ok(None);
            };
            let previous_state = SipJobState::from_sql(&previous_state).ok_or_else(|| {
                SipRepoError::CorruptData(format!("unknown SIP job state {previous_state}"))
            })?;
            let effective_date = parse_db_date(&effective_date, "job effective_date")?;
            let attempts = attempts
                .checked_add(1)
                .ok_or_else(|| SipRepoError::CorruptData("SIP job attempt overflow".to_string()))?;
            let next_token = token.checked_add(1).ok_or_else(|| {
                SipRepoError::CorruptData("SIP job lease token overflow".to_string())
            })?;
            let reason = (previous_state == SipJobState::Leased)
                .then(|| SipJobReason::LeaseExpired.as_sql());
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET state = 'leased', reason = ?, attempts = ?, \
                 lease_owner = ?, lease_token = ?, lease_acquired_at = ?, \
                 lease_expires_at = ?, next_attempt_at = NULL, completed_at = NULL, \
                 updated_at = ? WHERE id = ?",
                (
                    reason,
                    attempts,
                    command.worker_id.as_str(),
                    next_token,
                    now.as_str(),
                    lease_expires_at_sql.as_str(),
                    now.as_str(),
                    id,
                ),
            )?;
            let claimed_key = SipJobKey {
                user_id,
                plan_id: plan_id.clone(),
                effective_date,
            };
            insert_job_event(
                transaction,
                &claimed_key,
                "claimed",
                Some(previous_state),
                Some(SipJobState::Leased),
                reason,
                Some(attempts),
                "worker",
                &command.worker_id,
                None,
                command.now,
            )?;
            let batch: Option<(String, String)> = transaction.exec_first(
                "SELECT fund_code, status FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
                (user_id, plan_id.as_str(), format_date(effective_date)),
            )?;
            let (fund_code, batch_status) = batch.ok_or_else(|| {
                SipRepoError::CorruptData("SIP job references a missing batch".to_string())
            })?;
            let claimed_manual_baseline =
                load_manual_baseline(transaction, user_id, &fund_code, false)?;
            Ok(Some(SipClaimedJob {
                lease: SipJobLease {
                    key: SipJobKey {
                        user_id,
                        plan_id,
                        effective_date,
                    },
                    worker_id: command.worker_id.clone(),
                    token: next_token,
                    claimed_manual_baseline,
                },
                attempt: attempts,
                lease_expires_at,
                batch_status: batch_status_from_sql(&batch_status)?,
            }))
        })
    }

    pub(crate) fn renew_job(
        &self,
        command: &SipRenewJobCommand,
    ) -> Result<SipJobSnapshot, SipRepoError> {
        validate_worker_id(&command.lease.worker_id)?;
        validate_lease_ttl(command.lease_ttl_seconds)?;
        let now = format_timestamp(command.now);
        let new_expiry = command
            .now
            .checked_add_signed(ChronoDuration::seconds(command.lease_ttl_seconds))
            .ok_or_else(|| SipRepoError::InvalidInput("lease expiry overflow".to_string()))?;
        self.transaction(|transaction| {
            let job = lock_job_snapshot(transaction, &command.lease.key)?;
            ensure_active_lease(&job, &command.lease, command.now)?;
            let current_expiry = job.lease_expires_at.ok_or_else(|| {
                SipRepoError::CorruptData("leased job missing expiry".to_string())
            })?;
            if new_expiry < current_expiry {
                return Err(SipRepoError::InvalidInput(
                    "lease renewal cannot shorten the active lease".to_string(),
                ));
            }
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET lease_expires_at = ?, updated_at = ? \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
                 AND state = 'leased' AND lease_token = ?",
                (
                    format_timestamp(new_expiry),
                    now.as_str(),
                    command.lease.key.user_id,
                    command.lease.key.plan_id.as_str(),
                    format_date(command.lease.key.effective_date),
                    command.lease.token,
                ),
            )?;
            load_job_snapshot(transaction, &command.lease.key, false)
        })
    }

    pub(crate) fn renew_worker_leases_since(
        &self,
        worker_id: &str,
        acquired_since: DateTime<Utc>,
        now: DateTime<Utc>,
        lease_ttl_seconds: i64,
    ) -> Result<usize, SipRepoError> {
        validate_worker_id(worker_id)?;
        validate_lease_ttl(lease_ttl_seconds)?;
        let acquired_since = format_timestamp(acquired_since);
        let now_sql = format_timestamp(now);
        let new_expiry = now
            .checked_add_signed(ChronoDuration::seconds(lease_ttl_seconds))
            .ok_or_else(|| SipRepoError::InvalidInput("lease expiry overflow".to_string()))?;
        let new_expiry_sql = format_timestamp(new_expiry);
        self.transaction(|transaction| {
            let rows: Vec<(u64, String, String, u64, String)> = transaction.exec(
                "SELECT user_id, plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d'), \
                 lease_token, DATE_FORMAT(lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                 FROM sip_batch_jobs \
                 WHERE state = 'leased' AND lease_owner = ? \
                   AND lease_acquired_at IS NOT NULL AND lease_acquired_at >= ? \
                   AND lease_expires_at IS NOT NULL AND lease_expires_at > ? \
                 ORDER BY id FOR UPDATE",
                (worker_id, acquired_since.as_str(), now_sql.as_str()),
            )?;
            let mut renewed = 0usize;
            for (user_id, plan_id, effective_date, token, expires_at) in rows {
                let current_expiry =
                    parse_optional_timestamp(Some(expires_at), "lease_expires_at")?.ok_or_else(
                        || SipRepoError::CorruptData("leased job missing expiry".to_string()),
                    )?;
                if new_expiry <= current_expiry {
                    continue;
                }
                let result = transaction.exec_iter(
                    "UPDATE sip_batch_jobs SET lease_expires_at = ?, updated_at = ? \
                     WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
                       AND state = 'leased' AND lease_owner = ? AND lease_token = ? \
                       AND lease_expires_at IS NOT NULL AND lease_expires_at > ?",
                    (
                        new_expiry_sql.as_str(),
                        now_sql.as_str(),
                        user_id,
                        plan_id.as_str(),
                        effective_date.as_str(),
                        worker_id,
                        token,
                        now_sql.as_str(),
                    ),
                )?;
                if result.affected_rows() == 1 {
                    renewed += 1;
                }
            }
            Ok(renewed)
        })
    }

    pub(crate) fn release_job(
        &self,
        command: &SipReleaseJobCommand,
    ) -> Result<SipJobSnapshot, SipRepoError> {
        validate_worker_id(&command.lease.worker_id)?;
        let retry_after = validate_retry_delay(command)?;
        let now_sql = format_timestamp(command.now);
        self.transaction(|transaction| {
            let job = lock_job_snapshot(transaction, &command.lease.key)?;
            let reason = command.disposition.reason();
            if job.state != SipJobState::Leased {
                if job.lease_token == command.lease.token
                    && job.lease_owner.is_none()
                    && job.reason == Some(reason)
                {
                    return Ok(job);
                }
                return Err(SipRepoError::JobLeaseLost);
            }
            ensure_active_lease(&job, &command.lease, command.now)?;
            let next_attempt_at = if command.disposition.is_retry_due() {
                let delay = retry_after
                    .unwrap_or_else(|| default_retry_delay(command.disposition, job.attempts));
                Some(
                    command
                        .now
                        .checked_add_signed(ChronoDuration::seconds(delay))
                        .ok_or_else(|| {
                            SipRepoError::InvalidInput("retry time overflow".to_string())
                        })?,
                )
            } else {
                None
            };
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET state = ?, reason = ?, lease_owner = NULL, \
                 lease_expires_at = NULL, next_attempt_at = ?, completed_at = NULL, \
                 updated_at = ? WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
                 AND state = 'leased' AND lease_token = ?",
                (
                    command.disposition.state().as_sql(),
                    reason.as_sql(),
                    next_attempt_at.map(format_timestamp),
                    now_sql.as_str(),
                    command.lease.key.user_id,
                    command.lease.key.plan_id.as_str(),
                    format_date(command.lease.key.effective_date),
                    command.lease.token,
                ),
            )?;
            insert_job_event(
                transaction,
                &command.lease.key,
                "released",
                Some(SipJobState::Leased),
                Some(command.disposition.state()),
                Some(reason.as_sql()),
                Some(job.attempts),
                "worker",
                &command.lease.worker_id,
                command.message.as_deref(),
                command.now,
            )?;
            load_job_snapshot(transaction, &command.lease.key, false)
        })
    }

    pub(crate) fn complete_job(
        &self,
        command: &SipCompleteJobCommand,
    ) -> Result<SipJobSnapshot, SipRepoError> {
        validate_worker_id(&command.lease.worker_id)?;
        let now_sql = format_timestamp(command.now);
        self.transaction(|transaction| {
            let job = lock_job_snapshot(transaction, &command.lease.key)?;
            if job.state == SipJobState::Completed
                && job.lease_token == command.lease.token
                && job.reason == Some(SipJobReason::CompletedSubmission)
            {
                return Ok(job);
            }
            ensure_active_lease(&job, &command.lease, command.now)?;
            let batch_status: Option<String> = transaction.exec_first(
                "SELECT status FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
                (
                    command.lease.key.user_id,
                    command.lease.key.plan_id.as_str(),
                    format_date(command.lease.key.effective_date),
                ),
            )?;
            let batch_status = batch_status.ok_or_else(|| {
                SipRepoError::CorruptData("SIP job references a missing batch".to_string())
            })?;
            if !matches!(batch_status.as_str(), "applied" | "reversed") {
                return Err(SipRepoError::JobStateConflict(format!(
                    "cannot complete an unsubmitted SIP batch in status {batch_status}"
                )));
            }
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET state = 'completed', \
                 reason = 'completed_submission', lease_owner = NULL, \
                 lease_expires_at = NULL, next_attempt_at = NULL, completed_at = ?, \
                 updated_at = ? WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
                 AND state = 'leased' AND lease_token = ?",
                (
                    now_sql.as_str(),
                    now_sql.as_str(),
                    command.lease.key.user_id,
                    command.lease.key.plan_id.as_str(),
                    format_date(command.lease.key.effective_date),
                    command.lease.token,
                ),
            )?;
            insert_job_event(
                transaction,
                &command.lease.key,
                "completed",
                Some(SipJobState::Leased),
                Some(SipJobState::Completed),
                Some(SipJobReason::CompletedSubmission.as_sql()),
                Some(job.attempts),
                "worker",
                &command.lease.worker_id,
                None,
                command.now,
            )?;
            load_job_snapshot(transaction, &command.lease.key, false)
        })
    }

    pub(crate) fn submit_leased_posting(
        &self,
        command: &SipSubmitLeasedPostingCommand,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError> {
        self.submit_leased_posting_inner(command, None)
    }

    #[cfg(test)]
    pub(crate) fn submit_leased_posting_with_fault(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        fault: SipWorkerFaultPoint,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError> {
        self.submit_leased_posting_inner(command, Some(fault))
    }

    pub(crate) fn execute_leased_posting(
        &self,
        command: &SipSubmitLeasedPostingCommand,
    ) -> Result<SipWriteResult<SipLeasedPostingResult>, SipRepoError> {
        self.execute_leased_posting_inner(command, None)
    }

    fn submit_leased_posting_inner(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError> {
        self.submit_leased_posting_with_before_commit(command, fault, |_| Ok(()))
    }

    #[cfg(test)]
    pub(crate) fn submit_leased_posting_with_before_commit_for_test<F>(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        before_commit: F,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<(), SipRepoError>,
    {
        self.submit_leased_posting_with_before_commit(command, None, before_commit)
    }

    fn submit_leased_posting_with_before_commit<F>(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        fault: Option<SipWorkerFaultPoint>,
        before_commit: F,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<(), SipRepoError>,
    {
        validate_plan_id(&command.lease.key.plan_id)?;
        validate_worker_id(&command.lease.worker_id)?;
        let (result, wrote) = self.transaction_with_hook(
            |transaction| {
                lock_account(transaction, command.lease.key.user_id)?;
                let header = lock_plan(
                    transaction,
                    command.lease.key.user_id,
                    &command.lease.key.plan_id,
                )?;
                let mut state = load_holding_state(
                    transaction,
                    command.lease.key.user_id,
                    &header.fund_code,
                    true,
                )?;
                let job = lock_job_snapshot(transaction, &command.lease.key)?;
                ensure_active_lease(&job, &command.lease, command.now)?;
                if state.manual_baseline() != &command.lease.claimed_manual_baseline {
                    return Err(SipRepoError::JobManualHoldingConflict);
                }
                if state
                    .batch(&SipBatchKey {
                        plan_id: command.lease.key.plan_id.clone(),
                        effective_date: command.lease.key.effective_date,
                    })
                    .is_none()
                {
                    return Err(SipRepoError::NotFound);
                }
                if fault == Some(SipWorkerFaultPoint::BeforeBatchWrite) {
                    return Err(SipRepoError::InjectedWorkerFault(
                        SipWorkerFaultPoint::BeforeBatchWrite,
                    ));
                }
                let key = SipBatchKey {
                    plan_id: command.lease.key.plan_id.clone(),
                    effective_date: command.lease.key.effective_date,
                };
                let value = apply_posting_in_locked_state(
                    transaction,
                    command.lease.key.user_id,
                    &header,
                    &mut state,
                    &key,
                    &command.posting,
                )?;
                if fault == Some(SipWorkerFaultPoint::AfterBatchWriteBeforeCommit) {
                    return Err(SipRepoError::InjectedWorkerFault(
                        SipWorkerFaultPoint::AfterBatchWriteBeforeCommit,
                    ));
                }
                Ok(value)
            },
            before_commit,
        )?;
        if wrote {
            Ok(self.after_write(result, command.lease.key.user_id))
        } else {
            Ok(SipWriteResult {
                value: result,
                cache_warning: None,
            })
        }
    }

    fn execute_leased_posting_inner(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipWriteResult<SipLeasedPostingResult>, SipRepoError> {
        let submit_fault = match fault {
            Some(SipWorkerFaultPoint::AfterCommitBeforeJobCompletion) => None,
            other => other,
        };
        let posted = self.submit_leased_posting_inner(command, submit_fault)?;
        if fault == Some(SipWorkerFaultPoint::AfterCommitBeforeJobCompletion) {
            return Err(SipRepoError::InjectedWorkerFault(
                SipWorkerFaultPoint::AfterCommitBeforeJobCompletion,
            ));
        }
        let job = self.complete_job(&SipCompleteJobCommand {
            lease: command.lease.clone(),
            now: command.now,
        })?;
        Ok(SipWriteResult {
            value: SipLeasedPostingResult {
                posting: posted.value,
                job,
            },
            cache_warning: posted.cache_warning,
        })
    }

    #[cfg(test)]
    fn execute_leased_posting_with_fault(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        fault: SipWorkerFaultPoint,
    ) -> Result<SipWriteResult<SipLeasedPostingResult>, SipRepoError> {
        self.execute_leased_posting_inner(command, Some(fault))
    }

    pub(crate) fn job_snapshot(&self, key: &SipJobKey) -> Result<SipJobSnapshot, SipRepoError> {
        self.transaction(|transaction| load_job_snapshot(transaction, key, false))
    }

    pub(crate) fn plan_snapshot(
        &self,
        user_id: u64,
        plan_id: &str,
    ) -> Result<SipPlanSnapshot, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| {
            let header = load_plan_header(transaction, user_id, plan_id, false)?;
            let plan = load_plan_aggregate(transaction, user_id, plan_id)?;
            let revision = header.revision;
            Ok(snapshot_with_revision(header, revision, plan))
        })
    }

    pub(crate) fn holding_snapshot(
        &self,
        user_id: u64,
        fund_code: &str,
    ) -> Result<SipHoldingSnapshot, SipRepoError> {
        validate_fund_code(fund_code)?;
        self.transaction(|transaction| {
            if !account_exists(transaction, user_id)? {
                return Err(SipRepoError::NotFound);
            }
            let state = load_holding_state(transaction, user_id, fund_code, false)?;
            let projection = state.projection()?;
            Ok(SipHoldingSnapshot {
                fund_code: fund_code.to_string(),
                manual: state.manual_baseline().clone(),
                projection,
                account_watermark: state.current_watermark(),
            })
        })
    }

    pub(crate) fn list_plan_records(
        &self,
        user_id: u64,
    ) -> Result<Vec<SipPlanRecordView>, SipRepoError> {
        self.transaction(|transaction| {
            let rows: Vec<PlanRecordListRow> = transaction.exec(
                "SELECT plan_id, fund_code, revision, \
                 DATE_FORMAT(confirmed_through, '%Y-%m-%d'), \
                 DATE_FORMAT(schedule_scanned_through, '%Y-%m-%d'), \
                 DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                 DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%s.%f') \
                 FROM sip_plans WHERE user_id = ? ORDER BY created_at, plan_id",
                (user_id,),
            )?;
            let version_rows: Vec<(String, u64, String, String, String, String)> = transaction
                .exec(
                    "SELECT plan_id, version, DATE_FORMAT(effective_from, '%Y-%m-%d'), \
                     schedule_json, CAST(amount AS CHAR), CAST(fee_rate AS CHAR) \
                     FROM sip_plan_versions WHERE user_id = ? ORDER BY plan_id, version",
                    (user_id,),
                )?;
            let mut versions_by_plan: BTreeMap<String, Vec<SipPlanVersion>> = BTreeMap::new();
            for (plan_id, version, effective_from, schedule, amount, fee_rate) in version_rows {
                versions_by_plan
                    .entry(plan_id)
                    .or_default()
                    .push(SipPlanVersion::new(
                        version,
                        parse_db_date(&effective_from, "effective_from")?,
                        serde_json::from_str::<SipSchedule>(&schedule).map_err(|error| {
                            SipRepoError::CorruptData(format!("invalid schedule_json: {error}"))
                        })?,
                        parse_db_decimal(&amount, "amount")?,
                        parse_db_decimal(&fee_rate, "fee_rate")?,
                    )?);
            }
            let status_rows: Vec<(String, String, String)> = transaction.exec(
                "SELECT plan_id, DATE_FORMAT(effective_from, '%Y-%m-%d'), status \
                 FROM sip_plan_status_changes WHERE user_id = ? \
                 ORDER BY plan_id, effective_from",
                (user_id,),
            )?;
            let mut statuses_by_plan: BTreeMap<String, Vec<SipStatusChange>> = BTreeMap::new();
            for (plan_id, effective_from, status) in status_rows {
                statuses_by_plan
                    .entry(plan_id)
                    .or_default()
                    .push(SipStatusChange {
                        effective_from: parse_db_date(&effective_from, "status effective_from")?,
                        status: plan_status_from_sql(&status)?,
                    });
            }
            let mut records = Vec::with_capacity(rows.len());
            for (plan_id, fund_code, revision, confirmed, scanned, created_at, updated_at) in rows {
                let versions = versions_by_plan.remove(&plan_id).unwrap_or_default();
                let status_changes = statuses_by_plan.remove(&plan_id).unwrap_or_default();
                let plan = SipPlan::restore(versions, status_changes)?;
                records.push(SipPlanRecordView {
                    snapshot: SipPlanSnapshot {
                        plan_id,
                        fund_code,
                        revision,
                        confirmed_through: parse_optional_date(confirmed, "confirmed_through")?,
                        schedule_scanned_through: parse_optional_date(
                            scanned,
                            "schedule_scanned_through",
                        )?,
                        plan,
                    },
                    created_at,
                    updated_at,
                });
            }
            Ok(records)
        })
    }

    pub(crate) fn plan_record(
        &self,
        user_id: u64,
        plan_id: &str,
    ) -> Result<SipPlanRecordView, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| load_plan_record_view(transaction, user_id, plan_id))
    }

    pub(crate) fn plan_latest_batch(
        &self,
        user_id: u64,
        plan_id: &str,
    ) -> Result<Option<SipLatestBatchSummary>, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| {
            let row: Option<(String, String, Option<String>)> = transaction.exec_first(
                "SELECT DATE_FORMAT(effective_date, '%Y-%m-%d'), status, \
                 DATE_FORMAT(applied_at, '%Y-%m-%dT%H:%i:%s.%f') \
                 FROM sip_batches WHERE user_id = ? AND plan_id = ? \
                 ORDER BY effective_date DESC LIMIT 1",
                (user_id, plan_id),
            )?;
            row.map(|(date, status, applied_at)| {
                Ok(SipLatestBatchSummary {
                    effective_date: parse_db_date(&date, "effective_date")?,
                    status: batch_status_from_sql(&status)?,
                    applied_at,
                })
            })
            .transpose()
        })
    }

    pub(crate) fn plan_latest_batches(
        &self,
        user_id: u64,
    ) -> Result<HashMap<String, SipLatestBatchSummary>, SipRepoError> {
        self.transaction(|transaction| {
            let rows: Vec<(String, String, String, Option<String>)> = transaction.exec(
                "SELECT m.plan_id, DATE_FORMAT(m.effective_date, '%Y-%m-%d'), b.status, \
                 DATE_FORMAT(b.applied_at, '%Y-%m-%dT%H:%i:%s.%f') \
                 FROM (SELECT plan_id, MAX(effective_date) AS effective_date \
                       FROM sip_batches WHERE user_id = ? GROUP BY plan_id) m \
                 INNER JOIN sip_batches b \
                   ON b.user_id = ? AND b.plan_id = m.plan_id \
                  AND b.effective_date = m.effective_date",
                (user_id, user_id),
            )?;
            let mut latest = HashMap::with_capacity(rows.len());
            for (plan_id, effective_date, status, applied_at) in rows {
                latest.insert(
                    plan_id,
                    SipLatestBatchSummary {
                        effective_date: parse_db_date(&effective_date, "effective_date")?,
                        status: batch_status_from_sql(&status)?,
                        applied_at,
                    },
                );
            }
            Ok(latest)
        })
    }

    pub(crate) fn plan_batches_page(
        &self,
        user_id: u64,
        plan_id: &str,
        limit: u32,
        before: Option<NaiveDate>,
    ) -> Result<SipPlanBatchesPage, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| {
            let header = load_plan_header(transaction, user_id, plan_id, false)?;
            let state = load_holding_state(transaction, user_id, &header.fund_code, false)?;
            let manual = state.manual_baseline().clone();
            let account_watermark = state.current_watermark();
            let projection = state.projection()?;
            let mut plan_records = load_plan_batch_page(
                transaction,
                user_id,
                plan_id,
                &header.fund_code,
                before,
                limit.saturating_add(1),
            )?;
            let has_more = plan_records.len() > limit as usize;
            plan_records.truncate(limit as usize);
            let all_batches: Vec<SipBatch> = state.batches().cloned().collect();
            let projections = holding_projections_for_batches(
                &manual,
                &all_batches,
                plan_records
                    .iter()
                    .filter_map(|record| record.sequence)
                    .collect::<Vec<_>>()
                    .as_slice(),
            )?;
            let nav_dates: Vec<NaiveDate> = plan_records
                .iter()
                .filter_map(|record| record.posting.as_ref().map(|posting| posting.nav_date))
                .collect();
            let nav_sources = load_nav_sources(transaction, &header.fund_code, &nav_dates)?;
            let mut batches = Vec::with_capacity(plan_records.len());
            for record in plan_records {
                batches.push(build_batch_explanation(
                    &manual,
                    &projections,
                    &nav_sources,
                    record,
                )?);
            }
            Ok(SipPlanBatchesPage {
                plan_id: plan_id.to_string(),
                fund_code: header.fund_code.clone(),
                batches,
                has_more,
                holding: SipHoldingSnapshot {
                    fund_code: header.fund_code,
                    manual,
                    projection,
                    account_watermark,
                },
            })
        })
    }

    pub(crate) fn account_exists(&self, user_id: u64) -> Result<bool, SipRepoError> {
        self.transaction(|transaction| {
            let found: Option<u64> = transaction
                .exec_first("SELECT id FROM app_users WHERE id = ? LIMIT 1", (user_id,))?;
            Ok(found.is_some())
        })
    }

    pub(crate) fn fund_applied_batch_counts(
        &self,
        user_id: u64,
    ) -> Result<HashMap<String, u64>, SipRepoError> {
        self.transaction(|transaction| {
            let rows: Vec<(String, u64)> = transaction.exec(
                "SELECT fund_code, COUNT(*) FROM sip_batches \
                 WHERE user_id = ? AND status = 'applied' GROUP BY fund_code",
                (user_id,),
            )?;
            Ok(rows.into_iter().collect())
        })
    }

    pub(crate) fn account_admin_summary(
        &self,
        user_id: u64,
    ) -> Result<SipAccountAdminSummary, SipRepoError> {
        self.transaction(|transaction| {
            let state_row: Option<(u64, u64, Option<String>)> = transaction.exec_first(
                "SELECT committed_watermark, projection_revision, \
                 DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') \
                 FROM sip_account_state WHERE user_id = ?",
                (user_id,),
            )?;
            let (committed_watermark, projection_revision, updated_at) =
                state_row.unwrap_or((0, 0, None));
            let batch_row: Option<(u64, u64, Option<String>)> = transaction.exec_first(
                "SELECT CAST(COALESCE(SUM(status = 'applied'), 0) AS UNSIGNED), \
                 CAST(COALESCE(SUM(status = 'pending'), 0) AS UNSIGNED), \
                 DATE_FORMAT(MAX(CASE WHEN status = 'applied' THEN effective_date END), '%Y-%m-%d') \
                 FROM sip_batches WHERE user_id = ?",
                (user_id,),
            )?;
            let (applied_batches, pending_batches, latest) = batch_row.unwrap_or((0, 0, None));
            let latest_applied_date = latest
                .as_deref()
                .map(|value| parse_db_date(value, "latest_applied_date"))
                .transpose()?;
            Ok(SipAccountAdminSummary {
                committed_watermark,
                projection_revision,
                updated_at,
                applied_batches,
                pending_batches,
                latest_applied_date,
            })
        })
    }

    pub(crate) fn admin_plan_batches_page(
        &self,
        user_id: u64,
        plan_id: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SipAdminPlanBatchesPage, SipRepoError> {
        validate_plan_id(plan_id)?;
        let page = page.max(1);
        let page_size = page_size.clamp(1, 100);
        self.transaction(|transaction| {
            let header = load_plan_header(transaction, user_id, plan_id, false)?;
            let state = load_holding_state(transaction, user_id, &header.fund_code, false)?;
            let manual = state.manual_baseline().clone();
            let account_watermark = state.current_watermark();
            let projection = state.projection()?;
            let count_rows: Vec<(String, u64)> = transaction.exec(
                "SELECT status, COUNT(*) FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? GROUP BY status",
                (user_id, plan_id),
            )?;
            let mut applied_count = 0_u64;
            let mut pending_count = 0_u64;
            let mut skipped_count = 0_u64;
            let mut reversed_count = 0_u64;
            for (status, count) in &count_rows {
                match status.as_str() {
                    "applied" => applied_count = *count,
                    "pending" => pending_count = *count,
                    "skipped" => skipped_count = *count,
                    "reversed" => reversed_count = *count,
                    _ => {}
                }
            }
            let total = applied_count + pending_count + skipped_count + reversed_count;
            let offset = u64::from(page - 1).saturating_mul(u64::from(page_size));
            let plan_records = if offset >= total {
                Vec::new()
            } else {
                load_plan_batch_page_window(
                    transaction,
                    user_id,
                    plan_id,
                    &header.fund_code,
                    offset,
                    page_size,
                )?
            };
            let all_batches: Vec<SipBatch> = state.batches().cloned().collect();
            let projections = holding_projections_for_batches(
                &manual,
                &all_batches,
                plan_records
                    .iter()
                    .filter_map(|record| record.sequence)
                    .collect::<Vec<_>>()
                    .as_slice(),
            )?;
            let nav_dates: Vec<NaiveDate> = plan_records
                .iter()
                .filter_map(|record| record.posting.as_ref().map(|posting| posting.nav_date))
                .collect();
            let nav_sources = load_nav_sources(transaction, &header.fund_code, &nav_dates)?;
            let mut batches = Vec::with_capacity(plan_records.len());
            for record in plan_records {
                batches.push(build_batch_explanation(
                    &manual,
                    &projections,
                    &nav_sources,
                    record,
                )?);
            }
            Ok(SipAdminPlanBatchesPage {
                plan_id: plan_id.to_string(),
                fund_code: header.fund_code.clone(),
                batches,
                total,
                applied_count,
                pending_count,
                skipped_count,
                reversed_count,
                holding: SipHoldingSnapshot {
                    fund_code: header.fund_code,
                    manual,
                    projection,
                    account_watermark,
                },
            })
        })
    }

    pub(crate) fn admin_overview_summary(
        &self,
        now: DateTime<Utc>,
        today: NaiveDate,
    ) -> Result<SipAdminOverviewSummary, SipRepoError> {
        let now_sql = format_timestamp(now);
        let cutoff = format_date(today - ChronoDuration::days(SIP_MONITOR_LONG_WAIT_DAYS));
        self.transaction(|transaction| {
            let mut summary = SipAdminOverviewSummary {
                total_jobs: 0,
                ready_jobs: 0,
                waiting_jobs: 0,
                retry_jobs: 0,
                leased_jobs: 0,
                expired_leases: 0,
                blocked_jobs: 0,
                cancelled_jobs: 0,
                completed_jobs: 0,
                pending_batches: 0,
                affected_users: 0,
                attention_jobs: 0,
                high_attempt_retry_jobs: 0,
                long_waiting_jobs: 0,
                oldest_waiting_date: None,
                oldest_waiting_age_seconds: None,
                max_active_attempts: 0,
            };
            let state_rows: Vec<(String, u64)> = transaction.exec(
                "SELECT state, COUNT(*) FROM sip_batch_jobs GROUP BY state",
                (),
            )?;
            for (state, count) in state_rows {
                summary.total_jobs += count;
                match state.as_str() {
                    "ready" => summary.ready_jobs = count,
                    "waiting" => summary.waiting_jobs = count,
                    "retry_scheduled" => summary.retry_jobs = count,
                    "leased" => summary.leased_jobs = count,
                    "blocked" => summary.blocked_jobs = count,
                    "cancelled" => summary.cancelled_jobs = count,
                    "completed" => summary.completed_jobs = count,
                    _ => {}
                }
            }
            summary.pending_batches = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batches WHERE status = 'pending'",
                    (),
                )?
                .unwrap_or(0);
            summary.affected_users = transaction
                .exec_first(
                    "SELECT COUNT(DISTINCT user_id) FROM sip_batch_jobs \
                     WHERE state IN ('ready', 'waiting', 'retry_scheduled', 'leased', 'blocked')",
                    (),
                )?
                .unwrap_or(0);
            summary.expired_leases = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batch_jobs j \
                     INNER JOIN sip_batches b ON b.user_id = j.user_id \
                       AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
                     WHERE b.status = 'pending' AND j.state = 'leased' \
                       AND j.lease_expires_at IS NOT NULL AND j.lease_expires_at <= ?",
                    (now_sql.as_str(),),
                )?
                .unwrap_or(0);
            summary.high_attempt_retry_jobs = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batch_jobs j \
                     INNER JOIN sip_batches b ON b.user_id = j.user_id \
                       AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
                     WHERE b.status = 'pending' AND j.state = 'retry_scheduled' \
                       AND j.attempts >= ?",
                    (SIP_MONITOR_HIGH_ATTEMPT_THRESHOLD,),
                )?
                .unwrap_or(0);
            summary.long_waiting_jobs = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batch_jobs j \
                     INNER JOIN sip_batches b ON b.user_id = j.user_id \
                       AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
                     WHERE b.status = 'pending' AND j.state = 'waiting' \
                       AND b.effective_date <= ?",
                    (cutoff.as_str(),),
                )?
                .unwrap_or(0);
            summary.oldest_waiting_date = transaction
                .exec_first::<Option<String>, _, _>(
                    "SELECT DATE_FORMAT(MIN(b.effective_date), '%Y-%m-%d') \
                     FROM sip_batch_jobs j \
                     INNER JOIN sip_batches b ON b.user_id = j.user_id \
                       AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
                     WHERE b.status = 'pending' AND j.state = 'waiting'",
                    (),
                )?
                .flatten()
                .and_then(|value| NaiveDate::parse_from_str(&value, "%Y-%m-%d").ok());
            summary.oldest_waiting_age_seconds = summary
                .oldest_waiting_date
                .map(|date| (today - date).num_days().max(0) * 86_400);
            summary.attention_jobs = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_batch_jobs j \
                     INNER JOIN sip_batches b ON b.user_id = j.user_id \
                       AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
                     WHERE b.status = 'pending' AND ( \
                       j.state IN ('blocked', 'retry_scheduled') \
                       OR (j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                           AND j.lease_expires_at <= ?) \
                       OR (j.state = 'waiting' AND b.effective_date <= ?) \
                     )",
                    (now_sql.as_str(), cutoff.as_str()),
                )?
                .unwrap_or(0);
            summary.max_active_attempts = transaction
                .exec_first::<u64, _, _>(
                    "SELECT CAST(COALESCE(MAX(j.attempts), 0) AS UNSIGNED) \
                     FROM sip_batch_jobs j \
                     INNER JOIN sip_batches b ON b.user_id = j.user_id \
                       AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
                     WHERE b.status = 'pending'",
                    (),
                )?
                .unwrap_or(0)
                .min(u32::MAX as u64) as u32;
            Ok(summary)
        })
    }

    pub(crate) fn admin_jobs_page(
        &self,
        now: DateTime<Utc>,
        today: NaiveDate,
        filter: &str,
        page: u64,
        page_size: u32,
    ) -> Result<(Vec<SipAdminJobListRow>, u64), SipRepoError> {
        let filter = match filter {
            "all" | "attention" | "blocked" | "retry" | "waiting" | "leased" => filter,
            _ => "attention",
        };
        let now_sql = format_timestamp(now);
        let cutoff = format_date(today - ChronoDuration::days(SIP_MONITOR_LONG_WAIT_DAYS));
        let page = page.max(1);
        let page_size = page_size.clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size as u64);
        let where_sql = " FROM sip_batch_jobs j \
             INNER JOIN sip_batches b ON b.user_id = j.user_id \
               AND b.plan_id = j.plan_id AND b.effective_date = j.effective_date \
             WHERE b.status = 'pending' AND ( \
               ? = 'all' \
               OR (? = 'blocked' AND j.state = 'blocked') \
               OR (? = 'retry' AND j.state = 'retry_scheduled') \
               OR (? = 'waiting' AND j.state = 'waiting') \
               OR (? = 'leased' AND j.state = 'leased') \
               OR (? = 'attention' AND ( \
                 j.state IN ('blocked', 'retry_scheduled') \
                 OR (j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                     AND j.lease_expires_at <= ?) \
                 OR (j.state = 'waiting' AND b.effective_date <= ?) \
               )) \
             )";
        let count_params = mysql::Params::Positional(vec![
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(now_sql.as_str()),
            mysql::Value::from(cutoff.as_str()),
        ]);
        let data_params = mysql::Params::Positional(vec![
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(filter),
            mysql::Value::from(now_sql.as_str()),
            mysql::Value::from(cutoff.as_str()),
            mysql::Value::from(page_size),
            mysql::Value::from(offset),
        ]);
        self.transaction(|transaction| {
            let total: u64 = transaction
                .exec_first(format!("SELECT COUNT(*){where_sql}"), count_params)?
                .unwrap_or(0);
            let rows: Vec<mysql::Row> = transaction.exec(
                format!(
                    "SELECT j.user_id, j.plan_id, b.fund_code, \
                     DATE_FORMAT(j.effective_date, '%Y-%m-%d'), b.scheduled_dates_json, \
                     CAST(b.planned_amount AS CHAR), CAST(b.planned_fee_rate AS CHAR), \
                     b.status, j.state, j.reason, j.attempts, \
                     DATE_FORMAT(j.next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                     DATE_FORMAT(j.lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                     DATE_FORMAT(j.updated_at, '%Y-%m-%d %H:%i:%s') \
                     {where_sql} \
                     ORDER BY CASE j.state \
                       WHEN 'blocked' THEN 0 \
                       WHEN 'retry_scheduled' THEN 1 \
                       WHEN 'waiting' THEN 2 \
                       WHEN 'leased' THEN 3 \
                       ELSE 4 END, \
                       COALESCE(j.next_attempt_at, j.lease_expires_at, b.effective_date) ASC, \
                       j.id ASC LIMIT ? OFFSET ?"
                ),
                data_params,
            )?;
            let mut jobs = Vec::with_capacity(rows.len());
            for row in rows {
                let user_id: u64 = required(&row, 0, "user_id")?;
                let plan_id: String = required(&row, 1, "plan_id")?;
                let fund_code: String = required(&row, 2, "fund_code")?;
                let effective_date: String = required(&row, 3, "effective_date")?;
                let scheduled_json: String = required(&row, 4, "scheduled_dates_json")?;
                let planned_amount: String = required(&row, 5, "planned_amount")?;
                let planned_fee_rate: String = required(&row, 6, "planned_fee_rate")?;
                let batch_status: String = required(&row, 7, "status")?;
                let state: String = required(&row, 8, "state")?;
                let reason: Option<String> = optional(&row, 9, "reason")?;
                let attempts: u32 = required(&row, 10, "attempts")?;
                let next_attempt_at: Option<String> = optional(&row, 11, "next_attempt_at")?;
                let lease_expires_at: Option<String> = optional(&row, 12, "lease_expires_at")?;
                let updated_at: Option<String> = optional(&row, 13, "updated_at")?;
                let scheduled_dates =
                    serde_json::from_str::<Vec<String>>(&scheduled_json).unwrap_or_default();
                jobs.push(SipAdminJobListRow {
                    user_id,
                    plan_id,
                    fund_code,
                    effective_date: parse_db_date(&effective_date, "job effective_date")?,
                    scheduled_dates,
                    planned_amount: Decimal::from_str(&planned_amount).map_err(|error| {
                        SipRepoError::CorruptData(format!(
                            "invalid planned_amount in job page: {error}"
                        ))
                    })?,
                    planned_fee_rate: Decimal::from_str(&planned_fee_rate).map_err(|error| {
                        SipRepoError::CorruptData(format!(
                            "invalid planned_fee_rate in job page: {error}"
                        ))
                    })?,
                    batch_status,
                    state,
                    reason,
                    attempts,
                    next_attempt_at: parse_optional_timestamp(next_attempt_at, "next_attempt_at")?,
                    lease_expires_at: parse_optional_timestamp(
                        lease_expires_at,
                        "lease_expires_at",
                    )?,
                    updated_at,
                });
            }
            Ok((jobs, total))
        })
    }

    pub(crate) fn admin_job_events_page(
        &self,
        user_id: u64,
        plan_id: &str,
        effective_date: NaiveDate,
        page: u64,
        page_size: u32,
    ) -> Result<SipAdminJobEventPage, SipRepoError> {
        validate_plan_id(plan_id)?;
        let page = page.max(1);
        let page_size = page_size.clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size as u64);
        self.transaction(|transaction| {
            let total: u64 = transaction
                .exec_first(
                    "SELECT COUNT(*) FROM sip_job_events \
                     WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
                    (user_id, plan_id, format_date(effective_date)),
                )?
                .unwrap_or(0);
            let rows: Vec<(
                u64,
                String,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<u32>,
                String,
                String,
                Option<String>,
                String,
            )> = transaction.exec(
                "SELECT id, event, from_state, to_state, reason, attempt, \
                 actor_type, actor, message, \
                 DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f') \
                 FROM sip_job_events \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
                 ORDER BY id DESC LIMIT ? OFFSET ?",
                (
                    user_id,
                    plan_id,
                    format_date(effective_date),
                    page_size,
                    offset,
                ),
            )?;
            let mut events = Vec::with_capacity(rows.len());
            for (
                id,
                event,
                from_state,
                to_state,
                reason,
                attempt,
                actor_type,
                actor,
                message,
                created_at,
            ) in rows
            {
                let created_at = parse_optional_timestamp(Some(created_at), "created_at")?
                    .ok_or_else(|| {
                        SipRepoError::CorruptData("event missing created_at".to_string())
                    })?;
                events.push(SipAdminJobEventRow {
                    id,
                    event,
                    from_state,
                    to_state,
                    reason,
                    attempt,
                    actor_type,
                    actor,
                    message,
                    created_at,
                });
            }
            Ok(SipAdminJobEventPage { events, total })
        })
    }

    pub(crate) fn admin_retry_job(
        &self,
        user_id: u64,
        plan_id: &str,
        effective_date: NaiveDate,
        actor: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> Result<SipJobSnapshot, SipRepoError> {
        validate_plan_id(plan_id)?;
        let actor = validate_admin_actor(actor)?;
        let reason = validate_admin_reason(reason)?;
        let key = SipJobKey {
            user_id,
            plan_id: plan_id.to_string(),
            effective_date,
        };
        let now_sql = format_timestamp(now);
        self.transaction(|transaction| {
            lock_account(transaction, user_id)?;
            let job = lock_job_snapshot(transaction, &key)?;
            let batch_status: Option<String> = transaction.exec_first(
                "SELECT status FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ? FOR UPDATE",
                (user_id, plan_id, format_date(effective_date)),
            )?;
            let batch_status = batch_status.ok_or(SipRepoError::NotFound)?;
            if batch_status != "pending" {
                return Err(SipRepoError::InvalidInput(
                    "该批次已不在待入账状态，无法重新尝试。".to_string(),
                ));
            }
            match job.state {
                SipJobState::Completed | SipJobState::Cancelled => {
                    return Err(SipRepoError::InvalidInput(
                        "任务已结束，无法重新尝试。".to_string(),
                    ));
                }
                SipJobState::Leased
                    if job.lease_expires_at.is_some_and(|expires| expires > now) =>
                {
                    return Err(SipRepoError::InvalidInput(
                        "任务正在处理中，请稍后再试。".to_string(),
                    ));
                }
                _ => {}
            }
            transaction.exec_drop(
                "UPDATE sip_batch_jobs SET state = 'ready', reason = 'manual_retry', \
                 next_attempt_at = ?, lease_owner = NULL, lease_acquired_at = NULL, \
                 lease_expires_at = NULL, completed_at = NULL, updated_at = ? \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
                (
                    now_sql.as_str(),
                    now_sql.as_str(),
                    user_id,
                    plan_id,
                    format_date(effective_date),
                ),
            )?;
            insert_job_event(
                transaction,
                &key,
                "manual_retry",
                Some(job.state),
                Some(SipJobState::Ready),
                Some(SipJobReason::ManualRetry.as_sql()),
                Some(job.attempts),
                "admin",
                &actor,
                Some(&reason),
                now,
            )?;
            load_job_snapshot(transaction, &key, false)
        })
    }

    pub(crate) fn admin_skip_batch(
        &self,
        user_id: u64,
        plan_id: &str,
        effective_date: NaiveDate,
        actor: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> Result<SipWriteResult<SipJobSnapshot>, SipRepoError> {
        validate_plan_id(plan_id)?;
        let actor = validate_admin_actor(actor)?;
        let reason = validate_admin_reason(reason)?;
        let key = SipJobKey {
            user_id,
            plan_id: plan_id.to_string(),
            effective_date,
        };
        let result = self.transaction(|transaction| {
            lock_account(transaction, user_id)?;
            let header = lock_plan(transaction, user_id, plan_id)?;
            let mut state = load_holding_state(transaction, user_id, &header.fund_code, true)?;
            let batch_key = SipBatchKey {
                plan_id: plan_id.to_string(),
                effective_date,
            };
            let previous = state
                .batch(&batch_key)
                .map(|batch| batch.status)
                .ok_or(SipRepoError::NotFound)?;
            if previous != SipBatchStatus::Pending {
                return Err(SipRepoError::InvalidInput(
                    "仅待入账批次可以跳过；已入账或已关闭批次不能在后台跳过。".to_string(),
                ));
            }
            let job = lock_job_snapshot(transaction, &key)?;
            let status = state.mark_not_debited(&batch_key)?;
            update_batch_status(transaction, user_id, &batch_key, status)?;
            close_jobs_for_batch(transaction, user_id, &batch_key)?;
            bump_projection_revision(transaction, user_id)?;
            insert_job_event(
                transaction,
                &key,
                "manual_skip",
                Some(job.state),
                Some(SipJobState::Cancelled),
                Some(SipJobReason::BatchClosed.as_sql()),
                Some(job.attempts),
                "admin",
                &actor,
                Some(&reason),
                now,
            )?;
            load_job_snapshot(transaction, &key, false)
        })?;
        Ok(self.after_write(result, user_id))
    }

    pub(crate) fn admin_plan_jobs(
        &self,
        user_id: u64,
        plan_id: &str,
    ) -> Result<HashMap<String, SipAdminJobRow>, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| {
            let rows: Vec<(
                String,
                String,
                Option<String>,
                u32,
                Option<String>,
                Option<String>,
            )> = transaction.exec(
                "SELECT DATE_FORMAT(effective_date, '%Y-%m-%d'), state, reason, attempts, \
                     DATE_FORMAT(next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                     DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') \
                     FROM sip_batch_jobs WHERE user_id = ? AND plan_id = ? \
                     ORDER BY effective_date DESC",
                (user_id, plan_id),
            )?;
            let mut jobs = HashMap::with_capacity(rows.len());
            for (date, state, reason, attempts, next_attempt_at, updated_at) in rows {
                let next_attempt_at = parse_optional_timestamp(next_attempt_at, "next_attempt_at")?;
                jobs.insert(
                    date,
                    SipAdminJobRow {
                        state,
                        reason,
                        attempts,
                        next_attempt_at,
                        updated_at,
                    },
                );
            }
            Ok(jobs)
        })
    }

    pub(crate) fn plan_batch_detail(
        &self,
        user_id: u64,
        plan_id: &str,
        effective_date: NaiveDate,
    ) -> Result<SipPlanBatchDetail, SipRepoError> {
        validate_plan_id(plan_id)?;
        self.transaction(|transaction| {
            let header = load_plan_header(transaction, user_id, plan_id, false)?;
            let state = load_holding_state(transaction, user_id, &header.fund_code, false)?;
            let manual = state.manual_baseline().clone();
            let account_watermark = state.current_watermark();
            let projection = state.projection()?;
            let record = load_plan_batch(
                transaction,
                user_id,
                plan_id,
                &header.fund_code,
                effective_date,
            )?
            .ok_or(SipRepoError::NotFound)?;
            let all_batches: Vec<SipBatch> = state.batches().cloned().collect();
            let projections =
                holding_projections_for_batches(&manual, &all_batches, record.sequence.as_slice())?;
            let nav_dates: Vec<NaiveDate> = record
                .posting
                .as_ref()
                .map(|posting| vec![posting.nav_date])
                .unwrap_or_default();
            let nav_sources = load_nav_sources(transaction, &header.fund_code, &nav_dates)?;
            let batch = build_batch_explanation(&manual, &projections, &nav_sources, record)?;
            Ok(SipPlanBatchDetail {
                plan_id: plan_id.to_string(),
                fund_code: header.fund_code.clone(),
                batch,
                holding: SipHoldingSnapshot {
                    fund_code: header.fund_code,
                    manual,
                    projection,
                    account_watermark,
                },
            })
        })
    }

    pub(crate) fn load_calendar_preview(
        &self,
        fund_code: &str,
        date: NaiveDate,
    ) -> Result<Option<SipCalendarPreviewRecord>, SipRepoError> {
        validate_fund_code(fund_code)?;
        self.transaction(|transaction| {
            let row: Option<(String, Option<String>, Option<String>)> = transaction.exec_first(
                "SELECT calendar_json, DATE_FORMAT(valid_from, '%Y-%m-%d'), \
                 DATE_FORMAT(valid_through, '%Y-%m-%d') \
                 FROM sip_fund_calendar_cache WHERE fund_code = ? \
                 AND (valid_from IS NULL OR valid_from <= ?) \
                 AND (valid_through IS NULL OR valid_through >= ?) \
                 ORDER BY calendar_version DESC LIMIT 1",
                (fund_code, format_date(date), format_date(date)),
            )?;
            let Some((calendar_json, valid_from, valid_through)) = row else {
                return Ok(None);
            };
            let calendar: SipCalendar = serde_json::from_str(&calendar_json).map_err(|error| {
                SipRepoError::CorruptData(format!("invalid calendar_json: {error}"))
            })?;
            Ok(Some(SipCalendarPreviewRecord {
                calendar,
                valid_from: parse_optional_date(valid_from, "valid_from")?,
                valid_through: parse_optional_date(valid_through, "valid_through")?,
            }))
        })
    }

    fn after_write<T>(&self, value: T, user_id: u64) -> SipWriteResult<T> {
        let cache_warning = self
            .cache
            .invalidate(&SipCacheKey::Account { user_id })
            .err();
        SipWriteResult {
            value,
            cache_warning,
        }
    }

    fn transaction<T, F>(&self, operation: F) -> Result<T, SipRepoError>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<T, SipRepoError>,
    {
        self.transaction_with_hook(operation, |_| Ok(()))
    }

    fn transaction_with_hook<T, F, H>(
        &self,
        operation: F,
        before_commit: H,
    ) -> Result<T, SipRepoError>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<T, SipRepoError>,
        H: FnOnce(&mut Transaction<'_>) -> Result<(), SipRepoError>,
    {
        let mut connection = self.pool.try_get_conn(SIP_DB_POOL_WAIT_TIMEOUT)?;
        let mut transaction = connection.start_transaction(TxOpts::default())?;
        let value = match operation(&mut transaction) {
            Ok(value) => value,
            Err(error) => {
                let _ = transaction.rollback();
                return Err(error);
            }
        };
        if let Err(error) = before_commit(&mut transaction) {
            let _ = transaction.rollback();
            return Err(error);
        }
        transaction.commit()?;
        Ok(value)
    }
}

fn apply_posting_in_locked_state(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    header: &PlanHeader,
    state: &mut SipHoldingState,
    key: &SipBatchKey,
    posting: &SipBatchPosting,
) -> Result<(ApplySipPostingResult, bool), SipRepoError> {
    let previous_watermark = state.current_watermark();
    let outcome = state.apply_batch(key, posting.clone())?;
    let projection = state.projection()?;
    let account_watermark = state.current_watermark();
    match outcome {
        SipApplyOutcome::AlreadyApplied { .. } => Ok((
            ApplySipPostingResult {
                outcome,
                projection,
                account_watermark,
            },
            false,
        )),
        SipApplyOutcome::Applied { sequence } => {
            let batch = state.batch(key).ok_or(SipRepoError::NotFound)?;
            update_batch_applied(transaction, user_id, key, batch)?;
            update_account_watermark(transaction, user_id, previous_watermark, sequence)?;
            advance_plan_confirmed(
                transaction,
                user_id,
                &header.plan_id,
                header,
                &batch.occurrence,
            )?;
            Ok((
                ApplySipPostingResult {
                    outcome,
                    projection,
                    account_watermark,
                },
                true,
            ))
        }
    }
}

fn validate_worker_id(worker_id: &str) -> Result<(), SipRepoError> {
    if worker_id.is_empty()
        || worker_id.len() > 128
        || !worker_id.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err(SipRepoError::InvalidInput(
            "worker_id must contain 1-128 printable ASCII characters".to_string(),
        ));
    }
    Ok(())
}

fn validate_lease_ttl(lease_ttl_seconds: i64) -> Result<(), SipRepoError> {
    if !(SIP_MIN_LEASE_TTL_SECONDS..=SIP_MAX_LEASE_TTL_SECONDS).contains(&lease_ttl_seconds) {
        return Err(SipRepoError::InvalidInput(format!(
            "lease_ttl_seconds must be between {SIP_MIN_LEASE_TTL_SECONDS} and {SIP_MAX_LEASE_TTL_SECONDS}"
        )));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn insert_job_event(
    transaction: &mut Transaction<'_>,
    key: &SipJobKey,
    event: &str,
    from_state: Option<SipJobState>,
    to_state: Option<SipJobState>,
    reason: Option<&str>,
    attempt: Option<u32>,
    actor_type: &str,
    actor: &str,
    message: Option<&str>,
    now: DateTime<Utc>,
) -> Result<(), SipRepoError> {
    let event = event.chars().take(32).collect::<String>();
    let reason = reason.map(|value| value.chars().take(48).collect::<String>());
    let actor_type = actor_type.chars().take(16).collect::<String>();
    let actor = actor.chars().take(128).collect::<String>();
    let message = message.map(|value| value.chars().take(500).collect::<String>());
    transaction.exec_drop(
        "INSERT INTO sip_job_events \
         (user_id, plan_id, effective_date, event, from_state, to_state, reason, attempt, \
          actor_type, actor, message, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        (
            key.user_id,
            key.plan_id.as_str(),
            format_date(key.effective_date),
            event.as_str(),
            from_state.map(SipJobState::as_sql),
            to_state.map(SipJobState::as_sql),
            reason.as_deref(),
            attempt,
            actor_type.as_str(),
            actor.as_str(),
            message.as_deref(),
            format_timestamp(now),
        ),
    )?;
    Ok(())
}

fn validate_admin_actor(actor: &str) -> Result<String, SipRepoError> {
    let actor = actor.trim();
    if actor.is_empty() || actor.chars().count() > 64 {
        return Err(SipRepoError::InvalidInput("管理员身份无效。".to_string()));
    }
    Ok(actor.to_string())
}

fn validate_admin_reason(reason: &str) -> Result<String, SipRepoError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(SipRepoError::InvalidInput("请填写操作原因。".to_string()));
    }
    Ok(reason.chars().take(300).collect())
}

fn validate_retry_delay(command: &SipReleaseJobCommand) -> Result<Option<i64>, SipRepoError> {
    if !command.disposition.is_retry_due() {
        if command.retry_after_seconds.is_some() {
            return Err(SipRepoError::InvalidInput(
                "terminal job disposition cannot set retry_after_seconds".to_string(),
            ));
        }
        return Ok(None);
    }
    match command.retry_after_seconds {
        Some(delay) if !(0..=SIP_MAX_RETRY_DELAY_SECONDS).contains(&delay) => {
            Err(SipRepoError::InvalidInput(format!(
                "retry_after_seconds must be between 0 and {SIP_MAX_RETRY_DELAY_SECONDS}"
            )))
        }
        value => Ok(value),
    }
}

fn default_retry_delay(disposition: SipJobDisposition, attempts: u32) -> i64 {
    match disposition {
        SipJobDisposition::WaitingForNav => SIP_NAV_WAIT_SECONDS,
        SipJobDisposition::RetryableExternal
        | SipJobDisposition::RetryableDatabase
        | SipJobDisposition::ManualHoldingConflict => {
            let exponent = attempts.saturating_sub(1).min(20);
            let multiplier = 1_i64.checked_shl(exponent).unwrap_or(SIP_RETRY_MAX_SECONDS);
            SIP_RETRY_BASE_SECONDS
                .saturating_mul(multiplier)
                .min(SIP_RETRY_MAX_SECONDS)
        }
        SipJobDisposition::PermanentInput
        | SipJobDisposition::PlanStopped
        | SipJobDisposition::BatchClosed => 0,
    }
}

fn ensure_active_lease(
    job: &SipJobSnapshot,
    lease: &SipJobLease,
    now: DateTime<Utc>,
) -> Result<(), SipRepoError> {
    if job.state != SipJobState::Leased
        || job.lease_token != lease.token
        || job.lease_owner.as_deref() != Some(lease.worker_id.as_str())
    {
        return Err(SipRepoError::JobLeaseLost);
    }
    let expires_at = job
        .lease_expires_at
        .ok_or_else(|| SipRepoError::CorruptData("leased job missing expiry".to_string()))?;
    if expires_at <= now {
        return Err(SipRepoError::JobLeaseExpired);
    }
    Ok(())
}

fn lock_job_snapshot(
    transaction: &mut Transaction<'_>,
    key: &SipJobKey,
) -> Result<SipJobSnapshot, SipRepoError> {
    load_job_snapshot(transaction, key, true)
}

fn load_job_snapshot(
    transaction: &mut Transaction<'_>,
    key: &SipJobKey,
    for_update: bool,
) -> Result<SipJobSnapshot, SipRepoError> {
    let sql = format!(
        "SELECT state, reason, attempts, lease_owner, lease_token, \
         DATE_FORMAT(lease_expires_at, '%Y-%m-%dT%H:%i:%s.%f'), \
         DATE_FORMAT(next_attempt_at, '%Y-%m-%dT%H:%i:%s.%f'), \
         DATE_FORMAT(completed_at, '%Y-%m-%dT%H:%i:%s.%f') \
         FROM sip_batch_jobs WHERE user_id = ? AND plan_id = ? AND effective_date = ?{}",
        if for_update { " FOR UPDATE" } else { "" }
    );
    let row: Option<SipJobSnapshotRow> = transaction.exec_first(
        &sql,
        (
            key.user_id,
            key.plan_id.as_str(),
            format_date(key.effective_date),
        ),
    )?;
    let Some((
        state,
        reason,
        attempts,
        lease_owner,
        lease_token,
        lease_expires_at,
        next_attempt_at,
        completed_at,
    )) = row
    else {
        return Err(SipRepoError::JobNotFound);
    };
    let state = SipJobState::from_sql(&state)
        .ok_or_else(|| SipRepoError::CorruptData(format!("unknown SIP job state {state}")))?;
    let reason = reason
        .as_deref()
        .map(|value| {
            SipJobReason::from_sql(value)
                .ok_or_else(|| SipRepoError::CorruptData(format!("unknown SIP job reason {value}")))
        })
        .transpose()?;
    Ok(SipJobSnapshot {
        key: key.clone(),
        state,
        reason,
        attempts,
        lease_owner,
        lease_token,
        lease_expires_at: parse_optional_timestamp(lease_expires_at, "lease_expires_at")?,
        next_attempt_at: parse_optional_timestamp(next_attempt_at, "next_attempt_at")?,
        completed_at: parse_optional_timestamp(completed_at, "completed_at")?,
    })
}

fn ensure_pending_job(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    effective_date: NaiveDate,
) -> Result<(), SipRepoError> {
    transaction.exec_drop(
        "INSERT IGNORE INTO sip_batch_jobs \
         (user_id, plan_id, effective_date, state) VALUES (?, ?, ?, 'ready')",
        (user_id, plan_id, format_date(effective_date)),
    )?;
    Ok(())
}

fn close_jobs_for_batch(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    key: &SipBatchKey,
) -> Result<(), SipRepoError> {
    transaction.exec_drop(
        "UPDATE sip_batch_jobs SET state = 'cancelled', reason = 'batch_closed', \
         lease_owner = NULL, lease_expires_at = NULL, next_attempt_at = NULL, \
         updated_at = NOW(3) \
         WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
         AND state IN ('ready', 'leased', 'waiting', 'retry_scheduled')",
        (
            user_id,
            key.plan_id.as_str(),
            format_date(key.effective_date),
        ),
    )?;
    Ok(())
}

fn snapshot_with_revision(header: PlanHeader, revision: u64, plan: SipPlan) -> SipPlanSnapshot {
    SipPlanSnapshot {
        plan_id: header.plan_id,
        fund_code: header.fund_code,
        revision,
        confirmed_through: header.confirmed_through,
        schedule_scanned_through: header.schedule_scanned_through,
        plan,
    }
}

fn validate_plan_id(plan_id: &str) -> Result<(), SipRepoError> {
    if plan_id.is_empty() || plan_id.len() > 64 || !plan_id.is_ascii() {
        return Err(SipRepoError::InvalidInput(
            "plan_id must contain 1-64 ASCII characters".to_string(),
        ));
    }
    Ok(())
}

fn validate_fund_code(fund_code: &str) -> Result<(), SipRepoError> {
    if fund_code.is_empty() || fund_code.len() > 16 || !fund_code.is_ascii() {
        return Err(SipRepoError::InvalidInput(
            "fund_code must contain 1-16 ASCII characters".to_string(),
        ));
    }
    Ok(())
}

fn validate_occurrence(plan_id: &str, occurrence: &SipOccurrence) -> Result<(), SipRepoError> {
    let mut state = SipHoldingState::new(SipManualBaseline::default())?;
    state.register_batch(plan_id, occurrence.clone())?;
    Ok(())
}

fn ensure_revision(header: &PlanHeader, expected: u64) -> Result<(), SipRepoError> {
    if header.revision != expected {
        return Err(SipRepoError::RevisionConflict {
            current_revision: header.revision,
        });
    }
    Ok(())
}

fn register_batch_locked(
    transaction: &mut Transaction<'_>,
    command: &RegisterSipBatchCommand,
    header: &mut PlanHeader,
) -> Result<(RegisterSipBatchResult, bool), SipRepoError> {
    validate_plan_version_terms(
        transaction,
        command.user_id,
        &command.plan_id,
        &command.plan_occurrence,
    )?;
    let records = load_fund_batches(transaction, command.user_id, &header.fund_code, true)?;
    let key = SipBatchKey {
        plan_id: command.plan_id.clone(),
        effective_date: command.plan_occurrence.occurrence.effective_date,
    };
    if let Some(existing) = records.iter().find(|record| {
        record.plan_id == key.plan_id
            && record.plan_occurrence.occurrence.effective_date == key.effective_date
    }) {
        if existing.plan_occurrence == command.plan_occurrence {
            if existing.status == SipBatchStatus::Pending {
                ensure_pending_job(
                    transaction,
                    command.user_id,
                    &key.plan_id,
                    key.effective_date,
                )?;
            }
            return Ok((
                RegisterSipBatchResult {
                    status: existing.status,
                    created: false,
                },
                false,
            ));
        }
        return Err(SipRepoError::BatchKeyConflict {
            plan_id: key.plan_id,
            effective_date: key.effective_date,
        });
    }

    insert_pending_batch(
        transaction,
        command.user_id,
        &command.plan_id,
        &header.fund_code,
        &command.plan_occurrence,
    )?;
    ensure_pending_job(
        transaction,
        command.user_id,
        &command.plan_id,
        command.plan_occurrence.occurrence.effective_date,
    )?;
    if advance_plan_confirmed(
        transaction,
        command.user_id,
        &command.plan_id,
        header,
        &command.plan_occurrence.occurrence,
    )? {
        header.confirmed_through = command
            .plan_occurrence
            .occurrence
            .scheduled_dates
            .iter()
            .max()
            .copied()
            .or(header.confirmed_through);
    }
    Ok((
        RegisterSipBatchResult {
            status: SipBatchStatus::Pending,
            created: true,
        },
        true,
    ))
}

fn account_exists(transaction: &mut Transaction<'_>, user_id: u64) -> Result<bool, SipRepoError> {
    let found: Option<u8> =
        transaction.exec_first("SELECT 1 FROM app_users WHERE id = ? LIMIT 1", (user_id,))?;
    Ok(found.is_some())
}

fn lock_account(transaction: &mut Transaction<'_>, user_id: u64) -> Result<(), SipRepoError> {
    let found: Option<u8> = transaction.exec_first(
        "SELECT 1 FROM app_users WHERE id = ? FOR UPDATE",
        (user_id,),
    )?;
    if found.is_none() {
        return Err(SipRepoError::NotFound);
    }
    Ok(())
}

fn lock_fund_plans(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
) -> Result<(), SipRepoError> {
    let _: Vec<String> = transaction.exec(
        "SELECT plan_id FROM sip_plans \
         WHERE user_id = ? AND fund_code = ? ORDER BY plan_id FOR UPDATE",
        (user_id, fund_code),
    )?;
    Ok(())
}

fn lock_plan(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
) -> Result<PlanHeader, SipRepoError> {
    load_plan_header(transaction, user_id, plan_id, true)
}

fn load_plan_header(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    for_update: bool,
) -> Result<PlanHeader, SipRepoError> {
    let sql = format!(
        "SELECT fund_code, revision, \
         DATE_FORMAT(confirmed_through, '%Y-%m-%d'), \
         DATE_FORMAT(schedule_scanned_through, '%Y-%m-%d') \
         FROM sip_plans WHERE user_id = ? AND plan_id = ?{}",
        if for_update { " FOR UPDATE" } else { "" }
    );
    let row: Option<(String, u64, Option<String>, Option<String>)> =
        transaction.exec_first(&sql, (user_id, plan_id))?;
    let Some((fund_code, revision, confirmed, scanned)) = row else {
        return Err(SipRepoError::NotFound);
    };
    Ok(PlanHeader {
        plan_id: plan_id.to_string(),
        fund_code,
        revision,
        confirmed_through: parse_optional_date(confirmed, "confirmed_through")?,
        schedule_scanned_through: parse_optional_date(scanned, "schedule_scanned_through")?,
    })
}

fn load_plan_record_view(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
) -> Result<SipPlanRecordView, SipRepoError> {
    let row: Option<PlanRecordHeaderRow> = transaction.exec_first(
        "SELECT fund_code, revision, DATE_FORMAT(confirmed_through, '%Y-%m-%d'), \
             DATE_FORMAT(schedule_scanned_through, '%Y-%m-%d'), \
             DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f'), \
             DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%s.%f') \
             FROM sip_plans WHERE user_id = ? AND plan_id = ?",
        (user_id, plan_id),
    )?;
    let Some((fund_code, revision, confirmed, scanned, created_at, updated_at)) = row else {
        return Err(SipRepoError::NotFound);
    };
    let plan = load_plan_aggregate(transaction, user_id, plan_id)?;
    Ok(SipPlanRecordView {
        snapshot: SipPlanSnapshot {
            plan_id: plan_id.to_string(),
            fund_code,
            revision,
            confirmed_through: parse_optional_date(confirmed, "confirmed_through")?,
            schedule_scanned_through: parse_optional_date(scanned, "schedule_scanned_through")?,
            plan,
        },
        created_at,
        updated_at,
    })
}

fn load_plan_aggregate(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
) -> Result<SipPlan, SipRepoError> {
    let version_rows: Vec<(u64, String, String, String, String)> = transaction.exec(
        "SELECT version, DATE_FORMAT(effective_from, '%Y-%m-%d'), schedule_json, \
         CAST(amount AS CHAR), CAST(fee_rate AS CHAR) \
         FROM sip_plan_versions WHERE user_id = ? AND plan_id = ? ORDER BY version",
        (user_id, plan_id),
    )?;
    let mut versions = Vec::with_capacity(version_rows.len());
    for (version, effective_from, schedule, amount, fee_rate) in version_rows {
        versions.push(SipPlanVersion::new(
            version,
            parse_db_date(&effective_from, "effective_from")?,
            serde_json::from_str::<SipSchedule>(&schedule).map_err(|error| {
                SipRepoError::CorruptData(format!("invalid schedule_json: {error}"))
            })?,
            parse_db_decimal(&amount, "amount")?,
            parse_db_decimal(&fee_rate, "fee_rate")?,
        )?);
    }
    let status_rows: Vec<(String, String)> = transaction.exec(
        "SELECT DATE_FORMAT(effective_from, '%Y-%m-%d'), status \
         FROM sip_plan_status_changes WHERE user_id = ? AND plan_id = ? \
         ORDER BY effective_from",
        (user_id, plan_id),
    )?;
    let mut status_changes = Vec::with_capacity(status_rows.len());
    for (effective_from, status) in status_rows {
        status_changes.push(SipStatusChange {
            effective_from: parse_db_date(&effective_from, "status effective_from")?,
            status: plan_status_from_sql(&status)?,
        });
    }
    Ok(SipPlan::restore(versions, status_changes)?)
}

pub(crate) fn load_manual_baseline(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
    for_update: bool,
) -> Result<SipManualBaseline, SipRepoError> {
    let sql = format!(
        "SELECT CAST(shares AS CHAR), CAST(cost_basis AS CHAR), watermark \
         FROM sip_manual_baselines WHERE user_id = ? AND fund_code = ?{}",
        if for_update { " FOR UPDATE" } else { "" }
    );
    let row: Option<(String, Option<String>, u64)> =
        transaction.exec_first(&sql, (user_id, fund_code))?;
    match row {
        Some((shares, cost_basis, watermark)) => Ok(SipManualBaseline::new(
            parse_db_decimal(&shares, "manual shares")?,
            cost_basis
                .as_deref()
                .map(|value| parse_db_decimal(value, "manual cost_basis"))
                .transpose()?,
            watermark,
        )?),
        None => Ok(SipManualBaseline::default()),
    }
}

fn load_holding_state(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
    for_update: bool,
) -> Result<SipHoldingState, SipRepoError> {
    let account_watermark = if for_update {
        transaction.exec_drop(
            "INSERT INTO sip_account_state (user_id, committed_watermark) \
             VALUES (?, 0) \
             ON DUPLICATE KEY UPDATE committed_watermark = committed_watermark",
            (user_id,),
        )?;
        transaction
            .exec_first::<u64, _, _>(
                "SELECT committed_watermark FROM sip_account_state \
                 WHERE user_id = ? FOR UPDATE",
                (user_id,),
            )?
            .ok_or_else(|| SipRepoError::CorruptData("missing account watermark".to_string()))?
    } else {
        transaction
            .exec_first::<u64, _, _>(
                "SELECT committed_watermark FROM sip_account_state WHERE user_id = ?",
                (user_id,),
            )?
            .unwrap_or(0)
    };
    let manual = load_manual_baseline(transaction, user_id, fund_code, for_update)?;
    let records = load_fund_batches(transaction, user_id, fund_code, for_update)?;
    let batches = records.iter().map(batch_record_to_core).collect::<Vec<_>>();
    Ok(SipHoldingState::restore(
        manual,
        account_watermark,
        batches,
    )?)
}

pub(crate) fn account_projections_in_tx(
    transaction: &mut Transaction<'_>,
    user_id: u64,
) -> Result<Vec<SipFundProjection>, SipRepoError> {
    let fund_codes: Vec<String> = transaction.exec(
        "SELECT fund_code FROM sip_manual_baselines WHERE user_id = ? \
         UNION \
         SELECT fund_code FROM sip_batches WHERE user_id = ? AND sequence IS NOT NULL \
         ORDER BY fund_code",
        (user_id, user_id),
    )?;
    let mut projections = Vec::with_capacity(fund_codes.len());
    for fund_code in fund_codes {
        let state = load_holding_state(transaction, user_id, &fund_code, false)?;
        projections.push(SipFundProjection {
            fund_code,
            projection: state.projection()?,
        });
    }
    Ok(projections)
}

fn load_fund_batches(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
    for_update: bool,
) -> Result<Vec<SipBatchRecord>, SipRepoError> {
    let sql = format!(
        "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d'), \
         calendar_version, scheduled_dates_json, plan_version, \
         CAST(planned_amount AS CHAR), CAST(planned_fee_rate AS CHAR), \
         status, sequence, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
         CAST(nav AS CHAR), CAST(posting_amount AS CHAR), \
         CAST(posting_fee_rate AS CHAR), CAST(posting_shares AS CHAR), \
         CAST(posting_cost_basis_delta AS CHAR), \
         DATE_FORMAT(applied_at, '%Y-%m-%dT%H:%i:%s.%f'), \
         DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f'), \
         DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%s.%f') \
         FROM sip_batches FORCE INDEX (idx_sip_batch_account_fund_date) \
         WHERE user_id = ? AND fund_code = ? \
         ORDER BY effective_date, plan_id{}",
        if for_update { " FOR UPDATE" } else { "" }
    );
    let rows: Vec<Row> = transaction.exec(&sql, (user_id, fund_code))?;
    rows.iter()
        .map(|row| decode_batch_row(row, user_id, fund_code))
        .collect()
}

fn load_plan_batch_page(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    before: Option<NaiveDate>,
    limit: u32,
) -> Result<Vec<SipBatchRecord>, SipRepoError> {
    let select = "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d'), \
                  calendar_version, scheduled_dates_json, plan_version, \
                  CAST(planned_amount AS CHAR), CAST(planned_fee_rate AS CHAR), \
                  status, sequence, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
                  CAST(nav AS CHAR), CAST(posting_amount AS CHAR), \
                  CAST(posting_fee_rate AS CHAR), CAST(posting_shares AS CHAR), \
                  CAST(posting_cost_basis_delta AS CHAR), \
                  DATE_FORMAT(applied_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                  DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                  DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%s.%f') \
                  FROM sip_batches WHERE user_id = ? AND plan_id = ? AND fund_code = ?";
    let rows: Vec<Row> = match before {
        Some(before) => transaction.exec(
            format!("{select} AND effective_date < ? ORDER BY effective_date DESC LIMIT {limit}"),
            (user_id, plan_id, fund_code, format_date(before)),
        )?,
        None => transaction.exec(
            format!("{select} ORDER BY effective_date DESC LIMIT {limit}"),
            (user_id, plan_id, fund_code),
        )?,
    };
    rows.iter()
        .map(|row| decode_batch_row(row, user_id, fund_code))
        .collect()
}

fn load_plan_batch_page_window(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    offset: u64,
    limit: u32,
) -> Result<Vec<SipBatchRecord>, SipRepoError> {
    let select = "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d'), \
                  calendar_version, scheduled_dates_json, plan_version, \
                  CAST(planned_amount AS CHAR), CAST(planned_fee_rate AS CHAR), \
                  status, sequence, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
                  CAST(nav AS CHAR), CAST(posting_amount AS CHAR), \
                  CAST(posting_fee_rate AS CHAR), CAST(posting_shares AS CHAR), \
                  CAST(posting_cost_basis_delta AS CHAR), \
                  DATE_FORMAT(applied_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                  DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                  DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%s.%f') \
                  FROM sip_batches WHERE user_id = ? AND plan_id = ? AND fund_code = ?";
    let rows: Vec<Row> = transaction.exec(
        format!("{select} ORDER BY effective_date DESC LIMIT {limit} OFFSET {offset}"),
        (user_id, plan_id, fund_code),
    )?;
    rows.iter()
        .map(|row| decode_batch_row(row, user_id, fund_code))
        .collect()
}

fn load_plan_batch(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    effective_date: NaiveDate,
) -> Result<Option<SipBatchRecord>, SipRepoError> {
    let row: Option<Row> = transaction.exec_first(
        "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d'), \
         calendar_version, scheduled_dates_json, plan_version, \
         CAST(planned_amount AS CHAR), CAST(planned_fee_rate AS CHAR), \
         status, sequence, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
         CAST(nav AS CHAR), CAST(posting_amount AS CHAR), \
         CAST(posting_fee_rate AS CHAR), CAST(posting_shares AS CHAR), \
         CAST(posting_cost_basis_delta AS CHAR), \
         DATE_FORMAT(applied_at, '%Y-%m-%dT%H:%i:%s.%f'), \
         DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s.%f'), \
         DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%s.%f') \
         FROM sip_batches \
         WHERE user_id = ? AND plan_id = ? AND fund_code = ? AND effective_date = ?",
        (user_id, plan_id, fund_code, format_date(effective_date)),
    )?;
    row.map(|row| decode_batch_row(&row, user_id, fund_code))
        .transpose()
}

fn decode_batch_row(
    row: &Row,
    user_id: u64,
    fund_code: &str,
) -> Result<SipBatchRecord, SipRepoError> {
    let plan_id: String = required(row, 0, "plan_id")?;
    let effective_date = parse_db_date(
        &required::<String>(row, 1, "effective_date")?,
        "effective_date",
    )?;
    let calendar_version: u64 = required(row, 2, "calendar_version")?;
    let scheduled_json: String = required(row, 3, "scheduled_dates_json")?;
    let scheduled_dates: Vec<NaiveDate> =
        serde_json::from_str(&scheduled_json).map_err(|error| {
            SipRepoError::CorruptData(format!("invalid scheduled_dates_json: {error}"))
        })?;
    let plan_version: u64 = required(row, 4, "plan_version")?;
    let planned_amount = parse_db_decimal(
        &required::<String>(row, 5, "planned_amount")?,
        "planned_amount",
    )?;
    let planned_fee_rate = parse_db_decimal(
        &required::<String>(row, 6, "planned_fee_rate")?,
        "planned_fee_rate",
    )?;
    let status = batch_status_from_sql(&required::<String>(row, 7, "status")?)?;
    let sequence: Option<u64> = optional(row, 8, "sequence")?;
    let nav_date = parse_optional_date(optional::<String>(row, 9, "nav_date")?, "nav_date")?;
    let nav = parse_optional_decimal(optional(row, 10, "nav")?, "nav")?;
    let posting_amount =
        parse_optional_decimal(optional(row, 11, "posting_amount")?, "posting_amount")?;
    let posting_fee_rate =
        parse_optional_decimal(optional(row, 12, "posting_fee_rate")?, "posting_fee_rate")?;
    let posting_shares =
        parse_optional_decimal(optional(row, 13, "posting_shares")?, "posting_shares")?;
    let posting_cost_basis_delta = parse_optional_decimal(
        optional(row, 14, "posting_cost_basis_delta")?,
        "posting_cost_basis_delta",
    )?;
    let applied_at: Option<String> = optional(row, 15, "applied_at")?;
    let created_at: String = required(row, 16, "created_at")?;
    let updated_at: String = required(row, 17, "updated_at")?;

    let posting_present = nav_date.is_some()
        || nav.is_some()
        || posting_amount.is_some()
        || posting_fee_rate.is_some()
        || posting_shares.is_some()
        || posting_cost_basis_delta.is_some();
    let posting = if posting_present {
        Some(SipBatchPosting {
            effective_date,
            nav_date: nav_date
                .ok_or_else(|| SipRepoError::CorruptData("posting missing nav_date".to_string()))?,
            nav: nav.ok_or_else(|| SipRepoError::CorruptData("posting missing nav".to_string()))?,
            amount: posting_amount
                .ok_or_else(|| SipRepoError::CorruptData("posting missing amount".to_string()))?,
            fee_rate: posting_fee_rate
                .ok_or_else(|| SipRepoError::CorruptData("posting missing fee_rate".to_string()))?,
            shares: posting_shares
                .ok_or_else(|| SipRepoError::CorruptData("posting missing shares".to_string()))?,
            cost_basis_delta: posting_cost_basis_delta.ok_or_else(|| {
                SipRepoError::CorruptData("posting missing cost_basis_delta".to_string())
            })?,
        })
    } else {
        None
    };
    Ok(SipBatchRecord {
        user_id,
        plan_id,
        fund_code: fund_code.to_string(),
        plan_occurrence: SipPlanOccurrence {
            occurrence: SipOccurrence {
                effective_date,
                scheduled_dates,
                calendar_version,
            },
            plan_version,
            amount: planned_amount,
            fee_rate: planned_fee_rate,
        },
        status,
        sequence,
        posting,
        applied_at,
        created_at,
        updated_at,
    })
}

fn load_nav_sources(
    transaction: &mut Transaction<'_>,
    fund_code: &str,
    nav_dates: &[NaiveDate],
) -> Result<HashMap<NaiveDate, String>, SipRepoError> {
    let mut unique = nav_dates.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.is_empty() {
        return Ok(HashMap::new());
    }
    let placeholders = vec!["?"; unique.len()].join(",");
    let sql = format!(
        "SELECT DATE_FORMAT(nav_date, '%Y-%m-%d'), source_name \
         FROM sip_official_nav_archive WHERE fund_code = ? AND nav_date IN ({placeholders})"
    );
    let date_strings: Vec<String> = unique.iter().map(|date| format_date(*date)).collect();
    let mut params: Vec<mysql::Value> = Vec::with_capacity(unique.len() + 1);
    params.push(mysql::Value::from(fund_code));
    for date in &date_strings {
        params.push(mysql::Value::from(date.as_str()));
    }
    let rows: Vec<(String, String)> = transaction.exec(sql, mysql::Params::Positional(params))?;
    let mut sources = HashMap::with_capacity(rows.len());
    for (date, source_name) in rows {
        sources.insert(parse_db_date(&date, "nav_date")?, source_name);
    }
    Ok(sources)
}

fn projection_from_parts(
    shares: Decimal,
    cost_basis: Option<Decimal>,
) -> Result<SipHoldingProjection, SipRepoError> {
    let cost_per_share = match (cost_basis, shares) {
        (Some(basis), shares) if shares > Decimal::ZERO => Some(
            basis
                .checked_div(shares)
                .ok_or(SipError::ArithmeticOverflow)?,
        ),
        _ => None,
    };
    Ok(SipHoldingProjection {
        shares,
        cost_basis,
        cost_per_share,
    })
}

fn holding_projections_for_batches(
    manual: &SipManualBaseline,
    all_batches: &[SipBatch],
    requested_sequences: &[u64],
) -> Result<HashMap<u64, (SipHoldingProjection, SipHoldingProjection)>, SipRepoError> {
    let mut targets = requested_sequences.to_vec();
    targets.sort_unstable();
    targets.dedup();
    let mut projections = HashMap::with_capacity(targets.len());
    for sequence in targets.iter().copied() {
        if sequence == 0 {
            return Err(SipRepoError::CorruptData(
                "batch sequence must be positive".to_string(),
            ));
        }
    }
    let mut applied = all_batches
        .iter()
        .filter_map(|batch| {
            (batch.status == SipBatchStatus::Applied)
                .then_some(batch.sequence)
                .flatten()
                .map(|sequence| (sequence, batch))
        })
        .filter(|(sequence, _)| *sequence > manual.watermark)
        .collect::<Vec<_>>();
    applied.sort_unstable_by_key(|(sequence, _)| *sequence);

    let mut shares = manual.shares;
    let mut cost_basis = if shares == Decimal::ZERO {
        Some(Decimal::ZERO)
    } else {
        manual.cost_basis
    };
    let mut applied_index = 0usize;
    for target in targets {
        while let Some((sequence, batch)) = applied.get(applied_index) {
            if *sequence >= target {
                break;
            }
            let posting = batch.posting.as_ref().ok_or_else(|| {
                SipRepoError::CorruptData("applied batch missing posting".to_string())
            })?;
            shares = shares
                .checked_add(posting.shares)
                .ok_or(SipError::ArithmeticOverflow)?;
            if let Some(basis) = cost_basis.as_mut() {
                *basis = basis
                    .checked_add(posting.cost_basis_delta)
                    .ok_or(SipError::ArithmeticOverflow)?;
            }
            applied_index += 1;
        }
        let before = projection_from_parts(shares, cost_basis)?;
        if let Some((sequence, batch)) = applied.get(applied_index) {
            if *sequence == target {
                let posting = batch.posting.as_ref().ok_or_else(|| {
                    SipRepoError::CorruptData("applied batch missing posting".to_string())
                })?;
                shares = shares
                    .checked_add(posting.shares)
                    .ok_or(SipError::ArithmeticOverflow)?;
                if let Some(basis) = cost_basis.as_mut() {
                    *basis = basis
                        .checked_add(posting.cost_basis_delta)
                        .ok_or(SipError::ArithmeticOverflow)?;
                }
                applied_index += 1;
            }
        }
        let after = projection_from_parts(shares, cost_basis)?;
        projections.insert(target, (before, after));
    }
    Ok(projections)
}

fn build_batch_explanation(
    manual: &SipManualBaseline,
    projections: &HashMap<u64, (SipHoldingProjection, SipHoldingProjection)>,
    nav_sources: &HashMap<NaiveDate, String>,
    record: SipBatchRecord,
) -> Result<SipBatchExplanationRecord, SipRepoError> {
    let nav_source = record
        .posting
        .as_ref()
        .and_then(|posting| nav_sources.get(&posting.nav_date).cloned());
    let absorbed = record
        .sequence
        .is_some_and(|sequence| sequence <= manual.watermark);
    let (holding_before, holding_after) = match record.sequence {
        Some(sequence) => {
            let (before, after) = projections.get(&sequence).cloned().ok_or_else(|| {
                SipRepoError::CorruptData(format!(
                    "missing holding projection for batch sequence {sequence}"
                ))
            })?;
            (Some(before), Some(after))
        }
        None => (None, None),
    };
    Ok(SipBatchExplanationRecord {
        batch: record,
        nav_source,
        holding_before,
        holding_after,
        absorbed,
    })
}

fn batch_record_to_core(record: &SipBatchRecord) -> SipBatch {
    SipBatch {
        key: SipBatchKey {
            plan_id: record.plan_id.clone(),
            effective_date: record.plan_occurrence.occurrence.effective_date,
        },
        occurrence: record.plan_occurrence.occurrence.clone(),
        status: record.status,
        sequence: record.sequence,
        posting: record.posting.clone(),
    }
}

fn insert_plan_version(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    version: &SipPlanVersion,
) -> Result<(), SipRepoError> {
    let schedule_json = serde_json::to_string(&version.schedule).map_err(|error| {
        SipRepoError::CorruptData(format!("cannot serialize schedule: {error}"))
    })?;
    transaction.exec_drop(
        "INSERT INTO sip_plan_versions \
         (user_id, plan_id, version, effective_from, schedule_json, amount, fee_rate) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        (
            user_id,
            plan_id,
            version.version,
            format_date(version.effective_from),
            schedule_json,
            version.amount.to_string(),
            version.fee_rate.to_string(),
        ),
    )?;
    Ok(())
}

fn validate_plan_version_terms(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    occurrence: &SipPlanOccurrence,
) -> Result<(), SipRepoError> {
    let row: Option<(String, String)> = transaction.exec_first(
        "SELECT CAST(amount AS CHAR), CAST(fee_rate AS CHAR) \
         FROM sip_plan_versions \
         WHERE user_id = ? AND plan_id = ? AND version = ?",
        (user_id, plan_id, occurrence.plan_version),
    )?;
    let Some((amount, fee_rate)) = row else {
        return Err(SipRepoError::InvalidInput(
            "plan occurrence references an unknown plan version".to_string(),
        ));
    };
    if parse_db_decimal(&amount, "plan version amount")? != occurrence.amount
        || parse_db_decimal(&fee_rate, "plan version fee_rate")? != occurrence.fee_rate
    {
        return Err(SipRepoError::InvalidInput(
            "plan occurrence terms do not match its plan version".to_string(),
        ));
    }
    Ok(())
}

fn insert_pending_batch(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    plan_occurrence: &SipPlanOccurrence,
) -> Result<(), SipRepoError> {
    let scheduled_dates_json = serde_json::to_string(&plan_occurrence.occurrence.scheduled_dates)
        .map_err(|error| {
        SipRepoError::CorruptData(format!("cannot serialize scheduled dates: {error}"))
    })?;
    transaction.exec_drop(
        "INSERT INTO sip_batches \
         (user_id, plan_id, fund_code, effective_date, plan_version, calendar_version, \
          scheduled_dates_json, planned_amount, planned_fee_rate, status) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending')",
        (
            user_id,
            plan_id,
            fund_code,
            format_date(plan_occurrence.occurrence.effective_date),
            plan_occurrence.plan_version,
            plan_occurrence.occurrence.calendar_version,
            scheduled_dates_json,
            plan_occurrence.amount.to_string(),
            plan_occurrence.fee_rate.to_string(),
        ),
    )?;
    Ok(())
}

fn update_plan_revision(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    expected_revision: u64,
    revision: u64,
) -> Result<(), SipRepoError> {
    let affected = {
        let result = transaction.exec_iter(
            "UPDATE sip_plans SET revision = ?, updated_at = NOW(3) \
             WHERE user_id = ? AND plan_id = ? AND revision = ?",
            (revision, user_id, plan_id, expected_revision),
        )?;
        result.affected_rows()
    };
    if affected != 1 {
        let current: Option<u64> = transaction.exec_first(
            "SELECT revision FROM sip_plans WHERE user_id = ? AND plan_id = ?",
            (user_id, plan_id),
        )?;
        return Err(match current {
            Some(current_revision) => SipRepoError::RevisionConflict { current_revision },
            None => SipRepoError::NotFound,
        });
    }
    Ok(())
}

fn advance_plan_confirmed(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    plan_id: &str,
    header: &PlanHeader,
    occurrence: &SipOccurrence,
) -> Result<bool, SipRepoError> {
    let latest = occurrence
        .scheduled_dates
        .iter()
        .max()
        .copied()
        .ok_or_else(|| {
            SipRepoError::CorruptData("batch occurrence has no scheduled dates".to_string())
        })?;
    if header
        .confirmed_through
        .is_some_and(|confirmed| latest <= confirmed)
    {
        return Ok(false);
    }
    transaction.exec_drop(
        "UPDATE sip_plans SET confirmed_through = ?, updated_at = NOW(3) \
         WHERE user_id = ? AND plan_id = ?",
        (format_date(latest), user_id, plan_id),
    )?;
    Ok(true)
}

fn update_batch_applied(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    key: &SipBatchKey,
    batch: &SipBatch,
) -> Result<(), SipRepoError> {
    let sequence = batch
        .sequence
        .ok_or_else(|| SipRepoError::CorruptData("applied batch missing sequence".to_string()))?;
    let posting = batch
        .posting
        .as_ref()
        .ok_or_else(|| SipRepoError::CorruptData("applied batch missing posting".to_string()))?;
    let affected = {
        let result = transaction.exec_iter(
            "UPDATE sip_batches SET status = 'applied', sequence = ?, \
             nav_date = ?, nav = ?, posting_amount = ?, posting_fee_rate = ?, \
             posting_shares = ?, posting_cost_basis_delta = ?, \
             applied_at = NOW(3), updated_at = NOW(3) \
             WHERE user_id = ? AND plan_id = ? AND effective_date = ? \
             AND status = 'pending'",
            (
                sequence,
                format_date(posting.nav_date),
                posting.nav.to_string(),
                posting.amount.to_string(),
                posting.fee_rate.to_string(),
                posting.shares.to_string(),
                posting.cost_basis_delta.to_string(),
                user_id,
                key.plan_id.as_str(),
                format_date(key.effective_date),
            ),
        )?;
        result.affected_rows()
    };
    if affected != 1 {
        return Err(SipRepoError::CorruptData(
            "batch changed while applying posting".to_string(),
        ));
    }
    Ok(())
}

fn update_batch_status(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    key: &SipBatchKey,
    status: SipBatchStatus,
) -> Result<(), SipRepoError> {
    let affected = {
        let result = transaction.exec_iter(
            "UPDATE sip_batches SET status = ?, updated_at = NOW(3) \
             WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
            (
                batch_status_to_sql(status),
                user_id,
                key.plan_id.as_str(),
                format_date(key.effective_date),
            ),
        )?;
        result.affected_rows()
    };
    if affected != 1 {
        return Err(SipRepoError::NotFound);
    }
    Ok(())
}

fn update_account_watermark(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    previous: u64,
    next: u64,
) -> Result<(), SipRepoError> {
    let affected = {
        let result = transaction.exec_iter(
            "UPDATE sip_account_state \
             SET committed_watermark = ?, \
                 projection_revision = projection_revision + 1, \
                 updated_at = NOW(3) \
             WHERE user_id = ? AND committed_watermark = ?",
            (next, user_id, previous),
        )?;
        result.affected_rows()
    };
    if affected != 1 {
        return Err(SipRepoError::CorruptData(
            "account watermark changed while applying posting".to_string(),
        ));
    }
    Ok(())
}

fn bump_projection_revision(
    transaction: &mut Transaction<'_>,
    user_id: u64,
) -> Result<(), SipRepoError> {
    let affected = {
        let result = transaction.exec_iter(
            "UPDATE sip_account_state \
             SET projection_revision = projection_revision + 1, updated_at = NOW(3) \
             WHERE user_id = ?",
            (user_id,),
        )?;
        result.affected_rows()
    };
    if affected != 1 {
        return Err(SipRepoError::CorruptData(
            "account state missing while bumping projection revision".to_string(),
        ));
    }
    Ok(())
}

/// 仅当该基金尚未受 SIP 管理（无底稿、且没有任何批次）时才播种底稿。
///
/// 已有批次（含待确认）时看板上的持仓可能已经是投影值，再用它播种会重复计入，
/// 因此这种情况下保持现状，由用户通过总持仓校准接口显式对齐。
fn seed_manual_baseline_if_unmanaged(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
    baseline: &SipManualBaseline,
) -> Result<bool, SipRepoError> {
    let existing_baseline: Option<u8> = transaction.exec_first(
        "SELECT 1 FROM sip_manual_baselines \
         WHERE user_id = ? AND fund_code = ? FOR UPDATE",
        (user_id, fund_code),
    )?;
    if existing_baseline.is_some() {
        return Ok(false);
    }
    let existing_batch: Option<u8> = transaction.exec_first(
        "SELECT 1 FROM sip_batches WHERE user_id = ? AND fund_code = ? LIMIT 1",
        (user_id, fund_code),
    )?;
    if existing_batch.is_some() {
        return Ok(false);
    }
    transaction.exec_drop(
        "INSERT INTO sip_account_state (user_id, committed_watermark) \
         VALUES (?, 0) \
         ON DUPLICATE KEY UPDATE committed_watermark = committed_watermark",
        (user_id,),
    )?;
    upsert_manual_baseline(transaction, user_id, fund_code, baseline)?;
    Ok(true)
}

pub(crate) fn upsert_manual_baseline(
    transaction: &mut Transaction<'_>,
    user_id: u64,
    fund_code: &str,
    baseline: &SipManualBaseline,
) -> Result<(), SipRepoError> {
    transaction.exec_drop(
        "INSERT INTO sip_manual_baselines \
         (user_id, fund_code, shares, cost_basis, watermark) \
         VALUES (?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE shares = VALUES(shares), \
         cost_basis = VALUES(cost_basis), watermark = VALUES(watermark), \
         updated_at = NOW(3)",
        (
            user_id,
            fund_code,
            baseline.shares.to_string(),
            baseline.cost_basis.map(|value| value.to_string()),
            baseline.watermark,
        ),
    )?;
    bump_projection_revision(transaction, user_id)?;
    Ok(())
}

fn required<T: FromValue>(row: &Row, index: usize, column: &str) -> Result<T, SipRepoError> {
    row.get::<T, _>(index)
        .ok_or_else(|| SipRepoError::CorruptData(format!("invalid column {column}")))
}

fn optional<T: FromValue>(
    row: &Row,
    index: usize,
    column: &str,
) -> Result<Option<T>, SipRepoError> {
    row.get::<Option<T>, _>(index)
        .ok_or_else(|| SipRepoError::CorruptData(format!("invalid column {column}")))
}

fn format_date(value: NaiveDate) -> String {
    value.format("%Y-%m-%d").to_string()
}

fn format_timestamp(value: DateTime<Utc>) -> String {
    value
        .naive_utc()
        .format("%Y-%m-%d %H:%M:%S%.3f")
        .to_string()
}

fn parse_optional_timestamp(
    value: Option<String>,
    column: &str,
) -> Result<Option<DateTime<Utc>>, SipRepoError> {
    value
        .as_deref()
        .map(|value| {
            let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
                .map_err(|error| SipRepoError::CorruptData(format!("invalid {column}: {error}")))?;
            Ok(DateTime::from_naive_utc_and_offset(naive, Utc))
        })
        .transpose()
}

fn parse_db_date(value: &str, column: &str) -> Result<NaiveDate, SipRepoError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|error| SipRepoError::CorruptData(format!("invalid {column}: {error}")))
}

fn parse_optional_date(
    value: Option<String>,
    column: &str,
) -> Result<Option<NaiveDate>, SipRepoError> {
    value
        .as_deref()
        .map(|value| parse_db_date(value, column))
        .transpose()
}

fn waiting_age_seconds(
    as_of_date: NaiveDate,
    effective_date: Option<&str>,
) -> Result<Option<i64>, SipRepoError> {
    effective_date
        .map(|value| parse_db_date(value, "oldest waiting effective_date"))
        .transpose()
        .map(|date| {
            date.map(|date| {
                (as_of_date - date)
                    .num_days()
                    .max(0)
                    .saturating_mul(24 * 60 * 60)
            })
        })
}

fn parse_db_decimal(value: &str, column: &str) -> Result<Decimal, SipRepoError> {
    Decimal::from_str(value)
        .map_err(|error| SipRepoError::CorruptData(format!("invalid {column}: {error}")))
}

fn parse_optional_decimal(
    value: Option<String>,
    column: &str,
) -> Result<Option<Decimal>, SipRepoError> {
    value
        .as_deref()
        .map(|value| parse_db_decimal(value, column))
        .transpose()
}

fn plan_status_to_sql(status: SipPlanStatus) -> &'static str {
    match status {
        SipPlanStatus::Active => "active",
        SipPlanStatus::Paused => "paused",
        SipPlanStatus::Stopped => "stopped",
    }
}

fn plan_status_from_sql(value: &str) -> Result<SipPlanStatus, SipRepoError> {
    match value {
        "active" => Ok(SipPlanStatus::Active),
        "paused" => Ok(SipPlanStatus::Paused),
        "stopped" => Ok(SipPlanStatus::Stopped),
        _ => Err(SipRepoError::CorruptData(format!(
            "unknown plan status {value}"
        ))),
    }
}

fn batch_status_to_sql(status: SipBatchStatus) -> &'static str {
    match status {
        SipBatchStatus::Pending => "pending",
        SipBatchStatus::Applied => "applied",
        SipBatchStatus::Skipped => "skipped",
        SipBatchStatus::Reversed => "reversed",
    }
}

fn batch_status_from_sql(value: &str) -> Result<SipBatchStatus, SipRepoError> {
    match value {
        "pending" => Ok(SipBatchStatus::Pending),
        "applied" => Ok(SipBatchStatus::Applied),
        "skipped" => Ok(SipBatchStatus::Skipped),
        "reversed" => Ok(SipBatchStatus::Reversed),
        _ => Err(SipRepoError::CorruptData(format!(
            "unknown batch status {value}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sip_store::{ensure_schema, SIP_DB_TEST_LOCK};
    use funddesk_core::sip::SipFrequency;
    use mysql::prelude::Queryable;
    use mysql::{Pool, PooledConn};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc, Barrier};
    use std::thread;
    use std::time::Duration as StdDuration;
    use uuid::Uuid;

    struct AccountFixture {
        user_id: u64,
        active: bool,
    }

    impl AccountFixture {
        fn create(pool: &Pool) -> Self {
            let mut connection = pool.get_conn().unwrap();
            let phone = format!("198{:08}", Uuid::new_v4().as_u128() % 100_000_000);
            let board_key = format!(
                "{:032x}{:032x}",
                Uuid::new_v4().as_u128(),
                Uuid::new_v4().as_u128()
            );
            connection
                .exec_drop(
                    "INSERT INTO app_users (phone, password_hash, board_key) VALUES (?, ?, ?)",
                    (phone.as_str(), "fixture-password-hash", board_key.as_str()),
                )
                .unwrap();
            Self {
                user_id: connection.last_insert_id(),
                active: true,
            }
        }

        fn cleanup(&mut self) {
            if !self.active {
                return;
            }
            let pool = test_pool();
            if let Ok(mut connection) = pool.get_conn() {
                if connection
                    .exec_drop("DELETE FROM app_users WHERE id = ?", (self.user_id,))
                    .is_ok()
                {
                    self.active = false;
                }
            }
        }
    }

    impl Drop for AccountFixture {
        fn drop(&mut self) {
            self.cleanup();
        }
    }

    fn test_pool() -> Pool {
        let url = std::env::var("FUNDDESK_SIP_TEST_MYSQL_URL")
            .expect("set FUNDDESK_SIP_TEST_MYSQL_URL to the local funddesk_sip_test database");
        Pool::new(mysql::Opts::from_url(&url).expect("valid MySQL URL")).expect("connect MariaDB")
    }

    fn assert_local_test_database(connection: &mut PooledConn) {
        let database: String = connection
            .query_first("SELECT DATABASE()")
            .unwrap()
            .unwrap();
        assert_eq!(database, "funddesk_sip_test");
        let version: String = connection.query_first("SELECT VERSION()").unwrap().unwrap();
        assert!(
            version.starts_with("13.1.2-MariaDB"),
            "unexpected MariaDB version: {version}"
        );
    }

    fn dec(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn daily_version(version: u64, start: NaiveDate, amount: &str) -> SipPlanVersion {
        SipPlanVersion::new(
            version,
            start,
            SipSchedule {
                frequency: SipFrequency::Daily,
                start_date: start,
                end_date: None,
            },
            dec(amount),
            Decimal::ZERO,
        )
        .unwrap()
    }

    fn create_plan(
        repository: &SipRepository,
        user_id: u64,
        plan_id: &str,
        fund_code: &str,
        start: NaiveDate,
        amount: &str,
    ) -> SipPlanSnapshot {
        repository
            .create_plan(&CreateSipPlanCommand {
                user_id,
                plan_id: plan_id.to_string(),
                fund_code: fund_code.to_string(),
                initial_version: daily_version(1, start, amount),
                seed_baseline: None,
            })
            .unwrap()
            .value
    }

    fn occurrence(day: NaiveDate, plan_version: u64, amount: &str) -> SipPlanOccurrence {
        SipPlanOccurrence {
            occurrence: SipOccurrence {
                effective_date: day,
                scheduled_dates: vec![day],
                calendar_version: 1,
            },
            plan_version,
            amount: dec(amount),
            fee_rate: Decimal::ZERO,
        }
    }

    fn register_batch(
        repository: &SipRepository,
        user_id: u64,
        plan_id: &str,
        plan_occurrence: SipPlanOccurrence,
    ) -> RegisterSipBatchResult {
        repository
            .register_batch(&RegisterSipBatchCommand {
                user_id,
                plan_id: plan_id.to_string(),
                plan_occurrence,
            })
            .unwrap()
            .value
    }

    fn posting(day: NaiveDate, amount: &str) -> SipBatchPosting {
        SipBatchPosting::calculate(day, day, dec("2"), dec(amount), Decimal::ZERO).unwrap()
    }

    fn apply_command(
        user_id: u64,
        plan_id: &str,
        day: NaiveDate,
        amount: &str,
    ) -> ApplySipPostingCommand {
        ApplySipPostingCommand {
            user_id,
            key: SipBatchKey {
                plan_id: plan_id.to_string(),
                effective_date: day,
            },
            posting: posting(day, amount),
        }
    }

    fn test_now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T00:00:00.000Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn at_seconds(base: DateTime<Utc>, seconds: i64) -> DateTime<Utc> {
        base + ChronoDuration::seconds(seconds)
    }

    fn job_key(user_id: u64, plan_id: &str, day: NaiveDate) -> SipJobKey {
        SipJobKey {
            user_id,
            plan_id: plan_id.to_string(),
            effective_date: day,
        }
    }

    fn claim_next(
        repository: &SipRepository,
        worker_id: &str,
        now: DateTime<Utc>,
    ) -> Option<SipClaimedJob> {
        repository
            .claim_next_job(&SipClaimJobCommand {
                worker_id: worker_id.to_string(),
                now,
                lease_ttl_seconds: 60,
            })
            .unwrap()
    }

    fn leased_posting_command(
        lease: &SipJobLease,
        day: NaiveDate,
        amount: &str,
        now: DateTime<Utc>,
    ) -> SipSubmitLeasedPostingCommand {
        SipSubmitLeasedPostingCommand {
            lease: lease.clone(),
            posting: posting(day, amount),
            now,
        }
    }

    fn batch_status(pool: &Pool, user_id: u64, plan_id: &str, day: NaiveDate) -> String {
        pool.get_conn()
            .unwrap()
            .exec_first(
                "SELECT status FROM sip_batches \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
                (user_id, plan_id, format_date(day)),
            )
            .unwrap()
            .unwrap()
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_06_command_failure_rolls_back_plan_batch_and_watermark() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            start,
            "100",
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );
        connection
            .exec_drop(
                "UPDATE sip_plans SET confirmed_through = NULL \
                 WHERE user_id = ? AND plan_id = 'plan-a'",
                (fixture.user_id,),
            )
            .unwrap();

        let command = apply_command(fixture.user_id, "plan-a", start, "100");
        let error = repository
            .apply_posting_with_hook(&command, |_| {
                Err(SipRepoError::InvalidInput("injected failure".to_string()))
            })
            .unwrap_err();
        assert_eq!(
            error,
            SipRepoError::InvalidInput("injected failure".to_string())
        );
        let confirmed: Option<String> = connection
            .exec_first(
                "SELECT DATE_FORMAT(confirmed_through, '%Y-%m-%d') \
                 FROM sip_plans WHERE user_id = ? AND plan_id = 'plan-a'",
                (fixture.user_id,),
            )
            .unwrap()
            .flatten();
        assert!(confirmed.is_none());
        let batch: (String, Option<u64>, Option<String>) = connection
            .exec_first(
                "SELECT status, sequence, CAST(nav AS CHAR) FROM sip_batches \
                 WHERE user_id = ? AND plan_id = 'plan-a' AND effective_date = ?",
                (fixture.user_id, format_date(start)),
            )
            .unwrap()
            .unwrap();
        assert_eq!(batch, ("pending".to_string(), None, None));
        let state_rows: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_account_state WHERE user_id = ?",
                (fixture.user_id,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(state_rows, 0);

        let applied = repository.apply_posting(&command).unwrap().value;
        assert_eq!(applied.outcome, SipApplyOutcome::Applied { sequence: 1 });
        assert_eq!(applied.projection.shares, dec("50"));
        assert_eq!(applied.projection.cost_basis, Some(dec("100")));
        let duplicate = repository.apply_posting(&command).unwrap().value;
        assert_eq!(
            duplicate.outcome,
            SipApplyOutcome::AlreadyApplied { sequence: 1 }
        );
        assert_eq!(duplicate.account_watermark, 1);
        assert_eq!(duplicate.projection, applied.projection);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_07_concurrent_plan_edits_return_retryable_revision_conflict() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            date(2026, 12, 18),
            "100",
        );
        let barrier = Arc::new(Barrier::new(3));
        let first = {
            let repository = repository.clone();
            let barrier = barrier.clone();
            let command = ReviseSipPlanCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 1,
                new_version: daily_version(2, date(2026, 12, 21), "200"),
            };
            thread::spawn(move || {
                barrier.wait();
                repository.revise_plan(&command)
            })
        };
        let second = {
            let repository = repository.clone();
            let barrier = barrier.clone();
            let command = ReviseSipPlanCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 1,
                new_version: daily_version(2, date(2026, 12, 22), "300"),
            };
            thread::spawn(move || {
                barrier.wait();
                repository.revise_plan(&command)
            })
        };
        barrier.wait();
        let results = [first.join().unwrap(), second.join().unwrap()];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        let conflict = results
            .into_iter()
            .find_map(Result::err)
            .expect("one edit must conflict");
        assert_eq!(
            conflict,
            SipRepoError::RevisionConflict {
                current_revision: 2
            }
        );
        assert!(conflict.is_retryable());
        let snapshot = repository.plan_snapshot(fixture.user_id, "plan-a").unwrap();
        assert_eq!(snapshot.revision, 2);
        assert_eq!(snapshot.plan.versions.len(), 2);
        assert_eq!(snapshot.plan.versions[1].version, 2);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_08_accounts_cannot_read_or_write_each_others_plans() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let account_a = AccountFixture::create(&pool);
        let account_b = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            account_b.user_id,
            "shared-plan",
            "000001",
            start,
            "100",
        );
        register_batch(
            &repository,
            account_b.user_id,
            "shared-plan",
            occurrence(start, 1, "100"),
        );

        assert_eq!(
            repository.plan_snapshot(account_a.user_id, "shared-plan"),
            Err(SipRepoError::NotFound)
        );
        assert_eq!(
            repository.plan_snapshot(account_a.user_id, "missing-plan"),
            Err(SipRepoError::NotFound)
        );
        assert_eq!(
            repository.revise_plan(&ReviseSipPlanCommand {
                user_id: account_a.user_id,
                plan_id: "shared-plan".to_string(),
                expected_revision: 1,
                new_version: daily_version(2, date(2026, 12, 21), "200"),
            }),
            Err(SipRepoError::NotFound)
        );
        assert_eq!(
            repository.change_status(&ChangeSipPlanStatusCommand {
                user_id: account_a.user_id,
                plan_id: "shared-plan".to_string(),
                expected_revision: 1,
                status: SipPlanStatus::Paused,
                effective_from: date(2026, 12, 19),
            }),
            Err(SipRepoError::NotFound)
        );
        assert_eq!(
            repository.mark_not_debited(&MarkSipBatchNotDebitedCommand {
                user_id: account_a.user_id,
                plan_id: "shared-plan".to_string(),
                effective_date: start,
            }),
            Err(SipRepoError::NotFound)
        );
        let a_holding = repository
            .holding_snapshot(account_a.user_id, "000001")
            .unwrap();
        assert_eq!(a_holding.projection.shares, Decimal::ZERO);
        assert_eq!(a_holding.account_watermark, 0);

        create_plan(
            &repository,
            account_a.user_id,
            "shared-plan",
            "000002",
            start,
            "100",
        );
        let b_snapshot = repository
            .plan_snapshot(account_b.user_id, "shared-plan")
            .unwrap();
        assert_eq!(b_snapshot.revision, 1);
        assert_eq!(b_snapshot.fund_code, "000001");
        assert_eq!(b_snapshot.plan.versions.len(), 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_09_auto_posting_and_manual_holding_serialize_on_watermark() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            start,
            "100",
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );

        let barrier = Arc::new(Barrier::new(3));
        let apply = {
            let repository = repository.clone();
            let barrier = barrier.clone();
            let command = apply_command(fixture.user_id, "plan-a", start, "100");
            thread::spawn(move || {
                barrier.wait();
                repository.apply_posting(&command)
            })
        };
        let manual = {
            let repository = repository.clone();
            let barrier = barrier.clone();
            let command = SetSipHoldingCommand {
                user_id: fixture.user_id,
                fund_code: "000001".to_string(),
                shares: dec("500"),
                cost_basis: Some(dec("800")),
                submitted_watermark: 0,
            };
            thread::spawn(move || {
                barrier.wait();
                repository.set_manual_holding(&command)
            })
        };
        barrier.wait();
        let apply_result = apply.join().unwrap().unwrap().value;
        let manual_result = manual.join().unwrap();
        assert_eq!(
            apply_result.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        let manual_won = manual_result.is_ok();
        if let Err(error) = manual_result {
            assert_eq!(
                error,
                SipRepoError::Domain(SipError::StaleWatermark {
                    submitted: 0,
                    current: 1,
                })
            );
        }
        let snapshot = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(snapshot.account_watermark, 1);
        if manual_won {
            assert_eq!(snapshot.manual.shares, dec("500"));
            assert_eq!(snapshot.manual.watermark, 0);
            assert_eq!(snapshot.projection.shares, dec("550"));
            assert_eq!(snapshot.projection.cost_basis, Some(dec("900")));
        } else {
            assert_eq!(snapshot.manual, SipManualBaseline::default());
            assert_eq!(snapshot.projection.shares, dec("50"));
            assert_eq!(snapshot.projection.cost_basis, Some(dec("100")));
        }
        let stale = repository.set_manual_holding(&SetSipHoldingCommand {
            user_id: fixture.user_id,
            fund_code: "000001".to_string(),
            shares: dec("900"),
            cost_basis: Some(dec("1000")),
            submitted_watermark: 0,
        });
        assert_eq!(
            stale,
            Err(SipRepoError::Domain(SipError::StaleWatermark {
                submitted: 0,
                current: 1,
            }))
        );
        let ahead = repository.set_manual_holding(&SetSipHoldingCommand {
            user_id: fixture.user_id,
            fund_code: "000001".to_string(),
            shares: dec("900"),
            cost_basis: Some(dec("1000")),
            submitted_watermark: 2,
        });
        assert_eq!(
            ahead,
            Err(SipRepoError::Domain(SipError::WatermarkAhead {
                submitted: 2,
                current: 1,
            }))
        );
        assert_eq!(
            repository
                .holding_snapshot(fixture.user_id, "000001")
                .unwrap()
                .projection,
            snapshot.projection
        );
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_13_create_plan_seeds_baseline_only_for_unmanaged_fund() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);

        // 未受管理的基金：创建计划时按现有持仓播种底稿。
        repository
            .create_plan(&CreateSipPlanCommand {
                user_id: fixture.user_id,
                plan_id: "plan-seed".to_string(),
                fund_code: "000001".to_string(),
                initial_version: daily_version(1, start, "100"),
                seed_baseline: Some(
                    SipManualBaseline::new(dec("10000"), Some(dec("12000")), 0).unwrap(),
                ),
            })
            .unwrap();
        let seeded = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(seeded.manual.shares, dec("10000"));
        assert_eq!(seeded.manual.cost_basis, Some(dec("12000")));
        assert_eq!(seeded.manual.watermark, 0);
        assert_eq!(seeded.projection.shares, dec("10000"));
        assert_eq!(seeded.projection.cost_basis, Some(dec("12000")));

        // 首期入账后投影 = 底稿 + 批次，原有持仓不再被覆盖。
        register_batch(
            &repository,
            fixture.user_id,
            "plan-seed",
            occurrence(start, 1, "100"),
        );
        let applied = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-seed", start, "100"))
            .unwrap()
            .value;
        assert_eq!(applied.outcome, SipApplyOutcome::Applied { sequence: 1 });
        let after = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(after.projection.shares, dec("10050"));
        assert_eq!(after.projection.cost_basis, Some(dec("12100")));

        // 已有批次的基金：不再播种，避免把投影值当成现有持仓重复计入。
        repository
            .create_plan(&CreateSipPlanCommand {
                user_id: fixture.user_id,
                plan_id: "plan-second".to_string(),
                fund_code: "000001".to_string(),
                initial_version: daily_version(1, start, "100"),
                seed_baseline: Some(
                    SipManualBaseline::new(dec("99999"), Some(dec("99999")), 0).unwrap(),
                ),
            })
            .unwrap();
        let guarded = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(guarded.manual.shares, dec("10000"));
        assert_eq!(guarded.projection.shares, dec("10050"));

        // 已有底稿的基金：不覆盖用户已校准的底稿。
        for plan_id in ["plan-c", "plan-d"] {
            repository
                .create_plan(&CreateSipPlanCommand {
                    user_id: fixture.user_id,
                    plan_id: plan_id.to_string(),
                    fund_code: "000002".to_string(),
                    initial_version: daily_version(1, start, "100"),
                    seed_baseline: Some(
                        SipManualBaseline::new(dec("2000"), Some(dec("4000")), 0).unwrap(),
                    ),
                })
                .unwrap();
        }
        let kept = repository
            .holding_snapshot(fixture.user_id, "000002")
            .unwrap();
        assert_eq!(kept.manual.shares, dec("2000"));
        assert_eq!(kept.manual.cost_basis, Some(dec("4000")));
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_10_stop_waits_for_inflight_posting_without_half_state() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            start,
            "100",
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );

        let (entered_sender, entered_receiver) = mpsc::channel();
        let (release_sender, release_receiver) = mpsc::channel();
        let apply_command = apply_command(fixture.user_id, "plan-a", start, "100");
        let apply_repository = repository.clone();
        let apply = thread::spawn(move || {
            apply_repository.apply_posting_with_hook(&apply_command, move |_| {
                entered_sender.send(()).unwrap();
                release_receiver.recv().unwrap();
                Ok(())
            })
        });
        entered_receiver
            .recv_timeout(StdDuration::from_secs(3))
            .unwrap();
        let user_id = fixture.user_id;
        let stop_repository = repository.clone();
        let stop = thread::spawn(move || {
            stop_repository.change_status(&ChangeSipPlanStatusCommand {
                user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 1,
                status: SipPlanStatus::Stopped,
                effective_from: date(2026, 12, 19),
            })
        });
        thread::sleep(StdDuration::from_millis(80));
        release_sender.send(()).unwrap();
        let apply_result = apply.join().unwrap().unwrap().value;
        let stop_result = stop.join().unwrap().unwrap().value;
        assert_eq!(
            apply_result.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        assert_eq!(stop_result.revision, 2);
        let plan = repository.plan_snapshot(fixture.user_id, "plan-a").unwrap();
        assert_eq!(plan.plan.status_on(start), SipPlanStatus::Active);
        assert_eq!(
            plan.plan.status_on(date(2026, 12, 19)),
            SipPlanStatus::Stopped
        );
        let holding = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(holding.account_watermark, 1);
        assert_eq!(holding.projection.shares, dec("50"));
        assert_eq!(holding.projection.cost_basis, Some(dec("100")));
    }

    #[derive(Default)]
    struct FailingCache {
        calls: AtomicUsize,
    }

    impl SipCacheInvalidator for FailingCache {
        fn invalidate(&self, _key: &SipCacheKey) -> Result<(), String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err("cache unavailable".to_string())
        }
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_11_cache_invalidation_failure_keeps_database_authoritative() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let setup = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(&setup, fixture.user_id, "plan-a", "000001", start, "100");
        register_batch(
            &setup,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );
        let cache = Arc::new(FailingCache::default());
        let cache_trait: Arc<dyn SipCacheInvalidator> = cache.clone();
        let repository = SipRepository::with_cache(pool.clone(), cache_trait);
        let before = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        let applied = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", start, "100"))
            .unwrap();
        assert_eq!(applied.cache_warning.as_deref(), Some("cache unavailable"));
        assert_eq!(cache.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            applied.value.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        let after = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(before.projection.shares, Decimal::ZERO);
        assert_eq!(after.projection.shares, dec("50"));
        assert_ne!(after.projection, before.projection);
        assert_eq!(after.account_watermark, 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_12_killed_connection_before_commit_rolls_back_and_retry_succeeds() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            start,
            "100",
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );
        connection
            .exec_drop(
                "UPDATE sip_plans SET confirmed_through = NULL \
                 WHERE user_id = ? AND plan_id = 'plan-a'",
                (fixture.user_id,),
            )
            .unwrap();
        let mut killer = pool.get_conn().unwrap();
        let (id_sender, id_receiver) = mpsc::channel();
        let (release_sender, release_receiver) = mpsc::channel();
        let command = apply_command(fixture.user_id, "plan-a", start, "100");
        let worker_repository = repository.clone();
        let worker = thread::spawn(move || {
            worker_repository.apply_posting_with_hook(&command, move |transaction| {
                let connection_id: u64 = transaction
                    .query_first("SELECT CONNECTION_ID()")
                    .unwrap()
                    .unwrap();
                id_sender.send(connection_id).unwrap();
                release_receiver.recv().unwrap();
                Ok(())
            })
        });
        let connection_id = id_receiver.recv_timeout(StdDuration::from_secs(3)).unwrap();
        killer.query_drop(format!("KILL {connection_id}")).unwrap();
        thread::sleep(StdDuration::from_millis(50));
        release_sender.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());

        let confirmed: Option<String> = killer
            .exec_first(
                "SELECT DATE_FORMAT(confirmed_through, '%Y-%m-%d') \
                 FROM sip_plans WHERE user_id = ? AND plan_id = 'plan-a'",
                (fixture.user_id,),
            )
            .unwrap()
            .flatten();
        assert!(confirmed.is_none());
        let batch: (String, Option<u64>, Option<String>) = killer
            .exec_first(
                "SELECT status, sequence, CAST(nav AS CHAR) FROM sip_batches \
                 WHERE user_id = ? AND plan_id = 'plan-a' AND effective_date = ?",
                (fixture.user_id, format_date(start)),
            )
            .unwrap()
            .unwrap();
        assert_eq!(batch, ("pending".to_string(), None, None));
        let state_rows: u64 = killer
            .exec_first(
                "SELECT COUNT(*) FROM sip_account_state WHERE user_id = ?",
                (fixture.user_id,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(state_rows, 0);

        let retry_repository = SipRepository::new(test_pool());
        let retried = retry_repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", start, "100"))
            .unwrap()
            .value;
        assert_eq!(retried.outcome, SipApplyOutcome::Applied { sequence: 1 });
        assert_eq!(retried.projection.shares, dec("50"));
        assert_eq!(retried.account_watermark, 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_sip23_same_pool_reconnects_after_killed_connection_before_commit() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let url = std::env::var("FUNDDESK_SIP_TEST_MYSQL_URL")
            .expect("set FUNDDESK_SIP_TEST_MYSQL_URL to the local funddesk_sip_test database");
        let options: mysql::Opts =
            mysql::OptsBuilder::from_opts(mysql::Opts::from_url(&url).expect("valid MySQL URL"))
                .pool_opts(
                    mysql::PoolOpts::default()
                        .with_constraints(mysql::PoolConstraints::new(1, 1).unwrap()),
                )
                .into();
        let pool = Pool::new(options).expect("connect MariaDB");
        {
            let mut connection = pool.get_conn().unwrap();
            assert_local_test_database(&mut connection);
            ensure_schema(&mut connection).unwrap();
        }
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            start,
            "100",
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );
        {
            let mut connection = pool.get_conn().unwrap();
            connection
                .exec_drop(
                    "UPDATE sip_plans SET confirmed_through = NULL \
                     WHERE user_id = ? AND plan_id = 'plan-a'",
                    (fixture.user_id,),
                )
                .unwrap();
        }

        let mut killer = test_pool().get_conn().unwrap();
        let (id_sender, id_receiver) = mpsc::channel();
        let (release_sender, release_receiver) = mpsc::channel();
        let command = apply_command(fixture.user_id, "plan-a", start, "100");
        let worker_repository = repository.clone();
        let worker = thread::spawn(move || {
            worker_repository.apply_posting_with_hook(&command, move |transaction| {
                let connection_id: u64 = transaction
                    .query_first("SELECT CONNECTION_ID()")
                    .unwrap()
                    .unwrap();
                id_sender.send(connection_id).unwrap();
                release_receiver.recv().unwrap();
                Ok(())
            })
        });
        let killed_connection_id = id_receiver.recv_timeout(StdDuration::from_secs(3)).unwrap();
        killer
            .query_drop(format!("KILL {killed_connection_id}"))
            .unwrap();
        thread::sleep(StdDuration::from_millis(50));
        release_sender.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());

        let pending: (String, Option<u64>) = killer
            .exec_first(
                "SELECT status, sequence FROM sip_batches \
                 WHERE user_id = ? AND plan_id = 'plan-a' AND effective_date = ?",
                (fixture.user_id, format_date(start)),
            )
            .unwrap()
            .unwrap();
        assert_eq!(pending, ("pending".to_string(), None));

        let retried = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", start, "100"))
            .unwrap()
            .value;
        assert_eq!(retried.outcome, SipApplyOutcome::Applied { sequence: 1 });
        assert_eq!(retried.projection.shares, dec("50"));
        assert_eq!(retried.account_watermark, 1);

        let reconnected_id: u64 = {
            let mut connection = pool.get_conn().unwrap();
            connection
                .query_first("SELECT CONNECTION_ID()")
                .unwrap()
                .unwrap()
        };
        assert_ne!(reconnected_id, killed_connection_id);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn account_commands_cover_versions_statuses_absorption_and_reversal() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            start,
            "100",
        );
        let revised = repository
            .revise_plan(&ReviseSipPlanCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 1,
                new_version: daily_version(2, date(2026, 12, 21), "200"),
            })
            .unwrap()
            .value;
        assert_eq!(revised.revision, 2);
        let paused = repository
            .change_status(&ChangeSipPlanStatusCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 2,
                status: SipPlanStatus::Paused,
                effective_from: date(2026, 12, 22),
            })
            .unwrap()
            .value;
        assert_eq!(paused.revision, 3);
        let resumed = repository
            .change_status(&ChangeSipPlanStatusCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 3,
                status: SipPlanStatus::Active,
                effective_from: date(2026, 12, 23),
            })
            .unwrap()
            .value;
        assert_eq!(resumed.revision, 4);
        let stopped = repository
            .change_status(&ChangeSipPlanStatusCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 4,
                status: SipPlanStatus::Stopped,
                effective_from: date(2026, 12, 24),
            })
            .unwrap()
            .value;
        assert_eq!(stopped.revision, 5);
        assert_eq!(stopped.plan.versions.len(), 2);
        assert_eq!(stopped.plan.status_changes.len(), 3);

        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(start, 1, "100"),
        );
        let first = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", start, "100"))
            .unwrap()
            .value;
        assert_eq!(first.outcome, SipApplyOutcome::Applied { sequence: 1 });
        let absorbed = repository
            .set_manual_holding(&SetSipHoldingCommand {
                user_id: fixture.user_id,
                fund_code: "000001".to_string(),
                shares: dec("100"),
                cost_basis: Some(dec("150")),
                submitted_watermark: 1,
            })
            .unwrap()
            .value;
        assert_eq!(absorbed.projection.shares, dec("100"));
        assert_eq!(
            repository.mark_not_debited(&MarkSipBatchNotDebitedCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                effective_date: start,
            }),
            Err(SipRepoError::Domain(SipError::BatchAlreadyAbsorbed {
                key: SipBatchKey {
                    plan_id: "plan-a".to_string(),
                    effective_date: start,
                },
                sequence: 1,
                watermark: 1,
            }))
        );

        let second_day = date(2026, 12, 19);
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(second_day, 1, "100"),
        );
        let second = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", second_day, "100"))
            .unwrap()
            .value;
        assert_eq!(second.outcome, SipApplyOutcome::Applied { sequence: 2 });
        let reversed = repository
            .mark_not_debited(&MarkSipBatchNotDebitedCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                effective_date: second_day,
            })
            .unwrap()
            .value;
        assert_eq!(reversed.status, SipBatchStatus::Reversed);
        assert_eq!(reversed.projection.shares, dec("100"));
        assert_eq!(reversed.projection.cost_basis, Some(dec("150")));
        assert_eq!(reversed.account_watermark, 2);

        let third_day = date(2026, 12, 20);
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(third_day, 1, "100"),
        );
        let skipped = repository
            .mark_not_debited(&MarkSipBatchNotDebitedCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                effective_date: third_day,
            })
            .unwrap()
            .value;
        assert_eq!(skipped.status, SipBatchStatus::Skipped);
        let skipped_again = repository
            .mark_not_debited(&MarkSipBatchNotDebitedCommand {
                user_id: fixture.user_id,
                plan_id: "plan-a".to_string(),
                effective_date: third_day,
            })
            .unwrap()
            .value;
        assert_eq!(skipped_again.status, SipBatchStatus::Skipped);
        assert_eq!(skipped_again.account_watermark, 2);
        assert_eq!(skipped_again.projection, reversed.projection);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn account_global_sequence_handles_cross_fund_gaps() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let first_day = date(2026, 12, 18);
        let second_day = date(2026, 12, 19);
        create_plan(
            &repository,
            fixture.user_id,
            "plan-a",
            "000001",
            first_day,
            "100",
        );
        create_plan(
            &repository,
            fixture.user_id,
            "plan-b",
            "000002",
            first_day,
            "100",
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(first_day, 1, "100"),
        );
        register_batch(
            &repository,
            fixture.user_id,
            "plan-b",
            occurrence(first_day, 1, "100"),
        );
        let first = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", first_day, "100"))
            .unwrap()
            .value;
        assert_eq!(first.outcome, SipApplyOutcome::Applied { sequence: 1 });
        let second = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-b", first_day, "100"))
            .unwrap()
            .value;
        assert_eq!(second.outcome, SipApplyOutcome::Applied { sequence: 2 });
        let fund_a = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(fund_a.account_watermark, 2);
        assert_eq!(fund_a.projection.shares, dec("50"));

        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(second_day, 1, "100"),
        );
        let third = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", second_day, "100"))
            .unwrap()
            .value;
        assert_eq!(third.outcome, SipApplyOutcome::Applied { sequence: 3 });
        let fund_a = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        let fund_b = repository
            .holding_snapshot(fixture.user_id, "000002")
            .unwrap();
        assert_eq!(fund_a.account_watermark, 3);
        assert_eq!(fund_a.projection.shares, dec("100"));
        assert_eq!(fund_b.account_watermark, 3);
        assert_eq!(fund_b.projection.shares, dec("50"));
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_01_two_workers_cannot_claim_the_same_batch() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );

        let barrier = Arc::new(Barrier::new(2));
        let now = test_now();
        let first_repository = repository.clone();
        let first_barrier = barrier.clone();
        let first = thread::spawn(move || {
            first_barrier.wait();
            first_repository.claim_next_job(&SipClaimJobCommand {
                worker_id: "worker-a".to_string(),
                now,
                lease_ttl_seconds: 60,
            })
        });
        let second_repository = repository.clone();
        let second_barrier = barrier;
        let second = thread::spawn(move || {
            second_barrier.wait();
            second_repository.claim_next_job(&SipClaimJobCommand {
                worker_id: "worker-b".to_string(),
                now,
                lease_ttl_seconds: 60,
            })
        });
        let first = first.join().unwrap().unwrap();
        let second = second.join().unwrap().unwrap();
        assert_eq!(
            usize::from(first.is_some()) + usize::from(second.is_some()),
            1
        );
        let claimed = first.or(second).unwrap();
        let job = repository
            .job_snapshot(&job_key(fixture.user_id, "plan-a", day))
            .unwrap();
        assert_eq!(job.state, SipJobState::Leased);
        assert_eq!(job.lease_token, claimed.lease.token);
        assert_eq!(job.attempts, 1);
        assert_eq!(claimed.attempt, 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_02_successful_batch_redelivery_does_not_append_twice() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let claimed = claim_next(&repository, "worker-a", now).unwrap();
        let completed = repository
            .execute_leased_posting(&leased_posting_command(&claimed.lease, day, "100", now))
            .unwrap()
            .value;
        assert_eq!(
            completed.posting.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        assert_eq!(completed.job.state, SipJobState::Completed);
        let before = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(before.projection.shares, dec("50"));
        assert_eq!(before.account_watermark, 1);

        let redelivered = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-a", day, "100"))
            .unwrap()
            .value;
        assert_eq!(
            redelivered.outcome,
            SipApplyOutcome::AlreadyApplied { sequence: 1 }
        );
        let after = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(after.projection, before.projection);
        assert_eq!(after.account_watermark, 1);
        assert!(claim_next(&repository, "worker-b", at_seconds(now, 61)).is_none());
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_03_faults_before_commit_roll_back_and_retry_once() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let first = claim_next(&repository, "worker-a", now).unwrap();
        let error = repository
            .execute_leased_posting_with_fault(
                &leased_posting_command(&first.lease, day, "100", now),
                SipWorkerFaultPoint::BeforeBatchWrite,
            )
            .unwrap_err();
        assert!(matches!(
            error,
            SipRepoError::InjectedWorkerFault(SipWorkerFaultPoint::BeforeBatchWrite)
        ));
        assert_eq!(
            repository
                .holding_snapshot(fixture.user_id, "000001")
                .unwrap()
                .projection
                .shares,
            Decimal::ZERO
        );
        assert_eq!(
            repository
                .job_snapshot(&job_key(fixture.user_id, "plan-a", day))
                .unwrap()
                .state,
            SipJobState::Leased
        );
        repository
            .release_job(&SipReleaseJobCommand {
                lease: first.lease.clone(),
                now,
                disposition: SipJobDisposition::RetryableDatabase,
                retry_after_seconds: Some(1),
                message: None,
            })
            .unwrap();

        let second_now = at_seconds(now, 1);
        let second = claim_next(&repository, "worker-b", second_now).unwrap();
        assert_eq!(second.attempt, 2);
        let error = repository
            .execute_leased_posting_with_fault(
                &leased_posting_command(&second.lease, day, "100", second_now),
                SipWorkerFaultPoint::AfterBatchWriteBeforeCommit,
            )
            .unwrap_err();
        assert!(matches!(
            error,
            SipRepoError::InjectedWorkerFault(SipWorkerFaultPoint::AfterBatchWriteBeforeCommit)
        ));
        assert_eq!(
            batch_status(&pool, fixture.user_id, "plan-a", day),
            "pending"
        );
        let after_rollback = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(after_rollback.projection.shares, Decimal::ZERO);
        assert_eq!(after_rollback.account_watermark, 0);
        repository
            .release_job(&SipReleaseJobCommand {
                lease: second.lease.clone(),
                now: second_now,
                disposition: SipJobDisposition::RetryableDatabase,
                retry_after_seconds: Some(1),
                message: None,
            })
            .unwrap();

        let third_now = at_seconds(now, 2);
        let third = claim_next(&repository, "worker-c", third_now).unwrap();
        let completed = repository
            .execute_leased_posting(&leased_posting_command(&third.lease, day, "100", third_now))
            .unwrap()
            .value;
        assert_eq!(
            completed.posting.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        assert_eq!(
            repository
                .holding_snapshot(fixture.user_id, "000001")
                .unwrap()
                .projection
                .shares,
            dec("50")
        );
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_04_commit_before_job_completion_recovers_as_already_applied() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let first = claim_next(&repository, "worker-a", now).unwrap();
        let error = repository
            .execute_leased_posting_with_fault(
                &leased_posting_command(&first.lease, day, "100", now),
                SipWorkerFaultPoint::AfterCommitBeforeJobCompletion,
            )
            .unwrap_err();
        assert!(matches!(
            error,
            SipRepoError::InjectedWorkerFault(SipWorkerFaultPoint::AfterCommitBeforeJobCompletion)
        ));
        let committed = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(committed.projection.shares, dec("50"));
        assert_eq!(committed.account_watermark, 1);
        assert_eq!(
            repository
                .job_snapshot(&job_key(fixture.user_id, "plan-a", day))
                .unwrap()
                .state,
            SipJobState::Leased
        );
        assert!(claim_next(&repository, "worker-b", at_seconds(now, 59)).is_none());

        let recovered_now = at_seconds(now, 60);
        let recovered = claim_next(&repository, "worker-b", recovered_now).unwrap();
        assert_eq!(recovered.attempt, 2);
        assert_ne!(recovered.lease.token, first.lease.token);
        let recovered_job = repository
            .job_snapshot(&job_key(fixture.user_id, "plan-a", day))
            .unwrap();
        assert_eq!(recovered_job.reason, Some(SipJobReason::LeaseExpired));
        let completed = repository
            .execute_leased_posting(&leased_posting_command(
                &recovered.lease,
                day,
                "100",
                recovered_now,
            ))
            .unwrap()
            .value;
        assert_eq!(
            completed.posting.outcome,
            SipApplyOutcome::AlreadyApplied { sequence: 1 }
        );
        assert_eq!(completed.job.state, SipJobState::Completed);
        let final_holding = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(final_holding.projection, committed.projection);
        assert_eq!(final_holding.account_watermark, 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_05_nav_wait_and_retry_backoff_recover_without_terminal_batch_failure() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let first = claim_next(&repository, "worker-a", now).unwrap();
        let waiting = repository
            .release_job(&SipReleaseJobCommand {
                lease: first.lease,
                now,
                disposition: SipJobDisposition::WaitingForNav,
                retry_after_seconds: Some(30),
                message: None,
            })
            .unwrap();
        assert_eq!(waiting.state, SipJobState::Waiting);
        assert_eq!(waiting.reason, Some(SipJobReason::WaitingForNav));
        assert_eq!(waiting.next_attempt_at, Some(at_seconds(now, 30)));
        assert_eq!(
            batch_status(&pool, fixture.user_id, "plan-a", day),
            "pending"
        );
        assert!(claim_next(&repository, "worker-b", at_seconds(now, 29)).is_none());

        let second_now = at_seconds(now, 30);
        let second = claim_next(&repository, "worker-b", second_now).unwrap();
        assert_eq!(second.attempt, 2);
        let retry = repository
            .release_job(&SipReleaseJobCommand {
                lease: second.lease,
                now: second_now,
                disposition: SipJobDisposition::RetryableExternal,
                retry_after_seconds: None,
                message: None,
            })
            .unwrap();
        assert_eq!(retry.state, SipJobState::RetryScheduled);
        assert_eq!(retry.reason, Some(SipJobReason::RetryableExternal));
        assert_eq!(retry.next_attempt_at, Some(at_seconds(second_now, 10)));
        assert!(claim_next(&repository, "worker-c", at_seconds(second_now, 9)).is_none());

        let third_now = at_seconds(second_now, 10);
        let third = claim_next(&repository, "worker-c", third_now).unwrap();
        assert_eq!(third.attempt, 3);
        let completed = repository
            .execute_leased_posting(&leased_posting_command(&third.lease, day, "100", third_now))
            .unwrap()
            .value;
        assert_eq!(
            completed.posting.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        assert_eq!(completed.job.state, SipJobState::Completed);
        assert_eq!(
            repository
                .holding_snapshot(fixture.user_id, "000001")
                .unwrap()
                .projection
                .shares,
            dec("50")
        );
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_06_expired_lease_recovers_after_worker_restart_and_can_renew() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let first = repository
            .claim_next_job(&SipClaimJobCommand {
                worker_id: "worker-a".to_string(),
                now,
                lease_ttl_seconds: 30,
            })
            .unwrap()
            .unwrap();
        assert!(claim_next(&repository, "worker-b", at_seconds(now, 29)).is_none());

        let recovered_now = at_seconds(now, 31);
        let recovered = claim_next(&repository, "worker-b", recovered_now).unwrap();
        assert_eq!(recovered.attempt, 2);
        assert_ne!(recovered.lease.token, first.lease.token);
        assert_eq!(
            repository
                .job_snapshot(&job_key(fixture.user_id, "plan-a", day))
                .unwrap()
                .reason,
            Some(SipJobReason::LeaseExpired)
        );
        assert!(matches!(
            repository.renew_job(&SipRenewJobCommand {
                lease: first.lease,
                now: recovered_now,
                lease_ttl_seconds: 120,
            }),
            Err(SipRepoError::JobLeaseLost)
        ));
        let renewed = repository
            .renew_job(&SipRenewJobCommand {
                lease: recovered.lease.clone(),
                now: recovered_now,
                lease_ttl_seconds: 120,
            })
            .unwrap();
        assert_eq!(
            renewed.lease_expires_at,
            Some(at_seconds(recovered_now, 120))
        );
        let completed = repository
            .execute_leased_posting(&leased_posting_command(
                &recovered.lease,
                day,
                "100",
                recovered_now,
            ))
            .unwrap()
            .value;
        assert_eq!(
            completed.posting.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        assert_eq!(completed.job.state, SipJobState::Completed);
        let count: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_batches WHERE user_id = ? AND status = 'applied'",
                (fixture.user_id,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_07_stop_and_worker_serialize_without_replaying_materialized_batch() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 21);
        let stop_day = date(2026, 12, 22);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let claimed = claim_next(&repository, "worker-a", now).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let user_id = fixture.user_id;

        let worker_repository = repository.clone();
        let worker_barrier = barrier.clone();
        let worker = thread::spawn(move || {
            worker_barrier.wait();
            worker_repository.execute_leased_posting(&leased_posting_command(
                &claimed.lease,
                day,
                "100",
                now,
            ))
        });
        let stop_repository = repository.clone();
        let stop_barrier = barrier;
        let stopper = thread::spawn(move || {
            stop_barrier.wait();
            stop_repository.change_status(&ChangeSipPlanStatusCommand {
                user_id,
                plan_id: "plan-a".to_string(),
                expected_revision: 1,
                status: SipPlanStatus::Stopped,
                effective_from: stop_day,
            })
        });
        let worker_result = worker.join().unwrap().unwrap().value;
        stopper.join().unwrap().unwrap();
        assert_eq!(
            worker_result.posting.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        assert_eq!(worker_result.job.state, SipJobState::Completed);
        let plan = repository.plan_snapshot(fixture.user_id, "plan-a").unwrap();
        assert_eq!(plan.revision, 2);
        assert_eq!(plan.plan.status_on(stop_day), SipPlanStatus::Stopped);
        let holding = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(holding.projection.shares, dec("50"));
        assert_eq!(holding.account_watermark, 1);
        let batch_count: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_batches WHERE user_id = ?",
                (fixture.user_id,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(batch_count, 1);
        assert!(claim_next(&repository, "worker-b", at_seconds(now, 61)).is_none());
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_idem_08_manual_holding_change_requires_retry_of_stale_worker_snapshot() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let day = date(2026, 12, 18);
        let now = test_now();
        create_plan(&repository, fixture.user_id, "plan-a", "000001", day, "100");
        register_batch(
            &repository,
            fixture.user_id,
            "plan-a",
            occurrence(day, 1, "100"),
        );
        let first = claim_next(&repository, "worker-a", now).unwrap();
        repository
            .set_manual_holding(&SetSipHoldingCommand {
                user_id: fixture.user_id,
                fund_code: "000001".to_string(),
                shares: dec("100"),
                cost_basis: Some(dec("150")),
                submitted_watermark: 0,
            })
            .unwrap();
        assert!(matches!(
            repository.submit_leased_posting(&leased_posting_command(
                &first.lease,
                day,
                "100",
                now,
            )),
            Err(SipRepoError::JobManualHoldingConflict)
        ));
        let after_conflict = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(after_conflict.projection.shares, dec("100"));
        assert_eq!(after_conflict.account_watermark, 0);
        assert_eq!(
            batch_status(&pool, fixture.user_id, "plan-a", day),
            "pending"
        );
        repository
            .release_job(&SipReleaseJobCommand {
                lease: first.lease,
                now,
                disposition: SipJobDisposition::ManualHoldingConflict,
                retry_after_seconds: Some(1),
                message: None,
            })
            .unwrap();
        assert!(claim_next(&repository, "worker-b", now).is_none());

        let retry_now = at_seconds(now, 1);
        let second = claim_next(&repository, "worker-b", retry_now).unwrap();
        assert_eq!(second.lease.claimed_manual_baseline.shares, dec("100"));
        let completed = repository
            .execute_leased_posting(&leased_posting_command(
                &second.lease,
                day,
                "100",
                retry_now,
            ))
            .unwrap()
            .value;
        assert_eq!(
            completed.posting.outcome,
            SipApplyOutcome::Applied { sequence: 1 }
        );
        let final_holding = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(final_holding.projection.shares, dec("150"));
        assert_eq!(final_holding.projection.cost_basis, Some(dec("250")));
        assert_eq!(final_holding.manual.shares, dec("100"));
        assert_eq!(final_holding.manual.watermark, 0);
        assert_eq!(final_holding.account_watermark, 1);
        assert!(matches!(
            repository.set_manual_holding(&SetSipHoldingCommand {
                user_id: fixture.user_id,
                fund_code: "000001".to_string(),
                shares: dec("200"),
                cost_basis: Some(dec("300")),
                submitted_watermark: 0,
            }),
            Err(SipRepoError::Domain(SipError::StaleWatermark {
                submitted: 0,
                current: 1
            }))
        ));
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_14_adopt_local_holding_becomes_baseline_at_current_watermark() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let fixture = AccountFixture::create(&pool);
        let repository = SipRepository::new(pool.clone());
        let start = date(2026, 12, 18);
        let next = date(2026, 12, 19);

        repository
            .create_plan(&CreateSipPlanCommand {
                user_id: fixture.user_id,
                plan_id: "plan-adopt".to_string(),
                fund_code: "000001".to_string(),
                initial_version: daily_version(1, start, "100"),
                seed_baseline: None,
            })
            .unwrap();
        register_batch(
            &repository,
            fixture.user_id,
            "plan-adopt",
            occurrence(start, 1, "100"),
        );
        let applied = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-adopt", start, "100"))
            .unwrap()
            .value;
        assert_eq!(applied.outcome, SipApplyOutcome::Applied { sequence: 1 });
        let before = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(before.account_watermark, 1);
        assert_eq!(before.projection.shares, dec("50"));

        // PC 冲突时选"以本机为准"：本机 500 份、每份成本 2 → 底稿 500 份 / 成本 1000，
        // 水位取账号当前水位，已入账期次并入底稿，不再被投影覆盖。
        let holding = funddesk_core::model::Holding {
            fund: funddesk_core::model::Fund {
                code: "000001".to_string(),
                name: "基金000001".to_string(),
                kind: String::new(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: Some(dec("500")),
            cost_per_share: Some(dec("2")),
            groups: None,
        };
        let mut transaction = pool.start_transaction(mysql::TxOpts::default()).unwrap();
        crate::sip_sync::adopt_local_holding_as_baseline(
            &mut transaction,
            fixture.user_id,
            "000001",
            &holding,
        )
        .unwrap();
        transaction.commit().unwrap();

        let after = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(after.manual.shares, dec("500"));
        assert_eq!(after.manual.cost_basis, Some(dec("1000")));
        assert_eq!(after.manual.watermark, 1);
        assert_eq!(after.account_watermark, 1);
        assert_eq!(after.projection.shares, dec("500"));
        assert_eq!(after.projection.cost_basis, Some(dec("1000")));

        // 之后的新期次叠加在底稿之上。
        register_batch(
            &repository,
            fixture.user_id,
            "plan-adopt",
            occurrence(next, 1, "100"),
        );
        let second = repository
            .apply_posting(&apply_command(fixture.user_id, "plan-adopt", next, "100"))
            .unwrap()
            .value;
        assert_eq!(second.outcome, SipApplyOutcome::Applied { sequence: 2 });
        let later = repository
            .holding_snapshot(fixture.user_id, "000001")
            .unwrap();
        assert_eq!(later.projection.shares, dec("550"));
        assert_eq!(later.projection.cost_basis, Some(dec("1100")));
        assert_eq!(later.manual.shares, dec("500"));
    }
}
