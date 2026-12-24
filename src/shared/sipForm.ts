import type {
  SipCreatePlanRequest,
  SipScheduleFrequency,
  SipScheduleView
} from "../api";

export const SIP_AMOUNT_MAX = "99999999.99";
export const SIP_MIN_DATE = "2020-01-01";
export const SIP_MAX_DATE = "2099-12-31";
export const SIP_MAX_AMOUNT_FRACTION = 2;
export const SIP_MAX_FEE_RATE_FRACTION = 6;

const AMOUNT_MAX_SCALED = 9999999999n;
const FEE_RATE_LIMIT_SCALED = 1000000n;
const IDEMPOTENCY_KEY_PATTERN = /^[A-Za-z0-9._:-]{8,128}$/;
// 定投只对 6 位数字基金代码执行（服务端执行与净值来源均按 6 位口径），
// 因此前端直接拦掉其他写法，避免建出永远不会入账的计划。
const FUND_CODE_PATTERN = /^\d{6}$/;
const DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const DECIMAL_PATTERN = /^(\d+)(?:\.(\d+))?$/;

export type SipFrequency = SipScheduleFrequency;

export const SIP_FREQUENCY_OPTIONS: ReadonlyArray<{ value: SipFrequency; label: string }> = [
  { value: "daily", label: "每日" },
  { value: "weekly", label: "每周" },
  { value: "biweekly", label: "每两周" },
  { value: "monthly", label: "每月" }
];

export const SIP_WEEKDAY_OPTIONS: ReadonlyArray<{ value: number; label: string }> = [
  { value: 1, label: "周一" },
  { value: 2, label: "周二" },
  { value: 3, label: "周三" },
  { value: 4, label: "周四" },
  { value: 5, label: "周五" }
];

export const SIP_MONTH_DAY_OPTIONS: number[] = Array.from(
  { length: 28 },
  (_, index) => index + 1
);

export type SipFormState = {
  fundCode: string;
  amount: string;
  feeRate: string;
  frequency: SipFrequency;
  weekday: number | null;
  day: number | null;
  startDate: string;
  endDate: string;
};

export type SipFormField =
  | "fundCode"
  | "amount"
  | "feeRate"
  | "frequency"
  | "weekday"
  | "day"
  | "startDate"
  | "endDate";

export type SipFormErrors = Partial<Record<SipFormField | "form", string>>;

export type SipFormValidation = {
  errors: SipFormErrors;
  payload: SipCreatePlanRequest | null;
};

export function defaultSipFormState(options: {
  fundCode?: string;
  today: string;
}): SipFormState {
  return {
    fundCode: options.fundCode ?? "",
    amount: "",
    feeRate: "",
    frequency: "monthly",
    weekday: 1,
    day: 1,
    startDate: options.today,
    endDate: ""
  };
}

function decimalParts(value: string): { integer: string; fraction: string } | null {
  const matched = value.match(DECIMAL_PATTERN);
  if (!matched) return null;
  return { integer: matched[1], fraction: matched[2] ?? "" };
}

function scaledDecimal(parts: { integer: string; fraction: string }, scale: number): bigint {
  const fraction = parts.fraction.padEnd(scale, "0");
  return BigInt(parts.integer) * 10n ** BigInt(scale) + BigInt(fraction || "0");
}

export function validateSipAmount(raw: string): { error?: string; value?: string } {
  const value = raw.trim();
  if (!value) return { error: "请输入每期金额。" };
  const parts = decimalParts(value);
  if (!parts) {
    return { error: "金额需为大于 0 的数字，不能包含负号、字母或百分号。" };
  }
  if (parts.fraction.length > SIP_MAX_AMOUNT_FRACTION) {
    return { error: "金额最多保留 2 位小数。" };
  }
  const scaled = scaledDecimal(parts, SIP_MAX_AMOUNT_FRACTION);
  if (scaled <= 0n) return { error: "金额必须大于 0。" };
  if (scaled > AMOUNT_MAX_SCALED) {
    return { error: `金额不能超过 ${SIP_AMOUNT_MAX}。` };
  }
  return { value };
}

export function validateSipFeeRate(raw: string): { error?: string; value?: string } {
  const value = raw.trim();
  if (!value) return {};
  const parts = decimalParts(value);
  if (!parts) {
    return { error: "费率需为小数比率（如 0.0015），不能为负或包含百分号。" };
  }
  if (parts.fraction.length > SIP_MAX_FEE_RATE_FRACTION) {
    return { error: "费率最多保留 6 位小数。" };
  }
  const scaled = scaledDecimal(parts, SIP_MAX_FEE_RATE_FRACTION);
  if (scaled >= FEE_RATE_LIMIT_SCALED) {
    return { error: "费率必须小于 1；0.15% 请填写 0.0015。" };
  }
  return { value };
}

export function isValidSipDate(value: string): boolean {
  if (!DATE_PATTERN.test(value)) return false;
  const [year, month, day] = value.split("-").map(Number);
  if (year < 2020 || year > 2099) return false;
  const date = new Date(Date.UTC(year, month - 1, day));
  return date.getUTCFullYear() === year
    && date.getUTCMonth() === month - 1
    && date.getUTCDate() === day;
}

export function validateSipForm(state: SipFormState, asOfDate: string): SipFormValidation {
  const errors: SipFormErrors = {};

  const fundCode = state.fundCode.trim();
  if (!fundCode) {
    errors.fundCode = "请选择或输入基金代码。";
  } else if (!FUND_CODE_PATTERN.test(fundCode)) {
    errors.fundCode = "基金代码需为 6 位数字。";
  }

  const amount = validateSipAmount(state.amount);
  if (amount.error) errors.amount = amount.error;

  const feeRate = validateSipFeeRate(state.feeRate);
  if (feeRate.error) errors.feeRate = feeRate.error;

  const frequency = state.frequency;
  const frequencySupported = SIP_FREQUENCY_OPTIONS.some((option) => option.value === frequency);
  if (!frequencySupported) {
    errors.frequency = "周期仅支持每日、每周、每两周、每月。";
  }

  const needsWeekday = frequency === "weekly" || frequency === "biweekly";
  if (
    needsWeekday
    && (state.weekday == null || !Number.isInteger(state.weekday) || state.weekday < 1 || state.weekday > 5)
  ) {
    errors.weekday = "每周 / 每两周的星期必须在周一至周五之间。";
  }

  const needsDay = frequency === "monthly";
  if (
    needsDay
    && (state.day == null || !Number.isInteger(state.day) || state.day < 1 || state.day > 28)
  ) {
    errors.day = "每月计划的日期必须在 1–28 日之间。";
  }

  const startDate = state.startDate.trim();
  const endDate = state.endDate.trim();
  if (!startDate) {
    errors.startDate = "请选择开始日期。";
  } else if (!isValidSipDate(startDate)) {
    errors.startDate = `开始日期格式无效（${SIP_MIN_DATE} 至 ${SIP_MAX_DATE}）。`;
  } else if (isValidSipDate(asOfDate) && startDate < asOfDate) {
    errors.startDate = "开始日期不能早于今天。";
  }
  if (endDate) {
    if (!isValidSipDate(endDate)) {
      errors.endDate = `结束日期格式无效（${SIP_MIN_DATE} 至 ${SIP_MAX_DATE}）。`;
    } else if (isValidSipDate(startDate) && endDate < startDate) {
      errors.endDate = "结束日期不能早于开始日期。";
    }
  }

  if (Object.keys(errors).length > 0) {
    return { errors, payload: null };
  }

  const schedule: SipScheduleView = {
    frequency,
    weekday: needsWeekday ? state.weekday : null,
    day: needsDay ? state.day : null,
    startDate,
    endDate: endDate || null
  };
  const payload: SipCreatePlanRequest = {
    fundCode,
    amount: amount.value ?? "",
    schedule
  };
  if (feeRate.value) payload.feeRate = feeRate.value;
  return { errors, payload };
}

export function sipPayloadFingerprint(payload: SipCreatePlanRequest): string {
  return JSON.stringify(payload);
}

export function isValidSipIdempotencyKey(value: string): boolean {
  return IDEMPOTENCY_KEY_PATTERN.test(value);
}

export function createSipIdempotencyKey(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  let random = "";
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    const bytes = crypto.getRandomValues(new Uint8Array(12));
    random = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  } else {
    random = Math.random().toString(36).slice(2) + Math.random().toString(36).slice(2);
  }
  return `sip-${Date.now().toString(36)}-${random}`.slice(0, 120);
}

export function sipFieldForServerError(
  code: string,
  message: string
): SipFormField | "form" {
  switch (code) {
    case "sip_invalid_fund_code":
      return "fundCode";
    case "sip_invalid_amount":
      return "amount";
    case "sip_invalid_fee_rate":
      return "feeRate";
    case "sip_invalid_schedule":
      if (message.includes("结束日期")) return "endDate";
      if (message.includes("开始日期")) return "startDate";
      if (message.includes("weekday") || message.includes("星期") || message.includes("每周")) {
        return "weekday";
      }
      if (message.includes("day") || message.includes("每月")) return "day";
      return "form";
    default:
      return "form";
  }
}
