use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use funddesk_core::sip::SipCalendar;
use funddesk_service::sip_nav::{
    SipCalendarCacheRecord, SipCalendarCacheWrite, SipNavArchiveWrite, SipNavStore,
    SipNavStoreError, SipOfficialNavRecord, SipOfficialNavWindow,
};
use mysql::prelude::Queryable;
use mysql::{Pool, Transaction, TxOpts};
use rust_decimal::Decimal;
use std::str::FromStr;

type CalendarCacheRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);
type NavArchiveRow = (String, String, String, String, String, String);

#[derive(Clone)]
pub(crate) struct MySqlSipNavStore {
    pool: Pool,
}

impl MySqlSipNavStore {
    pub(crate) fn new(pool: Pool) -> Self {
        Self { pool }
    }
}

impl SipNavStore for MySqlSipNavStore {
    fn load_calendar(
        &self,
        fund_code: &str,
        date: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Option<SipCalendarCacheRecord>, SipNavStoreError> {
        let mut connection = self.pool.get_conn().map_err(map_store_error)?;
        let date = format_date(date);
        let now = format_timestamp(now);
        let row: Option<CalendarCacheRow> = connection
            .exec_first(
                "SELECT calendar_json, source_name, \
                 DATE_FORMAT(valid_from, '%Y-%m-%d'), \
                 DATE_FORMAT(valid_through, '%Y-%m-%d'), \
                 DATE_FORMAT(fetched_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                 DATE_FORMAT(expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                 FROM sip_fund_calendar_cache \
                 WHERE fund_code = ? \
                 AND (valid_from IS NULL OR valid_from <= ?) \
                 AND (valid_through IS NULL OR valid_through >= ?) \
                 AND (expires_at IS NULL OR expires_at > ?) \
                 ORDER BY calendar_version DESC LIMIT 1",
                (fund_code, date.as_str(), date.as_str(), now.as_str()),
            )
            .map_err(map_store_error)?;
        row.map(|row| decode_calendar_record(fund_code, row))
            .transpose()
    }

    fn write_calendar(
        &self,
        record: &SipCalendarCacheRecord,
    ) -> Result<SipCalendarCacheWrite, SipNavStoreError> {
        let mut transaction = self
            .pool
            .start_transaction(TxOpts::default())
            .map_err(map_store_error)?;
        let existing: Option<CalendarCacheRow> = transaction
            .exec_first(
                "SELECT calendar_json, source_name, \
                     DATE_FORMAT(valid_from, '%Y-%m-%d'), \
                     DATE_FORMAT(valid_through, '%Y-%m-%d'), \
                     DATE_FORMAT(fetched_at, '%Y-%m-%dT%H:%i:%s.%f'), \
                     DATE_FORMAT(expires_at, '%Y-%m-%dT%H:%i:%s.%f') \
                     FROM sip_fund_calendar_cache \
                     WHERE fund_code = ? AND calendar_version = ? FOR UPDATE",
                (record.fund_code.as_str(), record.calendar.version),
            )
            .map_err(map_store_error)?;
        let write = if let Some(row) = existing {
            let archived = decode_calendar_record(&record.fund_code, row)?;
            if archived.calendar != record.calendar {
                return Ok(SipCalendarCacheWrite::Conflict);
            }
            if archived == *record {
                SipCalendarCacheWrite::Unchanged
            } else {
                update_calendar(&mut transaction, record)?;
                SipCalendarCacheWrite::Updated
            }
        } else {
            let calendar_json = serde_json::to_string(&record.calendar)
                .map_err(|error| SipNavStoreError::corrupt(error.to_string()))?;
            transaction
                .exec_drop(
                    "INSERT INTO sip_fund_calendar_cache \
                     (fund_code, calendar_version, calendar_json, source_name, \
                      valid_from, valid_through, fetched_at, expires_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    (
                        record.fund_code.as_str(),
                        record.calendar.version,
                        calendar_json,
                        record.source_name.as_str(),
                        record.valid_from.map(format_date),
                        record.valid_through.map(format_date),
                        format_timestamp(record.fetched_at),
                        record.expires_at.map(format_timestamp),
                    ),
                )
                .map_err(map_store_error)?;
            SipCalendarCacheWrite::Inserted
        };
        transaction.commit().map_err(map_store_error)?;
        Ok(write)
    }

    fn lookup_nav_window(
        &self,
        fund_code: &str,
        nav_date: NaiveDate,
    ) -> Result<SipOfficialNavWindow, SipNavStoreError> {
        let mut connection = self.pool.get_conn().map_err(map_store_error)?;
        let exact = load_nav_by_date(&mut connection, fund_code, nav_date)?;
        if let Some(exact) = exact {
            return Ok(SipOfficialNavWindow {
                exact: Some(exact),
                previous: None,
                next: None,
            });
        }
        let previous = load_nav_before(&mut connection, fund_code, nav_date)?;
        let next = load_nav_on_or_after(&mut connection, fund_code, nav_date)?;
        Ok(SipOfficialNavWindow {
            exact: None,
            previous,
            next,
        })
    }

    fn archive_navs(
        &self,
        records: &[SipOfficialNavRecord],
    ) -> Result<Vec<SipNavArchiveWrite>, SipNavStoreError> {
        if records.is_empty() {
            return Ok(Vec::new());
        }
        let mut transaction = self
            .pool
            .start_transaction(TxOpts::default())
            .map_err(map_store_error)?;
        let mut writes = Vec::with_capacity(records.len());
        for record in records {
            let existing = load_nav_by_date_transaction(
                &mut transaction,
                &record.fund_code,
                record.nav_date,
                true,
            )?;
            if let Some(archived) = existing {
                if archived.unit_nav == record.unit_nav {
                    writes.push(SipNavArchiveWrite::Unchanged { archived });
                } else {
                    writes.push(SipNavArchiveWrite::Conflict { archived });
                }
                continue;
            }
            transaction
                .exec_drop(
                    "INSERT INTO sip_official_nav_archive \
                     (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) \
                     VALUES (?, ?, ?, ?, ?, ?)",
                    (
                        record.fund_code.as_str(),
                        format_date(record.nav_date),
                        record.unit_nav.to_string(),
                        record.source_name.as_str(),
                        record.source_ref.as_str(),
                        format_timestamp(record.fetched_at),
                    ),
                )
                .map_err(map_store_error)?;
            writes.push(SipNavArchiveWrite::Inserted);
        }
        transaction.commit().map_err(map_store_error)?;
        Ok(writes)
    }
}

fn update_calendar(
    transaction: &mut Transaction<'_>,
    record: &SipCalendarCacheRecord,
) -> Result<(), SipNavStoreError> {
    transaction
        .exec_drop(
            "UPDATE sip_fund_calendar_cache SET source_name = ?, valid_from = ?, \
             valid_through = ?, fetched_at = ?, expires_at = ? \
             WHERE fund_code = ? AND calendar_version = ?",
            (
                record.source_name.as_str(),
                record.valid_from.map(format_date),
                record.valid_through.map(format_date),
                format_timestamp(record.fetched_at),
                record.expires_at.map(format_timestamp),
                record.fund_code.as_str(),
                record.calendar.version,
            ),
        )
        .map_err(map_store_error)
}

fn load_nav_by_date(
    connection: &mut mysql::PooledConn,
    fund_code: &str,
    nav_date: NaiveDate,
) -> Result<Option<SipOfficialNavRecord>, SipNavStoreError> {
    let row: Option<NavArchiveRow> = connection
        .exec_first(
            "SELECT fund_code, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
             CAST(unit_nav AS CHAR), source_name, source_ref, \
             DATE_FORMAT(fetched_at, '%Y-%m-%dT%H:%i:%s.%f') \
             FROM sip_official_nav_archive \
             WHERE fund_code = ? AND nav_date = ?",
            (fund_code, format_date(nav_date)),
        )
        .map_err(map_store_error)?;
    row.map(decode_nav_tuple).transpose()
}

fn load_nav_before(
    connection: &mut mysql::PooledConn,
    fund_code: &str,
    nav_date: NaiveDate,
) -> Result<Option<SipOfficialNavRecord>, SipNavStoreError> {
    let row: Option<NavArchiveRow> = connection
        .exec_first(
            "SELECT fund_code, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
             CAST(unit_nav AS CHAR), source_name, source_ref, \
             DATE_FORMAT(fetched_at, '%Y-%m-%dT%H:%i:%s.%f') \
             FROM sip_official_nav_archive \
             WHERE fund_code = ? AND nav_date < ? \
             ORDER BY nav_date DESC LIMIT 1",
            (fund_code, format_date(nav_date)),
        )
        .map_err(map_store_error)?;
    row.map(decode_nav_tuple).transpose()
}

fn load_nav_on_or_after(
    connection: &mut mysql::PooledConn,
    fund_code: &str,
    nav_date: NaiveDate,
) -> Result<Option<SipOfficialNavRecord>, SipNavStoreError> {
    let row: Option<NavArchiveRow> = connection
        .exec_first(
            "SELECT fund_code, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
             CAST(unit_nav AS CHAR), source_name, source_ref, \
             DATE_FORMAT(fetched_at, '%Y-%m-%dT%H:%i:%s.%f') \
             FROM sip_official_nav_archive \
             WHERE fund_code = ? AND nav_date > ? \
             ORDER BY nav_date ASC LIMIT 1",
            (fund_code, format_date(nav_date)),
        )
        .map_err(map_store_error)?;
    row.map(decode_nav_tuple).transpose()
}

fn load_nav_by_date_transaction(
    transaction: &mut Transaction<'_>,
    fund_code: &str,
    nav_date: NaiveDate,
    for_update: bool,
) -> Result<Option<SipOfficialNavRecord>, SipNavStoreError> {
    let sql = format!(
        "SELECT fund_code, DATE_FORMAT(nav_date, '%Y-%m-%d'), \
         CAST(unit_nav AS CHAR), source_name, source_ref, \
         DATE_FORMAT(fetched_at, '%Y-%m-%dT%H:%i:%s.%f') \
         FROM sip_official_nav_archive \
         WHERE fund_code = ? AND nav_date = ?{}",
        if for_update { " FOR UPDATE" } else { "" }
    );
    let row: Option<NavArchiveRow> = transaction
        .exec_first(&sql, (fund_code, format_date(nav_date)))
        .map_err(map_store_error)?;
    row.map(decode_nav_tuple).transpose()
}

fn decode_nav_tuple(row: NavArchiveRow) -> Result<SipOfficialNavRecord, SipNavStoreError> {
    let (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) = row;
    Ok(SipOfficialNavRecord {
        fund_code,
        nav_date: parse_db_date(&nav_date)?,
        unit_nav: Decimal::from_str(&unit_nav)
            .map_err(|error| SipNavStoreError::corrupt(format!("invalid unit_nav: {error}")))?,
        source_name,
        source_ref,
        fetched_at: parse_db_timestamp(&fetched_at)?,
    })
}

fn decode_calendar_record(
    fund_code: &str,
    row: CalendarCacheRow,
) -> Result<SipCalendarCacheRecord, SipNavStoreError> {
    let (calendar, source_name, valid_from, valid_through, fetched_at, expires_at) = row;
    Ok(SipCalendarCacheRecord {
        fund_code: fund_code.to_string(),
        calendar: serde_json::from_str::<SipCalendar>(&calendar).map_err(|error| {
            SipNavStoreError::corrupt(format!("invalid calendar_json: {error}"))
        })?,
        source_name,
        valid_from: valid_from.as_deref().map(parse_db_date).transpose()?,
        valid_through: valid_through.as_deref().map(parse_db_date).transpose()?,
        fetched_at: parse_db_timestamp(&fetched_at)?,
        expires_at: expires_at.as_deref().map(parse_db_timestamp).transpose()?,
    })
}

fn parse_db_date(value: &str) -> Result<NaiveDate, SipNavStoreError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|error| SipNavStoreError::corrupt(format!("invalid date {value}: {error}")))
}

fn parse_db_timestamp(value: &str) -> Result<DateTime<Utc>, SipNavStoreError> {
    let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f").map_err(|error| {
        SipNavStoreError::corrupt(format!("invalid timestamp {value}: {error}"))
    })?;
    Ok(DateTime::from_naive_utc_and_offset(naive, Utc))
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

fn map_store_error(error: mysql::Error) -> SipNavStoreError {
    SipNavStoreError::retryable(error.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::await_holding_lock)]

    use super::*;
    use crate::sip_store::{ensure_schema, SIP_DB_TEST_LOCK};
    use chrono::{Duration, TimeZone};
    use funddesk_core::model::Nav;
    use funddesk_service::sip_nav::{
        ChinaExchangeCalendarSource, SipCalendarResolution, SipExternalFailure, SipNavBatchItem,
        SipNavLookupOutcome, SipNavLookupRequest, SipNavSource, SipNavSourceError,
        SipNavSourceFuture, SipNavSourceRequest, SipNavSourceSeries, SipOfficialNavService,
        SIP_NAV_LONG_WAIT_PROBES, SIP_NAV_WAIT_MAX_SECONDS,
    };
    use mysql::prelude::Queryable;
    use mysql::{Pool, PooledConn};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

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

    struct NavFixture {
        pool: Pool,
        codes: Vec<String>,
    }

    impl NavFixture {
        fn new(pool: &Pool, codes: &[&str]) -> Self {
            let fixture = Self {
                pool: pool.clone(),
                codes: codes.iter().map(|code| (*code).to_string()).collect(),
            };
            fixture.cleanup();
            fixture
        }

        fn cleanup(&self) {
            if let Ok(mut connection) = self.pool.get_conn() {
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

    impl Drop for NavFixture {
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

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0)
            .single()
            .unwrap()
    }

    fn at_seconds(base: DateTime<Utc>, seconds: i64) -> DateTime<Utc> {
        base + Duration::seconds(seconds)
    }

    fn request(
        request_id: &str,
        fund_code: &str,
        effective_date: NaiveDate,
        cross_border: bool,
    ) -> SipNavLookupRequest {
        SipNavLookupRequest {
            request_id: request_id.to_string(),
            fund_code: fund_code.to_string(),
            effective_date,
            cross_border,
        }
    }

    fn nav(day: NaiveDate, value: &str, cumulative: Option<&str>) -> Nav {
        Nav {
            day: day.format("%Y-%m-%d").to_string(),
            value: Decimal::from_str(value).unwrap(),
            rate: Some(Decimal::from_str("0.5").unwrap()),
            annualized_rate: Some(Decimal::from_str("1.2").unwrap()),
            cumulative_value: cumulative.map(|value| Decimal::from_str(value).unwrap()),
            source: "测试来源".to_string(),
        }
    }

    fn series(fund_code: &str, rows: Vec<Nav>) -> Result<SipNavSourceSeries, SipNavSourceError> {
        Ok(SipNavSourceSeries {
            fund_code: fund_code.to_string(),
            navs: rows,
            source_name: "官方测试源".to_string(),
            source_ref: format!("fixture:{fund_code}"),
        })
    }

    fn service(pool: &Pool, source: Arc<dyn SipNavSource>) -> SipOfficialNavService {
        SipOfficialNavService::new(
            source,
            Arc::new(ChinaExchangeCalendarSource::bundled_only()),
            Arc::new(MySqlSipNavStore::new(pool.clone())),
        )
    }

    fn outcome(item: SipNavBatchItem) -> SipNavLookupOutcome {
        item.outcome
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_01_exact_fund_code_keeps_same_name_share_classes_separate() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910001", "910002"]);
        let day = date(2026, 12, 18);
        let (source, calls) = ScriptedSource::new(move |request, _| {
            let value = if request.fund_code == "910001" {
                "1.111"
            } else {
                "2.222"
            };
            series(&request.fund_code, vec![nav(day, value, Some("9.999"))])
        });
        let service = service(&pool, source);
        let result = service
            .lookup_batch(
                vec![
                    request("a", "910001", day, false),
                    request("c", "910002", day, false),
                ],
                now(),
            )
            .await;
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let values: Vec<_> = result
            .items
            .into_iter()
            .map(|item| match outcome(item) {
                SipNavLookupOutcome::Available { nav, .. } => nav.unit_nav,
                other => panic!("unexpected outcome: {other:?}"),
            })
            .collect();
        assert_eq!(
            values,
            vec![
                Decimal::from_str("1.111").unwrap(),
                Decimal::from_str("2.222").unwrap()
            ]
        );
        assert_eq!(
            archived_unit_nav(&pool, "910001", day),
            Some(Decimal::from_str("1.111").unwrap())
        );
        assert_eq!(
            archived_unit_nav(&pool, "910002", day),
            Some(Decimal::from_str("2.222").unwrap())
        );
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_02_only_unit_nav_is_archived_and_returned() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910003"]);
        let day = date(2026, 12, 18);
        let (source, _) = ScriptedSource::new(move |request, _| {
            series(&request.fund_code, vec![nav(day, "1.2345", Some("9.8765"))])
        });
        let service = service(&pool, source);
        let result = service
            .lookup_unit_nav(request("unit", "910003", day, false), now())
            .await;
        match result {
            SipNavLookupOutcome::Available { nav, .. } => {
                assert_eq!(nav.unit_nav, Decimal::from_str("1.2345").unwrap());
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        let (unit, source_name): (String, String) = connection
            .exec_first(
                "SELECT CAST(unit_nav AS CHAR), source_name \
                 FROM sip_official_nav_archive WHERE fund_code = ? AND nav_date = ?",
                ("910003", day.format("%Y-%m-%d").to_string()),
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            Decimal::from_str(&unit).unwrap(),
            Decimal::from_str("1.2345").unwrap()
        );
        assert_eq!(source_name, "官方测试源");
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_03_archived_history_is_stable_and_never_overwritten() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910004"]);
        let first_day = date(2026, 12, 17);
        let target_day = date(2026, 12, 18);
        let (source, first_calls) = ScriptedSource::new(move |request, _| {
            series(
                &request.fund_code,
                vec![
                    nav(first_day, "1.200", None),
                    nav(target_day, "1.234", None),
                ],
            )
        });
        let first_service = service(&pool, source);
        let first = first_service
            .lookup_unit_nav(request("first", "910004", target_day, false), now())
            .await;
        assert!(matches!(first, SipNavLookupOutcome::Available { .. }));
        assert_eq!(first_calls.load(Ordering::SeqCst), 1);

        let (blocked_source, blocked_calls) = ScriptedSource::new(move |_, _| {
            Err(SipNavSourceError::Configuration(
                "归档命中时不应访问来源".to_string(),
            ))
        });
        let second_service = service(&pool, blocked_source);
        let second = second_service
            .lookup_unit_nav(
                request("second", "910004", target_day, false),
                at_seconds(now(), 10),
            )
            .await;
        match second {
            SipNavLookupOutcome::Available { nav, archive_hit } => {
                assert!(archive_hit);
                assert_eq!(nav.unit_nav, Decimal::from_str("1.234").unwrap());
                assert_eq!(nav.fetched_at, now());
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(blocked_calls.load(Ordering::SeqCst), 0);

        let store = MySqlSipNavStore::new(pool.clone());
        let conflict = SipOfficialNavRecord {
            fund_code: "910004".to_string(),
            nav_date: target_day,
            unit_nav: Decimal::from_str("9.999").unwrap(),
            source_name: "冲突来源".to_string(),
            source_ref: "conflict".to_string(),
            fetched_at: at_seconds(now(), 20),
        };
        let writes = store.archive_navs(&[conflict]).unwrap();
        match &writes[0] {
            SipNavArchiveWrite::Conflict { archived } => {
                assert_eq!(archived.unit_nav, Decimal::from_str("1.234").unwrap());
            }
            other => panic!("unexpected archive write: {other:?}"),
        }
        assert_eq!(
            archived_unit_nav(&pool, "910004", target_day),
            Some(Decimal::from_str("1.234").unwrap())
        );
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_04_qdii_delay_waits_without_using_latest_nav() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910005"]);
        let target_day = date(2026, 12, 18);
        let latest_day = date(2026, 12, 17);
        let (source, calls) = ScriptedSource::new(move |request, _| {
            series(&request.fund_code, vec![nav(latest_day, "1.234", None)])
        });
        let service = service(&pool, source);
        let first = service
            .lookup_unit_nav(request("qdii", "910005", target_day, true), now())
            .await;
        match first {
            SipNavLookupOutcome::WaitingForNav {
                retry_after_seconds,
                next_check_at,
                ..
            } => {
                assert_eq!(retry_after_seconds, 30 * 60);
                assert_eq!(next_check_at, at_seconds(now(), 30 * 60));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert_eq!(archived_unit_nav(&pool, "910005", target_day), None);
        let second = service
            .lookup_unit_nav(
                request("qdii", "910005", target_day, true),
                at_seconds(now(), 1),
            )
            .await;
        assert!(matches!(second, SipNavLookupOutcome::WaitingForNav { .. }));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_nav_05_calendar_defers_weekends_and_holidays_and_covers_2027() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910006"]);
        let (source, calls) = ScriptedSource::new(move |_, _| {
            Err(SipNavSourceError::Configuration(
                "日历测试不应访问净值来源".to_string(),
            ))
        });
        let service = service(&pool, source);
        let weekend = service.resolve_execution_date("910006", date(2026, 12, 19), false, now());
        match weekend {
            SipCalendarResolution::Deferred {
                effective_date,
                cache_hit,
                calendar,
                ..
            } => {
                assert_eq!(effective_date, date(2026, 12, 21));
                assert!(!cache_hit);
                assert!(calendar.calendar.closed_dates.contains(&date(2026, 10, 1)));
            }
            other => panic!("unexpected calendar result: {other:?}"),
        }
        let holiday = service.resolve_execution_date(
            "910006",
            date(2026, 10, 1),
            false,
            at_seconds(now(), 60),
        );
        match holiday {
            SipCalendarResolution::Deferred {
                effective_date,
                cache_hit,
                ..
            } => {
                assert_eq!(effective_date, date(2026, 10, 8));
                assert!(cache_hit);
            }
            other => panic!("unexpected calendar result: {other:?}"),
        }
        let reloaded = service.resolve_execution_date(
            "910006",
            date(2026, 12, 21),
            false,
            at_seconds(now(), 24 * 60 * 60 + 1),
        );
        match reloaded {
            SipCalendarResolution::Open {
                effective_date,
                cache_hit,
                ..
            } => {
                assert_eq!(effective_date, date(2026, 12, 21));
                assert!(!cache_hit);
            }
            other => panic!("unexpected calendar result: {other:?}"),
        }
        // 2027 年已登记国务院节假日安排：1/4（周一）为交易日，2/8（周一，春节）顺延到 2/15。
        match service.resolve_execution_date(
            "910006",
            date(2027, 1, 4),
            false,
            at_seconds(now(), 24 * 60 * 60 + 2),
        ) {
            SipCalendarResolution::Open {
                effective_date,
                cache_hit,
                calendar,
                ..
            } => {
                assert_eq!(effective_date, date(2027, 1, 4));
                assert!(!cache_hit);
                assert!(calendar.calendar.closed_dates.contains(&date(2027, 2, 8)));
                assert!(!calendar.calendar.closed_dates.contains(&date(2027, 2, 15)));
            }
            other => panic!("unexpected calendar result: {other:?}"),
        }
        match service.resolve_execution_date(
            "910006",
            date(2027, 2, 8),
            false,
            at_seconds(now(), 24 * 60 * 60 + 3),
        ) {
            SipCalendarResolution::Deferred {
                effective_date,
                cache_hit,
                ..
            } => {
                assert_eq!(effective_date, date(2027, 2, 15));
                assert!(cache_hit);
            }
            other => panic!("unexpected calendar result: {other:?}"),
        }
        // 未登记年份仍然不猜。
        assert!(matches!(
            service.resolve_execution_date(
                "910006",
                date(2028, 1, 4),
                false,
                at_seconds(now(), 24 * 60 * 60 + 4),
            ),
            SipCalendarResolution::Unavailable { .. }
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let metrics = service.metrics();
        assert_eq!(metrics.calendar_cache_hits, 2);
        assert_eq!(metrics.calendar_reloads, 3);
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_06_server_rate_limit_and_timeout_are_retryable_with_backoff() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910007"]);
        let target_day = date(2026, 12, 18);
        let (source, calls) = ScriptedSource::new(move |request, call| match call {
            0 => Err(SipNavSourceError::Retryable {
                kind: SipExternalFailure::ServerError,
                retry_after_seconds: Some(300),
                message: "HTTP 503".to_string(),
            }),
            1 => Err(SipNavSourceError::Retryable {
                kind: SipExternalFailure::RateLimited,
                retry_after_seconds: Some(60),
                message: "HTTP 429".to_string(),
            }),
            2 => Err(SipNavSourceError::Retryable {
                kind: SipExternalFailure::Timeout,
                retry_after_seconds: Some(300),
                message: "timeout".to_string(),
            }),
            _ => series(&request.fund_code, vec![nav(target_day, "1.567", None)]),
        });
        let service = service(&pool, source);
        let mut current = now();
        let first = service
            .lookup_unit_nav(request("retry", "910007", target_day, false), current)
            .await;
        let first_next = match first {
            SipNavLookupOutcome::RetryableFailure {
                kind,
                retry_after_seconds,
                next_check_at,
                ..
            } => {
                assert_eq!(kind, SipExternalFailure::ServerError);
                assert_eq!(retry_after_seconds, 300);
                next_check_at
            }
            other => panic!("unexpected outcome: {other:?}"),
        };
        let suppressed = service
            .lookup_unit_nav(
                request("retry", "910007", target_day, false),
                at_seconds(current, 1),
            )
            .await;
        assert!(matches!(
            suppressed,
            SipNavLookupOutcome::RetryableFailure {
                kind: SipExternalFailure::ServerError,
                ..
            }
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        current = first_next;
        let second_next = match service
            .lookup_unit_nav(request("retry", "910007", target_day, false), current)
            .await
        {
            SipNavLookupOutcome::RetryableFailure {
                kind,
                retry_after_seconds,
                next_check_at,
                ..
            } => {
                assert_eq!(kind, SipExternalFailure::RateLimited);
                assert_eq!(retry_after_seconds, 120);
                next_check_at
            }
            other => panic!("unexpected outcome: {other:?}"),
        };
        current = second_next;
        let third_next = match service
            .lookup_unit_nav(request("retry", "910007", target_day, false), current)
            .await
        {
            SipNavLookupOutcome::RetryableFailure {
                kind,
                retry_after_seconds,
                next_check_at,
                ..
            } => {
                assert_eq!(kind, SipExternalFailure::Timeout);
                assert_eq!(retry_after_seconds, 300);
                next_check_at
            }
            other => panic!("unexpected outcome: {other:?}"),
        };
        let recovered = service
            .lookup_unit_nav(request("retry", "910007", target_day, false), third_next)
            .await;
        assert!(matches!(recovered, SipNavLookupOutcome::Available { .. }));
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        assert_eq!(service.metrics().retryable_failures, 3);
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_07_same_fund_batch_and_later_call_reuse_one_upstream_result() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910008"]);
        let day = date(2026, 12, 18);
        let (source, calls) = ScriptedSource::new(move |request, _| {
            series(&request.fund_code, vec![nav(day, "1.888", None)])
        });
        let service = service(&pool, source);
        let batch = service
            .lookup_batch(
                vec![
                    request("user-a", "910008", day, false),
                    request("user-b", "910008", day, false),
                ],
                now(),
            )
            .await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(batch.items.iter().all(|item| matches!(
            item.outcome,
            SipNavLookupOutcome::Available {
                archive_hit: false,
                ..
            }
        )));
        let second = service
            .lookup_batch(
                vec![request("user-c", "910008", day, false)],
                at_seconds(now(), 5),
            )
            .await;
        assert!(matches!(
            second.items[0].outcome,
            SipNavLookupOutcome::Available {
                archive_hit: true,
                ..
            }
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let metrics = service.metrics();
        assert_eq!(metrics.upstream_fetches, 1);
        assert_eq!(metrics.archive_hits, 1);
    }

    #[tokio::test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    async fn t_nav_08_missing_history_backs_off_caps_and_raises_internal_alert() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let _fixture = NavFixture::new(&pool, &["910009"]);
        let target_day = date(2026, 12, 18);
        let latest_day = date(2026, 12, 17);
        let (source, calls) = ScriptedSource::new(move |request, _| {
            series(&request.fund_code, vec![nav(latest_day, "1.234", None)])
        });
        let service = service(&pool, source);
        let mut current = now();
        let mut last = None;
        for probe in 1..=SIP_NAV_LONG_WAIT_PROBES {
            let outcome = service
                .lookup_unit_nav(request("missing", "910009", target_day, false), current)
                .await;
            match &outcome {
                SipNavLookupOutcome::WaitingForNav {
                    retry_after_seconds,
                    next_check_at,
                    alert,
                    ..
                } => {
                    assert!(*retry_after_seconds <= SIP_NAV_WAIT_MAX_SECONDS);
                    if probe < SIP_NAV_LONG_WAIT_PROBES {
                        assert!(alert.is_none());
                    } else {
                        assert!(alert.is_some());
                    }
                    current = *next_check_at;
                }
                other => panic!("unexpected outcome: {other:?}"),
            }
            last = Some(outcome);
        }
        assert!(last.is_some());
        assert_eq!(
            calls.load(Ordering::SeqCst) as u32,
            SIP_NAV_LONG_WAIT_PROBES
        );
        let suppressed = service
            .lookup_unit_nav(
                request("missing", "910009", target_day, false),
                at_seconds(current, -1),
            )
            .await;
        assert!(matches!(
            suppressed,
            SipNavLookupOutcome::WaitingForNav { .. }
        ));
        assert_eq!(
            calls.load(Ordering::SeqCst) as u32,
            SIP_NAV_LONG_WAIT_PROBES
        );
        let metrics = service.metrics();
        assert_eq!(
            metrics.upstream_fetches,
            u64::from(SIP_NAV_LONG_WAIT_PROBES)
        );
        assert_eq!(metrics.probe_suppressed, 1);
        assert_eq!(metrics.alerts.len(), 1);
        assert_eq!(metrics.alerts[0].fund_code, "910009");
    }

    fn archived_unit_nav(pool: &Pool, fund_code: &str, nav_date: NaiveDate) -> Option<Decimal> {
        let mut connection = pool.get_conn().unwrap();
        let value: Option<String> = connection
            .exec_first(
                "SELECT CAST(unit_nav AS CHAR) FROM sip_official_nav_archive \
                 WHERE fund_code = ? AND nav_date = ?",
                (fund_code, nav_date.format("%Y-%m-%d").to_string()),
            )
            .unwrap();
        value.map(|value| Decimal::from_str(&value).unwrap())
    }
}
