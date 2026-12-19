import type {
  SipBatchView,
  SipCapability,
  SipHoldingView,
  SipPlanDetailResponse,
  SipPlanListItem
} from "../api";

export const SIP_CACHE_PREFIX = "funddesk.mobile.sip.v1:";

export type SipPlanOverview = {
  summary: SipPlanListItem;
  detail: SipPlanDetailResponse;
};

export type SipCacheData = {
  capability: SipCapability;
  asOfDate: string;
  plans: SipPlanOverview[];
};

export type SipCacheSnapshot = SipCacheData & {
  savedAt: number;
};

export type SipBatchesData = {
  planId: string;
  fundCode: string;
  asOfDate: string;
  batches: SipBatchView[];
  hasMore: boolean;
  nextBefore: string | null;
  holding: SipHoldingView;
};

export type SipPlanBatchesCache = SipBatchesData & {
  savedAt: number;
};

export type SipBatchDetailCache = {
  planId: string;
  fundCode: string;
  asOfDate: string;
  batch: SipBatchView;
  holding: SipHoldingView;
  savedAt: number;
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object";
}

function isCapability(value: unknown): value is SipCapability {
  return isRecord(value)
    && typeof value.buildEnabled === "boolean"
    && typeof value.entryEnabled === "boolean"
    && typeof value.existingAccess === "boolean";
}

function isPlanStatus(value: unknown): boolean {
  return value === "active" || value === "paused" || value === "stopped";
}

function isBatchStatus(value: unknown): boolean {
  return value === "pending"
    || value === "applied"
    || value === "skipped"
    || value === "reversed";
}

function isNullableString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
}

function isProjection(value: unknown): boolean {
  if (value === null) return true;
  if (!isRecord(value)) return false;
  return typeof value.shares === "string"
    && isNullableString(value.costBasis)
    && isNullableString(value.costPerShare);
}

function isHolding(value: unknown): value is SipHoldingView {
  if (!isRecord(value)) return false;
  return typeof value.fundCode === "string"
    && typeof value.shares === "string"
    && isNullableString(value.costBasis)
    && isNullableString(value.costPerShare)
    && typeof value.costIncomplete === "boolean"
    && typeof value.accountWatermark === "number"
    && isRecord(value.manual)
    && typeof value.manual.shares === "string"
    && isNullableString(value.manual.costBasis)
    && typeof value.manual.watermark === "number";
}

function isPosting(value: unknown): boolean {
  if (value === null) return true;
  if (!isRecord(value)) return false;
  return typeof value.navDate === "string"
    && typeof value.nav === "string"
    && isNullableString(value.navSource)
    && typeof value.amount === "string"
    && typeof value.feeRate === "string"
    && typeof value.shares === "string"
    && typeof value.costBasisDelta === "string";
}

function isBatchView(value: unknown): value is SipBatchView {
  if (!isRecord(value)) return false;
  if (
    typeof value.effectiveDate !== "string"
    || !Array.isArray(value.scheduledDates)
    || !value.scheduledDates.every((item) => typeof item === "string")
    || !isBatchStatus(value.status)
    || !(value.sequence === null || typeof value.sequence === "number")
    || typeof value.absorbed !== "boolean"
    || typeof value.planVersion !== "number"
    || typeof value.calendarVersion !== "number"
    || typeof value.plannedAmount !== "string"
    || typeof value.plannedFeeRate !== "string"
    || !isPosting(value.posting)
    || !isProjection(value.holdingBefore)
    || !isProjection(value.holdingAfter)
    || !isNullableString(value.appliedAt)
    || typeof value.createdAt !== "string"
    || typeof value.updatedAt !== "string"
  ) {
    return false;
  }
  return true;
}

function isPlanOverview(value: unknown): value is SipPlanOverview {
  if (!isRecord(value) || !isRecord(value.summary) || !isRecord(value.detail)) return false;
  const summary = value.summary;
  const detail = value.detail;
  if (!isRecord(detail.plan) || !isRecord(detail.holding)) return false;
  const plan = detail.plan;
  if (
    typeof summary.planId !== "string"
    || typeof detail.plan.planId !== "string"
    || summary.planId !== detail.plan.planId
    || typeof summary.fundCode !== "string"
    || summary.fundCode !== plan.fundCode
    || typeof summary.amount !== "string"
    || typeof plan.amount !== "string"
    || !isPlanStatus(summary.status)
    || !isPlanStatus(plan.status)
    || !isRecord(summary.schedule)
  ) {
    return false;
  }
  if (typeof summary.schedule.frequency !== "string") return false;
  if (typeof detail.holding.fundCode !== "string" || typeof detail.holding.shares !== "string") {
    return false;
  }
  const latest = summary.latestBatch;
  if (
    latest !== null
    && (
      !isRecord(latest)
      || typeof latest.effectiveDate !== "string"
      || !isBatchStatus(latest.status)
    )
  ) {
    return false;
  }
  const next = detail.nextExecution;
  if (next !== null && (!isRecord(next) || typeof next.effectiveDate !== "string")) {
    return false;
  }
  return true;
}

function cacheKey(userId: number): string {
  return `${SIP_CACHE_PREFIX}${userId}`;
}

function batchesCacheKey(userId: number, planId: string): string {
  return `${cacheKey(userId)}:batches:${encodeURIComponent(planId)}`;
}

function batchDetailCacheKey(
  userId: number,
  planId: string,
  effectiveDate: string
): string {
  return `${cacheKey(userId)}:batch:${encodeURIComponent(planId)}:${encodeURIComponent(effectiveDate)}`;
}

export function readSipCache(userId: number | null | undefined): SipCacheSnapshot | null {
  if (!userId) return null;
  try {
    const raw = localStorage.getItem(cacheKey(userId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    if (
      !isRecord(parsed)
      || typeof parsed.savedAt !== "number"
      || !Number.isFinite(parsed.savedAt)
      || !isCapability(parsed.capability)
      || typeof parsed.asOfDate !== "string"
      || !Array.isArray(parsed.plans)
      || !parsed.plans.every(isPlanOverview)
    ) {
      return null;
    }
    return {
      savedAt: parsed.savedAt,
      capability: parsed.capability,
      asOfDate: parsed.asOfDate,
      plans: parsed.plans
    };
  } catch {
    return null;
  }
}

export function writeSipCache(userId: number | null | undefined, data: SipCacheData) {
  if (!userId) return;
  try {
    const snapshot: SipCacheSnapshot = {
      ...data,
      savedAt: Date.now()
    };
    localStorage.setItem(cacheKey(userId), JSON.stringify(snapshot));
  } catch {
    // 缓存仅是离线只读加速层；写入失败时仍以本次内存中的云端结果为准。
  }
}

export function readSipBatchesCache(
  userId: number | null | undefined,
  planId: string
): SipPlanBatchesCache | null {
  if (!userId || !planId) return null;
  try {
    const raw = localStorage.getItem(batchesCacheKey(userId, planId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    if (
      !isRecord(parsed)
      || typeof parsed.savedAt !== "number"
      || !Number.isFinite(parsed.savedAt)
      || parsed.planId !== planId
      || typeof parsed.fundCode !== "string"
      || typeof parsed.asOfDate !== "string"
      || !Array.isArray(parsed.batches)
      || !parsed.batches.every(isBatchView)
      || typeof parsed.hasMore !== "boolean"
      || !isNullableString(parsed.nextBefore)
      || !isHolding(parsed.holding)
    ) {
      return null;
    }
    return {
      savedAt: parsed.savedAt,
      planId: parsed.planId,
      fundCode: parsed.fundCode,
      asOfDate: parsed.asOfDate,
      batches: parsed.batches,
      hasMore: parsed.hasMore,
      nextBefore: parsed.nextBefore,
      holding: parsed.holding
    };
  } catch {
    return null;
  }
}

export function writeSipBatchesCache(
  userId: number | null | undefined,
  data: SipBatchesData
): SipPlanBatchesCache {
  const snapshot: SipPlanBatchesCache = { ...data, savedAt: Date.now() };
  if (!userId) return snapshot;
  try {
    localStorage.setItem(batchesCacheKey(userId, data.planId), JSON.stringify(snapshot));
  } catch {
    // 缓存只是离线只读副本；写入失败时仍以本次内存中的云端结果为准。
  }
  return snapshot;
}

export function readSipBatchDetailCache(
  userId: number | null | undefined,
  planId: string,
  effectiveDate: string
): SipBatchDetailCache | null {
  if (!userId || !planId || !effectiveDate) return null;
  try {
    const raw = localStorage.getItem(batchDetailCacheKey(userId, planId, effectiveDate));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    if (
      !isRecord(parsed)
      || typeof parsed.savedAt !== "number"
      || !Number.isFinite(parsed.savedAt)
      || parsed.planId !== planId
      || typeof parsed.fundCode !== "string"
      || typeof parsed.asOfDate !== "string"
      || !isBatchView(parsed.batch)
      || parsed.batch.effectiveDate !== effectiveDate
      || !isHolding(parsed.holding)
    ) {
      return null;
    }
    return {
      savedAt: parsed.savedAt,
      planId: parsed.planId,
      fundCode: parsed.fundCode,
      asOfDate: parsed.asOfDate,
      batch: parsed.batch,
      holding: parsed.holding
    };
  } catch {
    return null;
  }
}

export function writeSipBatchDetailCache(
  userId: number | null | undefined,
  data: Omit<SipBatchDetailCache, "savedAt">
): SipBatchDetailCache {
  const snapshot: SipBatchDetailCache = { ...data, savedAt: Date.now() };
  if (!userId) return snapshot;
  try {
    localStorage.setItem(
      batchDetailCacheKey(userId, data.planId, data.batch.effectiveDate),
      JSON.stringify(snapshot)
    );
  } catch {
    // 同上：缓存失败不影响本次已取得的只读结果。
  }
  return snapshot;
}

export function clearSipCache(userId: number | null | undefined) {
  if (!userId) return;
  try {
    const exact = cacheKey(userId);
    const prefix = `${exact}:`;
    for (let index = localStorage.length - 1; index >= 0; index -= 1) {
      const key = localStorage.key(index);
      if (key === exact || key?.startsWith(prefix)) localStorage.removeItem(key);
    }
  } catch {
    // ignore
  }
}

export function clearAllSipCaches() {
  try {
    for (let index = localStorage.length - 1; index >= 0; index -= 1) {
      const key = localStorage.key(index);
      if (key?.startsWith(SIP_CACHE_PREFIX)) localStorage.removeItem(key);
    }
  } catch {
    // ignore
  }
}
