use chrono::{DateTime, Utc};
use funddesk_core::sip::{SipApplyOutcome, SipBatchPosting, SipBatchStatus, SipError};
use std::fmt;

use crate::sip_job::{
    SipClaimedJob, SipCompleteJobCommand, SipJobDisposition, SipJobKey, SipJobSnapshot,
    SipReleaseJobCommand, SipSubmitLeasedPostingCommand, SipWorkerFaultPoint,
};
use crate::sip_repo::{
    ApplySipPostingResult, SipClaimSpecificJobCommand, SipPostingSnapshot, SipRepoError,
    SipRepository, SipWriteResult,
};
use crate::sip_scan::{SipScanCandidate, SipScanReport};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPostingRunOptions {
    pub(crate) worker_id: String,
    pub(crate) now: DateTime<Utc>,
    pub(crate) lease_ttl_seconds: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SipPostingRunCounts {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipCandidatePostingRecord {
    pub(crate) key: SipJobKey,
    pub(crate) outcome: SipCandidatePostingOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipCandidatePostingOutcome {
    Completed {
        posting: ApplySipPostingResult,
        job: SipJobSnapshot,
        cache_warning: Option<String>,
    },
    Finalized {
        status: SipBatchStatus,
        job: Option<SipJobSnapshot>,
        message: Option<String>,
    },
    NotClaimed {
        batch_status: SipBatchStatus,
        message: String,
    },
    RetryScheduled {
        job: SipJobSnapshot,
    },
    LeaseLost {
        message: String,
    },
    CompletionPending {
        posting: ApplySipPostingResult,
        cache_warning: Option<String>,
        message: String,
    },
    RecoveryPending {
        message: String,
    },
    Rejected {
        job: Option<SipJobSnapshot>,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipCompletionRecoveryRecord {
    pub(crate) key: SipJobKey,
    pub(crate) outcome: SipCompletionRecoveryOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipCompletionRecoveryOutcome {
    Completed { job: SipJobSnapshot },
    NotClaimed,
    LeaseLost { message: String },
    CompletionPending { message: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SipPostingRunReport {
    pub(crate) counts: SipPostingRunCounts,
    pub(crate) recoveries: Vec<SipCompletionRecoveryRecord>,
    pub(crate) outcomes: Vec<SipCandidatePostingRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SipPostingError {
    Repository(SipRepoError),
}

impl fmt::Display for SipPostingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repository(error) => write!(formatter, "SIP posting repository failure: {error}"),
        }
    }
}

impl std::error::Error for SipPostingError {}

impl From<SipRepoError> for SipPostingError {
    fn from(error: SipRepoError) -> Self {
        Self::Repository(error)
    }
}

#[derive(Clone)]
pub(crate) struct SipPostingEngine {
    repository: SipRepository,
}

impl SipPostingEngine {
    pub(crate) fn new(repository: SipRepository) -> Self {
        Self { repository }
    }

    pub(crate) fn post_scan_report(
        &self,
        report: &SipScanReport,
        options: &SipPostingRunOptions,
    ) -> Result<SipPostingRunReport, SipPostingError> {
        self.post_scan_report_inner(report, options, None)
    }

    pub(crate) fn post_candidates(
        &self,
        candidates: &[SipScanCandidate],
        options: &SipPostingRunOptions,
    ) -> Result<SipPostingRunReport, SipPostingError> {
        self.post_candidates_inner(candidates, options, None)
    }

    #[cfg(test)]
    pub(crate) fn post_scan_report_with_fault(
        &self,
        report: &SipScanReport,
        options: &SipPostingRunOptions,
        fault: SipWorkerFaultPoint,
    ) -> Result<SipPostingRunReport, SipPostingError> {
        self.post_scan_report_inner(report, options, Some(fault))
    }

    fn post_scan_report_inner(
        &self,
        report: &SipScanReport,
        options: &SipPostingRunOptions,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipPostingRunReport, SipPostingError> {
        let mut result = SipPostingRunReport::default();
        self.recover_completed_jobs_inner(options, &mut result)?;
        let candidates = self.post_candidates_inner(&report.candidates, options, fault)?;
        result.outcomes = candidates.outcomes;
        result.counts.candidates_considered = result.outcomes.len();
        result.counts.applied += candidates.counts.applied;
        result.counts.already_applied += candidates.counts.already_applied;
        result.counts.finalized_batches += candidates.counts.finalized_batches;
        result.counts.not_claimed += candidates.counts.not_claimed;
        result.counts.retry_scheduled += candidates.counts.retry_scheduled;
        result.counts.lease_lost += candidates.counts.lease_lost;
        result.counts.completion_pending += candidates.counts.completion_pending;
        result.counts.recovery_pending += candidates.counts.recovery_pending;
        result.counts.rejected += candidates.counts.rejected;
        result.counts.cache_warnings += candidates.counts.cache_warnings;
        Ok(result)
    }

    pub(crate) fn recover_completed_jobs(
        &self,
        options: &SipPostingRunOptions,
    ) -> Result<Vec<SipCompletionRecoveryRecord>, SipPostingError> {
        let mut report = SipPostingRunReport::default();
        self.recover_completed_jobs_inner(options, &mut report)?;
        Ok(report.recoveries)
    }

    fn recover_completed_jobs_inner(
        &self,
        options: &SipPostingRunOptions,
        report: &mut SipPostingRunReport,
    ) -> Result<(), SipPostingError> {
        let keys = self
            .repository
            .list_recoverable_completed_job_keys(options.now)?;
        for key in keys {
            let claimed = match self.repository.claim_job(&SipClaimSpecificJobCommand {
                key: key.clone(),
                worker_id: options.worker_id.clone(),
                now: options.now,
                lease_ttl_seconds: options.lease_ttl_seconds,
            }) {
                Ok(Some(claimed)) => claimed,
                Ok(None) => {
                    report.recoveries.push(SipCompletionRecoveryRecord {
                        key,
                        outcome: SipCompletionRecoveryOutcome::NotClaimed,
                    });
                    continue;
                }
                Err(SipRepoError::JobNotFound) => continue,
                Err(error) => return Err(error.into()),
            };
            let outcome = if matches!(
                claimed.batch_status,
                SipBatchStatus::Applied | SipBatchStatus::Reversed
            ) {
                match self.repository.complete_job(&SipCompleteJobCommand {
                    lease: claimed.lease.clone(),
                    now: options.now,
                }) {
                    Ok(job) => SipCompletionRecoveryOutcome::Completed { job },
                    Err(SipRepoError::JobLeaseLost | SipRepoError::JobLeaseExpired) => {
                        SipCompletionRecoveryOutcome::LeaseLost {
                            message: "SIP lease expired during completion recovery".to_string(),
                        }
                    }
                    Err(error) => SipCompletionRecoveryOutcome::CompletionPending {
                        message: error.to_string(),
                    },
                }
            } else {
                let _ = self.repository.release_job(&SipReleaseJobCommand {
                    lease: claimed.lease,
                    now: options.now,
                    disposition: SipJobDisposition::BatchClosed,
                    retry_after_seconds: None,
                    message: Some("批次已关闭，补处理任务关闭".to_string()),
                });
                SipCompletionRecoveryOutcome::NotClaimed
            };
            accumulate_recovery(&mut report.counts, &outcome);
            report
                .recoveries
                .push(SipCompletionRecoveryRecord { key, outcome });
        }
        Ok(())
    }

    fn post_candidates_inner(
        &self,
        candidates: &[SipScanCandidate],
        options: &SipPostingRunOptions,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipPostingRunReport, SipPostingError> {
        let mut ordered = candidates.to_vec();
        ordered.sort_by(|left, right| {
            (
                left.user_id,
                left.effective_date,
                left.fund_code.as_str(),
                left.plan_id.as_str(),
            )
                .cmp(&(
                    right.user_id,
                    right.effective_date,
                    right.fund_code.as_str(),
                    right.plan_id.as_str(),
                ))
        });
        let mut report = SipPostingRunReport {
            counts: SipPostingRunCounts {
                candidates_considered: ordered.len(),
                ..SipPostingRunCounts::default()
            },
            recoveries: Vec::new(),
            outcomes: Vec::with_capacity(ordered.len()),
        };
        for candidate in ordered {
            let key = SipJobKey {
                user_id: candidate.user_id,
                plan_id: candidate.plan_id.clone(),
                effective_date: candidate.effective_date,
            };
            let outcome = self.post_candidate_inner(&candidate, options, fault)?;
            accumulate_candidate(&mut report.counts, &outcome);
            report
                .outcomes
                .push(SipCandidatePostingRecord { key, outcome });
        }
        Ok(report)
    }

    fn post_candidate_inner(
        &self,
        candidate: &SipScanCandidate,
        options: &SipPostingRunOptions,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipCandidatePostingOutcome, SipPostingError> {
        let prepared = match self.repository.load_posting_snapshot(
            candidate.user_id,
            &candidate.plan_id,
            candidate.effective_date,
            candidate.nav.nav_date,
        ) {
            Ok(snapshot) => snapshot,
            Err(SipRepoError::NotFound) => {
                return Ok(SipCandidatePostingOutcome::Rejected {
                    job: None,
                    message: "plan or batch was not found".to_string(),
                });
            }
            Err(error) => return Err(error.into()),
        };
        if let Err(message) = build_posting(candidate, &prepared) {
            return Ok(SipCandidatePostingOutcome::Rejected { job: None, message });
        }
        if matches!(
            prepared.status,
            SipBatchStatus::Skipped | SipBatchStatus::Reversed
        ) {
            return Ok(SipCandidatePostingOutcome::Finalized {
                status: prepared.status,
                job: None,
                message: Some("batch is already closed".to_string()),
            });
        }

        let key = SipJobKey {
            user_id: candidate.user_id,
            plan_id: candidate.plan_id.clone(),
            effective_date: candidate.effective_date,
        };
        let claimed = match self.repository.claim_job(&SipClaimSpecificJobCommand {
            key: key.clone(),
            worker_id: options.worker_id.clone(),
            now: options.now,
            lease_ttl_seconds: options.lease_ttl_seconds,
        }) {
            Ok(Some(claimed)) => claimed,
            Ok(None) => {
                if let Ok(job) = self.repository.job_snapshot(&key) {
                    if job.state == crate::sip_job::SipJobState::Completed {
                        let current = self.repository.load_posting_snapshot(
                            candidate.user_id,
                            &candidate.plan_id,
                            candidate.effective_date,
                            candidate.nav.nav_date,
                        )?;
                        if current.status == SipBatchStatus::Applied {
                            return self.completed_noop(candidate, &current, job);
                        }
                    }
                }
                return Ok(SipCandidatePostingOutcome::NotClaimed {
                    batch_status: prepared.status,
                    message: "SIP job is not due or is already finalized".to_string(),
                });
            }
            Err(SipRepoError::JobNotFound) => {
                return Ok(SipCandidatePostingOutcome::NotClaimed {
                    batch_status: prepared.status,
                    message: "SIP job was not found".to_string(),
                });
            }
            Err(error) => return Err(error.into()),
        };

        self.finish_claimed_candidate(candidate, &claimed, options, fault)
    }

    fn finish_claimed_candidate(
        &self,
        candidate: &SipScanCandidate,
        claimed: &SipClaimedJob,
        options: &SipPostingRunOptions,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipCandidatePostingOutcome, SipPostingError> {
        let current = self.repository.load_posting_snapshot(
            candidate.user_id,
            &candidate.plan_id,
            candidate.effective_date,
            candidate.nav.nav_date,
        )?;
        let posting = match build_posting(candidate, &current) {
            Ok(posting) => posting,
            Err(message) => {
                return Ok(self.release_with_disposition(
                    claimed,
                    options,
                    SipJobDisposition::PermanentInput,
                    OutcomeRelease::Rejected(message.clone()),
                    Some(message),
                ));
            }
        };
        if matches!(
            current.status,
            SipBatchStatus::Skipped | SipBatchStatus::Reversed
        ) {
            return Ok(self.release_with_disposition(
                claimed,
                options,
                SipJobDisposition::BatchClosed,
                OutcomeRelease::Finalized {
                    status: current.status,
                    message: Some("batch closed before posting".to_string()),
                },
                Some("入账前批次已关闭".to_string()),
            ));
        }

        let submitted = self.submit_leased(
            &SipSubmitLeasedPostingCommand {
                lease: claimed.lease.clone(),
                posting,
                now: options.now,
            },
            fault,
        );
        let submitted = match submitted {
            Ok(submitted) => submitted,
            Err(error) => {
                return Ok(self.outcome_from_submit_error(claimed, options, error));
            }
        };
        if fault == Some(SipWorkerFaultPoint::AfterCommitBeforeJobCompletion) {
            return Ok(SipCandidatePostingOutcome::CompletionPending {
                posting: submitted.value,
                cache_warning: submitted.cache_warning,
                message: "job completion was interrupted after posting commit".to_string(),
            });
        }
        match self.repository.complete_job(&SipCompleteJobCommand {
            lease: claimed.lease.clone(),
            now: options.now,
        }) {
            Ok(job) => Ok(SipCandidatePostingOutcome::Completed {
                posting: submitted.value,
                job,
                cache_warning: submitted.cache_warning,
            }),
            Err(error) => Ok(SipCandidatePostingOutcome::CompletionPending {
                posting: submitted.value,
                cache_warning: submitted.cache_warning,
                message: error.to_string(),
            }),
        }
    }

    fn submit_leased(
        &self,
        command: &SipSubmitLeasedPostingCommand,
        fault: Option<SipWorkerFaultPoint>,
    ) -> Result<SipWriteResult<ApplySipPostingResult>, SipRepoError> {
        let _ = fault;
        #[cfg(test)]
        if let Some(fault) = fault {
            if matches!(
                fault,
                SipWorkerFaultPoint::BeforeBatchWrite
                    | SipWorkerFaultPoint::AfterBatchWriteBeforeCommit
            ) {
                return self
                    .repository
                    .submit_leased_posting_with_fault(command, fault);
            }
        }
        self.repository.submit_leased_posting(command)
    }

    fn completed_noop(
        &self,
        candidate: &SipScanCandidate,
        snapshot: &SipPostingSnapshot,
        job: SipJobSnapshot,
    ) -> Result<SipCandidatePostingOutcome, SipPostingError> {
        let sequence = snapshot.sequence.ok_or_else(|| {
            SipPostingError::Repository(SipRepoError::CorruptData(
                "applied batch is missing its sequence".to_string(),
            ))
        })?;
        let holding = self
            .repository
            .holding_snapshot(candidate.user_id, &snapshot.fund_code)?;
        Ok(SipCandidatePostingOutcome::Completed {
            posting: ApplySipPostingResult {
                outcome: SipApplyOutcome::AlreadyApplied { sequence },
                projection: holding.projection,
                account_watermark: holding.account_watermark,
            },
            job,
            cache_warning: None,
        })
    }

    fn outcome_from_submit_error(
        &self,
        claimed: &SipClaimedJob,
        options: &SipPostingRunOptions,
        error: SipRepoError,
    ) -> SipCandidatePostingOutcome {
        match error {
            SipRepoError::JobLeaseLost | SipRepoError::JobLeaseExpired => {
                SipCandidatePostingOutcome::LeaseLost {
                    message: "SIP lease was lost while submitting the posting".to_string(),
                }
            }
            SipRepoError::JobManualHoldingConflict => self.release_with_disposition(
                claimed,
                options,
                SipJobDisposition::ManualHoldingConflict,
                OutcomeRelease::RetryScheduled,
                Some("任务认领后手动持仓发生变化，未自动覆盖".to_string()),
            ),
            SipRepoError::Domain(SipError::InvalidBatchTransition { status, .. })
                if matches!(status, SipBatchStatus::Skipped | SipBatchStatus::Reversed) =>
            {
                self.release_with_disposition(
                    claimed,
                    options,
                    SipJobDisposition::BatchClosed,
                    OutcomeRelease::Finalized {
                        status,
                        message: Some("batch is no longer pending".to_string()),
                    },
                    Some("批次已不是待入账状态".to_string()),
                )
            }
            SipRepoError::RetryableDatabase(_)
            | SipRepoError::Database(_)
            | SipRepoError::InjectedWorkerFault(_) => SipCandidatePostingOutcome::RecoveryPending {
                message: "posting outcome is uncertain; the lease was retained".to_string(),
            },
            other => self.release_with_disposition(
                claimed,
                options,
                SipJobDisposition::PermanentInput,
                OutcomeRelease::Rejected(other.to_string()),
                Some(other.to_string()),
            ),
        }
    }

    fn release_with_disposition(
        &self,
        claimed: &SipClaimedJob,
        options: &SipPostingRunOptions,
        disposition: SipJobDisposition,
        successful: OutcomeRelease,
        message: Option<String>,
    ) -> SipCandidatePostingOutcome {
        match self.repository.release_job(&SipReleaseJobCommand {
            lease: claimed.lease.clone(),
            now: options.now,
            disposition,
            retry_after_seconds: None,
            message,
        }) {
            Ok(job) => match successful {
                OutcomeRelease::RetryScheduled => {
                    SipCandidatePostingOutcome::RetryScheduled { job }
                }
                OutcomeRelease::Finalized { status, message } => {
                    SipCandidatePostingOutcome::Finalized {
                        status,
                        job: Some(job),
                        message,
                    }
                }
                OutcomeRelease::Rejected(message) => SipCandidatePostingOutcome::Rejected {
                    job: Some(job),
                    message,
                },
            },
            Err(SipRepoError::JobLeaseLost | SipRepoError::JobLeaseExpired) => {
                SipCandidatePostingOutcome::LeaseLost {
                    message: "SIP lease was lost while releasing the job".to_string(),
                }
            }
            Err(error) => SipCandidatePostingOutcome::RecoveryPending {
                message: error.to_string(),
            },
        }
    }
}

enum OutcomeRelease {
    RetryScheduled,
    Finalized {
        status: SipBatchStatus,
        message: Option<String>,
    },
    Rejected(String),
}

fn build_posting(
    candidate: &SipScanCandidate,
    snapshot: &SipPostingSnapshot,
) -> Result<SipBatchPosting, String> {
    if snapshot.user_id != candidate.user_id
        || snapshot.plan_id != candidate.plan_id
        || snapshot.fund_code != candidate.fund_code
        || snapshot.occurrence.effective_date != candidate.effective_date
        || candidate.nav.fund_code != candidate.fund_code
    {
        return Err(
            "candidate does not match its account, plan, fund, or effective date".to_string(),
        );
    }
    let archived = snapshot
        .archived_nav
        .as_ref()
        .ok_or_else(|| "official NAV is not archived for the candidate date".to_string())?;
    if archived.fund_code != candidate.fund_code
        || archived.nav_date != candidate.nav.nav_date
        || archived.unit_nav != candidate.nav.unit_nav
        || archived.source_name != candidate.nav.source_name
        || archived.source_ref != candidate.nav.source_ref
    {
        return Err("candidate official NAV does not match the persisted archive".to_string());
    }
    SipBatchPosting::calculate(
        snapshot.occurrence.effective_date,
        archived.nav_date,
        archived.unit_nav,
        snapshot.planned_amount,
        snapshot.planned_fee_rate,
    )
    .map_err(|error| error.to_string())
}

fn accumulate_candidate(counts: &mut SipPostingRunCounts, outcome: &SipCandidatePostingOutcome) {
    match outcome {
        SipCandidatePostingOutcome::Completed {
            posting,
            cache_warning,
            ..
        } => {
            match posting.outcome {
                SipApplyOutcome::Applied { .. } => counts.applied += 1,
                SipApplyOutcome::AlreadyApplied { .. } => counts.already_applied += 1,
            }
            counts.cache_warnings += usize::from(cache_warning.is_some());
        }
        SipCandidatePostingOutcome::Finalized { .. } => counts.finalized_batches += 1,
        SipCandidatePostingOutcome::NotClaimed { .. } => counts.not_claimed += 1,
        SipCandidatePostingOutcome::RetryScheduled { .. } => counts.retry_scheduled += 1,
        SipCandidatePostingOutcome::LeaseLost { .. } => counts.lease_lost += 1,
        SipCandidatePostingOutcome::CompletionPending { cache_warning, .. } => {
            counts.completion_pending += 1;
            counts.cache_warnings += usize::from(cache_warning.is_some());
        }
        SipCandidatePostingOutcome::RecoveryPending { .. } => counts.recovery_pending += 1,
        SipCandidatePostingOutcome::Rejected { .. } => counts.rejected += 1,
    }
}

fn accumulate_recovery(counts: &mut SipPostingRunCounts, outcome: &SipCompletionRecoveryOutcome) {
    match outcome {
        SipCompletionRecoveryOutcome::Completed { .. } => counts.recovered_completions += 1,
        SipCompletionRecoveryOutcome::NotClaimed => counts.not_claimed += 1,
        SipCompletionRecoveryOutcome::LeaseLost { .. } => counts.lease_lost += 1,
        SipCompletionRecoveryOutcome::CompletionPending { .. } => {
            counts.completion_pending += 1;
        }
    }
}

#[cfg(test)]
#[path = "sip_posting_tests.rs"]
mod tests;
