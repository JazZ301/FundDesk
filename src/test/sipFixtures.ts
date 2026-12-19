import type {
  SipBatchDetailResponse,
  SipBatchStatus,
  SipBatchView,
  SipBatchesResponse,
  SipCapability,
  SipHoldingView,
  SipLatestBatchView,
  SipNextExecutionView,
  SipPostingView,
  SipPlanDetailResponse,
  SipPlanListItem,
  SipPlanStatus,
  SipPlanView,
  SipScheduleView
} from "../api";
import type { SipCacheData, SipPlanOverview } from "../mobile/sipCache";

export const DEFAULT_SIP_CAPABILITY: SipCapability = {
  buildEnabled: true,
  entryEnabled: true,
  existingAccess: true
};

export function sipSchedule(
  overrides: Partial<SipScheduleView> = {}
): SipScheduleView {
  return {
    frequency: "monthly",
    weekday: null,
    day: 18,
    startDate: "2026-12-18",
    endDate: null,
    ...overrides
  };
}

export function sipPlanOverview(options: {
  planId?: string;
  fundCode?: string;
  status?: SipPlanStatus;
  revision?: number;
  confirmedThrough?: string | null;
  amount?: string;
  feeRate?: string;
  schedule?: SipScheduleView;
  nextDate?: string | null;
  nextAmount?: string;
  latestBatch?: SipLatestBatchView | null;
  shares?: string;
  costPerShare?: string | null;
  costBasis?: string | null;
  costIncomplete?: boolean;
} = {}): SipPlanOverview {
  const planId = options.planId ?? "sp_0123456789abcdef01234567";
  const fundCode = options.fundCode ?? "900001";
  const status = options.status ?? "active";
  const revision = options.revision ?? 1;
  const amount = options.amount ?? "1000";
  const feeRate = options.feeRate ?? "0.001";
  const schedule = options.schedule ?? sipSchedule();
  const plan: SipPlanView = {
    planId,
    fundCode,
    revision,
    status,
    confirmedThrough: options.confirmedThrough ?? null,
    version: 1,
    effectiveFrom: "2026-12-18",
    amount,
    feeRate,
    schedule,
    versions: [{
      version: 1,
      effectiveFrom: "2026-12-18",
      amount,
      feeRate,
      schedule
    }],
    statusChanges: [],
    createdAt: "2026-12-18T10:00:00.000000",
    updatedAt: "2026-12-18T10:00:00.000000"
  };
  const nextExecution: SipNextExecutionView | null = options.nextDate === null
    ? null
    : {
        effectiveDate: options.nextDate ?? "2026-12-25",
        scheduledDates: [options.nextDate ?? "2026-12-25"],
        planVersion: 1,
        amount: options.nextAmount ?? amount,
        feeRate
      };
  const holding: SipHoldingView = {
    fundCode,
    shares: options.shares ?? "934.03",
    costBasis: options.costBasis === undefined ? "1105" : options.costBasis,
    costPerShare: options.costPerShare === undefined ? "1.183" : options.costPerShare,
    costIncomplete: options.costIncomplete ?? false,
    accountWatermark: 1,
    manual: { shares: "100", costBasis: "105", watermark: 0 }
  };
  const summary: SipPlanListItem = {
    ...plan,
    nextExecution,
    latestBatch: options.latestBatch === undefined
      ? {
          effectiveDate: "2026-12-18",
          status: "applied",
          appliedAt: "2026-12-18T22:00:00.000000"
        }
      : options.latestBatch
  };
  const detail: SipPlanDetailResponse = {
    asOfDate: "2026-12-18",
    plan,
    nextExecution,
    holding
  };
  return { summary, detail };
}

export function sipCacheData(
  capability: SipCapability = DEFAULT_SIP_CAPABILITY,
  plans: SipPlanOverview[] = [sipPlanOverview()]
): SipCacheData {
  return {
    capability,
    asOfDate: "2026-12-18",
    plans
  };
}

export function sipHolding(
  overrides: Partial<SipHoldingView> = {}
): SipHoldingView {
  return {
    fundCode: "900001",
    shares: "934.03",
    costBasis: "1105",
    costPerShare: "1.183",
    costIncomplete: false,
    accountWatermark: 1,
    manual: { shares: "100", costBasis: "105", watermark: 0 },
    ...overrides
  };
}

export function sipPosting(
  overrides: Partial<SipPostingView> = {}
): SipPostingView {
  return {
    navDate: "2026-12-18",
    nav: "1.198",
    navSource: "天天基金",
    amount: "1000",
    feeRate: "0.001",
    shares: "834.03",
    costBasisDelta: "1000",
    ...overrides
  };
}

export function sipBatch(options: {
  effectiveDate?: string;
  scheduledDates?: string[];
  status?: SipBatchStatus;
  sequence?: number | null;
  absorbed?: boolean;
  planVersion?: number;
  calendarVersion?: number;
  plannedAmount?: string;
  plannedFeeRate?: string;
  posting?: SipPostingView | null;
  holdingBefore?: SipBatchView["holdingBefore"];
  holdingAfter?: SipBatchView["holdingAfter"];
  appliedAt?: string | null;
} = {}): SipBatchView {
  const status = options.status ?? "applied";
  const defaultPosting = status === "applied" || status === "reversed"
    ? sipPosting()
    : null;
  const defaultBefore = status === "applied"
    ? { shares: "100", costBasis: "105", costPerShare: "1.05" }
    : null;
  const defaultAfter = status === "applied"
    ? { shares: "934.03", costBasis: "1105", costPerShare: "1.183" }
    : null;
  const effectiveDate = options.effectiveDate ?? "2026-12-18";
  return {
    effectiveDate,
    scheduledDates: options.scheduledDates ?? [effectiveDate],
    status,
    sequence: options.sequence === undefined
      ? (status === "pending" ? null : 1)
      : options.sequence,
    absorbed: options.absorbed ?? false,
    planVersion: options.planVersion ?? 1,
    calendarVersion: options.calendarVersion ?? 20260101,
    plannedAmount: options.plannedAmount ?? "1000",
    plannedFeeRate: options.plannedFeeRate ?? "0.001",
    posting: options.posting === undefined ? defaultPosting : options.posting,
    holdingBefore: options.holdingBefore === undefined
      ? defaultBefore
      : options.holdingBefore,
    holdingAfter: options.holdingAfter === undefined
      ? defaultAfter
      : options.holdingAfter,
    appliedAt: options.appliedAt === undefined
      ? (status === "applied" || status === "reversed"
        ? "2026-12-18T22:00:00.000000"
        : null)
      : options.appliedAt,
    createdAt: "2026-12-18T22:00:00.000000",
    updatedAt: "2026-12-18T22:00:00.000000"
  };
}

export function sipBatchesResponse(options: {
  planId?: string;
  fundCode?: string;
  asOfDate?: string;
  batches?: SipBatchView[];
  hasMore?: boolean;
  nextBefore?: string | null;
  holding?: SipHoldingView;
} = {}): SipBatchesResponse {
  return {
    asOfDate: options.asOfDate ?? "2026-12-18",
    planId: options.planId ?? "sp_0123456789abcdef01234567",
    fundCode: options.fundCode ?? "900001",
    batches: options.batches ?? [sipBatch()],
    hasMore: options.hasMore ?? false,
    nextBefore: options.nextBefore === undefined
      ? (options.hasMore ? (options.batches ?? [sipBatch()]).at(-1)?.effectiveDate ?? null : null)
      : options.nextBefore,
    holding: options.holding ?? sipHolding()
  };
}

export function sipBatchDetailResponse(options: {
  planId?: string;
  fundCode?: string;
  asOfDate?: string;
  batch?: SipBatchView;
  holding?: SipHoldingView;
} = {}): SipBatchDetailResponse {
  return {
    asOfDate: options.asOfDate ?? "2026-12-18",
    planId: options.planId ?? "sp_0123456789abcdef01234567",
    fundCode: options.fundCode ?? "900001",
    batch: options.batch ?? sipBatch(),
    holding: options.holding ?? sipHolding()
  };
}
