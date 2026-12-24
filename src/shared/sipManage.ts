import type {
  SipPlanView,
  SipRevisePlanRequest,
  SipStatusChangeRequest
} from "../api";
import {
  isValidSipDate,
  SIP_FREQUENCY_OPTIONS,
  SIP_MAX_DATE,
  SIP_MIN_DATE,
  validateSipAmount,
  validateSipFeeRate,
  type SipFrequency
} from "./sipForm";

export type SipStatusAction = "pause" | "resume" | "stop";

export type SipFutureEditFormState = {
  effectiveFrom: string;
  amount: string;
  feeRate: string;
  frequency: SipFrequency;
  weekday: number | null;
  day: number | null;
  endDate: string;
};

export type SipFutureEditField =
  | "effectiveFrom"
  | "amount"
  | "feeRate"
  | "frequency"
  | "weekday"
  | "day"
  | "endDate";

export type SipFutureEditErrors = Partial<
  Record<SipFutureEditField | "form", string>
>;

export type SipFutureEditValidation = {
  errors: SipFutureEditErrors;
  payload: SipRevisePlanRequest | null;
};

function parseDateUtc(value: string): Date | null {
  if (!isValidSipDate(value)) return null;
  const [year, month, day] = value.split("-").map(Number);
  return new Date(Date.UTC(year, month - 1, day));
}

export function addSipDays(value: string, days: number): string {
  const date = parseDateUtc(value);
  if (!date) return value;
  date.setUTCDate(date.getUTCDate() + days);
  const year = date.getUTCFullYear();
  const month = String(date.getUTCMonth() + 1).padStart(2, "0");
  const day = String(date.getUTCDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function defaultSipFutureEditForm(
  plan: SipPlanView,
  asOfDate: string
): SipFutureEditFormState {
  const base = plan.confirmedThrough && plan.confirmedThrough > asOfDate
    ? plan.confirmedThrough
    : asOfDate;
  const effectiveFrom = addSipDays(base, 1);
  return {
    effectiveFrom: effectiveFrom <= SIP_MAX_DATE ? effectiveFrom : "",
    amount: plan.amount,
    feeRate: plan.feeRate,
    frequency: plan.schedule.frequency,
    weekday: plan.schedule.weekday ?? 1,
    day: plan.schedule.day ?? 1,
    endDate: plan.schedule.endDate ?? ""
  };
}

export function validateSipEffectiveFrom(
  raw: string,
  asOfDate: string,
  options: { requireAfterToday: boolean }
): { error?: string; value?: string } {
  const value = raw.trim();
  if (!value) return { error: "请选择生效日期。" };
  if (!isValidSipDate(value)) {
    return { error: `生效日期格式无效（${SIP_MIN_DATE} 至 ${SIP_MAX_DATE}）。` };
  }
  if (isValidSipDate(asOfDate)) {
    if (options.requireAfterToday && value <= asOfDate) {
      return { error: "修改未来必须从今天之后的日期生效。" };
    }
    if (!options.requireAfterToday && value < asOfDate) {
      return { error: "生效日期不能早于今天。" };
    }
  }
  return { value };
}

export function validateSipStatusDate(
  raw: string,
  asOfDate: string
): { error?: string; value?: string } {
  if (!raw.trim()) return {};
  return validateSipEffectiveFrom(raw, asOfDate, { requireAfterToday: false });
}

export function buildSipStatusPayload(
  expectedRevision: number,
  rawEffectiveFrom: string,
  asOfDate: string
): { error?: string; payload: SipStatusChangeRequest | null } {
  const parsed = validateSipStatusDate(rawEffectiveFrom, asOfDate);
  if (parsed.error) return { error: parsed.error, payload: null };
  const payload: SipStatusChangeRequest = { expectedRevision };
  if (parsed.value) payload.effectiveFrom = parsed.value;
  return { payload };
}

export function validateSipFutureEdit(
  state: SipFutureEditFormState,
  plan: SipPlanView,
  asOfDate: string
): SipFutureEditValidation {
  const errors: SipFutureEditErrors = {};

  const effectiveFrom = validateSipEffectiveFrom(
    state.effectiveFrom,
    asOfDate,
    { requireAfterToday: true }
  );
  if (effectiveFrom.error) {
    errors.effectiveFrom = effectiveFrom.error;
  } else if (
    effectiveFrom.value
    && plan.confirmedThrough
    && effectiveFrom.value <= plan.confirmedThrough
  ) {
    errors.effectiveFrom =
      `生效日期必须晚于已处理至日期（${plan.confirmedThrough}）；不会追溯修改已确认或已入账历史。`;
  }

  const amount = validateSipAmount(state.amount);
  if (amount.error) errors.amount = amount.error;

  const feeRate = validateSipFeeRate(state.feeRate);
  if (feeRate.error) errors.feeRate = feeRate.error;

  const frequencySupported = SIP_FREQUENCY_OPTIONS.some(
    (option) => option.value === state.frequency
  );
  if (!frequencySupported) {
    errors.frequency = "周期仅支持每日、每周、每两周、每月。";
  }

  const needsWeekday = state.frequency === "weekly" || state.frequency === "biweekly";
  if (
    needsWeekday
    && (
      state.weekday == null
      || !Number.isInteger(state.weekday)
      || state.weekday < 1
      || state.weekday > 5
    )
  ) {
    errors.weekday = "每周 / 每两周的星期必须在周一至周五之间。";
  }

  const needsDay = state.frequency === "monthly";
  if (
    needsDay
    && (
      state.day == null
      || !Number.isInteger(state.day)
      || state.day < 1
      || state.day > 28
    )
  ) {
    errors.day = "每月计划的日期必须在 1–28 日之间。";
  }

  const endDate = state.endDate.trim();
  if (endDate) {
    if (!isValidSipDate(endDate)) {
      errors.endDate = `结束日期格式无效（${SIP_MIN_DATE} 至 ${SIP_MAX_DATE}）。`;
    } else if (endDate < plan.schedule.startDate) {
      errors.endDate = "结束日期不能早于开始日期。";
    }
  }

  if (Object.keys(errors).length > 0) {
    return { errors, payload: null };
  }

  const payload: SipRevisePlanRequest = {
    expectedRevision: plan.revision,
    effectiveFrom: effectiveFrom.value ?? "",
    amount: amount.value ?? "",
    schedule: {
      frequency: state.frequency,
      weekday: needsWeekday ? state.weekday : null,
      day: needsDay ? state.day : null,
      startDate: null,
      endDate: endDate || null
    }
  };
  if (feeRate.value) payload.feeRate = feeRate.value;
  return { errors, payload };
}

/** 总持仓校准表单：份额必填，总成本可留空（留空则显示"成本待补全"）。 */
export type SipHoldingCalibrationFormState = {
  shares: string;
  costBasis: string;
};

export type SipHoldingCalibrationField = "shares" | "costBasis";

export type SipHoldingCalibrationResult = {
  payload: { shares: string; costBasis?: string } | null;
  error: string | null;
  field: SipHoldingCalibrationField | null;
};

const HOLDING_DECIMAL_PATTERN = /^\d+(\.\d{1,28})?$/;

function normalizeHoldingDecimal(raw: string): string {
  const trimmed = raw.trim();
  if (!HOLDING_DECIMAL_PATTERN.test(trimmed)) return "";
  return trimmed;
}

function isZeroDecimal(raw: string): boolean {
  return /^0+(\.0+)?$/.test(raw);
}

export function defaultSipHoldingCalibrationForm(
  holding: { shares: string; costBasis: string | null }
): SipHoldingCalibrationFormState {
  return {
    shares: holding.shares ?? "",
    costBasis: holding.costBasis ?? ""
  };
}

/**
 * 与服务端 `parse_holding_decimal` / `SipManualBaseline` 口径一致的校验：
 * 非负、最多 28 位小数；份额大于 0 时总成本必须大于 0；份额为 0 时总成本必须为 0 或留空。
 */
export function validateSipHoldingCalibration(
  form: SipHoldingCalibrationFormState
): SipHoldingCalibrationResult {
  const shares = normalizeHoldingDecimal(form.shares);
  if (!shares) {
    return {
      payload: null,
      error: "总份额需为非负数字，最多 28 位小数。",
      field: "shares"
    };
  }
  const costRaw = form.costBasis.trim();
  if (!costRaw) {
    return { payload: { shares }, error: null, field: null };
  }
  const costBasis = normalizeHoldingDecimal(costRaw);
  if (!costBasis) {
    return {
      payload: null,
      error: "总成本需为非负数字，最多 28 位小数。",
      field: "costBasis"
    };
  }
  if (isZeroDecimal(shares) && !isZeroDecimal(costBasis)) {
    return {
      payload: null,
      error: "总份额为 0 时总成本必须为 0 或留空。",
      field: "costBasis"
    };
  }
  if (!isZeroDecimal(shares) && isZeroDecimal(costBasis)) {
    return {
      payload: null,
      error: "总份额大于 0 时总成本必须大于 0；不确定可留空。",
      field: "costBasis"
    };
  }
  return { payload: { shares, costBasis }, error: null, field: null };
}
