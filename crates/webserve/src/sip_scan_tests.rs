#![allow(clippy::await_holding_lock)]

use super::*;
use crate::sip_job::{SipJobKey, SipJobReason, SipJobState};
use crate::sip_nav_store::MySqlSipNavStore;
use crate::sip_repo::{
    ApplySipPostingCommand, ChangeSipPlanStatusCommand, CreateSipPlanCommand, ReviseSipPlanCommand,
    SipPlanSnapshot,
};
use crate::sip_store::{ensure_schema, SIP_DB_TEST_LOCK};
use chrono::{Datelike, FixedOffset, NaiveDate, TimeZone};
use funddesk_core::model::Nav;
use funddesk_core::sip::{
    SipBatchKey, SipBatchPosting, SipCalendar, SipFrequency, SipPlanStatus, SipPlanVersion,
    SipSchedule,
};
use funddesk_service::sip_nav::{
    SipCalendarCacheRecord, SipCalendarSource, SipCalendarSourceRequest, SipCalendarSourceSeries,
    SipExternalFailure, SipNavSource, SipNavSourceError, SipNavSourceFuture, SipNavSourceRequest,
    SipNavSourceSeries, SipOfficialNavService,
};
use mysql::prelude::Queryable;
use mysql::{Pool, PooledConn};
use rust_decimal::Decimal;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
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

    fn set(&self, calendar: SipCalendar) {
        *self.calendar.lock().unwrap() = calendar;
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
        let phone = format!("197{:08}", Uuid::new_v4().as_u128() % 100_000_000);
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

    fn expire_calendar_cache(&self, fund_code: &str) {
        let mut connection = self.pool.get_conn().unwrap();
        connection
            .exec_drop(
                "UPDATE sip_fund_calendar_cache SET expires_at = '2000-01-01 00:00:00' \
                 WHERE fund_code = ?",
                (fund_code,),
            )
            .unwrap();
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

fn now_shanghai(day: NaiveDate, hour: u32, minute: u32) -> DateTime<Utc> {
    FixedOffset::east_opt(8 * 3600)
        .unwrap()
        .with_ymd_and_hms(day.year(), day.month(), day.day(), hour, minute, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn waiting_job_with_legacy_long_backoff_is_probed_again() {
    let now = now_on(date(2026, 12, 22));
    let job = SipJobSnapshot {
        key: SipJobKey {
            user_id: 1,
            plan_id: "legacy-backoff".to_string(),
            effective_date: date(2026, 12, 22),
        },
        state: SipJobState::Waiting,
        reason: Some(SipJobReason::WaitingForNav),
        attempts: 0,
        lease_owner: None,
        lease_token: 0,
        lease_expires_at: None,
        next_attempt_at: Some(now + ChronoDuration::minutes(1280)),
        completed_at: None,
    };
    assert!(job_is_due(&job, now));
    assert!(job_is_due(&job, now + ChronoDuration::minutes(1)));
    assert!(!job_is_due(
        &SipJobSnapshot {
            next_attempt_at: Some(now + ChronoDuration::minutes(60)),
            ..job.clone()
        },
        now
    ));
    assert!(job_is_due(
        &SipJobSnapshot {
            next_attempt_at: Some(now + ChronoDuration::seconds(3601)),
            ..job.clone()
        },
        now
    ));
    assert!(job_is_due(
        &SipJobSnapshot {
            next_attempt_at: Some(now),
            ..job.clone()
        },
        now
    ));
    assert!(!job_is_due(
        &SipJobSnapshot {
            state: SipJobState::RetryScheduled,
            next_attempt_at: Some(now + ChronoDuration::minutes(1280)),
            ..job
        },
        now
    ));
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

fn create_daily_plan_ending(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    start: NaiveDate,
    end: NaiveDate,
    amount: &str,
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
                    end_date: Some(end),
                },
                dec(amount),
                Decimal::ZERO,
            )
            .unwrap(),
        })
        .unwrap()
        .value
}

fn create_daily_plan(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    start: NaiveDate,
    amount: &str,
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
                    end_date: None,
                },
                dec(amount),
                Decimal::ZERO,
            )
            .unwrap(),
        })
        .unwrap()
        .value
}

fn revise_plan(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    expected_revision: u64,
    version: SipPlanVersion,
) -> SipPlanSnapshot {
    repository
        .revise_plan(&ReviseSipPlanCommand {
            user_id,
            plan_id: plan_id.to_string(),
            expected_revision,
            new_version: version,
        })
        .unwrap()
        .value
}

fn change_status(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    expected_revision: u64,
    status: SipPlanStatus,
    effective_from: NaiveDate,
) -> SipPlanSnapshot {
    repository
        .change_status(&ChangeSipPlanStatusCommand {
            user_id,
            plan_id: plan_id.to_string(),
            expected_revision,
            status,
            effective_from,
        })
        .unwrap()
        .value
}

fn apply_batch(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    day: NaiveDate,
    amount: &str,
) {
    repository
        .apply_posting(&ApplySipPostingCommand {
            user_id,
            key: SipBatchKey {
                plan_id: plan_id.to_string(),
                effective_date: day,
            },
            posting: SipBatchPosting::calculate(day, day, dec("1"), dec(amount), Decimal::ZERO)
                .unwrap(),
        })
        .unwrap();
}

#[derive(Debug)]
struct BatchRow {
    status: String,
    plan_version: u64,
    calendar_version: u64,
    scheduled_dates: Vec<String>,
    planned_amount: Decimal,
    sequence: Option<u64>,
    nav_date: Option<String>,
}

type BatchRowTuple = (
    String,
    u64,
    u64,
    String,
    String,
    Option<u64>,
    Option<String>,
);

fn load_batch(
    pool: &Pool,
    user_id: u64,
    plan_id: &str,
    effective_date: NaiveDate,
) -> Option<BatchRow> {
    let mut connection = pool.get_conn().unwrap();
    let row: Option<BatchRowTuple> = connection
        .exec_first(
            "SELECT status, plan_version, calendar_version, scheduled_dates_json, \
                 CAST(planned_amount AS CHAR), sequence, \
                 DATE_FORMAT(nav_date, '%Y-%m-%d') \
                 FROM sip_batches WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
            (
                user_id,
                plan_id,
                effective_date.format("%Y-%m-%d").to_string(),
            ),
        )
        .unwrap();
    row.map(
        |(
            status,
            plan_version,
            calendar_version,
            scheduled_dates,
            planned_amount,
            sequence,
            nav_date,
        )| BatchRow {
            status,
            plan_version,
            calendar_version,
            scheduled_dates: serde_json::from_str(&scheduled_dates).unwrap(),
            planned_amount: Decimal::from_str(&planned_amount).unwrap(),
            sequence,
            nav_date,
        },
    )
}

fn batch_count(pool: &Pool, user_id: u64) -> usize {
    let mut connection = pool.get_conn().unwrap();
    connection
        .exec_first::<u64, _, _>(
            "SELECT COUNT(*) FROM sip_batches WHERE user_id = ?",
            (user_id,),
        )
        .unwrap()
        .unwrap() as usize
}

fn job_snapshot(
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

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sch_09_cross_plan_occurrences_stay_separate_and_account_isolated() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["920001", "920002"]);
    let user_a = db.create_user();
    let user_b = db.create_user();
    let repository = db.repository();
    let effective = date(2026, 12, 21);
    create_daily_plan_ending(
        &repository,
        user_a,
        "plan-a",
        "920001",
        date(2026, 12, 19),
        date(2026, 12, 21),
        "100",
    );
    create_daily_plan_ending(
        &repository,
        user_a,
        "plan-b",
        "920002",
        date(2026, 12, 19),
        date(2026, 12, 21),
        "200",
    );
    create_daily_plan_ending(
        &repository,
        user_b,
        "plan-a",
        "920001",
        date(2026, 12, 19),
        date(2026, 12, 21),
        "300",
    );
    let (source, calls) = ScriptedSource::new(move |request, _| {
        series(&request.fund_code, vec![nav(effective, "1.5")])
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    // 12-21 批次的确认日为 12-22，15:00 后才允许查净值并置 Ready。
    let scan_time = now_shanghai(date(2026, 12, 22), 16, 30);
    let report = db
        .scanner(source, calendar, policy)
        .scan_once(scan_time)
        .await
        .unwrap();

    assert_eq!(report.as_of_date, date(2026, 12, 22));
    assert_eq!(report.counts.accounts_scanned, 2);
    assert_eq!(report.counts.plans_scanned, 3);
    assert_eq!(report.counts.batches_created, 3);
    assert_eq!(report.counts.nav_available, 3);
    assert!(report.issues.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    for (user_id, plan_id) in [(user_a, "plan-a"), (user_a, "plan-b"), (user_b, "plan-a")] {
        let batch = load_batch(&db.pool, user_id, plan_id, effective).unwrap();
        assert_eq!(batch.status, "pending");
        assert_eq!(
            batch.scheduled_dates,
            vec!["2026-12-19", "2026-12-20", "2026-12-21"]
        );
    }
    assert_eq!(batch_count(&db.pool, user_a), 2);
    assert_eq!(batch_count(&db.pool, user_b), 1);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sch_10_revision_only_changes_unscanned_future_occurrences() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["930001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan(
        &repository,
        user_id,
        "revise-plan",
        "930001",
        date(2026, 12, 18),
        "100",
    );
    let (source, _) = ScriptedSource::new(|request, _| {
        series(
            &request.fund_code,
            vec![
                nav(date(2026, 12, 18), "1"),
                nav(date(2026, 12, 21), "1"),
                nav(date(2026, 12, 25), "1"),
            ],
        )
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let scanner = db.scanner(source, calendar, policy);

    scanner.scan_once(now_on(date(2026, 12, 18))).await.unwrap();
    apply_batch(
        &repository,
        user_id,
        "revise-plan",
        date(2026, 12, 18),
        "100",
    );
    scanner.scan_once(now_on(date(2026, 12, 21))).await.unwrap();
    apply_batch(
        &repository,
        user_id,
        "revise-plan",
        date(2026, 12, 21),
        "100",
    );

    let snapshot = repository.plan_snapshot(user_id, "revise-plan").unwrap();
    let revised = revise_plan(
        &repository,
        user_id,
        "revise-plan",
        snapshot.revision,
        SipPlanVersion::new(
            2,
            date(2026, 12, 22),
            SipSchedule {
                frequency: SipFrequency::Monthly { day: 25 },
                start_date: date(2026, 12, 18),
                end_date: None,
            },
            dec("200"),
            Decimal::ZERO,
        )
        .unwrap(),
    );
    assert_eq!(revised.revision, snapshot.revision + 1);

    let report = scanner.scan_once(now_on(date(2026, 12, 25))).await.unwrap();
    assert_eq!(report.counts.batches_created, 1);
    for day in [date(2026, 12, 18), date(2026, 12, 21)] {
        let batch = load_batch(&db.pool, user_id, "revise-plan", day).unwrap();
        assert_eq!(batch.status, "applied");
        assert_eq!(batch.plan_version, 1);
        assert_eq!(batch.planned_amount, dec("100"));
    }
    let future = load_batch(&db.pool, user_id, "revise-plan", date(2026, 12, 25)).unwrap();
    assert_eq!(future.status, "pending");
    assert_eq!(future.plan_version, 2);
    assert_eq!(future.planned_amount, dec("200"));
    assert_eq!(future.scheduled_dates, vec!["2026-12-25"]);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sch_11_pause_resume_and_stop_keep_scanned_window_and_pending_batches() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["931001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan(
        &repository,
        user_id,
        "lifecycle",
        "931001",
        date(2026, 12, 18),
        "100",
    );
    let (source, _) = ScriptedSource::new(|request, _| {
        series(
            &request.fund_code,
            vec![nav(date(2026, 12, 18), "1"), nav(date(2026, 12, 22), "1")],
        )
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let scanner = db.scanner(source, calendar, policy);

    scanner.scan_once(now_on(date(2026, 12, 18))).await.unwrap();
    let paused = change_status(
        &repository,
        user_id,
        "lifecycle",
        1,
        SipPlanStatus::Paused,
        date(2026, 12, 19),
    );
    let paused_scan = scanner.scan_once(now_on(date(2026, 12, 21))).await.unwrap();
    assert_eq!(paused_scan.counts.batches_created, 0);
    assert_eq!(
        repository
            .plan_snapshot(user_id, "lifecycle")
            .unwrap()
            .schedule_scanned_through,
        Some(date(2026, 12, 21))
    );

    change_status(
        &repository,
        user_id,
        "lifecycle",
        paused.revision,
        SipPlanStatus::Active,
        date(2026, 12, 20),
    );
    let no_backfill = scanner.scan_once(now_on(date(2026, 12, 21))).await.unwrap();
    assert_eq!(no_backfill.counts.plans_scanned, 0);
    assert_eq!(batch_count(&db.pool, user_id), 1);

    let resumed = scanner.scan_once(now_on(date(2026, 12, 22))).await.unwrap();
    assert_eq!(resumed.counts.batches_created, 1);
    assert!(load_batch(&db.pool, user_id, "lifecycle", date(2026, 12, 22)).is_some());
    assert!(load_batch(&db.pool, user_id, "lifecycle", date(2026, 12, 20)).is_none());
    assert!(load_batch(&db.pool, user_id, "lifecycle", date(2026, 12, 21)).is_none());

    change_status(
        &repository,
        user_id,
        "lifecycle",
        3,
        SipPlanStatus::Stopped,
        date(2026, 12, 23),
    );
    let stopped_scan = scanner.scan_once(now_on(date(2026, 12, 23))).await.unwrap();
    assert_eq!(stopped_scan.counts.batches_created, 0);
    assert_eq!(
        load_batch(&db.pool, user_id, "lifecycle", date(2026, 12, 18))
            .unwrap()
            .status,
        "pending"
    );
    assert_eq!(
        load_batch(&db.pool, user_id, "lifecycle", date(2026, 12, 22))
            .unwrap()
            .status,
        "pending"
    );
    assert_eq!(
        repository
            .plan_snapshot(user_id, "lifecycle")
            .unwrap()
            .schedule_scanned_through,
        Some(date(2026, 12, 23))
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sch_12_calendar_revision_keeps_closed_batches_and_maps_unscanned_dates_once() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["932001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan(
        &repository,
        user_id,
        "calendar-plan",
        "932001",
        date(2026, 12, 18),
        "100",
    );
    let (source, _) = ScriptedSource::new(|request, _| {
        series(
            &request.fund_code,
            vec![
                nav(date(2026, 12, 18), "1"),
                nav(date(2026, 12, 21), "1"),
                nav(date(2026, 12, 22), "1"),
            ],
        )
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let scanner = db.scanner(source, calendar.clone(), policy);

    scanner.scan_once(now_on(date(2026, 12, 18))).await.unwrap();
    apply_batch(
        &repository,
        user_id,
        "calendar-plan",
        date(2026, 12, 18),
        "100",
    );
    scanner.scan_once(now_on(date(2026, 12, 21))).await.unwrap();

    let mut revised = SipCalendar::standard(2);
    revised.closed_dates.insert(date(2026, 12, 21));
    calendar.set(revised);
    db.expire_calendar_cache("932001");

    let same_day = scanner.scan_once(now_on(date(2026, 12, 21))).await.unwrap();
    assert_eq!(same_day.counts.batches_created, 0);
    let next_day = scanner.scan_once(now_on(date(2026, 12, 22))).await.unwrap();
    assert_eq!(next_day.counts.batches_created, 1);
    assert_eq!(batch_count(&db.pool, user_id), 3);

    let completed = load_batch(&db.pool, user_id, "calendar-plan", date(2026, 12, 18)).unwrap();
    assert_eq!(completed.status, "applied");
    assert_eq!(completed.calendar_version, 1);
    let pending_v1 = load_batch(&db.pool, user_id, "calendar-plan", date(2026, 12, 21)).unwrap();
    assert_eq!(pending_v1.status, "pending");
    assert_eq!(pending_v1.calendar_version, 1);
    assert_eq!(
        pending_v1.scheduled_dates,
        vec!["2026-12-19", "2026-12-20", "2026-12-21"]
    );
    let pending_v2 = load_batch(&db.pool, user_id, "calendar-plan", date(2026, 12, 22)).unwrap();
    assert_eq!(pending_v2.status, "pending");
    assert_eq!(pending_v2.calendar_version, 2);
    assert_eq!(pending_v2.scheduled_dates, vec!["2026-12-22"]);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_nav_04_qdii_wait_backoff_survives_restart_without_terminal_batch_state() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["925001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "qdii",
        "925001",
        date(2026, 12, 18),
        date(2026, 12, 18),
        "100",
    );
    let available = Arc::new(AtomicBool::new(false));
    let available_for_source = available.clone();
    let (source, calls) = ScriptedSource::new(move |request, _| {
        if available_for_source.load(Ordering::SeqCst) {
            series(&request.fund_code, vec![nav(date(2026, 12, 18), "1.234")])
        } else {
            series(&request.fund_code, vec![nav(date(2026, 12, 17), "1.223")])
        }
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|code: &str| code == "925001");
    // 12-18 周五的 QDII 份额按 T+2 在 12-22 周二 15:00 后才可入账。
    let t0 = now_shanghai(date(2026, 12, 22), 16, 0);
    let first = db
        .scanner(source.clone(), calendar.clone(), policy.clone())
        .scan_once(t0)
        .await
        .unwrap();
    assert_eq!(first.counts.waiting_for_nav, 1);
    assert_eq!(first.counts.nav_available, 0);
    let job = job_snapshot(&repository, user_id, "qdii", date(2026, 12, 18));
    assert_eq!(job.state, SipJobState::Waiting);
    assert_eq!(job.reason, Some(SipJobReason::WaitingForNav));
    let next_check = job.next_attempt_at.unwrap();
    assert!(next_check >= t0 + ChronoDuration::seconds(1800));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let early = db
        .scanner(source.clone(), calendar.clone(), policy.clone())
        .scan_once(next_check - ChronoDuration::seconds(60))
        .await
        .unwrap();
    assert_eq!(early.counts.waiting_for_nav, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    available.store(true, Ordering::SeqCst);
    let recovered = db
        .scanner(source, calendar, policy)
        .scan_once(next_check)
        .await
        .unwrap();
    assert_eq!(recovered.counts.nav_available, 1);
    let batch = load_batch(&db.pool, user_id, "qdii", date(2026, 12, 18)).unwrap();
    assert_eq!(batch.status, "pending");
    assert_eq!(batch.sequence, None);
    assert_eq!(batch.nav_date, None);
    let job = job_snapshot(&repository, user_id, "qdii", date(2026, 12, 18));
    assert_eq!(job.state, SipJobState::Ready);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_nav_05_weekend_and_fund_holiday_defer_without_requesting_invalid_nav() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["926001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "holiday",
        "926001",
        date(2026, 12, 19),
        date(2026, 12, 22),
        "100",
    );
    let (source, calls) = ScriptedSource::new(|request, _| {
        series(&request.fund_code, vec![nav(date(2026, 12, 22), "1.111")])
    });
    let mut calendar_value = SipCalendar::standard(1);
    calendar_value.closed_dates.insert(date(2026, 12, 21));
    let calendar = Arc::new(MutableCalendarSource::new(calendar_value));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let scanner = db.scanner(source, calendar, policy);

    let deferred = scanner.scan_once(now_on(date(2026, 12, 21))).await.unwrap();
    assert_eq!(deferred.counts.batches_created, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        repository
            .plan_snapshot(user_id, "holiday")
            .unwrap()
            .schedule_scanned_through,
        Some(date(2026, 12, 18))
    );

    let executed = scanner.scan_once(now_on(date(2026, 12, 22))).await.unwrap();
    assert_eq!(executed.counts.batches_created, 1);
    assert_eq!(executed.counts.waiting_for_confirmation, 1);
    assert_eq!(executed.counts.nav_available, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let confirmed = scanner
        .scan_once(now_shanghai(date(2026, 12, 23), 16, 0))
        .await
        .unwrap();
    assert_eq!(confirmed.counts.nav_available, 1);
    assert_eq!(confirmed.counts.waiting_for_confirmation, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let batch = load_batch(&db.pool, user_id, "holiday", date(2026, 12, 22)).unwrap();
    assert_eq!(
        batch.scheduled_dates,
        vec!["2026-12-19", "2026-12-20", "2026-12-21", "2026-12-22"]
    );
    assert_eq!(batch.status, "pending");
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_nav_06_retryable_source_failures_back_off_and_never_fail_the_batch() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["927001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "retry",
        "927001",
        date(2026, 12, 18),
        date(2026, 12, 18),
        "100",
    );
    let phase = Arc::new(AtomicUsize::new(0));
    let source_phase = phase.clone();
    let (source, calls) =
        ScriptedSource::new(
            move |request, _| match source_phase.load(Ordering::SeqCst) {
                0 => Err(SipNavSourceError::Retryable {
                    kind: SipExternalFailure::ServerError,
                    retry_after_seconds: Some(90),
                    message: "fixture 5xx".to_string(),
                }),
                1 => Err(SipNavSourceError::Retryable {
                    kind: SipExternalFailure::RateLimited,
                    retry_after_seconds: Some(120),
                    message: "fixture 429".to_string(),
                }),
                2 => Err(SipNavSourceError::Retryable {
                    kind: SipExternalFailure::Timeout,
                    retry_after_seconds: Some(180),
                    message: "fixture timeout".to_string(),
                }),
                _ => series(&request.fund_code, vec![nav(date(2026, 12, 18), "1.222")]),
            },
        );
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let t0 = now_shanghai(date(2026, 12, 21), 16, 0);

    let first = db
        .scanner(source.clone(), calendar.clone(), policy.clone())
        .scan_once(t0)
        .await
        .unwrap();
    assert_eq!(first.counts.retry_scheduled, 1);
    let mut job = job_snapshot(&repository, user_id, "retry", date(2026, 12, 18));
    assert_eq!(job.state, SipJobState::RetryScheduled);
    assert_eq!(job.reason, Some(SipJobReason::RetryableExternal));
    let mut next_at = job.next_attempt_at.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let early = db
        .scanner(source.clone(), calendar.clone(), policy.clone())
        .scan_once(next_at - ChronoDuration::seconds(30))
        .await
        .unwrap();
    assert_eq!(early.counts.retry_scheduled, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    for next_phase in [1, 2] {
        phase.store(next_phase, Ordering::SeqCst);
        let report = db
            .scanner(source.clone(), calendar.clone(), policy.clone())
            .scan_once(next_at)
            .await
            .unwrap();
        assert_eq!(report.counts.retry_scheduled, 1);
        job = job_snapshot(&repository, user_id, "retry", date(2026, 12, 18));
        assert_eq!(job.state, SipJobState::RetryScheduled);
        next_at = job.next_attempt_at.unwrap();
    }
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    phase.store(3, Ordering::SeqCst);
    let recovered = db
        .scanner(source, calendar, policy)
        .scan_once(next_at)
        .await
        .unwrap();
    assert_eq!(recovered.counts.nav_available, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    let batch = load_batch(&db.pool, user_id, "retry", date(2026, 12, 18)).unwrap();
    assert_eq!(batch.status, "pending");
    assert_eq!(batch.sequence, None);
    job = job_snapshot(&repository, user_id, "retry", date(2026, 12, 18));
    assert_eq!(job.state, SipJobState::Ready);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_nav_07_same_fund_requests_batch_once_and_restart_reuses_archive() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["928001"]);
    let user_a = db.create_user();
    let user_b = db.create_user();
    let repository = db.repository();
    for (user_id, plan_id) in [(user_a, "a"), (user_b, "b")] {
        create_daily_plan_ending(
            &repository,
            user_id,
            plan_id,
            "928001",
            date(2026, 12, 18),
            date(2026, 12, 18),
            "100",
        );
    }
    let (source, calls) = ScriptedSource::new(|request, _| {
        series(&request.fund_code, vec![nav(date(2026, 12, 18), "1.333")])
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let now = now_shanghai(date(2026, 12, 21), 16, 0);
    let first = db
        .scanner(source.clone(), calendar.clone(), policy.clone())
        .scan_once(now)
        .await
        .unwrap();
    assert_eq!(first.counts.nav_available, 2);
    assert_eq!(first.candidates.len(), 2);
    assert!(first
        .candidates
        .iter()
        .all(|candidate| !candidate.archive_hit && candidate.batch_created_by_scan));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let second = db
        .scanner(source, calendar, policy)
        .scan_once(now)
        .await
        .unwrap();
    assert_eq!(second.counts.nav_available, 2);
    assert_eq!(second.counts.idempotent_hits, 2);
    assert_eq!(second.candidates.len(), 2);
    assert!(second
        .candidates
        .iter()
        .all(|candidate| candidate.archive_hit && !candidate.batch_created_by_scan));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(batch_count(&db.pool, user_a), 1);
    assert_eq!(batch_count(&db.pool, user_b), 1);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_nav_09_archive_hit_wakes_sleeping_batch_before_backoff_due() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["930001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "archive-wake",
        "930001",
        date(2026, 12, 21),
        date(2026, 12, 21),
        "100",
    );
    let phase = Arc::new(AtomicUsize::new(0));
    let source_phase = phase.clone();
    let (source, calls) = ScriptedSource::new(move |request, _| {
        if source_phase.load(Ordering::SeqCst) == 0 {
            series(&request.fund_code, vec![nav(date(2026, 12, 18), "1.100")])
        } else {
            series(
                &request.fund_code,
                vec![
                    nav(date(2026, 12, 18), "1.100"),
                    nav(date(2026, 12, 21), "1.200"),
                ],
            )
        }
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let t0 = now_shanghai(date(2026, 12, 22), 16, 0);
    let scanner = db.scanner(source.clone(), calendar.clone(), policy.clone());

    let first = scanner.scan_once(t0).await.unwrap();
    assert_eq!(first.counts.waiting_for_nav, 1);
    assert_eq!(first.counts.nav_available, 0);
    let job = job_snapshot(&repository, user_id, "archive-wake", date(2026, 12, 21));
    let next_check = job.next_attempt_at.unwrap();
    assert!(next_check >= t0 + ChronoDuration::seconds(300));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    phase.store(1, Ordering::SeqCst);
    let archived = scanner
        .nav
        .lookup_unit_nav(
            SipNavLookupRequest {
                request_id: "other-request".to_string(),
                fund_code: "930001".to_string(),
                effective_date: date(2026, 12, 21),
                cross_border: false,
            },
            next_check,
        )
        .await;
    assert!(matches!(
        archived,
        SipNavLookupOutcome::Available {
            archive_hit: false,
            ..
        }
    ));

    let woken_at = next_check + ChronoDuration::seconds(1);
    let woken = scanner.scan_once(woken_at).await.unwrap();
    assert_eq!(woken.counts.nav_available, 1);
    assert_eq!(woken.counts.waiting_for_nav, 0);
    assert_eq!(woken.candidates.len(), 1);
    assert!(woken.candidates[0].archive_hit);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let woken_job = job_snapshot(&repository, user_id, "archive-wake", date(2026, 12, 21));
    assert_eq!(woken_job.state, SipJobState::Ready);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_nav_10_due_batch_fetch_wakes_sleeping_batch_of_same_fund() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["930002"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "same-scan",
        "930002",
        date(2026, 12, 21),
        date(2026, 12, 22),
        "100",
    );
    let phase = Arc::new(AtomicUsize::new(0));
    let source_phase = phase.clone();
    let (source, calls) = ScriptedSource::new(move |request, _| {
        if source_phase.load(Ordering::SeqCst) == 0 {
            series(&request.fund_code, vec![nav(date(2026, 12, 18), "1.100")])
        } else {
            series(
                &request.fund_code,
                vec![
                    nav(date(2026, 12, 18), "1.100"),
                    nav(date(2026, 12, 21), "1.200"),
                    nav(date(2026, 12, 22), "1.300"),
                ],
            )
        }
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    // 12-22 15:01 CST：12-21 批次已过确认时点，首次探测未出净值后退避；
    // 12-22 批次尚未到 12-23 15:00 的确认时点，不在本轮请求。
    let t0 = now_shanghai(date(2026, 12, 22), 15, 1);
    let scanner = db.scanner(source.clone(), calendar.clone(), policy.clone());
    let first = scanner.scan_once(t0).await.unwrap();
    assert_eq!(first.counts.batches_created, 2);
    assert_eq!(first.counts.waiting_for_nav, 1);
    assert_eq!(first.counts.waiting_for_confirmation, 1);
    assert_eq!(first.counts.nav_available, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let job = job_snapshot(&repository, user_id, "same-scan", date(2026, 12, 21));
    let next_check = job.next_attempt_at.unwrap();
    assert!(next_check >= t0 + ChronoDuration::seconds(300));

    // 模拟 12-21 批次仍在长退避期（下次探测晚于 12-23 15:01 CST）。
    let mut connection = db.pool.get_conn().unwrap();
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET next_attempt_at = '2026-12-23 07:50:00.000' \
             WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-21'",
            (user_id, "same-scan"),
        )
        .unwrap();

    // 12-23 15:01 CST：12-22 批次到确认时点并抓取归档了 12-21/12-22 净值，
    // 仍在退避中的 12-21 批次应在同一轮扫描内被唤醒。
    phase.store(1, Ordering::SeqCst);
    let t1 = now_shanghai(date(2026, 12, 23), 15, 1);
    let second = scanner.scan_once(t1).await.unwrap();
    assert_eq!(second.counts.batches_created, 0);
    assert_eq!(second.counts.nav_available, 2);
    assert_eq!(second.counts.waiting_for_nav, 0);
    assert_eq!(second.counts.waiting_for_confirmation, 0);
    let mut dates = second
        .candidates
        .iter()
        .map(|candidate| candidate.effective_date)
        .collect::<Vec<_>>();
    dates.sort();
    assert_eq!(dates, vec![date(2026, 12, 21), date(2026, 12, 22)]);
    for candidate in &second.candidates {
        if candidate.effective_date == date(2026, 12, 21) {
            assert!(candidate.archive_hit);
        } else {
            assert!(!candidate.archive_hit);
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let woken_job = job_snapshot(&repository, user_id, "same-scan", date(2026, 12, 21));
    assert_eq!(woken_job.state, SipJobState::Ready);
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn confirmation_gate_blocks_until_next_open_day_after_1500_shanghai_even_with_archive() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["931001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "confirm-gate",
        "931001",
        date(2026, 12, 21),
        date(2026, 12, 21),
        "100",
    );
    let (source, calls) = ScriptedSource::new(|request, _| {
        series(&request.fund_code, vec![nav(date(2026, 12, 21), "1.234")])
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let scanner = db.scanner(source, calendar, policy);

    // 提前让净值进入归档，验证归档命中也不能绕过确认日门控。
    let archived = scanner
        .nav
        .lookup_unit_nav(
            SipNavLookupRequest {
                request_id: "pre-archive".to_string(),
                fund_code: "931001".to_string(),
                effective_date: date(2026, 12, 21),
                cross_border: false,
            },
            now_shanghai(date(2026, 12, 21), 21, 0),
        )
        .await;
    assert!(matches!(
        archived,
        SipNavLookupOutcome::Available {
            archive_hit: false,
            ..
        }
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let before_confirm = scanner
        .scan_once(now_shanghai(date(2026, 12, 21), 22, 0))
        .await
        .unwrap();
    assert_eq!(before_confirm.counts.batches_created, 1);
    assert_eq!(before_confirm.counts.waiting_for_confirmation, 1);
    assert_eq!(before_confirm.counts.waiting_for_nav, 0);
    assert_eq!(before_confirm.counts.nav_available, 0);
    assert!(before_confirm.candidates.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let job = job_snapshot(&repository, user_id, "confirm-gate", date(2026, 12, 21));
    assert_eq!(job.state, SipJobState::Waiting);
    assert_eq!(job.reason, Some(SipJobReason::WaitingForNav));
    assert_eq!(
        job.next_attempt_at,
        Some(
            Utc.with_ymd_and_hms(2026, 12, 22, 7, 0, 0)
                .single()
                .unwrap()
        )
    );
    let batch = load_batch(&db.pool, user_id, "confirm-gate", date(2026, 12, 21)).unwrap();
    assert_eq!(batch.status, "pending");

    let just_before = scanner
        .scan_once(now_shanghai(date(2026, 12, 22), 14, 59))
        .await
        .unwrap();
    assert_eq!(just_before.counts.waiting_for_confirmation, 1);
    assert_eq!(just_before.counts.nav_available, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_ne!(
        job_snapshot(&repository, user_id, "confirm-gate", date(2026, 12, 21)).state,
        SipJobState::Ready
    );

    let at_confirm = scanner
        .scan_once(now_shanghai(date(2026, 12, 22), 15, 0))
        .await
        .unwrap();
    assert_eq!(at_confirm.counts.waiting_for_confirmation, 0);
    assert_eq!(at_confirm.counts.nav_available, 1);
    assert_eq!(at_confirm.counts.idempotent_hits, 1);
    assert_eq!(at_confirm.candidates.len(), 1);
    assert!(at_confirm.candidates[0].archive_hit);
    assert!(!at_confirm.candidates[0].batch_created_by_scan);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        job_snapshot(&repository, user_id, "confirm-gate", date(2026, 12, 21)).state,
        SipJobState::Ready
    );
    let batch = load_batch(&db.pool, user_id, "confirm-gate", date(2026, 12, 21)).unwrap();
    assert_eq!(batch.status, "pending");
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn confirmation_gate_qdii_waits_two_open_days() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["932001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "qdii-gate",
        "932001",
        date(2026, 12, 18),
        date(2026, 12, 18),
        "100",
    );
    let (source, calls) = ScriptedSource::new(|request, _| {
        series(&request.fund_code, vec![nav(date(2026, 12, 18), "1.345")])
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|code: &str| code == "932001");
    let scanner = db.scanner(source, calendar, policy);

    let t_plus_one = scanner
        .scan_once(now_shanghai(date(2026, 12, 21), 16, 0))
        .await
        .unwrap();
    assert_eq!(t_plus_one.counts.batches_created, 1);
    assert_eq!(t_plus_one.counts.waiting_for_confirmation, 1);
    assert_eq!(t_plus_one.counts.nav_available, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let job = job_snapshot(&repository, user_id, "qdii-gate", date(2026, 12, 18));
    assert_eq!(
        job.next_attempt_at,
        Some(
            Utc.with_ymd_and_hms(2026, 12, 22, 7, 0, 0)
                .single()
                .unwrap()
        )
    );

    let t_plus_two = scanner
        .scan_once(now_shanghai(date(2026, 12, 22), 15, 0))
        .await
        .unwrap();
    assert_eq!(t_plus_two.counts.waiting_for_confirmation, 0);
    assert_eq!(t_plus_two.counts.nav_available, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        job_snapshot(&repository, user_id, "qdii-gate", date(2026, 12, 18)).state,
        SipJobState::Ready
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn confirmation_gate_rewrites_legacy_due_waiting_job_without_probing() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["933001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    create_daily_plan_ending(
        &repository,
        user_id,
        "legacy-confirm",
        "933001",
        date(2026, 12, 21),
        date(2026, 12, 21),
        "100",
    );
    let (source, calls) = ScriptedSource::new(|request, _| {
        series(&request.fund_code, vec![nav(date(2026, 12, 21), "1.456")])
    });
    let calendar = Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let scanner = db.scanner(source, calendar, policy);
    scanner
        .scan_once(now_shanghai(date(2026, 12, 21), 22, 0))
        .await
        .unwrap();

    let mut connection = db.pool.get_conn().unwrap();
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET state = 'waiting', reason = 'waiting_for_nav', \
             next_attempt_at = '2026-12-21 13:00:00.000' \
             WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-21'",
            (user_id, "legacy-confirm"),
        )
        .unwrap();

    let retry = scanner
        .scan_once(now_shanghai(date(2026, 12, 21), 22, 5))
        .await
        .unwrap();
    assert_eq!(retry.counts.waiting_for_confirmation, 1);
    assert_eq!(retry.counts.nav_available, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let job = job_snapshot(&repository, user_id, "legacy-confirm", date(2026, 12, 21));
    assert_eq!(
        job.next_attempt_at,
        Some(
            Utc.with_ymd_and_hms(2026, 12, 22, 7, 0, 0)
                .single()
                .unwrap()
        )
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn sip_scan_failure_rolls_back_batches_jobs_and_cursor_before_retry() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["929001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let snapshot = create_daily_plan(
        &repository,
        user_id,
        "rollback",
        "929001",
        date(2026, 12, 17),
        "100",
    );
    let as_of = date(2026, 12, 18);
    let now = now_on(as_of);
    let calendar = SipCalendarCacheRecord {
        fund_code: "929001".to_string(),
        calendar: SipCalendar::standard(1),
        source_name: "fixture-calendar".to_string(),
        valid_from: Some(date(2026, 1, 1)),
        valid_through: Some(date(2026, 12, 31)),
        fetched_at: now,
        expires_at: None,
    };
    let step = build_plan_scan_step(&snapshot, &calendar, as_of).unwrap();
    assert_eq!(step.occurrences.len(), 2);
    let command = MaterializeSipScanCommand {
        user_id,
        plan_id: "rollback".to_string(),
        expected_revision: snapshot.revision,
        expected_confirmed_through: snapshot.confirmed_through,
        expected_schedule_scanned_through: snapshot.schedule_scanned_through,
        new_schedule_scanned_through: step.new_cursor,
        occurrences: step.occurrences,
    };

    assert!(matches!(
        repository.materialize_scan_failing_before_commit(&command),
        Err(SipRepoError::InjectedScanFault)
    ));
    assert_eq!(batch_count(&db.pool, user_id), 0);
    let unchanged = repository.plan_snapshot(user_id, "rollback").unwrap();
    assert_eq!(unchanged.schedule_scanned_through, None);
    assert_eq!(unchanged.confirmed_through, None);

    let written = repository.materialize_scan(&command).unwrap().value;
    assert_eq!(written.batch_results.len(), 2);
    assert!(written.batch_results.iter().all(|result| result.created));
    assert_eq!(batch_count(&db.pool, user_id), 2);
    assert_eq!(
        repository
            .plan_snapshot(user_id, "rollback")
            .unwrap()
            .schedule_scanned_through,
        Some(as_of)
    );
    assert!(matches!(
        repository.materialize_scan_failing_before_commit(&command),
        Err(SipRepoError::ScanStateConflict { .. })
    ));
}
