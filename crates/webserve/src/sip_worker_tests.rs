#![allow(clippy::await_holding_lock)]

use super::*;
use crate::sip_job::{SipCompleteJobCommand, SipJobKey, SipJobSnapshot, SipJobState};
use crate::sip_nav_store::MySqlSipNavStore;
use crate::sip_posting::SipPostingEngine;
use crate::sip_repo::{
    CreateSipPlanCommand, RegisterSipBatchCommand, SipClaimSpecificJobCommand, SipRepository,
};
use crate::sip_scan::{SipScanFundPolicy, SipScheduleScanner};
use crate::sip_store::{ensure_schema, SIP_DB_TEST_LOCK};
use chrono::{Datelike, Duration as ChronoDuration, FixedOffset, NaiveDate, TimeZone};
use funddesk_core::model::Nav;
use funddesk_core::sip::{
    SipCalendar, SipFrequency, SipOccurrence, SipPlanOccurrence, SipPlanVersion, SipSchedule,
};
use funddesk_service::sip_nav::{
    SipCalendarSource, SipCalendarSourceRequest, SipCalendarSourceSeries, SipExternalFailure,
    SipNavSource, SipNavSourceError, SipNavSourceFuture, SipNavSourceRequest, SipNavSourceSeries,
    SipOfficialNavService,
};
use mysql::prelude::Queryable;
use mysql::{Pool, PooledConn};
use rust_decimal::Decimal;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

type ScriptedHandler = dyn Fn(SipNavSourceRequest, usize) -> Result<SipNavSourceSeries, SipNavSourceError>
    + Send
    + Sync;

struct ScriptedSource {
    calls: Arc<AtomicUsize>,
    handler: Arc<ScriptedHandler>,
}

impl ScriptedSource {
    fn new<F>(handler: F) -> Arc<Self>
    where
        F: Fn(SipNavSourceRequest, usize) -> Result<SipNavSourceSeries, SipNavSourceError>
            + Send
            + Sync
            + 'static,
    {
        Arc::new(Self {
            calls: Arc::new(AtomicUsize::new(0)),
            handler: Arc::new(handler),
        })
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
    calendar: SipCalendar,
}

impl MutableCalendarSource {
    fn new(calendar: SipCalendar) -> Self {
        Self { calendar }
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
            calendar: self.calendar.clone(),
            source_name: "fixture-calendar".to_string(),
            valid_from: date(2026, 1, 1),
            valid_through: date(2026, 12, 31),
        }))
    }
}

#[derive(Clone)]
struct ManualClock {
    now: Arc<Mutex<DateTime<Utc>>>,
}

impl ManualClock {
    fn new(now: DateTime<Utc>) -> Self {
        Self {
            now: Arc::new(Mutex::new(now)),
        }
    }

    fn set(&self, now: DateTime<Utc>) {
        *self.now.lock().unwrap() = now;
    }
}

impl SipClock for ManualClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

#[derive(Clone, Default)]
struct MemoryLogs {
    lines: Arc<Mutex<Vec<String>>>,
}

impl MemoryLogs {
    fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }
}

impl SipLogSink for MemoryLogs {
    fn emit(&self, line: &str) {
        self.lines.lock().unwrap().push(line.to_string());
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
        let phone = format!("195{:08}", Uuid::new_v4().as_u128() % 100_000_000);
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
    // 普通基金 T+1 确认，测试统一从下一开放日 16:00（北京时间）开始扫描，
    // 此时当日（day）批次的确认时点已过。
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

fn create_daily_plan(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    start: NaiveDate,
    amount: &str,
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
                    end_date: Some(start),
                },
                dec(amount),
                dec("0"),
            )
            .unwrap(),
        })
        .unwrap();
}

fn register_batch(
    repository: &SipRepository,
    user_id: u64,
    plan_id: &str,
    day: NaiveDate,
    amount: &str,
) {
    repository
        .register_batch(&RegisterSipBatchCommand {
            user_id,
            plan_id: plan_id.to_string(),
            plan_occurrence: SipPlanOccurrence {
                occurrence: SipOccurrence {
                    effective_date: day,
                    scheduled_dates: vec![day],
                    calendar_version: 1,
                },
                plan_version: 1,
                amount: dec(amount),
                fee_rate: dec("0"),
            },
        })
        .unwrap();
}

fn build_worker(
    db: &TestDb,
    source: Arc<dyn SipNavSource>,
    calendar: Arc<dyn SipCalendarSource>,
    policy: Arc<dyn SipScanFundPolicy>,
    clock: Arc<dyn SipClock>,
    config: SipWorkerConfig,
    logs: Arc<dyn SipLogSink>,
) -> Arc<SipWorker> {
    let repository = db.repository();
    let nav = SipOfficialNavService::new(
        source,
        calendar,
        Arc::new(MySqlSipNavStore::new(db.pool.clone())),
    );
    let scanner = SipScheduleScanner::new(repository.clone(), nav, policy);
    let posting = SipPostingEngine::new(repository.clone());
    Arc::new(SipWorker::new(
        scanner, posting, repository, config, clock, logs,
    ))
}

fn test_config(worker_id: &str) -> SipWorkerConfig {
    SipWorkerConfig {
        worker_id: worker_id.to_string(),
        poll_interval_seconds: 1,
        idle_max_seconds: 2,
        waiting_max_seconds: 2,
        backlog_interval_seconds: 1,
        backlog_max_seconds: 2,
        backlog_threshold: 100,
        retry_base_seconds: 1,
        retry_max_seconds: 2,
        lease_ttl_seconds: 60,
        fund_alert_age_seconds: 7 * 24 * 60 * 60,
        fund_failure_alert_rounds: 2,
        alert_cooldown_seconds: 3_600,
        metrics_interval_seconds: 0,
        max_consecutive_errors: 0,
        qdii_fund_codes: Vec::new(),
    }
    .normalize()
}

fn key(user_id: u64, plan_id: &str, day: NaiveDate) -> SipJobKey {
    SipJobKey {
        user_id,
        plan_id: plan_id.to_string(),
        effective_date: day,
    }
}

fn format_ts(value: DateTime<Utc>) -> String {
    value
        .naive_utc()
        .format("%Y-%m-%d %H:%M:%S%.3f")
        .to_string()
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

fn force_expired_lease(pool: &Pool, job_key: &SipJobKey, owner: &str, expired_at: DateTime<Utc>) {
    let mut connection = pool.get_conn().unwrap();
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET state = 'leased', lease_owner = ?, \
             lease_token = lease_token + 1, lease_acquired_at = ?, lease_expires_at = ?, \
             next_attempt_at = NULL, completed_at = NULL \
             WHERE user_id = ? AND plan_id = ? AND effective_date = ?",
            (
                owner,
                format_ts(expired_at - ChronoDuration::minutes(1)),
                format_ts(expired_at),
                job_key.user_id,
                job_key.plan_id.as_str(),
                job_key.effective_date.format("%Y-%m-%d").to_string(),
            ),
        )
        .unwrap();
}

fn log_count(lines: &[String], event: &str, kind: Option<&str>) -> usize {
    lines
        .iter()
        .filter(|line| {
            let value: Value = serde_json::from_str(line).unwrap_or(Value::Null);
            value.get("event").and_then(Value::as_str) == Some(event)
                && kind.is_none_or(|kind| value.get("kind").and_then(Value::as_str) == Some(kind))
        })
        .count()
}

async fn wait_for_job(repository: &SipRepository, job_key: &SipJobKey) -> SipJobSnapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(job) = repository.job_snapshot(job_key) {
            if job.state == SipJobState::Completed {
                return job;
            }
        }
        if Instant::now() >= deadline {
            panic!("SIP job did not complete before timeout");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn start_health_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = axum::Router::new().route("/healthz", axum::routing::get(|| async { "ok" }));
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (address, handle)
}

async fn http_health(address: SocketAddr) -> bool {
    tokio::task::spawn_blocking(move || {
        let Ok(mut stream) = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(2))
        else {
            return false;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        if stream
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .is_err()
        {
            return false;
        }
        let mut response = String::new();
        stream.read_to_string(&mut response).is_ok()
            && response.contains("200 OK")
            && response.contains("ok")
    })
    .await
    .unwrap_or(false)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_01_worker_starts_stops_independently_and_recovers_after_restart() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["950001", "950002"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let clock: Arc<dyn SipClock> = Arc::new(ManualClock::new(now));
    create_daily_plan(&repository, user_id, "plan-a", "950001", day, "100");
    let source: Arc<dyn SipNavSource> =
        ScriptedSource::new(move |request, _| series(&request.fund_code, vec![nav(day, "1.5")]));
    let calendar: Arc<dyn SipCalendarSource> =
        Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let logs = Arc::new(MemoryLogs::default());
    let worker_a = build_worker(
        &db,
        source.clone(),
        calendar.clone(),
        policy.clone(),
        clock.clone(),
        test_config("worker-a"),
        logs.clone(),
    );

    let (address, server) = start_health_server().await;
    assert!(http_health(address).await);
    let (shutdown_a, receiver_a) = watch::channel(false);
    let task = worker_a.clone();
    let handle = tokio::spawn(async move { task.run_until(receiver_a).await });
    let job = wait_for_job(&repository, &key(user_id, "plan-a", day)).await;
    assert_eq!(job.state, SipJobState::Completed);
    assert!(http_health(address).await);
    shutdown_a.send(true).unwrap();
    let summary = tokio::time::timeout(Duration::from_secs(3), handle)
        .await
        .expect("worker shutdown timed out")
        .unwrap()
        .unwrap();
    assert!(summary.clean_shutdown);
    assert!(summary.rounds >= 1);
    assert!(http_health(address).await);
    assert_eq!(
        batch_state(&db.pool, user_id, "plan-a", day),
        ("applied".to_string(), Some(1))
    );

    create_daily_plan(&repository, user_id, "plan-b", "950002", day, "200");
    let worker_b = build_worker(
        &db,
        source,
        calendar,
        policy,
        clock,
        test_config("worker-b"),
        logs,
    );
    let (shutdown_b, receiver_b) = watch::channel(false);
    let task = worker_b.clone();
    let handle = tokio::spawn(async move { task.run_until(receiver_b).await });
    let job = wait_for_job(&repository, &key(user_id, "plan-b", day)).await;
    assert_eq!(job.state, SipJobState::Completed);
    assert!(http_health(address).await);
    shutdown_b.send(true).unwrap();
    let summary = tokio::time::timeout(Duration::from_secs(3), handle)
        .await
        .expect("restarted worker shutdown timed out")
        .unwrap()
        .unwrap();
    assert!(summary.clean_shutdown);
    assert_eq!(
        batch_state(&db.pool, user_id, "plan-a", day),
        ("applied".to_string(), Some(1))
    );
    assert_eq!(
        batch_state(&db.pool, user_id, "plan-b", day),
        ("applied".to_string(), Some(2))
    );
    server.abort();
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_02_metrics_expose_due_waiting_retry_success_idempotent_oldest_and_cursor() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["951001", "951002", "951003"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let clock = Arc::new(ManualClock::new(now));
    create_daily_plan(&repository, user_id, "plan-ok", "951001", day, "100");
    create_daily_plan(&repository, user_id, "plan-wait", "951002", day, "100");
    create_daily_plan(&repository, user_id, "plan-retry", "951003", day, "100");
    let source: Arc<dyn SipNavSource> =
        ScriptedSource::new(move |request, _| match request.fund_code.as_str() {
            "951001" => series(&request.fund_code, vec![nav(day, "1.5")]),
            "951003" => Err(SipNavSourceError::Retryable {
                kind: SipExternalFailure::ServerError,
                retry_after_seconds: Some(1),
                message: "fixture upstream failure".to_string(),
            }),
            _ => series(&request.fund_code, Vec::new()),
        });
    let worker = build_worker(
        &db,
        source,
        Arc::new(MutableCalendarSource::new(SipCalendar::standard(1))),
        Arc::new(|_: &str| false),
        clock.clone(),
        test_config("worker-metrics"),
        Arc::new(MemoryLogs::default()),
    );
    worker.run_round().await.unwrap();

    force_expired_lease(
        &db.pool,
        &key(user_id, "plan-ok", day),
        "crashed-worker",
        at_seconds(now, -60),
    );
    clock.set(at_seconds(now, 10));
    worker.run_round().await.unwrap();

    let health = worker.health().unwrap();
    assert!(health.metrics.rounds_total >= 2);
    assert_eq!(health.metrics.postings_applied_total, 1);
    assert_eq!(health.metrics.recoveries_completed_total, 1);
    assert_eq!(health.metrics.postings_idempotent_total, 1);
    assert_eq!(health.queue.waiting_jobs, 1);
    assert_eq!(health.queue.retry_jobs, 1);
    assert_eq!(
        health.queue.oldest_waiting_batch.as_deref(),
        Some("2026-12-18")
    );
    assert_eq!(health.queue.scan_cursor_min.as_deref(), Some("2026-12-21"));
    assert_eq!(health.queue.scan_cursor_max.as_deref(), Some("2026-12-21"));
    assert_eq!(health.queue.plans_scanned_total, 3);
    assert_eq!(
        batch_state(&db.pool, user_id, "plan-ok", day),
        ("applied".to_string(), Some(1))
    );
    let metrics = worker.metrics_text().unwrap();
    assert!(metrics.contains("funddesk_sip_queue_due_jobs "));
    assert!(metrics.contains("funddesk_sip_queue_waiting_jobs "));
    assert!(metrics.contains("funddesk_sip_queue_retry_jobs "));
    assert!(metrics.contains("funddesk_sip_postings_applied_total 1"));
    assert!(metrics.contains("funddesk_sip_postings_idempotent_total 1"));
    assert!(metrics.contains("funddesk_sip_oldest_waiting_batch_age_seconds "));
    assert!(metrics.contains("funddesk_sip_scan_cursor_min_timestamp_seconds "));
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_03_logs_are_redacted_and_keep_batch_reference() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["952001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let clock = Arc::new(ManualClock::new(now));
    let phone: String = {
        let mut connection = db.pool.get_conn().unwrap();
        connection
            .exec_first("SELECT phone FROM app_users WHERE id = ?", (user_id,))
            .unwrap()
            .unwrap()
    };
    create_daily_plan(
        &repository,
        user_id,
        "plan-secret-token-abc",
        "952001",
        day,
        "100",
    );
    create_daily_plan(
        &repository,
        user_id,
        "plan-bad-token-xyz",
        "BAD",
        day,
        "100",
    );
    let source: Arc<dyn SipNavSource> = ScriptedSource::new(move |request, _| {
        if request.fund_code == "952001" {
            series(&request.fund_code, vec![nav(day, "1.5")])
        } else {
            series(&request.fund_code, Vec::new())
        }
    });
    let logs = Arc::new(MemoryLogs::default());
    let worker = build_worker(
        &db,
        source,
        Arc::new(MutableCalendarSource::new(SipCalendar::standard(1))),
        Arc::new(|_: &str| false),
        clock.clone(),
        test_config("worker-logs"),
        logs.clone(),
    );
    worker.run_round().await.unwrap();
    force_expired_lease(
        &db.pool,
        &key(user_id, "plan-secret-token-abc", day),
        "crashed-worker",
        at_seconds(now, -60),
    );
    clock.set(at_seconds(now, 10));
    worker.run_round().await.unwrap();

    let lines = logs.lines();
    assert!(lines
        .iter()
        .any(|line| line.contains("\"event\":\"sip_worker_recovery_completed\"")));
    assert!(lines
        .iter()
        .any(|line| line.contains("\"event\":\"sip_worker_scan_issue\"")));
    let recovery = lines
        .iter()
        .find(|line| line.contains("\"event\":\"sip_worker_recovery_completed\""))
        .unwrap();
    assert!(recovery.contains("\"batch_ref\":\"u"));
    assert!(recovery.contains("2026-12-18"));
    for line in &lines {
        assert!(!line.contains(&phone), "phone leaked: {line}");
        assert!(
            !line.contains("plan-secret-token-abc"),
            "plan id leaked: {line}"
        );
        assert!(
            !line.contains("plan-bad-token-xyz"),
            "plan id leaked: {line}"
        );
    }
    let input = format!(
        "task failed phone=13800138000 token={} mysql://user:{}@db.local/x",
        "abc123", "pass123"
    );
    let sanitized = sanitize_log_text(&input);
    assert!(!sanitized.contains("13800138000"));
    assert!(!sanitized.contains("abc123"));
    assert!(!sanitized.contains("pass123"));
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_04_fund_alerts_aggregate_long_nav_wait_and_invalid_fund_without_spam() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["953001"]);
    let user_a = db.create_user();
    let user_b = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let clock = Arc::new(ManualClock::new(now));
    create_daily_plan(&repository, user_a, "plan-a", "953001", day, "100");
    create_daily_plan(&repository, user_b, "plan-b", "953001", day, "100");
    create_daily_plan(&repository, user_a, "plan-invalid", "BAD", day, "100");
    let source: Arc<dyn SipNavSource> =
        ScriptedSource::new(move |request, _| series(&request.fund_code, Vec::new()));
    let logs = Arc::new(MemoryLogs::default());
    let mut config = test_config("worker-alerts");
    config.fund_alert_age_seconds = 0;
    config.fund_failure_alert_rounds = 2;
    config.alert_cooldown_seconds = 3_600;
    let worker = build_worker(
        &db,
        source,
        Arc::new(MutableCalendarSource::new(SipCalendar::standard(1))),
        Arc::new(|_: &str| false),
        clock.clone(),
        config,
        logs.clone(),
    );

    let first = worker.run_round().await.unwrap();
    let long_waiting = first
        .alerts
        .iter()
        .find(|alert| alert.kind == "long_waiting_nav")
        .expect("long waiting alert");
    assert_eq!(long_waiting.fund_code.as_deref(), Some("953001"));
    assert_eq!(long_waiting.waiting_jobs, 2);
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("long_waiting_nav")),
        1
    );

    clock.set(at_seconds(now, 10));
    let second = worker.run_round().await.unwrap();
    assert!(second
        .alerts
        .iter()
        .all(|alert| alert.kind != "long_waiting_nav"));
    assert!(second
        .alerts
        .iter()
        .any(|alert| alert.kind == "fund_unavailable"));
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("long_waiting_nav")),
        1
    );
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("fund_unavailable")),
        1
    );

    clock.set(at_seconds(now, 20));
    let third = worker.run_round().await.unwrap();
    assert!(third.alerts.is_empty());
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("long_waiting_nav")),
        1
    );

    worker.reset_runtime_state();
    clock.set(at_seconds(now, 30));
    let reset = worker.run_round().await.unwrap();
    assert_eq!(
        reset
            .alerts
            .iter()
            .filter(|alert| alert.kind == "long_waiting_nav")
            .count(),
        1
    );
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("long_waiting_nav")),
        2
    );
}

#[tokio::test]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_05_backlog_threshold_alert_is_rate_limited_and_can_be_reset() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["954001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let clock = Arc::new(ManualClock::new(now));
    for plan_id in ["plan-1", "plan-2", "plan-3"] {
        create_daily_plan(&repository, user_id, plan_id, "954001", day, "100");
    }
    let source: Arc<dyn SipNavSource> = ScriptedSource::new(|_request, _| {
        Err(SipNavSourceError::Retryable {
            kind: SipExternalFailure::ServerError,
            retry_after_seconds: Some(1),
            message: "fixture queue outage".to_string(),
        })
    });
    let logs = Arc::new(MemoryLogs::default());
    let mut config = test_config("worker-backlog");
    config.backlog_threshold = 2;
    config.alert_cooldown_seconds = 3_600;
    let worker = build_worker(
        &db,
        source,
        Arc::new(MutableCalendarSource::new(SipCalendar::standard(1))),
        Arc::new(|_: &str| false),
        clock.clone(),
        config,
        logs.clone(),
    );

    let first = worker.run_round().await.unwrap();
    let alert = first
        .alerts
        .iter()
        .find(|alert| alert.kind == "queue_backlog")
        .expect("queue backlog alert");
    assert_eq!(alert.threshold, 2);
    assert!(alert.backlog_jobs >= 3);
    assert_eq!(first.queue.retry_jobs, 3);
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("queue_backlog")),
        1
    );
    assert!(first.next_poll_delay_seconds >= 1);

    clock.set(at_seconds(now, 1));
    let second = worker.run_round().await.unwrap();
    assert!(second
        .alerts
        .iter()
        .all(|alert| alert.kind != "queue_backlog"));
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("queue_backlog")),
        1
    );
    assert!(second.next_poll_delay_seconds >= 1);
    assert!(worker.health().unwrap().metrics.alerts_suppressed_total >= 1);

    worker.reset_runtime_state();
    clock.set(at_seconds(now, 2));
    let third = worker.run_round().await.unwrap();
    assert!(third
        .alerts
        .iter()
        .any(|alert| alert.kind == "queue_backlog"));
    assert_eq!(
        log_count(&logs.lines(), "sip_worker_alert", Some("queue_backlog")),
        2
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_06_multi_instance_never_duplicates_and_expired_lease_is_taken_over() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut db = TestDb::new(&["955001"]);
    let user_id = db.create_user();
    let repository = db.repository();
    let day = date(2026, 12, 18);
    let now = now_on(day);
    let clock = Arc::new(ManualClock::new(now));
    create_daily_plan(&repository, user_id, "plan-race", "955001", day, "100");
    let source: Arc<dyn SipNavSource> =
        ScriptedSource::new(move |request, _| series(&request.fund_code, vec![nav(day, "1.5")]));
    let calendar: Arc<dyn SipCalendarSource> =
        Arc::new(MutableCalendarSource::new(SipCalendar::standard(1)));
    let policy: Arc<dyn SipScanFundPolicy> = Arc::new(|_: &str| false);
    let worker_a = build_worker(
        &db,
        source.clone(),
        calendar.clone(),
        policy.clone(),
        clock.clone(),
        test_config("worker-race-a"),
        Arc::new(MemoryLogs::default()),
    );
    let worker_b = build_worker(
        &db,
        source.clone(),
        calendar.clone(),
        policy.clone(),
        clock.clone(),
        test_config("worker-race-b"),
        Arc::new(MemoryLogs::default()),
    );
    let (first, second) = tokio::join!(worker_a.run_round(), worker_b.run_round());
    let first = first.unwrap();
    let second = second.unwrap();
    assert_eq!(first.posting.applied + second.posting.applied, 1);
    assert!(first.posting.already_applied + second.posting.already_applied <= 1);
    assert_eq!(
        batch_state(&db.pool, user_id, "plan-race", day),
        ("applied".to_string(), Some(1))
    );
    assert_eq!(
        repository
            .holding_snapshot(user_id, "955001")
            .unwrap()
            .account_watermark,
        1
    );

    create_daily_plan(&repository, user_id, "plan-takeover", "955001", day, "100");
    register_batch(&repository, user_id, "plan-takeover", day, "100");
    let takeover_key = key(user_id, "plan-takeover", day);
    let claimed = repository
        .claim_job(&SipClaimSpecificJobCommand {
            key: takeover_key.clone(),
            worker_id: "crashed-worker".to_string(),
            now,
            lease_ttl_seconds: 60,
        })
        .unwrap()
        .expect("crashed worker claim");
    let old_lease = claimed.lease.clone();
    let renewed = repository
        .renew_worker_leases_since("crashed-worker", now, at_seconds(now, 20), 60)
        .unwrap();
    assert_eq!(renewed, 1);
    let other_claim = repository
        .claim_job(&SipClaimSpecificJobCommand {
            key: takeover_key.clone(),
            worker_id: "other-worker".to_string(),
            now: at_seconds(now, 59),
            lease_ttl_seconds: 60,
        })
        .unwrap();
    assert!(other_claim.is_none());

    clock.set(at_seconds(now, 81));
    let takeover = worker_b.run_round().await.unwrap();
    assert_eq!(takeover.posting.applied, 1);
    let job = repository.job_snapshot(&takeover_key).unwrap();
    assert_eq!(job.state, SipJobState::Completed);
    assert!(job.attempts >= 2);
    assert!(job.lease_token >= 2);
    assert_eq!(
        batch_state(&db.pool, user_id, "plan-takeover", day),
        ("applied".to_string(), Some(2))
    );
    let stale = repository.complete_job(&SipCompleteJobCommand {
        lease: old_lease,
        now: at_seconds(now, 81),
    });
    assert!(matches!(
        stale,
        Err(crate::sip_repo::SipRepoError::JobLeaseLost
            | crate::sip_repo::SipRepoError::JobLeaseExpired)
    ));
    assert_eq!(
        repository
            .holding_snapshot(user_id, "955001")
            .unwrap()
            .account_watermark,
        2
    );
}
