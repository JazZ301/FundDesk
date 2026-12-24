use axum::{
    extract::{rejection::JsonRejection, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, Utc, Weekday};
use funddesk_core::sip::{
    schedule_date_in_shanghai, SipError, SipFrequency, SipHoldingProjection, SipManualBaseline,
    SipPlan, SipPlanStatus, SipPlanVersion, SipSchedule,
};
use funddesk_service::sip_nav::{
    ChinaExchangeCalendarSource, SipCalendarSource, SipCalendarSourceRequest,
};
use mysql::prelude::Queryable;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use crate::sip_job::{SipJobKey, SipJobState};
use crate::sip_repo::{
    ChangeSipPlanStatusCommand, CreateSipPlanCommand, MarkSipBatchNotDebitedCommand,
    ReviseSipPlanCommand, SetSipTotalHoldingCommand, SipAdminJobEventRow, SipAdminJobRow,
    SipBatchExplanationRecord, SipCalendarPreviewRecord, SipHoldingSnapshot, SipPlanRecordView,
    SipRepoError, SipRepository, SIP_MONITOR_HIGH_ATTEMPT_THRESHOLD, SIP_MONITOR_LONG_WAIT_DAYS,
};
use crate::sip_worker::sanitize_log_text;
use crate::{AuthError, Ctx};

pub(crate) const SIP_API_REQUEST_MAX_BYTES: usize = 64 * 1024;
const MAX_AMOUNT: &str = "99999999.99";
const MIN_PLAN_DATE: (i32, u32, u32) = (2020, 1, 1);
const MAX_PLAN_DATE: (i32, u32, u32) = (2099, 12, 31);
const DEFAULT_BATCH_LIMIT: u32 = 20;
const MAX_BATCH_LIMIT: u32 = 100;

pub(crate) fn routes() -> Router<Arc<Ctx>> {
    Router::new()
        .route("/api/sip/capability", get(sip_capability))
        .route("/api/sip/plans", get(sip_list_plans).post(sip_create_plan))
        .route("/api/sip/plans/preview", post(sip_preview_plan))
        .route("/api/sip/plans/{plan_id}", get(sip_plan_detail))
        .route("/api/sip/plans/{plan_id}/versions", post(sip_revise_plan))
        .route("/api/sip/plans/{plan_id}/pause", post(sip_pause_plan))
        .route("/api/sip/plans/{plan_id}/resume", post(sip_resume_plan))
        .route("/api/sip/plans/{plan_id}/stop", post(sip_stop_plan))
        .route("/api/sip/plans/{plan_id}/batches", get(sip_list_batches))
        .route(
            "/api/sip/plans/{plan_id}/batches/{effective_date}",
            get(sip_batch_detail),
        )
        .route(
            "/api/sip/plans/{plan_id}/batches/{effective_date}/not-debited",
            post(sip_batch_not_debited),
        )
        .route("/api/sip/holdings/{fund_code}", put(sip_set_total_holding))
}

pub(crate) fn admin_routes() -> Router<Arc<Ctx>> {
    Router::new()
        .route(
            "/internal/admin/sip/users/{user_id}",
            get(admin_sip_user_overview),
        )
        .route(
            "/internal/admin/sip/users/{user_id}/plans/{plan_id}",
            get(admin_sip_plan_detail),
        )
        .route("/internal/admin/sip/overview", get(admin_sip_overview))
        .route(
            "/internal/admin/sip/jobs/{user_id}/{plan_id}/{effective_date}",
            get(admin_sip_job_detail),
        )
        .route(
            "/internal/admin/sip/jobs/{user_id}/{plan_id}/{effective_date}/retry",
            post(admin_sip_job_retry).layer(axum::extract::DefaultBodyLimit::max(
                SIP_API_REQUEST_MAX_BYTES,
            )),
        )
        .route(
            "/internal/admin/sip/jobs/{user_id}/{plan_id}/{effective_date}/skip",
            post(admin_sip_job_skip).layer(axum::extract::DefaultBodyLimit::max(
                SIP_API_REQUEST_MAX_BYTES,
            )),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SipAccessRequirement {
    NewEntry,
    ExistingOrEntry,
}

async fn authorize_sip(
    ctx: &Ctx,
    headers: &HeaderMap,
    requirement: SipAccessRequirement,
) -> Result<crate::AuthSession, SipApiError> {
    let session = ctx.auth_user(headers).await?;
    let capabilities = crate::sip_rollout::capabilities(ctx, session.account.id).await;
    let allowed = match requirement {
        SipAccessRequirement::NewEntry => capabilities.entry_enabled,
        SipAccessRequirement::ExistingOrEntry => capabilities.existing_access,
    };
    if !allowed {
        return Err(SipApiError::not_found(
            "sip_entry_unavailable",
            "定投计划暂未开放。",
        ));
    }
    Ok(session)
}

async fn authorize_sip_write(
    ctx: &Ctx,
    headers: &HeaderMap,
    requirement: SipAccessRequirement,
) -> Result<crate::AuthSession, SipApiError> {
    let session = authorize_sip(ctx, headers, requirement).await?;
    if !ctx.allow(
        &format!("sip-write:{}", session.account.id),
        60,
        std::time::Duration::from_secs(60),
    ) {
        return Err(AuthError::too_many("定投操作过于频繁，请稍后再试。", false).into());
    }
    Ok(session)
}

pub(crate) enum SipApiError {
    Auth(AuthError),
    Api {
        status: StatusCode,
        code: &'static str,
        message: String,
        extra: Option<Value>,
    },
}

impl SipApiError {
    fn api(
        status: StatusCode,
        code: &'static str,
        message: impl Into<String>,
        extra: Option<Value>,
    ) -> Self {
        Self::Api {
            status,
            code,
            message: message.into(),
            extra,
        }
    }

    fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::api(StatusCode::BAD_REQUEST, code, message, None)
    }

    fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::api(StatusCode::NOT_FOUND, code, message, None)
    }

    fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::api(StatusCode::CONFLICT, code, message, None)
    }

    fn conflict_with(code: &'static str, message: impl Into<String>, extra: Value) -> Self {
        Self::api(StatusCode::CONFLICT, code, message, Some(extra))
    }

    fn revision_conflict(current_revision: u64) -> Self {
        Self::conflict_with(
            "sip_revision_conflict",
            "计划已被修改，请刷新后重试。",
            json!({ "currentRevision": current_revision }),
        )
    }

    fn service_unavailable() -> Self {
        Self::api(
            StatusCode::SERVICE_UNAVAILABLE,
            "sip_service_unavailable",
            "服务暂时不可用，请稍后重试。",
            None,
        )
    }
}

impl From<AuthError> for SipApiError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}

impl IntoResponse for SipApiError {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(error) => error.into_response(),
            Self::Api {
                status,
                code,
                message,
                extra,
            } => {
                let mut body = json!({
                    "code": code,
                    "message": message,
                });
                if let Some(Value::Object(extra)) = extra {
                    if let Some(object) = body.as_object_mut() {
                        for (key, value) in extra {
                            object.insert(key, value);
                        }
                    }
                }
                (status, Json(body)).into_response()
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SipScheduleRequest {
    frequency: String,
    #[serde(default)]
    weekday: Option<u8>,
    #[serde(default)]
    day: Option<u8>,
    #[serde(default)]
    start_date: Option<String>,
    #[serde(default)]
    end_date: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateSipPlanRequest {
    fund_code: String,
    amount: String,
    #[serde(default)]
    fee_rate: Option<String>,
    schedule: SipScheduleRequest,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviseSipPlanRequest {
    expected_revision: u64,
    effective_from: String,
    amount: String,
    #[serde(default)]
    fee_rate: Option<String>,
    schedule: SipScheduleRequest,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SipPlanStatusRequest {
    expected_revision: u64,
    #[serde(default)]
    effective_from: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipScheduleView {
    frequency: &'static str,
    weekday: Option<u8>,
    day: Option<u8>,
    start_date: String,
    end_date: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPlanVersionView {
    version: u64,
    effective_from: String,
    amount: String,
    fee_rate: String,
    schedule: SipScheduleView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipStatusChangeView {
    effective_from: String,
    status: &'static str,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPlanView {
    plan_id: String,
    fund_code: String,
    revision: u64,
    status: &'static str,
    confirmed_through: Option<String>,
    version: u64,
    effective_from: String,
    amount: String,
    fee_rate: String,
    schedule: SipScheduleView,
    versions: Vec<SipPlanVersionView>,
    status_changes: Vec<SipStatusChangeView>,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipNextExecutionView {
    effective_date: String,
    scheduled_dates: Vec<String>,
    plan_version: u64,
    amount: String,
    fee_rate: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipHoldingProjectionView {
    shares: String,
    cost_basis: Option<String>,
    cost_per_share: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipManualView {
    shares: String,
    cost_basis: Option<String>,
    watermark: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipHoldingView {
    fund_code: String,
    shares: String,
    cost_basis: Option<String>,
    cost_per_share: Option<String>,
    cost_incomplete: bool,
    account_watermark: u64,
    manual: SipManualView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPostingView {
    nav_date: String,
    nav: String,
    nav_source: Option<String>,
    amount: String,
    fee_rate: String,
    shares: String,
    cost_basis_delta: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipBatchView {
    effective_date: String,
    scheduled_dates: Vec<String>,
    status: &'static str,
    sequence: Option<u64>,
    absorbed: bool,
    plan_version: u64,
    calendar_version: u64,
    planned_amount: String,
    planned_fee_rate: String,
    posting: Option<SipPostingView>,
    holding_before: Option<SipHoldingProjectionView>,
    holding_after: Option<SipHoldingProjectionView>,
    applied_at: Option<String>,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipLatestBatchView {
    effective_date: String,
    status: &'static str,
    applied_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPlanEnvelope {
    as_of_date: String,
    plan: SipPlanView,
    next_execution: Option<SipNextExecutionView>,
    holding: SipHoldingView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPlanListItem {
    #[serde(flatten)]
    plan: SipPlanView,
    next_execution: Option<SipNextExecutionView>,
    latest_batch: Option<SipLatestBatchView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPlanListResponse {
    as_of_date: String,
    plans: Vec<SipPlanListItem>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipPlanPreviewResponse {
    as_of_date: String,
    next_execution: Option<SipNextExecutionView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipBatchesResponse {
    as_of_date: String,
    plan_id: String,
    fund_code: String,
    batches: Vec<SipBatchView>,
    has_more: bool,
    next_before: Option<String>,
    holding: SipHoldingView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipBatchDetailResponse {
    as_of_date: String,
    plan_id: String,
    fund_code: String,
    batch: SipBatchView,
    holding: SipHoldingView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SipBatchActionResponse {
    as_of_date: String,
    plan_id: String,
    fund_code: String,
    changed: bool,
    batch: SipBatchView,
    holding: SipHoldingView,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetSipTotalHoldingRequest {
    shares: String,
    #[serde(default)]
    cost_basis: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetSipTotalHoldingResponse {
    as_of_date: String,
    fund_code: String,
    changed: bool,
    settled_watermark: u64,
    previous_manual_watermark: u64,
    absorbed_applied_batches: u64,
    holding: SipHoldingView,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache_warning: Option<String>,
}

async fn sip_capability(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, SipApiError> {
    let session = ctx.auth_user(&headers).await?;
    Ok(Json(crate::sip_rollout::capabilities(&ctx, session.account.id).await).into_response())
}

async fn sip_list_plans(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
) -> Result<Response, SipApiError> {
    let session = authorize_sip(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let plans =
        tokio::task::spawn_blocking(move || -> Result<Vec<SipPlanListItem>, SipApiError> {
            let records = repo.list_plan_records(user_id).map_err(map_repo_error)?;
            let mut latest_batches = repo.plan_latest_batches(user_id).map_err(map_repo_error)?;
            let mut calendar_previews: HashMap<String, Option<SipCalendarPreviewRecord>> =
                HashMap::new();
            let mut items = Vec::with_capacity(records.len());
            for record in records {
                let next_execution = next_execution_for_cached(
                    &repo,
                    &record.snapshot,
                    today,
                    &mut calendar_previews,
                );
                let latest_batch = latest_batches
                    .remove(&record.snapshot.plan_id)
                    .map(|summary| SipLatestBatchView {
                        effective_date: summary.effective_date.to_string(),
                        status: batch_status_str(summary.status),
                        applied_at: summary.applied_at,
                    });
                items.push(SipPlanListItem {
                    plan: plan_view(&record),
                    next_execution,
                    latest_batch,
                });
            }
            Ok(items)
        })
        .await
        .map_err(join_error_to_api)??;
    Ok(Json(SipPlanListResponse {
        as_of_date: today.to_string(),
        plans,
    })
    .into_response())
}

async fn sip_create_plan(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    payload: Result<Json<CreateSipPlanRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    crate::require_request(&ctx, &headers)?;
    let session = authorize_sip_write(&ctx, &headers, SipAccessRequirement::NewEntry).await?;
    let user_id = session.account.id;
    let idempotency_key = require_idempotency_key(&headers)?;
    let Json(request) = payload.map_err(map_json_rejection)?;

    let fund_code = validate_fund_code(&request.fund_code)?;
    let amount = parse_amount(&request.amount)?;
    let fee_rate = parse_fee_rate(request.fee_rate.as_deref())?;
    let schedule = parse_schedule_request(&request.schedule, None)?;
    let effective_from = schedule.start_date;
    let initial_version = SipPlanVersion::new(1, effective_from, schedule, amount, fee_rate)
        .map_err(map_sip_error)?;
    let plan_id = idempotent_plan_id(user_id, &idempotency_key);
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let seed_baseline = load_seed_baseline(&ctx, &session.user.board_key, &fund_code).await?;

    let (status, envelope) = tokio::task::spawn_blocking(
        move || -> Result<(StatusCode, SipPlanEnvelope), SipApiError> {
            match repo.plan_record(user_id, &plan_id) {
                Ok(existing) => {
                    if existing.snapshot.plan.versions.first() != Some(&initial_version) {
                        return Err(SipApiError::conflict(
                            "sip_idempotency_conflict",
                            "该幂等键已用于内容不同的创建请求。",
                        ));
                    }
                    let envelope = build_plan_envelope(&repo, user_id, existing, today)?;
                    Ok((StatusCode::OK, envelope))
                }
                Err(SipRepoError::NotFound) => {
                    if initial_version.effective_from < today {
                        return Err(SipApiError::bad_request(
                            "sip_invalid_schedule",
                            "开始日期不能早于今天。",
                        ));
                    }
                    let command = CreateSipPlanCommand {
                        user_id,
                        plan_id: plan_id.clone(),
                        fund_code,
                        initial_version: initial_version.clone(),
                        seed_baseline,
                    };
                    match repo.create_plan(&command) {
                        Ok(write) => {
                            log_cache_warning(&write.cache_warning);
                            let record = repo
                                .plan_record(user_id, &plan_id)
                                .map_err(map_repo_error)?;
                            let envelope = build_plan_envelope(&repo, user_id, record, today)?;
                            Ok((StatusCode::CREATED, envelope))
                        }
                        Err(SipRepoError::AlreadyExists) => {
                            let record = repo
                                .plan_record(user_id, &plan_id)
                                .map_err(map_repo_error)?;
                            if record.snapshot.plan.versions.first() != Some(&initial_version) {
                                return Err(SipApiError::conflict(
                                    "sip_idempotency_conflict",
                                    "该幂等键已用于内容不同的创建请求。",
                                ));
                            }
                            let envelope = build_plan_envelope(&repo, user_id, record, today)?;
                            Ok((StatusCode::OK, envelope))
                        }
                        Err(error) => Err(map_repo_error(error)),
                    }
                }
                Err(error) => Err(map_repo_error(error)),
            }
        },
    )
    .await
    .map_err(join_error_to_api)??;
    Ok((status, Json(envelope)).into_response())
}

/// 读取账号云端看板里该基金的现有持仓，作为新计划的底稿种子。
///
/// 读不到看板、看板没有该基金、份额为零或数据异常时返回 `None`：
/// 播种是尽力而为，真正的兜底是"总持仓校准"接口与移动端入口。
async fn load_seed_baseline(
    ctx: &Ctx,
    board_key: &str,
    fund_code: &str,
) -> Result<Option<SipManualBaseline>, SipApiError> {
    let Ok(store) = crate::require_store(ctx) else {
        return Ok(None);
    };
    let board_key = board_key.to_string();
    let board_json = tokio::task::spawn_blocking(move || store.load_board(&board_key))
        .await
        .map_err(join_error_to_api)?;
    let Ok(Some(board_json)) = board_json else {
        return Ok(None);
    };
    let Ok(board) = serde_json::from_str::<funddesk_core::model::Board>(&board_json) else {
        return Ok(None);
    };
    Ok(seed_baseline_from_board(&board, fund_code))
}

/// 把看板里该基金的现有持仓换算成手动底稿（水位 0）。
///
/// 份额与每份成本都先按客户端一致的 8 位小数清理，成本基数 = 份额 × 每份成本；
/// 份额为零或成本为零时不给成本基数（保持"成本待补全"），避免写入非法底稿。
fn seed_baseline_from_board(
    board: &funddesk_core::model::Board,
    fund_code: &str,
) -> Option<SipManualBaseline> {
    let holding = board
        .holdings
        .iter()
        .find(|holding| holding.id() == fund_code)?;
    let shares = holding.shares.filter(|shares| *shares > Decimal::ZERO)?;
    let shares = crate::sip_sync::clean_board_decimal(shares);
    let cost_basis = holding
        .cost_per_share
        .map(crate::sip_sync::clean_board_decimal)
        .and_then(|cost_per_share| shares.checked_mul(cost_per_share))
        .filter(|cost_basis| *cost_basis > Decimal::ZERO)
        .map(crate::sip_sync::clean_board_decimal);
    SipManualBaseline::new(shares, cost_basis, 0).ok()
}

async fn sip_preview_plan(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    payload: Result<Json<CreateSipPlanRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    crate::require_request(&ctx, &headers)?;
    let _session = authorize_sip(&ctx, &headers, SipAccessRequirement::NewEntry).await?;
    let Json(request) = payload.map_err(map_json_rejection)?;

    let fund_code = validate_fund_code(&request.fund_code)?;
    let amount = parse_amount(&request.amount)?;
    let fee_rate = parse_fee_rate(request.fee_rate.as_deref())?;
    let schedule = parse_schedule_request(&request.schedule, None)?;
    let effective_from = schedule.start_date;
    let initial_version = SipPlanVersion::new(1, effective_from, schedule, amount, fee_rate)
        .map_err(map_sip_error)?;
    let plan = SipPlan::new(initial_version).map_err(map_sip_error)?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    if effective_from < today {
        return Err(SipApiError::bad_request(
            "sip_invalid_schedule",
            "开始日期不能早于今天。",
        ));
    }
    let repo = sip_repository(&ctx)?;
    let next_execution = tokio::task::spawn_blocking(move || {
        next_execution_for_plan(&repo, &fund_code, &plan, None, today)
    })
    .await
    .map_err(join_error_to_api)?;
    Ok(Json(SipPlanPreviewResponse {
        as_of_date: today.to_string(),
        next_execution,
    })
    .into_response())
}

async fn sip_plan_detail(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(plan_id): Path<String>,
) -> Result<Response, SipApiError> {
    let session = authorize_sip(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    validate_plan_id(&plan_id)?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let envelope = tokio::task::spawn_blocking(move || -> Result<SipPlanEnvelope, SipApiError> {
        let record = repo
            .plan_record(user_id, &plan_id)
            .map_err(map_repo_error)?;
        build_plan_envelope(&repo, user_id, record, today)
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(envelope).into_response())
}

async fn sip_revise_plan(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(plan_id): Path<String>,
    payload: Result<Json<ReviseSipPlanRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    crate::require_request(&ctx, &headers)?;
    let session =
        authorize_sip_write(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    validate_plan_id(&plan_id)?;
    let Json(request) = payload.map_err(map_json_rejection)?;
    let amount = parse_amount(&request.amount)?;
    let fee_rate = parse_fee_rate(request.fee_rate.as_deref())?;
    let effective_from = parse_date_field(
        &request.effective_from,
        "sip_invalid_effective_date",
        "生效日期格式无效。",
    )?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let envelope = tokio::task::spawn_blocking(move || -> Result<SipPlanEnvelope, SipApiError> {
        let record = repo
            .plan_record(user_id, &plan_id)
            .map_err(map_repo_error)?;
        if effective_from <= today {
            return Err(SipApiError::bad_request(
                "sip_invalid_effective_date",
                "修改未来必须从今天之后的日期生效。",
            ));
        }
        let latest = record
            .snapshot
            .plan
            .versions
            .last()
            .ok_or_else(SipApiError::service_unavailable)?;
        let inherited_start = Some(latest.schedule.start_date);
        let schedule = parse_schedule_request(&request.schedule, inherited_start)?;
        let latest_matches = record.snapshot.plan.versions.last().is_some_and(|version| {
            version_terms_match(version, effective_from, &schedule, amount, fee_rate)
        });
        if record.snapshot.revision != request.expected_revision {
            if record.snapshot.revision == request.expected_revision.saturating_add(1)
                && latest_matches
            {
                return build_plan_envelope(&repo, user_id, record, today);
            }
            return Err(SipApiError::revision_conflict(record.snapshot.revision));
        }
        let version_number = latest
            .version
            .checked_add(1)
            .ok_or_else(SipApiError::service_unavailable)?;
        let new_version = SipPlanVersion::new(
            version_number,
            effective_from,
            schedule.clone(),
            amount,
            fee_rate,
        )
        .map_err(map_sip_error)?;
        let command = ReviseSipPlanCommand {
            user_id,
            plan_id: plan_id.clone(),
            expected_revision: request.expected_revision,
            new_version,
        };
        match repo.revise_plan(&command) {
            Ok(write) => {
                log_cache_warning(&write.cache_warning);
                let updated = repo
                    .plan_record(user_id, &plan_id)
                    .map_err(map_repo_error)?;
                build_plan_envelope(&repo, user_id, updated, today)
            }
            Err(SipRepoError::RevisionConflict { current_revision }) => {
                let refreshed = repo
                    .plan_record(user_id, &plan_id)
                    .map_err(map_repo_error)?;
                let duplicate = current_revision == request.expected_revision.saturating_add(1)
                    && refreshed
                        .snapshot
                        .plan
                        .versions
                        .last()
                        .is_some_and(|version| {
                            version_terms_match(
                                version,
                                effective_from,
                                &schedule,
                                amount,
                                fee_rate,
                            )
                        });
                if duplicate {
                    build_plan_envelope(&repo, user_id, refreshed, today)
                } else {
                    Err(SipApiError::revision_conflict(current_revision))
                }
            }
            Err(error) => Err(map_repo_error(error)),
        }
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(envelope).into_response())
}

async fn sip_pause_plan(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(plan_id): Path<String>,
    payload: Result<Json<SipPlanStatusRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    sip_change_plan_status(ctx, headers, plan_id, payload, SipPlanStatus::Paused).await
}

async fn sip_resume_plan(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(plan_id): Path<String>,
    payload: Result<Json<SipPlanStatusRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    sip_change_plan_status(ctx, headers, plan_id, payload, SipPlanStatus::Active).await
}

async fn sip_stop_plan(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(plan_id): Path<String>,
    payload: Result<Json<SipPlanStatusRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    sip_change_plan_status(ctx, headers, plan_id, payload, SipPlanStatus::Stopped).await
}

async fn sip_change_plan_status(
    ctx: Arc<Ctx>,
    headers: HeaderMap,
    plan_id: String,
    payload: Result<Json<SipPlanStatusRequest>, JsonRejection>,
    target: SipPlanStatus,
) -> Result<Response, SipApiError> {
    crate::require_request(&ctx, &headers)?;
    let session =
        authorize_sip_write(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    validate_plan_id(&plan_id)?;
    let Json(request) = payload.map_err(map_json_rejection)?;
    let requested_effective = request
        .effective_from
        .as_deref()
        .map(|raw| parse_date_field(raw, "sip_invalid_effective_date", "生效日期格式无效。"))
        .transpose()?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let envelope = tokio::task::spawn_blocking(move || -> Result<SipPlanEnvelope, SipApiError> {
        let record = repo
            .plan_record(user_id, &plan_id)
            .map_err(map_repo_error)?;
        let latest_status = record
            .snapshot
            .plan
            .status_changes
            .last()
            .map_or(SipPlanStatus::Active, |change| change.status);
        if latest_status == target {
            return build_plan_envelope(&repo, user_id, record, today);
        }
        if record.snapshot.revision != request.expected_revision {
            return Err(SipApiError::revision_conflict(record.snapshot.revision));
        }
        let effective_from = match requested_effective {
            Some(date) => {
                if date < today {
                    return Err(SipApiError::bad_request(
                        "sip_invalid_effective_date",
                        "生效日期不能早于今天。",
                    ));
                }
                date
            }
            None => default_status_effective_date(
                today,
                record.snapshot.confirmed_through,
                record
                    .snapshot
                    .plan
                    .status_changes
                    .last()
                    .map(|change| change.effective_from),
            )?,
        };
        let command = ChangeSipPlanStatusCommand {
            user_id,
            plan_id: plan_id.clone(),
            expected_revision: request.expected_revision,
            status: target,
            effective_from,
        };
        match repo.change_status(&command) {
            Ok(write) => {
                log_cache_warning(&write.cache_warning);
                let updated = repo
                    .plan_record(user_id, &plan_id)
                    .map_err(map_repo_error)?;
                build_plan_envelope(&repo, user_id, updated, today)
            }
            Err(SipRepoError::RevisionConflict { current_revision }) => {
                let refreshed = repo
                    .plan_record(user_id, &plan_id)
                    .map_err(map_repo_error)?;
                let latest_status = refreshed
                    .snapshot
                    .plan
                    .status_changes
                    .last()
                    .map_or(SipPlanStatus::Active, |change| change.status);
                if latest_status == target {
                    build_plan_envelope(&repo, user_id, refreshed, today)
                } else {
                    Err(SipApiError::revision_conflict(current_revision))
                }
            }
            Err(error) => Err(map_repo_error(error)),
        }
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(envelope).into_response())
}

async fn sip_list_batches(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(plan_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, SipApiError> {
    let session = authorize_sip(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    validate_plan_id(&plan_id)?;
    let limit = parse_limit(query.get("limit"))?;
    let before = query
        .get("before")
        .map(|raw| parse_date_field(raw, "sip_invalid_date", "分页日期格式无效。"))
        .transpose()?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let response =
        tokio::task::spawn_blocking(move || -> Result<SipBatchesResponse, SipApiError> {
            let page = repo
                .plan_batches_page(user_id, &plan_id, limit, before)
                .map_err(|error| match error {
                    SipRepoError::NotFound => {
                        SipApiError::not_found("sip_plan_not_found", "计划不存在。")
                    }
                    other => map_repo_error(other),
                })?;
            let next_before = if page.has_more {
                page.batches.last().map(|entry| {
                    entry
                        .batch
                        .plan_occurrence
                        .occurrence
                        .effective_date
                        .to_string()
                })
            } else {
                None
            };
            let batches = page.batches.iter().map(batch_view).collect();
            Ok(SipBatchesResponse {
                as_of_date: today.to_string(),
                plan_id: page.plan_id,
                fund_code: page.fund_code,
                batches,
                has_more: page.has_more,
                next_before,
                holding: holding_view(&page.holding),
            })
        })
        .await
        .map_err(join_error_to_api)??;
    Ok(Json(response).into_response())
}

async fn sip_batch_detail(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path((plan_id, effective_date)): Path<(String, String)>,
) -> Result<Response, SipApiError> {
    let session = authorize_sip(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    validate_plan_id(&plan_id)?;
    let effective_date =
        parse_date_field(&effective_date, "sip_invalid_date", "批次日期格式无效。")?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let response =
        tokio::task::spawn_blocking(move || -> Result<SipBatchDetailResponse, SipApiError> {
            let detail = repo
                .plan_batch_detail(user_id, &plan_id, effective_date)
                .map_err(|error| match error {
                    SipRepoError::NotFound => {
                        SipApiError::not_found("sip_batch_not_found", "该期批次不存在。")
                    }
                    other => map_repo_error(other),
                })?;
            Ok(SipBatchDetailResponse {
                as_of_date: today.to_string(),
                plan_id: detail.plan_id,
                fund_code: detail.fund_code,
                batch: batch_view(&detail.batch),
                holding: holding_view(&detail.holding),
            })
        })
        .await
        .map_err(join_error_to_api)??;
    Ok(Json(response).into_response())
}

async fn sip_batch_not_debited(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path((plan_id, effective_date)): Path<(String, String)>,
) -> Result<Response, SipApiError> {
    crate::require_request(&ctx, &headers)?;
    let session =
        authorize_sip_write(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    validate_plan_id(&plan_id)?;
    let effective_date =
        parse_date_field(&effective_date, "sip_invalid_date", "批次日期格式无效。")?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let response =
        tokio::task::spawn_blocking(move || -> Result<SipBatchActionResponse, SipApiError> {
            let write = match repo.mark_not_debited(&MarkSipBatchNotDebitedCommand {
                user_id,
                plan_id: plan_id.clone(),
                effective_date,
            }) {
                Ok(write) => write,
                Err(SipRepoError::NotFound) => {
                    return Err(SipApiError::not_found(
                        "sip_batch_not_found",
                        "该期批次不存在。",
                    ))
                }
                Err(error) => return Err(map_repo_error(error)),
            };
            log_cache_warning(&write.cache_warning);
            let changed = write.value.changed;
            let detail = repo
                .plan_batch_detail(user_id, &plan_id, effective_date)
                .map_err(|error| match error {
                    SipRepoError::NotFound => {
                        SipApiError::not_found("sip_batch_not_found", "该期批次不存在。")
                    }
                    other => map_repo_error(other),
                })?;
            Ok(SipBatchActionResponse {
                as_of_date: today.to_string(),
                plan_id: detail.plan_id,
                fund_code: detail.fund_code,
                changed,
                batch: batch_view(&detail.batch),
                holding: holding_view(&detail.holding),
            })
        })
        .await
        .map_err(join_error_to_api)??;
    Ok(Json(response).into_response())
}

async fn sip_set_total_holding(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(fund_code): Path<String>,
    payload: Result<Json<SetSipTotalHoldingRequest>, JsonRejection>,
) -> Result<Response, SipApiError> {
    crate::require_request(&ctx, &headers)?;
    let session =
        authorize_sip_write(&ctx, &headers, SipAccessRequirement::ExistingOrEntry).await?;
    let user_id = session.account.id;
    let fund_code = validate_fund_code(&fund_code)?;
    let capabilities = crate::sip_rollout::capabilities(&ctx, user_id).await;
    if !capabilities.entry_enabled
        && !crate::sip_rollout::has_existing_sip_fund_state(&ctx, user_id, fund_code.clone()).await
    {
        return Err(SipApiError::not_found(
            "sip_entry_unavailable",
            "定投计划暂未开放。",
        ));
    }
    let Json(request) = payload.map_err(map_json_rejection)?;
    let shares = parse_holding_decimal(
        &request.shares,
        "sip_invalid_holding_shares",
        "总份额必须为非负数字字符串，最多 28 位小数。",
    )?;
    let cost_basis = request
        .cost_basis
        .as_deref()
        .map(|raw| {
            parse_holding_decimal(
                raw,
                "sip_invalid_holding_cost_basis",
                "总成本必须为非负数字字符串，最多 28 位小数。",
            )
        })
        .transpose()?;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let repo = sip_repository(&ctx)?;
    let response =
        tokio::task::spawn_blocking(move || -> Result<SetSipTotalHoldingResponse, SipApiError> {
            let write = repo
                .set_total_holding(&SetSipTotalHoldingCommand {
                    user_id,
                    fund_code: fund_code.clone(),
                    shares,
                    cost_basis,
                })
                .map_err(map_repo_error)?;
            log_cache_warning(&write.cache_warning);
            let value = write.value;
            let holding = holding_view(&SipHoldingSnapshot {
                fund_code: value.fund_code.clone(),
                manual: value.manual,
                projection: value.projection,
                account_watermark: value.account_watermark,
            });
            Ok(SetSipTotalHoldingResponse {
                as_of_date: today.to_string(),
                fund_code: value.fund_code,
                changed: value.changed,
                settled_watermark: value.settled_watermark,
                previous_manual_watermark: value.previous_manual_watermark,
                absorbed_applied_batches: value.absorbed_applied_batches,
                holding,
                cache_warning: write.cache_warning,
            })
        })
        .await
        .map_err(join_error_to_api)??;
    Ok(Json(response).into_response())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipPlanListItem {
    #[serde(flatten)]
    item: SipPlanListItem,
    fund_name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipHoldingItem {
    #[serde(flatten)]
    holding: SipHoldingView,
    fund_name: Option<String>,
    applied_batches: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipJobView {
    state: String,
    reason: Option<String>,
    attempts: u32,
    next_attempt_at: Option<String>,
    updated_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipBatchItem {
    #[serde(flatten)]
    batch: SipBatchView,
    job: Option<AdminSipJobView>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipStatsView {
    total_plans: usize,
    active_plans: usize,
    paused_plans: usize,
    stopped_plans: usize,
    managed_funds: usize,
    applied_batches: u64,
    pending_batches: u64,
    latest_applied_date: Option<String>,
    next_processing_date: Option<String>,
}

async fn admin_sip_user_overview(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path(user_id): Path<u64>,
) -> Result<Response, SipApiError> {
    crate::require_internal(&ctx, &headers)?;
    let capabilities = crate::sip_rollout::capabilities(&ctx, user_id).await;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let today_text = today.to_string();
    let store = ctx
        .store
        .clone()
        .ok_or_else(SipApiError::service_unavailable)?;
    let fallback_policy = ctx.config.sip_rollout_policy.clone();
    let build_enabled = ctx.config.sip_entry_build_enabled;
    let repo = sip_repository(&ctx)?;
    let payload = tokio::task::spawn_blocking(move || -> Result<Value, SipApiError> {
        if !repo.account_exists(user_id).map_err(map_repo_error)? {
            return Err(SipApiError::not_found(
                "sip_account_not_found",
                "账号不存在。",
            ));
        }
        let rollout_mode = match crate::sip_rollout::load_policy(&store, &fallback_policy) {
            Ok(policy) if build_enabled => policy.mode.as_str(),
            _ => "off",
        };
        let fund_names = load_admin_fund_names(&store, user_id);
        let records = repo.list_plan_records(user_id).map_err(map_repo_error)?;
        let mut latest_batches = repo.plan_latest_batches(user_id).map_err(map_repo_error)?;
        let mut calendar_previews: HashMap<String, Option<SipCalendarPreviewRecord>> =
            HashMap::new();
        let mut plans = Vec::with_capacity(records.len());
        let mut active_plans = 0_usize;
        let mut paused_plans = 0_usize;
        let mut stopped_plans = 0_usize;
        let mut next_processing_date: Option<NaiveDate> = None;
        for record in records {
            let snapshot = &record.snapshot;
            let view = plan_view(&record);
            match view.status {
                "active" => active_plans += 1,
                "paused" => paused_plans += 1,
                _ => stopped_plans += 1,
            }
            let next_execution =
                next_execution_for_cached(&repo, snapshot, today, &mut calendar_previews);
            if view.status == "active" {
                if let Some(execution) = &next_execution {
                    if let Ok(date) =
                        NaiveDate::parse_from_str(&execution.effective_date, "%Y-%m-%d")
                    {
                        next_processing_date = Some(match next_processing_date {
                            Some(current) => current.min(date),
                            None => date,
                        });
                    }
                }
            }
            let latest_batch =
                latest_batches
                    .remove(&snapshot.plan_id)
                    .map(|summary| SipLatestBatchView {
                        effective_date: summary.effective_date.to_string(),
                        status: batch_status_str(summary.status),
                        applied_at: summary.applied_at,
                    });
            plans.push(AdminSipPlanListItem {
                item: SipPlanListItem {
                    plan: view,
                    next_execution,
                    latest_batch,
                },
                fund_name: fund_names.get(&snapshot.fund_code).cloned(),
            });
        }
        let projections = repo.account_projections(user_id).map_err(map_repo_error)?;
        let applied_by_fund = repo
            .fund_applied_batch_counts(user_id)
            .map_err(map_repo_error)?;
        let mut holdings = Vec::with_capacity(projections.len());
        for projection in &projections {
            let holding = repo
                .holding_snapshot(user_id, &projection.fund_code)
                .map_err(map_repo_error)?;
            holdings.push(AdminSipHoldingItem {
                holding: holding_view(&holding),
                fund_name: fund_names.get(&projection.fund_code).cloned(),
                applied_batches: applied_by_fund
                    .get(&projection.fund_code)
                    .copied()
                    .unwrap_or(0),
            });
        }
        let summary = repo
            .account_admin_summary(user_id)
            .map_err(map_repo_error)?;
        let stats = AdminSipStatsView {
            total_plans: active_plans + paused_plans + stopped_plans,
            active_plans,
            paused_plans,
            stopped_plans,
            managed_funds: holdings.len(),
            applied_batches: summary.applied_batches,
            pending_batches: summary.pending_batches,
            latest_applied_date: summary.latest_applied_date.map(|date| date.to_string()),
            next_processing_date: next_processing_date.map(|date| date.to_string()),
        };
        Ok(json!({
            "asOfDate": today_text,
            "capability": capabilities,
            "rolloutMode": rollout_mode,
            "account": {
                "committedWatermark": summary.committed_watermark,
                "projectionRevision": summary.projection_revision,
                "updatedAt": summary.updated_at,
            },
            "plans": plans,
            "holdings": holdings,
            "stats": stats,
        }))
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(payload).into_response())
}

async fn admin_sip_plan_detail(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path((user_id, plan_id)): Path<(u64, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, SipApiError> {
    crate::require_internal(&ctx, &headers)?;
    validate_plan_id(&plan_id)?;
    let page = query
        .get("page")
        .and_then(|raw| raw.parse::<u32>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(1)
        .min(1_000_000);
    let page_size = 20_u32;
    let today = schedule_date_in_shanghai(ctx.sip_clock.now());
    let store = ctx
        .store
        .clone()
        .ok_or_else(SipApiError::service_unavailable)?;
    let repo = sip_repository(&ctx)?;
    let payload = tokio::task::spawn_blocking(move || -> Result<Value, SipApiError> {
        let record = repo
            .plan_record(user_id, &plan_id)
            .map_err(|error| match error {
                SipRepoError::NotFound => {
                    SipApiError::not_found("sip_plan_not_found", "未找到该计划或不属于该账号。")
                }
                other => map_repo_error(other),
            })?;
        let next_execution = next_execution_for(&repo, &record.snapshot, today);
        let fund_names = load_admin_fund_names(&store, user_id);
        let fund_name = fund_names.get(&record.snapshot.fund_code).cloned();
        let page_result = repo
            .admin_plan_batches_page(user_id, &plan_id, page, page_size)
            .map_err(|error| match error {
                SipRepoError::NotFound => {
                    SipApiError::not_found("sip_plan_not_found", "未找到该计划或不属于该账号。")
                }
                other => map_repo_error(other),
            })?;
        let jobs = repo
            .admin_plan_jobs(user_id, &plan_id)
            .map_err(map_repo_error)?;
        let batches = page_result
            .batches
            .iter()
            .map(|record| {
                let effective_date = record
                    .batch
                    .plan_occurrence
                    .occurrence
                    .effective_date
                    .to_string();
                AdminSipBatchItem {
                    batch: batch_view(record),
                    job: jobs.get(&effective_date).map(admin_job_view),
                }
            })
            .collect::<Vec<_>>();
        let total = page_result.total;
        Ok(json!({
            "asOfDate": today.to_string(),
            "fundName": fund_name,
            "plan": plan_view(&record),
            "nextExecution": next_execution,
            "holding": holding_view(&page_result.holding),
            "batches": batches,
            "page": page,
            "pageSize": page_size,
            "total": total,
            "hasMore": u64::from(page).saturating_mul(u64::from(page_size)) < total,
            "counts": {
                "applied": page_result.applied_count,
                "pending": page_result.pending_count,
                "skipped": page_result.skipped_count,
                "reversed": page_result.reversed_count,
            },
        }))
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(payload).into_response())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipEventView {
    id: u64,
    event: String,
    from_state: Option<String>,
    to_state: Option<String>,
    reason: Option<String>,
    attempt: Option<u32>,
    actor_type: String,
    actor: String,
    message: Option<String>,
    created_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminSipJobDetailView {
    state: Option<String>,
    reason: Option<String>,
    attempts: Option<u32>,
    next_attempt_at: Option<String>,
    lease_expires_at: Option<String>,
    lease_active: bool,
    completed_at: Option<String>,
    updated_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AdminSipActionRequest {
    #[serde(default)]
    reason: String,
}

async fn admin_sip_overview(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, SipApiError> {
    crate::require_internal(&ctx, &headers)?;
    let now = ctx.sip_clock.now();
    let today = schedule_date_in_shanghai(now);
    let page = query
        .get("page")
        .and_then(|raw| raw.parse::<u64>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(1)
        .min(1_000_000);
    let filter = query
        .get("filter")
        .map(String::as_str)
        .filter(|value| {
            matches!(
                *value,
                "attention" | "all" | "blocked" | "retry" | "waiting" | "leased"
            )
        })
        .unwrap_or("attention")
        .to_string();
    let page_size = 20_u32;
    let repo = sip_repository(&ctx)?;
    let payload = tokio::task::spawn_blocking(move || -> Result<Value, SipApiError> {
        let summary = repo
            .admin_overview_summary(now, today)
            .map_err(map_admin_repo_error)?;
        let (jobs, total) = repo
            .admin_jobs_page(now, today, &filter, page, page_size)
            .map_err(map_admin_repo_error)?;
        let cutoff = today - ChronoDuration::days(SIP_MONITOR_LONG_WAIT_DAYS);
        let views = jobs
            .into_iter()
            .map(|row| {
                let long_waiting = row.state == "waiting" && row.effective_date <= cutoff;
                let high_attempt = row.state == "retry_scheduled"
                    && row.attempts >= SIP_MONITOR_HIGH_ATTEMPT_THRESHOLD;
                let expired_lease = row.state == "leased"
                    && row.lease_expires_at.is_some_and(|expires| expires <= now);
                let blocked = row.state == "blocked";
                let lease_active = row.state == "leased" && !expired_lease;
                json!({
                    "userId": row.user_id,
                    "planId": row.plan_id,
                    "fundCode": row.fund_code,
                    "effectiveDate": row.effective_date.to_string(),
                    "scheduledDates": row.scheduled_dates,
                    "plannedAmount": fmt_decimal(&row.planned_amount),
                    "plannedFeeRate": fmt_decimal(&row.planned_fee_rate),
                    "batchStatus": row.batch_status,
                    "state": row.state,
                    "reason": row.reason,
                    "attempts": row.attempts,
                    "nextAttemptAt": row.next_attempt_at.map(fmt_utc_to_shanghai),
                    "leaseExpiresAt": row.lease_expires_at.map(fmt_utc_to_shanghai),
                    "leaseActive": lease_active,
                    "updatedAt": row.updated_at,
                    "flags": {
                        "longWaiting": long_waiting,
                        "highAttempt": high_attempt,
                        "expiredLease": expired_lease,
                        "blocked": blocked,
                    }
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "asOfDate": today.to_string(),
            "generatedAt": fmt_utc_to_shanghai_seconds(now),
            "thresholds": {
                "highAttempts": SIP_MONITOR_HIGH_ATTEMPT_THRESHOLD,
                "longWaitDays": SIP_MONITOR_LONG_WAIT_DAYS,
                "pageSize": page_size,
            },
            "summary": {
                "totalJobs": summary.total_jobs,
                "readyJobs": summary.ready_jobs,
                "waitingJobs": summary.waiting_jobs,
                "retryJobs": summary.retry_jobs,
                "leasedJobs": summary.leased_jobs,
                "expiredLeases": summary.expired_leases,
                "blockedJobs": summary.blocked_jobs,
                "cancelledJobs": summary.cancelled_jobs,
                "completedJobs": summary.completed_jobs,
                "pendingBatches": summary.pending_batches,
                "affectedUsers": summary.affected_users,
                "attentionJobs": summary.attention_jobs,
                "highAttemptRetryJobs": summary.high_attempt_retry_jobs,
                "longWaitingJobs": summary.long_waiting_jobs,
                "oldestWaitingDate": summary.oldest_waiting_date.map(|date| date.to_string()),
                "oldestWaitingDays": summary.oldest_waiting_age_seconds
                    .map(|seconds| seconds / 86_400),
                "maxActiveAttempts": summary.max_active_attempts,
            },
            "jobs": views,
            "page": page,
            "pageSize": page_size,
            "total": total,
            "hasMore": page.saturating_mul(u64::from(page_size)) < total,
            "filter": filter,
        }))
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(payload).into_response())
}

async fn admin_sip_job_detail(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path((user_id, plan_id, effective_date)): Path<(u64, String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, SipApiError> {
    crate::require_internal(&ctx, &headers)?;
    validate_plan_id(&plan_id)?;
    let effective_date = NaiveDate::parse_from_str(&effective_date, "%Y-%m-%d")
        .map_err(|_| SipApiError::bad_request("sip_invalid_date", "执行日期格式无效。"))?;
    let page = query
        .get("page")
        .and_then(|raw| raw.parse::<u64>().ok())
        .filter(|value| *value >= 1)
        .unwrap_or(1)
        .min(1_000_000);
    let event_page_size = 20_u32;
    let now = ctx.sip_clock.now();
    let today = schedule_date_in_shanghai(now);
    let store = ctx
        .store
        .clone()
        .ok_or_else(SipApiError::service_unavailable)?;
    let repo = sip_repository(&ctx)?;
    let payload = tokio::task::spawn_blocking(move || -> Result<Value, SipApiError> {
        let detail = repo
            .plan_batch_detail(user_id, &plan_id, effective_date)
            .map_err(map_admin_repo_error)?;
        let snapshot = match repo.job_snapshot(&SipJobKey {
            user_id,
            plan_id: plan_id.clone(),
            effective_date,
        }) {
            Ok(snapshot) => Some(snapshot),
            Err(SipRepoError::JobNotFound | SipRepoError::NotFound) => None,
            Err(error) => return Err(map_admin_repo_error(error)),
        };
        let job_updated = repo
            .admin_plan_jobs(user_id, &plan_id)
            .ok()
            .and_then(|mut jobs| jobs.remove(&effective_date.to_string()));
        let events_page = repo
            .admin_job_events_page(user_id, &plan_id, effective_date, page, event_page_size)
            .map_err(map_admin_repo_error)?;
        let fund_name = load_admin_fund_names(&store, user_id)
            .get(&detail.fund_code)
            .cloned();
        let batch_status = batch_status_str(detail.batch.batch.status);
        let pending_batch =
            detail.batch.batch.status == funddesk_core::sip::SipBatchStatus::Pending;
        let state = snapshot.as_ref().map(|job| job.state.as_sql().to_string());
        let lease_active = snapshot.as_ref().is_some_and(|job| {
            job.state == SipJobState::Leased
                && job.lease_expires_at.is_some_and(|expires| expires > now)
        });
        let job_finished = matches!(
            snapshot.as_ref().map(|job| job.state),
            Some(SipJobState::Completed | SipJobState::Cancelled)
        );
        let can_retry = pending_batch && snapshot.is_some() && !job_finished && !lease_active;
        let can_skip = pending_batch && snapshot.is_some();
        let retry_hint = if can_retry {
            String::new()
        } else if !pending_batch {
            "仅待入账批次可以重新尝试。".to_string()
        } else if snapshot.is_none() {
            "任务记录不存在。".to_string()
        } else if job_finished {
            "任务已结束，无需重新尝试。".to_string()
        } else {
            "任务正在处理中，请等待租约到期或下一轮自动释放。".to_string()
        };
        let skip_hint = if can_skip {
            String::new()
        } else if !pending_batch {
            "仅待入账批次可以跳过；已入账或已关闭批次不可跳过。".to_string()
        } else {
            "任务记录不存在。".to_string()
        };
        let events = events_page
            .events
            .into_iter()
            .map(|event| admin_sip_event_view(&event))
            .collect::<Vec<_>>();
        let job_view = AdminSipJobDetailView {
            state,
            reason: snapshot
                .as_ref()
                .and_then(|job| job.reason.map(|reason| reason.as_sql().to_string())),
            attempts: snapshot.as_ref().map(|job| job.attempts),
            next_attempt_at: snapshot
                .as_ref()
                .and_then(|job| job.next_attempt_at)
                .or_else(|| job_updated.as_ref().and_then(|row| row.next_attempt_at))
                .map(fmt_utc_to_shanghai),
            lease_expires_at: snapshot
                .as_ref()
                .and_then(|job| job.lease_expires_at)
                .map(fmt_utc_to_shanghai),
            lease_active,
            completed_at: snapshot
                .as_ref()
                .and_then(|job| job.completed_at)
                .map(fmt_utc_to_shanghai),
            updated_at: job_updated.and_then(|row| row.updated_at),
        };
        Ok(json!({
            "asOfDate": today.to_string(),
            "generatedAt": fmt_utc_to_shanghai_seconds(now),
            "userId": user_id,
            "planId": plan_id,
            "fundCode": detail.fund_code,
            "fundName": fund_name,
            "effectiveDate": effective_date.to_string(),
            "batchStatus": batch_status,
            "batch": batch_view(&detail.batch),
            "holding": holding_view(&detail.holding),
            "job": job_view,
            "actions": {
                "canRetry": can_retry,
                "canSkip": can_skip,
                "retryHint": retry_hint,
                "skipHint": skip_hint,
            },
            "events": events,
            "eventsPage": page,
            "eventsPageSize": event_page_size,
            "eventsTotal": events_page.total,
            "eventsHasMore": page.saturating_mul(u64::from(event_page_size)) < events_page.total,
        }))
    })
    .await
    .map_err(join_error_to_api)??;
    Ok(Json(payload).into_response())
}

async fn admin_sip_job_retry(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path((user_id, plan_id, effective_date)): Path<(u64, String, String)>,
    Json(request): Json<AdminSipActionRequest>,
) -> Result<Response, SipApiError> {
    let actor = crate::require_internal(&ctx, &headers)?;
    validate_plan_id(&plan_id)?;
    let effective_date = NaiveDate::parse_from_str(&effective_date, "%Y-%m-%d")
        .map_err(|_| SipApiError::bad_request("sip_invalid_date", "执行日期格式无效。"))?;
    let now = ctx.sip_clock.now();
    let repo = sip_repository(&ctx)?;
    let actor_for_repo = actor.clone();
    let reason_for_repo = request.reason.clone();
    let journal_plan = plan_id.clone();
    let job = tokio::task::spawn_blocking(move || {
        repo.admin_retry_job(
            user_id,
            &journal_plan,
            effective_date,
            &actor_for_repo,
            &reason_for_repo,
            now,
        )
    })
    .await
    .map_err(join_error_to_api)?
    .map_err(map_admin_repo_error)?;
    if let Some(store) = &ctx.store {
        store.audit(
            &format!("admin:{actor}"),
            "手动重试定投任务",
            &format!("user#{user_id}"),
            &format!(
                "计划 {plan_id} 执行日 {effective_date} 重新排队，原因：{}",
                sanitize_log_text(request.reason.trim())
            ),
            "",
        );
    }
    Ok(Json(json!({
        "ok": true,
        "message": "任务已重新排队，worker 将在下一轮处理。",
        "job": {
            "state": job.state.as_sql(),
            "reason": job.reason.map(|reason| reason.as_sql()),
            "attempts": job.attempts,
            "nextAttemptAt": job.next_attempt_at.map(fmt_utc_to_shanghai),
        }
    }))
    .into_response())
}

async fn admin_sip_job_skip(
    State(ctx): State<Arc<Ctx>>,
    headers: HeaderMap,
    Path((user_id, plan_id, effective_date)): Path<(u64, String, String)>,
    Json(request): Json<AdminSipActionRequest>,
) -> Result<Response, SipApiError> {
    let actor = crate::require_internal(&ctx, &headers)?;
    validate_plan_id(&plan_id)?;
    let effective_date = NaiveDate::parse_from_str(&effective_date, "%Y-%m-%d")
        .map_err(|_| SipApiError::bad_request("sip_invalid_date", "执行日期格式无效。"))?;
    let now = ctx.sip_clock.now();
    let repo = sip_repository(&ctx)?;
    let actor_for_repo = actor.clone();
    let reason_for_repo = request.reason.clone();
    let journal_plan = plan_id.clone();
    let write = tokio::task::spawn_blocking(move || {
        repo.admin_skip_batch(
            user_id,
            &journal_plan,
            effective_date,
            &actor_for_repo,
            &reason_for_repo,
            now,
        )
    })
    .await
    .map_err(join_error_to_api)?
    .map_err(map_admin_repo_error)?;
    log_cache_warning(&write.cache_warning);
    let job = write.value;
    if let Some(store) = &ctx.store {
        store.audit(
            &format!("admin:{actor}"),
            "手动跳过定投批次",
            &format!("user#{user_id}"),
            &format!(
                "计划 {plan_id} 执行日 {effective_date} 标记跳过并关闭批次，原因：{}",
                sanitize_log_text(request.reason.trim())
            ),
            "",
        );
    }
    Ok(Json(json!({
        "ok": true,
        "message": "已标记跳过，批次已关闭，本期不会入账。",
        "job": {
            "state": job.state.as_sql(),
            "reason": job.reason.map(|reason| reason.as_sql()),
            "attempts": job.attempts,
        }
    }))
    .into_response())
}

fn admin_sip_event_view(event: &SipAdminJobEventRow) -> AdminSipEventView {
    AdminSipEventView {
        id: event.id,
        event: event.event.clone(),
        from_state: event.from_state.clone(),
        to_state: event.to_state.clone(),
        reason: event.reason.clone(),
        attempt: event.attempt,
        actor_type: event.actor_type.clone(),
        actor: event.actor.clone(),
        message: event.message.clone(),
        created_at: fmt_utc_to_shanghai_seconds(event.created_at),
    }
}

fn map_admin_repo_error(error: SipRepoError) -> SipApiError {
    match error {
        SipRepoError::InvalidInput(message) => {
            eprintln!(
                "FundDesk SIP 管理操作被拒绝：{}",
                sanitize_log_text(&message)
            );
            SipApiError::bad_request("sip_admin_rejected", message)
        }
        SipRepoError::NotFound | SipRepoError::JobNotFound => {
            SipApiError::not_found("sip_job_not_found", "未找到该定投批次或任务。")
        }
        other => map_repo_error(other),
    }
}

fn fmt_utc_to_shanghai_seconds(value: DateTime<Utc>) -> String {
    let offset = chrono::FixedOffset::east_opt(8 * 3600).expect("valid UTC+8 offset");
    value
        .with_timezone(&offset)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn admin_job_view(row: &SipAdminJobRow) -> AdminSipJobView {
    AdminSipJobView {
        state: row.state.clone(),
        reason: row.reason.clone(),
        attempts: row.attempts,
        next_attempt_at: row.next_attempt_at.map(fmt_utc_to_shanghai),
        updated_at: row.updated_at.clone(),
    }
}

fn fmt_utc_to_shanghai(value: DateTime<Utc>) -> String {
    let offset = chrono::FixedOffset::east_opt(8 * 3600).expect("valid UTC+8 offset");
    value
        .with_timezone(&offset)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

fn load_admin_fund_names(store: &crate::store::Store, user_id: u64) -> HashMap<String, String> {
    let Ok(mut connection) = store.pool().get_conn() else {
        return HashMap::new();
    };
    let row: Result<Option<String>, _> = connection.exec_first(
        "SELECT w.board_json FROM app_users a \
         JOIN web_users w ON BINARY w.token_hash = BINARY a.board_key \
         WHERE a.id = ? LIMIT 1",
        (user_id,),
    );
    let Ok(Some(board_json)) = row else {
        return HashMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&board_json) else {
        return HashMap::new();
    };
    let board_value = parsed.get("board").cloned().unwrap_or(parsed);
    let Ok(board) = serde_json::from_value::<funddesk_core::model::Board>(board_value) else {
        return HashMap::new();
    };
    board
        .holdings
        .into_iter()
        .filter_map(|holding| {
            let name = holding.fund.name.trim().to_string();
            (!name.is_empty()).then_some((holding.fund.code, name))
        })
        .collect()
}

fn sip_repository(ctx: &Arc<Ctx>) -> Result<SipRepository, SipApiError> {
    let store = ctx
        .store
        .as_ref()
        .ok_or_else(SipApiError::service_unavailable)?;
    Ok(SipRepository::with_cache(
        store.pool(),
        Arc::new(crate::sip_cache::CtxSipCacheInvalidator::new(ctx.clone())),
    ))
}

fn build_plan_envelope(
    repo: &SipRepository,
    user_id: u64,
    record: SipPlanRecordView,
    today: NaiveDate,
) -> Result<SipPlanEnvelope, SipApiError> {
    let holding = repo
        .holding_snapshot(user_id, &record.snapshot.fund_code)
        .map_err(map_repo_error)?;
    let next_execution = next_execution_for(repo, &record.snapshot, today);
    Ok(SipPlanEnvelope {
        as_of_date: today.to_string(),
        plan: plan_view(&record),
        next_execution,
        holding: holding_view(&holding),
    })
}

fn next_execution_for(
    repo: &SipRepository,
    snapshot: &crate::sip_repo::SipPlanSnapshot,
    today: NaiveDate,
) -> Option<SipNextExecutionView> {
    let floor = execution_floor(snapshot);
    next_execution_for_plan(repo, &snapshot.fund_code, &snapshot.plan, floor, today)
}

fn next_execution_for_cached(
    repo: &SipRepository,
    snapshot: &crate::sip_repo::SipPlanSnapshot,
    today: NaiveDate,
    calendar_previews: &mut HashMap<String, Option<SipCalendarPreviewRecord>>,
) -> Option<SipNextExecutionView> {
    let preview = calendar_previews
        .entry(snapshot.fund_code.clone())
        .or_insert_with(|| {
            repo.load_calendar_preview(&snapshot.fund_code, today)
                .ok()
                .flatten()
                .or_else(|| fallback_calendar_preview(&snapshot.fund_code, today))
        })
        .clone()?;
    next_execution_from_preview(&snapshot.plan, preview, execution_floor(snapshot), today)
}

fn execution_floor(snapshot: &crate::sip_repo::SipPlanSnapshot) -> Option<NaiveDate> {
    match (
        snapshot.schedule_scanned_through,
        snapshot.confirmed_through,
    ) {
        (Some(scanned), Some(confirmed)) => Some(scanned.max(confirmed)),
        (Some(scanned), None) => Some(scanned),
        (None, Some(confirmed)) => Some(confirmed),
        (None, None) => None,
    }
}

fn next_execution_for_plan(
    repo: &SipRepository,
    fund_code: &str,
    plan: &SipPlan,
    floor: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<SipNextExecutionView> {
    let preview = match repo.load_calendar_preview(fund_code, today) {
        Ok(Some(record)) => record,
        _ => fallback_calendar_preview(fund_code, today)?,
    };
    next_execution_from_preview(plan, preview, floor, today)
}

fn next_execution_from_preview(
    plan: &SipPlan,
    preview: SipCalendarPreviewRecord,
    floor: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<SipNextExecutionView> {
    let valid_from = preview.valid_from;
    let valid_through = preview.valid_through;
    if valid_through.is_some_and(|through| through < today) {
        return None;
    }
    let mut horizon = today.checked_add_signed(ChronoDuration::days(62))?;
    if let Some(through) = valid_through {
        horizon = horizon.min(through);
    }
    if horizon < today {
        return None;
    }
    let occurrences = plan.expand(&preview.calendar, horizon).ok()?;
    occurrences.into_iter().find_map(|occurrence| {
        let dates: Vec<NaiveDate> = occurrence
            .occurrence
            .scheduled_dates
            .iter()
            .copied()
            .filter(|date| floor.is_none_or(|value| *date > value))
            .collect();
        if dates.is_empty() {
            return None;
        }
        if valid_from.is_some_and(|value| dates.iter().any(|date| *date < value)) {
            return None;
        }
        if valid_through.is_some_and(|value| occurrence.occurrence.effective_date > value) {
            return None;
        }
        Some(SipNextExecutionView {
            effective_date: occurrence.occurrence.effective_date.to_string(),
            scheduled_dates: dates.iter().map(|date| date.to_string()).collect(),
            plan_version: occurrence.plan_version,
            amount: fmt_decimal(&occurrence.amount),
            fee_rate: fmt_decimal(&occurrence.fee_rate),
        })
    })
}

fn fallback_calendar_preview(
    fund_code: &str,
    today: NaiveDate,
) -> Option<SipCalendarPreviewRecord> {
    let series = ChinaExchangeCalendarSource::default()
        .calendar_for(SipCalendarSourceRequest {
            fund_code: fund_code.to_string(),
            date: today,
            cross_border: false,
        })
        .ok()??;
    Some(SipCalendarPreviewRecord {
        calendar: series.calendar,
        valid_from: Some(series.valid_from),
        valid_through: Some(series.valid_through),
    })
}

fn plan_view(record: &SipPlanRecordView) -> SipPlanView {
    let snapshot = &record.snapshot;
    let latest = snapshot
        .plan
        .versions
        .last()
        .expect("validated plan has a version");
    SipPlanView {
        plan_id: snapshot.plan_id.clone(),
        fund_code: snapshot.fund_code.clone(),
        revision: snapshot.revision,
        status: plan_status_str(
            snapshot
                .plan
                .status_changes
                .last()
                .map_or(SipPlanStatus::Active, |change| change.status),
        ),
        confirmed_through: snapshot.confirmed_through.map(|date| date.to_string()),
        version: latest.version,
        effective_from: latest.effective_from.to_string(),
        amount: fmt_decimal(&latest.amount),
        fee_rate: fmt_decimal(&latest.fee_rate),
        schedule: schedule_view(&latest.schedule),
        versions: snapshot
            .plan
            .versions
            .iter()
            .map(|version| SipPlanVersionView {
                version: version.version,
                effective_from: version.effective_from.to_string(),
                amount: fmt_decimal(&version.amount),
                fee_rate: fmt_decimal(&version.fee_rate),
                schedule: schedule_view(&version.schedule),
            })
            .collect(),
        status_changes: snapshot
            .plan
            .status_changes
            .iter()
            .map(|change| SipStatusChangeView {
                effective_from: change.effective_from.to_string(),
                status: plan_status_str(change.status),
            })
            .collect(),
        created_at: record.created_at.clone(),
        updated_at: record.updated_at.clone(),
    }
}

fn schedule_view(schedule: &SipSchedule) -> SipScheduleView {
    let (frequency, weekday, day) = match &schedule.frequency {
        SipFrequency::Daily => ("daily", None, None),
        SipFrequency::Weekly { weekday } => {
            ("weekly", Some(weekday.number_from_monday() as u8), None)
        }
        SipFrequency::Biweekly { weekday } => {
            ("biweekly", Some(weekday.number_from_monday() as u8), None)
        }
        SipFrequency::Monthly { day } => ("monthly", None, Some(*day)),
    };
    SipScheduleView {
        frequency,
        weekday,
        day,
        start_date: schedule.start_date.to_string(),
        end_date: schedule.end_date.map(|date| date.to_string()),
    }
}

fn holding_view(snapshot: &SipHoldingSnapshot) -> SipHoldingView {
    let projection = &snapshot.projection;
    SipHoldingView {
        fund_code: snapshot.fund_code.clone(),
        shares: fmt_decimal(&projection.shares),
        cost_basis: projection.cost_basis.map(|value| fmt_decimal(&value)),
        cost_per_share: projection.cost_per_share.map(|value| fmt_decimal(&value)),
        cost_incomplete: projection.cost_incomplete(),
        account_watermark: snapshot.account_watermark,
        manual: SipManualView {
            shares: fmt_decimal(&snapshot.manual.shares),
            cost_basis: snapshot.manual.cost_basis.map(|value| fmt_decimal(&value)),
            watermark: snapshot.manual.watermark,
        },
    }
}

fn projection_view(projection: &SipHoldingProjection) -> SipHoldingProjectionView {
    SipHoldingProjectionView {
        shares: fmt_decimal(&projection.shares),
        cost_basis: projection.cost_basis.map(|value| fmt_decimal(&value)),
        cost_per_share: projection.cost_per_share.map(|value| fmt_decimal(&value)),
    }
}

fn batch_view(record: &SipBatchExplanationRecord) -> SipBatchView {
    let batch = &record.batch;
    let occurrence = &batch.plan_occurrence.occurrence;
    SipBatchView {
        effective_date: occurrence.effective_date.to_string(),
        scheduled_dates: occurrence
            .scheduled_dates
            .iter()
            .map(|date| date.to_string())
            .collect(),
        status: batch_status_str(batch.status),
        sequence: batch.sequence,
        absorbed: record.absorbed,
        plan_version: batch.plan_occurrence.plan_version,
        calendar_version: occurrence.calendar_version,
        planned_amount: fmt_decimal(&batch.plan_occurrence.amount),
        planned_fee_rate: fmt_decimal(&batch.plan_occurrence.fee_rate),
        posting: batch.posting.as_ref().map(|posting| SipPostingView {
            nav_date: posting.nav_date.to_string(),
            nav: fmt_decimal(&posting.nav),
            nav_source: record.nav_source.clone(),
            amount: fmt_decimal(&posting.amount),
            fee_rate: fmt_decimal(&posting.fee_rate),
            shares: fmt_decimal(&posting.shares),
            cost_basis_delta: fmt_decimal(&posting.cost_basis_delta),
        }),
        holding_before: record.holding_before.as_ref().map(projection_view),
        holding_after: record.holding_after.as_ref().map(projection_view),
        applied_at: batch.applied_at.clone(),
        created_at: batch.created_at.clone(),
        updated_at: batch.updated_at.clone(),
    }
}

fn plan_status_str(status: SipPlanStatus) -> &'static str {
    match status {
        SipPlanStatus::Active => "active",
        SipPlanStatus::Paused => "paused",
        SipPlanStatus::Stopped => "stopped",
    }
}

fn batch_status_str(status: funddesk_core::sip::SipBatchStatus) -> &'static str {
    match status {
        funddesk_core::sip::SipBatchStatus::Pending => "pending",
        funddesk_core::sip::SipBatchStatus::Applied => "applied",
        funddesk_core::sip::SipBatchStatus::Skipped => "skipped",
        funddesk_core::sip::SipBatchStatus::Reversed => "reversed",
    }
}

fn fmt_decimal(value: &Decimal) -> String {
    value.normalize().to_string()
}

fn version_terms_match(
    version: &SipPlanVersion,
    effective_from: NaiveDate,
    schedule: &SipSchedule,
    amount: Decimal,
    fee_rate: Decimal,
) -> bool {
    version.effective_from == effective_from
        && version.schedule == *schedule
        && version.amount == amount
        && version.fee_rate == fee_rate
}

fn parse_schedule_request(
    request: &SipScheduleRequest,
    inherited_start: Option<NaiveDate>,
) -> Result<SipSchedule, SipApiError> {
    let start_date = match request.start_date.as_deref() {
        Some(raw) => parse_date_field(raw, "sip_invalid_schedule", "开始日期格式无效。")?,
        None => inherited_start.ok_or_else(|| {
            SipApiError::bad_request("sip_invalid_schedule", "必须提供开始日期。")
        })?,
    };
    let end_date = request
        .end_date
        .as_deref()
        .map(|raw| parse_date_field(raw, "sip_invalid_schedule", "结束日期格式无效。"))
        .transpose()?;
    if end_date.is_some_and(|end| end < start_date) {
        return Err(SipApiError::bad_request(
            "sip_invalid_schedule",
            "结束日期不能早于开始日期。",
        ));
    }
    let frequency = match request.frequency.as_str() {
        "daily" => {
            if request.weekday.is_some() || request.day.is_some() {
                return Err(SipApiError::bad_request(
                    "sip_invalid_schedule",
                    "每日计划不能包含 weekday 或 day。",
                ));
            }
            SipFrequency::Daily
        }
        "weekly" => SipFrequency::Weekly {
            weekday: parse_weekday(request.weekday, request.day)?,
        },
        "biweekly" => SipFrequency::Biweekly {
            weekday: parse_weekday(request.weekday, request.day)?,
        },
        "monthly" => {
            if request.weekday.is_some() {
                return Err(SipApiError::bad_request(
                    "sip_invalid_schedule",
                    "每月计划不能包含 weekday。",
                ));
            }
            let day = request.day.ok_or_else(|| {
                SipApiError::bad_request("sip_invalid_schedule", "每月计划必须提供 1–28 的 day。")
            })?;
            if !(1..=28).contains(&day) {
                return Err(SipApiError::bad_request(
                    "sip_invalid_schedule",
                    "每月计划的 day 必须在 1–28 之间。",
                ));
            }
            SipFrequency::Monthly { day }
        }
        _ => {
            return Err(SipApiError::bad_request(
                "sip_invalid_schedule",
                "周期仅支持 daily、weekly、biweekly、monthly。",
            ))
        }
    };
    Ok(SipSchedule {
        frequency,
        start_date,
        end_date,
    })
}

fn parse_weekday(weekday: Option<u8>, day: Option<u8>) -> Result<Weekday, SipApiError> {
    if day.is_some() {
        return Err(SipApiError::bad_request(
            "sip_invalid_schedule",
            "每周/每两周计划不能包含 day。",
        ));
    }
    let weekday = weekday.ok_or_else(|| {
        SipApiError::bad_request(
            "sip_invalid_schedule",
            "每周/每两周计划必须提供 1–5 的 weekday。",
        )
    })?;
    match weekday {
        1 => Ok(Weekday::Mon),
        2 => Ok(Weekday::Tue),
        3 => Ok(Weekday::Wed),
        4 => Ok(Weekday::Thu),
        5 => Ok(Weekday::Fri),
        _ => Err(SipApiError::bad_request(
            "sip_invalid_schedule",
            "weekday 必须在 1–5 之间（周一至周五）。",
        )),
    }
}

fn parse_date_field(
    raw: &str,
    code: &'static str,
    message: &'static str,
) -> Result<NaiveDate, SipApiError> {
    let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map_err(|_| SipApiError::bad_request(code, message))?;
    if date.format("%Y-%m-%d").to_string() != raw
        || date < min_plan_date()
        || date > max_plan_date()
    {
        return Err(SipApiError::bad_request(code, message));
    }
    Ok(date)
}

fn parse_amount(raw: &str) -> Result<Decimal, SipApiError> {
    let value = parse_decimal_literal(raw).ok_or_else(|| {
        SipApiError::bad_request(
            "sip_invalid_amount",
            "金额必须为数字字符串，且大于 0、不超过 2 位小数、不超过 99999999.99。",
        )
    })?;
    let max = Decimal::from_str(MAX_AMOUNT).expect("valid max amount");
    if value <= Decimal::ZERO || value.scale() > 2 || value > max {
        return Err(SipApiError::bad_request(
            "sip_invalid_amount",
            "金额必须大于 0、不超过 2 位小数且不超过 99999999.99。",
        ));
    }
    Ok(value)
}

fn parse_holding_decimal(
    raw: &str,
    code: &'static str,
    message: &'static str,
) -> Result<Decimal, SipApiError> {
    let value =
        parse_decimal_literal(raw).ok_or_else(|| SipApiError::bad_request(code, message))?;
    let fraction_digits = raw
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    if raw.starts_with('-')
        || value < Decimal::ZERO
        || fraction_digits > 28
        || normalize_decimal_literal(raw) != normalize_decimal_literal(&value.to_string())
    {
        return Err(SipApiError::bad_request(code, message));
    }
    Ok(value)
}

fn normalize_decimal_literal(raw: &str) -> String {
    let (integer, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    let integer = integer.trim_start_matches('0');
    let integer = if integer.is_empty() { "0" } else { integer };
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        integer.to_string()
    } else {
        format!("{integer}.{fraction}")
    }
}

fn parse_fee_rate(raw: Option<&str>) -> Result<Decimal, SipApiError> {
    let Some(raw) = raw else {
        return Ok(Decimal::ZERO);
    };
    let value = parse_decimal_literal(raw).ok_or_else(|| {
        SipApiError::bad_request(
            "sip_invalid_fee_rate",
            "费率必须为 0 到 1 之间、最多 6 位小数的数字字符串。",
        )
    })?;
    if value < Decimal::ZERO || value >= Decimal::ONE || value.scale() > 6 {
        return Err(SipApiError::bad_request(
            "sip_invalid_fee_rate",
            "费率必须为 0 到 1 之间、最多 6 位小数的数字字符串。",
        ));
    }
    Ok(value)
}

fn parse_decimal_literal(raw: &str) -> Option<Decimal> {
    if raw.is_empty() || raw.len() > 80 {
        return None;
    }
    let bytes = raw.as_bytes();
    let mut index = 0;
    if bytes.first() == Some(&b'-') {
        index += 1;
    }
    let integer_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    if index == integer_start {
        return None;
    }
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let fraction_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == fraction_start {
            return None;
        }
    }
    if index != bytes.len() {
        return None;
    }
    Decimal::from_str(raw).ok()
}

fn validate_fund_code(raw: &str) -> Result<String, SipApiError> {
    if raw.is_empty() || raw.len() > 16 || !raw.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err(SipApiError::bad_request(
            "sip_invalid_fund_code",
            "基金代码必须为 1–16 位字母或数字。",
        ));
    }
    Ok(raw.to_string())
}

fn validate_plan_id(raw: &str) -> Result<(), SipApiError> {
    if raw.is_empty() || raw.len() > 64 || !raw.is_ascii() {
        return Err(SipApiError::bad_request(
            "sip_invalid_plan_id",
            "计划 ID 格式无效。",
        ));
    }
    Ok(())
}

fn require_idempotency_key(headers: &HeaderMap) -> Result<String, SipApiError> {
    let raw = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| {
            SipApiError::bad_request(
                "sip_invalid_idempotency_key",
                "创建计划必须提供 8–128 位 Idempotency-Key 请求头。",
            )
        })?;
    if !(8..=128).contains(&raw.len())
        || !raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
    {
        return Err(SipApiError::bad_request(
            "sip_invalid_idempotency_key",
            "Idempotency-Key 必须为 8–128 位字母、数字或 . _ : -。",
        ));
    }
    Ok(raw.to_string())
}

fn idempotent_plan_id(user_id: u64, key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"funddesk-sip-plan-v1\0");
    hasher.update(user_id.to_string().as_bytes());
    hasher.update(b"\0");
    hasher.update(key.as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("sp_{}", &digest[..24])
}

fn parse_limit(raw: Option<&String>) -> Result<u32, SipApiError> {
    let Some(raw) = raw else {
        return Ok(DEFAULT_BATCH_LIMIT);
    };
    let value: u32 = raw.parse().map_err(|_| {
        SipApiError::bad_request("sip_invalid_request", "limit 必须为 1–100 的整数。")
    })?;
    if !(1..=MAX_BATCH_LIMIT).contains(&value) {
        return Err(SipApiError::bad_request(
            "sip_invalid_request",
            "limit 必须为 1–100 的整数。",
        ));
    }
    Ok(value)
}

fn default_status_effective_date(
    today: NaiveDate,
    confirmed_through: Option<NaiveDate>,
    last_change: Option<NaiveDate>,
) -> Result<NaiveDate, SipApiError> {
    let mut date = today;
    if let Some(confirmed) = confirmed_through {
        date = date.max(
            confirmed
                .succ_opt()
                .ok_or_else(SipApiError::service_unavailable)?,
        );
    }
    if let Some(last) = last_change {
        date = date.max(
            last.succ_opt()
                .ok_or_else(SipApiError::service_unavailable)?,
        );
    }
    Ok(date)
}

fn min_plan_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(MIN_PLAN_DATE.0, MIN_PLAN_DATE.1, MIN_PLAN_DATE.2)
        .expect("valid min plan date")
}

fn max_plan_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(MAX_PLAN_DATE.0, MAX_PLAN_DATE.1, MAX_PLAN_DATE.2)
        .expect("valid max plan date")
}

fn map_json_rejection(rejection: JsonRejection) -> SipApiError {
    let status = rejection.into_response().status();
    if status == StatusCode::PAYLOAD_TOO_LARGE {
        SipApiError::api(
            StatusCode::PAYLOAD_TOO_LARGE,
            "sip_payload_too_large",
            "请求内容过大。",
            None,
        )
    } else {
        SipApiError::bad_request("sip_invalid_json", "请求 JSON 格式无效。")
    }
}

fn map_sip_error(error: SipError) -> SipApiError {
    match error {
        SipError::Schedule(_) => SipApiError::bad_request("sip_invalid_schedule", "周期设置无效。"),
        SipError::InvalidAmount => {
            SipApiError::bad_request("sip_invalid_amount", "金额必须大于 0。")
        }
        SipError::InvalidFeeRate => {
            SipApiError::bad_request("sip_invalid_fee_rate", "费率必须在 0 到 1 之间。")
        }
        SipError::InvalidManualShares => {
            SipApiError::bad_request("sip_invalid_holding_shares", "总份额必须为非负数。")
        }
        SipError::InvalidCostBasis => SipApiError::bad_request(
            "sip_invalid_holding_cost_basis",
            "总成本必须与份额匹配，且不能为负。",
        ),
        SipError::RetroactiveVersion {
            confirmed_through, ..
        }
        | SipError::RetroactiveStatus {
            confirmed_through, ..
        } => SipApiError::conflict_with(
            "sip_retroactive_conflict",
            "生效日期必须晚于已确认日期。",
            json!({ "confirmedThrough": confirmed_through.to_string() }),
        ),
        SipError::InvalidStatusTransition { .. } | SipError::InvalidStatusOrder => {
            SipApiError::conflict("sip_status_conflict", "当前状态不允许该操作。")
        }
        SipError::BatchAlreadyAbsorbed {
            sequence,
            watermark,
            ..
        } => SipApiError::conflict_with(
            "sip_batch_absorbed",
            "该期已计入当前持仓，不能撤回。",
            json!({ "sequence": sequence, "watermark": watermark }),
        ),
        SipError::BatchNotFound { .. } => {
            SipApiError::not_found("sip_batch_not_found", "该期批次不存在。")
        }
        SipError::InvalidBatchTransition { .. } | SipError::BatchConflict { .. } => {
            SipApiError::conflict("sip_batch_conflict", "该期批次状态不允许此操作。")
        }
        other => {
            eprintln!(
                "FundDesk SIP API 领域错误：{}",
                sanitize_log_text(&other.to_string())
            );
            SipApiError::service_unavailable()
        }
    }
}

fn map_repo_error(error: SipRepoError) -> SipApiError {
    match error {
        SipRepoError::Domain(inner) => map_sip_error(inner),
        SipRepoError::NotFound => SipApiError::not_found("sip_plan_not_found", "计划不存在。"),
        SipRepoError::AlreadyExists => SipApiError::conflict(
            "sip_idempotency_conflict",
            "该幂等键已用于内容不同的创建请求。",
        ),
        SipRepoError::RevisionConflict { current_revision } => {
            SipApiError::revision_conflict(current_revision)
        }
        SipRepoError::InvalidInput(message) => {
            eprintln!("FundDesk SIP API 输入错误：{}", sanitize_log_text(&message));
            SipApiError::bad_request("sip_invalid_request", "请求参数无效。")
        }
        other => {
            eprintln!(
                "FundDesk SIP API 内部错误：{}",
                sanitize_log_text(&other.to_string())
            );
            SipApiError::service_unavailable()
        }
    }
}

fn join_error_to_api(error: tokio::task::JoinError) -> SipApiError {
    eprintln!(
        "FundDesk SIP API 任务异常：{}",
        sanitize_log_text(&error.to_string())
    );
    SipApiError::service_unavailable()
}

fn log_cache_warning(warning: &Option<String>) {
    if let Some(warning) = warning {
        eprintln!("FundDesk SIP API 缓存告警：{}", sanitize_log_text(warning));
    }
}

#[cfg(test)]
#[path = "sip_api_tests.rs"]
mod tests;
