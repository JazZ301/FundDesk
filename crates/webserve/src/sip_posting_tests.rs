#![allow(clippy::await_holding_lock)]

use super::*;
use crate::sip_job::{SipJobKey, SipJobState, SipWorkerFaultPoint};
use crate::sip_nav_store::MySqlSipNavStore;
use crate::sip_repo::{
    ChangeSipPlanStatusCommand, CreateSipPlanCommand, MarkSipBatchNotDebitedCommand,
    RegisterSipBatchCommand, SetSipHoldingCommand, SipCacheInvalidator, SipCacheKey,
    SipClaimSpecificJobCommand, SipHoldingSnapshot, SipPlanSnapshot, SipRepository,
};
use crate::sip_scan::{SipScanCounts, SipScanFundPolicy, SipScanReport, SipScheduleScanner};
use crate::sip_store::{ensure_schema, SIP_DB_TEST_LOCK};
use chrono::{Datelike, Duration as ChronoDuration, FixedOffset, NaiveDate, TimeZone};
use funddesk_core::model::Nav;
use funddesk_core::sip::{
    SipApplyOutcome, SipBatch, SipBatchKey, SipBatchPosting, SipBatchStatus, SipCalendar,
    SipFrequency, SipHoldingState, SipManualBaseline, SipOccurrence, SipPlanStatus, SipPlanVersion,
    SipSchedule,
};
use funddesk_service::sip_nav::{
    SipCalendarSource, SipCalendarSourceRequest, SipCalendarSourceSeries, SipNavSource,
    SipNavSourceError, SipNavSourceFuture, SipNavSourceRequest, SipNavSourceSeries, SipNavStore,
    SipOfficialNavRecord, SipOfficialNavService,
};
use mysql::prelude::Queryable;
use mysql::{Pool, PooledConn};
use rust_decimal::Decimal;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use uuid::Uuid;

type ScriptedHandler = dyn Fn(SipNavSourceRequest, usize) -> Result<SipNavSourceSeries, SipNavSourceError>
    + Send
    + Sync;

struct ScriptedSource {
    calls: Arc<AtomicUsize>,
    handler: Arc<ScriptedHandler>,
}

impl ScriptedSource {
    fn new<F>(handler: F) -> (Arc<Self>, Arc<AtomicUsize>)
    where
        F: Fn(SipNavSourceRequest, usize) -> Result<SipNavSourceSeries, SipNavSourceError>
            + Send
            + Sync
            + 'static,
    {
        let calls = Arc::new(AtomicUsize::new(0));
        (
            Arc::new(Self {
                calls: calls.clone(),
                handler: Arc::new(handler),
            }),
            calls,
        )
    }
}

impl SipNavSource for ScriptedSource {
    fn fetch_history(&self, request: SipNavSourceRequest) -> SipNavSourceFuture<'_> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        let result = (self.handler)(request, call);
        Box::pin(async move { result })
    }
}

#[derive(Clone)]
struct MutableCalendarSource {
    calendar: Arc<Mutex<SipCalendar>>,
}

impl MutableCalendarSource {
    fn new(calendar: SipCalendar) -> Self {
        Self {
            calendar: Arc::new(Mutex::new(calendar)),
        }
    }
}

impl SipCalendarSource for MutableCalendarSource {
    fn calendar_for(
        &self,
        request: SipCalendarSourceRequest,
    ) -> Result<Option<SipCalendarSourceSeries>, SipNavSourceError> {
        if request.date.year() != 2026 {
            return Ok(None);
        }
        Ok(Some(SipCalendarSourceSeries {
            fund_code: request.fund_code,
            calendar: self.calendar.lock().unwrap().clone(),
            source_name: "fixture-calendar".to_string(),
            valid_from: date(2026, 1, 1),
            valid_through: date(2026, 12, 31),
        }))
    }
}

struct TestDb {
    pool: Pool,
    codes: Vec<String>,
    users: Vec<u64>,
}

impl TestDb {
    fn new(codes: &[&str]) -> Self {
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        for code in codes {
            connection
                .exec_drop(
                    "DELETE FROM sip_official_nav_archive WHERE fund_code = ?",
                    (*code,),
                )
                .unwrap();
            connection
                .exec_drop(
                    "DELETE FROM sip_fund_calendar_cache WHERE fund_code = ?",
                    (*code,),
                )
                .unwrap();
        }
        Self {
            pool,
            codes: codes.iter().map(|code| (*code).to_string()).collect(),
            users: Vec::new(),
        }
    }

    fn create_user(&mut self) -> u64 {
        let mut connection = self.pool.get_conn().unwrap();
        let phone = format!("196{:08}", Uuid::new_v4().as_u128() % 100_000_000);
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
        let user_id = connection.last_insert_id();
        self.users.push(user_id);
        user_id
    }

    fn repository(&self) -> SipRepository {
        SipRepository::new(self.pool.clone())
    }

    fn scanner(
        &self,
        source: Arc<dyn SipNavSource>,
        calendar: Arc<dyn SipCalendarSource>,
        policy: Arc<dyn SipScanFundPolicy>,
    ) -> SipScheduleScanner {
        let nav = SipOfficialNavService::new(
            source,
            calendar,
            Arc::new(MySqlSipNavStore::new(self.pool.clone())),
        );
        SipScheduleScanner::new(self.repository(), nav, policy)
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        if let Ok(mut connection) = self.pool.get_conn() {
            for user_id in &self.users {
                let _ = connection.exec_drop("DELETE FROM app_users WHERE id = ?", (*user_id,));
            }
            for code in &self.codes {
                let _ = connection.exec_drop(
                    "DELETE FROM sip_official_nav_archive WHERE fund_code = ?",
                    (code.as_str(),),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM sip_fund_calendar_cache WHERE fund_code = ?",
                    (code.as_str(),),
                );
            }
        }
    }
}

struct FailingCache;

impl SipCacheInvalidator for FailingCache {
    fn invalidate(&self, _key: &SipCacheKey) -> Result<(), String> {
        Err("fixture cache unavailable".to_string())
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

fn now_on(day: NaiveDate) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(day.year(), day.month(), day.day(), 12, 0, 0)
        .single()
        .unwrap()
}

fn now_after_confirmation(day: NaiveDate) -> DateTime<Utc> {
    let mut next = day.succ_opt().unwrap();
    while next.weekday().number_from_monday() > 5 {
        next = next.succ_opt().unwrap();
    }
    FixedOffset::east_opt(8 * 3600)
        .unwrap()
        .with_ymd_and_hms(next.year(), next.month(), next.day(), 16, 0, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc)
}

fn at_seconds(base: DateTime<Utc>, seconds: i64) -> DateTime<Utc> {
    base + ChronoDuration::seconds(seconds)
}

fn nav(day: NaiveDate, value: &str) -> Nav {
    Nav {
        day: day.format("%Y-%m-%d").to_string(),
        value: dec(value),
        rate: None,
        annualized_rate: None,
        cumulative_value: None,
        source: "fixture".to_string(),
    }
}

fn series(fund_code: &str, rows: Vec<Nav>) -> Result<SipNavSourceSeries, SipNavSourceError> {
    Ok(SipNavSourceSeries {
        fund_code: fund_code.to_string(),
        navs: rows,
        source_name: "fixture-source".to_string(),
        source_ref: format!("fixture:{fund_code}"),
    })
}

fn create_plan(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    start: NaiveDate,
    amount: &str,
    fee_rate: &str,
) -> SipPlanSnapshot {
    repository
        .create_plan(&CreateSipPlanCommand {
            seed_baseline: None,
            user_id,
            plan_id: plan_id.to_string(),
            fund_code: fund_code.to_string(),
            initial_version: SipPlanVersion::new(
                1,
                start,
                SipSchedule {
                    frequency: SipFrequency::Daily,
                    start_date: start,
                    end_date: Some(start),
                },
                dec(amount),
                dec(fee_rate),
            )
            .unwrap(),
        })
        .unwrap()
        .value
}

fn occurrence(day: NaiveDate) -> SipOccurrence {
    SipOccurrence {
        effective_date: day,
        scheduled_dates: vec![day],
        calendar_version: 1,
    }
}

fn register_batch(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    version: u64,
    day: NaiveDate,
    amount: &str,
    fee_rate: &str,
) {
    repository
        .register_batch(&RegisterSipBatchCommand {
            user_id,
            plan_id: plan_id.to_string(),
            plan_occurrence: funddesk_core::sip::SipPlanOccurrence {
                occurrence: occurrence(day),
                plan_version: version,
                amount: dec(amount),
                fee_rate: dec(fee_rate),
            },
        })
        .unwrap();
}

fn archive_nav(
    pool: &Pool,
    fund_code: &str,
    nav_date: NaiveDate,
    unit_nav: &str,
    fetched_at: DateTime<Utc>,
) -> SipOfficialNavRecord {
    let record = SipOfficialNavRecord {
        fund_code: fund_code.to_string(),
        nav_date,
        unit_nav: dec(unit_nav),
        source_name: "fixture-source".to_string(),
        source_ref: format!("fixture:{fund_code}"),
        fetched_at,
    };
    MySqlSipNavStore::new(pool.clone())
        .archive_navs(std::slice::from_ref(&record))
        .unwrap();
    record
}

fn candidate(
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    effective_date: NaiveDate,
    nav: &SipOfficialNavRecord,
) -> SipScanCandidate {
    SipScanCandidate {
        user_id,
        plan_id: plan_id.to_string(),
        fund_code: fund_code.to_string(),
        effective_date,
        nav: nav.clone(),
        archive_hit: false,
        batch_created_by_scan: false,
    }
}

fn scan_report(candidates: Vec<SipScanCandidate>, as_of_date: NaiveDate) -> SipScanReport {
    SipScanReport {
        as_of_date,
        counts: SipScanCounts::default(),
        candidates,
        cursors: Vec::new(),
        issues: Vec::new(),
    }
}

fn options(worker_id: &str, now: DateTime<Utc>, lease_ttl_seconds: i64) -> SipPostingRunOptions {
    SipPostingRunOptions {
        worker_id: worker_id.to_string(),
        now,
        lease_ttl_seconds,
    }
}

async fn scan_static(
    db: &TestDb,
    fund_code: &str,
    effective_date: NaiveDate,
    unit_nav: &str,
    now: DateTime<Utc>,
) -> SipScanReport {
    let expected_fund = fund_code.to_string();
    let unit_nav = unit_nav.to_string();
    let (source, _) = ScriptedSource::new(move |request, _| {
        if request.fund_code != expected_fund {
            return Err(SipNavSourceError::InvalidData(
                "unexpected fixture fund code".to_string(),
            ));
        }
        series(&request.fund_code, vec![nav(effective_date, &unit_nav)])
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    db.scanner(source, calendar, policy)
        .scan_once(now)
        .await
        .unwrap()
}

#[derive(Debug)]
struct BatchRow {
    status: SipBatchStatus,
    sequence: Option<u64>,
    nav_date: Option<String>,
    nav: Option<Decimal>,
    posting_shares: Option<Decimal>,
    posting_amount: Option<Decimal>,
    posting_fee_rate: Option<Decimal>,
}

type BatchRowTuple = (
    String,
    Option<u64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn batch_row(pool: &Pool, user_id: u64, plan_id: &str, effective_date: NaiveDate) -> BatchRow {
    let mut connection = pool.get_conn().unwrap();
    let row: BatchRowTuple = connection
        .exec_first(
            "SELECT status, sequence, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
             CAST(nav AS CHAR), CAST(posting_shares AS CHAR), \
             CAST(posting_amount AS CHAR), CAST(posting_fee_rate AS CHAR) \
             FROM sip_batches WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
            (
                user_id,
                plan_id,
                effective_date.format("%Y-%m-%d").to_string(),
            ),
        )
        .unwrap()
        .unwrap();
    BatchRow {
        status: batch_status_from_fixture(&row.0),
        sequence: row.1,
        nav_date: row.2,
        nav: row.3.map(|value| dec(&value)),
        posting_shares: row.4.map(|value| dec(&value)),
        posting_amount: row.5.map(|value| dec(&value)),
        posting_fee_rate: row.6.map(|value| dec(&value)),
    }
}

fn batch_status_from_fixture(value: &str) -> SipBatchStatus {
    match value {
        "pending" => SipBatchStatus::Pending,
        "applied" => SipBatchStatus::Applied,
        "skipped" => SipBatchStatus::Skipped,
        "reversed" => SipBatchStatus::Reversed,
        other => panic!("unknown batch status {other}"),
    }
}

fn holding(repository: &SipRepository, user_id: u64, fund_code: &str) -> SipHoldingSnapshot {
    repository.holding_snapshot(user_id, fund_code).unwrap()
}

fn job(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    effective_date: NaiveDate,
) -> SipJobSnapshot {
    repository
        .job_snapshot(&SipJobKey {
            user_id,
            plan_id: plan_id.to_string(),
            effective_date,
        })
        .unwrap()
}

type CoreBatchRow = (
    String,
    String,
    u64,
    String,
    String,
    Option<u64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn core_state_from_db(
    repository: &SipRepository,
    pool: &Pool,
    user_id: u64,
    fund_code: &str,
) -> SipHoldingState {
    let snapshot = holding(repository, user_id, fund_code);
    let mut connection = pool.get_conn().unwrap();
    let rows: Vec<CoreBatchRow> = connection
        .exec(
            "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d'), calendar_version, \
             scheduled_dates_json, status, sequence, \
             DATE_FORMAT(nav_date, '%Y-%m-%d'), CAST(nav AS CHAR), \
             CAST(posting_amount AS CHAR), CAST(posting_fee_rate AS CHAR), \
             CAST(posting_shares AS CHAR), CAST(posting_cost_basis_delta AS CHAR) \
             FROM sip_batches WHERE user_id = ? AND fund_code = ? \
             ORDER BY effective_date, plan_id",
            (user_id, fund_code),
        )
        .unwrap();
    let batches = rows
        .into_iter()
        .map(
            |(
                plan_id,
                effective_date,
                calendar_version,
                scheduled_dates,
                status,
                sequence,
                nav_date,
                nav,
                posting_amount,
                posting_fee_rate,
                posting_shares,
                posting_cost_basis_delta,
            )| {
                let effective_date =
                    NaiveDate::parse_from_str(&effective_date, "%Y-%m-%d").unwrap();
                let scheduled_dates = serde_json::from_str::<Vec<String>>(&scheduled_dates)
                    .unwrap()
                    .into_iter()
                    .map(|value| NaiveDate::parse_from_str(&value, "%Y-%m-%d").unwrap())
                    .collect();
                let posting = nav_date.map(|nav_date| SipBatchPosting {
                    effective_date,
                    nav_date: NaiveDate::parse_from_str(&nav_date, "%Y-%m-%d").unwrap(),
                    nav: dec(nav.as_deref().unwrap()),
                    amount: dec(posting_amount.as_deref().unwrap()),
                    fee_rate: dec(posting_fee_rate.as_deref().unwrap()),
                    shares: dec(posting_shares.as_deref().unwrap()),
                    cost_basis_delta: dec(posting_cost_basis_delta.as_deref().unwrap()),
                });
                SipBatch {
                    key: SipBatchKey {
                        plan_id,
                        effective_date,
                    },
                    occurrence: SipOccurrence {
                        effective_date,
                        scheduled_dates,
                        calendar_version,
                    },
                    status: batch_status_from_fixture(&status),
                    sequence,
                    posting,
                }
            },
        )
        .collect::<Vec<_>>();
    SipHoldingState::restore(snapshot.manual, snapshot.account_watermark, batches).unwrap()
}

fn assert_completed_applied(outcome: &SipCandidatePostingOutcome, sequence: u64) {
    match outcome {
        SipCandidatePostingOutcome::Completed { posting, .. } => {
            assert_eq!(posting.outcome, SipApplyOutcome::Applied { sequence });
        }
        other => panic!("expected completed posting, got {other:?}"),
    }
}

fn assert_completed_already_applied(outcome: &SipCandidatePostingOutcome, sequence: u64) {
    match outcome {
        SipCandidatePostingOutcome::Completed { posting, .. } => {
            assert_eq!(
                posting.outcome,
                SipApplyOutcome::AlreadyApplied { sequence }
            );
        }
        other => panic!("expected idempotent posting, got {other:?}"),
    }
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_cal_01_03_05_07_first_posting_uses_core_fee_and_precision() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "first", "940001", day, "150", "0.015");
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940001", day, "1.234567890123456789", now).await;
    let engine = SipPostingEngine::new(repository.clone());
    let result = engine
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(result.counts.applied, 1);
    assert_completed_applied(&result.outcomes[0].outcome, 1);
    let expected = SipBatchPosting::calculate(
        day,
        day,
        dec("1.234567890123456789"),
        dec("150"),
        dec("0.015"),
    )
    .unwrap();
    let batch = batch_row(&db.pool, user_id, "first", day);
    assert_eq!(batch.status, SipBatchStatus::Applied);
    assert_eq!(batch.sequence, Some(1));
    assert_eq!(batch.nav_date.as_deref(), Some("2026-12-18"));
    assert_eq!(batch.nav, Some(dec("1.234567890123456789")));
    assert_eq!(batch.posting_shares, Some(expected.shares));
    assert_eq!(batch.posting_amount, Some(dec("150")));
    assert_eq!(batch.posting_fee_rate, Some(dec("0.015")));
    let snapshot = holding(&repository, user_id, "940001");
    assert_eq!(snapshot.projection.shares, expected.shares);
    assert_eq!(snapshot.projection.cost_basis, Some(dec("150")));
    assert_eq!(
        snapshot.projection.cost_per_share,
        Some(dec("150") / expected.shares)
    );
    assert_eq!(snapshot.account_watermark, 1);
    assert_eq!(
        job(&repository, user_id, "first", day).state,
        SipJobState::Completed
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_cal_02_existing_cost_appends_weighted_projection() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940002"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "weighted", "940002", day, "100", "0");
    repository
        .set_manual_holding(&SetSipHoldingCommand {
            user_id,
            fund_code: "940002".to_string(),
            shares: dec("10"),
            cost_basis: Some(dec("20")),
            submitted_watermark: 0,
        })
        .unwrap();
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940002", day, "2", now).await;
    let result = SipPostingEngine::new(repository.clone())
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_completed_applied(&result.outcomes[0].outcome, 1);
    let snapshot = holding(&repository, user_id, "940002");
    assert_eq!(snapshot.manual.shares, dec("10"));
    assert_eq!(snapshot.manual.cost_basis, Some(dec("20")));
    assert_eq!(snapshot.projection.shares, dec("60"));
    assert_eq!(snapshot.projection.cost_basis, Some(dec("120")));
    assert_eq!(snapshot.projection.cost_per_share, Some(dec("2")));
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_cal_06_missing_cost_stays_incomplete_after_posting() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940006"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(
        &repository,
        user_id,
        "missing-cost",
        "940006",
        day,
        "100",
        "0",
    );
    repository
        .set_manual_holding(&SetSipHoldingCommand {
            user_id,
            fund_code: "940006".to_string(),
            shares: dec("10"),
            cost_basis: None,
            submitted_watermark: 0,
        })
        .unwrap();
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940006", day, "2", now).await;
    SipPostingEngine::new(repository.clone())
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    let snapshot = holding(&repository, user_id, "940006");
    assert_eq!(snapshot.projection.shares, dec("60"));
    assert_eq!(snapshot.projection.cost_basis, None);
    assert_eq!(snapshot.projection.cost_per_share, None);
    assert!(snapshot.projection.cost_incomplete());
}

#[test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
fn t_cal_04_sixty_postings_match_core_projection() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940004"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let start = date(2026, 1, 1);
    let amount = "100.12345678901234567890";
    let fee_rate = "0.0123456789";
    let nav_value = "1.234567890123456789";
    create_plan(
        &repository,
        user_id,
        "precision",
        "940004",
        start,
        amount,
        fee_rate,
    );
    let fetched_at = now_on(start);
    let mut candidates = Vec::new();
    let mut expected_state = SipHoldingState::new(SipManualBaseline::default()).unwrap();
    for index in 0..60 {
        let day = start + ChronoDuration::days(index);
        register_batch(&repository, user_id, "precision", 1, day, amount, fee_rate);
        let archived = archive_nav(&db.pool, "940004", day, nav_value, fetched_at);
        let posting =
            SipBatchPosting::calculate(day, day, dec(nav_value), dec(amount), dec(fee_rate))
                .unwrap();
        let occurrence_value = occurrence(day);
        expected_state
            .register_batch("precision", occurrence_value)
            .unwrap();
        expected_state
            .apply_batch(
                &SipBatchKey {
                    plan_id: "precision".to_string(),
                    effective_date: day,
                },
                posting,
            )
            .unwrap();
        candidates.push(candidate(user_id, "precision", "940004", day, &archived));
    }
    let report = scan_report(candidates, start + ChronoDuration::days(59));
    let result = SipPostingEngine::new(repository.clone())
        .post_candidates(
            &report.candidates,
            &options("worker-a", now_on(start + ChronoDuration::days(60)), 60),
        )
        .unwrap();
    assert_eq!(result.counts.applied, 60);
    assert_eq!(result.counts.rejected, 0);
    let snapshot = holding(&repository, user_id, "940004");
    assert_eq!(snapshot.account_watermark, 60);
    assert_eq!(snapshot.projection, expected_state.projection().unwrap());
    let restored = core_state_from_db(&repository, &db.pool, user_id, "940004");
    assert_eq!(restored.projection().unwrap(), snapshot.projection);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_cal_08_multi_plan_same_fund_same_day_uses_stable_plan_order() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940008"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "z-plan", "940008", day, "200", "0");
    create_plan(&repository, user_id, "a-plan", "940008", day, "100", "0");
    let now = now_after_confirmation(day);
    let mut report = scan_static(&db, "940008", day, "2", now).await;
    report.candidates.reverse();
    let result = SipPostingEngine::new(repository.clone())
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(result.counts.applied, 2);
    assert_eq!(
        batch_row(&db.pool, user_id, "a-plan", day).sequence,
        Some(1)
    );
    assert_eq!(
        batch_row(&db.pool, user_id, "z-plan", day).sequence,
        Some(2)
    );
    let snapshot = holding(&repository, user_id, "940008");
    assert_eq!(snapshot.projection.shares, dec("150"));
    assert_eq!(snapshot.projection.cost_basis, Some(dec("300")));
    assert_eq!(snapshot.account_watermark, 2);
}

#[test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
fn t_cal_09_10_11_persisted_dates_feed_core_valuation_and_delayed_nav() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940010"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let start = date(2026, 12, 17);
    create_plan(&repository, user_id, "dated", "940010", start, "100", "0");
    repository
        .set_manual_holding(&SetSipHoldingCommand {
            user_id,
            fund_code: "940010".to_string(),
            shares: dec("100"),
            cost_basis: Some(dec("100")),
            submitted_watermark: 0,
        })
        .unwrap();
    let now = now_on(date(2026, 12, 21));
    let rows = [
        (date(2026, 12, 17), date(2026, 12, 18)),
        (date(2026, 12, 18), date(2026, 12, 21)),
        (date(2026, 12, 21), date(2026, 12, 21)),
    ];
    let mut candidates = Vec::new();
    for (effective_date, nav_date) in rows {
        register_batch(&repository, user_id, "dated", 1, effective_date, "100", "0");
        let archived = archive_nav(&db.pool, "940010", nav_date, "1", now);
        candidates.push(candidate(
            user_id,
            "dated",
            "940010",
            effective_date,
            &archived,
        ));
    }
    let engine = SipPostingEngine::new(repository.clone());
    let waiting = engine
        .post_scan_report(
            &scan_report(Vec::new(), date(2026, 12, 21)),
            &options("worker-a", now, 60),
        )
        .unwrap();
    assert_eq!(waiting.counts.candidates_considered, 0);
    assert_eq!(
        holding(&repository, user_id, "940010").projection.shares,
        dec("100")
    );
    let report = scan_report(candidates, date(2026, 12, 21));
    let result = engine
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(result.counts.applied, 3);
    assert_eq!(
        batch_row(&db.pool, user_id, "dated", date(2026, 12, 17))
            .nav_date
            .as_deref(),
        Some("2026-12-18")
    );
    assert_eq!(
        batch_row(&db.pool, user_id, "dated", date(2026, 12, 18))
            .nav_date
            .as_deref(),
        Some("2026-12-21")
    );
    let state = core_state_from_db(&repository, &db.pool, user_id, "940010");
    let valuation = state
        .valuation(
            date(2026, 12, 21),
            dec("1.1"),
            date(2026, 12, 18),
            dec("1.0"),
        )
        .unwrap();
    assert_eq!(valuation.shares, dec("400"));
    assert_eq!(valuation.shares_before_previous_close, dec("200"));
    assert_eq!(valuation.shares_added_since_previous_close, dec("200"));
    assert_eq!(valuation.today_profit, dec("20"));
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_cal_12_invalid_or_closed_candidates_do_not_apply() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940012", "940013"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "invalid", "940012", day, "100", "0");
    let now = now_after_confirmation(day);
    let mut report = scan_static(&db, "940012", day, "1.2", now).await;
    report.candidates[0].nav.unit_nav = Decimal::ZERO;
    let engine = SipPostingEngine::new(repository.clone());
    let invalid = engine
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(invalid.counts.rejected, 1);
    assert_eq!(
        batch_row(&db.pool, user_id, "invalid", day).status,
        SipBatchStatus::Pending
    );
    assert_eq!(
        job(&repository, user_id, "invalid", day).state,
        SipJobState::Ready
    );
    assert_eq!(job(&repository, user_id, "invalid", day).attempts, 0);
    assert_eq!(
        holding(&repository, user_id, "940012").projection.shares,
        Decimal::ZERO
    );

    create_plan(&repository, user_id, "closed", "940013", day, "100", "0");
    let closed_report = scan_static(&db, "940013", day, "1.2", now).await;
    repository
        .mark_not_debited(&MarkSipBatchNotDebitedCommand {
            user_id,
            plan_id: "closed".to_string(),
            effective_date: day,
        })
        .unwrap();
    let closed = engine
        .post_scan_report(&closed_report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(closed.counts.finalized_batches, 1);
    assert_eq!(
        batch_row(&db.pool, user_id, "closed", day).status,
        SipBatchStatus::Skipped
    );
    assert_eq!(
        holding(&repository, user_id, "940013").projection.shares,
        Decimal::ZERO
    );
}

#[test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
fn t_cal_13_reversal_of_last_posting_restores_previous_projection() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940014"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let first_day = date(2026, 12, 17);
    let second_day = date(2026, 12, 18);
    create_plan(
        &repository,
        user_id,
        "reverse",
        "940014",
        first_day,
        "100",
        "0",
    );
    let fetched_at = now_on(second_day);
    let mut candidates = Vec::new();
    for day in [first_day, second_day] {
        register_batch(&repository, user_id, "reverse", 1, day, "100", "0");
        let archived = archive_nav(&db.pool, "940014", day, "2", fetched_at);
        candidates.push(candidate(user_id, "reverse", "940014", day, &archived));
    }
    let report = scan_report(candidates, second_day);
    let engine = SipPostingEngine::new(repository.clone());
    engine
        .post_candidates(&report.candidates, &options("worker-a", fetched_at, 60))
        .unwrap();
    assert_eq!(
        holding(&repository, user_id, "940014").projection.shares,
        dec("100")
    );
    repository
        .mark_not_debited(&MarkSipBatchNotDebitedCommand {
            user_id,
            plan_id: "reverse".to_string(),
            effective_date: second_day,
        })
        .unwrap();
    let restored = holding(&repository, user_id, "940014");
    assert_eq!(restored.projection.shares, dec("50"));
    assert_eq!(restored.projection.cost_basis, Some(dec("100")));
    let redelivered = engine
        .post_candidates(
            &report.candidates,
            &options("worker-b", at_seconds(fetched_at, 1), 60),
        )
        .unwrap();
    assert_eq!(redelivered.counts.already_applied, 1);
    assert_eq!(redelivered.counts.finalized_batches, 1);
    assert_eq!(
        holding(&repository, user_id, "940014").projection,
        restored.projection
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_idem_01_02_two_workers_and_redelivery_apply_once() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940101"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "once", "940101", day, "100", "0");
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940101", day, "2", now).await;
    let engine = SipPostingEngine::new(repository.clone());
    let barrier = Arc::new(Barrier::new(2));
    let first_engine = engine.clone();
    let first_report = report.clone();
    let first_barrier = barrier.clone();
    let first = thread::spawn(move || {
        first_barrier.wait();
        first_engine
            .post_scan_report(&first_report, &options("worker-a", now, 60))
            .unwrap()
    });
    let second_engine = engine.clone();
    let second_report = report.clone();
    let second_barrier = barrier;
    let second = thread::spawn(move || {
        second_barrier.wait();
        second_engine
            .post_scan_report(&second_report, &options("worker-b", now, 60))
            .unwrap()
    });
    let first = first.join().unwrap();
    let second = second.join().unwrap();
    assert_eq!(first.counts.applied + second.counts.applied, 1);
    assert_eq!(
        first.counts.already_applied
            + second.counts.already_applied
            + first.counts.not_claimed
            + second.counts.not_claimed,
        1
    );
    let before = holding(&repository, user_id, "940101");
    assert_eq!(before.projection.shares, dec("50"));
    assert_eq!(before.account_watermark, 1);

    let redelivered = engine
        .post_scan_report(&report, &options("worker-c", at_seconds(now, 1), 60))
        .unwrap();
    assert_eq!(redelivered.counts.already_applied, 1);
    let after = holding(&repository, user_id, "940101");
    assert_eq!(after.projection, before.projection);
    assert_eq!(after.account_watermark, 1);
    assert_eq!(batch_row(&db.pool, user_id, "once", day).sequence, Some(1));
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_idem_03_faults_roll_back_and_retry_only_once() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940103"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "fault", "940103", day, "100", "0");
    let t0 = now_after_confirmation(day);
    let report = scan_static(&db, "940103", day, "2", t0).await;
    let engine = SipPostingEngine::new(repository.clone());

    let first = engine
        .post_scan_report_with_fault(
            &report,
            &options("worker-a", t0, 1),
            SipWorkerFaultPoint::BeforeBatchWrite,
        )
        .unwrap();
    assert_eq!(first.counts.recovery_pending, 1);
    assert_eq!(
        holding(&repository, user_id, "940103").projection.shares,
        Decimal::ZERO
    );
    assert_eq!(
        batch_row(&db.pool, user_id, "fault", day).status,
        SipBatchStatus::Pending
    );
    assert_eq!(
        job(&repository, user_id, "fault", day).state,
        SipJobState::Leased
    );

    let t1 = at_seconds(t0, 2);
    let second = engine
        .post_scan_report_with_fault(
            &report,
            &options("worker-b", t1, 1),
            SipWorkerFaultPoint::AfterBatchWriteBeforeCommit,
        )
        .unwrap();
    assert_eq!(second.counts.recovery_pending, 1);
    assert_eq!(
        holding(&repository, user_id, "940103").projection.shares,
        Decimal::ZERO
    );
    assert_eq!(
        batch_row(&db.pool, user_id, "fault", day).status,
        SipBatchStatus::Pending
    );
    assert_eq!(job(&repository, user_id, "fault", day).attempts, 2);

    let t2 = at_seconds(t0, 4);
    let third = engine
        .post_scan_report(&report, &options("worker-c", t2, 1))
        .unwrap();
    assert_eq!(third.counts.applied, 1);
    let snapshot = holding(&repository, user_id, "940103");
    assert_eq!(snapshot.projection.shares, dec("50"));
    assert_eq!(snapshot.account_watermark, 1);
    assert_eq!(job(&repository, user_id, "fault", day).attempts, 3);
    assert_eq!(
        job(&repository, user_id, "fault", day).state,
        SipJobState::Completed
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_idem_04_06_completion_recovery_and_expired_lease_restart() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940104", "940106"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "recover", "940104", day, "100", "0");
    let t0 = now_after_confirmation(day);
    let report = scan_static(&db, "940104", day, "2", t0).await;
    let engine = SipPostingEngine::new(repository.clone());
    let interrupted = engine
        .post_scan_report_with_fault(
            &report,
            &options("worker-a", t0, 1),
            SipWorkerFaultPoint::AfterCommitBeforeJobCompletion,
        )
        .unwrap();
    assert_eq!(interrupted.counts.completion_pending, 1);
    assert_eq!(
        batch_row(&db.pool, user_id, "recover", day).status,
        SipBatchStatus::Applied
    );
    assert_eq!(
        job(&repository, user_id, "recover", day).state,
        SipJobState::Leased
    );
    assert_eq!(
        holding(&repository, user_id, "940104").projection.shares,
        dec("50")
    );

    let t1 = at_seconds(t0, 2);
    let recovered = engine
        .recover_completed_jobs(&options("worker-b", t1, 1))
        .unwrap();
    assert!(matches!(
        recovered.as_slice(),
        [SipCompletionRecoveryRecord {
            outcome: SipCompletionRecoveryOutcome::Completed { .. },
            ..
        }]
    ));
    assert_eq!(
        job(&repository, user_id, "recover", day).state,
        SipJobState::Completed
    );
    assert_eq!(
        holding(&repository, user_id, "940104").projection.shares,
        dec("50")
    );

    create_plan(&repository, user_id, "lease", "940106", day, "100", "0");
    let lease_report = scan_static(&db, "940106", day, "2", t0).await;
    let claimed = repository
        .claim_job(&SipClaimSpecificJobCommand {
            key: SipJobKey {
                user_id,
                plan_id: "lease".to_string(),
                effective_date: day,
            },
            worker_id: "worker-old".to_string(),
            now: t0,
            lease_ttl_seconds: 1,
        })
        .unwrap()
        .unwrap();
    assert_eq!(claimed.attempt, 1);
    let blocked = engine
        .post_scan_report(&lease_report, &options("worker-new", t0, 1))
        .unwrap();
    assert_eq!(blocked.counts.not_claimed, 1);
    let restarted = engine
        .post_scan_report(&lease_report, &options("worker-new", t1, 1))
        .unwrap();
    assert_eq!(restarted.counts.applied, 1);
    assert_eq!(job(&repository, user_id, "lease", day).attempts, 2);
    assert_eq!(
        holding(&repository, user_id, "940106").projection.shares,
        dec("50")
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_idem_07_stop_keeps_previously_materialized_pending_obligation() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940107"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let plan = create_plan(&repository, user_id, "stop", "940107", day, "100", "0");
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940107", day, "2", now).await;
    repository
        .change_status(&ChangeSipPlanStatusCommand {
            user_id,
            plan_id: "stop".to_string(),
            expected_revision: plan.revision,
            status: SipPlanStatus::Stopped,
            effective_from: date(2026, 12, 19),
        })
        .unwrap();
    let result = SipPostingEngine::new(repository.clone())
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(result.counts.applied, 1);
    assert_eq!(
        batch_row(&db.pool, user_id, "stop", day).status,
        SipBatchStatus::Applied
    );
    assert_eq!(holding(&repository, user_id, "940107").account_watermark, 1);
    assert_eq!(
        repository
            .plan_snapshot(user_id, "stop")
            .unwrap()
            .plan
            .status_on(date(2026, 12, 19)),
        SipPlanStatus::Stopped
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_idem_08_manual_change_conflict_releases_then_retries_with_new_baseline() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940108"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "manual", "940108", day, "100", "0");
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940108", day, "2", now).await;
    let claimed = repository
        .claim_job(&SipClaimSpecificJobCommand {
            key: SipJobKey {
                user_id,
                plan_id: "manual".to_string(),
                effective_date: day,
            },
            worker_id: "worker-a".to_string(),
            now,
            lease_ttl_seconds: 60,
        })
        .unwrap()
        .unwrap();
    repository
        .set_manual_holding(&SetSipHoldingCommand {
            user_id,
            fund_code: "940108".to_string(),
            shares: dec("10"),
            cost_basis: Some(dec("10")),
            submitted_watermark: 0,
        })
        .unwrap();
    let engine = SipPostingEngine::new(repository.clone());
    let run_options = options("worker-a", now, 60);
    let conflict = engine
        .finish_claimed_candidate(&report.candidates[0], &claimed, &run_options, None)
        .unwrap();
    assert!(matches!(
        conflict,
        SipCandidatePostingOutcome::RetryScheduled { .. }
    ));
    let retry_job = job(&repository, user_id, "manual", day);
    assert_eq!(retry_job.state, SipJobState::RetryScheduled);
    assert_eq!(
        retry_job.reason,
        Some(crate::sip_job::SipJobReason::ManualHoldingConflict)
    );
    assert_eq!(
        holding(&repository, user_id, "940108").projection.shares,
        dec("10")
    );
    let retry_now = retry_job.next_attempt_at.unwrap();
    let retried = engine
        .post_scan_report(&report, &options("worker-b", retry_now, 60))
        .unwrap();
    assert_eq!(retried.counts.applied, 1);
    let snapshot = holding(&repository, user_id, "940108");
    assert_eq!(snapshot.projection.shares, dec("60"));
    assert_eq!(snapshot.projection.cost_basis, Some(dec("110")));
    assert_eq!(snapshot.account_watermark, 1);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn sip_posting_cache_invalidation_warning_is_reported_after_commit() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940110"]);
    let user_id = db.create_user();
    let repository = SipRepository::with_cache(db.pool.clone(), Arc::new(FailingCache));
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "cache", "940110", day, "100", "0");
    let now = now_after_confirmation(day);
    let report = scan_static(&db, "940110", day, "2", now).await;
    let result = SipPostingEngine::new(repository.clone())
        .post_scan_report(&report, &options("worker-a", now, 60))
        .unwrap();
    assert_eq!(result.counts.applied, 1);
    assert_eq!(result.counts.cache_warnings, 1);
    match &result.outcomes[0].outcome {
        SipCandidatePostingOutcome::Completed { cache_warning, .. } => {
            assert_eq!(cache_warning.as_deref(), Some("fixture cache unavailable"));
        }
        other => panic!("unexpected outcome {other:?}"),
    }
    let snapshot = holding(&repository, user_id, "940110");
    assert_eq!(snapshot.projection.shares, dec("50"));
    assert_eq!(snapshot.account_watermark, 1);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_idem_05_nav_wait_then_recovery_posts_once() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["940105"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    create_plan(&repository, user_id, "wait", "940105", day, "100", "0");
    let available = Arc::new(AtomicBool::new(false));
    let source_available = available.clone();
    let (source, _) = ScriptedSource::new(move |request, _| {
        if source_available.load(Ordering::SeqCst) {
            series(&request.fund_code, vec![nav(day, "2")])
        } else {
            series(&request.fund_code, vec![nav(date(2026, 12, 17), "1.9")])
        }
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let t0 = now_after_confirmation(day);
    let scanner = db.scanner(source.clone(), calendar.clone(), policy.clone());
    let waiting_report = scanner.scan_once(t0).await.unwrap();
    assert_eq!(waiting_report.counts.waiting_for_nav, 1);
    let engine = SipPostingEngine::new(repository.clone());
    let unchanged = engine
        .post_scan_report(&waiting_report, &options("worker-a", t0, 60))
        .unwrap();
    assert_eq!(unchanged.counts.candidates_considered, 0);
    assert_eq!(
        holding(&repository, user_id, "940105").projection.shares,
        Decimal::ZERO
    );
    let waiting_job = job(&repository, user_id, "wait", day);
    let retry_at = waiting_job.next_attempt_at.unwrap();
    available.store(true, Ordering::SeqCst);
    let ready_report = db
        .scanner(source, calendar, policy)
        .scan_once(retry_at)
        .await
        .unwrap();
    assert_eq!(ready_report.counts.nav_available, 1);
    let applied = engine
        .post_scan_report(&ready_report, &options("worker-a", retry_at, 60))
        .unwrap();
    assert_eq!(applied.counts.applied, 1);
    assert_eq!(
        holding(&repository, user_id, "940105").projection.shares,
        dec("50")
    );
    assert_eq!(
        batch_row(&db.pool, user_id, "wait", day).status,
        SipBatchStatus::Applied
    );
}
