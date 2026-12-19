import type {
  BoardView,
  SipBatchDetailResponse,
  SipBatchView,
  SipCapability,
  SipHoldingView,
  SipPlanDetailResponse,
  SipPlanListItem,
  SipPlanView
} from "../api";
import { MOBILE_STORED_SESSION_KEY } from "../shared/storageKeys";
import type { PcAccount, PcCloudWorkspace, PcSyncStatus } from "./account";

const CLOUD_PREFIX = "funddesk.pc.cloud.v1:";
const PLAN_PREFIX = "funddesk.pc.plan.v1:";
const LAST_ACCOUNT_KEY = "{{SECRET_6n0g3mof}}";
const LOGOUT_PENDING_KEY = "{{SECRET_g3h2m1d8}}";

export type PcCloudCache = {
  account: PcAccount;
  workspace: PcCloudWorkspace;
  capability: SipCapability;
  fetchedAt: number;
};

export type PcPlanOverviewCache = {
  asOfDate: string;
  plans: SipPlanListItem[];
  savedAt: number;
};

export type PcPlanDetailCache = {
  asOfDate: string;
  plan: SipPlanDetailResponse;
  savedAt: number;
};

export type PcPlanBatchCache = {
  asOfDate: string;
  batch: SipBatchDetailResponse;
  savedAt: number;
};

function cloudKey(userId: number): string {
  return `${CLOUD_PREFIX}${userId}`;
}

function planKey(userId: number, suffix: string): string {
  return `${PLAN_PREFIX}${userId}:${suffix}`;
}

function planOverviewKey(userId: number): string {
  return planKey(userId, "overview");
}

function planDetailKey(userId: number, planId: string): string {
  return planKey(userId, `plan:${encodeURIComponent(planId)}`);
}

function planBatchKey(userId: number, planId: string, effectiveDate: string): string {
  return planKey(
    userId,
    `batch:${encodeURIComponent(planId)}:${encodeURIComponent(effectiveDate)}`
  );
}

function planSelectedKey(userId: number): string {
  return planKey(userId, "selected");
}

function validSync(value: unknown): value is PcSyncStatus {
  if (!value || typeof value !== "object") return false;
  const sync = value as Partial<PcSyncStatus>;
  return typeof sync.version === "number"
    && Number.isFinite(sync.version)
    && typeof sync.dirty === "boolean"
    && typeof sync.funds === "number"
    && typeof sync.bytes === "number"
    && typeof sync.snapshotCount === "number";
}

function validAccount(value: unknown): value is PcAccount {
  if (!value || typeof value !== "object") return false;
  const account = value as Partial<PcAccount>;
  return typeof account.userId === "number"
    && Number.isFinite(account.userId)
    && typeof account.phoneMasked === "string"
    && typeof account.status === "number"
    && typeof account.mustChangePassword === "boolean"
    && validSync(account.sync);
}

function validCapability(value: unknown): value is SipCapability {
  if (!value || typeof value !== "object") return false;
  const capability = value as Partial<SipCapability>;
  return typeof capability.buildEnabled === "boolean"
    && typeof capability.entryEnabled === "boolean"
    && typeof capability.existingAccess === "boolean";
}

function validBoard(value: unknown): value is BoardView {
  if (value === null) return true;
  if (!value || typeof value !== "object") return false;
  const board = value as Partial<BoardView>;
  return Array.isArray(board.rows)
    && Boolean(board.summary)
    && Boolean(board.counts)
    && typeof board.updatedAt === "string";
}

function validWorkspace(value: unknown): value is PcCloudWorkspace {
  if (!value || typeof value !== "object") return false;
  const workspace = value as Partial<PcCloudWorkspace>;
  return validBoard(workspace.board) && validSync(workspace.sync);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object";
}

function isNullableString(value: unknown): value is string | null {
  return value === null || typeof value === "string";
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

function isNextExecution(value: unknown): boolean {
  if (value === null) return true;
  if (!isRecord(value)) return false;
  return typeof value.effectiveDate === "string"
    && Array.isArray(value.scheduledDates)
    && value.scheduledDates.every((date) => typeof date === "string")
    && typeof value.planVersion === "number"
    && typeof value.amount === "string"
    && typeof value.feeRate === "string";
}

function isPlan(value: unknown): value is SipPlanView {
  if (!isRecord(value)) return false;
  return typeof value.planId === "string"
    && typeof value.fundCode === "string"
    && typeof value.revision === "number"
    && isPlanStatus(value.status)
    && isNullableString(value.confirmedThrough)
    && typeof value.version === "number"
    && typeof value.effectiveFrom === "string"
    && typeof value.amount === "string"
    && typeof value.feeRate === "string"
    && isRecord(value.schedule)
    && typeof value.schedule.frequency === "string"
    && (value.schedule.weekday === null || typeof value.schedule.weekday === "number")
    && (value.schedule.day === null || typeof value.schedule.day === "number")
    && typeof value.schedule.startDate === "string"
    && isNullableString(value.schedule.endDate)
    && Array.isArray(value.versions)
    && Array.isArray(value.statusChanges)
    && typeof value.createdAt === "string"
    && typeof value.updatedAt === "string";
}

function isPlanListItem(value: unknown): boolean {
  if (!isPlan(value)) return false;
  const item = value as unknown as Record<string, unknown>;
  if (!isNextExecution(item.nextExecution)) return false;
  if (item.latestBatch === null) return true;
  if (!isRecord(item.latestBatch)) return false;
  return typeof item.latestBatch.effectiveDate === "string"
    && isBatchStatus(item.latestBatch.status)
    && isNullableString(item.latestBatch.appliedAt);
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
  return typeof value.effectiveDate === "string"
    && Array.isArray(value.scheduledDates)
    && value.scheduledDates.every((date) => typeof date === "string")
    && isBatchStatus(value.status)
    && (value.sequence === null || typeof value.sequence === "number")
    && typeof value.absorbed === "boolean"
    && typeof value.planVersion === "number"
    && typeof value.calendarVersion === "number"
    && typeof value.plannedAmount === "string"
    && typeof value.plannedFeeRate === "string"
    && isPosting(value.posting)
    && isProjection(value.holdingBefore)
    && isProjection(value.holdingAfter)
    && isNullableString(value.appliedAt)
    && typeof value.createdAt === "string"
    && typeof value.updatedAt === "string";
}

export function readPcCloudCache(userId: number): PcCloudCache | null {
  try {
    const raw = localStorage.getItem(cloudKey(userId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<PcCloudCache>;
    if (
      !parsed
      || !validAccount(parsed.account)
      || parsed.account.userId !== userId
      || !validWorkspace(parsed.workspace)
      || !validCapability(parsed.capability)
      || typeof parsed.fetchedAt !== "number"
      || !Number.isFinite(parsed.fetchedAt)
    ) {
      return null;
    }
    return parsed as PcCloudCache;
  } catch {
    return null;
  }
}

export function writePcCloudCache(
  account: PcAccount,
  workspace: PcCloudWorkspace,
  capability: SipCapability,
  fetchedAt = Date.now()
) {
  try {
    const board = workspace.board
      ? { ...workspace.board, dataDir: "" }
      : null;
    const cache: PcCloudCache = {
      account,
      workspace: { board, sync: workspace.sync },
      capability,
      fetchedAt
    };
    localStorage.setItem(cloudKey(account.userId), JSON.stringify(cache));
  } catch {
    // 缓存只用于只读回退；写入失败不影响在线结果。
  }
}

export function readLastPcAccount(): PcAccount | null {
  try {
    const raw = localStorage.getItem(LAST_ACCOUNT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    return validAccount(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

export function writeLastPcAccount(account: PcAccount) {
  try {
    localStorage.setItem(LAST_ACCOUNT_KEY, JSON.stringify(account));
  } catch {
    // ignore
  }
}

export function clearLastPcAccount() {
  try {
    localStorage.removeItem(LAST_ACCOUNT_KEY);
  } catch {
    // ignore
  }
}

export function clearPcPlanCaches(userId: number) {
  try {
    const prefix = `${PLAN_PREFIX}${userId}`;
    for (let index = localStorage.length - 1; index >= 0; index -= 1) {
      const key = localStorage.key(index);
      if (key === prefix || key?.startsWith(`${prefix}:`)) {
        localStorage.removeItem(key);
      }
    }
  } catch {
    // ignore
  }
}

export function clearPcSelectedPlan(userId: number) {
  try {
    localStorage.removeItem(planSelectedKey(userId));
  } catch {
    // ignore
  }
}

export function readPcSelectedPlanId(userId: number): string | null {
  try {
    const raw = localStorage.getItem(planSelectedKey(userId));
    if (!raw || raw.length > 64) return null;
    return /^[A-Za-z0-9_-]+$/.test(raw) ? raw : null;
  } catch {
    return null;
  }
}

export function writePcSelectedPlanId(userId: number, planId: string | null) {
  try {
    if (planId) localStorage.setItem(planSelectedKey(userId), planId);
    else localStorage.removeItem(planSelectedKey(userId));
  } catch {
    // ignore
  }
}

export function readPcPlanOverviewCache(userId: number): PcPlanOverviewCache | null {
  try {
    const raw = localStorage.getItem(planOverviewKey(userId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    if (
      !isRecord(parsed)
      || typeof parsed.asOfDate !== "string"
      || typeof parsed.savedAt !== "number"
      || !Number.isFinite(parsed.savedAt)
      || !Array.isArray(parsed.plans)
      || !parsed.plans.every(isPlanListItem)
    ) {
      return null;
    }
    return {
      asOfDate: parsed.asOfDate,
      plans: parsed.plans as SipPlanListItem[],
      savedAt: parsed.savedAt
    };
  } catch {
    return null;
  }
}

export function writePcPlanOverviewCache(
  userId: number,
  data: { asOfDate: string; plans: SipPlanListItem[] },
  savedAt = Date.now()
) {
  try {
    const cache: PcPlanOverviewCache = {
      asOfDate: data.asOfDate,
      plans: data.plans,
      savedAt
    };
    localStorage.setItem(planOverviewKey(userId), JSON.stringify(cache));
  } catch {
    // 缓存仅用于离线只读回退；写入失败不影响在线结果。
  }
}

export function readPcPlanDetailCache(
  userId: number,
  planId: string
): PcPlanDetailCache | null {
  try {
    const raw = localStorage.getItem(planDetailKey(userId, planId));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    if (
      !isRecord(parsed)
      || typeof parsed.asOfDate !== "string"
      || typeof parsed.savedAt !== "number"
      || !Number.isFinite(parsed.savedAt)
      || !isRecord(parsed.plan)
      || !isPlan(parsed.plan.plan)
      || parsed.plan.plan.planId !== planId
      || !isNextExecution(parsed.plan.nextExecution)
      || !isHolding(parsed.plan.holding)
    ) {
      return null;
    }
    return {
      asOfDate: parsed.asOfDate,
      plan: parsed.plan as unknown as SipPlanDetailResponse,
      savedAt: parsed.savedAt
    };
  } catch {
    return null;
  }
}

export function writePcPlanDetailCache(
  userId: number,
  data: { asOfDate: string; plan: SipPlanDetailResponse },
  savedAt = Date.now()
) {
  try {
    const cache: PcPlanDetailCache = {
      asOfDate: data.asOfDate,
      plan: data.plan,
      savedAt
    };
    localStorage.setItem(
      planDetailKey(userId, data.plan.plan.planId),
      JSON.stringify(cache)
    );
  } catch {
    // ignore
  }
}

export function readPcPlanBatchCache(
  userId: number,
  planId: string,
  effectiveDate: string
): PcPlanBatchCache | null {
  try {
    const raw = localStorage.getItem(planBatchKey(userId, planId, effectiveDate));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    if (
      !isRecord(parsed)
      || typeof parsed.asOfDate !== "string"
      || typeof parsed.savedAt !== "number"
      || !Number.isFinite(parsed.savedAt)
      || !isRecord(parsed.batch)
      || parsed.batch.planId !== planId
      || !isBatchView(parsed.batch.batch)
      || parsed.batch.batch.effectiveDate !== effectiveDate
      || !isHolding(parsed.batch.holding)
    ) {
      return null;
    }
    return {
      asOfDate: parsed.asOfDate,
      batch: parsed.batch as unknown as SipBatchDetailResponse,
      savedAt: parsed.savedAt
    };
  } catch {
    return null;
  }
}

export function writePcPlanBatchCache(
  userId: number,
  data: { asOfDate: string; batch: SipBatchDetailResponse },
  savedAt = Date.now()
) {
  try {
    const cache: PcPlanBatchCache = {
      asOfDate: data.asOfDate,
      batch: data.batch,
      savedAt
    };
    localStorage.setItem(
      planBatchKey(userId, data.batch.planId, data.batch.batch.effectiveDate),
      JSON.stringify(cache)
    );
  } catch {
    // ignore
  }
}

export function clearPcAccountCaches(userId: number) {
  try {
    localStorage.removeItem(cloudKey(userId));
    clearPcPlanCaches(userId);
    const sipPrefix = `funddesk.mobile.sip.v1:${userId}`;
    for (let index = localStorage.length - 1; index >= 0; index -= 1) {
      const key = localStorage.key(index);
      if (!key) continue;
      if (
        key === sipPrefix
        || key.startsWith(`${sipPrefix}:`)
        || key === `funddesk.mobile.cache.v2:u:${userId}`
        || key === `funddesk.mobile.draft.v1:${userId}`
      ) {
        localStorage.removeItem(key);
      }
    }
    const storedMobileSession = localStorage.getItem(MOBILE_STORED_SESSION_KEY);
    if (storedMobileSession) {
      try {
        const parsed = JSON.parse(storedMobileSession) as {
          user?: { id?: unknown };
        };
        if (parsed?.user?.id === userId) {
          localStorage.removeItem(MOBILE_STORED_SESSION_KEY);
        }
      } catch {
        localStorage.removeItem(MOBILE_STORED_SESSION_KEY);
      }
    }
    const last = readLastPcAccount();
    if (last?.userId === userId) clearLastPcAccount();
  } catch {
    // ignore
  }
}

export function markPcLogoutPending() {
  try {
    localStorage.setItem(LOGOUT_PENDING_KEY, "1");
  } catch {
    // ignore
  }
}

export function clearPcLogoutPending() {
  try {
    localStorage.removeItem(LOGOUT_PENDING_KEY);
  } catch {
    // ignore
  }
}

export function pcLogoutPending(): boolean {
  try {
    return localStorage.getItem(LOGOUT_PENDING_KEY) === "1";
  } catch {
    return false;
  }
}
