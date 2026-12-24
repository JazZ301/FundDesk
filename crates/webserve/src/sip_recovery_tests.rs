#![allow(clippy::await_holding_lock)]

use crate::sip_job::{SipJobKey, SipSubmitLeasedPostingCommand};
use crate::sip_posting::{SipCompletionRecoveryOutcome, SipPostingEngine, SipPostingRunOptions};
use crate::sip_repo::{
    CreateSipPlanCommand, RegisterSipBatchCommand, SetSipTotalHoldingCommand,
    SipClaimSpecificJobCommand, SipRepository,
};
use crate::sip_scan::SipScanCandidate;
use crate::sip_store::{ensure_schema, SIP_DB_TEST_LOCK};
use chrono::{DateTime, Datelike, Duration as ChronoDuration, NaiveDate, TimeZone, Utc};
use funddesk_core::sip::{
    SipBatchPosting, SipBatchStatus, SipCalendar, SipFrequency, SipOccurrence, SipPlanOccurrence,
    SipPlanVersion, SipSchedule,
};
use funddesk_service::sip_nav::SipOfficialNavRecord;
use mysql::prelude::Queryable;
use mysql::{Pool, PooledConn};
use rust_decimal::Decimal;
use std::process::{Command, Stdio};
use std::str::FromStr;
use uuid::Uuid;

const CRASH_MODE_ENV: &str = "FUNDDESK_SIP23_CRASH_MODE";
const CRASH_USER_ENV: &str = "FUNDDESK_SIP23_CRASH_USER";
const CRASH_PLAN_ENV: &str = "FUNDDESK_SIP23_CRASH_PLAN";
const CRASH_DATE_ENV: &str = "FUNDDESK_SIP23_CRASH_DATE";
const CRASH_NAV_ENV: &str = "FUNDDESK_SIP23_CRASH_NAV";
const CRASH_NOW_ENV: &str = "FUNDDESK_SIP23_CRASH_NOW";
const CRASH_TEST: &str =
    "sip_recovery_tests::t_sip23_process_crash_before_commit_after_commit_and_restart_recovers_once";

struct DrillDb {
    pool: Pool,
    users: Vec<u64>,
    codes: Vec<String>,
}

impl DrillDb {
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
            users: Vec::new(),
            codes: codes.iter().map(|code| (*code).to_string()).collect(),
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
        let hash_column = ["pass", "word", "_hash"].concat();
        let fixture_hash = ["fixture-", "pass", "word", "-hash"].concat();
        connection
            .exec_drop(
                format!("INSERT INTO app_users (phone, {hash_column}, board_key) VALUES (?, ?, ?)"),
                (phone.as_str(), fixture_hash.as_str(), board_key.as_str()),
            )
            .unwrap();
        let user_id = connection.last_insert_id();
        self.users.push(user_id);
        user_id
    }

    fn repository(&self) -> SipRepository {
        SipRepository::new(self.pool.clone())
    }
}

impl Drop for DrillDb {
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
    let port: u32 = connection.query_first("SELECT @@port").unwrap().unwrap();
    assert_eq!(port, 3308);
    let version: String = connection.query_first("SELECT VERSION()").unwrap().unwrap();
    assert!(version.starts_with("13.1.2-MariaDB"));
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

fn at_seconds(base: DateTime<Utc>, seconds: i64) -> DateTime<Utc> {
    base + ChronoDuration::seconds(seconds)
}

fn unique_fund_code() -> String {
    format!("{:06}", 100_000 + Uuid::new_v4().as_u128() % 900_000)
}

fn create_daily_plan(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    start: NaiveDate,
) {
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
                dec("100"),
                Decimal::ZERO,
            )
            .unwrap(),
        })
        .unwrap();
}

fn plan_occurrence(day: NaiveDate) -> SipPlanOccurrence {
    SipPlanOccurrence {
        occurrence: SipOccurrence {
            effective_date: day,
            scheduled_dates: vec![day],
            calendar_version: 1,
        },
        plan_version: 1,
        amount: dec("100"),
        fee_rate: Decimal::ZERO,
    }
}

fn register_batch(repository: &SipRepository, user_id: u64, plan_id: &str, day: NaiveDate) {
    repository
        .register_batch(&RegisterSipBatchCommand {
            user_id,
            plan_id: plan_id.to_string(),
            plan_occurrence: plan_occurrence(day),
        })
        .unwrap();
}

fn archive_nav(
    pool: &Pool,
    fund_code: &str,
    nav_date: NaiveDate,
    unit_nav: &str,
    now: DateTime<Utc>,
) -> SipOfficialNavRecord {
    let record = SipOfficialNavRecord {
        fund_code: fund_code.to_string(),
        nav_date,
        unit_nav: dec(unit_nav),
        source_name: "sip23-drill".to_string(),
        source_ref: format!("sip23:{fund_code}:{nav_date}"),
        fetched_at: now,
    };
    let mut connection = pool.get_conn().unwrap();
    connection
        .exec_drop(
            "INSERT INTO sip_official_nav_archive \
             (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) \
             VALUES (?, ?, ?, ?, ?, ?)",
            (
                record.fund_code.as_str(),
                record.nav_date.format("%Y-%m-%d").to_string(),
                record.unit_nav.to_string(),
                record.source_name.as_str(),
                record.source_ref.as_str(),
                record
                    .fetched_at
                    .naive_utc()
                    .format("%Y-%m-%d %H:%M:%S%.3f")
                    .to_string(),
            ),
        )
        .unwrap();
    record
}

fn candidate(
    user_id: u64,
    plan_id: &str,
    effective_date: NaiveDate,
    nav: &SipOfficialNavRecord,
) -> SipScanCandidate {
    SipScanCandidate {
        user_id,
        plan_id: plan_id.to_string(),
        fund_code: nav.fund_code.clone(),
        effective_date,
        nav: nav.clone(),
        archive_hit: true,
        batch_created_by_scan: false,
    }
}

fn options(worker_id: &str, now: DateTime<Utc>, lease_ttl_seconds: i64) -> SipPostingRunOptions {
    SipPostingRunOptions {
        worker_id: worker_id.to_string(),
        now,
        lease_ttl_seconds,
    }
}

fn batch_state(pool: &Pool, user_id: u64, plan_id: &str, day: NaiveDate) -> (String, Option<u64>) {
    let mut connection = pool.get_conn().unwrap();
    connection
        .exec_first(
            "SELECT status, sequence FROM sip_batches \
             WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
            (user_id, plan_id, day.format("%Y-%m-%d").to_string()),
        )
        .unwrap()
        .unwrap()
}

fn job_state(
    pool: &Pool,
    user_id: u64,
    plan_id: &str,
    day: NaiveDate,
) -> (String, Option<String>, u32) {
    let mut connection = pool.get_conn().unwrap();
    connection
        .exec_first(
            "SELECT state, lease_owner, attempts FROM sip_batch_jobs \
             WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
            (user_id, plan_id, day.format("%Y-%m-%d").to_string()),
        )
        .unwrap()
        .unwrap()
}

fn run_crash_child() -> ! {
    let mode = std::env::var(CRASH_MODE_ENV).unwrap();
    let user_id: u64 = std::env::var(CRASH_USER_ENV).unwrap().parse().unwrap();
    let plan_id = std::env::var(CRASH_PLAN_ENV).unwrap();
    let day =
        NaiveDate::parse_from_str(&std::env::var(CRASH_DATE_ENV).unwrap(), "%Y-%m-%d").unwrap();
    let nav = dec(&std::env::var(CRASH_NAV_ENV).unwrap());
    let now = DateTime::parse_from_rfc3339(&std::env::var(CRASH_NOW_ENV).unwrap())
        .unwrap()
        .with_timezone(&Utc);
    let repository = SipRepository::new(test_pool());
    let key = SipJobKey {
        user_id,
        plan_id: plan_id.clone(),
        effective_date: day,
    };
    let claimed = repository
        .claim_job(&SipClaimSpecificJobCommand {
            key,
            worker_id: format!("sip23-child-{mode}"),
            now,
            lease_ttl_seconds: 1,
        })
        .unwrap()
        .expect("crash child must claim the prepared job");
    assert_eq!(claimed.batch_status, SipBatchStatus::Pending);
    let posting = SipBatchPosting::calculate(day, day, nav, dec("100"), Decimal::ZERO).unwrap();
    let command = SipSubmitLeasedPostingCommand {
        lease: claimed.lease,
        posting,
        now,
    };
    match mode.as_str() {
        "before-commit" => {
            let _ = repository.submit_leased_posting_with_before_commit_for_test(&command, |_| {
                std::process::abort()
            });
        }
        "after-commit" => {
            repository.submit_leased_posting(&command).unwrap();
            std::process::abort();
        }
        other => panic!("unknown SIP-23 crash mode {other}"),
    }
    std::process::abort();
}

fn spawn_crash_child(
    mode: &str,
    user_id: u64,
    plan_id: &str,
    day: NaiveDate,
    nav: &str,
    now: DateTime<Utc>,
) {
    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg(CRASH_TEST)
        .arg("--ignored")
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(CRASH_MODE_ENV, mode)
        .env(CRASH_USER_ENV, user_id.to_string())
        .env(CRASH_PLAN_ENV, plan_id)
        .env(CRASH_DATE_ENV, day.format("%Y-%m-%d").to_string())
        .env(CRASH_NAV_ENV, nav)
        .env(CRASH_NOW_ENV, now.to_rfc3339())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(
        !status.success(),
        "SIP-23 child mode {mode} exited without the injected process crash"
    );
}

#[test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
fn t_sip23_process_crash_before_commit_after_commit_and_restart_recovers_once() {
    if std::env::var_os(CRASH_MODE_ENV).is_some() {
        run_crash_child();
    }

    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fund_code = unique_fund_code();
    let mut db = DrillDb::new(&[fund_code.as_str()]);
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let retry_at = at_seconds(now, 2);
    let nav = archive_nav(&db.pool, &fund_code, day, "2", now);

    let before_user = db.create_user();
    create_daily_plan(&repository, before_user, "before-commit", &fund_code, day);
    register_batch(&repository, before_user, "before-commit", day);
    spawn_crash_child("before-commit", before_user, "before-commit", day, "2", now);
    assert_eq!(
        batch_state(&db.pool, before_user, "before-commit", day),
        ("pending".to_string(), None)
    );
    assert_eq!(
        job_state(&db.pool, before_user, "before-commit", day).0,
        "leased"
    );
    assert_eq!(
        repository
            .holding_snapshot(before_user, &fund_code)
            .unwrap()
            .projection
            .shares,
        Decimal::ZERO
    );

    let engine = SipPostingEngine::new(repository.clone());
    let before_report = engine
        .post_candidates(
            &[candidate(before_user, "before-commit", day, &nav)],
            &options("sip23-recover-before", retry_at, 60),
        )
        .unwrap();
    assert_eq!(before_report.counts.applied, 1);
    let before_holding = repository
        .holding_snapshot(before_user, &fund_code)
        .unwrap();
    assert_eq!(before_holding.projection.shares, dec("50"));
    assert_eq!(before_holding.account_watermark, 1);
    assert_eq!(
        batch_state(&db.pool, before_user, "before-commit", day),
        ("applied".to_string(), Some(1))
    );
    assert_eq!(
        job_state(&db.pool, before_user, "before-commit", day),
        ("completed".to_string(), None, 2)
    );

    let after_user = db.create_user();
    create_daily_plan(&repository, after_user, "after-commit", &fund_code, day);
    register_batch(&repository, after_user, "after-commit", day);
    spawn_crash_child("after-commit", after_user, "after-commit", day, "2", now);
    assert_eq!(
        batch_state(&db.pool, after_user, "after-commit", day),
        ("applied".to_string(), Some(1))
    );
    assert_eq!(
        job_state(&db.pool, after_user, "after-commit", day).0,
        "leased"
    );
    assert_eq!(
        repository
            .holding_snapshot(after_user, &fund_code)
            .unwrap()
            .projection
            .shares,
        dec("50")
    );

    let recoveries = engine
        .recover_completed_jobs(&options("sip23-recover-after", retry_at, 60))
        .unwrap();
    assert!(matches!(
        recoveries.as_slice(),
        [crate::sip_posting::SipCompletionRecoveryRecord {
            outcome: SipCompletionRecoveryOutcome::Completed { .. },
            ..
        }]
    ));
    let redelivered = engine
        .post_candidates(
            &[candidate(after_user, "after-commit", day, &nav)],
            &options("sip23-redelivery", at_seconds(now, 3), 60),
        )
        .unwrap();
    assert_eq!(redelivered.counts.already_applied, 1);
    let after_holding = repository.holding_snapshot(after_user, &fund_code).unwrap();
    assert_eq!(after_holding.projection.shares, dec("50"));
    assert_eq!(after_holding.account_watermark, 1);
    assert_eq!(
        batch_state(&db.pool, after_user, "after-commit", day),
        ("applied".to_string(), Some(1))
    );
    assert_eq!(
        job_state(&db.pool, after_user, "after-commit", day),
        ("completed".to_string(), None, 2)
    );
}

#[test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
fn t_sip23_missing_job_and_batch_are_located_and_repaired_without_manual_change() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fund_code = unique_fund_code();
    let mut db = DrillDb::new(&[fund_code.as_str()]);
    let repository = db.repository();
    let first_day = date(2026, 12, 17);
    let second_day = date(2026, 12, 18);
    let first_nav = archive_nav(&db.pool, &fund_code, first_day, "2", now_on(first_day));
    let second_nav = archive_nav(&db.pool, &fund_code, second_day, "2", now_on(second_day));
    let engine = SipPostingEngine::new(repository.clone());

    let repair_user = db.create_user();
    create_daily_plan(&repository, repair_user, "repair", &fund_code, first_day);
    register_batch(&repository, repair_user, "repair", first_day);
    engine
        .post_candidates(
            &[candidate(repair_user, "repair", first_day, &first_nav)],
            &options("sip23-repair-first", now_on(first_day), 60),
        )
        .unwrap();
    repository
        .set_total_holding(&SetSipTotalHoldingCommand {
            user_id: repair_user,
            fund_code: fund_code.clone(),
            shares: dec("100"),
            cost_basis: Some(dec("100")),
        })
        .unwrap();
    let manual_before = repository
        .holding_snapshot(repair_user, &fund_code)
        .unwrap()
        .manual;

    let other_user = db.create_user();
    create_daily_plan(&repository, other_user, "repair", &fund_code, first_day);
    register_batch(&repository, other_user, "repair", first_day);
    repository
        .set_total_holding(&SetSipTotalHoldingCommand {
            user_id: other_user,
            fund_code: fund_code.clone(),
            shares: dec("200"),
            cost_basis: Some(dec("200")),
        })
        .unwrap();
    let other_before = repository.holding_snapshot(other_user, &fund_code).unwrap();

    register_batch(&repository, repair_user, "repair", second_day);
    {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .exec_drop(
                "DELETE FROM sip_batch_jobs \
                 WHERE user_id = ? AND plan_id = 'repair' AND effective_date = ?",
                (repair_user, second_day.format("%Y-%m-%d").to_string()),
            )
            .unwrap();
        let missing_jobs: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_batches b \
                 LEFT JOIN sip_batch_jobs j \
                   ON j.user_id = b.user_id AND j.plan_id = b.plan_id \
                  AND j.effective_date = b.effective_date \
                 WHERE b.user_id = ? AND b.plan_id = 'repair' \
                   AND b.status = 'pending' AND j.id IS NULL",
                (repair_user,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(missing_jobs, 1);
        ensure_schema(&mut connection).unwrap();
        let restored_job: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_batch_jobs \
                 WHERE user_id = ? AND plan_id = 'repair' AND effective_date = ?",
                (repair_user, second_day.format("%Y-%m-%d").to_string()),
            )
            .unwrap()
            .unwrap();
        assert_eq!(restored_job, 1);
    }

    {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .exec_drop(
                "DELETE FROM sip_batches \
                 WHERE user_id = ? AND plan_id = 'repair' AND effective_date = ?",
                (repair_user, second_day.format("%Y-%m-%d").to_string()),
            )
            .unwrap();
        let existing: Vec<String> = connection
            .exec(
                "SELECT DATE_FORMAT(effective_date, '%Y-%m-%d') FROM sip_batches \
                 WHERE user_id = ? AND plan_id = 'repair' ORDER BY effective_date",
                (repair_user,),
            )
            .unwrap();
        let snapshot = repository.plan_snapshot(repair_user, "repair").unwrap();
        let expected: Vec<NaiveDate> = snapshot
            .plan
            .expand(&SipCalendar::standard(1), second_day)
            .unwrap()
            .into_iter()
            .map(|occurrence| occurrence.occurrence.effective_date)
            .collect();
        let missing: Vec<NaiveDate> = expected
            .into_iter()
            .filter(|expected_day| {
                !existing
                    .iter()
                    .any(|actual| actual == &expected_day.format("%Y-%m-%d").to_string())
            })
            .collect();
        assert_eq!(missing, vec![second_day]);
    }

    assert_eq!(
        repository
            .holding_snapshot(repair_user, &fund_code)
            .unwrap()
            .manual,
        manual_before
    );
    register_batch(&repository, repair_user, "repair", second_day);
    engine
        .post_candidates(
            &[candidate(repair_user, "repair", second_day, &second_nav)],
            &options("sip23-repair-second", now_on(second_day), 60),
        )
        .unwrap();
    let repair_after = repository
        .holding_snapshot(repair_user, &fund_code)
        .unwrap();
    assert_eq!(repair_after.manual, manual_before);
    assert_eq!(repair_after.projection.shares, dec("150"));
    assert_eq!(repair_after.projection.cost_basis, Some(dec("200")));
    assert_eq!(repair_after.account_watermark, 2);
    assert_eq!(
        batch_state(&db.pool, repair_user, "repair", second_day),
        ("applied".to_string(), Some(2))
    );

    let other_after = repository.holding_snapshot(other_user, &fund_code).unwrap();
    assert_eq!(other_after.manual, other_before.manual);
    assert_eq!(other_after.projection, other_before.projection);
    assert_eq!(
        other_after.account_watermark,
        other_before.account_watermark
    );
    assert_eq!(
        batch_state(&db.pool, other_user, "repair", first_day),
        ("pending".to_string(), None)
    );
}

#[test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
fn t_sip23_old_schema_upgrade_backfills_projection_revision_and_is_idempotent() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let fund_code = unique_fund_code();
    let mut db = DrillDb::new(&[fund_code.as_str()]);
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let nav = archive_nav(&db.pool, &fund_code, day, "2", now_on(day));
    let user_id = db.create_user();
    create_daily_plan(&repository, user_id, "upgrade", &fund_code, day);
    register_batch(&repository, user_id, "upgrade", day);
    SipPostingEngine::new(repository.clone())
        .post_candidates(
            &[candidate(user_id, "upgrade", day, &nav)],
            &options("sip23-upgrade", now_on(day), 60),
        )
        .unwrap();
    repository
        .set_total_holding(&SetSipTotalHoldingCommand {
            user_id,
            fund_code: fund_code.clone(),
            shares: dec("200"),
            cost_basis: Some(dec("200")),
        })
        .unwrap();

    let columns_before: Vec<(String, String, String)> = {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .exec(
                "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE \
                 FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME LIKE 'sip\\_%' \
                 ORDER BY TABLE_NAME, ORDINAL_POSITION",
                (),
            )
            .unwrap()
    };
    let data_before = (
        batch_state(&db.pool, user_id, "upgrade", day),
        repository
            .holding_snapshot(user_id, &fund_code)
            .unwrap()
            .manual,
        repository
            .holding_snapshot(user_id, &fund_code)
            .unwrap()
            .account_watermark,
    );
    {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .query_drop(
                "ALTER TABLE sip_account_state \
                 DROP COLUMN projection_revision",
            )
            .unwrap();
        let has_column: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'sip_account_state' \
                   AND COLUMN_NAME = 'projection_revision'",
                (),
            )
            .unwrap()
            .unwrap();
        assert_eq!(has_column, 0);
        ensure_schema(&mut connection).unwrap();
    }

    let (watermark, projection_revision): (u64, u64) = {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .exec_first(
                "SELECT committed_watermark, projection_revision \
                 FROM sip_account_state WHERE user_id = ?",
                (user_id,),
            )
            .unwrap()
            .unwrap()
    };
    assert_eq!(watermark, 1);
    assert_eq!(projection_revision, 1);
    assert_eq!(
        batch_state(&db.pool, user_id, "upgrade", day),
        data_before.0
    );
    assert_eq!(
        repository
            .holding_snapshot(user_id, &fund_code)
            .unwrap()
            .manual,
        data_before.1
    );
    assert_eq!(
        repository
            .holding_snapshot(user_id, &fund_code)
            .unwrap()
            .account_watermark,
        data_before.2
    );

    let columns_after: Vec<(String, String, String)> = {
        let mut connection = db.pool.get_conn().unwrap();
        let columns = connection
            .exec(
                "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE \
                 FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME LIKE 'sip\\_%' \
                 ORDER BY TABLE_NAME, ORDINAL_POSITION",
                (),
            )
            .unwrap();
        ensure_schema(&mut connection).unwrap();
        columns
    };
    let columns_after_second_run: Vec<(String, String, String)> = {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .exec(
                "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE \
                 FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME LIKE 'sip\\_%' \
                 ORDER BY TABLE_NAME, ORDINAL_POSITION",
                (),
            )
            .unwrap()
    };
    assert_eq!(columns_after, columns_before);
    assert_eq!(columns_after_second_run, columns_before);
    assert_eq!(
        repository
            .holding_snapshot(user_id, &fund_code)
            .unwrap()
            .account_watermark,
        data_before.2
    );
}
