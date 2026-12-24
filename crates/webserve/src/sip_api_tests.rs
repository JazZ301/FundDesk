use super::*;
use axum::body::{to_bytes, Body};
use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue, Method, Request};
use axum::Router;
use chrono::{DateTime, NaiveDate, Utc};
use funddesk_core::model::{Board, Fund, Holding};
use funddesk_core::provider::MarketClient;
use funddesk_core::sip::{
    SipApplyOutcome, SipBatchKey, SipBatchPosting, SipCalendar, SipFrequency, SipOccurrence,
    SipPlanOccurrence, SipPlanStatus, SipSchedule,
};
use funddesk_core::sources::Sources;
use funddesk_service as service;
use mysql::prelude::Queryable;
use mysql::Pool;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;
use uuid::Uuid;

use crate::auth;
use crate::auth::DeviceInfo;
use crate::sip_repo::{
    ApplySipPostingCommand, RegisterSipBatchCommand, SetSipHoldingCommand,
    SetSipTotalHoldingCommand, SipCacheInvalidator, SipCacheKey, SipRepoError, SipRepository,
};
use crate::sip_store::SIP_DB_TEST_LOCK;
use crate::sip_worker::SipClock;
use crate::store::Store;
use crate::{AuthMode, Config, Ctx, RegistrationMode};

struct TestClock {
    now: Mutex<DateTime<Utc>>,
}

impl TestClock {
    fn new(now: DateTime<Utc>) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }
}

impl SipClock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap_or_else(|error| error.into_inner())
    }
}

struct ApiHarness {
    pool: Pool,
    store: Store,
    app: Router,
    ctx: Arc<Ctx>,
    data_root: PathBuf,
    users: Vec<u64>,
    board_keys: Vec<String>,
    fund_codes: Vec<String>,
}

impl ApiHarness {
    fn new(now: DateTime<Utc>) -> Self {
        let url = std::env::var("FUNDDESK_SIP_TEST_MYSQL_URL")
            .expect("set FUNDDESK_SIP_TEST_MYSQL_URL to the local funddesk_sip_test database");
        let pool = Pool::new(mysql::Opts::from_url(&url).expect("valid MySQL URL"))
            .expect("connect MariaDB");
        assert_local_test_database(&pool);
        let store = Store::connect(&url).expect("connect store");
        store.ensure_schema().expect("ensure schema");
        store
            .set_setting(
                crate::sip_rollout::SIP_ROLLOUT_POLICY_SETTING,
                &crate::sip_rollout::SipRolloutPolicy::new(
                    crate::sip_rollout::SipEntryMode::Internal,
                    Vec::<u64>::new(),
                )
                .unwrap()
                .to_storage_json(),
                "test",
            )
            .expect("seed SIP rollout");
        let data_root =
            std::env::temp_dir().join(format!("funddesk-sip-api-{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&data_root).expect("create temp data root");
        let sources = Sources::from_json(include_str!(
            "../../../src-tauri/resources/data-sources.json"
        ))
        .expect("valid bundled data sources");
        let market = MarketClient::with_sources(sources).expect("market client");
        let cache = funddesk_core::cache::ResearchCache::new(&data_root);
        let quotes = Arc::new(service::QuoteHub::new(
            market.clone(),
            service::QuoteHubConfig::default(),
        ));
        let clock = Arc::new(TestClock::new(now));
        let ctx = Arc::new(Ctx {
            data_root: data_root.clone(),
            started: Instant::now(),
            market,
            cache,
            catalog: Arc::new(Mutex::new(None)),
            store: Some(store.clone()),
            redis: None,
            quotes,
            users: Mutex::new(HashMap::new()),
            token_dirs: Mutex::new(HashMap::new()),
            index_quotes: Mutex::default(),
            index_fetch: tokio::sync::Mutex::default(),
            last_indices_refresh: Mutex::default(),
            last_seen: Mutex::new(HashMap::new()),
            captchas: Mutex::new(HashMap::new()),
            rate: Mutex::new(HashMap::new()),
            login_fail: Mutex::new(HashMap::new()),
            internal_nonces: Mutex::new(HashMap::new()),
            password_sem: tokio::sync::Semaphore::new(4),
            metrics: Default::default(),
            config: Config {
                auth_mode: AuthMode::Enforce,
                registration_mode: RegistrationMode::Closed,
                sip_entry_build_enabled: true,
                sip_rollout_policy: crate::sip_rollout::SipRolloutPolicy::new(
                    crate::sip_rollout::SipEntryMode::Internal,
                    Vec::<u64>::new(),
                )
                .unwrap(),
                public_origin: "https://funddesk.test".to_string(),
                cookie_secure: false,
                auth_secret: vec![7u8; 32],
                internal_token: Some("internal-test-secret".to_string()),
                internal_port: 0,
            },
            sip_clock: clock.clone(),
        });
        let app = Router::new()
            .route("/healthz", axum::routing::get(crate::health))
            .merge(crate::sip_api::routes().layer(DefaultBodyLimit::max(SIP_API_REQUEST_MAX_BYTES)))
            .merge(crate::sync_routes())
            .route("/api/auth/logout", axum::routing::post(crate::auth_logout))
            .route(
                "/api/auth/logout-all",
                axum::routing::post(crate::auth_logout_all),
            )
            .route(
                "/internal/admin/sip-rollout",
                axum::routing::get(crate::admin_sip_rollout)
                    .post(crate::admin_set_sip_rollout)
                    .layer(DefaultBodyLimit::max(64 * 1024)),
            )
            .merge(crate::sip_api::admin_routes())
            .route(
                "/api/invoke",
                axum::routing::post(crate::invoke)
                    .layer(DefaultBodyLimit::max(crate::INVOKE_REQUEST_MAX_BYTES)),
            )
            .with_state(ctx.clone());
        Self {
            pool,
            store,
            app,
            ctx,
            data_root,
            users: Vec::new(),
            board_keys: Vec::new(),
            fund_codes: Vec::new(),
        }
    }

    fn create_user(&mut self) -> TestUser {
        let mut connection = self.pool.get_conn().expect("db connection");
        let phone = format!("197{:08}", Uuid::new_v4().as_u128() % 100_000_000);
        let board_key = format!(
            "{:032x}{:032x}",
            Uuid::new_v4().as_u128(),
            Uuid::new_v4().as_u128()
        );
        let hash_column = ["pass", "word", "_hash"].concat();
        connection
            .exec_drop(
                format!("INSERT INTO app_users (phone, {hash_column}, board_key) VALUES (?, ?, ?)"),
                (phone.as_str(), "fixture-hash", board_key.as_str()),
            )
            .expect("insert app user");
        let user_id = connection.last_insert_id();
        connection
            .exec_drop(
                "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?)",
                (board_key.as_str(), r#"{"holdings":[]}"#, 15u64),
            )
            .expect("insert web user board");
        self.users.push(user_id);
        self.board_keys.push(board_key.clone());
        let policy = crate::sip_rollout::SipRolloutPolicy::new(
            crate::sip_rollout::SipEntryMode::Internal,
            self.users.iter().copied(),
        )
        .expect("valid SIP rollout policy");
        self.store
            .set_setting(
                crate::sip_rollout::SIP_ROLLOUT_POLICY_SETTING,
                &policy.to_storage_json(),
                "test",
            )
            .expect("update SIP rollout accounts");
        drop(connection);
        let token = format!("sipapi-{}", Uuid::new_v4().simple());
        let device_id = format!("dev-{}", Uuid::new_v4().simple());
        let device = DeviceInfo {
            hash: auth::device_hash(&device_id),
            model: "Test".to_string(),
            os_name: "TestOS".to_string(),
            os_version: "1".to_string(),
            app_version: "test".to_string(),
            ip: String::new(),
            ip_hash: String::new(),
            user_agent: "sip-api-test".to_string(),
        };
        self.store
            .create_session(user_id, &auth::token_hash(&token), &device, 30)
            .expect("create session");
        TestUser {
            user_id,
            token,
            device_id,
            board_key,
        }
    }

    fn repo(&self) -> SipRepository {
        SipRepository::new(self.pool.clone())
    }

    fn register_fund(&mut self, fund_code: &str) {
        self.fund_codes.push(fund_code.to_string());
    }

    fn set_sip_rollout(
        &self,
        mode: crate::sip_rollout::SipEntryMode,
        account_ids: impl IntoIterator<Item = u64>,
    ) {
        let policy = crate::sip_rollout::SipRolloutPolicy::new(mode, account_ids)
            .expect("valid SIP rollout policy");
        self.store
            .set_setting(
                crate::sip_rollout::SIP_ROLLOUT_POLICY_SETTING,
                &policy.to_storage_json(),
                "test",
            )
            .expect("set SIP rollout");
    }

    fn rolled_back_service_surface(&self) -> Router {
        Router::new()
            .route("/healthz", axum::routing::get(crate::health))
            .merge(crate::sync_routes())
            .with_state(self.ctx.clone())
    }

    fn internal_headers(&self, actor: &str) -> HeaderMap {
        let secret = self
            .ctx
            .config
            .internal_token
            .as_deref()
            .expect("internal token");
        let timestamp = chrono::Utc::now().timestamp().to_string();
        let nonce = format!("nonce-{}", Uuid::new_v4().simple());
        let signature =
            auth::internal_actor_signature(secret.as_bytes(), actor, &timestamp, &nonce);
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        headers.insert("x-internal-token", secret.parse().expect("token header"));
        headers.insert("x-internal-actor", actor.parse().expect("actor header"));
        headers.insert(
            "x-internal-timestamp",
            timestamp.parse().expect("timestamp header"),
        );
        headers.insert("x-internal-nonce", nonce.parse().expect("nonce header"));
        headers.insert(
            "x-internal-signature",
            signature.parse().expect("signature header"),
        );
        headers
    }
}

impl Drop for ApiHarness {
    fn drop(&mut self) {
        if let Ok(mut connection) = self.pool.get_conn() {
            for user_id in &self.users {
                let _ = connection.exec_drop(
                    "DELETE FROM app_audit WHERE target = ?",
                    (format!("user#{user_id}"),),
                );
                let _ = connection
                    .exec_drop("DELETE FROM app_snapshots WHERE user_id = ?", (*user_id,));
                let _ =
                    connection.exec_drop("DELETE FROM app_sessions WHERE user_id = ?", (*user_id,));
                let _ = connection.exec_drop("DELETE FROM app_users WHERE id = ?", (*user_id,));
            }
            let _ =
                connection.exec_drop("DELETE FROM app_audit WHERE target = ?", ("sip_rollout",));
            for board_key in &self.board_keys {
                let _ = connection.exec_drop(
                    "DELETE FROM web_user_files WHERE BINARY token_hash = BINARY ?",
                    (board_key.as_str(),),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM web_users WHERE BINARY token_hash = BINARY ?",
                    (board_key.as_str(),),
                );
            }
            for fund_code in &self.fund_codes {
                let _ = connection.exec_drop(
                    "DELETE FROM sip_official_nav_archive WHERE fund_code = ?",
                    (fund_code.as_str(),),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM sip_fund_calendar_cache WHERE fund_code = ?",
                    (fund_code.as_str(),),
                );
            }
            let _ = connection.exec_drop(
                "DELETE FROM app_settings WHERE name = ?",
                (crate::sip_rollout::SIP_ROLLOUT_POLICY_SETTING,),
            );
        }
        let _ = std::fs::remove_dir_all(&self.data_root);
    }
}

#[derive(Clone)]
struct TestUser {
    user_id: u64,
    token: String,
    device_id: String,
    board_key: String,
}

impl TestUser {
    fn headers(&self) -> HeaderMap {
        headers_with_token(Some(&self.token), &self.device_id)
    }
}

fn headers_with_token(token: Option<&str>, device_id: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(
        "x-device-id",
        HeaderValue::from_str(device_id).expect("valid device id"),
    );
    headers.insert("x-requested-with", HeaderValue::from_static("funddesk"));
    if let Some(token) = token {
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("fd_session={token}")).expect("valid cookie"),
        );
    }
    headers
}

fn anonymous_headers() -> HeaderMap {
    headers_with_token(None, "dev-anonymous-0001")
}

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: Option<Value>,
) -> (StatusCode, Value) {
    call_with_response_limit(app, method, uri, headers, body, 1024 * 1024).await
}

async fn call_with_response_limit(
    app: &Router,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: Option<Value>,
    response_limit: usize,
) -> (StatusCode, Value) {
    let body = match body {
        Some(value) => Body::from(serde_json::to_vec(&value).expect("serialize body")),
        None => Body::empty(),
    };
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .body(body)
        .expect("request");
    *request.headers_mut() = headers;
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), response_limit)
        .await
        .expect("read response body");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }))
    };
    (status, value)
}

fn assert_local_test_database(pool: &Pool) {
    let mut connection = pool.get_conn().expect("db connection");
    let database: String = connection
        .query_first("SELECT DATABASE()")
        .expect("query database")
        .expect("database name");
    assert_eq!(database, "funddesk_sip_test");
    let version: String = connection
        .query_first("SELECT VERSION()")
        .expect("query version")
        .expect("version");
    assert!(
        version.starts_with("13.1.2-MariaDB"),
        "unexpected MariaDB version: {version}"
    );
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid date")
}

fn shanghai_noon(day: NaiveDate) -> DateTime<Utc> {
    day.and_hms_opt(4, 0, 0).expect("valid noon").and_utc()
}

fn unique_fund_code(prefix: &str) -> String {
    format!("{}{:06}", prefix, Uuid::new_v4().as_u128() % 1_000_000)
}

fn unique_key(prefix: &str) -> String {
    format!("{prefix}-{}", Uuid::new_v4().simple())
}

fn schedule_json(
    frequency: &str,
    weekday: Option<u8>,
    day: Option<u8>,
    start_date: &str,
    end_date: Option<&str>,
) -> Value {
    json!({
        "frequency": frequency,
        "weekday": weekday,
        "day": day,
        "startDate": start_date,
        "endDate": end_date,
    })
}

fn create_body(fund_code: &str, amount: Value, fee_rate: Option<&str>, schedule: Value) -> Value {
    let mut body = json!({
        "fundCode": fund_code,
        "amount": amount,
        "schedule": schedule,
    });
    if let Some(fee_rate) = fee_rate {
        body.as_object_mut()
            .expect("object")
            .insert("feeRate".to_string(), json!(fee_rate));
    }
    body
}

fn create_headers(user: &TestUser, key: &str) -> HeaderMap {
    let mut headers = user.headers();
    headers.insert(
        "idempotency-key",
        HeaderValue::from_str(key).expect("valid idempotency key"),
    );
    headers
}

async fn create_plan_via_api(
    h: &mut ApiHarness,
    user: &TestUser,
    fund_code: &str,
    amount: &str,
    fee_rate: Option<&str>,
    schedule: Value,
    key: &str,
) -> String {
    h.register_fund(fund_code);
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(user, key),
        Some(create_body(fund_code, json!(amount), fee_rate, schedule)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create failed: {body}");
    body["plan"]["planId"]
        .as_str()
        .expect("plan id in response")
        .to_string()
}

async fn create_daily_plan(
    h: &mut ApiHarness,
    user: &TestUser,
    fund_code: &str,
    amount: &str,
    fee_rate: Option<&str>,
    start_date: &str,
) -> String {
    create_plan_via_api(
        h,
        user,
        fund_code,
        amount,
        fee_rate,
        schedule_json("daily", None, None, start_date, None),
        &unique_key("create"),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
fn register_batch(
    repo: &SipRepository,
    user_id: u64,
    plan_id: &str,
    plan_version: u64,
    effective_date: NaiveDate,
    scheduled_dates: Vec<NaiveDate>,
    amount: &str,
    fee_rate: &str,
) {
    repo.register_batch(&RegisterSipBatchCommand {
        user_id,
        plan_id: plan_id.to_string(),
        plan_occurrence: SipPlanOccurrence {
            occurrence: SipOccurrence {
                effective_date,
                scheduled_dates,
                calendar_version: 20260101,
            },
            plan_version,
            amount: Decimal::from_str(amount).expect("amount"),
            fee_rate: Decimal::from_str(fee_rate).expect("fee rate"),
        },
    })
    .expect("register batch");
}

#[allow(clippy::too_many_arguments)]
fn apply_posting_with_nav(
    pool: &Pool,
    repo: &SipRepository,
    user_id: u64,
    plan_id: &str,
    fund_code: &str,
    effective_date: NaiveDate,
    nav_date: NaiveDate,
    nav: &str,
    amount: &str,
    fee_rate: &str,
    source_name: &str,
    source_ref: &str,
) -> SipBatchPosting {
    let mut connection = pool.get_conn().expect("db connection");
    let nav_date_text = nav_date.to_string();
    connection
        .exec_drop(
            "INSERT INTO sip_official_nav_archive \
             (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) \
             VALUES (?, ?, ?, ?, ?, NOW(3)) \
             ON DUPLICATE KEY UPDATE unit_nav = VALUES(unit_nav), \
             source_name = VALUES(source_name), source_ref = VALUES(source_ref)",
            (
                fund_code,
                nav_date_text.as_str(),
                nav,
                source_name,
                source_ref,
            ),
        )
        .expect("archive nav");
    let posting = SipBatchPosting::calculate(
        effective_date,
        nav_date,
        Decimal::from_str(nav).expect("nav"),
        Decimal::from_str(amount).expect("amount"),
        Decimal::from_str(fee_rate).expect("fee rate"),
    )
    .expect("posting");
    let result = repo
        .apply_posting(&ApplySipPostingCommand {
            user_id,
            key: SipBatchKey {
                plan_id: plan_id.to_string(),
                effective_date,
            },
            posting: posting.clone(),
        })
        .expect("apply posting");
    assert!(matches!(
        result.value.outcome,
        SipApplyOutcome::Applied { .. }
    ));
    posting
}

fn count_rows(pool: &Pool, table: &str, user_id: u64) -> u64 {
    let mut connection = pool.get_conn().expect("db connection");
    connection
        .exec_first(
            format!("SELECT COUNT(*) FROM `{table}` WHERE user_id = ?"),
            (user_id,),
        )
        .expect("count rows")
        .unwrap_or(0)
}

fn assert_error(
    status: StatusCode,
    body: &Value,
    expected_status: StatusCode,
    expected_code: &str,
) {
    assert_eq!(status, expected_status, "unexpected status: {body}");
    assert_eq!(
        body["code"].as_str(),
        Some(expected_code),
        "unexpected error body: {body}"
    );
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()),
        "missing error message: {body}"
    );
    let text = body.to_string();
    for forbidden in [
        "SELECT ",
        "INSERT ",
        "UPDATE ",
        "mysql",
        "panicked",
        "RUST_BACKTRACE",
    ] {
        assert!(
            !text.contains(forbidden),
            "error leaked internals ({forbidden}): {body}"
        );
    }
}

fn decimal_string(value: &Decimal) -> String {
    value.normalize().to_string()
}

fn unique_board_fund_code() -> String {
    format!("9{:05}", Uuid::new_v4().as_u128() % 100_000)
}

fn sync_board(holdings: Vec<Value>) -> Value {
    json!({ "holdings": holdings })
}

fn sync_holding(
    code: &str,
    shares: Option<&str>,
    cost_per_share: Option<&str>,
    groups: Option<Vec<&str>>,
) -> Value {
    let mut value = json!({
        "fund": {
            "code": code,
            "name": format!("同步基金{code}"),
            "kind": "指数型",
            "initials": "",
            "pinyin": ""
        }
    });
    let object = value.as_object_mut().expect("holding object");
    if let Some(shares) = shares {
        object.insert("shares".to_string(), json!(shares));
    }
    if let Some(cost_per_share) = cost_per_share {
        object.insert("costPerShare".to_string(), json!(cost_per_share));
    }
    if let Some(groups) = groups {
        object.insert("groups".to_string(), json!(groups));
    }
    value
}

fn sync_envelope_text(board: &Value, files: &Value) -> String {
    json!({
        "format": "funddesk-sync-v1",
        "board": board,
        "files": files,
    })
    .to_string()
}

async fn sync_upload_raw(
    h: &ApiHarness,
    user: &TestUser,
    draft: Option<String>,
    base_version: Option<u64>,
    force: bool,
) -> (StatusCode, Value) {
    let mut body = json!({
        "baseVersion": base_version,
        "force": force,
    });
    if let Some(draft) = draft {
        body.as_object_mut()
            .expect("upload body")
            .insert("draft".to_string(), json!(draft));
    }
    call(
        &h.app,
        Method::POST,
        "/api/sync/upload",
        user.headers(),
        Some(body),
    )
    .await
}

async fn sync_upload_board(
    h: &ApiHarness,
    user: &TestUser,
    board: &Value,
    files: &Value,
    base_version: Option<u64>,
    force: bool,
) -> (StatusCode, Value) {
    sync_upload_raw(
        h,
        user,
        Some(sync_envelope_text(board, files)),
        base_version,
        force,
    )
    .await
}

async fn sync_draft_state(h: &ApiHarness, user: &TestUser) -> (u64, Value, Value) {
    let (status, body) = call(&h.app, Method::GET, "/api/sync/draft", user.headers(), None).await;
    assert_eq!(status, StatusCode::OK, "draft failed: {body}");
    let envelope: Value =
        serde_json::from_str(body["text"].as_str().expect("draft text")).expect("draft envelope");
    (
        body["version"].as_u64().expect("draft version"),
        envelope["board"].clone(),
        body,
    )
}

async fn sync_download_state(h: &ApiHarness, user: &TestUser) -> (StatusCode, Value) {
    call(
        &h.app,
        Method::POST,
        "/api/sync/download",
        user.headers(),
        None,
    )
    .await
}

fn board_holding_by_code<'a>(board: &'a Value, code: &str) -> Option<&'a Value> {
    board["holdings"]
        .as_array()?
        .iter()
        .find(|holding| holding["fund"]["code"].as_str() == Some(code))
}

fn json_decimal(value: &Value) -> Option<Decimal> {
    match value {
        Value::String(text) => Decimal::from_str(text).ok(),
        Value::Number(number) => Decimal::from_str(&number.to_string()).ok(),
        _ => None,
    }
}

fn assert_board_decimal(holding: &Value, field: &str, expected: &str) {
    let actual = json_decimal(&holding[field])
        .unwrap_or_else(|| panic!("missing decimal field {field}: {holding}"));
    assert_eq!(
        decimal_string(&actual),
        decimal_string(&Decimal::from_str(expected).expect("expected decimal")),
        "field {field}: {holding}"
    );
}

async fn set_holding_via_api(
    h: &ApiHarness,
    user: &TestUser,
    fund_code: &str,
    shares: &str,
    cost_basis: Option<&str>,
) -> (StatusCode, Value) {
    let mut body = json!({ "shares": shares });
    if let Some(cost_basis) = cost_basis {
        body.as_object_mut()
            .expect("holding body")
            .insert("costBasis".to_string(), json!(cost_basis));
    }
    call(
        &h.app,
        Method::PUT,
        &format!("/api/sip/holdings/{fund_code}"),
        user.headers(),
        Some(body),
    )
    .await
}

fn register_and_apply_batch(
    h: &ApiHarness,
    user: &TestUser,
    plan_id: &str,
    fund_code: &str,
    effective_date: NaiveDate,
    amount: &str,
    nav: &str,
) -> SipBatchPosting {
    register_batch(
        &h.repo(),
        user.user_id,
        plan_id,
        1,
        effective_date,
        vec![effective_date],
        amount,
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &h.repo(),
        user.user_id,
        plan_id,
        fund_code,
        effective_date,
        effective_date,
        nav,
        amount,
        "0",
        "测试净值",
        "fixture",
    )
}

fn load_snapshot_json(h: &ApiHarness, user_id: u64, version: u64) -> Value {
    let mut connection = h.pool.get_conn().expect("db connection");
    let payload: Vec<u8> = connection
        .exec_first(
            "SELECT payload FROM app_snapshots WHERE user_id = ? AND version = ?",
            (user_id, version),
        )
        .expect("query snapshot")
        .expect("snapshot exists");
    let text = crate::gunzip(&payload).expect("gunzip snapshot");
    serde_json::from_slice(&text).expect("snapshot json")
}

fn write_snapshot_json(
    h: &ApiHarness,
    user_id: u64,
    version: u64,
    value: &Value,
    created_at: Option<&str>,
) {
    let text = serde_json::to_vec(value).expect("serialize snapshot");
    let payload = crate::gzip(&text).expect("gzip snapshot");
    let digest = crate::sha256_hex(&text);
    let bytes = text.len() as u64;
    let mut connection = h.pool.get_conn().expect("db connection");
    match created_at {
        Some(created_at) => connection
            .exec_drop(
                "UPDATE app_snapshots SET payload = ?, payload_bytes = ?, \
                 payload_sha256 = ?, created_at = ? WHERE user_id = ? AND version = ?",
                (
                    payload,
                    bytes,
                    digest.as_str(),
                    created_at,
                    user_id,
                    version,
                ),
            )
            .expect("update snapshot"),
        None => connection
            .exec_drop(
                "UPDATE app_snapshots SET payload = ?, payload_bytes = ?, \
                 payload_sha256 = ? WHERE user_id = ? AND version = ?",
                (payload, bytes, digest.as_str(), user_id, version),
            )
            .expect("update snapshot"),
    }
}

fn set_batch_applied_at(h: &ApiHarness, user_id: u64, sequence: u64, applied_at: &str) {
    let mut connection = h.pool.get_conn().expect("db connection");
    connection
        .exec_drop(
            "UPDATE sip_batches SET applied_at = ? WHERE user_id = ? AND sequence = ?",
            (applied_at, user_id, sequence),
        )
        .expect("update batch applied_at");
}

fn set_snapshot_created_at(h: &ApiHarness, user_id: u64, version: u64, created_at: &str) {
    let mut connection = h.pool.get_conn().expect("db connection");
    connection
        .exec_drop(
            "UPDATE app_snapshots SET created_at = ? WHERE user_id = ? AND version = ?",
            (created_at, user_id, version),
        )
        .expect("update snapshot created_at");
}

fn strip_snapshot_sip(h: &ApiHarness, user_id: u64, version: u64) {
    let mut snapshot = load_snapshot_json(h, user_id, version);
    snapshot
        .as_object_mut()
        .expect("snapshot object")
        .remove("sip");
    write_snapshot_json(h, user_id, version, &snapshot, None);
}

fn snapshot_baseline<'a>(snapshot: &'a Value, fund_code: &str) -> Option<&'a Value> {
    snapshot["sip"]["baselines"]
        .as_array()?
        .iter()
        .find(|item| item["fundCode"].as_str() == Some(fund_code))
}

fn manual_baseline_row(
    h: &ApiHarness,
    user_id: u64,
    fund_code: &str,
) -> Option<(String, Option<String>, u64)> {
    let mut connection = h.pool.get_conn().expect("db connection");
    let row: Option<(String, Option<String>, u64)> = connection
        .exec_first(
            "SELECT CAST(shares AS CHAR), CAST(cost_basis AS CHAR), watermark \
             FROM sip_manual_baselines WHERE user_id = ? AND fund_code = ?",
            (user_id, fund_code),
        )
        .expect("query manual baseline");
    row.map(|(shares, cost_basis, watermark)| {
        (
            Decimal::from_str(&shares)
                .expect("baseline shares")
                .normalize()
                .to_string(),
            cost_basis.map(|value| {
                Decimal::from_str(&value)
                    .expect("baseline cost basis")
                    .normalize()
                    .to_string()
            }),
            watermark,
        )
    })
}

fn batch_sequences(h: &ApiHarness, user_id: u64) -> Vec<u64> {
    let mut connection = h.pool.get_conn().expect("db connection");
    let mut sequences: Vec<u64> = connection
        .exec(
            "SELECT sequence FROM sip_batches WHERE user_id = ? AND sequence IS NOT NULL \
             ORDER BY sequence",
            (user_id,),
        )
        .expect("query batch sequences");
    sequences.sort_unstable();
    sequences
}

async fn restore_snapshot(
    h: &ApiHarness,
    user: &TestUser,
    version: u64,
    base_version: Option<u64>,
) -> (StatusCode, Value) {
    let mut body = json!({ "version": version });
    if let Some(base_version) = base_version {
        body.as_object_mut()
            .expect("restore body")
            .insert("baseVersion".to_string(), json!(base_version));
    }
    call(
        &h.app,
        Method::POST,
        "/api/sync/snapshots/restore",
        user.headers(),
        Some(body),
    )
    .await
}

async fn get_plan_json(h: &ApiHarness, user: &TestUser, plan_id: &str) -> Value {
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "get plan failed: {body}");
    body
}

struct FailingSipCache;

impl SipCacheInvalidator for FailingSipCache {
    fn invalidate(&self, _key: &SipCacheKey) -> Result<(), String> {
        Err("fixture cache unavailable".to_string())
    }
}

async fn prepare_sync_fixture(
    h: &mut ApiHarness,
    fund_a: &str,
    fund_b: &str,
) -> (TestUser, String) {
    let user = h.create_user();
    h.register_fund(fund_a);
    h.register_fund(fund_b);
    let board = sync_board(vec![
        sync_holding(fund_a, Some("100"), Some("1"), None),
        sync_holding(fund_b, Some("10"), Some("2"), None),
    ]);
    let files = json!({});
    let (status, body) = sync_upload_board(h, &user, &board, &files, Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "initial upload failed: {body}");
    let (status, body) = set_holding_via_api(h, &user, fund_a, "100", Some("100")).await;
    assert_eq!(status, StatusCode::OK, "baseline failed: {body}");
    let plan_id = create_daily_plan(h, &user, fund_a, "50", None, "2026-12-18").await;
    register_and_apply_batch(h, &user, &plan_id, fund_a, date(2026, 12, 18), "50", "1");
    (user, plan_id)
}

fn add_device_session(h: &ApiHarness, user: &TestUser, label: &str) -> TestUser {
    let token = format!("sipapi-{}-{}", label, Uuid::new_v4().simple());
    let device_id = format!("dev-{}-{}", label, Uuid::new_v4().simple());
    let device = DeviceInfo {
        hash: auth::device_hash(&device_id),
        model: "Test".to_string(),
        os_name: "TestOS".to_string(),
        os_version: "1".to_string(),
        app_version: "test".to_string(),
        ip: String::new(),
        ip_hash: String::new(),
        user_agent: "sip-api-test".to_string(),
    };
    h.store
        .create_session(user.user_id, &auth::token_hash(&token), &device, 30)
        .expect("create extra session");
    TestUser {
        user_id: user.user_id,
        token,
        device_id,
        board_key: user.board_key.clone(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_01_unauthenticated_requests_are_rejected_without_leaking_plans() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("961");
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;

    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        anonymous_headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    assert!(body.get("plans").is_none());
    assert!(!body.to_string().contains(&plan_id));

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        anonymous_headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    assert!(!body.to_string().contains(&plan_id));

    let mut create_anon = create_headers(&user, "anon-create-0001");
    create_anon.remove(header::COOKIE);
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_anon,
        Some(create_body(
            &unique_fund_code("961"),
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    assert!(body.get("plan").is_none());

    let mut pause_anon = user.headers();
    pause_anon.remove(header::COOKIE);
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/pause"),
        pause_anon,
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");

    let mut connection = h.pool.get_conn().expect("db connection");
    connection
        .exec_drop(
            "UPDATE app_sessions SET revoked_at = NOW(3) WHERE user_id = ?",
            (user.user_id,),
        )
        .expect("revoke sessions");
    drop(connection);

    let (status, body) = call(&h.app, Method::GET, "/api/sip/plans", user.headers(), None).await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_02_cross_account_access_is_scoped_to_not_found() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user_a = h.create_user();
    let user_b = h.create_user();
    let fund_code = unique_fund_code("962");
    let key = unique_key("shared");
    let plan_a = create_plan_via_api(
        &mut h,
        &user_a,
        &fund_code,
        "100",
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
        &key,
    )
    .await;
    let repo = h.repo();
    register_batch(
        &repo,
        user_a.user_id,
        &plan_a,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "100",
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &repo,
        user_a.user_id,
        &plan_a,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "2",
        "100",
        "0",
        "天天基金",
        "fixture-ref",
    );

    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        user_b.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["plans"].as_array().map(Vec::len), Some(0));

    let (status, missing_body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans/sp_000000000000000000000000",
        user_b.headers(),
        None,
    )
    .await;
    let (cross_status, cross_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_a}"),
        user_b.headers(),
        None,
    )
    .await;
    assert_eq!(cross_status, StatusCode::NOT_FOUND);
    assert_eq!(cross_status, status);
    assert_eq!(cross_body, missing_body);
    assert_error(
        cross_status,
        &cross_body,
        StatusCode::NOT_FOUND,
        "sip_plan_not_found",
    );

    let revise = json!({
        "expectedRevision": 1,
        "effectiveFrom": "2026-12-19",
        "amount": "999",
        "feeRate": "0",
        "schedule": schedule_json("daily", None, None, "2026-12-18", None),
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/versions"),
        user_b.headers(),
        Some(revise.clone()),
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_plan_not_found");

    for action in ["pause", "resume", "stop"] {
        let (status, body) = call(
            &h.app,
            Method::POST,
            &format!("/api/sip/plans/{plan_a}/{action}"),
            user_b.headers(),
            Some(json!({ "expectedRevision": 1 })),
        )
        .await;
        assert_error(status, &body, StatusCode::NOT_FOUND, "sip_plan_not_found");
    }
    let snapshot_a = repo.plan_record(user_a.user_id, &plan_a).expect("plan a");
    assert_eq!(snapshot_a.snapshot.revision, 1);
    assert_eq!(snapshot_a.snapshot.plan.versions.len(), 1);
    assert_eq!(
        snapshot_a
            .snapshot
            .plan
            .status_changes
            .last()
            .map(|change| change.status),
        None
    );

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_a}/batches"),
        user_b.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_plan_not_found");

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_a}/batches/2026-12-18"),
        user_b.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_batch_not_found");

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/batches/2026-12-18/not-debited"),
        user_b.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_batch_not_found");
    let batch_a = repo
        .plan_batch_detail(user_a.user_id, &plan_a, date(2026, 12, 18))
        .expect("batch a");
    assert_eq!(
        batch_a.batch.batch.status,
        funddesk_core::sip::SipBatchStatus::Applied
    );

    let holding_b = repo
        .holding_snapshot(user_b.user_id, &fund_code)
        .expect("holding b");
    assert_eq!(holding_b.projection.shares, Decimal::ZERO);
    assert_eq!(holding_b.account_watermark, 0);

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user_b, &key),
        Some(create_body(
            &fund_code,
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create b: {body}");
    let plan_b = body["plan"]["planId"].as_str().expect("plan b id");
    assert_ne!(plan_b, plan_a);
    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        user_b.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["plans"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["plans"][0]["planId"].as_str(), Some(plan_b));
    assert!(!body.to_string().contains(&plan_a));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_03_create_accepts_only_four_supported_frequencies() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();

    let fund_daily = unique_fund_code("963");
    h.register_fund(&fund_daily);
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("daily")),
        Some(create_body(
            &fund_daily,
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "daily: {body}");
    assert_eq!(body["plan"]["amount"].as_str(), Some("100"));
    assert_eq!(body["plan"]["feeRate"].as_str(), Some("0"));
    assert_eq!(
        body["plan"]["schedule"]["frequency"].as_str(),
        Some("daily")
    );
    assert_eq!(body["plan"]["schedule"]["weekday"], Value::Null);
    assert_eq!(body["plan"]["schedule"]["day"], Value::Null);
    assert_eq!(
        body["nextExecution"]["effectiveDate"].as_str(),
        Some("2026-12-18")
    );

    for (frequency, weekday, day, start_date, fund_prefix) in [
        ("weekly", Some(5), None, "2026-12-18", "963"),
        ("biweekly", Some(1), None, "2026-12-21", "963"),
        ("monthly", None, Some(18), "2026-12-18", "963"),
    ] {
        let fund_code = unique_fund_code(fund_prefix);
        h.register_fund(&fund_code);
        let (status, body) = call(
            &h.app,
            Method::POST,
            "/api/sip/plans",
            create_headers(&user, &unique_key("freq")),
            Some(create_body(
                &fund_code,
                json!("200"),
                Some("0.0015"),
                schedule_json(frequency, weekday, day, start_date, None),
            )),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{frequency}: {body}");
        let schedule = &body["plan"]["schedule"];
        assert_eq!(schedule["frequency"].as_str(), Some(frequency));
        assert_eq!(
            schedule["weekday"].as_u64().map(|value| value as u8),
            weekday
        );
        assert_eq!(schedule["day"].as_u64().map(|value| value as u8), day);
        assert_eq!(schedule["startDate"].as_str(), Some(start_date));
        assert!(body["plan"]["versions"]
            .as_array()
            .is_some_and(|v| v.len() == 1));
    }

    let invalid_schedules = vec![
        schedule_json("quarterly", None, None, "2026-12-18", None),
        schedule_json("yearly", None, None, "2026-12-18", None),
        schedule_json("DAILY", None, None, "2026-12-18", None),
        schedule_json("weekly", None, None, "2026-12-18", None),
        schedule_json("weekly", Some(6), None, "2026-12-18", None),
        schedule_json("weekly", Some(1), Some(18), "2026-12-18", None),
        schedule_json("biweekly", Some(0), None, "2026-12-18", None),
        schedule_json("monthly", None, None, "2026-12-18", None),
        schedule_json("monthly", None, Some(29), "2026-12-18", None),
        schedule_json("monthly", None, Some(0), "2026-12-18", None),
        schedule_json("monthly", Some(1), Some(18), "2026-12-18", None),
        schedule_json("daily", Some(1), None, "2026-12-18", None),
        schedule_json("daily", None, Some(1), "2026-12-18", None),
        schedule_json("daily", None, None, "2026-12-18", Some("2026-12-17")),
        schedule_json("daily", None, None, "2026-12-17", None),
        schedule_json("daily", None, None, "2026-02-30", None),
    ];
    for schedule in invalid_schedules {
        let (status, body) = call(
            &h.app,
            Method::POST,
            "/api/sip/plans",
            create_headers(&user, &unique_key("badfreq")),
            Some(create_body(
                &unique_fund_code("963"),
                json!("100"),
                None,
                schedule.clone(),
            )),
        )
        .await;
        assert_error(
            status,
            &body,
            StatusCode::BAD_REQUEST,
            "sip_invalid_schedule",
        );
    }
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 4);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_04_duplicate_create_with_same_idempotency_key_creates_one_plan() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("964");
    h.register_fund(&fund_code);
    let key = "create-idem-0001";
    let request_body = create_body(
        &fund_code,
        json!("100"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    let (first_status, first) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, key),
        Some(request_body.clone()),
    )
    .await;
    assert_eq!(first_status, StatusCode::CREATED, "first: {first}");
    let plan_id = first["plan"]["planId"]
        .as_str()
        .expect("plan id")
        .to_string();
    let (second_status, second) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, key),
        Some(request_body.clone()),
    )
    .await;
    assert_eq!(second_status, StatusCode::OK, "second: {second}");
    assert_eq!(second["plan"]["planId"].as_str(), Some(plan_id.as_str()));
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
    assert_eq!(count_rows(&h.pool, "sip_plan_versions", user.user_id), 1);

    let different_body = create_body(
        &fund_code,
        json!("200"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, key),
        Some(different_body),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::CONFLICT,
        "sip_idempotency_conflict",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
    let snapshot = h
        .repo()
        .plan_record(user.user_id, &plan_id)
        .expect("plan record");
    assert_eq!(
        snapshot.snapshot.plan.versions[0].amount,
        Decimal::from_str("100").unwrap()
    );

    let (status, other) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, "create-idem-0002"),
        Some(request_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "other plan: {other}");
    let other_id = other["plan"]["planId"].as_str().expect("other id");
    assert_ne!(other_id, plan_id);
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 2);

    let concurrent_key = "create-idem-0003";
    let (left, right) = tokio::join!(
        call(
            &h.app,
            Method::POST,
            "/api/sip/plans",
            create_headers(&user, concurrent_key),
            Some(request_body.clone()),
        ),
        call(
            &h.app,
            Method::POST,
            "/api/sip/plans",
            create_headers(&user, concurrent_key),
            Some(request_body.clone()),
        )
    );
    assert!(
        matches!(left.0, StatusCode::CREATED | StatusCode::OK),
        "{}",
        left.1
    );
    assert!(
        matches!(right.0, StatusCode::CREATED | StatusCode::OK),
        "{}",
        right.1
    );
    assert_eq!(left.1["plan"]["planId"], right.1["plan"]["planId"]);
    assert_ne!(left.0, right.0);
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 3);

    let user_b = h.create_user();
    let (status, body_b) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user_b, key),
        Some(request_body),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "user b: {body_b}");
    assert_ne!(body_b["plan"]["planId"].as_str(), Some(plan_id.as_str()));
    assert_eq!(count_rows(&h.pool, "sip_plans", user_b.user_id), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_05_revise_plan_applies_new_version_only_to_future_occurrences() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("965");
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    let repo = h.repo();
    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "100",
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &repo,
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "2",
        "100",
        "0",
        "天天基金",
        "fixture-ref",
    );
    let revise_body = json!({
        "expectedRevision": 1,
        "effectiveFrom": "2026-12-19",
        "amount": "200",
        "feeRate": "0.001",
        "schedule": {
            "frequency": "daily",
            "endDate": null,
        },
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/versions"),
        user.headers(),
        Some(revise_body.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "revise: {body}");
    assert_eq!(body["plan"]["revision"].as_u64(), Some(2));
    assert_eq!(body["plan"]["version"].as_u64(), Some(2));
    assert_eq!(body["plan"]["amount"].as_str(), Some("200"));
    assert_eq!(body["plan"]["feeRate"].as_str(), Some("0.001"));
    let versions = body["plan"]["versions"].as_array().expect("versions");
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0]["version"].as_u64(), Some(1));
    assert_eq!(versions[0]["amount"].as_str(), Some("100"));
    assert_eq!(versions[0]["effectiveFrom"].as_str(), Some("2026-12-18"));
    assert_eq!(versions[1]["version"].as_u64(), Some(2));
    assert_eq!(versions[1]["effectiveFrom"].as_str(), Some("2026-12-19"));
    assert_eq!(versions[1]["amount"].as_str(), Some("200"));
    assert_eq!(
        versions[1]["schedule"]["startDate"].as_str(),
        Some("2026-12-18")
    );

    let (status, batch_view) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-18"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(batch_view["batch"]["plannedAmount"].as_str(), Some("100"));
    assert_eq!(
        batch_view["batch"]["posting"]["amount"].as_str(),
        Some("100")
    );
    assert_eq!(
        batch_view["batch"]["posting"]["shares"].as_str(),
        Some("50")
    );

    let snapshot = repo.plan_record(user.user_id, &plan_id).expect("snapshot");
    let calendar = SipCalendar::standard(20260101);
    let occurrences = snapshot
        .snapshot
        .plan
        .expand(&calendar, date(2026, 12, 21))
        .expect("expand");
    let day_18 = occurrences
        .iter()
        .find(|item| item.occurrence.effective_date == date(2026, 12, 18))
        .expect("occurrence 12-18");
    assert_eq!(day_18.plan_version, 1);
    assert_eq!(day_18.amount, Decimal::from_str("100").unwrap());
    let day_21 = occurrences
        .iter()
        .find(|item| item.occurrence.effective_date == date(2026, 12, 21))
        .expect("occurrence 12-21");
    assert_eq!(day_21.plan_version, 2);
    assert_eq!(day_21.amount, Decimal::from_str("200").unwrap());
    assert_eq!(
        day_21.occurrence.scheduled_dates,
        vec![date(2026, 12, 19), date(2026, 12, 20), date(2026, 12, 21)]
    );

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/versions"),
        user.headers(),
        Some(revise_body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "duplicate revise: {body}");
    assert_eq!(body["plan"]["revision"].as_u64(), Some(2));
    assert_eq!(body["plan"]["versions"].as_array().map(Vec::len), Some(2));

    let stale = json!({
        "expectedRevision": 1,
        "effectiveFrom": "2026-12-19",
        "amount": "300",
        "schedule": { "frequency": "daily" },
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/versions"),
        user.headers(),
        Some(stale),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_revision_conflict");
    assert_eq!(body["currentRevision"].as_u64(), Some(2));

    let today_edit = json!({
        "expectedRevision": 2,
        "effectiveFrom": "2026-12-18",
        "amount": "300",
        "schedule": { "frequency": "daily" },
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/versions"),
        user.headers(),
        Some(today_edit),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_effective_date",
    );

    let replacement = json!({
        "expectedRevision": 2,
        "effectiveFrom": "2026-12-19",
        "amount": "250",
        "feeRate": "0.001",
        "schedule": { "frequency": "daily" },
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/versions"),
        user.headers(),
        Some(replacement),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "replacement: {body}");
    assert_eq!(body["plan"]["revision"].as_u64(), Some(3));
    let versions = body["plan"]["versions"].as_array().expect("versions");
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1]["version"].as_u64(), Some(3));
    assert_eq!(versions[1]["amount"].as_str(), Some("250"));

    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        3,
        date(2026, 12, 21),
        vec![date(2026, 12, 19), date(2026, 12, 20), date(2026, 12, 21)],
        "250",
        "0.001",
    );
    let retroactive = json!({
        "expectedRevision": 3,
        "effectiveFrom": "2026-12-21",
        "amount": "400",
        "schedule": { "frequency": "daily" },
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/versions"),
        user.headers(),
        Some(retroactive),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::CONFLICT,
        "sip_retroactive_conflict",
    );
    assert_eq!(body["confirmedThrough"].as_str(), Some("2026-12-21"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_06_status_changes_are_stateful_and_idempotent() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("966");
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/pause"),
        user.headers(),
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pause: {body}");
    assert_eq!(body["plan"]["status"].as_str(), Some("paused"));
    assert_eq!(body["plan"]["revision"].as_u64(), Some(2));
    assert_eq!(
        body["plan"]["statusChanges"][0]["effectiveFrom"].as_str(),
        Some("2026-12-18")
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/pause"),
        user.headers(),
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "repeat pause: {body}");
    assert_eq!(body["plan"]["revision"].as_u64(), Some(2));
    assert_eq!(
        body["plan"]["statusChanges"].as_array().map(Vec::len),
        Some(1)
    );

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/resume"),
        user.headers(),
        Some(json!({ "expectedRevision": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "resume: {body}");
    assert_eq!(body["plan"]["status"].as_str(), Some("active"));
    assert_eq!(body["plan"]["revision"].as_u64(), Some(3));
    assert_eq!(
        body["plan"]["statusChanges"][1]["effectiveFrom"].as_str(),
        Some("2026-12-19")
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/resume"),
        user.headers(),
        Some(json!({ "expectedRevision": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "repeat resume: {body}");
    assert_eq!(body["plan"]["revision"].as_u64(), Some(3));
    assert_eq!(
        body["plan"]["statusChanges"].as_array().map(Vec::len),
        Some(2)
    );

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/stop"),
        user.headers(),
        Some(json!({ "expectedRevision": 3 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "stop: {body}");
    assert_eq!(body["plan"]["status"].as_str(), Some("stopped"));
    assert_eq!(body["plan"]["revision"].as_u64(), Some(4));
    assert_eq!(
        body["plan"]["statusChanges"][2]["effectiveFrom"].as_str(),
        Some("2026-12-20")
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/stop"),
        user.headers(),
        Some(json!({ "expectedRevision": 3 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "repeat stop: {body}");
    assert_eq!(body["plan"]["revision"].as_u64(), Some(4));
    assert_eq!(
        body["plan"]["statusChanges"].as_array().map(Vec::len),
        Some(3)
    );

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/resume"),
        user.headers(),
        Some(json!({ "expectedRevision": 4 })),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_status_conflict");
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/pause"),
        user.headers(),
        Some(json!({ "expectedRevision": 4 })),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_status_conflict");

    let second_fund = unique_fund_code("966");
    let second_plan =
        create_daily_plan(&mut h, &user, &second_fund, "100", None, "2026-12-18").await;
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{second_plan}/pause"),
        user.headers(),
        Some(json!({ "expectedRevision": 7 })),
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_revision_conflict");
    assert_eq!(body["currentRevision"].as_u64(), Some(1));
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{second_plan}/pause"),
        user.headers(),
        Some(json!({ "expectedRevision": 1, "effectiveFrom": "2026-12-17" })),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_effective_date",
    );

    let snapshot = h
        .repo()
        .plan_record(user.user_id, &plan_id)
        .expect("plan record");
    assert_eq!(
        snapshot.snapshot.plan.status_on(date(2026, 12, 18)),
        SipPlanStatus::Paused
    );
    assert_eq!(
        snapshot.snapshot.plan.status_on(date(2026, 12, 19)),
        SipPlanStatus::Active
    );
    assert_eq!(
        snapshot.snapshot.plan.status_on(date(2026, 12, 20)),
        SipPlanStatus::Stopped
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_07_not_debited_only_reverses_or_skips_the_target_batch() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("967");
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    let repo = h.repo();
    repo.set_manual_holding(&SetSipHoldingCommand {
        user_id: user.user_id,
        fund_code: fund_code.clone(),
        shares: Decimal::from_str("100").unwrap(),
        cost_basis: Some(Decimal::from_str("100").unwrap()),
        submitted_watermark: 0,
    })
    .expect("manual baseline");

    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "100",
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &repo,
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "2",
        "100",
        "0",
        "天天基金",
        "fixture-ref",
    );
    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 19),
        vec![date(2026, 12, 19)],
        "100",
        "0",
    );
    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 20),
        vec![date(2026, 12, 20)],
        "100",
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &repo,
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 20),
        date(2026, 12, 20),
        "2",
        "100",
        "0",
        "天天基金",
        "fixture-ref",
    );
    let before = repo
        .holding_snapshot(user.user_id, &fund_code)
        .expect("holding");
    assert_eq!(before.projection.shares, Decimal::from_str("200").unwrap());
    assert_eq!(before.account_watermark, 2);

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-18/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "not debited: {body}");
    assert_eq!(body["changed"], Value::Bool(true));
    assert_eq!(body["batch"]["status"].as_str(), Some("reversed"));
    assert_eq!(body["batch"]["sequence"].as_u64(), Some(1));
    assert_eq!(body["batch"]["posting"]["shares"].as_str(), Some("50"));
    assert_eq!(
        body["batch"]["holdingBefore"]["shares"].as_str(),
        Some("100")
    );
    assert_eq!(
        body["batch"]["holdingAfter"]["shares"].as_str(),
        Some("100")
    );
    assert_eq!(body["holding"]["shares"].as_str(), Some("150"));
    assert_eq!(body["holding"]["costBasis"].as_str(), Some("200"));
    assert_eq!(body["holding"]["accountWatermark"].as_u64(), Some(2));

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-18/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["changed"], Value::Bool(false));
    assert_eq!(body["batch"]["status"].as_str(), Some("reversed"));
    assert_eq!(body["holding"]["shares"].as_str(), Some("150"));

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-19/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "skip pending: {body}");
    assert_eq!(body["changed"], Value::Bool(true));
    assert_eq!(body["batch"]["status"].as_str(), Some("skipped"));
    assert_eq!(body["batch"]["posting"], Value::Null);
    assert_eq!(body["holding"]["shares"].as_str(), Some("150"));
    let mut connection = h.pool.get_conn().expect("db connection");
    let job_state: Option<String> = connection
        .exec_first(
            "SELECT state FROM sip_batch_jobs \
             WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-19'",
            (user.user_id, plan_id.as_str()),
        )
        .expect("job state");
    assert_eq!(job_state.as_deref(), Some("cancelled"));
    drop(connection);
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-19/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["changed"], Value::Bool(false));
    assert_eq!(body["batch"]["status"].as_str(), Some("skipped"));

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-20"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["batch"]["status"].as_str(), Some("applied"));
    assert_eq!(
        body["batch"]["holdingBefore"]["shares"].as_str(),
        Some("100")
    );
    assert_eq!(
        body["batch"]["holdingAfter"]["shares"].as_str(),
        Some("150")
    );

    repo.set_manual_holding(&SetSipHoldingCommand {
        user_id: user.user_id,
        fund_code: fund_code.clone(),
        shares: Decimal::from_str("150").unwrap(),
        cost_basis: Some(Decimal::from_str("200").unwrap()),
        submitted_watermark: 2,
    })
    .expect("absorbed baseline");
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-20/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_batch_absorbed");
    assert_eq!(body["sequence"].as_u64(), Some(2));
    assert_eq!(body["watermark"].as_u64(), Some(2));
    let absorbed = repo
        .plan_batch_detail(user.user_id, &plan_id, date(2026, 12, 20))
        .expect("batch detail");
    assert_eq!(
        absorbed.batch.batch.status,
        funddesk_core::sip::SipBatchStatus::Applied
    );
    assert!(absorbed.batch.absorbed);

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-25/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_batch_not_found");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_08_batch_explanations_include_nav_source_and_holding_changes_without_internals() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("968");
    let plan_id = create_daily_plan(
        &mut h,
        &user,
        &fund_code,
        "1000",
        Some("0.001"),
        "2026-12-18",
    )
    .await;
    let repo = h.repo();
    repo.set_manual_holding(&SetSipHoldingCommand {
        user_id: user.user_id,
        fund_code: fund_code.clone(),
        shares: Decimal::from_str("100").unwrap(),
        cost_basis: Some(Decimal::from_str("105").unwrap()),
        submitted_watermark: 0,
    })
    .expect("manual baseline");
    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "1000",
        "0.001",
    );
    let posting = apply_posting_with_nav(
        &h.pool,
        &repo,
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "1.198",
        "1000",
        "0.001",
        "天天基金",
        "fixture-secret-ref-42",
    );
    let expected_shares = decimal_string(&posting.shares);
    let after_shares = decimal_string(&(Decimal::from_str("100").unwrap() + posting.shares));

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches?limit=10"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "batches: {body}");
    let batches = body["batches"].as_array().expect("batches array");
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    assert_eq!(batch["effectiveDate"].as_str(), Some("2026-12-18"));
    assert_eq!(batch["scheduledDates"], json!(["2026-12-18"]));
    assert_eq!(batch["status"].as_str(), Some("applied"));
    assert_eq!(batch["sequence"].as_u64(), Some(1));
    assert_eq!(batch["absorbed"], Value::Bool(false));
    assert_eq!(batch["planVersion"].as_u64(), Some(1));
    assert_eq!(batch["calendarVersion"].as_u64(), Some(20260101));
    assert_eq!(batch["plannedAmount"].as_str(), Some("1000"));
    assert_eq!(batch["plannedFeeRate"].as_str(), Some("0.001"));
    assert_eq!(batch["posting"]["navDate"].as_str(), Some("2026-12-18"));
    assert_eq!(batch["posting"]["nav"].as_str(), Some("1.198"));
    assert_eq!(batch["posting"]["navSource"].as_str(), Some("天天基金"));
    assert_eq!(batch["posting"]["amount"].as_str(), Some("1000"));
    assert_eq!(batch["posting"]["feeRate"].as_str(), Some("0.001"));
    assert_eq!(
        batch["posting"]["shares"].as_str(),
        Some(expected_shares.as_str())
    );
    assert_eq!(batch["posting"]["costBasisDelta"].as_str(), Some("1000"));
    assert_eq!(batch["holdingBefore"]["shares"].as_str(), Some("100"));
    assert_eq!(batch["holdingBefore"]["costBasis"].as_str(), Some("105"));
    assert_eq!(
        batch["holdingAfter"]["shares"].as_str(),
        Some(after_shares.as_str())
    );
    assert_eq!(batch["holdingAfter"]["costBasis"].as_str(), Some("1105"));
    assert!(batch["appliedAt"].as_str().is_some());
    assert_eq!(
        body["holding"]["shares"].as_str(),
        Some(after_shares.as_str())
    );
    assert_eq!(body["holding"]["accountWatermark"].as_u64(), Some(1));
    assert_eq!(body["holding"]["manual"]["watermark"].as_u64(), Some(0));
    assert_eq!(body["holding"]["costIncomplete"], Value::Bool(false));
    assert_eq!(body["hasMore"], Value::Bool(false));
    assert_eq!(body["nextBefore"], Value::Null);

    let response_text = body.to_string();
    for forbidden in [
        "fixture-secret-ref-42",
        "source_ref",
        "lease",
        "attempts",
        user.token.as_str(),
        auth::token_hash(&user.token).as_str(),
    ] {
        assert!(
            !response_text.contains(forbidden),
            "response leaked {forbidden}: {response_text}"
        );
    }

    let (status, single) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches/2026-12-18"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(single["batch"], *batch);

    register_batch(
        &repo,
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 21),
        vec![date(2026, 12, 21)],
        "1000",
        "0.001",
    );
    let (status, pending_page) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches?limit=1"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pending page: {pending_page}");
    assert_eq!(pending_page["hasMore"], Value::Bool(true));
    assert_eq!(pending_page["nextBefore"].as_str(), Some("2026-12-21"));
    let pending = &pending_page["batches"][0];
    assert_eq!(pending["effectiveDate"].as_str(), Some("2026-12-21"));
    assert_eq!(pending["status"].as_str(), Some("pending"));
    assert_eq!(pending["posting"], Value::Null);
    assert_eq!(pending["holdingBefore"], Value::Null);
    assert_eq!(pending["holdingAfter"], Value::Null);

    let (status, older_page) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches?limit=1&before=2026-12-21"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(older_page["hasMore"], Value::Bool(false));
    assert_eq!(older_page["nextBefore"], Value::Null);
    assert_eq!(
        older_page["batches"][0]["effectiveDate"].as_str(),
        Some("2026-12-18")
    );

    for query in ["limit=0", "limit=101", "limit=abc"] {
        let (status, body) = call(
            &h.app,
            Method::GET,
            &format!("/api/sip/plans/{plan_id}/batches?{query}"),
            user.headers(),
            None,
        )
        .await;
        assert_error(
            status,
            &body,
            StatusCode::BAD_REQUEST,
            "sip_invalid_request",
        );
    }
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches?before=2026-13-01"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_date");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_09_invalid_inputs_return_4xx_and_never_enqueue() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("969");
    let valid_schedule = schedule_json("daily", None, None, "2026-12-18", None);

    let long_fund_code = "9".repeat(300);
    let long_key = "k".repeat(129);
    let cases: Vec<(Value, Option<String>, &str)> = vec![
        (
            create_body(&fund_code, json!("-100"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_amount",
        ),
        (
            create_body(&fund_code, json!("0"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_amount",
        ),
        (
            create_body(&fund_code, json!("abc"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_amount",
        ),
        (
            create_body(&fund_code, json!("1.234"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_amount",
        ),
        (
            create_body(&fund_code, json!("100000000"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_amount",
        ),
        (
            create_body(&fund_code, json!(100), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_json",
        ),
        (
            create_body(&fund_code, json!("100"), Some("1"), valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_fee_rate",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                Some("-0.1"),
                valid_schedule.clone(),
            ),
            Some(unique_key("bad")),
            "sip_invalid_fee_rate",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                Some("0.1234567"),
                valid_schedule.clone(),
            ),
            Some(unique_key("bad")),
            "sip_invalid_fee_rate",
        ),
        (
            create_body("", json!("100"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_fund_code",
        ),
        (
            create_body(
                "12345678901234567",
                json!("100"),
                None,
                valid_schedule.clone(),
            ),
            Some(unique_key("bad")),
            "sip_invalid_fund_code",
        ),
        (
            create_body("基金900001", json!("100"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_fund_code",
        ),
        (
            create_body(&long_fund_code, json!("100"), None, valid_schedule.clone()),
            Some(unique_key("bad")),
            "sip_invalid_fund_code",
        ),
        (
            create_body(&fund_code, json!("100"), None, valid_schedule.clone()),
            None,
            "sip_invalid_idempotency_key",
        ),
        (
            create_body(&fund_code, json!("100"), None, valid_schedule.clone()),
            Some("short".to_string()),
            "sip_invalid_idempotency_key",
        ),
        (
            create_body(&fund_code, json!("100"), None, valid_schedule.clone()),
            Some(long_key.clone()),
            "sip_invalid_idempotency_key",
        ),
        (
            create_body(&fund_code, json!("100"), None, valid_schedule.clone()),
            Some("bad key!".to_string()),
            "sip_invalid_idempotency_key",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("quarterly", None, None, "2026-12-18", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("weekly", None, None, "2026-12-18", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("weekly", Some(6), None, "2026-12-18", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("monthly", None, Some(29), "2026-12-18", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("monthly", None, None, "2026-12-18", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", Some(1), None, "2026-12-18", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-12-18", Some("2026-12-17")),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-12-17", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-02-30", None),
            ),
            Some(unique_key("bad")),
            "sip_invalid_schedule",
        ),
    ];
    for (body, key, expected_code) in cases {
        let mut headers = user.headers();
        if let Some(key) = key {
            headers.insert(
                "idempotency-key",
                HeaderValue::from_str(&key).expect("header"),
            );
        }
        let (status, response) =
            call(&h.app, Method::POST, "/api/sip/plans", headers, Some(body)).await;
        assert_error(status, &response, StatusCode::BAD_REQUEST, expected_code);
    }
    let mut unknown_name = create_body(&fund_code, json!("100"), None, valid_schedule.clone());
    unknown_name
        .as_object_mut()
        .expect("object")
        .insert("name".to_string(), json!("超长计划名称".repeat(60)));
    let (status, response) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("bad")),
        Some(unknown_name),
    )
    .await;
    assert_error(
        status,
        &response,
        StatusCode::BAD_REQUEST,
        "sip_invalid_json",
    );

    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_plan_versions", user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 0);

    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    let long_plan_id = "p".repeat(65);
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{long_plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_plan_id",
    );

    let revise_cases = vec![
        (
            json!({ "effectiveFrom": "2026-12-19", "amount": "200", "schedule": { "frequency": "daily" } }),
            "sip_invalid_json",
        ),
        (
            json!({ "expectedRevision": 1, "effectiveFrom": "2026-02-30", "amount": "200", "schedule": { "frequency": "daily" } }),
            "sip_invalid_effective_date",
        ),
        (
            json!({ "expectedRevision": 1, "effectiveFrom": "2026-12-19", "amount": "-1", "schedule": { "frequency": "daily" } }),
            "sip_invalid_amount",
        ),
        (
            json!({ "expectedRevision": 1, "effectiveFrom": "2026-12-19", "amount": "200", "schedule": { "frequency": "monthly", "day": 29 } }),
            "sip_invalid_schedule",
        ),
    ];
    for (body, expected_code) in revise_cases {
        let (status, response) = call(
            &h.app,
            Method::POST,
            &format!("/api/sip/plans/{plan_id}/versions"),
            user.headers(),
            Some(body),
        )
        .await;
        assert_error(status, &response, StatusCode::BAD_REQUEST, expected_code);
    }

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches/2026-13-01"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_date");
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_id}/batches/2026-13-01/not-debited"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_date");
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}/batches?limit=0"),
        user.headers(),
        None,
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_request",
    );

    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
    assert_eq!(count_rows(&h.pool, "sip_plan_versions", user.user_id), 1);
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_api_10_plan_preview_matches_created_next_execution_without_writing() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("963");
    h.register_fund(&fund_code);
    let preview_path = "/api/sip/plans/preview";

    let (status, body) = call(
        &h.app,
        Method::POST,
        preview_path,
        anonymous_headers(),
        Some(create_body(
            &fund_code,
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    assert!(body.get("nextExecution").is_none());

    let before_preview = sip_table_row_counts(&h.pool);
    let cases = vec![
        (
            "daily",
            schedule_json("daily", None, None, "2026-12-19", None),
            Some("2026-12-21"),
            vec!["2026-12-19", "2026-12-20", "2026-12-21"],
        ),
        (
            "weekly",
            schedule_json("weekly", Some(5), None, "2026-12-18", None),
            Some("2026-12-18"),
            vec!["2026-12-18"],
        ),
        (
            "biweekly",
            schedule_json("biweekly", Some(1), None, "2026-12-21", None),
            Some("2026-12-21"),
            vec!["2026-12-21"],
        ),
        (
            "monthly",
            schedule_json("monthly", None, Some(18), "2026-12-18", None),
            Some("2026-12-18"),
            vec!["2026-12-18"],
        ),
    ];
    let mut previewed = Vec::new();
    for (label, schedule, expected_date, expected_scheduled) in &cases {
        let body = create_body(&fund_code, json!("100"), Some("0.0015"), schedule.clone());
        let (status, preview) = call(
            &h.app,
            Method::POST,
            preview_path,
            user.headers(),
            Some(body.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{label}: {preview}");
        assert_eq!(
            preview.as_object().map(|object| object.len()),
            Some(2),
            "{label}: preview only exposes asOfDate/nextExecution: {preview}"
        );
        assert_eq!(preview["asOfDate"].as_str(), Some("2026-12-18"));
        assert_eq!(
            preview["nextExecution"]["effectiveDate"].as_str(),
            *expected_date,
            "{label}: {preview}"
        );
        let scheduled: Vec<&str> = preview["nextExecution"]["scheduledDates"]
            .as_array()
            .expect("scheduledDates array")
            .iter()
            .map(|value| value.as_str().expect("date string"))
            .collect();
        assert_eq!(&scheduled, expected_scheduled, "{label}: {preview}");
        assert_eq!(preview["nextExecution"]["planVersion"], json!(1));
        assert_eq!(preview["nextExecution"]["amount"].as_str(), Some("100"));
        assert_eq!(preview["nextExecution"]["feeRate"].as_str(), Some("0.0015"));
        previewed.push((label, body, preview));
    }
    assert_eq!(
        sip_table_row_counts(&h.pool),
        before_preview,
        "preview must not write any SIP table"
    );
    for (label, body, preview) in previewed {
        let (status, created) = call(
            &h.app,
            Method::POST,
            "/api/sip/plans",
            create_headers(&user, &unique_key("preview")),
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{label}: {created}");
        assert_eq!(
            created["nextExecution"], preview["nextExecution"],
            "{label}: created nextExecution must equal preview"
        );
    }
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 4);
    assert_eq!(count_rows(&h.pool, "sip_plan_versions", user.user_id), 4);

    let default_fee = create_body(
        &fund_code,
        json!("200"),
        None,
        schedule_json("weekly", Some(1), None, "2026-12-21", None),
    );
    let (status, preview) = call(
        &h.app,
        Method::POST,
        preview_path,
        user.headers(),
        Some(default_fee.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["nextExecution"]["feeRate"].as_str(), Some("0"));
    let (status, created) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("preview-default-fee")),
        Some(default_fee),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["nextExecution"], preview["nextExecution"]);

    let cross_year = create_body(
        &fund_code,
        json!("50"),
        None,
        schedule_json("monthly", None, Some(2), "2026-12-18", None),
    );
    let (status, preview) = call(
        &h.app,
        Method::POST,
        preview_path,
        user.headers(),
        Some(cross_year.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["nextExecution"], Value::Null);
    let (status, created) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("preview-cross-year")),
        Some(cross_year),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["nextExecution"], Value::Null);
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 6);

    let invalid_cases: Vec<(Value, &str)> = vec![
        (
            create_body(
                &fund_code,
                json!(100),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_json",
        ),
        (
            create_body(
                &fund_code,
                json!(""),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_amount",
        ),
        (
            create_body(
                &fund_code,
                json!("0"),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_amount",
        ),
        (
            create_body(
                &fund_code,
                json!("-1"),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_amount",
        ),
        (
            create_body(
                &fund_code,
                json!("1.234"),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_amount",
        ),
        (
            create_body(
                &fund_code,
                json!("100000000"),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_amount",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                Some("1"),
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_fee_rate",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                Some("0.0000001"),
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_fee_rate",
        ),
        (
            create_body(
                "abc-123",
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            ),
            "sip_invalid_fund_code",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("quarterly", None, None, "2026-12-18", None),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("weekly", Some(6), None, "2026-12-18", None),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", Some(1), Some(1), "2026-12-18", None),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("monthly", Some(1), Some(18), "2026-12-18", None),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("monthly", None, Some(29), "2026-12-18", None),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-12-18", Some("2026-12-17")),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-12-17", None),
            ),
            "sip_invalid_schedule",
        ),
        (
            create_body(
                &fund_code,
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-02-30", None),
            ),
            "sip_invalid_schedule",
        ),
    ];
    for (body, expected_code) in invalid_cases {
        let (preview_status, preview_body) = call(
            &h.app,
            Method::POST,
            preview_path,
            user.headers(),
            Some(body.clone()),
        )
        .await;
        assert_error(
            preview_status,
            &preview_body,
            StatusCode::BAD_REQUEST,
            expected_code,
        );
        let (create_status, create_body) = call(
            &h.app,
            Method::POST,
            "/api/sip/plans",
            create_headers(&user, &unique_key("preview-invalid")),
            Some(body),
        )
        .await;
        assert_eq!(
            (create_status, create_body["code"].as_str()),
            (preview_status, preview_body["code"].as_str()),
            "preview/create validation mismatch for {expected_code}"
        );
    }
    let mut unknown_field = create_body(
        &fund_code,
        json!("100"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    unknown_field
        .as_object_mut()
        .expect("object")
        .insert("name".to_string(), json!("未知字段"));
    let (status, body) = call(
        &h.app,
        Method::POST,
        preview_path,
        user.headers(),
        Some(unknown_field),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_json");
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 6);
    assert_eq!(count_rows(&h.pool, "sip_plan_versions", user.user_id), 6);
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 0);

    h.set_sip_rollout(crate::sip_rollout::SipEntryMode::Off, Vec::<u64>::new());
    let (status, capability) = call(
        &h.app,
        Method::GET,
        "/api/sip/capability",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{capability}");
    assert_eq!(capability["entryEnabled"], json!(false));
    assert_eq!(capability["existingAccess"], json!(true));
    let valid = create_body(
        &fund_code,
        json!("100"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        preview_path,
        user.headers(),
        Some(valid.clone()),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::NOT_FOUND,
        "sip_entry_unavailable",
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("preview-closed")),
        Some(valid),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::NOT_FOUND,
        "sip_entry_unavailable",
    );

    h.set_sip_rollout(
        crate::sip_rollout::SipEntryMode::Internal,
        vec![user.user_id],
    );
    let fresh_user = h.create_user();
    let fresh_preview = call(
        &h.app,
        Method::POST,
        preview_path,
        fresh_user.headers(),
        Some(create_body(
            &fund_code,
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_eq!(fresh_preview.0, StatusCode::OK, "{}", fresh_preview.1);
    assert_eq!(count_rows(&h.pool, "sip_plans", fresh_user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_01_old_draft_keeps_cloud_batch_and_other_fund_changes() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let draft_board = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), Some(vec!["macd"])),
        sync_holding(&fund_b, Some("25"), Some("2.5"), Some(vec!["red"])),
    ]);
    let draft_files = json!({
        "futures-watchlist.json": "[{\"symbol\":\"GC\",\"title\":\"COMEX黄金\"}]"
    });
    let (status, body) =
        sync_upload_board(&h, &user, &draft_board, &draft_files, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "upload failed: {body}");

    let (version, board, _) = sync_draft_state(&h, &user).await;
    assert_eq!(version, 2);
    let holding_a = board_holding_by_code(&board, &fund_a).expect("fund A");
    assert_board_decimal(holding_a, "shares", "150");
    assert_board_decimal(holding_a, "costPerShare", "1");
    assert_eq!(holding_a["groups"], json!(["macd"]));
    let holding_b = board_holding_by_code(&board, &fund_b).expect("fund B");
    assert_board_decimal(holding_b, "shares", "25");
    assert_board_decimal(holding_b, "costPerShare", "2.5");
    assert_eq!(holding_b["groups"], json!(["red"]));

    let (status, draft_body) =
        call(&h.app, Method::GET, "/api/sync/draft", user.headers(), None).await;
    assert_eq!(status, StatusCode::OK);
    let envelope: Value =
        serde_json::from_str(draft_body["text"].as_str().expect("draft text")).expect("envelope");
    assert!(envelope["files"]["futures-watchlist.json"]
        .as_str()
        .is_some_and(|text| text.contains("COMEX黄金")));

    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("150"));
    assert_eq!(plan_body["holding"]["accountWatermark"], json!(1));

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    let (status, restore_body) = call(
        &h.app,
        Method::POST,
        "/api/sync/snapshots/restore",
        user.headers(),
        Some(json!({ "version": 1, "baseVersion": 2 })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "snapshot restore failed: {restore_body}"
    );
    let (version, board, _) = sync_draft_state(&h, &user).await;
    assert_eq!(version, 3);
    let holding_a = board_holding_by_code(&board, &fund_a).expect("fund A after restore");
    assert_board_decimal(holding_a, "shares", "175");
    assert_board_decimal(
        board_holding_by_code(&board, &fund_b).expect("fund B after restore"),
        "shares",
        "10",
    );
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 2);
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("175"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_02_set_total_holding_absorbs_applied_batches_without_replay() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "150", Some("150")).await;
    assert_eq!(status, StatusCode::OK, "set holding failed: {body}");
    assert_eq!(body["changed"], json!(true));
    assert_eq!(body["settledWatermark"], json!(1));
    assert_eq!(body["previousManualWatermark"], json!(0));
    assert_eq!(body["absorbedAppliedBatches"], json!(1));
    assert_eq!(body["holding"]["shares"].as_str(), Some("150"));
    assert_eq!(body["holding"]["costBasis"].as_str(), Some("150"));
    assert_eq!(body["holding"]["costPerShare"].as_str(), Some("1"));
    assert_eq!(body["holding"]["manual"]["shares"].as_str(), Some("150"));
    assert_eq!(body["holding"]["manual"]["watermark"], json!(1));
    assert_eq!(body["holding"]["accountWatermark"], json!(1));

    let mut connection = h.pool.get_conn().expect("db connection");
    let manual: (String, Option<String>, u64) = connection
        .exec_first(
            "SELECT CAST(shares AS CHAR), CAST(cost_basis AS CHAR), watermark \
             FROM sip_manual_baselines WHERE user_id = ? AND fund_code = ?",
            (user.user_id, fund_a.as_str()),
        )
        .expect("manual baseline query")
        .expect("manual baseline row");
    assert_eq!(
        Decimal::from_str(&manual.0).unwrap(),
        Decimal::from_str("150").unwrap()
    );
    assert_eq!(
        Decimal::from_str(manual.1.as_deref().unwrap()).unwrap(),
        Decimal::from_str("150").unwrap()
    );
    assert_eq!(manual.2, 1);

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(plan_body["holding"]["costBasis"].as_str(), Some("200"));
    assert_eq!(plan_body["holding"]["accountWatermark"], json!(2));
    assert_eq!(plan_body["holding"]["manual"]["watermark"], json!(1));

    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "150", Some("150")).await;
    assert_eq!(status, StatusCode::OK, "second set failed: {body}");
    assert_eq!(body["changed"], json!(true));
    assert_eq!(body["settledWatermark"], json!(2));
    assert_eq!(body["absorbedAppliedBatches"], json!(1));
    assert_eq!(body["holding"]["shares"].as_str(), Some("150"));
    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "150", Some("150")).await;
    assert_eq!(status, StatusCode::OK, "repeat set failed: {body}");
    assert_eq!(body["changed"], json!(false));
    assert_eq!(body["absorbedAppliedBatches"], json!(0));
    assert_eq!(body["holding"]["shares"].as_str(), Some("150"));

    let precise = "100.1234567890123456789012345";
    let (status, body) = set_holding_via_api(&h, &user, &fund_b, "3", Some(precise)).await;
    assert_eq!(status, StatusCode::OK, "precision set failed: {body}");
    assert_eq!(body["holding"]["costBasis"].as_str(), Some(precise));
    let expected_cps = Decimal::from_str(precise).unwrap() / Decimal::from_str("3").unwrap();
    assert_eq!(
        body["holding"]["costPerShare"].as_str(),
        Some(decimal_string(&expected_cps).as_str())
    );
    assert!(body["holding"]["costPerShare"]
        .as_str()
        .is_some_and(|value| value != "33.3745" && value.len() > 10));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_03_command_uses_arrival_watermark_and_explains_absorbed_batch() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "100", Some("100")).await;
    assert_eq!(status, StatusCode::OK, "set holding failed: {body}");
    assert_eq!(body["changed"], json!(true));
    assert_eq!(body["settledWatermark"], json!(1));
    assert_eq!(body["previousManualWatermark"], json!(0));
    assert_eq!(body["absorbedAppliedBatches"], json!(1));
    assert_eq!(body["holding"]["shares"].as_str(), Some("100"));
    assert_eq!(body["holding"]["manual"]["shares"].as_str(), Some("100"));
    assert_eq!(body["holding"]["manual"]["watermark"], json!(1));
    assert_eq!(body["holding"]["accountWatermark"], json!(1));

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("125"));
    assert_eq!(plan_body["holding"]["costBasis"].as_str(), Some("150"));
    assert_eq!(plan_body["holding"]["manual"]["watermark"], json!(1));
    assert_eq!(plan_body["holding"]["accountWatermark"], json!(2));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_04_two_devices_read_monotonic_consistent_state() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (device_a, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;
    let device_b = add_device_session(&h, &device_a, "b");

    let (status, first) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        device_a.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, second) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        device_b.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(first["holding"], second["holding"]);
    assert_eq!(first["holding"]["shares"].as_str(), Some("150"));
    assert_eq!(first["holding"]["accountWatermark"], json!(1));

    register_and_apply_batch(
        &h,
        &device_a,
        &plan_id,
        &fund_a,
        date(2026, 12, 19),
        "50",
        "2",
    );
    let (status, second_after) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        device_b.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{second_after}");
    let (status, first_after) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        device_a.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first_after}");
    assert_eq!(second_after["holding"], first_after["holding"]);
    assert_eq!(second_after["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(second_after["holding"]["accountWatermark"], json!(2));

    let (version_a, board_a, _) = sync_draft_state(&h, &device_a).await;
    let (version_b, board_b, _) = sync_draft_state(&h, &device_b).await;
    assert_eq!(version_a, 1);
    assert_eq!(version_b, 1);
    assert_eq!(board_a, board_b);
    let updated = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), None),
        sync_holding(&fund_b, Some("30"), Some("2"), None),
    ]);
    let (status, body) =
        sync_upload_board(&h, &device_a, &updated, &json!({}), Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "upload failed: {body}");
    let (version_b_after, board_b_after, _) = sync_draft_state(&h, &device_b).await;
    assert_eq!(version_b_after, 2);
    assert!(version_b_after > version_b);
    assert_board_decimal(
        board_holding_by_code(&board_b_after, &fund_a).unwrap(),
        "shares",
        "175",
    );
    assert_board_decimal(
        board_holding_by_code(&board_b_after, &fund_b).unwrap(),
        "shares",
        "30",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_05_old_client_without_sip_fields_cannot_overwrite_or_drop_batches() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let mut extra_board = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), None),
        sync_holding(&fund_b, Some("10"), Some("2"), None),
    ]);
    extra_board["sip"] = json!({ "unknownField": 1 });
    extra_board["holdings"][0]["sipWatermark"] = json!(9);
    let envelope = json!({
        "format": "funddesk-sync-v1",
        "board": extra_board,
        "files": {},
        "sip": { "futureField": true }
    })
    .to_string();
    let (status, body) = sync_upload_raw(&h, &user, Some(envelope), Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "old envelope rejected: {body}");
    let (_, board, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&board, &fund_a).unwrap(),
        "shares",
        "150",
    );
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 1);

    let changed_board = sync_board(vec![
        sync_holding(&fund_a, Some("999"), Some("1"), None),
        sync_holding(&fund_b, Some("10"), Some("2"), None),
    ]);
    let (status, body) =
        sync_upload_board(&h, &user, &changed_board, &json!({}), Some(2), false).await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_snapshot_conflict");
    assert_eq!(body["fundCode"].as_str(), Some(fund_a.as_str()));
    assert_eq!(body["reason"].as_str(), Some("holding_changed"));
    let (_, board, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&board, &fund_a).unwrap(),
        "shares",
        "150",
    );
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 1);

    let removed_board = sync_board(vec![sync_holding(&fund_b, Some("10"), Some("2"), None)]);
    let (status, body) =
        sync_upload_board(&h, &user, &removed_board, &json!({}), Some(2), false).await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_snapshot_conflict");
    assert_eq!(body["fundCode"].as_str(), Some(fund_a.as_str()));
    assert_eq!(body["reason"].as_str(), Some("fund_removed"));
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("150"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_06_offline_reconnect_pulls_server_state_without_self_appending() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let (status, download) = sync_download_state(&h, &user).await;
    assert_eq!(status, StatusCode::OK, "download failed: {download}");
    let rows = download["board"]["rows"].as_array().expect("rows");
    let row_a = rows
        .iter()
        .find(|row| row["code"].as_str() == Some(fund_a.as_str()))
        .expect("fund A row");
    assert_eq!(row_a["shares"].as_f64(), Some(150.0));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 1);

    let offline_draft = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), None),
        sync_holding(&fund_b, Some("30"), Some("2"), None),
    ]);
    let (status, body) =
        sync_upload_board(&h, &user, &offline_draft, &json!({}), Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "reconnect upload failed: {body}");
    let (_, board, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&board, &fund_a).unwrap(),
        "shares",
        "150",
    );
    assert_board_decimal(
        board_holding_by_code(&board, &fund_b).unwrap(),
        "shares",
        "30",
    );
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 1);
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("150"));
    assert_eq!(plan_body["holding"]["accountWatermark"], json!(1));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_07_local_legacy_workspace_and_other_account_are_isolated() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_code = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user_a, plan_id) = prepare_sync_fixture(&mut h, &fund_code, &fund_b).await;
    let user_b = h.create_user();
    let board_b = sync_board(vec![sync_holding(
        &fund_code,
        Some("77"),
        Some("1.5"),
        None,
    )]);
    let (status, body) = sync_upload_board(&h, &user_b, &board_b, &json!({}), Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "B upload failed: {body}");

    let legacy_key = format!(
        "{:032x}{:032x}",
        Uuid::new_v4().as_u128(),
        Uuid::new_v4().as_u128()
    );
    let legacy_board = sync_board(vec![sync_holding(
        &fund_code,
        Some("55"),
        Some("1.1"),
        None,
    )]);
    let mut connection = h.pool.get_conn().expect("db connection");
    let legacy_json = legacy_board.to_string();
    connection
        .exec_drop(
            "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?)",
            (
                legacy_key.as_str(),
                legacy_json.as_str(),
                legacy_json.len() as u64,
            ),
        )
        .expect("insert legacy board");
    drop(connection);
    h.board_keys.push(legacy_key.clone());

    let (status, a_plan) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user_a.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{a_plan}");
    assert_eq!(a_plan["holding"]["shares"].as_str(), Some("150"));
    let (status, b_plans) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        user_b.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{b_plans}");
    assert_eq!(b_plans["plans"].as_array().map(Vec::len), Some(0));

    let (_, board_a, _) = sync_draft_state(&h, &user_a).await;
    let (_, board_b_draft, _) = sync_draft_state(&h, &user_b).await;
    assert_board_decimal(
        board_holding_by_code(&board_a, &fund_code).unwrap(),
        "shares",
        "150",
    );
    assert_board_decimal(
        board_holding_by_code(&board_b_draft, &fund_code).unwrap(),
        "shares",
        "77",
    );

    let (status, body) = set_holding_via_api(&h, &user_a, &fund_code, "200", Some("200")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let b_board = sync_board(vec![sync_holding(
        &fund_code,
        Some("88"),
        Some("1.5"),
        None,
    )]);
    let (status, body) = sync_upload_board(&h, &user_b, &b_board, &json!({}), Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, board_a, _) = sync_draft_state(&h, &user_a).await;
    assert_board_decimal(
        board_holding_by_code(&board_a, &fund_code).unwrap(),
        "shares",
        "200",
    );
    let (_, board_b_draft, _) = sync_draft_state(&h, &user_b).await;
    assert_board_decimal(
        board_holding_by_code(&board_b_draft, &fund_code).unwrap(),
        "shares",
        "88",
    );
    let legacy_after: (String,) = h
        .pool
        .get_conn()
        .unwrap()
        .exec_first(
            "SELECT board_json FROM web_users WHERE BINARY token_hash = BINARY ?",
            (legacy_key.as_str(),),
        )
        .unwrap()
        .unwrap();
    assert!(legacy_after.0.contains("\"55\""));
    assert_eq!(count_rows(&h.pool, "sip_batches", user_a.user_id), 1);

    let mut legacy_headers = user_a.headers();
    legacy_headers.insert(
        header::COOKIE,
        HeaderValue::from_str(&format!("fd_session={legacy_key}")).unwrap(),
    );
    let (status, body) = call(&h.app, Method::GET, "/api/sip/plans", legacy_headers, None).await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_08_logout_keeps_cloud_plan_running_and_blocks_old_session_writes() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/auth/logout",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "logout failed: {body}");
    let token_hash = auth::token_hash(&user.token);
    for _ in 0..50 {
        if h.store
            .auth_lookup(&token_hash)
            .expect("auth lookup")
            .is_none()
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(h
        .store
        .auth_lookup(&token_hash)
        .expect("auth lookup")
        .is_none());

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    let (status, body) = sync_upload_raw(&h, &user, None, Some(1), false).await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    let fresh = add_device_session(&h, &user, "fresh");
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        fresh.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["plan"]["status"].as_str(), Some("active"));
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(plan_body["holding"]["accountWatermark"], json!(2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_09_manual_holding_and_snapshot_upload_serialize_or_reject_explicitly() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let put_headers = user.headers();
    let put_body = json!({ "shares": "200", "costBasis": "200" });
    let upload_board = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), None),
        sync_holding(&fund_b, Some("30"), Some("2"), None),
    ]);
    let upload_body = json!({
        "draft": sync_envelope_text(&upload_board, &json!({})),
        "baseVersion": 1,
        "force": false,
    });
    let put_uri = format!("/api/sip/holdings/{fund_a}");
    let (put_result, upload_result) = tokio::join!(
        call(&h.app, Method::PUT, &put_uri, put_headers, Some(put_body)),
        call(
            &h.app,
            Method::POST,
            "/api/sync/upload",
            user.headers(),
            Some(upload_body)
        )
    );
    assert_eq!(put_result.0, StatusCode::OK, "put failed: {}", put_result.1);
    assert_eq!(
        upload_result.0,
        StatusCode::OK,
        "upload failed: {}",
        upload_result.1
    );
    let (version, board, _) = sync_draft_state(&h, &user).await;
    assert_eq!(version, 2);
    assert_board_decimal(
        board_holding_by_code(&board, &fund_a).unwrap(),
        "shares",
        "200",
    );
    assert_board_decimal(
        board_holding_by_code(&board, &fund_b).unwrap(),
        "shares",
        "30",
    );
    let (status, plan_body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body}");
    assert_eq!(plan_body["holding"]["shares"].as_str(), Some("200"));
    assert_eq!(plan_body["holding"]["manual"]["watermark"], json!(1));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 1);

    let fund_c = unique_board_fund_code();
    let fund_d = unique_board_fund_code();
    let (user2, plan_id2) = prepare_sync_fixture(&mut h, &fund_c, &fund_d).await;
    let put_headers2 = user2.headers();
    let put_body2 = json!({ "shares": "200", "costBasis": "200" });
    let conflicting_board = sync_board(vec![
        sync_holding(&fund_c, Some("300"), Some("1"), None),
        sync_holding(&fund_d, Some("40"), Some("2"), None),
    ]);
    let upload_body2 = json!({
        "draft": sync_envelope_text(&conflicting_board, &json!({})),
        "baseVersion": 1,
        "force": false,
    });
    let put_uri2 = format!("/api/sip/holdings/{fund_c}");
    let (put_result2, upload_result2) = tokio::join!(
        call(
            &h.app,
            Method::PUT,
            &put_uri2,
            put_headers2,
            Some(put_body2)
        ),
        call(
            &h.app,
            Method::POST,
            "/api/sync/upload",
            user2.headers(),
            Some(upload_body2)
        )
    );
    assert_eq!(
        put_result2.0,
        StatusCode::OK,
        "put failed: {}",
        put_result2.1
    );
    assert_error(
        upload_result2.0,
        &upload_result2.1,
        StatusCode::CONFLICT,
        "sip_snapshot_conflict",
    );
    assert_eq!(upload_result2.1["reason"].as_str(), Some("holding_changed"));
    let (status, plan_body2) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id2}"),
        user2.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan_body2}");
    assert_eq!(plan_body2["holding"]["shares"].as_str(), Some("200"));
    let (_, board2, _) = sync_draft_state(&h, &user2).await;
    assert_board_decimal(
        board_holding_by_code(&board2, &fund_c).unwrap(),
        "shares",
        "200",
    );
    assert_board_decimal(
        board_holding_by_code(&board2, &fund_d).unwrap(),
        "shares",
        "10",
    );
    assert_eq!(count_rows(&h.pool, "sip_batches", user2.user_id), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_10_stale_cached_snapshot_is_invalidated_and_never_returned() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    h.register_fund(&fund_a);
    h.register_fund(&fund_b);
    let user = h.create_user();
    let board = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), None),
        sync_holding(&fund_b, Some("10"), Some("2"), None),
    ]);
    let (status, body) = sync_upload_board(&h, &user, &board, &json!({}), Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "100", Some("100")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan_id = create_daily_plan(&mut h, &user, &fund_a, "50", None, "2026-12-18").await;

    let (_, cached_board, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&cached_board, &fund_a).unwrap(),
        "shares",
        "100",
    );
    let (status, bootstrap_before) = call(
        &h.app,
        Method::POST,
        "/api/invoke",
        user.headers(),
        Some(json!({ "cmd": "bootstrap" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bootstrap_before}");
    let cached_row_a = bootstrap_before["board"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"].as_str() == Some(fund_a.as_str()))
        .expect("cached fund A row");
    assert_eq!(cached_row_a["shares"].as_f64(), Some(100.0));

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 18), "50", "1");
    let (_, board_after, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&board_after, &fund_a).unwrap(),
        "shares",
        "150",
    );
    let (status, bootstrap_after) = call(
        &h.app,
        Method::POST,
        "/api/invoke",
        user.headers(),
        Some(json!({ "cmd": "bootstrap" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bootstrap_after}");
    let row_after = bootstrap_after["board"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"].as_str() == Some(fund_a.as_str()))
        .expect("fund A row after batch");
    assert_eq!(row_after["shares"].as_f64(), Some(150.0));

    let failing_repo = SipRepository::with_cache(h.pool.clone(), Arc::new(FailingSipCache));
    let next_date = date(2026, 12, 19);
    let registered = failing_repo
        .register_batch(&RegisterSipBatchCommand {
            user_id: user.user_id,
            plan_id: plan_id.clone(),
            plan_occurrence: SipPlanOccurrence {
                occurrence: SipOccurrence {
                    effective_date: next_date,
                    scheduled_dates: vec![next_date],
                    calendar_version: 20260101,
                },
                plan_version: 1,
                amount: Decimal::from_str("50").unwrap(),
                fee_rate: Decimal::ZERO,
            },
        })
        .expect("register batch with failing cache");
    assert_eq!(
        registered.cache_warning.as_deref(),
        Some("fixture cache unavailable")
    );
    let posting = SipBatchPosting::calculate(
        next_date,
        next_date,
        Decimal::from_str("2").unwrap(),
        Decimal::from_str("50").unwrap(),
        Decimal::ZERO,
    )
    .expect("posting");
    let applied = failing_repo
        .apply_posting(&ApplySipPostingCommand {
            user_id: user.user_id,
            key: SipBatchKey {
                plan_id: plan_id.clone(),
                effective_date: next_date,
            },
            posting,
        })
        .expect("apply posting with failing cache");
    assert_eq!(
        applied.cache_warning.as_deref(),
        Some("fixture cache unavailable")
    );
    assert_eq!(applied.value.account_watermark, 2);
    assert_eq!(
        applied.value.projection.shares,
        Decimal::from_str("175").unwrap()
    );

    let (_, board_final, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&board_final, &fund_a).unwrap(),
        "shares",
        "175",
    );
    let (status, download) = sync_download_state(&h, &user).await;
    assert_eq!(status, StatusCode::OK, "{download}");
    let row_final = download["board"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["code"].as_str() == Some(fund_a.as_str()))
        .expect("fund A row final");
    assert_eq!(row_final["shares"].as_f64(), Some(175.0));

    let failed_set = failing_repo
        .set_total_holding(&SetSipTotalHoldingCommand {
            user_id: user.user_id,
            fund_code: fund_a.clone(),
            shares: Decimal::from_str("180").unwrap(),
            cost_basis: Some(Decimal::from_str("220").unwrap()),
        })
        .expect("set holding with failing cache");
    assert_eq!(
        failed_set.cache_warning.as_deref(),
        Some("fixture cache unavailable")
    );
    assert_eq!(
        failed_set.value.projection.shares,
        Decimal::from_str("180").unwrap()
    );
    let (_, board_after_failed_cache, _) = sync_draft_state(&h, &user).await;
    assert_board_decimal(
        board_holding_by_code(&board_after_failed_cache, &fund_a).unwrap(),
        "shares",
        "180",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_11_holding_command_validates_request_and_decimal_contract() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_board_fund_code();
    h.register_fund(&fund_code);
    let uri = format!("/api/sip/holdings/{fund_code}");

    let (status, body) = call(
        &h.app,
        Method::PUT,
        &uri,
        anonymous_headers(),
        Some(json!({"shares": "1"})),
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");

    let (status, body) = set_holding_via_api(&h, &user, &fund_code, "-1", None).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_holding_shares",
    );
    let (status, body) = set_holding_via_api(
        &h,
        &user,
        &fund_code,
        "1.00000000000000000000000000001",
        None,
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_holding_shares",
    );
    let (status, body) = set_holding_via_api(
        &h,
        &user,
        &fund_code,
        "100.1234567890123456789012345678",
        None,
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_holding_shares",
    );
    let (status, body) = call(
        &h.app,
        Method::PUT,
        &uri,
        user.headers(),
        Some(json!({"shares": 1, "costBasis": "1"})),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_json");
    let (status, body) = call(
        &h.app,
        Method::PUT,
        &uri,
        user.headers(),
        Some(json!({"shares": "1", "costBasis": "1", "unknown": true})),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_json");
    let (status, body) = set_holding_via_api(&h, &user, &fund_code, "1", Some("0")).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_holding_cost_basis",
    );
    let (status, body) = set_holding_via_api(&h, &user, &fund_code, "0", Some("5")).await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_holding_cost_basis",
    );
    let (status, body) = call(
        &h.app,
        Method::PUT,
        "/api/sip/holdings/bad%20code",
        user.headers(),
        Some(json!({"shares": "1"})),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_fund_code",
    );
    let (status, body) = set_holding_via_api(&h, &user, &fund_code, "0", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["changed"], json!(false));
    assert_eq!(body["holding"]["shares"].as_str(), Some("0"));
    assert_eq!(body["holding"]["costBasis"].as_str(), Some("0"));
    assert!(body["holding"]["costPerShare"].is_null());
    assert_eq!(count_rows(&h.pool, "sip_manual_baselines", user.user_id), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_01_restoring_old_snapshot_keeps_plan_and_auto_batches() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    let (status, body) = sync_upload_raw(&h, &user, None, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "upload v2 failed: {body}");

    let snapshot2 = load_snapshot_json(&h, user.user_id, 2);
    assert_eq!(snapshot2["sip"]["version"], json!(1));
    let baseline2 = snapshot_baseline(&snapshot2, &fund_a).expect("baseline in v2");
    assert_eq!(baseline2["shares"], json!("100"));
    assert_eq!(baseline2["costBasis"], json!("100"));
    assert_eq!(baseline2["watermark"], json!(0));

    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "200", Some("200")).await;
    assert_eq!(status, StatusCode::OK, "set total failed: {body}");
    assert_eq!(body["settledWatermark"], json!(2));
    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 20), "50", "2");
    let (status, body) = sync_upload_raw(&h, &user, None, Some(2), false).await;
    assert_eq!(status, StatusCode::OK, "upload v3 failed: {body}");
    let snapshot3 = load_snapshot_json(&h, user.user_id, 3);
    let baseline3 = snapshot_baseline(&snapshot3, &fund_a).expect("baseline in v3");
    assert_eq!(baseline3["shares"], json!("200"));
    assert_eq!(baseline3["watermark"], json!(2));

    let before_plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(before_plan["holding"]["shares"].as_str(), Some("225"));
    let batches_before = count_rows(&h.pool, "sip_batches", user.user_id);
    let jobs_before = count_rows(&h.pool, "sip_batch_jobs", user.user_id);
    let versions_before = count_rows(&h.pool, "sip_plan_versions", user.user_id);

    let (status, body) = restore_snapshot(&h, &user, 2, Some(3)).await;
    assert_eq!(status, StatusCode::OK, "snapshot restore failed: {body}");
    assert_eq!(body["savedVersion"], json!(4));

    let after_plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(
        after_plan["plan"]["revision"],
        before_plan["plan"]["revision"]
    );
    assert_eq!(
        after_plan["plan"]["versions"],
        before_plan["plan"]["versions"]
    );
    assert_eq!(
        after_plan["plan"]["statusChanges"],
        before_plan["plan"]["statusChanges"]
    );
    assert_eq!(after_plan["plan"]["status"].as_str(), Some("active"));
    assert_eq!(after_plan["holding"]["shares"].as_str(), Some("200"));
    assert_eq!(
        after_plan["holding"]["manual"]["shares"].as_str(),
        Some("100")
    );
    assert_eq!(
        after_plan["holding"]["manual"]["costBasis"].as_str(),
        Some("100")
    );
    assert_eq!(after_plan["holding"]["manual"]["watermark"], json!(0));
    assert_eq!(after_plan["holding"]["accountWatermark"], json!(3));
    assert_eq!(
        count_rows(&h.pool, "sip_plan_versions", user.user_id),
        versions_before
    );
    assert_eq!(
        count_rows(&h.pool, "sip_batches", user.user_id),
        batches_before
    );
    assert_eq!(
        count_rows(&h.pool, "sip_batch_jobs", user.user_id),
        jobs_before
    );
    assert_eq!(batch_sequences(&h, user.user_id), vec![1, 2, 3]);

    let snapshot4 = load_snapshot_json(&h, user.user_id, 4);
    let baseline4 = snapshot_baseline(&snapshot4, &fund_a).expect("baseline in v4");
    assert_eq!(baseline4["shares"], json!("100"));
    assert_eq!(baseline4["costBasis"], json!("100"));
    assert_eq!(baseline4["watermark"], json!(0));
    assert_board_decimal(
        board_holding_by_code(&snapshot4["board"], &fund_a).expect("fund A in v4 board"),
        "shares",
        "200",
    );

    let (version, board, _) = sync_draft_state(&h, &user).await;
    assert_eq!(version, 4);
    assert_board_decimal(
        board_holding_by_code(&board, &fund_a).expect("fund A draft"),
        "shares",
        "200",
    );

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 21), "50", "2");
    let next_plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(next_plan["holding"]["shares"].as_str(), Some("225"));
    assert_eq!(next_plan["holding"]["manual"]["watermark"], json!(0));
    assert_eq!(next_plan["holding"]["accountWatermark"], json!(4));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_02_legacy_snapshot_without_watermark_migrates_conservatively() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);

    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let user = h.create_user();
    h.register_fund(&fund_a);
    h.register_fund(&fund_b);
    let board = sync_board(vec![
        sync_holding(&fund_a, Some("100"), Some("1"), None),
        sync_holding(&fund_b, Some("10"), Some("2"), None),
    ]);
    let (status, body) = sync_upload_board(&h, &user, &board, &json!({}), Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "initial upload failed: {body}");
    strip_snapshot_sip(&h, user.user_id, 1);
    set_snapshot_created_at(&h, user.user_id, 1, "2026-12-17 08:00:00.000");
    let snapshot1 = load_snapshot_json(&h, user.user_id, 1);
    assert!(snapshot1.get("sip").is_none());

    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "100", Some("100")).await;
    assert_eq!(status, StatusCode::OK, "baseline failed: {body}");
    let plan_id = create_daily_plan(&mut h, &user, &fund_a, "50", None, "2026-12-18").await;
    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 18), "50", "1");
    set_batch_applied_at(&h, user.user_id, 1, "2026-12-18 10:00:00.000");
    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "150", Some("150")).await;
    assert_eq!(status, StatusCode::OK, "absorb failed: {body}");
    assert_eq!(body["settledWatermark"], json!(1));
    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    set_batch_applied_at(&h, user.user_id, 2, "2026-12-18 11:00:00.000");
    assert_eq!(
        manual_baseline_row(&h, user.user_id, &fund_a),
        Some(("150".to_string(), Some("150".to_string()), 1))
    );

    let (status, body) = restore_snapshot(&h, &user, 1, Some(1)).await;
    assert_eq!(status, StatusCode::OK, "legacy restore failed: {body}");
    assert_eq!(body["savedVersion"], json!(2));
    let plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(plan["holding"]["manual"]["shares"].as_str(), Some("100"));
    assert_eq!(plan["holding"]["manual"]["costBasis"].as_str(), Some("100"));
    assert_eq!(plan["holding"]["manual"]["watermark"], json!(0));
    assert_eq!(plan["holding"]["accountWatermark"], json!(2));
    assert_eq!(plan["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 2);
    assert_eq!(batch_sequences(&h, user.user_id), vec![1, 2]);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 2);
    let migrated = load_snapshot_json(&h, user.user_id, 2);
    assert_eq!(migrated["sip"]["version"], json!(1));
    let migrated_baseline = snapshot_baseline(&migrated, &fund_a).expect("migrated baseline");
    assert_eq!(migrated_baseline["shares"], json!("100"));
    assert_eq!(migrated_baseline["costBasis"], json!("100"));
    assert_eq!(migrated_baseline["watermark"], json!(0));

    let fund_c = unique_board_fund_code();
    let user2 = h.create_user();
    h.register_fund(&fund_c);
    let board2 = sync_board(vec![sync_holding(&fund_c, Some("100"), Some("1"), None)]);
    let (status, body) = sync_upload_board(&h, &user2, &board2, &json!({}), Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "user2 upload failed: {body}");
    let (status, body) = set_holding_via_api(&h, &user2, &fund_c, "100", Some("100")).await;
    assert_eq!(status, StatusCode::OK, "user2 baseline failed: {body}");
    let plan_id2 = create_daily_plan(&mut h, &user2, &fund_c, "50", None, "2026-12-18").await;
    register_and_apply_batch(
        &h,
        &user2,
        &plan_id2,
        &fund_c,
        date(2026, 12, 18),
        "50",
        "1",
    );
    set_batch_applied_at(&h, user2.user_id, 1, "2026-12-18 10:00:00.000");
    let (status, body) = sync_upload_raw(&h, &user2, None, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "user2 upload v2 failed: {body}");
    strip_snapshot_sip(&h, user2.user_id, 2);
    set_snapshot_created_at(&h, user2.user_id, 2, "2026-12-18 12:00:00.000");
    register_and_apply_batch(
        &h,
        &user2,
        &plan_id2,
        &fund_c,
        date(2026, 12, 19),
        "50",
        "2",
    );
    set_batch_applied_at(&h, user2.user_id, 2, "2026-12-18 13:00:00.000");
    let (status, body) = set_holding_via_api(&h, &user2, &fund_c, "180", Some("180")).await;
    assert_eq!(status, StatusCode::OK, "user2 absorb failed: {body}");
    assert_eq!(body["settledWatermark"], json!(2));

    let (status, body) = restore_snapshot(&h, &user2, 2, Some(2)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "user2 legacy restore failed: {body}"
    );
    let plan2 = get_plan_json(&h, &user2, &plan_id2).await;
    assert_eq!(plan2["holding"]["manual"]["shares"].as_str(), Some("150"));
    assert_eq!(
        plan2["holding"]["manual"]["costBasis"].as_str(),
        Some("150")
    );
    assert_eq!(plan2["holding"]["manual"]["watermark"], json!(1));
    assert_eq!(plan2["holding"]["accountWatermark"], json!(2));
    assert_eq!(plan2["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(batch_sequences(&h, user2.user_id), vec![1, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_03_restore_serializes_with_posting_holding_command_and_draft_import() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);

    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;
    let (status, body) = sync_upload_raw(&h, &user, None, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "upload v2 failed: {body}");
    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "150", Some("150")).await;
    assert_eq!(status, StatusCode::OK, "set total failed: {body}");
    assert_eq!(body["settledWatermark"], json!(1));
    register_batch(
        &h.repo(),
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 19),
        vec![date(2026, 12, 19)],
        "50",
        "0",
    );
    let posting = SipBatchPosting::calculate(
        date(2026, 12, 19),
        date(2026, 12, 19),
        Decimal::from_str("2").expect("nav"),
        Decimal::from_str("50").expect("amount"),
        Decimal::ZERO,
    )
    .expect("posting");
    let repo = h.repo();
    let user_id = user.user_id;
    let posting_plan = plan_id.clone();
    let posting_thread = posting.clone();
    let apply_handle = tokio::task::spawn_blocking(move || {
        repo.apply_posting(&ApplySipPostingCommand {
            user_id,
            key: SipBatchKey {
                plan_id: posting_plan,
                effective_date: date(2026, 12, 19),
            },
            posting: posting_thread,
        })
    });
    let (restore_result, apply_result) =
        tokio::join!(restore_snapshot(&h, &user, 2, Some(2)), apply_handle);
    let (status, body) = restore_result;
    assert_eq!(status, StatusCode::OK, "concurrent restore failed: {body}");
    let applied = apply_result.expect("posting task").expect("posting result");
    assert!(matches!(
        applied.value.outcome,
        SipApplyOutcome::Applied { sequence: 2 }
    ));
    let plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(plan["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(plan["holding"]["manual"]["shares"].as_str(), Some("100"));
    assert_eq!(plan["holding"]["manual"]["watermark"], json!(0));
    assert_eq!(plan["holding"]["accountWatermark"], json!(2));
    assert_eq!(batch_sequences(&h, user.user_id), vec![1, 2]);

    let fund_c = unique_board_fund_code();
    let fund_d = unique_board_fund_code();
    let (user2, _plan_id2) = prepare_sync_fixture(&mut h, &fund_c, &fund_d).await;
    let (status, body) = sync_upload_raw(&h, &user2, None, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "user2 upload v2 failed: {body}");
    let (status, body) = set_holding_via_api(&h, &user2, &fund_c, "160", Some("160")).await;
    assert_eq!(status, StatusCode::OK, "user2 set total failed: {body}");
    let (put_result, restore_result) = tokio::join!(
        set_holding_via_api(&h, &user2, &fund_c, "300", Some("300")),
        restore_snapshot(&h, &user2, 2, Some(2))
    );
    assert_eq!(put_result.0, StatusCode::OK, "put failed: {}", put_result.1);
    assert_eq!(
        restore_result.0,
        StatusCode::OK,
        "restore failed: {}",
        restore_result.1
    );
    let plan2 = get_plan_json(&h, &user2, &_plan_id2).await;
    let manual_shares = plan2["holding"]["manual"]["shares"]
        .as_str()
        .expect("manual shares");
    let manual_watermark = plan2["holding"]["manual"]["watermark"]
        .as_u64()
        .expect("manual watermark");
    let holding_shares = plan2["holding"]["shares"].as_str().expect("holding shares");
    let restore_last = manual_shares == "100" && manual_watermark == 0 && holding_shares == "150";
    let holding_last = manual_shares == "300" && manual_watermark == 1 && holding_shares == "300";
    assert!(
        restore_last || holding_last,
        "mixed restore/holding state: {plan2}"
    );
    assert_eq!(plan2["holding"]["accountWatermark"], json!(1));
    assert_eq!(batch_sequences(&h, user2.user_id), vec![1]);
    register_and_apply_batch(
        &h,
        &user2,
        &_plan_id2,
        &fund_c,
        date(2026, 12, 19),
        "50",
        "2",
    );
    let plan2_next = get_plan_json(&h, &user2, &_plan_id2).await;
    let expected_next = if restore_last { "175" } else { "325" };
    assert_eq!(
        plan2_next["holding"]["shares"].as_str(),
        Some(expected_next)
    );
    assert_eq!(
        plan2_next["holding"]["manual"]["watermark"],
        json!(manual_watermark)
    );

    let fund_e = unique_board_fund_code();
    let fund_f = unique_board_fund_code();
    let (user3, plan_id3) = prepare_sync_fixture(&mut h, &fund_e, &fund_f).await;
    let draft_board = sync_board(vec![
        sync_holding(&fund_e, Some("150"), Some("1"), None),
        sync_holding(&fund_f, Some("20"), Some("2"), None),
    ]);
    let (locked_tx, locked_rx) = tokio::sync::oneshot::channel::<()>();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
    let pool = h.pool.clone();
    let holder_user_id = user3.user_id;
    let holder = std::thread::spawn(move || {
        let mut tx = pool
            .start_transaction(mysql::TxOpts::default())
            .expect("tx");
        let _: Option<u8> = tx
            .exec_first(
                "SELECT 1 FROM app_users WHERE id = ? FOR UPDATE",
                (holder_user_id,),
            )
            .expect("lock account");
        locked_tx.send(()).expect("signal lock");
        let _ = release_rx.blocking_recv();
        let _ = tx.rollback();
    });
    locked_rx.await.expect("account lock acquired");

    let app_draft = h.app.clone();
    let headers_draft = user3.headers();
    let draft_body = json!({
        "text": sync_envelope_text(&draft_board, &json!({})),
        "baseVersion": 1,
    });
    let draft_task = tokio::spawn(async move {
        call(
            &app_draft,
            Method::POST,
            "/api/sync/restore",
            headers_draft,
            Some(draft_body),
        )
        .await
    });
    let app_restore = h.app.clone();
    let headers_restore = user3.headers();
    let restore_task = tokio::spawn(async move {
        call(
            &app_restore,
            Method::POST,
            "/api/sync/snapshots/restore",
            headers_restore,
            Some(json!({ "version": 1, "baseVersion": 1 })),
        )
        .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        !draft_task.is_finished(),
        "local draft import must wait for the account lock"
    );
    assert!(
        !restore_task.is_finished(),
        "snapshot restore must wait for the account lock"
    );
    release_tx.send(()).expect("release lock");
    holder.join().expect("holder thread");
    let draft_result = tokio::time::timeout(std::time::Duration::from_secs(5), draft_task)
        .await
        .expect("draft timeout")
        .expect("draft join");
    assert_eq!(
        draft_result.0,
        StatusCode::OK,
        "draft import failed: {}",
        draft_result.1
    );
    let restore_result = tokio::time::timeout(std::time::Duration::from_secs(5), restore_task)
        .await
        .expect("restore timeout")
        .expect("restore join");
    assert_eq!(
        restore_result.0,
        StatusCode::OK,
        "snapshot restore failed: {}",
        restore_result.1
    );
    let plan3 = get_plan_json(&h, &user3, &plan_id3).await;
    assert_eq!(plan3["holding"]["shares"].as_str(), Some("150"));
    assert_eq!(plan3["holding"]["manual"]["watermark"], json!(0));
    assert_eq!(batch_sequences(&h, user3.user_id), vec![1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_04_other_account_backup_import_stays_on_safe_path_without_queue() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user_a, _plan_a) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;
    let (_, draft_body) = call(
        &h.app,
        Method::GET,
        "/api/sync/draft",
        user_a.headers(),
        None,
    )
    .await;
    let a_draft_text = draft_body["text"].as_str().expect("draft text").to_string();
    let a_snapshot_text =
        serde_json::to_string(&load_snapshot_json(&h, user_a.user_id, 1)).expect("snapshot text");
    let a_plan_before = get_plan_json(&h, &user_a, &_plan_a).await;
    let a_batches_before = count_rows(&h.pool, "sip_batches", user_a.user_id);

    let user_b = h.create_user();
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sync/restore",
        user_b.headers(),
        Some(json!({ "text": a_draft_text, "baseVersion": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "draft restore failed: {body}");
    let (status, body) = sync_upload_raw(&h, &user_b, None, Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "upload failed: {body}");
    let (_, board_b, _) = sync_draft_state(&h, &user_b).await;
    assert_board_decimal(
        board_holding_by_code(&board_b, &fund_a).expect("fund A copied as board data"),
        "shares",
        "150",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user_b.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batches", user_b.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user_b.user_id), 0);
    assert_eq!(
        count_rows(&h.pool, "sip_manual_baselines", user_b.user_id),
        0
    );
    assert_eq!(count_rows(&h.pool, "sip_account_state", user_b.user_id), 0);

    let a_plan_after = get_plan_json(&h, &user_a, &_plan_a).await;
    assert_eq!(
        a_plan_after["holding"]["shares"],
        a_plan_before["holding"]["shares"]
    );
    assert_eq!(
        count_rows(&h.pool, "sip_batches", user_a.user_id),
        a_batches_before
    );

    let user_c = h.create_user();
    let fund_c = unique_board_fund_code();
    h.register_fund(&fund_c);
    let forged = json!({
        "format": "funddesk-sync-v1",
        "board": sync_board(vec![sync_holding(&fund_c, Some("999"), Some("9"), None)]),
        "files": {},
        "sip": {
            "version": 1,
            "baselines": [{
                "fundCode": fund_c,
                "shares": "999",
                "costBasis": "8991",
                "watermark": 7
            }]
        }
    });
    let (status, body) =
        sync_upload_raw(&h, &user_c, Some(forged.to_string()), Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "forged upload failed: {body}");
    assert_eq!(
        count_rows(&h.pool, "sip_manual_baselines", user_c.user_id),
        0
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user_c.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batches", user_c.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user_c.user_id), 0);
    let server_snapshot = load_snapshot_json(&h, user_c.user_id, 1);
    assert_eq!(server_snapshot["sip"]["version"], json!(1));
    assert!(server_snapshot["sip"]["baselines"]
        .as_array()
        .expect("baselines array")
        .is_empty());

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sync/restore",
        user_c.headers(),
        Some(json!({ "text": a_snapshot_text, "baseVersion": 1 })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "snapshot text import failed: {body}"
    );
    assert_eq!(
        count_rows(&h.pool, "sip_manual_baselines", user_c.user_id),
        0
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user_c.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batches", user_c.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user_c.user_id), 0);

    let fund_e = unique_board_fund_code();
    let fund_f = unique_board_fund_code();
    let (user_d, _plan_d) = prepare_sync_fixture(&mut h, &fund_e, &fund_f).await;
    let local_backup = json!({
        "version": 4,
        "board": {
            "holdings": [sync_holding(&fund_e, Some("999"), Some("9"), None)]
        }
    });
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/invoke",
        user_d.headers(),
        Some(json!({
            "cmd": "restore_board_backup",
            "args": { "text": local_backup.to_string() }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "local backup import failed: {body}");
    assert_eq!(count_rows(&h.pool, "sip_batches", user_d.user_id), 1);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user_d.user_id), 1);
    assert_eq!(
        manual_baseline_row(&h, user_d.user_id, &fund_e),
        Some(("100".to_string(), Some("100".to_string()), 0))
    );
    let (status, body) = sync_upload_raw(&h, &user_d, None, Some(1), false).await;
    assert_error(status, &body, StatusCode::CONFLICT, "sip_snapshot_conflict");
    assert_eq!(body["fundCode"].as_str(), Some(fund_e.as_str()));
    assert_eq!(body["reason"].as_str(), Some("holding_changed"));
    assert_eq!(count_rows(&h.pool, "sip_batches", user_d.user_id), 1);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user_d.user_id), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_05_deleting_local_client_data_and_logout_keeps_cloud_plan_running() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;

    let other_device = add_device_session(&h, &user, "other");
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/auth/logout-all",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "logout-all failed: {body}");
    for session in [&user, &other_device] {
        let token_hash = auth::token_hash(&session.token);
        for _ in 0..50 {
            if h.store
                .auth_lookup(&token_hash)
                .expect("auth lookup")
                .is_none()
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(h
            .store
            .auth_lookup(&token_hash)
            .expect("auth lookup")
            .is_none());
    }
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");

    h.ctx
        .users
        .lock()
        .expect("users lock")
        .remove(&Ctx::account_key(user.user_id));
    let _ = std::fs::remove_dir_all(
        h.data_root
            .join("users")
            .join(crate::user_directory_name(&user.board_key)),
    );

    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    let fresh = add_device_session(&h, &user, "fresh-after-local-delete");
    let plan = get_plan_json(&h, &fresh, &plan_id).await;
    assert_eq!(plan["plan"]["status"].as_str(), Some("active"));
    assert_eq!(plan["plan"]["revision"], json!(1));
    assert_eq!(plan["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(plan["holding"]["accountWatermark"], json!(2));
    let (_, board, _) = sync_draft_state(&h, &fresh).await;
    assert_board_decimal(
        board_holding_by_code(&board, &fund_a).expect("fund A"),
        "shares",
        "175",
    );

    let other_after = add_device_session(&h, &user, "other-after-password-change");
    h.store
        .update_password(user.user_id, "changed-fixture-hash", false, None)
        .expect("update password hash");
    h.store
        .revoke_other_sessions(user.user_id, &auth::token_hash(&fresh.token));
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        other_after.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");
    let plan_after_change = get_plan_json(&h, &fresh, &plan_id).await;
    assert_eq!(plan_after_change["plan"]["status"].as_str(), Some("active"));
    assert_eq!(plan_after_change["holding"]["shares"].as_str(), Some("175"));
    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 20), "50", "2");
    let plan_after_next = get_plan_json(&h, &fresh, &plan_id).await;
    assert_eq!(plan_after_next["plan"]["status"].as_str(), Some("active"));
    assert_eq!(plan_after_next["holding"]["shares"].as_str(), Some("200"));
    assert_eq!(plan_after_next["holding"]["accountWatermark"], json!(3));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_06_restoring_snapshot_never_reactivates_paused_or_stopped_plans() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_a) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;
    let (status, body) = sync_upload_raw(&h, &user, None, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "upload v2 failed: {body}");

    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/pause"),
        user.headers(),
        Some(json!({ "expectedRevision": 1, "effectiveFrom": "2026-12-19" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pause failed: {body}");
    assert_eq!(body["plan"]["status"].as_str(), Some("paused"));
    assert_eq!(body["plan"]["revision"], json!(2));

    let plan_b = create_daily_plan(&mut h, &user, &fund_b, "20", None, "2026-12-18").await;
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_b}/stop"),
        user.headers(),
        Some(json!({ "expectedRevision": 1, "effectiveFrom": "2026-12-19" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "stop failed: {body}");
    assert_eq!(body["plan"]["status"].as_str(), Some("stopped"));
    assert_eq!(body["plan"]["revision"], json!(2));
    let status_rows_before = count_rows(&h.pool, "sip_plan_status_changes", user.user_id);
    let version_rows_before = count_rows(&h.pool, "sip_plan_versions", user.user_id);

    let (status, body) = restore_snapshot(&h, &user, 2, Some(2)).await;
    assert_eq!(status, StatusCode::OK, "restore failed: {body}");

    let plan_a_after = get_plan_json(&h, &user, &plan_a).await;
    assert_eq!(plan_a_after["plan"]["status"].as_str(), Some("paused"));
    assert_eq!(plan_a_after["plan"]["revision"], json!(2));
    let changes_a = plan_a_after["plan"]["statusChanges"]
        .as_array()
        .expect("status changes");
    assert_eq!(changes_a.len(), 1);
    assert_eq!(changes_a[0]["status"].as_str(), Some("paused"));
    assert_eq!(changes_a[0]["effectiveFrom"].as_str(), Some("2026-12-19"));
    assert_eq!(plan_a_after["holding"]["shares"].as_str(), Some("150"));

    let plan_b_after = get_plan_json(&h, &user, &plan_b).await;
    assert_eq!(plan_b_after["plan"]["status"].as_str(), Some("stopped"));
    assert_eq!(plan_b_after["plan"]["revision"], json!(2));
    let changes_b = plan_b_after["plan"]["statusChanges"]
        .as_array()
        .expect("status changes");
    assert_eq!(changes_b.len(), 1);
    assert_eq!(changes_b[0]["status"].as_str(), Some("stopped"));
    assert_eq!(
        count_rows(&h.pool, "sip_plan_status_changes", user.user_id),
        status_rows_before
    );
    assert_eq!(
        count_rows(&h.pool, "sip_plan_versions", user.user_id),
        version_rows_before
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_07_account_deletion_stops_and_cleans_sip_with_audit() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;
    register_batch(
        &h.repo(),
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 19),
        vec![date(2026, 12, 19)],
        "50",
        "0",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
    assert!(count_rows(&h.pool, "sip_batches", user.user_id) >= 1);
    assert!(count_rows(&h.pool, "sip_batch_jobs", user.user_id) >= 1);

    let board_key = h
        .store
        .delete_account(user.user_id, "test-admin")
        .expect("delete account")
        .expect("account existed");
    assert_eq!(board_key, user.board_key);
    for table in [
        "sip_plans",
        "sip_plan_versions",
        "sip_plan_status_changes",
        "sip_account_state",
        "sip_manual_baselines",
        "sip_batches",
        "sip_batch_jobs",
    ] {
        assert_eq!(
            count_rows(&h.pool, table, user.user_id),
            0,
            "table {table} should be empty"
        );
    }
    let mut connection = h.pool.get_conn().expect("db connection");
    let users: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM app_users WHERE id = ?",
            (user.user_id,),
        )
        .expect("count users")
        .unwrap_or(0);
    assert_eq!(users, 0);
    let sessions: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM app_sessions WHERE user_id = ?",
            (user.user_id,),
        )
        .expect("count sessions")
        .unwrap_or(0);
    assert_eq!(sessions, 0);
    let snapshots: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM app_snapshots WHERE user_id = ?",
            (user.user_id,),
        )
        .expect("count snapshots")
        .unwrap_or(0);
    assert_eq!(snapshots, 0);
    let boards: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM web_users WHERE BINARY token_hash = BINARY ?",
            (board_key.as_str(),),
        )
        .expect("count web users")
        .unwrap_or(0);
    assert_eq!(boards, 0);

    let target = format!("user#{}", user.user_id);
    let audit: Option<(String, String, String, String)> = connection
        .exec_first(
            "SELECT actor, action, target, detail FROM app_audit \
             WHERE target = ? AND action = '注销定投计划' ORDER BY id DESC LIMIT 1",
            (target.as_str(),),
        )
        .expect("query audit");
    let (actor, action, audit_target, detail) = audit.expect("sip deletion audit exists");
    assert_eq!(actor, "test-admin");
    assert_eq!(action, "注销定投计划");
    assert_eq!(audit_target, target);
    assert!(detail.contains("停止并清理"), "detail: {detail}");
    assert!(detail.contains("定投计划 1 个"), "detail: {detail}");

    let repo = h.repo();
    assert_eq!(repo.projection_revision(user.user_id).expect("revision"), 0);
    let register_after_delete = repo.register_batch(&RegisterSipBatchCommand {
        user_id: user.user_id,
        plan_id,
        plan_occurrence: SipPlanOccurrence {
            occurrence: SipOccurrence {
                effective_date: date(2026, 12, 20),
                scheduled_dates: vec![date(2026, 12, 20)],
                calendar_version: 20260101,
            },
            plan_version: 1,
            amount: Decimal::from_str("50").expect("amount"),
            fee_rate: Decimal::ZERO,
        },
    });
    assert!(matches!(register_after_delete, Err(SipRepoError::NotFound)));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 0);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_backup_08_upgrade_and_downgrade_clients_do_not_misread_or_replay() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let fund_a = unique_board_fund_code();
    let fund_b = unique_board_fund_code();
    let (user, plan_id) = prepare_sync_fixture(&mut h, &fund_a, &fund_b).await;
    let (status, body) = sync_upload_raw(&h, &user, None, Some(1), false).await;
    assert_eq!(status, StatusCode::OK, "upload v2 failed: {body}");
    let snapshot2 = load_snapshot_json(&h, user.user_id, 2);
    assert_eq!(snapshot2["sip"]["version"], json!(1));
    assert_board_decimal(
        board_holding_by_code(&snapshot2["board"], &fund_a).expect("fund A in snapshot board"),
        "shares",
        "150",
    );

    let batches_before = count_rows(&h.pool, "sip_batches", user.user_id);
    let jobs_before = count_rows(&h.pool, "sip_batch_jobs", user.user_id);
    let old_client_board = sync_board(vec![
        sync_holding(&fund_a, Some("150"), Some("1"), None),
        sync_holding(&fund_b, Some("20"), Some("2"), None),
    ]);
    let old_client_draft = sync_envelope_text(&old_client_board, &json!({}));
    assert!(!old_client_draft.contains("\"sip\""));
    let (status, body) = sync_upload_raw(&h, &user, Some(old_client_draft), Some(2), false).await;
    assert_eq!(status, StatusCode::OK, "old client upload failed: {body}");
    assert_eq!(
        count_rows(&h.pool, "sip_batches", user.user_id),
        batches_before
    );
    assert_eq!(
        count_rows(&h.pool, "sip_batch_jobs", user.user_id),
        jobs_before
    );
    let baseline = manual_baseline_row(&h, user.user_id, &fund_a).expect("baseline row");
    assert_eq!(baseline, ("100".to_string(), Some("100".to_string()), 0));
    let snapshot3 = load_snapshot_json(&h, user.user_id, 3);
    assert_eq!(snapshot3["sip"]["version"], json!(1));
    let baseline3 = snapshot_baseline(&snapshot3, &fund_a).expect("baseline in v3");
    assert_eq!(baseline3["watermark"], json!(0));
    assert_board_decimal(
        board_holding_by_code(&snapshot3["board"], &fund_b).expect("fund B in v3"),
        "shares",
        "20",
    );

    set_batch_applied_at(&h, user.user_id, 1, "2026-12-18 10:00:00.000");
    strip_snapshot_sip(&h, user.user_id, 3);
    set_snapshot_created_at(&h, user.user_id, 3, "2026-12-18 12:00:00.000");
    register_and_apply_batch(&h, &user, &plan_id, &fund_a, date(2026, 12, 19), "50", "2");
    set_batch_applied_at(&h, user.user_id, 2, "2026-12-18 13:00:00.000");
    let (status, body) = set_holding_via_api(&h, &user, &fund_a, "180", Some("180")).await;
    assert_eq!(status, StatusCode::OK, "set total failed: {body}");
    assert_eq!(body["settledWatermark"], json!(2));

    let (status, body) = restore_snapshot(&h, &user, 3, Some(3)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "downgraded snapshot restore failed: {body}"
    );
    assert_eq!(body["savedVersion"], json!(4));
    let plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(plan["holding"]["manual"]["shares"].as_str(), Some("150"));
    assert_eq!(plan["holding"]["manual"]["costBasis"].as_str(), Some("150"));
    assert_eq!(plan["holding"]["manual"]["watermark"], json!(1));
    assert_eq!(plan["holding"]["accountWatermark"], json!(2));
    assert_eq!(plan["holding"]["shares"].as_str(), Some("175"));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 2);
    assert_eq!(batch_sequences(&h, user.user_id), vec![1, 2]);

    let snapshot4 = load_snapshot_json(&h, user.user_id, 4);
    assert_eq!(snapshot4["sip"]["version"], json!(1));
    let baseline4 = snapshot_baseline(&snapshot4, &fund_a).expect("baseline in v4");
    assert_eq!(baseline4["shares"], json!("150"));
    assert_eq!(baseline4["watermark"], json!(1));
    assert_board_decimal(
        board_holding_by_code(&snapshot4["board"], &fund_a).expect("fund A in v4"),
        "shares",
        "175",
    );

    let posting = SipBatchPosting::calculate(
        date(2026, 12, 19),
        date(2026, 12, 19),
        Decimal::from_str("2").expect("nav"),
        Decimal::from_str("50").expect("amount"),
        Decimal::ZERO,
    )
    .expect("posting");
    let redelivered = h
        .repo()
        .apply_posting(&ApplySipPostingCommand {
            user_id: user.user_id,
            key: SipBatchKey {
                plan_id: plan_id.clone(),
                effective_date: date(2026, 12, 19),
            },
            posting,
        })
        .expect("redelivery result");
    assert!(matches!(
        redelivered.value.outcome,
        SipApplyOutcome::AlreadyApplied { sequence: 2 }
    ));
    assert_eq!(count_rows(&h.pool, "sip_batches", user.user_id), 2);
    let after_redelivery = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(after_redelivery["holding"]["shares"].as_str(), Some("175"));
}

const SIP_STATE_TABLES: [&str; 10] = [
    "sip_plans",
    "sip_plan_versions",
    "sip_plan_status_changes",
    "sip_account_state",
    "sip_manual_baselines",
    "sip_batches",
    "sip_batch_jobs",
    "sip_fund_calendar_cache",
    "sip_official_nav_archive",
    "sip_job_events",
];

fn sip_table_row_counts(pool: &Pool) -> Vec<(String, u64)> {
    let mut connection = pool.get_conn().expect("db connection");
    SIP_STATE_TABLES
        .iter()
        .map(|table| {
            let count: u64 = connection
                .query_first(format!("SELECT COUNT(*) FROM `{table}`"))
                .expect("query SIP table count")
                .expect("COUNT result");
            ((*table).to_string(), count)
        })
        .collect()
}

fn sip_table_schemas(pool: &Pool) -> Vec<(String, String)> {
    let mut connection = pool.get_conn().expect("db connection");
    SIP_STATE_TABLES
        .iter()
        .map(|table| {
            let (_, create): (String, String) = connection
                .exec_first(format!("SHOW CREATE TABLE `{table}`"), ())
                .expect("show create table")
                .expect("create table row");
            ((*table).to_string(), create)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sip_rollout_admin_toggle_is_atomic_and_audited() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    h.set_sip_rollout(crate::sip_rollout::SipEntryMode::Off, Vec::<u64>::new());

    let (status, body) = call(
        &h.app,
        Method::GET,
        "/internal/admin/sip-rollout",
        h.internal_headers("ops-admin"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin get failed: {body}");
    assert_eq!(body["effectiveMode"], json!("off"));
    assert_eq!(body["internalAccountCount"], json!(0));

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        h.internal_headers("ops-admin"),
        Some(json!({
            "mode": "internal",
            "internalAccountIds": [user.user_id]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin enable failed: {body}");
    assert_eq!(body["effectiveMode"], json!("internal"));
    assert_eq!(body["internalAccountIds"], json!([user.user_id]));
    let (_, capability) = call(
        &h.app,
        Method::GET,
        "/api/sip/capability",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(capability["entryEnabled"], json!(true));

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        h.internal_headers("ops-admin"),
        Some(json!({
            "mode": "all",
            "internalAccountIds": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin all failed: {body}");
    assert_eq!(body["effectiveMode"], json!("all"));
    let (_, capability) = call(
        &h.app,
        Method::GET,
        "/api/sip/capability",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(capability["entryEnabled"], json!(true));
    assert_eq!(capability["existingAccess"], json!(true));

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        h.internal_headers("ops-admin"),
        Some(json!({
            "mode": "off",
            "internalAccountIds": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin disable failed: {body}");
    assert_eq!(body["effectiveMode"], json!("off"));
    let (_, capability) = call(
        &h.app,
        Method::GET,
        "/api/sip/capability",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(capability["entryEnabled"], json!(false));
    assert_eq!(capability["existingAccess"], json!(false));

    let stored = h
        .store
        .get_setting(crate::sip_rollout::SIP_ROLLOUT_POLICY_SETTING)
        .expect("read stored policy")
        .expect("stored policy row");
    assert_eq!(
        crate::sip_rollout::SipRolloutPolicy::from_storage_json(&stored.value)
            .expect("parse stored policy"),
        crate::sip_rollout::SipRolloutPolicy::new(
            crate::sip_rollout::SipEntryMode::Off,
            Vec::<u64>::new()
        )
        .unwrap()
    );
    let mut connection = h.pool.get_conn().expect("db connection");
    let audit_count: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM app_audit WHERE actor = 'ops-admin' \
             AND action = '修改定投灰度' AND target = 'sip_rollout'",
            (),
        )
        .expect("query audit")
        .expect("audit count");
    assert_eq!(audit_count, 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_07_switch_off_hides_new_entry_without_affecting_old_flows() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    h.set_sip_rollout(crate::sip_rollout::SipEntryMode::Off, Vec::<u64>::new());

    let (status, capability) = call(
        &h.app,
        Method::GET,
        "/api/sip/capability",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "capability failed: {capability}");
    assert_eq!(capability["buildEnabled"], json!(true));
    assert_eq!(capability["entryEnabled"], json!(false));
    assert_eq!(capability["existingAccess"], json!(false));

    let fund_code = unique_board_fund_code();
    h.register_fund(&fund_code);
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("ops07")),
        Some(create_body(
            &fund_code,
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::NOT_FOUND,
        "sip_entry_unavailable",
    );
    let (status, body) = call(&h.app, Method::GET, "/api/sip/plans", user.headers(), None).await;
    assert_error(
        status,
        &body,
        StatusCode::NOT_FOUND,
        "sip_entry_unavailable",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 0);

    let (status, body) = call(&h.app, Method::GET, "/api/sync/draft", user.headers(), None).await;
    assert_eq!(status, StatusCode::OK, "old sync flow failed: {body}");
    let (status, body) = call(&h.app, Method::GET, "/healthz", anonymous_headers(), None).await;
    assert_eq!(status, StatusCode::OK, "health failed: {body}");
    assert_eq!(body["ok"], json!(true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_08_switch_off_keeps_existing_plan_visible_and_running() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_board_fund_code();
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    register_batch(
        &h.repo(),
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "100",
        "0",
    );

    h.set_sip_rollout(crate::sip_rollout::SipEntryMode::Off, Vec::<u64>::new());
    let (_, capability) = call(
        &h.app,
        Method::GET,
        "/api/sip/capability",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(capability["entryEnabled"], json!(false));
    assert_eq!(capability["existingAccess"], json!(true));

    let (status, body) = call(&h.app, Method::GET, "/api/sip/plans", user.headers(), None).await;
    assert_eq!(status, StatusCode::OK, "existing list failed: {body}");
    assert_eq!(body["plans"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["plans"][0]["planId"], json!(plan_id));

    let second_fund = unique_board_fund_code();
    h.register_fund(&second_fund);
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("ops08-new")),
        Some(create_body(
            &second_fund,
            json!("200"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::NOT_FOUND,
        "sip_entry_unavailable",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
    let (status, body) = call(
        &h.app,
        Method::PUT,
        &format!("/api/sip/holdings/{second_fund}"),
        user.headers(),
        Some(json!({ "shares": "10", "costBasis": "10" })),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::NOT_FOUND,
        "sip_entry_unavailable",
    );

    apply_posting_with_nav(
        &h.pool,
        &h.repo(),
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "2",
        "100",
        "0",
        "test",
        "ops-08",
    );
    let plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(plan["plan"]["status"], json!("active"));
    assert_eq!(plan["holding"]["accountWatermark"], json!(1));
    assert_eq!(plan["holding"]["shares"].as_str(), Some("50"));

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "existing detail failed: {body}");
    assert_eq!(body["holding"]["shares"].as_str(), Some("50"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_09_rolled_back_client_does_not_change_cloud_plans_or_batches() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_board_fund_code();
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    register_batch(
        &h.repo(),
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "100",
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &h.repo(),
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "2",
        "100",
        "0",
        "test",
        "ops-09",
    );
    let before_plan = get_plan_json(&h, &user, &plan_id).await;
    let before_sequences = batch_sequences(&h, user.user_id);
    let before_snapshot_count = count_rows(&h.pool, "sip_batches", user.user_id);

    let (version, board, _) = sync_draft_state(&h, &user).await;
    let (status, body) =
        sync_upload_board(&h, &user, &board, &json!({}), Some(version), false).await;
    assert_eq!(status, StatusCode::OK, "old client upload failed: {body}");

    let after_plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(after_plan["plan"], before_plan["plan"]);
    assert_eq!(after_plan["holding"], before_plan["holding"]);
    assert_eq!(batch_sequences(&h, user.user_id), before_sequences);
    assert_eq!(
        count_rows(&h.pool, "sip_batches", user.user_id),
        before_snapshot_count
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 1);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_10_rolled_back_service_keeps_tables_and_unknown_sip_fields() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_board_fund_code();
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    register_batch(
        &h.repo(),
        user.user_id,
        &plan_id,
        1,
        date(2026, 12, 18),
        vec![date(2026, 12, 18)],
        "100",
        "0",
    );
    apply_posting_with_nav(
        &h.pool,
        &h.repo(),
        user.user_id,
        &plan_id,
        &fund_code,
        date(2026, 12, 18),
        date(2026, 12, 18),
        "2",
        "100",
        "0",
        "test",
        "ops-10",
    );
    let (version, board, _) = sync_draft_state(&h, &user).await;
    let (status, body) =
        sync_upload_board(&h, &user, &board, &json!({}), Some(version), false).await;
    assert_eq!(status, StatusCode::OK, "snapshot upload failed: {body}");
    let snapshot_version = body["sync"]["version"].as_u64().expect("saved version");
    let before_snapshot = load_snapshot_json(&h, user.user_id, snapshot_version);
    assert_eq!(before_snapshot["sip"]["version"], json!(1));

    let before_counts = sip_table_row_counts(&h.pool);
    let before_schemas = sip_table_schemas(&h.pool);
    let before_plan = get_plan_json(&h, &user, &plan_id).await;
    let before_sequences = batch_sequences(&h, user.user_id);

    let rolled_back = h.rolled_back_service_surface();
    let (status, body) = call(
        &rolled_back,
        Method::GET,
        "/healthz",
        anonymous_headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "rolled back health failed: {body}");
    let (status, body) = call(
        &rolled_back,
        Method::GET,
        "/api/sync/draft",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "rolled back sync read failed: {body}"
    );
    let (status, _) = call(
        &rolled_back,
        Method::GET,
        "/api/sip/plans",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    h.store.ensure_schema().expect("idempotent schema");
    h.store.ensure_schema().expect("second idempotent schema");
    assert_eq!(sip_table_row_counts(&h.pool), before_counts);
    assert_eq!(sip_table_schemas(&h.pool), before_schemas);
    assert_eq!(
        load_snapshot_json(&h, user.user_id, snapshot_version),
        before_snapshot
    );
    let after_plan = get_plan_json(&h, &user, &plan_id).await;
    assert_eq!(after_plan["plan"], before_plan["plan"]);
    assert_eq!(after_plan["holding"], before_plan["holding"]);
    assert_eq!(batch_sequences(&h, user.user_id), before_sequences);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_ops_retention_prunes_only_terminal_jobs_and_expired_calendar_cache() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_board_fund_code();
    let plan_id = create_daily_plan(&mut h, &user, &fund_code, "100", None, "2026-12-18").await;
    for day in 18..=20 {
        register_batch(
            &h.repo(),
            user.user_id,
            &plan_id,
            1,
            date(2026, 12, day),
            vec![date(2026, 12, day)],
            "100",
            "0",
        );
    }
    let (status, body) = set_holding_via_api(&h, &user, &fund_code, "10", Some("10")).await;
    assert_eq!(status, StatusCode::OK, "manual baseline failed: {body}");

    let mut connection = h.pool.get_conn().expect("db connection");
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET state = 'completed', reason = 'completed_submission', \
             completed_at = '2026-01-01 00:00:00.000', updated_at = '2026-01-01 00:00:00.000' \
             WHERE user_id = ? AND effective_date = '2026-12-18'",
            (user.user_id,),
        )
        .expect("mark completed job");
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET state = 'cancelled', reason = 'batch_closed', \
             completed_at = NULL, updated_at = '2026-01-01 00:00:00.000' \
             WHERE user_id = ? AND effective_date = '2026-12-19'",
            (user.user_id,),
        )
        .expect("mark cancelled job");
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET state = 'ready', completed_at = NULL, \
             updated_at = '2025-01-01 00:00:00.000' \
             WHERE user_id = ? AND effective_date = '2026-12-20'",
            (user.user_id,),
        )
        .expect("keep ready job old");
    let calendar_json = json!({
        "version": 20260101,
        "closed_dates": [],
        "open_dates": []
    })
    .to_string();
    connection
        .exec_drop(
            "INSERT INTO sip_fund_calendar_cache \
             (fund_code, calendar_version, calendar_json, source_name, valid_from, valid_through, \
              fetched_at, expires_at) VALUES \
             (?, 20260101, ?, 'test', '2026-01-01', '2026-01-31', '2026-01-01', '2026-02-01'), \
             (?, 20260102, ?, 'test', '2027-01-01', '2027-01-31', '2026-12-01', '2027-02-01')",
            (
                fund_code.as_str(),
                calendar_json.as_str(),
                fund_code.as_str(),
                calendar_json.as_str(),
            ),
        )
        .expect("insert calendar cache");
    connection
        .exec_drop(
            "INSERT INTO sip_official_nav_archive \
             (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) \
             VALUES (?, '2020-01-01', '1.23456789', 'test', 'retention', '2020-01-01')",
            (fund_code.as_str(),),
        )
        .expect("insert nav archive");
    drop(connection);

    let account_tables = [
        "sip_plans",
        "sip_plan_versions",
        "sip_plan_status_changes",
        "sip_account_state",
        "sip_manual_baselines",
        "sip_batches",
    ];
    let before_account_counts: Vec<u64> = account_tables
        .iter()
        .map(|table| count_rows(&h.pool, table, user.user_id))
        .collect();
    let report = crate::sip_retention::purge_expired(
        &h.pool,
        now,
        crate::sip_retention::SipRetentionPolicy {
            terminal_job_days: 30,
            calendar_cache_days: 30,
        },
    )
    .expect("purge retention");
    assert_eq!(report.terminal_jobs_deleted, 2);
    assert_eq!(report.calendar_entries_deleted, 1);
    assert_eq!(count_rows(&h.pool, "sip_batch_jobs", user.user_id), 1);

    let mut connection = h.pool.get_conn().expect("db connection");
    let remaining_job_state: String = connection
        .exec_first(
            "SELECT state FROM sip_batch_jobs WHERE user_id = ? AND effective_date = '2026-12-20'",
            (user.user_id,),
        )
        .expect("query remaining job")
        .expect("ready job retained");
    assert_eq!(remaining_job_state, "ready");
    let calendar_versions: Vec<u64> = connection
        .exec(
            "SELECT calendar_version FROM sip_fund_calendar_cache WHERE fund_code = ? ORDER BY calendar_version",
            (fund_code.as_str(),),
        )
        .expect("query calendars");
    assert_eq!(calendar_versions, vec![20260102]);
    let nav_count: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM sip_official_nav_archive WHERE fund_code = ?",
            (fund_code.as_str(),),
        )
        .expect("query nav archive")
        .expect("nav count");
    assert_eq!(nav_count, 1);
    drop(connection);
    let after_account_counts: Vec<u64> = account_tables
        .iter()
        .map(|table| count_rows(&h.pool, table, user.user_id))
        .collect();
    assert_eq!(after_account_counts, before_account_counts);

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_id}"),
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "plan after purge failed: {body}");
    assert_eq!(body["plan"]["status"], json!("active"));
}

const PERF_PLAN_COUNT: usize = 2_000;
const PERF_HISTORY_BATCHES: usize = 5_000;

fn percentile_micros(samples: &[Duration]) -> u64 {
    let mut values: Vec<u128> = samples.iter().map(Duration::as_micros).collect();
    values.sort_unstable();
    let rank = ((values.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(values.len().saturating_sub(1));
    values[rank].min(u128::from(u64::MAX)) as u64
}

fn process_rss_kb() -> Option<u64> {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    String::from_utf8(output.stdout)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

fn perf_date(value: NaiveDate) -> String {
    value.format("%Y-%m-%d").to_string()
}

fn explain_rows(connection: &mut mysql::PooledConn, label: &str, sql: &str) -> Vec<Value> {
    let rows: Vec<mysql::Row> = connection
        .query(format!("EXPLAIN {sql}"))
        .expect("EXPLAIN query");
    let summary = rows
        .into_iter()
        .map(|mut row| {
            json!({
                "table": row.take_opt::<String, _>(2).and_then(Result::ok),
                "type": row.take_opt::<String, _>(3).and_then(Result::ok),
                "possibleKeys": row.take_opt::<String, _>(4).and_then(Result::ok),
                "key": row.take_opt::<String, _>(5).and_then(Result::ok),
                "rows": row.take_opt::<u64, _>(8).and_then(Result::ok),
                "extra": row.take_opt::<String, _>(11).and_then(Result::ok),
            })
        })
        .collect::<Vec<_>>();
    println!(
        "SIP24_EXPLAIN {}",
        serde_json::to_string(&json!({"query": label, "rows": summary}))
            .expect("serialize EXPLAIN")
    );
    summary
}

fn explain_uses_key(rows: &[Value], key: &str) -> bool {
    rows.iter()
        .any(|row| row.get("key").and_then(Value::as_str) == Some(key))
}

fn seed_perf_dataset(h: &ApiHarness, user_id: u64, effective_date: NaiveDate) {
    let mut transaction = h
        .pool
        .start_transaction(mysql::TxOpts::default())
        .expect("start seed transaction");
    for index in 0..PERF_PLAN_COUNT {
        let plan_id = format!("perf-batch-{index:05}");
        let fund_code = format!("910{:03}", (index % 5) + 1);
        let schedule = if index < PERF_PLAN_COUNT / 2 {
            SipSchedule {
                frequency: SipFrequency::Daily,
                start_date: effective_date,
                end_date: None,
            }
        } else {
            SipSchedule {
                frequency: SipFrequency::Monthly {
                    day: ((index % 28) + 1) as u8,
                },
                start_date: effective_date,
                end_date: None,
            }
        };
        let schedule_json = serde_json::to_string(&schedule).expect("serialize schedule");
        transaction
            .exec_drop(
                "INSERT INTO sip_plans \
                 (user_id, plan_id, fund_code, revision, schedule_scanned_through) \
                 VALUES (?, ?, ?, 1, ?)",
                (
                    user_id,
                    plan_id.as_str(),
                    fund_code.as_str(),
                    perf_date(effective_date),
                ),
            )
            .expect("insert perf plan");
        transaction
            .exec_drop(
                "INSERT INTO sip_plan_versions \
                 (user_id, plan_id, version, effective_from, schedule_json, amount, fee_rate) \
                 VALUES (?, ?, 1, ?, ?, '100', '0')",
                (
                    user_id,
                    plan_id.as_str(),
                    perf_date(effective_date),
                    schedule_json.as_str(),
                ),
            )
            .expect("insert perf plan version");
        let scheduled_json =
            serde_json::to_string(&vec![effective_date]).expect("serialize scheduled dates");
        transaction
            .exec_drop(
                "INSERT INTO sip_batches \
                 (user_id, plan_id, fund_code, effective_date, plan_version, calendar_version, \
                  scheduled_dates_json, planned_amount, planned_fee_rate, status) \
                 VALUES (?, ?, ?, ?, 1, 1, ?, '100', '0', 'pending')",
                (
                    user_id,
                    plan_id.as_str(),
                    fund_code.as_str(),
                    perf_date(effective_date),
                    scheduled_json.as_str(),
                ),
            )
            .expect("insert perf batch");
        transaction
            .exec_drop(
                "INSERT INTO sip_batch_jobs \
                 (user_id, plan_id, effective_date, state) \
                 VALUES (?, ?, ?, 'ready')",
                (user_id, plan_id.as_str(), perf_date(effective_date)),
            )
            .expect("insert perf job");
    }

    let history_plan = "perf-history";
    let history_fund = "910099";
    let history_start = date(2012, 1, 1);
    let history_schedule = SipSchedule {
        frequency: SipFrequency::Daily,
        start_date: history_start,
        end_date: None,
    };
    let history_schedule_json =
        serde_json::to_string(&history_schedule).expect("serialize history schedule");
    transaction
        .exec_drop(
            "INSERT INTO sip_plans \
             (user_id, plan_id, fund_code, revision, schedule_scanned_through) \
             VALUES (?, ?, ?, 1, ?)",
            (
                user_id,
                history_plan,
                history_fund,
                perf_date(effective_date),
            ),
        )
        .expect("insert history plan");
    transaction
        .exec_drop(
            "INSERT INTO sip_plan_versions \
             (user_id, plan_id, version, effective_from, schedule_json, amount, fee_rate) \
             VALUES (?, ?, 1, ?, ?, '100', '0')",
            (
                user_id,
                history_plan,
                perf_date(history_start),
                history_schedule_json.as_str(),
            ),
        )
        .expect("insert history version");
    for offset in 0..PERF_HISTORY_BATCHES {
        let batch_date = history_start + chrono::Duration::days(offset as i64);
        let scheduled_json =
            serde_json::to_string(&vec![batch_date]).expect("serialize history dates");
        let sequence = (offset + 1) as u64;
        transaction
            .exec_drop(
                "INSERT INTO sip_batches \
                 (user_id, plan_id, fund_code, effective_date, plan_version, calendar_version, \
                  scheduled_dates_json, planned_amount, planned_fee_rate, status, sequence, \
                  nav_date, nav, posting_amount, posting_fee_rate, posting_shares, \
                  posting_cost_basis_delta, applied_at) \
                 VALUES (?, ?, ?, ?, 1, 1, ?, '100', '0', 'applied', ?, ?, '1', \
                         '100', '0', '100', '100', '2026-12-18 04:00:00.000')",
                (
                    user_id,
                    history_plan,
                    history_fund,
                    perf_date(batch_date),
                    scheduled_json.as_str(),
                    sequence,
                    perf_date(batch_date),
                ),
            )
            .expect("insert history batch");
    }
    transaction
        .exec_drop(
            "INSERT INTO sip_account_state (user_id, committed_watermark) VALUES (?, ?) \
             ON DUPLICATE KEY UPDATE committed_watermark = VALUES(committed_watermark)",
            (user_id, PERF_HISTORY_BATCHES as u64),
        )
        .expect("insert account watermark");
    for index in 1..=5 {
        let fund_code = format!("910{:03}", index);
        transaction
            .exec_drop(
                "INSERT INTO sip_official_nav_archive \
                 (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) \
                 VALUES (?, ?, '1', 'sip24-fixture', 'sip24-perf', '2026-12-18 04:00:00.000')",
                (fund_code.as_str(), perf_date(effective_date)),
            )
            .expect("insert perf nav archive");
    }
    for version in 1..=1_005u64 {
        let calendar_json = json!({
            "version": version,
            "closed_dates": [],
            "open_dates": [],
        })
        .to_string();
        let expires_at = (version <= 500).then_some("2026-01-01 00:00:00.000");
        transaction
            .exec_drop(
                "INSERT INTO sip_fund_calendar_cache \
                 (fund_code, calendar_version, calendar_json, source_name, valid_from, \
                  valid_through, fetched_at, expires_at) \
                 VALUES ('910500', ?, ?, 'sip24-fixture', '2025-01-01', '2026-01-01', \
                         '2025-01-01 00:00:00.000', ?)",
                (version, calendar_json.as_str(), expires_at),
            )
            .expect("insert perf calendar");
    }
    transaction.commit().expect("commit perf seed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_perf_01_03_06_mixed_scale_queries_explain_and_worker_drain() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut harness = ApiHarness::new(now);
    let user = harness.create_user();
    for index in 1..=5 {
        harness.register_fund(&format!("910{:03}", index));
    }
    harness.register_fund("910500");
    seed_perf_dataset(&harness, user.user_id, date(2026, 12, 18));
    let repo = harness.repo();
    let rss_before = process_rss_kb();

    let mut list_samples = Vec::new();
    for _ in 0..5 {
        let started = Instant::now();
        let records = repo
            .list_plan_records(user.user_id)
            .expect("list plan records");
        assert_eq!(records.len(), PERF_PLAN_COUNT + 1);
        list_samples.push(started.elapsed());
    }

    let mut api_list_samples = Vec::new();
    let mut api_list_bytes = 0usize;
    for _ in 0..5 {
        let started = Instant::now();
        let (status, body) = call_with_response_limit(
            &harness.app,
            Method::GET,
            "/api/sip/plans",
            user.headers(),
            None,
            16 * 1024 * 1024,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "list plans failed: {body}");
        api_list_bytes = serde_json::to_vec(&body)
            .expect("serialize plan list")
            .len();
        api_list_samples.push(started.elapsed());
    }

    let mut page_samples = Vec::new();
    let mut page_bytes = 0usize;
    for _ in 0..5 {
        let started = Instant::now();
        let (status, body) = call_with_response_limit(
            &harness.app,
            Method::GET,
            "/api/sip/plans/perf-history/batches?limit=100",
            user.headers(),
            None,
            16 * 1024 * 1024,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "history page failed: {body}");
        assert_eq!(body["batches"].as_array().map(Vec::len), Some(100));
        assert_eq!(body["batches"][0]["sequence"].as_u64(), Some(5_000));
        assert_eq!(
            body["batches"][0]["holdingBefore"]["shares"].as_str(),
            Some("499900")
        );
        assert_eq!(
            body["batches"][0]["holdingAfter"]["shares"].as_str(),
            Some("500000")
        );
        assert_eq!(body["batches"][1]["sequence"].as_u64(), Some(4_999));
        assert_eq!(
            body["batches"][1]["holdingBefore"]["shares"].as_str(),
            Some("499800")
        );
        page_bytes = serde_json::to_vec(&body).expect("serialize page").len();
        page_samples.push(started.elapsed());
    }

    let mut pending_samples = Vec::new();
    let mut pending = Vec::new();
    for _ in 0..5 {
        let started = Instant::now();
        pending = repo
            .list_pending_nav_candidates(date(2026, 12, 18), now)
            .expect("list pending candidates");
        pending_samples.push(started.elapsed());
        assert_eq!(pending.len(), PERF_PLAN_COUNT);
    }

    {
        let mut connection = harness.pool.get_conn().expect("db connection");
        let _ = connection.query_drop("ANALYZE TABLE sip_plans, sip_plan_versions, sip_plan_status_changes, sip_batches, sip_batch_jobs, sip_fund_calendar_cache");
        let plans_table = format!(
            "SELECT user_id, plan_id FROM sip_plans \
             WHERE schedule_scanned_through IS NULL OR schedule_scanned_through < '{}' \
             ORDER BY user_id, plan_id",
            perf_date(date(2026, 12, 18))
        );
        let plan_rows = explain_rows(&mut connection, "scan_plan_keys", &plans_table);
        assert!(explain_uses_key(&plan_rows, "idx_sip_plan_scan_cursor"));
        let pending_rows = explain_rows(
            &mut connection,
            "pending_nav_candidates",
            "SELECT * FROM (\
               SELECT b.user_id, b.plan_id, b.fund_code, b.effective_date, j.state \
               FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) INNER JOIN sip_batches b \
                 ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                AND b.effective_date = j.effective_date \
               WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                 AND j.next_attempt_at IS NOT NULL \
                 AND b.status = 'pending' AND b.effective_date <= '2026-12-18' \
               UNION ALL \
               SELECT b.user_id, b.plan_id, b.fund_code, b.effective_date, j.state \
               FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) INNER JOIN sip_batches b \
                 ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                AND b.effective_date = j.effective_date \
               WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                 AND j.next_attempt_at IS NULL \
                 AND b.status = 'pending' AND b.effective_date <= '2026-12-18' \
               UNION ALL \
               SELECT b.user_id, b.plan_id, b.fund_code, b.effective_date, j.state \
               FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) INNER JOIN sip_batches b \
                 ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                AND b.effective_date = j.effective_date \
               WHERE j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                 AND j.lease_expires_at <= '2026-12-18 04:00:00.000' \
                 AND b.status = 'pending' AND b.effective_date <= '2026-12-18' \
             ) due ORDER BY user_id, plan_id, effective_date",
        );
        let pending_plain_rows = pending_rows
            .iter()
            .filter(|row| {
                row.get("table")
                    .and_then(Value::as_str)
                    .is_some_and(|table| !table.starts_with('<'))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            pending_plain_rows.len(),
            6,
            "pending rows: {pending_rows:?}"
        );
        assert!(pending_plain_rows.iter().all(|row| {
            matches!(
                row.get("type").and_then(Value::as_str),
                Some("range" | "ref" | "eq_ref" | "const")
            ) && row.get("key").and_then(Value::as_str).is_some()
        }));
        assert!(pending_plain_rows.iter().any(|row| {
            row.get("table").and_then(Value::as_str) == Some("j")
                && row.get("key").and_then(Value::as_str) == Some("idx_sip_job_claim")
        }));
        let claim_rows = explain_rows(
            &mut connection,
            "claim_next_job",
            &format!(
                "SELECT id, user_id, plan_id, effective_date, state, attempts, lease_token \
                 FROM sip_batch_jobs \
                 WHERE ((state IN ('ready', 'waiting', 'retry_scheduled') \
                         AND (next_attempt_at IS NULL OR next_attempt_at <= '2026-12-18 04:00:00.000')) \
                        OR (state = 'leased' AND lease_expires_at IS NOT NULL \
                            AND lease_expires_at <= '2026-12-18 04:00:00.000')) \
                 ORDER BY COALESCE(next_attempt_at, lease_expires_at, created_at), id \
                 LIMIT 1 FOR UPDATE SKIP LOCKED"
            ),
        );
        assert!(explain_uses_key(&claim_rows, "idx_sip_job_claim"));
        let latest_rows = explain_rows(
            &mut connection,
            "plan_latest_batch",
            &format!(
                "SELECT effective_date, status, applied_at FROM sip_batches \
                 WHERE user_id = {} AND plan_id = 'perf-batch-00000' \
                 ORDER BY effective_date DESC LIMIT 1",
                user.user_id
            ),
        );
        assert!(explain_uses_key(
            &latest_rows,
            "uk_sip_batch_account_plan_date"
        ));
        let page_rows = explain_rows(
            &mut connection,
            "plan_batch_page",
            &format!(
                "SELECT id FROM sip_batches \
                 WHERE user_id = {} AND plan_id = 'perf-history' \
                   AND effective_date < '2026-12-18' \
                 ORDER BY effective_date DESC LIMIT 101",
                user.user_id
            ),
        );
        assert!(explain_uses_key(
            &page_rows,
            "uk_sip_batch_account_plan_date"
        ));
        let holding_rows = explain_rows(
            &mut connection,
            "fund_holding_batches",
            &format!(
                "SELECT id FROM sip_batches \
                 FORCE INDEX (idx_sip_batch_account_fund_date) \
                 WHERE user_id = {} AND fund_code = '910099' \
                 ORDER BY effective_date, plan_id",
                user.user_id
            ),
        );
        assert!(explain_uses_key(
            &holding_rows,
            "idx_sip_batch_account_fund_date"
        ));
        assert!(holding_rows.iter().all(|row| {
            matches!(
                row.get("type").and_then(Value::as_str),
                Some("ref" | "range")
            )
        }));
        let retention_job_rows = explain_rows(
            &mut connection,
            "retention_terminal_jobs",
            "SELECT id FROM sip_batch_jobs \
             WHERE state IN ('completed', 'cancelled') \
               AND ((completed_at IS NOT NULL AND completed_at < '2026-06-01 00:00:00.000') \
                    OR (completed_at IS NULL AND updated_at < '2026-06-01 00:00:00.000')) \
             ORDER BY state, completed_at, updated_at LIMIT 1000",
        );
        assert!(explain_uses_key(
            &retention_job_rows,
            "idx_sip_job_terminal"
        ));
        let retention_calendar_rows = explain_rows(
            &mut connection,
            "retention_calendar_cache",
            "SELECT fund_code, calendar_version FROM sip_fund_calendar_cache \
             WHERE (expires_at IS NOT NULL AND expires_at < '2026-06-01 00:00:00.000') \
                OR (expires_at IS NULL AND valid_through IS NOT NULL \
                    AND valid_through < '2026-06-01') \
             LIMIT 1000",
        );
        assert!(explain_uses_key(
            &retention_calendar_rows,
            "idx_sip_calendar_retention"
        ));
        let recovery_rows = explain_rows(
            &mut connection,
            "recoverable_completed_jobs",
            "SELECT * FROM (\
               SELECT j.user_id, j.plan_id, j.effective_date \
               FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
               INNER JOIN sip_batches b \
                 ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                AND b.effective_date = j.effective_date \
               WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                 AND j.next_attempt_at IS NULL \
                 AND b.status IN ('applied', 'reversed') \
               UNION ALL \
               SELECT j.user_id, j.plan_id, j.effective_date \
               FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
               INNER JOIN sip_batches b \
                 ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                AND b.effective_date = j.effective_date \
               WHERE j.state IN ('ready', 'waiting', 'retry_scheduled') \
                 AND j.next_attempt_at IS NOT NULL \
                 AND j.next_attempt_at <= '2026-12-18 04:00:00.000' \
                 AND b.status IN ('applied', 'reversed') \
               UNION ALL \
               SELECT j.user_id, j.plan_id, j.effective_date \
               FROM sip_batch_jobs j FORCE INDEX (idx_sip_job_claim) \
               INNER JOIN sip_batches b \
                 ON b.user_id = j.user_id AND b.plan_id = j.plan_id \
                AND b.effective_date = j.effective_date \
               WHERE j.state = 'leased' AND j.lease_expires_at IS NOT NULL \
                 AND j.lease_expires_at <= '2026-12-18 04:00:00.000' \
                 AND b.status IN ('applied', 'reversed') \
             ) recovery ORDER BY user_id, effective_date, plan_id",
        );
        let recovery_plain_rows = recovery_rows
            .iter()
            .filter(|row| {
                row.get("table")
                    .and_then(Value::as_str)
                    .is_some_and(|table| !table.starts_with('<'))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            recovery_plain_rows.len(),
            6,
            "recovery rows: {recovery_rows:?}"
        );
        assert!(recovery_plain_rows.iter().all(|row| {
            matches!(
                row.get("type").and_then(Value::as_str),
                Some("range" | "ref" | "eq_ref" | "const")
            ) && row.get("key").and_then(Value::as_str).is_some()
        }));
    }

    let candidates = pending
        .iter()
        .map(|candidate| crate::sip_scan::SipScanCandidate {
            user_id: candidate.job.key.user_id,
            plan_id: candidate.job.key.plan_id.clone(),
            fund_code: candidate.fund_code.clone(),
            effective_date: candidate.job.key.effective_date,
            nav: funddesk_service::sip_nav::SipOfficialNavRecord {
                fund_code: candidate.fund_code.clone(),
                nav_date: candidate.job.key.effective_date,
                unit_nav: Decimal::ONE,
                source_name: "sip24-fixture".to_string(),
                source_ref: "sip24-perf".to_string(),
                fetched_at: now,
            },
            archive_hit: true,
            batch_created_by_scan: false,
        })
        .collect::<Vec<_>>();
    let posting = crate::sip_posting::SipPostingEngine::new(repo.clone());
    let started = Instant::now();
    let report = posting
        .post_candidates(
            &candidates,
            &crate::sip_posting::SipPostingRunOptions {
                worker_id: "sip24-perf-worker".to_string(),
                now,
                lease_ttl_seconds: crate::sip_job::SIP_DEFAULT_LEASE_TTL_SECONDS,
            },
        )
        .expect("drain pending batches");
    let posting_elapsed = started.elapsed();
    assert_eq!(report.counts.applied, PERF_PLAN_COUNT);
    assert_eq!(report.counts.rejected, 0);
    assert_eq!(report.counts.lease_lost, 0);

    let mut connection = harness.pool.get_conn().expect("db connection");
    let applied: u64 = connection
        .query_first("SELECT COUNT(*) FROM sip_batches WHERE status = 'applied'")
        .expect("count applied")
        .expect("applied count");
    let distinct_sequences: u64 = connection
        .query_first("SELECT COUNT(DISTINCT sequence) FROM sip_batches WHERE sequence IS NOT NULL")
        .expect("count sequences")
        .expect("sequence count");
    let completed_jobs: u64 = connection
        .query_first("SELECT COUNT(*) FROM sip_batch_jobs WHERE state = 'completed'")
        .expect("count completed jobs")
        .expect("completed count");
    assert_eq!(applied as usize, PERF_HISTORY_BATCHES + PERF_PLAN_COUNT);
    assert_eq!(
        distinct_sequences as usize,
        PERF_HISTORY_BATCHES + PERF_PLAN_COUNT
    );
    assert_eq!(completed_jobs as usize, PERF_PLAN_COUNT);
    let db_row_counts: (u64, u64, u64, u64, u64, u64) = connection
        .exec_first(
            "SELECT \
               (SELECT COUNT(*) FROM sip_plans), \
               (SELECT COUNT(*) FROM sip_plan_versions), \
               (SELECT COUNT(*) FROM sip_batches), \
               (SELECT COUNT(*) FROM sip_batch_jobs), \
               (SELECT COUNT(*) FROM sip_official_nav_archive), \
               (SELECT COUNT(*) FROM sip_fund_calendar_cache)",
            (),
        )
        .expect("query row counts")
        .expect("row counts");
    let db_max_connections: Option<u64> = connection
        .query_first("SELECT @@max_connections")
        .expect("query max_connections");
    drop(connection);

    let mut recovery_samples = Vec::new();
    let mut queue_poll_samples = Vec::new();
    let mut queue = repo
        .queue_snapshot(now, date(2026, 12, 18))
        .expect("queue snapshot");
    for _ in 0..5 {
        let started = Instant::now();
        let recovered = repo
            .list_recoverable_completed_job_keys(now)
            .expect("list recoverable completed jobs");
        assert!(recovered.is_empty());
        recovery_samples.push(started.elapsed());

        let started = Instant::now();
        queue = repo
            .queue_snapshot(now, date(2026, 12, 18))
            .expect("queue snapshot");
        queue_poll_samples.push(started.elapsed());
    }
    assert_eq!(queue.due_jobs, 0);
    assert_eq!(queue.backlog_jobs, 0);
    assert_eq!(queue.pending_batches, 0);

    let mut connection = harness.pool.get_conn().expect("db connection");
    connection
        .exec_drop(
            "UPDATE sip_batch_jobs SET completed_at = '2026-01-01 00:00:00.000' \
             WHERE state = 'completed'",
            (),
        )
        .expect("backdate completed jobs");
    drop(connection);
    let started = Instant::now();
    let retention = crate::sip_retention::purge_expired(
        &harness.pool,
        now,
        crate::sip_retention::SipRetentionPolicy {
            terminal_job_days: 30,
            calendar_cache_days: 30,
        },
    )
    .expect("purge scale fixture");
    let retention_elapsed = started.elapsed();
    assert_eq!(retention.terminal_jobs_deleted, PERF_PLAN_COUNT as u64);
    assert_eq!(retention.calendar_entries_deleted, 1_005);
    let mut connection = harness.pool.get_conn().expect("db connection");
    let batches_after_purge: u64 = connection
        .query_first("SELECT COUNT(*) FROM sip_batches")
        .expect("count batches")
        .expect("batch count");
    assert_eq!(
        batches_after_purge as usize,
        PERF_HISTORY_BATCHES + PERF_PLAN_COUNT
    );
    drop(connection);

    let rss_after = process_rss_kb();
    println!(
        "SIP24_PERF {}",
        serde_json::to_string(&json!({
            "plans": PERF_PLAN_COUNT + 1,
            "dailyPlans": PERF_PLAN_COUNT / 2,
            "monthlyPlans": PERF_PLAN_COUNT / 2,
            "pendingBatches": PERF_PLAN_COUNT,
            "sameFundGroups": 5,
            "historyBatches": PERF_HISTORY_BATCHES,
            "workerConcurrency": 1,
            "listPlanRecordsP95Micros": percentile_micros(&list_samples),
            "apiPlanListP95Micros": percentile_micros(&api_list_samples),
            "apiPlanListBytes": api_list_bytes,
            "historyPageP95Micros": percentile_micros(&page_samples),
            "historyPageBytes": page_bytes,
            "pendingQueryP95Micros": percentile_micros(&pending_samples),
            "workerDrainMicros": posting_elapsed.as_micros().min(u128::from(u64::MAX)) as u64,
            "retentionMicros": retention_elapsed.as_micros().min(u128::from(u64::MAX)) as u64,
            "terminalJobsDeleted": retention.terminal_jobs_deleted,
            "calendarRowsDeleted": retention.calendar_entries_deleted,
            "queuePollP95Micros": percentile_micros(&queue_poll_samples),
            "recoveryQueryP95Micros": percentile_micros(&recovery_samples),
            "poolMaxConnections": db_max_connections,
            "dbRowsAfterDrain": {
                "plans": db_row_counts.0,
                "planVersions": db_row_counts.1,
                "batches": db_row_counts.2,
                "jobs": db_row_counts.3,
                "navArchive": db_row_counts.4,
                "calendarCache": db_row_counts.5,
            },
            "rssBeforeKb": rss_before,
            "rssAfterKb": rss_after,
            "rssDeltaKb": match (rss_before, rss_after) {
                (Some(before), Some(after)) => Some(after.saturating_sub(before)),
                _ => None,
            },
            "remainingDueJobs": queue.due_jobs,
            "remainingPendingBatches": queue.pending_batches,
        }))
        .expect("serialize perf report")
    );
}

fn bearer_headers(user: &TestUser) -> HeaderMap {
    let mut headers = user.headers();
    headers.remove(header::COOKIE);
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {}", user.token)).expect("valid bearer header"),
    );
    headers
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sec_01_02_03_auth_cross_account_disabled_bearer_and_request_boundary() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user_a = h.create_user();
    let user_b = h.create_user();
    let fund_a = unique_fund_code("962");
    let fund_b = unique_fund_code("962");
    let plan_a = create_daily_plan(&mut h, &user_a, &fund_a, "100", None, "2026-12-18").await;
    let plan_b = create_daily_plan(&mut h, &user_b, &fund_b, "200", None, "2026-12-18").await;

    let write_requests = vec![
        (
            Method::POST,
            "/api/sip/plans".to_string(),
            Some(create_body(
                &unique_fund_code("963"),
                json!("100"),
                None,
                schedule_json("daily", None, None, "2026-12-18", None),
            )),
        ),
        (
            Method::POST,
            format!("/api/sip/plans/{plan_a}/versions"),
            Some(json!({
                "expectedRevision": 1,
                "effectiveFrom": "2026-12-19",
                "amount": "200",
                "schedule": schedule_json("daily", None, None, "2026-12-19", None),
            })),
        ),
        (
            Method::POST,
            format!("/api/sip/plans/{plan_a}/pause"),
            Some(json!({ "expectedRevision": 1 })),
        ),
        (
            Method::POST,
            format!("/api/sip/plans/{plan_a}/resume"),
            Some(json!({ "expectedRevision": 1 })),
        ),
        (
            Method::POST,
            format!("/api/sip/plans/{plan_a}/stop"),
            Some(json!({ "expectedRevision": 1 })),
        ),
        (
            Method::POST,
            format!("/api/sip/plans/{plan_a}/batches/2026-12-18/not-debited"),
            None,
        ),
        (
            Method::PUT,
            format!("/api/sip/holdings/{fund_a}"),
            Some(json!({ "shares": "1" })),
        ),
    ];
    for headers in [
        anonymous_headers(),
        headers_with_token(Some("invalid-session-token"), "dev-invalid-0001"),
    ] {
        for (method, uri, body) in &write_requests {
            let (status, response) =
                call(&h.app, method.clone(), uri, headers.clone(), body.clone()).await;
            assert_error(status, &response, StatusCode::UNAUTHORIZED, "unauthorized");
        }
    }
    assert_eq!(count_rows(&h.pool, "sip_plans", user_a.user_id), 1);

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_a}"),
        user_b.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_plan_not_found");
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_a}/batches?limit=20"),
        user_b.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_plan_not_found");
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/pause"),
        user_b.headers(),
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_error(status, &body, StatusCode::NOT_FOUND, "sip_plan_not_found");
    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/api/sip/plans/{plan_b}"),
        user_b.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "own plan failed: {body}");
    let remaining_revision: u64 = h
        .pool
        .get_conn()
        .expect("db connection")
        .exec_first(
            "SELECT revision FROM sip_plans WHERE user_id = ? AND plan_id = ?",
            (user_a.user_id, plan_a.as_str()),
        )
        .expect("query revision")
        .expect("plan row");
    assert_eq!(remaining_revision, 1);

    let mut bad_origin = user_a.headers();
    bad_origin.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://evil.test"),
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/pause"),
        bad_origin,
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "bad_origin");

    let mut missing_request_marker = user_a.headers();
    missing_request_marker.remove("x-requested-with");
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/pause"),
        missing_request_marker,
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "bad_request");

    let mut matching_origin = user_a.headers();
    matching_origin.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://funddesk.test"),
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        &format!("/api/sip/plans/{plan_a}/pause"),
        matching_origin,
        Some(json!({ "expectedRevision": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "same-origin write failed: {body}");

    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        bearer_headers(&user_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "bearer read failed: {body}");
    let holding_fund = unique_fund_code("964");
    h.register_fund(&holding_fund);
    let (status, body) = call(
        &h.app,
        Method::PUT,
        &format!("/api/sip/holdings/{holding_fund}"),
        bearer_headers(&user_a),
        Some(json!({ "shares": "1.25", "costBasis": "2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "bearer write failed: {body}");
    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        headers_with_token(Some("invalid-bearer-token"), "dev-invalid-bearer"),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::UNAUTHORIZED, "unauthorized");

    let mut connection = h.pool.get_conn().expect("db connection");
    connection
        .exec_drop(
            "UPDATE app_users SET status = 0 WHERE id = ?",
            (user_b.user_id,),
        )
        .expect("disable account");
    drop(connection);
    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans",
        user_b.headers(),
        None,
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "account_disabled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sec_04_05_payload_field_and_injection_limits_do_not_echo_or_write() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("965");
    h.register_fund(&fund_code);

    let overlong_decimal = "9".repeat(81);
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("sec")),
        Some(create_body(
            &fund_code,
            json!(overlong_decimal),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_amount");
    assert!(!body.to_string().contains("token=secret"));

    let mut unknown = create_body(
        &fund_code,
        json!("100"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    unknown
        .as_object_mut()
        .expect("object")
        .insert("token".to_string(), json!("token=secret"));
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("sec")),
        Some(unknown),
    )
    .await;
    assert_error(status, &body, StatusCode::BAD_REQUEST, "sip_invalid_json");
    assert!(!body.to_string().contains("token=secret"));

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("sec")),
        Some(create_body(
            &"9".repeat(17),
            json!("100"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_fund_code",
    );

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("sec")),
        Some(create_body(
            &fund_code,
            json!("100"),
            None,
            schedule_json("daily", None, None, "2100-01-01", None),
        )),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_schedule",
    );

    let mut oversized = create_body(
        &fund_code,
        json!("100"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    oversized
        .as_object_mut()
        .expect("object")
        .insert("padding".to_string(), json!("x".repeat(70 * 1024)));
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        create_headers(&user, &unique_key("sec")),
        Some(oversized),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "body={body}");
    if body.get("code").is_some() {
        assert_eq!(body["code"], "sip_payload_too_large");
    }
    assert!(!body.to_string().contains(&"x".repeat(256)));

    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sip/plans/not-a-real-plan/batches?limit=101",
        user.headers(),
        None,
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "sip_invalid_request",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", user.user_id), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sec_06_account_write_rate_limit_and_duplicate_create_stay_bounded() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let fund_code = unique_fund_code("966");
    h.register_fund(&fund_code);

    for attempt in 0..60 {
        let (status, body) = call(
            &h.app,
            Method::PUT,
            &format!("/api/sip/holdings/{fund_code}"),
            user.headers(),
            Some(json!({ "shares": "10", "costBasis": "100" })),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::OK,
            "write {attempt} unexpectedly failed: {body}"
        );
    }
    let (status, body) = call(
        &h.app,
        Method::PUT,
        &format!("/api/sip/holdings/{fund_code}"),
        user.headers(),
        Some(json!({ "shares": "10", "costBasis": "100" })),
    )
    .await;
    assert_error(status, &body, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert_eq!(count_rows(&h.pool, "sip_manual_baselines", user.user_id), 1);

    let rate_user = h.create_user();
    let plan_id = create_daily_plan(
        &mut h,
        &rate_user,
        &unique_fund_code("967"),
        "100",
        None,
        "2026-12-18",
    )
    .await;
    let create_payload = create_body(
        &"910777".to_string(),
        json!("100"),
        None,
        schedule_json("daily", None, None, "2026-12-18", None),
    );
    let same_key = unique_key("duplicate");
    let mut connection = h.pool.get_conn().expect("db connection");
    let original_version: String = connection
        .exec_first(
            "SELECT schedule_json FROM sip_plan_versions \
             WHERE user_id = ? AND plan_id = ? AND version = 1",
            (rate_user.user_id, plan_id.as_str()),
        )
        .expect("query version")
        .expect("version row");
    drop(connection);
    let mut headers = create_headers(&rate_user, &same_key);
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://funddesk.test"),
    );
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        headers.clone(),
        Some(create_payload),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create failed: {body}");
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/api/sip/plans",
        headers,
        Some(create_body(
            &"910777".to_string(),
            json!("200"),
            None,
            schedule_json("daily", None, None, "2026-12-18", None),
        )),
    )
    .await;
    assert_error(
        status,
        &body,
        StatusCode::CONFLICT,
        "sip_idempotency_conflict",
    );
    assert_eq!(count_rows(&h.pool, "sip_plans", rate_user.user_id), 2);
    let mut connection = h.pool.get_conn().expect("db connection");
    let unchanged: String = connection
        .exec_first(
            "SELECT schedule_json FROM sip_plan_versions \
             WHERE user_id = ? AND plan_id = ? AND version = 1",
            (rate_user.user_id, plan_id.as_str()),
        )
        .expect("query version")
        .expect("version row");
    assert_eq!(unchanged, original_version);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sec_internal_rollout_auth_replay_input_size_and_audit_boundaries() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 18));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();

    let mut invalid = h.internal_headers("admin-sec");
    invalid.insert(
        "x-internal-token",
        HeaderValue::from_static("wrong-internal-token"),
    );
    let policy = json!({ "mode": "internal", "internalAccountIds": [user.user_id] });
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        invalid,
        Some(policy.clone()),
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "internal_denied");

    let headers = h.internal_headers("admin-sec");
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        headers.clone(),
        Some(policy),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "rollout failed: {body}");
    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        headers,
        Some(json!({ "mode": "off", "internalAccountIds": [] })),
    )
    .await;
    assert_error(status, &body, StatusCode::FORBIDDEN, "internal_replay");

    let (status, body) = call(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        h.internal_headers("admin-sec"),
        Some(json!({
            "mode": "internal",
            "internalAccountIds": [user.user_id],
            "unexpected": true,
        })),
    )
    .await;
    assert!(
        status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY,
        "unexpected unknown-field status: {status} {body}"
    );

    let mut oversized = json!({ "mode": "off", "internalAccountIds": [] });
    oversized
        .as_object_mut()
        .expect("object")
        .insert("padding".to_string(), json!("z".repeat(70 * 1024)));
    let (status, body) = call_with_response_limit(
        &h.app,
        Method::POST,
        "/internal/admin/sip-rollout",
        h.internal_headers("admin-sec"),
        Some(oversized),
        1024 * 1024,
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "body={body}");

    let mut connection = h.pool.get_conn().expect("db connection");
    let audit_count: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM app_audit \
             WHERE target = 'sip_rollout' AND action = '修改定投灰度'",
            (),
        )
        .expect("query audit")
        .expect("audit count");
    assert_eq!(audit_count, 1);
    drop(connection);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sip_admin_monitor_events_and_manual_actions() {
    let _lock = SIP_DB_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let now = shanghai_noon(date(2026, 12, 19));
    let mut h = ApiHarness::new(now);
    let user = h.create_user();
    let plan_id = create_daily_plan(&mut h, &user, "000001", "100", None, "2026-12-19").await;
    let repo = h.repo();
    for day in [
        date(2026, 12, 10),
        date(2026, 12, 17),
        date(2026, 12, 18),
        date(2026, 12, 19),
    ] {
        register_batch(&repo, user.user_id, &plan_id, 1, day, vec![day], "100", "0");
    }
    {
        let mut connection = h.pool.get_conn().expect("db connection");
        connection
            .exec_drop(
                "UPDATE sip_batch_jobs SET state = 'waiting', reason = 'waiting_for_nav', \
                 attempts = 1, next_attempt_at = ? \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-10'",
                ("2026-12-20 00:00:00.000", user.user_id, plan_id.as_str()),
            )
            .expect("set waiting job");
        connection
            .exec_drop(
                "UPDATE sip_batch_jobs SET state = 'retry_scheduled', reason = 'retryable_external', \
                 attempts = 12, next_attempt_at = ? \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-19'",
                ("2026-12-19 03:00:00.000", user.user_id, plan_id.as_str()),
            )
            .expect("set retry job");
        connection
            .exec_drop(
                "UPDATE sip_batch_jobs SET state = 'blocked', reason = 'permanent_input', \
                 attempts = 3, next_attempt_at = NULL \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-18'",
                (user.user_id, plan_id.as_str()),
            )
            .expect("set blocked job");
        connection
            .exec_drop(
                "UPDATE sip_batch_jobs SET state = 'leased', reason = NULL, attempts = 1, \
                 lease_owner = 'worker-test', lease_token = 2, \
                 lease_acquired_at = ?, lease_expires_at = ?, next_attempt_at = NULL \
                 WHERE user_id = ? AND plan_id = ? AND effective_date = '2026-12-17'",
                (
                    "2026-12-19 03:59:00.000",
                    "2026-12-19 04:10:00.000",
                    user.user_id,
                    plan_id.as_str(),
                ),
            )
            .expect("set leased job");
    }

    let (status, overview) = call(
        &h.app,
        Method::GET,
        "/internal/admin/sip/overview",
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "overview failed: {overview}");
    assert_eq!(overview["summary"]["blockedJobs"], json!(1));
    assert_eq!(overview["summary"]["highAttemptRetryJobs"], json!(1));
    assert_eq!(overview["summary"]["longWaitingJobs"], json!(1));
    assert_eq!(overview["summary"]["expiredLeases"], json!(0));
    assert_eq!(overview["summary"]["attentionJobs"], json!(3));
    assert_eq!(overview["jobs"].as_array().map(Vec::len), Some(3));
    assert_eq!(overview["jobs"][0]["state"], json!("blocked"));
    assert_eq!(overview["jobs"][0]["flags"]["blocked"], json!(true));

    let (status, filtered) = call(
        &h.app,
        Method::GET,
        "/internal/admin/sip/overview?filter=retry",
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "filtered overview failed: {filtered}"
    );
    assert_eq!(filtered["total"], json!(1));
    assert_eq!(filtered["jobs"][0]["state"], json!("retry_scheduled"));
    assert_eq!(filtered["jobs"][0]["flags"]["highAttempt"], json!(true));

    let no_headers = HeaderMap::new();
    let (status, _) = call(
        &h.app,
        Method::GET,
        "/internal/admin/sip/overview",
        no_headers,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 活跃租约的任务不可手动重试。
    let (status, leased_detail) = call(
        &h.app,
        Method::GET,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-17",
            user.user_id
        ),
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "leased detail failed: {leased_detail}"
    );
    assert_eq!(leased_detail["actions"]["canRetry"], json!(false));
    assert_eq!(leased_detail["job"]["leaseActive"], json!(true));
    let (status, rejected) = call(
        &h.app,
        Method::POST,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-17/retry",
            user.user_id
        ),
        h.internal_headers("7"),
        Some(json!({"reason": "立即重试"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(rejected["message"]
        .as_str()
        .unwrap_or("")
        .contains("正在处理中"));

    // blocked 任务：详情能看见 blocked，可人工重试并写入事件。
    let (status, detail) = call(
        &h.app,
        Method::GET,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18",
            user.user_id
        ),
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "detail failed: {detail}");
    assert_eq!(detail["job"]["state"], json!("blocked"));
    assert_eq!(detail["actions"]["canRetry"], json!(true));
    assert_eq!(detail["actions"]["canSkip"], json!(true));

    let (status, retried) = call(
        &h.app,
        Method::POST,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18/retry",
            user.user_id
        ),
        h.internal_headers("7"),
        Some(json!({"reason": "人工核实净值源后重试"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "retry failed: {retried}");
    assert_eq!(retried["job"]["state"], json!("ready"));
    assert_eq!(retried["job"]["reason"], json!("manual_retry"));

    let (status, after_retry) = call(
        &h.app,
        Method::GET,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18",
            user.user_id
        ),
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_retry["job"]["state"], json!("ready"));
    assert_eq!(after_retry["events"][0]["event"], json!("manual_retry"));
    assert_eq!(after_retry["events"][0]["actorType"], json!("admin"));
    assert_eq!(after_retry["events"][0]["actor"], json!("7"));
    assert_eq!(after_retry["events"][0]["fromState"], json!("blocked"));
    assert_eq!(after_retry["events"][0]["toState"], json!("ready"));

    // 缺少原因应被拒绝。
    let (status, missing_reason) = call(
        &h.app,
        Method::POST,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18/skip",
            user.user_id
        ),
        h.internal_headers("7"),
        Some(json!({"reason": ""})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(missing_reason["message"]
        .as_str()
        .unwrap_or("")
        .contains("操作原因"));

    let (status, skipped) = call(
        &h.app,
        Method::POST,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18/skip",
            user.user_id
        ),
        h.internal_headers("7"),
        Some(json!({"reason": "与用户确认本期不补扣"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "skip failed: {skipped}");
    assert_eq!(skipped["job"]["state"], json!("cancelled"));
    assert_eq!(skipped["job"]["reason"], json!("batch_closed"));

    let (status, after_skip) = call(
        &h.app,
        Method::GET,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18",
            user.user_id
        ),
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_skip["batchStatus"], json!("skipped"));
    assert_eq!(after_skip["job"]["state"], json!("cancelled"));
    assert_eq!(after_skip["actions"]["canRetry"], json!(false));
    assert_eq!(after_skip["actions"]["canSkip"], json!(false));
    let events = after_skip["events"].as_array().expect("events array");
    assert_eq!(events[0]["event"], json!("manual_skip"));
    assert_eq!(events[0]["actorType"], json!("admin"));
    assert_eq!(events[0]["message"], json!("与用户确认本期不补扣"));
    assert!(events
        .iter()
        .any(|event| event["event"] == json!("manual_retry")));

    // 已关闭批次不能重复重试或跳过。
    let (status, retry_skipped) = call(
        &h.app,
        Method::POST,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-18/retry",
            user.user_id
        ),
        h.internal_headers("7"),
        Some(json!({"reason": "再次重试"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(retry_skipped["message"]
        .as_str()
        .unwrap_or("")
        .contains("不在待入账状态"));

    // 等待净值任务详情应有事件总数与分页字段。
    let (status, waiting_detail) = call(
        &h.app,
        Method::GET,
        &format!(
            "/internal/admin/sip/jobs/{}/{plan_id}/2026-12-10",
            user.user_id
        ),
        h.internal_headers("7"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(waiting_detail["job"]["state"], json!("waiting"));
    assert_eq!(waiting_detail["actions"]["canRetry"], json!(true));
    assert_eq!(waiting_detail["eventsTotal"], json!(0));

    // 审计表记录人工操作。
    let mut connection = h.pool.get_conn().expect("db connection");
    let audit_count: u64 = connection
        .exec_first(
            "SELECT COUNT(*) FROM app_audit WHERE actor = 'admin:7' AND target = ? \
             AND action IN ('手动重试定投任务', '手动跳过定投批次')",
            (format!("user#{}", user.user_id),),
        )
        .expect("query audit")
        .unwrap_or(0);
    assert_eq!(audit_count, 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local MariaDB database funddesk_sip_test"]
async fn t_sync_12_cloud_board_is_pure_read_and_supports_etag() {
    let mut h = ApiHarness::new(shanghai_noon(date(2026, 12, 19)));
    let user = h.create_user();
    let code = unique_board_fund_code();
    h.register_fund(&code);
    let board = sync_board(vec![sync_holding(&code, Some("100"), Some("1.5"), None)]);
    let (status, upload) = sync_upload_board(&h, &user, &board, &json!({}), Some(0), false).await;
    assert_eq!(status, StatusCode::OK, "upload failed: {upload}");
    assert_eq!(upload["sync"]["version"], json!(1));
    assert_eq!(upload["sipRevision"], json!(0));
    let etag = upload["etag"].as_str().expect("upload etag").to_string();
    assert_eq!(etag, "\"1-0\"");
    assert_eq!(
        board_holding_by_code(&upload["board"], &code).is_some(),
        true,
        "upload should return canonical board: {upload}"
    );

    let (status, cloud) = call(
        &h.app,
        Method::GET,
        "/api/sync/cloud-board",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "cloud board failed: {cloud}");
    assert_eq!(cloud["etag"].as_str(), Some(etag.as_str()));
    assert_eq!(cloud["version"], json!(1));
    assert_eq!(cloud["sipRevision"], json!(0));
    assert_eq!(cloud["userId"], json!(user.user_id));
    assert!(board_holding_by_code(&cloud["board"], &code).is_some());

    let mut cached_headers = user.headers();
    cached_headers.insert(
        header::IF_NONE_MATCH,
        HeaderValue::from_str(&etag).expect("etag header"),
    );
    let (status, body) = call(
        &h.app,
        Method::GET,
        "/api/sync/cloud-board",
        cached_headers,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(body, Value::Null);

    // 只读接口不能把工作区标成 dirty。
    let (status, sync_state) = call(
        &h.app,
        Method::GET,
        "/api/sync/status",
        user.headers(),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sync_state["sync"]["dirty"], json!(false));
}

fn seed_board(fund_code: &str, shares: Option<&str>, cost_per_share: Option<&str>) -> Board {
    Board {
        holdings: vec![Holding {
            fund: Fund {
                code: fund_code.to_string(),
                name: "测试基金".to_string(),
                kind: String::new(),
                initials: String::new(),
                pinyin: String::new(),
            },
            shares: shares.map(|value| Decimal::from_str(value).unwrap()),
            cost_per_share: cost_per_share.map(|value| Decimal::from_str(value).unwrap()),
            groups: None,
        }],
        ..Board::default()
    }
}

#[test]
fn t_seed_01_board_holding_becomes_manual_baseline() {
    let board = seed_board("000001", Some("10000.123456789"), Some("1.2"));
    let baseline = seed_baseline_from_board(&board, "000001").expect("应播种底稿");
    assert_eq!(
        baseline.shares,
        Decimal::from_str("10000.12345679").unwrap()
    );
    assert_eq!(baseline.watermark, 0);
    let expected_cost = (baseline.shares * Decimal::from_str("1.2").unwrap())
        .round_dp(8)
        .normalize();
    assert_eq!(baseline.cost_basis, Some(expected_cost));
}

#[test]
fn t_seed_02_board_without_usable_holding_does_not_seed() {
    assert!(
        seed_baseline_from_board(&seed_board("000001", Some("100"), Some("1")), "000002").is_none()
    );
    assert!(
        seed_baseline_from_board(&seed_board("000001", Some("0"), Some("1")), "000001").is_none()
    );
    assert!(seed_baseline_from_board(&seed_board("000001", None, Some("1")), "000001").is_none());
}

#[test]
fn t_seed_03_missing_or_zero_cost_keeps_cost_incomplete() {
    for cost in [None, Some("0")] {
        let board = seed_board("000001", Some("100"), cost);
        let baseline = seed_baseline_from_board(&board, "000001").expect("应播种底稿");
        assert_eq!(baseline.shares, Decimal::from_str("100").unwrap());
        assert_eq!(baseline.cost_basis, None);
    }
}
