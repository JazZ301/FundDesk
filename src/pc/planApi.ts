import {
  cloudApi,
  isNative,
  sipApi,
  type SipBatchActionResponse,
  type SipBatchDetailResponse,
  type SipCreatePlanRequest,
  type SipPlanDetailResponse,
  type SipPlanListResponse,
  type SipPlanPreviewResponse,
  type SipRevisePlanRequest,
  type SipStatusChangeRequest
} from "../api";

export const pcPlanApi = {
  plans(): Promise<SipPlanListResponse> {
    return isNative ? cloudApi.sipPlans() : sipApi.plans();
  },

  plan(planId: string): Promise<SipPlanDetailResponse> {
    return isNative ? cloudApi.sipPlan(planId) : sipApi.plan(planId);
  },

  batch(planId: string, effectiveDate: string): Promise<SipBatchDetailResponse> {
    return isNative
      ? cloudApi.sipBatch(planId, effectiveDate)
      : sipApi.batch(planId, effectiveDate);
  },

  preview(payload: SipCreatePlanRequest): Promise<SipPlanPreviewResponse> {
    return isNative ? cloudApi.sipPreview(payload) : sipApi.preview(payload);
  },

  createPlan(
    payload: SipCreatePlanRequest,
    idempotencyKey: string
  ): Promise<SipPlanDetailResponse> {
    return isNative
      ? cloudApi.sipCreatePlan(payload, idempotencyKey)
      : sipApi.createPlan(payload, idempotencyKey);
  },

  revisePlan(planId: string, payload: SipRevisePlanRequest): Promise<SipPlanDetailResponse> {
    return isNative
      ? cloudApi.sipRevisePlan(planId, payload)
      : sipApi.revisePlan(planId, payload);
  },

  pausePlan(planId: string, payload: SipStatusChangeRequest): Promise<SipPlanDetailResponse> {
    return isNative
      ? cloudApi.sipPausePlan(planId, payload)
      : sipApi.pausePlan(planId, payload);
  },

  resumePlan(planId: string, payload: SipStatusChangeRequest): Promise<SipPlanDetailResponse> {
    return isNative
      ? cloudApi.sipResumePlan(planId, payload)
      : sipApi.resumePlan(planId, payload);
  },

  stopPlan(planId: string, payload: SipStatusChangeRequest): Promise<SipPlanDetailResponse> {
    return isNative
      ? cloudApi.sipStopPlan(planId, payload)
      : sipApi.stopPlan(planId, payload);
  },

  notDebited(planId: string, effectiveDate: string): Promise<SipBatchActionResponse> {
    return isNative
      ? cloudApi.sipNotDebited(planId, effectiveDate)
      : sipApi.notDebited(planId, effectiveDate);
  }
};
