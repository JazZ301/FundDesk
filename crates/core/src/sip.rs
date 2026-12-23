use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use chrono_tz::Asia::Shanghai;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_CALENDAR_LOOKAHEAD_DAYS: i64 = 370;
pub const SIP_COST_PER_SHARE_DISPLAY_SCALE: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SipFrequency {
    Daily,
    Weekly { weekday: Weekday },
    Biweekly { weekday: Weekday },
    Monthly { day: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipSchedule {
    pub frequency: SipFrequency,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipCalendar {
    pub version: u64,
    #[serde(default)]
    pub closed_dates: BTreeSet<NaiveDate>,
    #[serde(default)]
    pub open_dates: BTreeSet<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipOccurrence {
    pub effective_date: NaiveDate,
    pub scheduled_dates: Vec<NaiveDate>,
    pub calendar_version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipPlanVersion {
    pub version: u64,
    pub effective_from: NaiveDate,
    pub schedule: SipSchedule,
    #[serde(with = "crate::swift::decimal")]
    pub amount: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub fee_rate: Decimal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SipPlanStatus {
    Active,
    Paused,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipStatusChange {
    pub effective_from: NaiveDate,
    pub status: SipPlanStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipPlan {
    pub versions: Vec<SipPlanVersion>,
    #[serde(default)]
    pub status_changes: Vec<SipStatusChange>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipPlanOccurrence {
    pub occurrence: SipOccurrence,
    pub plan_version: u64,
    #[serde(with = "crate::swift::decimal")]
    pub amount: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub fee_rate: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SipBatchKey {
    pub plan_id: String,
    pub effective_date: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SipBatchStatus {
    Pending,
    Applied,
    Skipped,
    Reversed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipBatchPosting {
    pub effective_date: NaiveDate,
    pub nav_date: NaiveDate,
    #[serde(with = "crate::swift::decimal")]
    pub nav: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub amount: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub fee_rate: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub shares: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub cost_basis_delta: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipBatch {
    pub key: SipBatchKey,
    pub occurrence: SipOccurrence,
    pub status: SipBatchStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posting: Option<SipBatchPosting>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipManualBaseline {
    #[serde(with = "crate::swift::decimal")]
    pub shares: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub cost_basis: Option<Decimal>,
    pub watermark: u64,
}

impl Default for SipManualBaseline {
    fn default() -> Self {
        Self {
            shares: Decimal::ZERO,
            cost_basis: Some(Decimal::ZERO),
            watermark: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipHoldingProjection {
    #[serde(with = "crate::swift::decimal")]
    pub shares: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub cost_basis: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub cost_per_share: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SipHoldingValuation {
    pub nav_date: NaiveDate,
    pub previous_nav_date: NaiveDate,
    #[serde(with = "crate::swift::decimal")]
    pub nav: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub previous_nav: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub shares: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub shares_before_previous_close: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub shares_added_since_previous_close: Decimal,
    #[serde(with = "crate::swift::decimal")]
    pub market_value: Decimal,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub cost_basis: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub cost_per_share: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub holding_profit: Option<Decimal>,
    #[serde(
        default,
        with = "crate::swift::decimal::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub holding_profit_rate: Option<Decimal>,
    #[serde(with = "crate::swift::decimal")]
    pub today_profit: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SipHoldingState {
    manual: SipManualBaseline,
    batches: BTreeMap<SipBatchKey, SipBatch>,
    committed_watermark: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SipApplyOutcome {
    Applied { sequence: u64 },
    AlreadyApplied { sequence: u64 },
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SipScheduleError {
    #[error("monthly day must be between 1 and 28")]
    InvalidMonthlyDay(u8),
    #[error("weekly schedules only support Monday through Friday")]
    InvalidWeekday,
    #[error("schedule end date cannot be earlier than start date")]
    EndBeforeStart,
    #[error("no open day found within {days} days after {from}")]
    NoOpenDay { from: NaiveDate, days: i64 },
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SipError {
    #[error(transparent)]
    Schedule(#[from] SipScheduleError),
    #[error("plan must contain at least one version")]
    EmptyPlanVersions,
    #[error("plan version number must be greater than zero")]
    InvalidVersionNumber,
    #[error("plan versions must have increasing effective dates and version numbers")]
    InvalidVersionOrder,
    #[error("amount must be greater than zero")]
    InvalidAmount,
    #[error("fee rate must be at least zero and less than one")]
    InvalidFeeRate,
    #[error(
        "future plan version cannot take effect on or before confirmed date {confirmed_through}"
    )]
    RetroactiveVersion {
        effective_from: NaiveDate,
        confirmed_through: NaiveDate,
    },
    #[error(
        "plan status change cannot take effect on or before confirmed date {confirmed_through}"
    )]
    RetroactiveStatus {
        effective_from: NaiveDate,
        confirmed_through: NaiveDate,
    },
    #[error("plan status changes must be strictly ordered")]
    InvalidStatusOrder,
    #[error("cannot change plan status from {from:?} to {to:?}")]
    InvalidStatusTransition {
        from: SipPlanStatus,
        to: SipPlanStatus,
    },
    #[error("batch plan id cannot be empty")]
    InvalidPlanId,
    #[error("batch occurrence must contain strictly ordered scheduled dates on or before its effective date")]
    InvalidBatchOccurrence,
    #[error("batch posting effective date does not match the batch occurrence")]
    EffectiveDateMismatch,
    #[error("batch NAV date cannot be earlier than its effective date")]
    NavDateBeforeEffectiveDate,
    #[error("NAV must be greater than zero")]
    InvalidNav,
    #[error("batch shares must be greater than zero")]
    InvalidShares,
    #[error("batch cost basis delta must equal the invested amount")]
    CostBasisDeltaMismatch,
    #[error("manual shares cannot be negative")]
    InvalidManualShares,
    #[error("cost basis must be non-negative and consistent with manual shares")]
    InvalidCostBasis,
    #[error("decimal arithmetic overflowed")]
    ArithmeticOverflow,
    #[error("batch {key:?} is already recorded")]
    DuplicateBatch { key: SipBatchKey },
    #[error("batch {key:?} not found")]
    BatchNotFound { key: SipBatchKey },
    #[error("batch {key:?} has inconsistent state")]
    InvalidBatchState { key: SipBatchKey },
    #[error("batch {key:?} was already applied with different values")]
    BatchConflict { key: SipBatchKey },
    #[error("batch {key:?} cannot transition from {status:?}")]
    InvalidBatchTransition {
        key: SipBatchKey,
        status: SipBatchStatus,
    },
    #[error("batch {key:?} has been absorbed by manual watermark {watermark}")]
    BatchAlreadyAbsorbed {
        key: SipBatchKey,
        sequence: u64,
        watermark: u64,
    },
    #[error("submitted watermark {submitted} is stale; current committed watermark is {current}")]
    StaleWatermark { submitted: u64, current: u64 },
    #[error("watermark {submitted} is ahead of committed watermark {current}")]
    WatermarkAhead { submitted: u64, current: u64 },
    #[error("previous NAV date must be earlier than the current NAV date")]
    InvalidValuationDates,
    #[error(
        "valuation NAV date {nav_date} is earlier than batch {key:?} NAV date {batch_nav_date}"
    )]
    ValuationBeforeBatchNav {
        key: SipBatchKey,
        nav_date: NaiveDate,
        batch_nav_date: NaiveDate,
    },
}

impl SipPlanVersion {
    pub fn new(
        version: u64,
        effective_from: NaiveDate,
        schedule: SipSchedule,
        amount: Decimal,
        fee_rate: Decimal,
    ) -> Result<Self, SipError> {
        let value = Self {
            version,
            effective_from,
            schedule,
            amount,
            fee_rate,
        };
        validate_plan_version(&value)?;
        Ok(value)
    }
}

impl SipPlan {
    pub fn new(version: SipPlanVersion) -> Result<Self, SipError> {
        validate_plan_version(&version)?;
        Ok(Self {
            versions: vec![version],
            status_changes: Vec::new(),
        })
    }

    pub fn restore(
        versions: Vec<SipPlanVersion>,
        status_changes: Vec<SipStatusChange>,
    ) -> Result<Self, SipError> {
        let plan = Self {
            versions,
            status_changes,
        };
        validate_plan(&plan)?;
        Ok(plan)
    }

    pub fn add_future_version(
        &self,
        version: SipPlanVersion,
        confirmed_through: NaiveDate,
    ) -> Result<Self, SipError> {
        validate_plan(self)?;
        validate_plan_version(&version)?;
        if version.effective_from <= confirmed_through {
            return Err(SipError::RetroactiveVersion {
                effective_from: version.effective_from,
                confirmed_through,
            });
        }
        let latest_version = self
            .versions
            .iter()
            .map(|existing| existing.version)
            .max()
            .ok_or(SipError::EmptyPlanVersions)?;
        if version.version <= latest_version {
            return Err(SipError::InvalidVersionOrder);
        }
        let mut next = self.clone();
        next.versions
            .retain(|existing| existing.effective_from < version.effective_from);
        next.versions.push(version);
        Ok(next)
    }

    pub fn change_status(
        &self,
        status: SipPlanStatus,
        effective_from: NaiveDate,
        confirmed_through: NaiveDate,
    ) -> Result<Self, SipError> {
        validate_plan(self)?;
        let current = self
            .status_changes
            .last()
            .map_or(SipPlanStatus::Active, |change| change.status);
        validate_status_transition(current, status)?;
        if effective_from <= confirmed_through {
            return Err(SipError::RetroactiveStatus {
                effective_from,
                confirmed_through,
            });
        }
        if self
            .status_changes
            .last()
            .is_some_and(|last| effective_from <= last.effective_from)
        {
            return Err(SipError::InvalidStatusOrder);
        }
        let mut next = self.clone();
        next.status_changes.push(SipStatusChange {
            effective_from,
            status,
        });
        Ok(next)
    }

    pub fn status_on(&self, scheduled_date: NaiveDate) -> SipPlanStatus {
        let mut status = SipPlanStatus::Active;
        for change in &self.status_changes {
            if change.effective_from > scheduled_date {
                break;
            }
            status = change.status;
        }
        status
    }

    pub fn expand(
        &self,
        calendar: &SipCalendar,
        through_date: NaiveDate,
    ) -> Result<Vec<SipPlanOccurrence>, SipError> {
        validate_plan(self)?;
        let mut merged: BTreeMap<NaiveDate, MergedPlanOccurrence> = BTreeMap::new();

        for (index, version) in self.versions.iter().enumerate() {
            let next_boundary = self.versions.get(index + 1).map(|next| next.effective_from);
            let mut clipped = version.schedule.clone();
            if let Some(next) = next_boundary {
                let Some(previous_day) = next.pred_opt() else {
                    continue;
                };
                clipped.end_date = Some(
                    clipped
                        .end_date
                        .map_or(previous_day, |end| end.min(previous_day)),
                );
            }
            if clipped.end_date.is_some_and(|end| end < clipped.start_date) {
                continue;
            }

            for occurrence in expand_schedule(&clipped, calendar, through_date)? {
                let scheduled_dates: Vec<_> = occurrence
                    .scheduled_dates
                    .into_iter()
                    .filter(|date| *date >= version.effective_from)
                    .filter(|date| next_boundary.is_none_or(|next| *date < next))
                    .filter(|date| self.status_on(*date) == SipPlanStatus::Active)
                    .collect();
                if scheduled_dates.is_empty() {
                    continue;
                }
                let entry = merged.entry(occurrence.effective_date).or_insert_with(|| {
                    MergedPlanOccurrence {
                        scheduled_dates: BTreeSet::new(),
                        plan_version: version.version,
                        amount: version.amount,
                        fee_rate: version.fee_rate,
                    }
                });
                entry.scheduled_dates.extend(scheduled_dates);
                entry.plan_version = version.version;
                entry.amount = version.amount;
                entry.fee_rate = version.fee_rate;
            }
        }

        Ok(merged
            .into_iter()
            .map(|(effective_date, entry)| SipPlanOccurrence {
                occurrence: SipOccurrence {
                    effective_date,
                    scheduled_dates: entry.scheduled_dates.into_iter().collect(),
                    calendar_version: calendar.version,
                },
                plan_version: entry.plan_version,
                amount: entry.amount,
                fee_rate: entry.fee_rate,
            })
            .collect())
    }
}

#[derive(Clone, Debug)]
struct MergedPlanOccurrence {
    scheduled_dates: BTreeSet<NaiveDate>,
    plan_version: u64,
    amount: Decimal,
    fee_rate: Decimal,
}

fn validate_plan(plan: &SipPlan) -> Result<(), SipError> {
    if plan.versions.is_empty() {
        return Err(SipError::EmptyPlanVersions);
    }
    let mut previous_date = None;
    let mut previous_version = 0;
    for version in &plan.versions {
        validate_plan_version(version)?;
        if previous_date.is_some_and(|date| version.effective_from <= date)
            || version.version <= previous_version
        {
            return Err(SipError::InvalidVersionOrder);
        }
        previous_date = Some(version.effective_from);
        previous_version = version.version;
    }

    let mut status = SipPlanStatus::Active;
    let mut previous_change = None;
    for change in &plan.status_changes {
        if previous_change.is_some_and(|date| change.effective_from <= date) {
            return Err(SipError::InvalidStatusOrder);
        }
        validate_status_transition(status, change.status)?;
        status = change.status;
        previous_change = Some(change.effective_from);
    }
    Ok(())
}

fn validate_plan_version(version: &SipPlanVersion) -> Result<(), SipError> {
    if version.version == 0 {
        return Err(SipError::InvalidVersionNumber);
    }
    validate_schedule(&version.schedule)?;
    if version.amount <= Decimal::ZERO {
        return Err(SipError::InvalidAmount);
    }
    validate_fee_rate(version.fee_rate)
}

fn validate_fee_rate(fee_rate: Decimal) -> Result<(), SipError> {
    if fee_rate < Decimal::ZERO || fee_rate >= Decimal::ONE {
        Err(SipError::InvalidFeeRate)
    } else {
        Ok(())
    }
}

fn validate_status_transition(from: SipPlanStatus, to: SipPlanStatus) -> Result<(), SipError> {
    match (from, to) {
        (SipPlanStatus::Active, SipPlanStatus::Paused)
        | (SipPlanStatus::Active, SipPlanStatus::Stopped)
        | (SipPlanStatus::Paused, SipPlanStatus::Active)
        | (SipPlanStatus::Paused, SipPlanStatus::Stopped) => Ok(()),
        _ => Err(SipError::InvalidStatusTransition { from, to }),
    }
}

impl SipManualBaseline {
    pub fn new(
        shares: Decimal,
        cost_basis: Option<Decimal>,
        watermark: u64,
    ) -> Result<Self, SipError> {
        let mut baseline = Self {
            shares,
            cost_basis,
            watermark,
        };
        normalize_manual_baseline(&mut baseline)?;
        Ok(baseline)
    }
}

fn normalize_manual_baseline(baseline: &mut SipManualBaseline) -> Result<(), SipError> {
    if baseline.shares < Decimal::ZERO {
        return Err(SipError::InvalidManualShares);
    }
    if let Some(cost_basis) = baseline.cost_basis {
        if cost_basis < Decimal::ZERO
            || (baseline.shares == Decimal::ZERO && cost_basis != Decimal::ZERO)
            || (baseline.shares > Decimal::ZERO && cost_basis == Decimal::ZERO)
        {
            return Err(SipError::InvalidCostBasis);
        }
    }
    if baseline.shares == Decimal::ZERO {
        baseline.cost_basis = Some(Decimal::ZERO);
    }
    Ok(())
}

impl SipBatchPosting {
    pub fn calculate(
        effective_date: NaiveDate,
        nav_date: NaiveDate,
        nav: Decimal,
        amount: Decimal,
        fee_rate: Decimal,
    ) -> Result<Self, SipError> {
        if nav_date < effective_date {
            return Err(SipError::NavDateBeforeEffectiveDate);
        }
        if nav <= Decimal::ZERO {
            return Err(SipError::InvalidNav);
        }
        if amount <= Decimal::ZERO {
            return Err(SipError::InvalidAmount);
        }
        validate_fee_rate(fee_rate)?;
        let denominator = Decimal::ONE
            .checked_add(fee_rate)
            .ok_or(SipError::ArithmeticOverflow)?;
        let net_amount = amount
            .checked_div(denominator)
            .ok_or(SipError::ArithmeticOverflow)?;
        let shares = net_amount
            .checked_div(nav)
            .ok_or(SipError::ArithmeticOverflow)?;
        if shares <= Decimal::ZERO {
            return Err(SipError::InvalidShares);
        }
        let posting = Self {
            effective_date,
            nav_date,
            nav,
            amount,
            fee_rate,
            shares,
            cost_basis_delta: amount,
        };
        posting.validate()?;
        Ok(posting)
    }

    pub fn validate(&self) -> Result<(), SipError> {
        if self.nav_date < self.effective_date {
            return Err(SipError::NavDateBeforeEffectiveDate);
        }
        if self.nav <= Decimal::ZERO {
            return Err(SipError::InvalidNav);
        }
        if self.amount <= Decimal::ZERO {
            return Err(SipError::InvalidAmount);
        }
        validate_fee_rate(self.fee_rate)?;
        if self.shares <= Decimal::ZERO {
            return Err(SipError::InvalidShares);
        }
        if self.cost_basis_delta != self.amount {
            return Err(SipError::CostBasisDeltaMismatch);
        }
        Ok(())
    }
}

impl SipHoldingProjection {
    pub fn cost_incomplete(&self) -> bool {
        self.cost_basis.is_none()
    }

    pub fn display_cost_per_share(&self) -> Option<Decimal> {
        self.cost_per_share.map(|value| {
            value.round_dp_with_strategy(
                SIP_COST_PER_SHARE_DISPLAY_SCALE,
                RoundingStrategy::MidpointAwayFromZero,
            )
        })
    }
}

impl SipHoldingState {
    pub fn new(mut manual: SipManualBaseline) -> Result<Self, SipError> {
        normalize_manual_baseline(&mut manual)?;
        let committed_watermark = manual.watermark;
        Ok(Self {
            manual,
            batches: BTreeMap::new(),
            committed_watermark,
        })
    }

    pub fn restore(
        mut manual: SipManualBaseline,
        committed_watermark: u64,
        batches: impl IntoIterator<Item = SipBatch>,
    ) -> Result<Self, SipError> {
        normalize_manual_baseline(&mut manual)?;
        if manual.watermark > committed_watermark {
            return Err(SipError::WatermarkAhead {
                submitted: manual.watermark,
                current: committed_watermark,
            });
        }
        let mut stored = BTreeMap::new();
        let mut sequences = BTreeSet::new();
        for batch in batches {
            let key = validate_batch_occurrence(&batch.key.plan_id, &batch.occurrence)?;
            if key != batch.key {
                return Err(SipError::InvalidBatchState { key: batch.key });
            }
            if stored.contains_key(&key) {
                return Err(SipError::DuplicateBatch { key });
            }
            match batch.status {
                SipBatchStatus::Pending | SipBatchStatus::Skipped => {
                    if batch.sequence.is_some() || batch.posting.is_some() {
                        return Err(SipError::InvalidBatchState { key });
                    }
                }
                SipBatchStatus::Applied | SipBatchStatus::Reversed => {
                    let Some(sequence) = batch.sequence else {
                        return Err(SipError::InvalidBatchState { key });
                    };
                    let Some(posting) = batch.posting.as_ref() else {
                        return Err(SipError::InvalidBatchState { key });
                    };
                    if sequence == 0
                        || sequence > committed_watermark
                        || !sequences.insert(sequence)
                    {
                        return Err(SipError::InvalidBatchState { key });
                    }
                    posting.validate()?;
                    if posting.effective_date != batch.occurrence.effective_date {
                        return Err(SipError::EffectiveDateMismatch);
                    }
                }
            }
            stored.insert(key, batch);
        }
        Ok(Self {
            manual,
            batches: stored,
            committed_watermark,
        })
    }

    pub fn manual_baseline(&self) -> &SipManualBaseline {
        &self.manual
    }

    pub fn current_watermark(&self) -> u64 {
        self.committed_watermark
    }

    pub fn batch(&self, key: &SipBatchKey) -> Option<&SipBatch> {
        self.batches.get(key)
    }

    pub fn batches(&self) -> impl Iterator<Item = &SipBatch> {
        self.batches.values()
    }

    pub fn register_batch(
        &mut self,
        plan_id: &str,
        occurrence: SipOccurrence,
    ) -> Result<SipBatchKey, SipError> {
        let key = validate_batch_occurrence(plan_id, &occurrence)?;
        if self.batches.contains_key(&key) {
            return Err(SipError::DuplicateBatch { key });
        }
        self.batches.insert(
            key.clone(),
            SipBatch {
                key: key.clone(),
                occurrence,
                status: SipBatchStatus::Pending,
                sequence: None,
                posting: None,
            },
        );
        Ok(key)
    }

    pub fn apply_batch(
        &mut self,
        key: &SipBatchKey,
        posting: SipBatchPosting,
    ) -> Result<SipApplyOutcome, SipError> {
        posting.validate()?;
        let batch = self
            .batches
            .get(key)
            .ok_or_else(|| SipError::BatchNotFound { key: key.clone() })?;
        if posting.effective_date != batch.occurrence.effective_date {
            return Err(SipError::EffectiveDateMismatch);
        }
        match batch.status {
            SipBatchStatus::Applied => {
                let sequence = batch
                    .sequence
                    .ok_or_else(|| SipError::InvalidBatchState { key: key.clone() })?;
                if batch.posting.as_ref() == Some(&posting) {
                    return Ok(SipApplyOutcome::AlreadyApplied { sequence });
                }
                return Err(SipError::BatchConflict { key: key.clone() });
            }
            SipBatchStatus::Pending => {}
            SipBatchStatus::Skipped | SipBatchStatus::Reversed => {
                return Err(SipError::InvalidBatchTransition {
                    key: key.clone(),
                    status: batch.status,
                });
            }
        }

        let sequence = self
            .committed_watermark
            .checked_add(1)
            .ok_or(SipError::ArithmeticOverflow)?;
        let batch = self
            .batches
            .get_mut(key)
            .ok_or_else(|| SipError::BatchNotFound { key: key.clone() })?;
        batch.status = SipBatchStatus::Applied;
        batch.sequence = Some(sequence);
        batch.posting = Some(posting);
        self.committed_watermark = sequence;
        Ok(SipApplyOutcome::Applied { sequence })
    }

    pub fn mark_not_debited(&mut self, key: &SipBatchKey) -> Result<SipBatchStatus, SipError> {
        let batch = self
            .batches
            .get(key)
            .ok_or_else(|| SipError::BatchNotFound { key: key.clone() })?;
        match batch.status {
            SipBatchStatus::Pending => {
                let batch = self
                    .batches
                    .get_mut(key)
                    .ok_or_else(|| SipError::BatchNotFound { key: key.clone() })?;
                batch.status = SipBatchStatus::Skipped;
                Ok(SipBatchStatus::Skipped)
            }
            SipBatchStatus::Skipped => Ok(SipBatchStatus::Skipped),
            SipBatchStatus::Reversed => Ok(SipBatchStatus::Reversed),
            SipBatchStatus::Applied => {
                let sequence = batch
                    .sequence
                    .ok_or_else(|| SipError::InvalidBatchState { key: key.clone() })?;
                if sequence <= self.manual.watermark {
                    return Err(SipError::BatchAlreadyAbsorbed {
                        key: key.clone(),
                        sequence,
                        watermark: self.manual.watermark,
                    });
                }
                let batch = self
                    .batches
                    .get_mut(key)
                    .ok_or_else(|| SipError::BatchNotFound { key: key.clone() })?;
                batch.status = SipBatchStatus::Reversed;
                Ok(SipBatchStatus::Reversed)
            }
        }
    }

    pub fn set_manual_holding(
        &mut self,
        shares: Decimal,
        cost_basis: Option<Decimal>,
        submitted_watermark: u64,
    ) -> Result<(), SipError> {
        let baseline = SipManualBaseline::new(shares, cost_basis, submitted_watermark)?;
        if submitted_watermark < self.committed_watermark {
            return Err(SipError::StaleWatermark {
                submitted: submitted_watermark,
                current: self.committed_watermark,
            });
        }
        if submitted_watermark > self.committed_watermark {
            return Err(SipError::WatermarkAhead {
                submitted: submitted_watermark,
                current: self.committed_watermark,
            });
        }
        self.manual = baseline;
        Ok(())
    }

    pub fn restore_manual_baseline(
        &mut self,
        mut baseline: SipManualBaseline,
    ) -> Result<(), SipError> {
        normalize_manual_baseline(&mut baseline)?;
        if baseline.watermark > self.committed_watermark {
            return Err(SipError::WatermarkAhead {
                submitted: baseline.watermark,
                current: self.committed_watermark,
            });
        }
        self.manual = baseline;
        Ok(())
    }

    pub fn projection(&self) -> Result<SipHoldingProjection, SipError> {
        let mut shares = self.manual.shares;
        let mut cost_basis = if shares == Decimal::ZERO {
            Some(Decimal::ZERO)
        } else {
            self.manual.cost_basis
        };
        for (_, _, posting) in self.applied_after_watermark()? {
            shares = shares
                .checked_add(posting.shares)
                .ok_or(SipError::ArithmeticOverflow)?;
            if let Some(basis) = cost_basis.as_mut() {
                *basis = basis
                    .checked_add(posting.cost_basis_delta)
                    .ok_or(SipError::ArithmeticOverflow)?;
            }
        }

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

    pub fn valuation(
        &self,
        nav_date: NaiveDate,
        nav: Decimal,
        previous_nav_date: NaiveDate,
        previous_nav: Decimal,
    ) -> Result<SipHoldingValuation, SipError> {
        if nav <= Decimal::ZERO || previous_nav <= Decimal::ZERO {
            return Err(SipError::InvalidNav);
        }
        if previous_nav_date >= nav_date {
            return Err(SipError::InvalidValuationDates);
        }
        let projection = self.projection()?;
        let mut shares_before_previous_close = self.manual.shares;
        for (batch, _, posting) in self.applied_after_watermark()? {
            if posting.nav_date > nav_date {
                return Err(SipError::ValuationBeforeBatchNav {
                    key: batch.key.clone(),
                    nav_date,
                    batch_nav_date: posting.nav_date,
                });
            }
            if posting.effective_date <= previous_nav_date && posting.nav_date <= previous_nav_date
            {
                shares_before_previous_close = shares_before_previous_close
                    .checked_add(posting.shares)
                    .ok_or(SipError::ArithmeticOverflow)?;
            }
        }
        let shares_added_since_previous_close = projection
            .shares
            .checked_sub(shares_before_previous_close)
            .ok_or(SipError::ArithmeticOverflow)?;
        let market_value = nav
            .checked_mul(projection.shares)
            .ok_or(SipError::ArithmeticOverflow)?;
        let (holding_profit, holding_profit_rate) = match projection.cost_per_share {
            Some(cost) if cost > Decimal::ZERO && projection.shares > Decimal::ZERO => {
                let per_share_profit = nav.checked_sub(cost).ok_or(SipError::ArithmeticOverflow)?;
                let profit = per_share_profit
                    .checked_mul(projection.shares)
                    .ok_or(SipError::ArithmeticOverflow)?;
                let rate = per_share_profit
                    .checked_div(cost)
                    .and_then(|value| value.checked_mul(Decimal::ONE_HUNDRED))
                    .ok_or(SipError::ArithmeticOverflow)?;
                (Some(profit), Some(rate))
            }
            _ => (None, None),
        };
        let nav_change = nav
            .checked_sub(previous_nav)
            .ok_or(SipError::ArithmeticOverflow)?;
        let today_profit = nav_change
            .checked_mul(shares_before_previous_close)
            .ok_or(SipError::ArithmeticOverflow)?;
        Ok(SipHoldingValuation {
            nav_date,
            previous_nav_date,
            nav,
            previous_nav,
            shares: projection.shares,
            shares_before_previous_close,
            shares_added_since_previous_close,
            market_value,
            cost_basis: projection.cost_basis,
            cost_per_share: projection.cost_per_share,
            holding_profit,
            holding_profit_rate,
            today_profit,
        })
    }

    fn applied_after_watermark(&self) -> Result<Vec<(&SipBatch, u64, &SipBatchPosting)>, SipError> {
        let mut applied: Vec<&SipBatch> = self
            .batches
            .values()
            .filter(|batch| batch.status == SipBatchStatus::Applied)
            .collect();
        applied.sort_by_key(|batch| batch.sequence.unwrap_or(u64::MAX));

        let mut result = Vec::new();
        for batch in applied {
            let sequence = batch.sequence.ok_or_else(|| SipError::InvalidBatchState {
                key: batch.key.clone(),
            })?;
            if sequence <= self.manual.watermark {
                continue;
            }
            let posting = batch
                .posting
                .as_ref()
                .ok_or_else(|| SipError::InvalidBatchState {
                    key: batch.key.clone(),
                })?;
            result.push((batch, sequence, posting));
        }
        Ok(result)
    }
}

fn validate_batch_occurrence(
    plan_id: &str,
    occurrence: &SipOccurrence,
) -> Result<SipBatchKey, SipError> {
    if plan_id.is_empty() {
        return Err(SipError::InvalidPlanId);
    }
    if occurrence.scheduled_dates.is_empty()
        || occurrence
            .scheduled_dates
            .iter()
            .any(|date| *date > occurrence.effective_date)
        || !occurrence
            .scheduled_dates
            .windows(2)
            .all(|pair| pair[0] < pair[1])
    {
        return Err(SipError::InvalidBatchOccurrence);
    }
    Ok(SipBatchKey {
        plan_id: plan_id.to_string(),
        effective_date: occurrence.effective_date,
    })
}

impl SipCalendar {
    pub fn standard(version: u64) -> Self {
        Self {
            version,
            closed_dates: BTreeSet::new(),
            open_dates: BTreeSet::new(),
        }
    }

    pub fn is_open(&self, date: NaiveDate) -> bool {
        if self.open_dates.contains(&date) {
            return true;
        }
        if self.closed_dates.contains(&date) {
            return false;
        }
        date.weekday().number_from_monday() <= 5
    }

    pub fn next_open_day(&self, date: NaiveDate) -> Result<NaiveDate, SipScheduleError> {
        for offset in 0..=MAX_CALENDAR_LOOKAHEAD_DAYS {
            let candidate = date + Duration::days(offset);
            if self.is_open(candidate) {
                return Ok(candidate);
            }
        }
        Err(SipScheduleError::NoOpenDay {
            from: date,
            days: MAX_CALENDAR_LOOKAHEAD_DAYS,
        })
    }
}

pub fn schedule_date_in_shanghai(instant: DateTime<Utc>) -> NaiveDate {
    instant.with_timezone(&Shanghai).date_naive()
}

/// 支付宝/基金公司确认节奏：普通基金 T+1 确认，QDII 通常 T+2 确认；
/// 确认日按下一批开放日顺延，份额在确认日 15:00（北京时间）后计入持仓。
pub fn sip_confirmation_date(
    effective_date: NaiveDate,
    cross_border: bool,
    calendar: &SipCalendar,
) -> Result<NaiveDate, SipScheduleError> {
    let confirm_open_days = if cross_border { 2 } else { 1 };
    let mut cursor = effective_date;
    for _ in 0..confirm_open_days {
        let next = cursor.succ_opt().ok_or(SipScheduleError::NoOpenDay {
            from: cursor,
            days: MAX_CALENDAR_LOOKAHEAD_DAYS,
        })?;
        cursor = calendar.next_open_day(next)?;
    }
    Ok(cursor)
}

pub fn sip_confirmation_available_at(
    effective_date: NaiveDate,
    cross_border: bool,
    calendar: &SipCalendar,
) -> Option<DateTime<Utc>> {
    let confirmation_date = sip_confirmation_date(effective_date, cross_border, calendar).ok()?;
    let local = confirmation_date.and_hms_opt(15, 0, 0)?;
    Shanghai
        .from_local_datetime(&local)
        .single()
        .map(|instant| instant.with_timezone(&Utc))
}

/// Expands original scheduled dates through the supplied date, then groups deferred dates by
/// effective open day.
pub fn expand_schedule(
    schedule: &SipSchedule,
    calendar: &SipCalendar,
    through_date: NaiveDate,
) -> Result<Vec<SipOccurrence>, SipScheduleError> {
    validate_schedule(schedule)?;
    if through_date < schedule.start_date {
        return Ok(Vec::new());
    }

    let upper = schedule
        .end_date
        .map_or(through_date, |end| end.min(through_date));
    let scheduled_dates = scheduled_dates(schedule, upper)?;
    let mut grouped: BTreeMap<NaiveDate, Vec<NaiveDate>> = BTreeMap::new();

    for scheduled_date in scheduled_dates {
        let effective_date = calendar.next_open_day(scheduled_date)?;
        grouped
            .entry(effective_date)
            .or_default()
            .push(scheduled_date);
    }

    Ok(grouped
        .into_iter()
        .map(|(effective_date, scheduled_dates)| SipOccurrence {
            effective_date,
            scheduled_dates,
            calendar_version: calendar.version,
        })
        .collect())
}

fn validate_schedule(schedule: &SipSchedule) -> Result<(), SipScheduleError> {
    if schedule
        .end_date
        .is_some_and(|end| end < schedule.start_date)
    {
        return Err(SipScheduleError::EndBeforeStart);
    }
    match schedule.frequency {
        SipFrequency::Daily => Ok(()),
        SipFrequency::Weekly { weekday } | SipFrequency::Biweekly { weekday } => {
            validate_weekday(weekday)
        }
        SipFrequency::Monthly { day } => {
            if (1..=28).contains(&day) {
                Ok(())
            } else {
                Err(SipScheduleError::InvalidMonthlyDay(day))
            }
        }
    }
}

fn validate_weekday(weekday: Weekday) -> Result<(), SipScheduleError> {
    if weekday.number_from_monday() <= 5 {
        Ok(())
    } else {
        Err(SipScheduleError::InvalidWeekday)
    }
}

fn scheduled_dates(
    schedule: &SipSchedule,
    upper: NaiveDate,
) -> Result<Vec<NaiveDate>, SipScheduleError> {
    match schedule.frequency {
        SipFrequency::Daily => Ok(date_range(schedule.start_date, upper, 1)),
        SipFrequency::Weekly { weekday } => {
            Ok(weekday_dates(schedule.start_date, upper, weekday, 7))
        }
        SipFrequency::Biweekly { weekday } => {
            Ok(weekday_dates(schedule.start_date, upper, weekday, 14))
        }
        SipFrequency::Monthly { day } => Ok(monthly_dates(schedule.start_date, upper, day)),
    }
}

fn date_range(start: NaiveDate, end: NaiveDate, step_days: i64) -> Vec<NaiveDate> {
    let mut dates = Vec::new();
    let mut date = start;
    while date <= end {
        dates.push(date);
        date += Duration::days(step_days);
    }
    dates
}

fn weekday_dates(
    start: NaiveDate,
    end: NaiveDate,
    weekday: Weekday,
    step_days: i64,
) -> Vec<NaiveDate> {
    let start_number = start.weekday().number_from_monday() as i64;
    let target_number = weekday.number_from_monday() as i64;
    let first = start + Duration::days((target_number - start_number).rem_euclid(7));
    date_range(first, end, step_days)
}

fn monthly_dates(start: NaiveDate, end: NaiveDate, day: u8) -> Vec<NaiveDate> {
    let mut dates = Vec::new();
    let mut year = start.year();
    let mut month = start.month();
    loop {
        let Some(date) = NaiveDate::from_ymd_opt(year, month, u32::from(day)) else {
            break;
        };
        if date > end {
            break;
        }
        if date >= start {
            dates.push(date);
        }
        if month == 12 {
            year += 1;
            month = 1;
        } else {
            month += 1;
        }
    }
    dates
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc, Weekday};
    use rust_decimal::RoundingStrategy;
    use std::str::FromStr;

    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn schedule(
        frequency: SipFrequency,
        start_date: NaiveDate,
        end_date: Option<NaiveDate>,
    ) -> SipSchedule {
        SipSchedule {
            frequency,
            start_date,
            end_date,
        }
    }

    fn dec(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    fn day_occurrence(day: NaiveDate) -> SipOccurrence {
        SipOccurrence {
            effective_date: day,
            scheduled_dates: vec![day],
            calendar_version: 1,
        }
    }

    fn register_day(state: &mut SipHoldingState, plan_id: &str, day: NaiveDate) -> SipBatchKey {
        state.register_batch(plan_id, day_occurrence(day)).unwrap()
    }

    fn posting(
        effective_date: NaiveDate,
        nav_date: NaiveDate,
        amount: &str,
        fee_rate: &str,
        nav: &str,
    ) -> SipBatchPosting {
        SipBatchPosting::calculate(
            effective_date,
            nav_date,
            dec(nav),
            dec(amount),
            dec(fee_rate),
        )
        .unwrap()
    }

    struct TestRng(u64);

    impl TestRng {
        fn new(seed: u64) -> Self {
            Self(seed)
        }

        fn next_u64(&mut self) -> u64 {
            let mut value = self.0;
            value ^= value >> 12;
            value ^= value << 25;
            value ^= value >> 27;
            self.0 = value;
            value.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn range(&mut self, minimum: u64, maximum: u64) -> u64 {
            minimum + self.next_u64() % (maximum - minimum + 1)
        }
    }

    #[test]
    fn daily_schedule_covers_each_open_day() {
        let occurrences = expand_schedule(
            &schedule(SipFrequency::Daily, date(2026, 12, 14), None),
            &SipCalendar::standard(1),
            date(2026, 12, 18),
        )
        .unwrap();
        let days: Vec<_> = occurrences.iter().map(|item| item.effective_date).collect();
        assert_eq!(
            days,
            vec![
                date(2026, 12, 14),
                date(2026, 12, 15),
                date(2026, 12, 16),
                date(2026, 12, 17),
                date(2026, 12, 18)
            ]
        );
    }

    #[test]
    fn daily_schedule_merges_weekend_after_deferral() {
        let occurrences = expand_schedule(
            &schedule(SipFrequency::Daily, date(2026, 12, 18), None),
            &SipCalendar::standard(1),
            date(2026, 12, 21),
        )
        .unwrap();
        assert_eq!(occurrences.len(), 2);
        assert_eq!(
            occurrences[1],
            SipOccurrence {
                effective_date: date(2026, 12, 21),
                scheduled_dates: vec![date(2026, 12, 19), date(2026, 12, 20), date(2026, 12, 21)],
                calendar_version: 1
            }
        );
    }

    #[test]
    fn daily_schedule_merges_across_consecutive_closed_dates() {
        let mut calendar = SipCalendar::standard(2);
        calendar.closed_dates.extend([
            date(2026, 10, 1),
            date(2026, 10, 2),
            date(2026, 10, 5),
            date(2026, 10, 6),
            date(2026, 10, 7),
        ]);
        let occurrences = expand_schedule(
            &schedule(SipFrequency::Daily, date(2026, 9, 30), None),
            &calendar,
            date(2026, 10, 8),
        )
        .unwrap();
        assert_eq!(occurrences.len(), 2);
        assert_eq!(occurrences[1].effective_date, date(2026, 10, 8));
        assert_eq!(
            occurrences[1].scheduled_dates,
            vec![
                date(2026, 10, 1),
                date(2026, 10, 2),
                date(2026, 10, 3),
                date(2026, 10, 4),
                date(2026, 10, 5),
                date(2026, 10, 6),
                date(2026, 10, 7),
                date(2026, 10, 8)
            ]
        );
    }

    #[test]
    fn weekly_schedule_moves_a_closed_weekday_forward() {
        let mut calendar = SipCalendar::standard(3);
        calendar.closed_dates.insert(date(2026, 12, 18));
        let occurrences = expand_schedule(
            &schedule(
                SipFrequency::Weekly {
                    weekday: Weekday::Fri,
                },
                date(2026, 12, 1),
                None,
            ),
            &calendar,
            date(2026, 12, 31),
        )
        .unwrap();
        assert_eq!(
            occurrences
                .iter()
                .map(|item| item.effective_date)
                .collect::<Vec<_>>(),
            vec![
                date(2026, 12, 4),
                date(2026, 12, 11),
                date(2026, 12, 21),
                date(2026, 12, 25)
            ]
        );
    }

    #[test]
    fn biweekly_schedule_keeps_fourteen_day_cadence() {
        let occurrences = expand_schedule(
            &schedule(
                SipFrequency::Biweekly {
                    weekday: Weekday::Fri,
                },
                date(2026, 12, 3),
                None,
            ),
            &SipCalendar::standard(1),
            date(2027, 1, 31),
        )
        .unwrap();
        assert_eq!(occurrences.len(), 5);
        assert_eq!(occurrences[0].scheduled_dates, vec![date(2026, 12, 4)]);
        assert_eq!(occurrences[1].scheduled_dates, vec![date(2026, 12, 18)]);
        assert_eq!(occurrences[2].scheduled_dates, vec![date(2027, 1, 1)]);
        assert_eq!(occurrences[3].scheduled_dates, vec![date(2027, 1, 15)]);
        assert_eq!(occurrences[4].scheduled_dates, vec![date(2027, 1, 29)]);
    }

    #[test]
    fn monthly_schedule_only_accepts_days_one_through_twenty_eight() {
        let calendar = SipCalendar::standard(1);
        let invalid = expand_schedule(
            &schedule(SipFrequency::Monthly { day: 29 }, date(2026, 1, 1), None),
            &calendar,
            date(2026, 12, 31),
        );
        assert_eq!(invalid, Err(SipScheduleError::InvalidMonthlyDay(29)));

        let occurrences = expand_schedule(
            &schedule(SipFrequency::Monthly { day: 28 }, date(2026, 1, 1), None),
            &calendar,
            date(2026, 3, 31),
        )
        .unwrap();
        assert_eq!(
            occurrences
                .iter()
                .map(|item| item.effective_date)
                .collect::<Vec<_>>(),
            vec![date(2026, 1, 28), date(2026, 3, 2), date(2026, 3, 30)]
        );
        assert_eq!(occurrences[1].scheduled_dates, vec![date(2026, 2, 28)]);

        let first_days = expand_schedule(
            &schedule(SipFrequency::Monthly { day: 1 }, date(2026, 1, 15), None),
            &calendar,
            date(2026, 4, 1),
        )
        .unwrap();
        assert_eq!(
            first_days
                .iter()
                .map(|item| item.effective_date)
                .collect::<Vec<_>>(),
            vec![date(2026, 2, 2), date(2026, 3, 2), date(2026, 4, 1)]
        );
    }

    #[test]
    fn monthly_holiday_can_shift_into_the_next_month() {
        let mut calendar = SipCalendar::standard(1);
        calendar.closed_dates.extend([
            date(2026, 12, 28),
            date(2026, 12, 29),
            date(2026, 12, 30),
            date(2026, 12, 31),
            date(2027, 1, 1),
        ]);
        let shifted = expand_schedule(
            &schedule(
                SipFrequency::Monthly { day: 28 },
                date(2026, 12, 1),
                Some(date(2026, 12, 31)),
            ),
            &calendar,
            date(2027, 1, 31),
        )
        .unwrap();
        assert_eq!(
            shifted,
            vec![SipOccurrence {
                effective_date: date(2027, 1, 4),
                scheduled_dates: vec![date(2026, 12, 28)],
                calendar_version: 1
            }]
        );
    }

    #[test]
    fn shanghai_day_is_used_at_utc_boundary() {
        let instant = Utc.with_ymd_and_hms(2026, 12, 18, 16, 30, 0).unwrap();
        assert_eq!(schedule_date_in_shanghai(instant), date(2026, 12, 19));
    }

    #[test]
    fn separate_calls_keep_plan_occurrences_separate() {
        let calendar = SipCalendar::standard(1);
        let daily = expand_schedule(
            &schedule(
                SipFrequency::Daily,
                date(2026, 12, 18),
                Some(date(2026, 12, 21)),
            ),
            &calendar,
            date(2026, 12, 21),
        )
        .unwrap();
        let weekly = expand_schedule(
            &schedule(
                SipFrequency::Weekly {
                    weekday: Weekday::Mon,
                },
                date(2026, 12, 18),
                Some(date(2026, 12, 21)),
            ),
            &calendar,
            date(2026, 12, 21),
        )
        .unwrap();
        assert_eq!(daily.len(), 2);
        assert_eq!(weekly.len(), 1);
        assert_eq!(daily[1].effective_date, weekly[0].effective_date);
    }

    #[test]
    fn occurrence_records_calendar_version() {
        let schedule = schedule(SipFrequency::Monthly { day: 18 }, date(2026, 12, 1), None);
        let original =
            expand_schedule(&schedule, &SipCalendar::standard(42), date(2026, 12, 31)).unwrap();
        assert_eq!(original[0].effective_date, date(2026, 12, 18));
        assert_eq!(original[0].calendar_version, 42);

        let mut revised = SipCalendar::standard(43);
        revised.closed_dates.insert(date(2026, 12, 18));
        let changed = expand_schedule(&schedule, &revised, date(2026, 12, 31)).unwrap();
        assert_eq!(changed[0].effective_date, date(2026, 12, 21));
        assert_eq!(changed[0].calendar_version, 43);
        assert_eq!(original[0].effective_date, date(2026, 12, 18));
    }

    #[test]
    fn end_date_limits_original_scheduled_dates_not_deferred_dates() {
        let mut calendar = SipCalendar::standard(1);
        calendar.closed_dates.insert(date(2026, 12, 28));
        let occurrences = expand_schedule(
            &schedule(
                SipFrequency::Monthly { day: 28 },
                date(2026, 12, 1),
                Some(date(2026, 12, 28)),
            ),
            &calendar,
            date(2027, 1, 31),
        )
        .unwrap();
        assert_eq!(occurrences.len(), 1);
        assert_eq!(occurrences[0].effective_date, date(2026, 12, 29));
    }

    #[test]
    fn invalid_weekday_and_date_window_are_rejected() {
        let calendar = SipCalendar::standard(1);
        let weekend = expand_schedule(
            &schedule(
                SipFrequency::Weekly {
                    weekday: Weekday::Sat,
                },
                date(2026, 12, 1),
                None,
            ),
            &calendar,
            date(2026, 12, 31),
        );
        assert_eq!(weekend, Err(SipScheduleError::InvalidWeekday));

        let reversed = expand_schedule(
            &schedule(
                SipFrequency::Daily,
                date(2026, 12, 2),
                Some(date(2026, 12, 1)),
            ),
            &calendar,
            date(2026, 12, 31),
        );
        assert_eq!(reversed, Err(SipScheduleError::EndBeforeStart));
    }

    #[test]
    fn future_version_applies_only_from_its_boundary() {
        let calendar = SipCalendar::standard(1);
        let start = date(2026, 12, 14);
        let initial = SipPlanVersion::new(
            1,
            start,
            schedule(SipFrequency::Daily, start, None),
            dec("100"),
            Decimal::ZERO,
        )
        .unwrap();
        let plan = SipPlan::new(initial).unwrap();
        let original = plan.expand(&calendar, date(2026, 12, 18)).unwrap();
        assert_eq!(original.len(), 5);
        assert!(original.iter().all(|item| item.plan_version == 1));

        let revised = SipPlanVersion::new(
            2,
            date(2026, 12, 21),
            schedule(
                SipFrequency::Weekly {
                    weekday: Weekday::Mon,
                },
                date(2026, 12, 21),
                None,
            ),
            dec("250"),
            dec("0.006"),
        )
        .unwrap();
        let edited = plan
            .add_future_version(revised.clone(), date(2026, 12, 18))
            .unwrap();
        let expanded = edited.expand(&calendar, date(2027, 1, 4)).unwrap();

        assert_eq!(&expanded[..original.len()], &original[..]);
        assert_eq!(expanded.len(), 8);
        let new_days: Vec<_> = expanded[5..]
            .iter()
            .map(|item| {
                (
                    item.occurrence.effective_date,
                    item.plan_version,
                    item.amount,
                )
            })
            .collect();
        assert_eq!(
            new_days,
            vec![
                (date(2026, 12, 21), 2, dec("250")),
                (date(2026, 12, 28), 2, dec("250")),
                (date(2027, 1, 4), 2, dec("250")),
            ]
        );
        assert_eq!(
            plan.add_future_version(revised, date(2026, 12, 21)),
            Err(SipError::RetroactiveVersion {
                effective_from: date(2026, 12, 21),
                confirmed_through: date(2026, 12, 21),
            })
        );
    }

    #[test]
    fn future_version_replaces_only_unconfirmed_future_versions() {
        let calendar = SipCalendar::standard(1);
        let start = date(2026, 12, 21);
        let initial = SipPlanVersion::new(
            1,
            start,
            schedule(SipFrequency::Daily, start, None),
            dec("100"),
            Decimal::ZERO,
        )
        .unwrap();
        let plan = SipPlan::new(initial).unwrap();
        let replacement = SipPlanVersion::new(
            2,
            start,
            schedule(SipFrequency::Daily, start, None),
            dec("200"),
            Decimal::ZERO,
        )
        .unwrap();
        let replaced = plan
            .add_future_version(replacement, date(2026, 12, 18))
            .unwrap();
        assert_eq!(replaced.versions.len(), 1);
        assert_eq!(replaced.versions[0].version, 2);
        let occurrences = replaced.expand(&calendar, date(2026, 12, 22)).unwrap();
        assert!(occurrences
            .iter()
            .all(|item| item.plan_version == 2 && item.amount == dec("200")));

        let later = SipPlanVersion::new(
            3,
            date(2027, 1, 1),
            schedule(SipFrequency::Daily, start, None),
            dec("300"),
            Decimal::ZERO,
        )
        .unwrap();
        let with_later = replaced
            .add_future_version(later, date(2026, 12, 18))
            .unwrap();
        assert_eq!(with_later.versions.len(), 2);

        let earlier = SipPlanVersion::new(
            4,
            date(2026, 12, 25),
            schedule(SipFrequency::Daily, start, None),
            dec("250"),
            Decimal::ZERO,
        )
        .unwrap();
        let inserted = with_later
            .add_future_version(earlier, date(2026, 12, 18))
            .unwrap();
        assert_eq!(
            inserted
                .versions
                .iter()
                .map(|version| version.version)
                .collect::<Vec<_>>(),
            vec![2, 4]
        );
        let expanded = inserted.expand(&calendar, date(2026, 12, 28)).unwrap();
        assert_eq!(
            expanded
                .iter()
                .map(|item| (
                    item.occurrence.effective_date,
                    item.plan_version,
                    item.amount
                ))
                .collect::<Vec<_>>(),
            vec![
                (date(2026, 12, 21), 2, dec("200")),
                (date(2026, 12, 22), 2, dec("200")),
                (date(2026, 12, 23), 2, dec("200")),
                (date(2026, 12, 24), 2, dec("200")),
                (date(2026, 12, 25), 4, dec("250")),
                (date(2026, 12, 28), 4, dec("250")),
            ]
        );
    }

    #[test]
    fn deferred_occurrences_merge_across_version_boundary_with_latest_terms() {
        let mut calendar = SipCalendar::standard(1);
        calendar.closed_dates.insert(date(2026, 12, 18));
        let start = date(2026, 12, 18);
        let version_one = SipPlanVersion::new(
            1,
            start,
            schedule(SipFrequency::Daily, start, None),
            dec("100"),
            Decimal::ZERO,
        )
        .unwrap();
        let version_two = SipPlanVersion::new(
            2,
            date(2026, 12, 19),
            schedule(SipFrequency::Daily, start, None),
            dec("200"),
            Decimal::ZERO,
        )
        .unwrap();
        let plan = SipPlan::new(version_one)
            .unwrap()
            .add_future_version(version_two, date(2026, 12, 18))
            .unwrap();

        let occurrences = plan.expand(&calendar, date(2026, 12, 21)).unwrap();
        assert_eq!(occurrences.len(), 1);
        assert_eq!(
            occurrences[0].occurrence.scheduled_dates,
            vec![
                date(2026, 12, 18),
                date(2026, 12, 19),
                date(2026, 12, 20),
                date(2026, 12, 21),
            ]
        );
        assert_eq!(occurrences[0].occurrence.effective_date, date(2026, 12, 21));
        assert_eq!(occurrences[0].plan_version, 2);
        assert_eq!(occurrences[0].amount, dec("200"));
    }

    #[test]
    fn pause_resume_and_stop_control_future_occurrences() {
        let calendar = SipCalendar::standard(1);
        let start = date(2026, 12, 14);
        let initial = SipPlanVersion::new(
            1,
            start,
            schedule(SipFrequency::Daily, start, None),
            dec("100"),
            Decimal::ZERO,
        )
        .unwrap();
        let plan = SipPlan::new(initial).unwrap();
        let paused = plan
            .change_status(
                SipPlanStatus::Paused,
                date(2026, 12, 16),
                date(2026, 12, 15),
            )
            .unwrap();
        let paused_occurrences = paused.expand(&calendar, date(2026, 12, 18)).unwrap();
        assert_eq!(
            paused_occurrences
                .iter()
                .map(|item| item.occurrence.effective_date)
                .collect::<Vec<_>>(),
            vec![date(2026, 12, 14), date(2026, 12, 15)]
        );

        let resumed = paused
            .change_status(
                SipPlanStatus::Active,
                date(2026, 12, 19),
                date(2026, 12, 18),
            )
            .unwrap();
        let resumed_occurrences = resumed.expand(&calendar, date(2026, 12, 22)).unwrap();
        let scheduled: Vec<_> = resumed_occurrences
            .iter()
            .flat_map(|item| item.occurrence.scheduled_dates.iter().copied())
            .collect();
        assert_eq!(
            scheduled,
            vec![
                date(2026, 12, 14),
                date(2026, 12, 15),
                date(2026, 12, 19),
                date(2026, 12, 20),
                date(2026, 12, 21),
                date(2026, 12, 22),
            ]
        );

        let stopped = resumed
            .change_status(
                SipPlanStatus::Stopped,
                date(2026, 12, 22),
                date(2026, 12, 21),
            )
            .unwrap();
        let stopped_occurrences = stopped.expand(&calendar, date(2026, 12, 25)).unwrap();
        assert!(stopped_occurrences.iter().all(|item| {
            item.occurrence
                .scheduled_dates
                .iter()
                .all(|day| *day < date(2026, 12, 22))
        }));
        assert_eq!(
            stopped.change_status(
                SipPlanStatus::Active,
                date(2026, 12, 23),
                date(2026, 12, 22),
            ),
            Err(SipError::InvalidStatusTransition {
                from: SipPlanStatus::Stopped,
                to: SipPlanStatus::Active,
            })
        );
        assert_eq!(
            plan.change_status(
                SipPlanStatus::Paused,
                date(2026, 12, 15),
                date(2026, 12, 15)
            ),
            Err(SipError::RetroactiveStatus {
                effective_from: date(2026, 12, 15),
                confirmed_through: date(2026, 12, 15),
            })
        );

        let mut ledger = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = ledger
            .register_batch("plan-a", paused_occurrences[0].occurrence.clone())
            .unwrap();
        ledger
            .apply_batch(
                &key,
                posting(date(2026, 12, 14), date(2026, 12, 14), "100", "0", "2"),
            )
            .unwrap();
        let before_stop = ledger.projection().unwrap();
        let _stopped = stopped;
        assert_eq!(ledger.batch(&key).unwrap().status, SipBatchStatus::Applied);
        assert_eq!(ledger.projection().unwrap(), before_stop);
    }

    #[test]
    fn first_auto_posting_establishes_position_from_empty() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let day = date(2026, 12, 18);
        let key = register_day(&mut state, "plan-a", day);
        assert_eq!(
            state
                .apply_batch(&key, posting(day, day, "100", "0", "2"))
                .unwrap(),
            SipApplyOutcome::Applied { sequence: 1 }
        );
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("50"));
        assert_eq!(projection.cost_basis, Some(dec("100")));
        assert_eq!(projection.cost_per_share, Some(dec("2")));
        assert!(!projection.cost_incomplete());
    }

    #[test]
    fn subsequent_posting_updates_weighted_cost_from_cost_basis() {
        let baseline = SipManualBaseline::new(dec("100"), Some(dec("150")), 0).unwrap();
        let mut state = SipHoldingState::new(baseline).unwrap();
        let day = date(2026, 12, 18);
        let key = register_day(&mut state, "plan-a", day);
        state
            .apply_batch(&key, posting(day, day, "100", "0", "2"))
            .unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("150"));
        assert_eq!(projection.cost_basis, Some(dec("250")));
        assert_eq!(projection.cost_per_share, Some(dec("250") / dec("150")));
    }

    #[test]
    fn fee_is_deducted_inside_contribution_but_cost_basis_adds_full_amount() {
        let day = date(2026, 12, 18);
        let posting = posting(day, day, "101", "0.01", "2");
        assert_eq!(posting.shares, dec("50"));
        assert_eq!(posting.cost_basis_delta, dec("101"));

        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = register_day(&mut state, "plan-a", day);
        state.apply_batch(&key, posting).unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("50"));
        assert_eq!(projection.cost_basis, Some(dec("101")));
        assert_eq!(projection.cost_per_share, Some(dec("101") / dec("50")));
    }

    #[test]
    fn sixty_postings_do_not_drift_from_display_rounding() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let start = date(2026, 1, 1);
        let mut expected_shares = Decimal::ZERO;
        for index in 0..60u64 {
            let day = start + Duration::days(index as i64);
            let key = register_day(&mut state, "plan-a", day);
            let posting = posting(day, day, "100", "0.015", "1.2345");
            expected_shares = expected_shares.checked_add(posting.shares).unwrap();
            state.apply_batch(&key, posting).unwrap();
            let projection = state.projection().unwrap();
            assert_eq!(
                projection.cost_basis,
                Some(dec("100") * Decimal::from(index + 1))
            );
        }

        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, expected_shares);
        assert_eq!(projection.cost_basis, Some(dec("6000")));
        let display = projection.display_cost_per_share().unwrap();
        assert_eq!(
            display,
            projection
                .cost_per_share
                .unwrap()
                .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero)
        );
        assert_ne!(display * projection.shares, projection.cost_basis.unwrap());

        let extra_day = start + Duration::days(60);
        let extra_key = register_day(&mut state, "plan-a", extra_day);
        state
            .apply_batch(
                &extra_key,
                posting(extra_day, extra_day, "100", "0.015", "1.2345"),
            )
            .unwrap();
        assert_eq!(state.projection().unwrap().cost_basis, Some(dec("6100")));
    }

    #[test]
    fn high_precision_shares_are_not_rounded_before_projection() {
        let day = date(2026, 12, 18);
        let high_precision_shares = dec("12.12345678901234567890123456");
        let batch_posting = SipBatchPosting {
            effective_date: day,
            nav_date: day,
            nav: dec("1.9876"),
            amount: dec("100"),
            fee_rate: dec("0.006"),
            shares: high_precision_shares,
            cost_basis_delta: dec("100"),
        };
        batch_posting.validate().unwrap();

        let baseline = SipManualBaseline::new(dec("3"), Some(dec("4.56789")), 0).unwrap();
        let mut state = SipHoldingState::new(baseline).unwrap();
        let key = register_day(&mut state, "plan-a", day);
        state.apply_batch(&key, batch_posting).unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("3") + high_precision_shares);
        assert_eq!(projection.cost_basis, Some(dec("104.56789")));
        assert_eq!(
            projection.cost_per_share,
            Some(dec("104.56789") / (dec("3") + high_precision_shares))
        );
        assert_ne!(
            projection.display_cost_per_share().unwrap(),
            projection.cost_per_share.unwrap()
        );
        assert_eq!(projection.cost_basis, Some(dec("104.56789")));
    }

    #[test]
    fn missing_original_cost_stays_incomplete_after_postings() {
        let baseline = SipManualBaseline::new(dec("100"), None, 0).unwrap();
        let mut state = SipHoldingState::new(baseline).unwrap();
        for day in [date(2026, 12, 18), date(2026, 12, 19)] {
            let key = register_day(&mut state, "plan-a", day);
            state
                .apply_batch(&key, posting(day, day, "100", "0", "2"))
                .unwrap();
        }
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("200"));
        assert_eq!(projection.cost_basis, None);
        assert_eq!(projection.cost_per_share, None);
        assert_eq!(projection.display_cost_per_share(), None);
        assert!(projection.cost_incomplete());
    }

    #[test]
    fn zero_share_watchlist_holding_becomes_complete_on_first_posting() {
        let baseline = SipManualBaseline::new(dec("0"), None, 0).unwrap();
        assert_eq!(baseline.cost_basis, Some(dec("0")));
        let mut state = SipHoldingState::new(baseline).unwrap();
        let day = date(2026, 12, 18);
        let key = register_day(&mut state, "plan-a", day);
        state
            .apply_batch(&key, posting(day, day, "100", "0", "2"))
            .unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("50"));
        assert_eq!(projection.cost_basis, Some(dec("100")));
        assert!(!projection.cost_incomplete());
    }

    #[test]
    fn multiple_plans_same_day_are_distinct_and_exchangeable() {
        let day = date(2026, 12, 18);
        let baseline = SipManualBaseline::new(dec("100"), Some(dec("120")), 0).unwrap();
        let posting_a = posting(day, day, "100", "0", "2");
        let posting_b = posting(day, day, "300", "0", "1.5");

        let mut first = SipHoldingState::new(baseline.clone()).unwrap();
        let key_a = register_day(&mut first, "plan-a", day);
        let key_b = register_day(&mut first, "plan-b", day);
        first.apply_batch(&key_a, posting_a.clone()).unwrap();
        first.apply_batch(&key_b, posting_b.clone()).unwrap();

        let mut second = SipHoldingState::new(baseline).unwrap();
        let key_a = register_day(&mut second, "plan-a", day);
        let key_b = register_day(&mut second, "plan-b", day);
        second.apply_batch(&key_b, posting_b).unwrap();
        second.apply_batch(&key_a, posting_a).unwrap();

        assert_eq!(first.projection().unwrap(), second.projection().unwrap());
        let projection = first.projection().unwrap();
        assert_eq!(projection.shares, dec("350"));
        assert_eq!(projection.cost_basis, Some(dec("520")));
        assert_eq!(first.batch(&key_a).unwrap().sequence, Some(1));
        assert_eq!(first.batch(&key_b).unwrap().sequence, Some(2));
        assert_eq!(second.batch(&key_b).unwrap().sequence, Some(1));
        assert_eq!(second.batch(&key_a).unwrap().sequence, Some(2));
    }

    #[test]
    fn pending_batch_waits_for_nav_and_delayed_nav_date_is_saved() {
        let effective_date = date(2026, 12, 18);
        let nav_date = date(2026, 12, 19);
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = register_day(&mut state, "plan-a", effective_date);
        assert_eq!(state.projection().unwrap().shares, Decimal::ZERO);
        assert_eq!(state.projection().unwrap().cost_basis, Some(Decimal::ZERO));

        let batch_posting = posting(effective_date, nav_date, "100", "0", "2");
        assert_eq!(
            state.apply_batch(&key, batch_posting.clone()).unwrap(),
            SipApplyOutcome::Applied { sequence: 1 }
        );
        let after_apply = state.projection().unwrap();
        assert_eq!(after_apply.shares, dec("50"));
        assert_eq!(
            state
                .batch(&key)
                .unwrap()
                .posting
                .as_ref()
                .unwrap()
                .nav_date,
            nav_date
        );
        assert_eq!(
            state.apply_batch(&key, batch_posting).unwrap(),
            SipApplyOutcome::AlreadyApplied { sequence: 1 }
        );
        assert_eq!(state.projection().unwrap(), after_apply);
        assert_eq!(state.current_watermark(), 1);
    }

    #[test]
    fn invalid_nav_or_amount_never_applies_or_creates_zero_shares() {
        let day = date(2026, 12, 18);
        assert_eq!(
            SipBatchPosting::calculate(day, day, Decimal::ZERO, dec("100"), Decimal::ZERO),
            Err(SipError::InvalidNav)
        );
        assert_eq!(
            SipBatchPosting::calculate(day, day, dec("-1"), dec("100"), Decimal::ZERO),
            Err(SipError::InvalidNav)
        );
        assert_eq!(
            SipBatchPosting::calculate(day, day, dec("2"), Decimal::ZERO, Decimal::ZERO),
            Err(SipError::InvalidAmount)
        );
        assert_eq!(
            SipBatchPosting::calculate(
                day,
                date(2026, 12, 17),
                dec("2"),
                dec("100"),
                Decimal::ZERO
            ),
            Err(SipError::NavDateBeforeEffectiveDate)
        );
        assert_eq!(
            SipBatchPosting::calculate(day, day, dec("2"), dec("100"), Decimal::ONE),
            Err(SipError::InvalidFeeRate)
        );
        assert_eq!(
            SipBatchPosting::calculate(
                day,
                day,
                dec("0.0000000000000000000000000001"),
                Decimal::MAX,
                Decimal::ZERO
            ),
            Err(SipError::ArithmeticOverflow)
        );

        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = register_day(&mut state, "plan-a", day);
        let before = state.projection().unwrap();
        let zero_shares = SipBatchPosting {
            effective_date: day,
            nav_date: day,
            nav: dec("2"),
            amount: dec("100"),
            fee_rate: Decimal::ZERO,
            shares: Decimal::ZERO,
            cost_basis_delta: dec("100"),
        };
        assert_eq!(
            state.apply_batch(&key, zero_shares),
            Err(SipError::InvalidShares)
        );
        let mut mismatched_delta = posting(day, day, "100", "0", "2");
        mismatched_delta.cost_basis_delta = dec("99");
        assert_eq!(
            state.apply_batch(&key, mismatched_delta),
            Err(SipError::CostBasisDeltaMismatch)
        );
        assert_eq!(state.projection().unwrap(), before);
        assert_eq!(state.batch(&key).unwrap().status, SipBatchStatus::Pending);
        assert_eq!(state.current_watermark(), 0);
    }

    #[test]
    fn manual_snapshot_absorbs_batches_through_current_watermark() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        for (day, amount) in [(date(2026, 12, 18), "100"), (date(2026, 12, 19), "200")] {
            let key = register_day(&mut state, "plan-a", day);
            state
                .apply_batch(&key, posting(day, day, amount, "0", "2"))
                .unwrap();
        }
        assert_eq!(state.current_watermark(), 2);
        state
            .set_manual_holding(dec("350"), Some(dec("500")), 2)
            .unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("350"));
        assert_eq!(projection.cost_basis, Some(dec("500")));
        assert_eq!(projection.cost_per_share, Some(dec("500") / dec("350")));
    }

    #[test]
    fn new_posting_after_manual_snapshot_adds_only_once() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        for (day, amount) in [(date(2026, 12, 18), "100"), (date(2026, 12, 19), "200")] {
            let key = register_day(&mut state, "plan-a", day);
            state
                .apply_batch(&key, posting(day, day, amount, "0", "2"))
                .unwrap();
        }
        state
            .set_manual_holding(dec("350"), Some(dec("500")), 2)
            .unwrap();

        let day = date(2026, 12, 20);
        let key = register_day(&mut state, "plan-a", day);
        state
            .apply_batch(&key, posting(day, day, "100", "0", "2"))
            .unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("400"));
        assert_eq!(projection.cost_basis, Some(dec("600")));
        assert_eq!(state.current_watermark(), 3);
    }

    #[test]
    fn stale_manual_snapshot_watermark_is_rejected_without_changes() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        for (day, amount) in [(date(2026, 12, 18), "100"), (date(2026, 12, 19), "200")] {
            let key = register_day(&mut state, "plan-a", day);
            state
                .apply_batch(&key, posting(day, day, amount, "0", "2"))
                .unwrap();
        }
        let before = state.projection().unwrap();
        assert_eq!(
            state.set_manual_holding(dec("999"), Some(dec("999")), 1),
            Err(SipError::StaleWatermark {
                submitted: 1,
                current: 2,
            })
        );
        assert_eq!(
            state.set_manual_holding(dec("999"), Some(dec("999")), 3),
            Err(SipError::WatermarkAhead {
                submitted: 3,
                current: 2,
            })
        );
        assert_eq!(state.projection().unwrap(), before);
        assert_eq!(state.manual_baseline().watermark, 0);
    }

    #[test]
    fn backup_restore_uses_its_watermark_without_replaying_absorbed_batches() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let mut keys = Vec::new();
        for day in [date(2026, 12, 18), date(2026, 12, 19), date(2026, 12, 20)] {
            let key = register_day(&mut state, "plan-a", day);
            state
                .apply_batch(&key, posting(day, day, "100", "0", "2"))
                .unwrap();
            keys.push(key);
        }

        let backup = SipManualBaseline::new(dec("120"), Some(dec("200")), 1).unwrap();
        state.restore_manual_baseline(backup).unwrap();
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("220"));
        assert_eq!(projection.cost_basis, Some(dec("400")));
        assert_eq!(state.manual_baseline().watermark, 1);
        assert_eq!(state.batches().count(), 3);
        assert_eq!(
            state.batch(&keys[0]).unwrap().status,
            SipBatchStatus::Applied
        );
        assert_eq!(state.current_watermark(), 3);
    }

    #[test]
    fn manual_snapshot_does_not_modify_existing_batch_records() {
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        for (day, amount) in [(date(2026, 12, 18), "100"), (date(2026, 12, 19), "200")] {
            let key = register_day(&mut state, "plan-a", day);
            state
                .apply_batch(&key, posting(day, day, amount, "0", "2"))
                .unwrap();
        }
        let before: Vec<_> = state.batches().cloned().collect();
        state
            .set_manual_holding(dec("500"), Some(dec("800")), 2)
            .unwrap();
        let after: Vec<_> = state.batches().cloned().collect();
        assert_eq!(after, before);
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("500"));
        assert_eq!(projection.cost_basis, Some(dec("800")));
    }

    #[test]
    fn duplicate_batch_key_with_different_values_is_rejected() {
        let day = date(2026, 12, 18);
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = register_day(&mut state, "plan-a", day);
        state
            .apply_batch(&key, posting(day, day, "100", "0", "2"))
            .unwrap();
        assert_eq!(
            state.apply_batch(&key, posting(day, day, "200", "0", "2")),
            Err(SipError::BatchConflict { key: key.clone() })
        );
        assert_eq!(state.projection().unwrap().shares, dec("50"));
        assert_eq!(state.current_watermark(), 1);
    }

    #[test]
    fn not_debited_skips_pending_and_reverses_unabsorbed_applied_batch() {
        let day = date(2026, 12, 18);
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let pending_key = register_day(&mut state, "plan-a", day);
        assert_eq!(
            state.mark_not_debited(&pending_key).unwrap(),
            SipBatchStatus::Skipped
        );
        assert_eq!(
            state.mark_not_debited(&pending_key).unwrap(),
            SipBatchStatus::Skipped
        );
        assert_eq!(
            state.apply_batch(&pending_key, posting(day, day, "100", "0", "2")),
            Err(SipError::InvalidBatchTransition {
                key: pending_key,
                status: SipBatchStatus::Skipped,
            })
        );

        let applied_day = date(2026, 12, 19);
        let applied_key = register_day(&mut state, "plan-a", applied_day);
        state
            .apply_batch(
                &applied_key,
                posting(applied_day, applied_day, "100", "0", "2"),
            )
            .unwrap();
        assert_eq!(state.projection().unwrap().shares, dec("50"));
        assert_eq!(
            state.mark_not_debited(&applied_key).unwrap(),
            SipBatchStatus::Reversed
        );
        assert_eq!(state.projection().unwrap().shares, Decimal::ZERO);
        assert!(state.batch(&applied_key).unwrap().posting.is_some());
        assert_eq!(
            state.mark_not_debited(&applied_key).unwrap(),
            SipBatchStatus::Reversed
        );
    }

    #[test]
    fn reversal_is_rejected_after_manual_absorption() {
        let day = date(2026, 12, 18);
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = register_day(&mut state, "plan-a", day);
        state
            .apply_batch(&key, posting(day, day, "100", "0", "2"))
            .unwrap();
        state
            .set_manual_holding(dec("120"), Some(dec("150")), 1)
            .unwrap();
        assert_eq!(
            state.mark_not_debited(&key),
            Err(SipError::BatchAlreadyAbsorbed {
                key: key.clone(),
                sequence: 1,
                watermark: 1,
            })
        );
        assert_eq!(state.batch(&key).unwrap().status, SipBatchStatus::Applied);
        assert_eq!(state.projection().unwrap().shares, dec("120"));
    }

    #[test]
    fn same_day_auto_posting_is_excluded_from_pre_buy_day_profit() {
        let previous_close = date(2026, 12, 11);
        let nav_date = date(2026, 12, 12);
        let baseline = SipManualBaseline::new(dec("100"), Some(dec("100")), 0).unwrap();
        let mut state = SipHoldingState::new(baseline).unwrap();

        let before = state
            .valuation(nav_date, dec("2.20"), previous_close, dec("2.00"))
            .unwrap();
        assert_eq!(before.today_profit, dec("20"));

        let key = register_day(&mut state, "plan-a", nav_date);
        state
            .apply_batch(&key, posting(nav_date, nav_date, "220", "0", "2.20"))
            .unwrap();
        let valuation = state
            .valuation(nav_date, dec("2.20"), previous_close, dec("2.00"))
            .unwrap();
        assert_eq!(valuation.shares, dec("200"));
        assert_eq!(valuation.shares_before_previous_close, dec("100"));
        assert_eq!(valuation.shares_added_since_previous_close, dec("100"));
        assert_eq!(valuation.today_profit, dec("20"));
        assert_eq!(valuation.market_value, dec("440"));
        assert_eq!(valuation.cost_basis, Some(dec("320")));
        assert_eq!(valuation.cost_per_share, Some(dec("1.60")));
        assert_eq!(valuation.holding_profit, Some(dec("120")));
        assert_eq!(valuation.holding_profit_rate, Some(dec("37.5")));
    }

    #[test]
    fn historical_backfill_enters_holding_profit_but_only_pre_close_shares_enter_today_profit() {
        let nav_date = date(2026, 12, 12);
        let previous_close = date(2026, 12, 11);
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        for (plan_id, day, amount, nav) in [
            ("plan-a", date(2026, 12, 10), "100", "1.00"),
            ("plan-b", date(2026, 12, 11), "200", "2.00"),
            ("plan-c", date(2026, 12, 12), "110", "2.20"),
        ] {
            let key = register_day(&mut state, plan_id, day);
            state
                .apply_batch(&key, posting(day, day, amount, "0", nav))
                .unwrap();
        }

        let valuation = state
            .valuation(nav_date, dec("2.20"), previous_close, dec("2.00"))
            .unwrap();
        assert_eq!(valuation.shares, dec("250"));
        assert_eq!(valuation.shares_before_previous_close, dec("200"));
        assert_eq!(valuation.shares_added_since_previous_close, dec("50"));
        assert_eq!(valuation.today_profit, dec("40"));
        assert_eq!(valuation.cost_basis, Some(dec("410")));
        assert_eq!(valuation.cost_per_share, Some(dec("1.64")));
        assert_eq!(valuation.market_value, dec("550"));
        assert_eq!(valuation.holding_profit, Some(dec("140")));
        assert_eq!(
            valuation.holding_profit_rate,
            Some((dec("2.20") - dec("1.64")) / dec("1.64") * dec("100"))
        );
    }

    #[test]
    fn delayed_nav_date_controls_when_new_shares_enter_today_profit() {
        let effective_date = date(2026, 12, 18);
        let previous_close = date(2026, 12, 17);
        let delayed_nav_date = date(2026, 12, 19);
        let baseline = SipManualBaseline::new(dec("100"), Some(dec("100")), 0).unwrap();
        let mut state = SipHoldingState::new(baseline).unwrap();
        let key = register_day(&mut state, "plan-a", effective_date);

        let waiting = state
            .valuation(effective_date, dec("2.00"), previous_close, dec("1.90"))
            .unwrap();
        assert_eq!(waiting.shares, dec("100"));
        assert_eq!(waiting.today_profit, dec("10"));
        assert_eq!(state.batch(&key).unwrap().status, SipBatchStatus::Pending);

        state
            .apply_batch(
                &key,
                posting(effective_date, delayed_nav_date, "190", "0", "1.90"),
            )
            .unwrap();
        assert_eq!(state.projection().unwrap().shares, dec("200"));
        assert_eq!(
            state.valuation(effective_date, dec("2.00"), previous_close, dec("1.90")),
            Err(SipError::ValuationBeforeBatchNav {
                key: key.clone(),
                nav_date: effective_date,
                batch_nav_date: delayed_nav_date,
            })
        );

        let valuation = state
            .valuation(delayed_nav_date, dec("1.90"), effective_date, dec("2.00"))
            .unwrap();
        assert_eq!(valuation.shares, dec("200"));
        assert_eq!(valuation.shares_before_previous_close, dec("100"));
        assert_eq!(valuation.shares_added_since_previous_close, dec("100"));
        assert_eq!(valuation.today_profit, dec("-10"));
        assert_eq!(valuation.cost_basis, Some(dec("290")));
        assert_eq!(valuation.cost_per_share, Some(dec("1.45")));
        assert_eq!(valuation.holding_profit, Some(dec("90")));
        assert_eq!(valuation.market_value, dec("380"));
    }

    #[test]
    fn valuation_keeps_missing_cost_unknown_but_still_calculates_today_profit() {
        let previous_close = date(2026, 12, 17);
        let nav_date = date(2026, 12, 18);
        let baseline = SipManualBaseline::new(dec("100"), None, 0).unwrap();
        let mut state = SipHoldingState::new(baseline).unwrap();
        let key = register_day(&mut state, "plan-a", previous_close);
        state
            .apply_batch(
                &key,
                posting(previous_close, previous_close, "100", "0", "2.00"),
            )
            .unwrap();
        let valuation = state
            .valuation(nav_date, dec("2.20"), previous_close, dec("2.00"))
            .unwrap();
        assert_eq!(valuation.shares, dec("150"));
        assert_eq!(valuation.shares_before_previous_close, dec("150"));
        assert_eq!(valuation.today_profit, dec("30"));
        assert_eq!(valuation.cost_basis, None);
        assert_eq!(valuation.cost_per_share, None);
        assert_eq!(valuation.holding_profit, None);
        assert_eq!(valuation.holding_profit_rate, None);
    }

    #[test]
    fn valuation_rejects_invalid_navs_and_dates_without_mutating_state() {
        let day = date(2026, 12, 18);
        let previous_day = date(2026, 12, 17);
        let state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        assert_eq!(
            state.valuation(day, Decimal::ZERO, previous_day, dec("1.9")),
            Err(SipError::InvalidNav)
        );
        assert_eq!(
            state.valuation(day, dec("2.0"), previous_day, Decimal::ZERO),
            Err(SipError::InvalidNav)
        );
        assert_eq!(
            state.valuation(day, dec("2.0"), day, dec("1.9")),
            Err(SipError::InvalidValuationDates)
        );
        assert_eq!(
            state.valuation(day, dec("2.0"), date(2026, 12, 19), dec("1.9")),
            Err(SipError::InvalidValuationDates)
        );
        assert_eq!(state.projection().unwrap().shares, Decimal::ZERO);
    }

    #[test]
    fn two_hundred_deterministic_random_batch_sequences_preserve_invariants() {
        let mut rng = TestRng::new(0x5EED_5EED_1234_5678);
        let base_date = date(2025, 1, 1);
        for group in 0..200u64 {
            let baseline_shares = Decimal::new(rng.range(0, 5_000) as i64, 2);
            let allow_cost = baseline_shares == Decimal::ZERO || rng.range(1, 5) != 1;
            let baseline_cost = if baseline_shares == Decimal::ZERO {
                Some(Decimal::ZERO)
            } else if allow_cost {
                Some(Decimal::new(rng.range(1, 100_000) as i64, 2))
            } else {
                None
            };
            let baseline = SipManualBaseline::new(baseline_shares, baseline_cost, 0).unwrap();
            let mut state = SipHoldingState::new(baseline).unwrap();
            let batch_count = rng.range(1, 5);
            let mut last_key = None;
            let mut before_last = None;

            for index in 0..batch_count {
                let effective_date =
                    base_date + Duration::days((group % 17) as i64 + (index * 3) as i64);
                let nav_date = effective_date + Duration::days(rng.range(0, 2) as i64);
                let amount = Decimal::new(rng.range(100, 100_000) as i64, 2);
                let fee_rate = Decimal::new(rng.range(0, 200) as i64, 4);
                let nav = Decimal::new(rng.range(50, 1_000) as i64, 2);
                let batch_posting =
                    SipBatchPosting::calculate(effective_date, nav_date, nav, amount, fee_rate)
                        .unwrap();
                let key = state
                    .register_batch(
                        &format!("plan-{group}"),
                        SipOccurrence {
                            effective_date,
                            scheduled_dates: vec![effective_date],
                            calendar_version: 1,
                        },
                    )
                    .unwrap();
                let before = state.projection().unwrap();
                state.apply_batch(&key, batch_posting.clone()).unwrap();
                let after = state.projection().unwrap();

                assert_eq!(after.shares, before.shares + batch_posting.shares);
                match before.cost_basis {
                    Some(basis) => {
                        assert_eq!(
                            after.cost_basis,
                            Some(basis + batch_posting.cost_basis_delta)
                        );
                        assert_eq!(
                            after.cost_per_share,
                            Some(after.cost_basis.unwrap() / after.shares)
                        );
                    }
                    None => {
                        assert_eq!(after.cost_basis, None);
                        assert_eq!(after.cost_per_share, None);
                    }
                }
                assert!(batch_posting.shares > Decimal::ZERO);
                last_key = Some(key);
                before_last = Some(before);
            }

            let last_key = last_key.unwrap();
            let before_last = before_last.unwrap();
            let before_reverse = state.projection().unwrap();
            assert_eq!(
                state.mark_not_debited(&last_key).unwrap(),
                SipBatchStatus::Reversed
            );
            assert_eq!(state.projection().unwrap(), before_last);
            assert_ne!(before_reverse, before_last);
            assert_eq!(state.current_watermark(), batch_count);

            let invalid_day = base_date + Duration::days(400 + group as i64);
            let invalid_key = register_day(&mut state, &format!("invalid-{group}"), invalid_day);
            let before_invalid = state.projection().unwrap();
            let invalid_posting = SipBatchPosting {
                effective_date: invalid_day,
                nav_date: invalid_day,
                nav: dec("2"),
                amount: dec("100"),
                fee_rate: Decimal::ZERO,
                shares: Decimal::ZERO,
                cost_basis_delta: dec("100"),
            };
            assert_eq!(
                state.apply_batch(&invalid_key, invalid_posting),
                Err(SipError::InvalidShares)
            );
            assert_eq!(state.projection().unwrap(), before_invalid);
        }
    }

    #[test]
    fn valuation_and_projection_round_trip_without_decimal_loss() {
        let posting_day = date(2026, 12, 17);
        let nav_date = date(2026, 12, 18);
        let high_precision_nav = dec("1.987654321098765432109876543");
        let mut state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
        let key = register_day(&mut state, "plan-a", posting_day);
        let batch_posting = SipBatchPosting::calculate(
            posting_day,
            posting_day,
            high_precision_nav,
            dec("123.45"),
            dec("0.006"),
        )
        .unwrap();
        state.apply_batch(&key, batch_posting).unwrap();

        let projection = state.projection().unwrap();
        let valuation = state
            .valuation(
                nav_date,
                dec("2.012345678901234567890123456"),
                posting_day,
                high_precision_nav,
            )
            .unwrap();
        let batch = state.batch(&key).unwrap().clone();

        let decoded_projection: SipHoldingProjection =
            serde_json::from_str(&serde_json::to_string(&projection).unwrap()).unwrap();
        assert_eq!(decoded_projection, projection);
        assert_eq!(
            decoded_projection.shares.to_string(),
            projection.shares.to_string()
        );

        let decoded_valuation: SipHoldingValuation =
            serde_json::from_str(&serde_json::to_string(&valuation).unwrap()).unwrap();
        assert_eq!(decoded_valuation, valuation);
        assert_eq!(
            decoded_valuation.shares.to_string(),
            valuation.shares.to_string()
        );
        assert_eq!(
            decoded_valuation.today_profit.to_string(),
            valuation.today_profit.to_string()
        );

        let decoded_batch: SipBatch =
            serde_json::from_str(&serde_json::to_string(&batch).unwrap()).unwrap();
        assert_eq!(decoded_batch, batch);
        assert_eq!(
            decoded_batch.posting.unwrap().shares.to_string(),
            batch.posting.unwrap().shares.to_string()
        );
    }

    #[test]
    fn domain_types_round_trip_without_decimal_loss() {
        let start = date(2026, 12, 18);
        let version = SipPlanVersion::new(
            1,
            start,
            schedule(SipFrequency::Monthly { day: 18 }, start, None),
            dec("123.450000000000000000000001"),
            dec("0.006"),
        )
        .unwrap();
        let plan = SipPlan::new(version).unwrap();
        let json = serde_json::to_string(&plan).unwrap();
        let decoded: SipPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, plan);

        let posting = posting(start, date(2026, 12, 19), "100", "0.015", "1.2345");
        let json = serde_json::to_string(&posting).unwrap();
        let decoded: SipBatchPosting = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, posting);
    }

    #[test]
    fn restored_state_keeps_sparse_account_watermark_and_stored_batch_states() {
        let manual = SipManualBaseline::new(dec("100"), Some(dec("150")), 2).unwrap();
        let absorbed_day = date(2026, 12, 18);
        let applied_day = date(2026, 12, 19);
        let reversed_day = date(2026, 12, 20);
        let pending_day = date(2026, 12, 21);
        let absorbed = SipBatch {
            key: SipBatchKey {
                plan_id: "plan-a".to_string(),
                effective_date: absorbed_day,
            },
            occurrence: day_occurrence(absorbed_day),
            status: SipBatchStatus::Applied,
            sequence: Some(2),
            posting: Some(posting(absorbed_day, absorbed_day, "100", "0", "2")),
        };
        let applied = SipBatch {
            key: SipBatchKey {
                plan_id: "plan-a".to_string(),
                effective_date: applied_day,
            },
            occurrence: day_occurrence(applied_day),
            status: SipBatchStatus::Applied,
            sequence: Some(3),
            posting: Some(posting(applied_day, applied_day, "100", "0", "2")),
        };
        let reversed = SipBatch {
            key: SipBatchKey {
                plan_id: "plan-a".to_string(),
                effective_date: reversed_day,
            },
            occurrence: day_occurrence(reversed_day),
            status: SipBatchStatus::Reversed,
            sequence: Some(4),
            posting: Some(posting(reversed_day, reversed_day, "100", "0", "2")),
        };
        let pending = SipBatch {
            key: SipBatchKey {
                plan_id: "plan-a".to_string(),
                effective_date: pending_day,
            },
            occurrence: day_occurrence(pending_day),
            status: SipBatchStatus::Pending,
            sequence: None,
            posting: None,
        };

        let mut state = SipHoldingState::restore(
            manual,
            9,
            [absorbed.clone(), applied, reversed.clone(), pending.clone()],
        )
        .unwrap();
        assert_eq!(state.current_watermark(), 9);
        let projection = state.projection().unwrap();
        assert_eq!(projection.shares, dec("150"));
        assert_eq!(projection.cost_basis, Some(dec("250")));
        assert_eq!(
            state.mark_not_debited(&absorbed.key),
            Err(SipError::BatchAlreadyAbsorbed {
                key: absorbed.key.clone(),
                sequence: 2,
                watermark: 2,
            })
        );
        assert_eq!(
            state.mark_not_debited(&reversed.key),
            Ok(SipBatchStatus::Reversed)
        );
        assert_eq!(
            state
                .apply_batch(
                    &pending.key,
                    posting(pending_day, pending_day, "100", "0", "2")
                )
                .unwrap(),
            SipApplyOutcome::Applied { sequence: 10 }
        );
        assert_eq!(state.current_watermark(), 10);
        assert_eq!(state.projection().unwrap().shares, dec("200"));
        assert_eq!(state.projection().unwrap().cost_basis, Some(dec("350")));
    }

    #[test]
    fn restored_state_rejects_inconsistent_storage_invariants() {
        let day = date(2026, 12, 18);
        let key = SipBatchKey {
            plan_id: "plan-a".to_string(),
            effective_date: day,
        };
        let manual = SipManualBaseline::new(dec("100"), Some(dec("150")), 5).unwrap();
        assert_eq!(
            SipHoldingState::restore(manual, 4, []),
            Err(SipError::WatermarkAhead {
                submitted: 5,
                current: 4,
            })
        );

        let applied_batch = |sequence: Option<u64>, posting: Option<SipBatchPosting>| SipBatch {
            key: key.clone(),
            occurrence: day_occurrence(day),
            status: SipBatchStatus::Applied,
            sequence,
            posting,
        };
        assert_eq!(
            SipHoldingState::restore(
                SipManualBaseline::default(),
                1,
                [applied_batch(Some(1), None)]
            ),
            Err(SipError::InvalidBatchState { key: key.clone() })
        );
        let mismatched_key = SipBatchKey {
            plan_id: "plan-a".to_string(),
            effective_date: date(2026, 12, 19),
        };
        assert_eq!(
            SipHoldingState::restore(
                SipManualBaseline::default(),
                1,
                [SipBatch {
                    key: mismatched_key.clone(),
                    occurrence: day_occurrence(day),
                    status: SipBatchStatus::Applied,
                    sequence: Some(1),
                    posting: Some(posting(day, day, "100", "0", "2")),
                }]
            ),
            Err(SipError::InvalidBatchState {
                key: mismatched_key
            })
        );
        assert_eq!(
            SipHoldingState::restore(
                SipManualBaseline::default(),
                1,
                [applied_batch(
                    Some(1),
                    Some(posting(day, day, "100", "0", "2"))
                )]
            )
            .unwrap()
            .current_watermark(),
            1
        );
        assert_eq!(
            SipHoldingState::restore(
                SipManualBaseline::default(),
                1,
                [
                    applied_batch(Some(1), Some(posting(day, day, "100", "0", "2"))),
                    SipBatch {
                        key: SipBatchKey {
                            plan_id: "plan-b".to_string(),
                            effective_date: day,
                        },
                        occurrence: day_occurrence(day),
                        status: SipBatchStatus::Applied,
                        sequence: Some(1),
                        posting: Some(posting(day, day, "100", "0", "2")),
                    }
                ]
            ),
            Err(SipError::InvalidBatchState {
                key: SipBatchKey {
                    plan_id: "plan-b".to_string(),
                    effective_date: day,
                }
            })
        );
    }

    #[test]
    fn restorable_plan_validates_versions_and_status_timeline() {
        let start = date(2026, 12, 18);
        let first = SipPlanVersion::new(
            1,
            start,
            schedule(SipFrequency::Daily, start, None),
            dec("100"),
            Decimal::ZERO,
        )
        .unwrap();
        let second = SipPlanVersion::new(
            2,
            date(2026, 12, 21),
            schedule(SipFrequency::Daily, date(2026, 12, 21), None),
            dec("200"),
            dec("0.006"),
        )
        .unwrap();
        let change = SipStatusChange {
            effective_from: date(2026, 12, 22),
            status: SipPlanStatus::Paused,
        };
        let restored =
            SipPlan::restore(vec![first.clone(), second.clone()], vec![change.clone()]).unwrap();
        assert_eq!(restored.versions, vec![first.clone(), second.clone()]);
        assert_eq!(restored.status_changes, vec![change]);
        assert_eq!(
            SipPlan::restore(Vec::new(), Vec::new()),
            Err(SipError::EmptyPlanVersions)
        );
        assert_eq!(
            SipPlan::restore(vec![second, first], Vec::new()),
            Err(SipError::InvalidVersionOrder)
        );
    }

    #[test]
    fn sip_confirmation_follows_next_open_day_at_three_pm_shanghai() {
        let calendar = SipCalendar::standard(1);
        // 2026-12-18 周五确认日顺延到 12-21 周一 15:00（UTC 07:00）
        assert_eq!(
            sip_confirmation_available_at(date(2026, 12, 18), false, &calendar),
            DateTime::parse_from_rfc3339("2026-12-21T07:00:00Z")
                .ok()
                .map(|value| value.with_timezone(&Utc))
        );
        // QDII 按 T+2 确认，12-18 对应 12-22 周二 15:00
        assert_eq!(
            sip_confirmation_available_at(date(2026, 12, 18), true, &calendar),
            DateTime::parse_from_rfc3339("2026-12-22T07:00:00Z")
                .ok()
                .map(|value| value.with_timezone(&Utc))
        );
    }

    #[test]
    fn sip_confirmation_skips_closed_dates_in_calendar() {
        let mut calendar = SipCalendar::standard(1);
        calendar.closed_dates.insert(date(2026, 12, 21));
        assert_eq!(
            sip_confirmation_date(date(2026, 12, 18), false, &calendar).unwrap(),
            date(2026, 12, 22)
        );
        assert_eq!(
            sip_confirmation_date(date(2026, 12, 18), true, &calendar).unwrap(),
            date(2026, 12, 23)
        );
    }
}
