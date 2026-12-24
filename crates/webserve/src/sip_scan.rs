use chrono::{DateTime, Datelike, Duration as ChronoDuration, NaiveDate, Utc};
use funddesk_core::sip::{
    schedule_date_in_shanghai, sip_confirmation_available_at, SipCalendar, SipPlanOccurrence,
};
use funddesk_service::sip_nav::{
    SipCalendarCacheRecord, SipCalendarResolution, SipNavLookupOutcome, SipNavLookupRequest,
    SipNavMetricsSnapshot, SipOfficialNavRecord, SipOfficialNavService,
    SIP_NAV_CONFIGURATION_COOLDOWN_SECONDS, SIP_NAV_FAILURE_BASE_SECONDS,
    SIP_NAV_FAILURE_MAX_SECONDS, SIP_NAV_INVALID_SOURCE_COOLDOWN_SECONDS,
    SIP_NAV_WAIT_RETRY_CAP_SECONDS,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::Arc;

use crate::sip_job::{SipJobReason, SipJobSnapshot, SipJobState};
use crate::sip_repo::{
    MaterializeSipScanCommand, RecordSipScannedNavCommand, SipPendingNavCandidate, SipRepoError,
    SipRepository, SipScannedNavObservation,
};

pub(crate) trait SipScanFundPolicy: Send + Sync {
    fn is_cross_border(&self, fund_code: &str) -> bool;
}

impl<F> SipScanFundPolicy for F
where
    F: Fn(&str) -> bool + Send + Sync,
{
    fn is_cross_border(&self, fund_code: &str) -> bool {
        self(fund_code)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SipScanCounts {
    pub(crate) accounts_scanned: usize,
    pub(crate) plans_scanned: usize,
    pub(crate) batches_created: usize,
    pub(crate) idempotent_hits: usize,
    pub(crate) nav_available: usize,
    pub(crate) waiting_for_nav: usize,
    pub(crate) waiting_for_confirmation: usize,
    pub(crate) retry_scheduled: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipScanCandidate {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) effective_date: NaiveDate,
    pub(crate) nav: SipOfficialNavRecord,
    pub(crate) archive_hit: bool,
    pub(crate) batch_created_by_scan: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanScanCursor {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) schedule_scanned_through: Option<NaiveDate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SipScanIssueKind {
    CalendarUnavailable,
    ScheduleUnavailable,
    PlanChanged,
    Repository,
    NavigationResultMissing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipScanIssue {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) kind: SipScanIssueKind,
    pub(crate) retryable: bool,
    pub(crate) message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipScanReport {
    pub(crate) as_of_date: NaiveDate,
    pub(crate) counts: SipScanCounts,
    pub(crate) candidates: Vec<SipScanCandidate>,
    pub(crate) cursors: Vec<SipPlanScanCursor>,
    pub(crate) issues: Vec<SipScanIssue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipScanError {
    Repository(SipRepoError),
}

impl fmt::Display for SipScanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repository(error) => write!(formatter, "SIP scan repository failure: {error}"),
        }
    }
}

impl std::error::Error for SipScanError {}

impl From<SipRepoError> for SipScanError {
    fn from(error: SipRepoError) -> Self {
        Self::Repository(error)
    }
}

#[derive(Clone)]
pub(crate) struct SipScheduleScanner {
    repository: SipRepository,
    nav: SipOfficialNavService,
    fund_policy: Arc<dyn SipScanFundPolicy>,
}

#[derive(Clone, Debug)]
struct SipPlanScanStep {
    occurrences: Vec<SipPlanOccurrence>,
    new_cursor: NaiveDate,
}

struct DueNavCandidate {
    request_id: String,
    candidate: SipPendingNavCandidate,
    batch_created_by_scan: bool,
}

struct PlanScanContext<'a> {
    now: DateTime<Utc>,
    today: NaiveDate,
    report: &'a mut SipScanReport,
    created_batches: &'a mut BTreeSet<(u64, String, NaiveDate)>,
    reused_batches: &'a mut BTreeSet<(u64, String, NaiveDate)>,
    calendar_cache: &'a mut HashMap<(String, NaiveDate, bool), SipCalendarResolution>,
}

#[derive(Debug)]
enum ScanBuildError {
    CalendarUnavailable(String),
    ScheduleUnavailable(String),
}

impl SipScheduleScanner {
    pub(crate) fn new(
        repository: SipRepository,
        nav: SipOfficialNavService,
        fund_policy: Arc<dyn SipScanFundPolicy>,
    ) -> Self {
        Self {
            repository,
            nav,
            fund_policy,
        }
    }

    pub(crate) fn nav_metrics(&self) -> SipNavMetricsSnapshot {
        self.nav.metrics()
    }

    pub(crate) async fn scan_once(
        &self,
        now: DateTime<Utc>,
    ) -> Result<SipScanReport, SipScanError> {
        let today = schedule_date_in_shanghai(now);
        let mut report = SipScanReport {
            as_of_date: today,
            counts: SipScanCounts::default(),
            candidates: Vec::new(),
            cursors: Vec::new(),
            issues: Vec::new(),
        };
        let mut accounts = BTreeSet::new();
        let mut created_batches = BTreeSet::new();
        let mut reused_batches = BTreeSet::new();
        let mut calendar_cache = HashMap::new();

        let plan_keys = self.repository.list_schedule_scan_plan_keys(today)?;
        for (user_id, plan_id) in plan_keys {
            report.counts.plans_scanned += 1;
            accounts.insert(user_id);
            let mut context = PlanScanContext {
                now,
                today,
                report: &mut report,
                created_batches: &mut created_batches,
                reused_batches: &mut reused_batches,
                calendar_cache: &mut calendar_cache,
            };
            self.scan_plan(user_id, &plan_id, &mut context)?;
        }

        let pending = self.repository.list_pending_nav_candidates(today, now)?;
        let mut eligible_pending = Vec::with_capacity(pending.len());
        let mut archive_requests = Vec::with_capacity(pending.len());
        for candidate in pending {
            accounts.insert(candidate.job.key.user_id);
            let key = (
                candidate.job.key.user_id,
                candidate.job.key.plan_id.clone(),
                candidate.job.key.effective_date,
            );
            let batch_created_by_scan = created_batches.contains(&key);
            if !batch_created_by_scan {
                reused_batches.insert(key);
            }
            if let Some(gate_at) =
                self.confirmation_gate_at(&candidate, today, now, &mut calendar_cache)
            {
                if now < gate_at {
                    report.counts.waiting_for_confirmation += 1;
                    self.schedule_confirmation_wait(&candidate, gate_at, now)?;
                    continue;
                }
            }
            archive_requests.push(SipNavLookupRequest {
                request_id: format!("archive:{}", eligible_pending.len()),
                fund_code: candidate.fund_code.clone(),
                effective_date: candidate.job.key.effective_date,
                cross_border: self.fund_policy.is_cross_border(&candidate.fund_code),
            });
            eligible_pending.push((candidate, batch_created_by_scan));
        }

        // 先查官方净值归档：同基金其他任务已归档的净值无需等退避到期，立即置 Ready。
        let archived_hits = self.archived_hits(&archive_requests);
        let mut due_candidates = Vec::new();
        let mut sleeping_candidates = Vec::new();
        for (index, (candidate, batch_created_by_scan)) in eligible_pending.into_iter().enumerate()
        {
            let archive_request_id = format!("archive:{index}");
            if let Some((nav, archive_hit)) = archived_hits.get(&archive_request_id) {
                self.record_ready_candidate(
                    &mut report,
                    &candidate,
                    batch_created_by_scan,
                    nav.clone(),
                    *archive_hit,
                    now,
                )?;
                continue;
            }
            if job_is_due(&candidate.job, now) {
                let request_id = due_candidates.len().to_string();
                due_candidates.push(DueNavCandidate {
                    request_id,
                    batch_created_by_scan,
                    candidate,
                });
            } else {
                sleeping_candidates.push((index, candidate, batch_created_by_scan));
            }
        }

        let had_due_candidates = !due_candidates.is_empty();
        let requests = due_candidates
            .iter()
            .map(|entry| SipNavLookupRequest {
                request_id: entry.request_id.clone(),
                fund_code: entry.candidate.fund_code.clone(),
                effective_date: entry.candidate.job.key.effective_date,
                cross_border: self.fund_policy.is_cross_border(&entry.candidate.fund_code),
            })
            .collect::<Vec<_>>();
        let mut outcomes = if requests.is_empty() {
            BTreeMap::new()
        } else {
            self.nav
                .lookup_batch(requests, now)
                .await
                .items
                .into_iter()
                .map(|item| (item.request_id, item.outcome))
                .collect::<BTreeMap<_, _>>()
        };

        for entry in due_candidates {
            let Some(outcome) = outcomes.remove(&entry.request_id) else {
                report.issues.push(SipScanIssue {
                    user_id: entry.candidate.job.key.user_id,
                    plan_id: entry.candidate.job.key.plan_id.clone(),
                    fund_code: entry.candidate.fund_code.clone(),
                    kind: SipScanIssueKind::NavigationResultMissing,
                    retryable: true,
                    message: "SIP-07 batch result omitted a NAV request".to_string(),
                });
                continue;
            };
            let (observation, ready_nav) = observation_from_outcome(outcome, now);
            let updated =
                self.repository
                    .record_scanned_nav_observation(&RecordSipScannedNavCommand {
                        key: entry.candidate.job.key.clone(),
                        now,
                        observation,
                    })?;
            let Some(updated) = updated else {
                continue;
            };
            match (updated.state, ready_nav) {
                (SipJobState::Ready, Some((nav, archive_hit))) => {
                    report.counts.nav_available += 1;
                    report.candidates.push(SipScanCandidate {
                        user_id: updated.key.user_id,
                        plan_id: updated.key.plan_id,
                        fund_code: entry.candidate.fund_code,
                        effective_date: updated.key.effective_date,
                        nav,
                        archive_hit,
                        batch_created_by_scan: entry.batch_created_by_scan,
                    });
                }
                (SipJobState::Waiting, None) => report.counts.waiting_for_nav += 1,
                (SipJobState::RetryScheduled, None) => {
                    report.counts.retry_scheduled += 1;
                }
                _ => {}
            }
        }

        // 本轮上游抓取可能刚归档了其他等待批次的净值：再查一次归档并立即唤醒，
        // 避免同基金已有净值时还要等下一个退避周期。
        let wake_hits = if had_due_candidates && !sleeping_candidates.is_empty() {
            let wake_requests = sleeping_candidates
                .iter()
                .map(|(index, candidate, _)| SipNavLookupRequest {
                    request_id: format!("wake:{index}"),
                    fund_code: candidate.fund_code.clone(),
                    effective_date: candidate.job.key.effective_date,
                    cross_border: self.fund_policy.is_cross_border(&candidate.fund_code),
                })
                .collect::<Vec<_>>();
            self.archived_hits(&wake_requests)
        } else {
            BTreeMap::new()
        };
        for (index, candidate, batch_created_by_scan) in sleeping_candidates {
            let wake_request_id = format!("wake:{index}");
            if let Some((nav, archive_hit)) = wake_hits.get(&wake_request_id) {
                self.record_ready_candidate(
                    &mut report,
                    &candidate,
                    batch_created_by_scan,
                    nav.clone(),
                    *archive_hit,
                    now,
                )?;
                continue;
            }
            match candidate.job.state {
                SipJobState::Waiting => report.counts.waiting_for_nav += 1,
                SipJobState::RetryScheduled => report.counts.retry_scheduled += 1,
                _ => {}
            }
        }

        report.counts.accounts_scanned = accounts.len();
        report.counts.idempotent_hits = reused_batches.len();
        report.candidates.sort_by(|left, right| {
            (
                left.fund_code.as_str(),
                left.effective_date,
                left.user_id,
                left.plan_id.as_str(),
            )
                .cmp(&(
                    right.fund_code.as_str(),
                    right.effective_date,
                    right.user_id,
                    right.plan_id.as_str(),
                ))
        });
        Ok(report)
    }

    fn archived_hits(
        &self,
        requests: &[SipNavLookupRequest],
    ) -> BTreeMap<String, (SipOfficialNavRecord, bool)> {
        self.nav
            .lookup_archived_batch(requests)
            .into_iter()
            .filter_map(|item| match item.outcome {
                SipNavLookupOutcome::Available { nav, archive_hit } => {
                    Some((item.request_id, (nav, archive_hit)))
                }
                _ => None,
            })
            .collect()
    }

    fn confirmation_gate_at(
        &self,
        candidate: &SipPendingNavCandidate,
        today: NaiveDate,
        now: DateTime<Utc>,
        calendar_cache: &mut HashMap<(String, NaiveDate, bool), SipCalendarResolution>,
    ) -> Option<DateTime<Utc>> {
        let cross_border = self.fund_policy.is_cross_border(&candidate.fund_code);
        let key = (candidate.fund_code.clone(), today, cross_border);
        let resolution = if let Some(cached) = calendar_cache.get(&key) {
            cached.clone()
        } else {
            let resolved =
                self.nav
                    .resolve_execution_date(&candidate.fund_code, today, cross_border, now);
            calendar_cache.insert(key, resolved.clone());
            resolved
        };
        let calendar = match resolution {
            SipCalendarResolution::Open { calendar, .. }
            | SipCalendarResolution::Deferred { calendar, .. } => calendar.calendar,
            // 日历源暂时不可用时也至少按标准交易日（跳过周末）延后确认，
            // 不能在确认日之前提前入账。
            _ => SipCalendar::standard(0),
        };
        sip_confirmation_available_at(candidate.job.key.effective_date, cross_border, &calendar)
    }

    fn schedule_confirmation_wait(
        &self,
        candidate: &SipPendingNavCandidate,
        gate_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), SipScanError> {
        if candidate.job.state == SipJobState::Waiting
            && candidate.job.reason == Some(SipJobReason::WaitingForNav)
            && candidate.job.next_attempt_at == Some(gate_at)
        {
            return Ok(());
        }
        self.repository
            .record_scanned_nav_observation(&RecordSipScannedNavCommand {
                key: candidate.job.key.clone(),
                now,
                observation: SipScannedNavObservation::WaitingForNav {
                    next_check_at: gate_at,
                },
            })?;
        Ok(())
    }

    fn record_ready_candidate(
        &self,
        report: &mut SipScanReport,
        candidate: &SipPendingNavCandidate,
        batch_created_by_scan: bool,
        nav: SipOfficialNavRecord,
        archive_hit: bool,
        now: DateTime<Utc>,
    ) -> Result<(), SipScanError> {
        let updated =
            self.repository
                .record_scanned_nav_observation(&RecordSipScannedNavCommand {
                    key: candidate.job.key.clone(),
                    now,
                    observation: SipScannedNavObservation::Ready,
                })?;
        let Some(updated) = updated else {
            return Ok(());
        };
        if updated.state != SipJobState::Ready {
            return Ok(());
        }
        report.counts.nav_available += 1;
        report.candidates.push(SipScanCandidate {
            user_id: updated.key.user_id,
            plan_id: updated.key.plan_id,
            fund_code: candidate.fund_code.clone(),
            effective_date: updated.key.effective_date,
            nav,
            archive_hit,
            batch_created_by_scan,
        });
        Ok(())
    }

    fn scan_plan(
        &self,
        user_id: u64,
        plan_id: &str,
        context: &mut PlanScanContext<'_>,
    ) -> Result<(), SipScanError> {
        let now = context.now;
        let today = context.today;
        let report = &mut *context.report;
        let created_batches = &mut *context.created_batches;
        let reused_batches = &mut *context.reused_batches;
        let calendar_cache = &mut *context.calendar_cache;
        let mut observed_cursor = None;
        for attempt in 0..3 {
            let snapshot = match self.repository.plan_snapshot(user_id, plan_id) {
                Ok(snapshot) => snapshot,
                Err(SipRepoError::NotFound) => return Ok(()),
                Err(error) => {
                    report.issues.push(SipScanIssue {
                        user_id,
                        plan_id: plan_id.to_string(),
                        fund_code: String::new(),
                        kind: SipScanIssueKind::Repository,
                        retryable: error.is_retryable(),
                        message: error.to_string(),
                    });
                    return Ok(());
                }
            };
            observed_cursor = snapshot.schedule_scanned_through;

            let step = if snapshot
                .confirmed_through
                .is_some_and(|confirmed| confirmed >= today)
                && snapshot.schedule_scanned_through < Some(today)
            {
                Some(SipPlanScanStep {
                    occurrences: Vec::new(),
                    new_cursor: today,
                })
            } else {
                let cross_border = self.fund_policy.is_cross_border(&snapshot.fund_code);
                let calendar_key = (snapshot.fund_code.clone(), today, cross_border);
                let resolution = if let Some(cached) = calendar_cache.get(&calendar_key) {
                    cached.clone()
                } else {
                    let resolved = self.nav.resolve_execution_date(
                        &snapshot.fund_code,
                        today,
                        cross_border,
                        now,
                    );
                    calendar_cache.insert(calendar_key, resolved.clone());
                    resolved
                };
                let calendar = match resolution {
                    SipCalendarResolution::Open { calendar, .. }
                    | SipCalendarResolution::Deferred { calendar, .. } => calendar,
                    SipCalendarResolution::Unavailable { .. } => {
                        // 日历源没有该年份的休市日表时，重试也不会变好：
                        // 标记为不可重试，让现有"基金不可用"告警把它暴露出来，
                        // 避免计划在跨年后静默停摆。
                        let covered = funddesk_core::clock::exchange_holiday_calendar_years();
                        let missing_year =
                            !funddesk_core::clock::has_exchange_holiday_calendar(today.year());
                        report.issues.push(SipScanIssue {
                            user_id,
                            plan_id: plan_id.to_string(),
                            fund_code: snapshot.fund_code.clone(),
                            kind: SipScanIssueKind::CalendarUnavailable,
                            retryable: !missing_year,
                            message: if missing_year {
                                format!(
                                    "缺少 {} 年交易日历数据（已登记年份：{}），定投计划在该年份不会生成批次；请在 crates/core/src/clock.rs 补充国务院节假日安排",
                                    today.year(),
                                    covered
                                        .iter()
                                        .map(|year| year.to_string())
                                        .collect::<Vec<_>>()
                                        .join("、")
                                )
                            } else {
                                "calendar is unavailable for the scan date".to_string()
                            },
                        });
                        break;
                    }
                    SipCalendarResolution::UnsupportedFund => {
                        report.issues.push(SipScanIssue {
                            user_id,
                            plan_id: plan_id.to_string(),
                            fund_code: snapshot.fund_code.clone(),
                            kind: SipScanIssueKind::CalendarUnavailable,
                            retryable: false,
                            message: "fund code is unsupported by the calendar".to_string(),
                        });
                        break;
                    }
                    SipCalendarResolution::StorageFailure { retryable, message } => {
                        report.issues.push(SipScanIssue {
                            user_id,
                            plan_id: plan_id.to_string(),
                            fund_code: snapshot.fund_code.clone(),
                            kind: SipScanIssueKind::CalendarUnavailable,
                            retryable,
                            message,
                        });
                        break;
                    }
                };
                match build_plan_scan_step(&snapshot, &calendar, today) {
                    Ok(step) => Some(step),
                    Err(ScanBuildError::CalendarUnavailable(message)) => {
                        report.issues.push(SipScanIssue {
                            user_id,
                            plan_id: plan_id.to_string(),
                            fund_code: snapshot.fund_code.clone(),
                            kind: SipScanIssueKind::CalendarUnavailable,
                            retryable: true,
                            message,
                        });
                        break;
                    }
                    Err(ScanBuildError::ScheduleUnavailable(message)) => {
                        report.issues.push(SipScanIssue {
                            user_id,
                            plan_id: plan_id.to_string(),
                            fund_code: snapshot.fund_code.clone(),
                            kind: SipScanIssueKind::ScheduleUnavailable,
                            retryable: true,
                            message,
                        });
                        break;
                    }
                }
            };

            let Some(step) = step else {
                continue;
            };
            if step.occurrences.is_empty()
                && snapshot.schedule_scanned_through == Some(step.new_cursor)
            {
                observed_cursor = snapshot.schedule_scanned_through;
                break;
            }

            let command = MaterializeSipScanCommand {
                user_id,
                plan_id: plan_id.to_string(),
                expected_revision: snapshot.revision,
                expected_confirmed_through: snapshot.confirmed_through,
                expected_schedule_scanned_through: snapshot.schedule_scanned_through,
                new_schedule_scanned_through: step.new_cursor,
                occurrences: step.occurrences,
            };
            match self.repository.materialize_scan(&command) {
                Ok(written) => {
                    observed_cursor = written.value.schedule_scanned_through;
                    for (occurrence, result) in command
                        .occurrences
                        .iter()
                        .zip(written.value.batch_results.iter())
                    {
                        if result.created {
                            report.counts.batches_created += 1;
                            created_batches.insert((
                                user_id,
                                plan_id.to_string(),
                                occurrence.occurrence.effective_date,
                            ));
                        } else {
                            reused_batches.insert((
                                user_id,
                                plan_id.to_string(),
                                occurrence.occurrence.effective_date,
                            ));
                        }
                    }
                    break;
                }
                Err(
                    SipRepoError::RevisionConflict { .. } | SipRepoError::ScanStateConflict { .. },
                ) if attempt < 2 => {}
                Err(
                    SipRepoError::RevisionConflict { .. } | SipRepoError::ScanStateConflict { .. },
                ) => {
                    report.issues.push(SipScanIssue {
                        user_id,
                        plan_id: plan_id.to_string(),
                        fund_code: snapshot.fund_code.clone(),
                        kind: SipScanIssueKind::PlanChanged,
                        retryable: true,
                        message: "plan changed repeatedly while the scanner was advancing"
                            .to_string(),
                    });
                    break;
                }
                Err(error) => {
                    report.issues.push(SipScanIssue {
                        user_id,
                        plan_id: plan_id.to_string(),
                        fund_code: snapshot.fund_code.clone(),
                        kind: SipScanIssueKind::Repository,
                        retryable: error.is_retryable(),
                        message: error.to_string(),
                    });
                    break;
                }
            }
        }
        report.cursors.push(SipPlanScanCursor {
            user_id,
            plan_id: plan_id.to_string(),
            schedule_scanned_through: observed_cursor,
        });
        Ok(())
    }
}

fn build_plan_scan_step(
    snapshot: &crate::sip_repo::SipPlanSnapshot,
    calendar: &SipCalendarCacheRecord,
    today: NaiveDate,
) -> Result<SipPlanScanStep, ScanBuildError> {
    let floor = latest_date(
        snapshot.schedule_scanned_through,
        snapshot.confirmed_through,
    );
    let effective_limit = calendar
        .valid_through
        .map_or(today, |valid_through| today.min(valid_through));

    if let Some(valid_from) = calendar.valid_from {
        let starts_at_coverage = floor
            .and_then(|date| date.succ_opt())
            .is_some_and(|next| next >= valid_from);
        let earliest_plan_date = snapshot
            .plan
            .versions
            .iter()
            .map(|version| version.schedule.start_date.max(version.effective_from))
            .min();
        if !starts_at_coverage && earliest_plan_date.is_some_and(|date| date < valid_from) {
            return Err(ScanBuildError::CalendarUnavailable(
                "calendar does not cover the plan's earliest unscanned scheduled date".to_string(),
            ));
        }
    }

    let expanded = snapshot
        .plan
        .expand(&calendar.calendar, effective_limit)
        .map_err(|error| ScanBuildError::ScheduleUnavailable(error.to_string()))?;
    let mut occurrences = Vec::new();
    let mut earliest_blocked = None;
    for mut occurrence in expanded {
        occurrence
            .occurrence
            .scheduled_dates
            .retain(|date| floor.is_none_or(|scanned| *date > scanned));
        if occurrence.occurrence.scheduled_dates.is_empty() {
            continue;
        }
        let before_coverage = calendar.valid_from.is_some_and(|valid_from| {
            occurrence
                .occurrence
                .scheduled_dates
                .iter()
                .any(|date| *date < valid_from)
        });
        if before_coverage || occurrence.occurrence.effective_date > effective_limit {
            let first = occurrence
                .occurrence
                .scheduled_dates
                .first()
                .copied()
                .ok_or_else(|| {
                    ScanBuildError::ScheduleUnavailable(
                        "core schedule expansion returned an occurrence without dates".to_string(),
                    )
                })?;
            earliest_blocked =
                Some(earliest_blocked.map_or(first, |current: NaiveDate| current.min(first)));
            continue;
        }
        occurrences.push(occurrence);
    }

    let mut new_cursor = effective_limit;
    if let Some(blocked) = earliest_blocked {
        if let Some(previous) = blocked.pred_opt() {
            new_cursor = new_cursor.min(previous);
        }
    }
    new_cursor = latest_date(Some(new_cursor), floor).unwrap_or(effective_limit);
    if occurrences.iter().any(|occurrence| {
        occurrence
            .occurrence
            .scheduled_dates
            .last()
            .is_none_or(|date| *date > new_cursor)
    }) {
        return Err(ScanBuildError::ScheduleUnavailable(
            "core schedule expansion produced an occurrence beyond the safe cursor".to_string(),
        ));
    }

    Ok(SipPlanScanStep {
        occurrences,
        new_cursor,
    })
}

fn latest_date(left: Option<NaiveDate>, right: Option<NaiveDate>) -> Option<NaiveDate> {
    left.into_iter().chain(right).max()
}

fn job_is_due(job: &SipJobSnapshot, now: DateTime<Utc>) -> bool {
    match job.state {
        SipJobState::Ready => true,
        SipJobState::Waiting => match job.next_attempt_at {
            None => true,
            Some(next) => {
                // 兼容旧版本写入的超长等待（最长 24 小时）：超过 1 小时上限的等待直接视为到期重探。
                next <= now || next > now + ChronoDuration::seconds(SIP_NAV_WAIT_RETRY_CAP_SECONDS)
            }
        },
        SipJobState::RetryScheduled => job.next_attempt_at.is_none_or(|next| next <= now),
        SipJobState::Leased => job.lease_expires_at.is_some_and(|expires| expires <= now),
        _ => false,
    }
}

fn observation_from_outcome(
    outcome: SipNavLookupOutcome,
    now: DateTime<Utc>,
) -> (
    SipScannedNavObservation,
    Option<(SipOfficialNavRecord, bool)>,
) {
    match outcome {
        SipNavLookupOutcome::Available { nav, archive_hit } => {
            (SipScannedNavObservation::Ready, Some((nav, archive_hit)))
        }
        SipNavLookupOutcome::WaitingForNav { next_check_at, .. } => (
            SipScannedNavObservation::WaitingForNav { next_check_at },
            None,
        ),
        SipNavLookupOutcome::RetryableFailure { next_check_at, .. }
        | SipNavLookupOutcome::InvalidSourceData { next_check_at, .. }
        | SipNavLookupOutcome::InvalidSourceConfiguration { next_check_at, .. } => (
            SipScannedNavObservation::RetryScheduled {
                reason: SipJobReason::RetryableExternal,
                next_check_at,
            },
            None,
        ),
        SipNavLookupOutcome::SourceConflict { .. } => (
            SipScannedNavObservation::RetryScheduled {
                reason: SipJobReason::RetryableExternal,
                next_check_at: retry_at(now, SIP_NAV_INVALID_SOURCE_COOLDOWN_SECONDS),
            },
            None,
        ),
        SipNavLookupOutcome::UnsupportedFund => (
            SipScannedNavObservation::RetryScheduled {
                reason: SipJobReason::RetryableExternal,
                next_check_at: retry_at(now, SIP_NAV_CONFIGURATION_COOLDOWN_SECONDS),
            },
            None,
        ),
        SipNavLookupOutcome::InvalidRequest { .. } => (
            SipScannedNavObservation::RetryScheduled {
                reason: SipJobReason::RetryableExternal,
                next_check_at: retry_at(now, SIP_NAV_FAILURE_BASE_SECONDS),
            },
            None,
        ),
        SipNavLookupOutcome::StorageFailure { retryable, .. } => (
            SipScannedNavObservation::RetryScheduled {
                reason: if retryable {
                    SipJobReason::RetryableDatabase
                } else {
                    SipJobReason::RetryableExternal
                },
                next_check_at: retry_at(now, SIP_NAV_FAILURE_MAX_SECONDS),
            },
            None,
        ),
    }
}

fn retry_at(now: DateTime<Utc>, seconds: i64) -> DateTime<Utc> {
    now.checked_add_signed(ChronoDuration::seconds(seconds))
        .unwrap_or(now)
}

#[cfg(test)]
#[path = "sip_scan_tests.rs"]
mod tests;
