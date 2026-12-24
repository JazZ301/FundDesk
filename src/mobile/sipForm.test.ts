import { describe, expect, it } from "vitest";
import {
  createSipIdempotencyKey,
  defaultSipFormState,
  isValidSipDate,
  isValidSipIdempotencyKey,
  SIP_FREQUENCY_OPTIONS,
  SIP_MONTH_DAY_OPTIONS,
  SIP_WEEKDAY_OPTIONS,
  sipFieldForServerError,
  validateSipAmount,
  validateSipFeeRate,
  validateSipForm,
  type SipFormState
} from "./sipForm";

function validForm(overrides: Partial<SipFormState> = {}): SipFormState {
  return {
    fundCode: "900001",
    amount: "100",
    feeRate: "0.0015",
    frequency: "weekly",
    weekday: 5,
    day: 1,
    startDate: "2026-12-18",
    endDate: "",
    ...overrides
  };
}

describe("sipForm model", () => {
  it("builds the default form from prefilled fund and today", () => {
    expect(defaultSipFormState({ fundCode: "900001", today: "2026-12-18" })).toEqual({
      fundCode: "900001",
      amount: "",
      feeRate: "",
      frequency: "monthly",
      weekday: 1,
      day: 1,
      startDate: "2026-12-18",
      endDate: ""
    });
    expect(defaultSipFormState({ today: "2026-12-18" }).fundCode).toBe("");
  });

  it("offers exactly the four Alipay frequencies and bounded weekday/month-day options", () => {
    expect(SIP_FREQUENCY_OPTIONS.map((option) => option.label)).toEqual([
      "每日",
      "每周",
      "每两周",
      "每月"
    ]);
    expect(SIP_FREQUENCY_OPTIONS.map((option) => option.value)).toEqual([
      "daily",
      "weekly",
      "biweekly",
      "monthly"
    ]);
    expect(SIP_WEEKDAY_OPTIONS.map((option) => option.value)).toEqual([1, 2, 3, 4, 5]);
    expect(SIP_WEEKDAY_OPTIONS.map((option) => option.label)).toEqual([
      "周一",
      "周二",
      "周三",
      "周四",
      "周五"
    ]);
    expect(SIP_MONTH_DAY_OPTIONS).toHaveLength(28);
    expect(SIP_MONTH_DAY_OPTIONS[0]).toBe(1);
    expect(SIP_MONTH_DAY_OPTIONS.at(-1)).toBe(28);
    expect(SIP_MONTH_DAY_OPTIONS).not.toContain(29);
  });

  it("validates amounts with the frozen server bounds and 2-digit precision", () => {
    for (const value of ["100", "0.01", "99999999.99", "100.50", "0000100"]) {
      expect(validateSipAmount(value).error, value).toBeUndefined();
    }
    expect(validateSipAmount(" 12.3 ").value).toBe("12.3");
    const invalid = [
      "",
      "   ",
      "0",
      "0.00",
      "000",
      "-1",
      "-0.01",
      "abc",
      "1e3",
      "+1",
      "1,000",
      "100.",
      ".5",
      "1.234",
      "100.500",
      "100000000",
      "99999999.999",
      "1.2.3",
      "１２３"
    ];
    for (const value of invalid) {
      expect(validateSipAmount(value).error, value).toBeTruthy();
      expect(validateSipAmount(value).value, value).toBeUndefined();
    }
  });

  it("validates the optional fee rate as a decimal ratio below 1 with 6-digit precision", () => {
    expect(validateSipFeeRate("")).toEqual({});
    expect(validateSipFeeRate("   ")).toEqual({});
    for (const value of ["0", "0.0015", "0.999999", "0.15"]) {
      expect(validateSipFeeRate(value).error, value).toBeUndefined();
    }
    expect(validateSipFeeRate(" 0.2 ").value).toBe("0.2");
    for (const value of ["1", "1.0", "2", "-0.1", "0.0000001", "abc", "0.15%", "0.1.2"]) {
      expect(validateSipFeeRate(value).error, value).toBeTruthy();
    }
  });

  it("validates strict dates, date range, and start/end ordering", () => {
    expect(isValidSipDate("2026-12-18")).toBe(true);
    expect(isValidSipDate("2028-02-29")).toBe(true);
    expect(isValidSipDate("2026-02-29")).toBe(false);
    expect(isValidSipDate("2026-02-30")).toBe(false);
    expect(isValidSipDate("2026-13-01")).toBe(false);
    expect(isValidSipDate("2026-2-3")).toBe(false);
    expect(isValidSipDate("2019-12-31")).toBe(false);
    expect(isValidSipDate("2100-01-01")).toBe(false);

    expect(validateSipForm(validForm({ startDate: "2026-12-17" }), "2026-12-18").errors.startDate)
      .toBe("开始日期不能早于今天。");
    expect(validateSipForm(validForm({ startDate: "2026-12-18" }), "2026-12-18").errors.startDate)
      .toBeUndefined();
    expect(
      validateSipForm(validForm({ startDate: "2026-12-18", endDate: "2026-12-17" }), "2026-12-18")
        .errors.endDate
    ).toBe("结束日期不能早于开始日期。");
    expect(
      validateSipForm(validForm({ startDate: "2026-12-18", endDate: "2026-12-18" }), "2026-12-18")
        .errors.endDate
    ).toBeUndefined();
    expect(
      validateSipForm(validForm({ endDate: "2027-13-01" }), "2026-12-18").errors.endDate
    ).toBeTruthy();
    expect(
      validateSipForm(validForm({ startDate: "2026-02-30" }), "2026-12-18").errors.startDate
    ).toBeTruthy();
  });

  it("enforces frequency-specific fields and omits mutually exclusive fields from the payload", () => {
    const daily = validateSipForm(validForm({
      frequency: "daily",
      weekday: 5,
      day: 28,
      endDate: "2027-12-31"
    }), "2026-12-18");
    expect(daily.errors).toEqual({});
    expect(daily.payload?.schedule).toEqual({
      frequency: "daily",
      weekday: null,
      day: null,
      startDate: "2026-12-18",
      endDate: "2027-12-31"
    });

    const weekly = validateSipForm(validForm({
      frequency: "weekly",
      weekday: 3,
      day: 30
    }), "2026-12-18");
    expect(weekly.errors).toEqual({});
    expect(weekly.payload?.schedule?.weekday).toBe(3);
    expect(weekly.payload?.schedule?.day).toBeNull();

    const biweekly = validateSipForm(validForm({
      frequency: "biweekly",
      weekday: 1,
      day: 30
    }), "2026-12-18");
    expect(biweekly.errors).toEqual({});
    expect(biweekly.payload?.schedule?.weekday).toBe(1);
    expect(biweekly.payload?.schedule?.day).toBeNull();

    const monthly = validateSipForm(validForm({
      frequency: "monthly",
      weekday: 5,
      day: 28
    }), "2026-12-18");
    expect(monthly.errors).toEqual({});
    expect(monthly.payload?.schedule?.weekday).toBeNull();
    expect(monthly.payload?.schedule?.day).toBe(28);
    expect(monthly.payload?.schedule?.endDate).toBeNull();
  });

  it("rejects invalid period fields and unknown frequencies", () => {
    expect(validateSipForm(validForm({ frequency: "weekly", weekday: null }), "2026-12-18")
      .errors.weekday).toBeTruthy();
    expect(validateSipForm(validForm({ frequency: "weekly", weekday: 6 }), "2026-12-18")
      .errors.weekday).toBeTruthy();
    expect(validateSipForm(validForm({ frequency: "biweekly", weekday: 0 }), "2026-12-18")
      .errors.weekday).toBeTruthy();
    expect(validateSipForm(validForm({ frequency: "monthly", day: null }), "2026-12-18")
      .errors.day).toBeTruthy();
    expect(validateSipForm(validForm({ frequency: "monthly", day: 29 }), "2026-12-18")
      .errors.day).toBeTruthy();
    expect(validateSipForm(validForm({ frequency: "monthly", day: 0 }), "2026-12-18")
      .errors.day).toBeTruthy();
    const unknown = validateSipForm(validForm({
      frequency: "quarterly" as SipFormState["frequency"]
    }), "2026-12-18");
    expect(unknown.errors.frequency).toBeTruthy();
    expect(unknown.payload).toBeNull();
  });

  it("validates fund codes and keeps amount/fee rate as decimal strings with exact fields", () => {
    expect(validateSipForm(validForm({ fundCode: "" }), "2026-12-18").errors.fundCode).toBeTruthy();
    expect(validateSipForm(validForm({ fundCode: "abc-123" }), "2026-12-18").errors.fundCode)
      .toBeTruthy();
    expect(validateSipForm(validForm({ fundCode: "12345678901234567" }), "2026-12-18")
      .errors.fundCode).toBeTruthy();
    // 服务端只执行 6 位数字代码，前端必须同步拦掉其他写法。
    for (const code of ["12345", "1234567", "A1b2C3", "１２３４５６", "12 3456"]) {
      expect(validateSipForm(validForm({ fundCode: code }), "2026-12-18").errors.fundCode)
        .toBeTruthy();
    }

    const result = validateSipForm(validForm({
      fundCode: " 008163 ",
      amount: "100.50",
      feeRate: "0.001500",
      frequency: "daily"
    }), "2026-12-18");
    expect(result.errors).toEqual({});
    expect(result.payload).toEqual({
      fundCode: "008163",
      amount: "100.50",
      feeRate: "0.001500",
      schedule: {
        frequency: "daily",
        weekday: null,
        day: null,
        startDate: "2026-12-18",
        endDate: null
      }
    });
    expect(typeof result.payload?.amount).toBe("string");
    expect(typeof result.payload?.feeRate).toBe("string");
    expect(Object.keys(result.payload ?? {}).sort()).toEqual([
      "amount",
      "feeRate",
      "fundCode",
      "schedule"
    ]);
    expect(Object.keys(result.payload?.schedule ?? {}).sort()).toEqual([
      "day",
      "endDate",
      "frequency",
      "startDate",
      "weekday"
    ]);

    const withoutFee = validateSipForm(validForm({ feeRate: "" }), "2026-12-18");
    expect(withoutFee.errors).toEqual({});
    expect(withoutFee.payload && "feeRate" in withoutFee.payload).toBe(false);
  });

  it("returns no payload when any field is invalid", () => {
    const result = validateSipForm(validForm({
      amount: "0",
      feeRate: "1",
      weekday: 6,
      endDate: "2026-12-01"
    }), "2026-12-18");
    expect(result.payload).toBeNull();
    expect(Object.keys(result.errors).sort()).toEqual(["amount", "endDate", "feeRate", "weekday"]);
  });

  it("generates valid idempotency keys matching [A-Za-z0-9._:-]{8,128}", () => {
    const first = createSipIdempotencyKey();
    const second = createSipIdempotencyKey();
    expect(isValidSipIdempotencyKey(first)).toBe(true);
    expect(isValidSipIdempotencyKey(second)).toBe(true);
    expect(first).not.toBe(second);
    expect(isValidSipIdempotencyKey("12345678")).toBe(true);
    expect(isValidSipIdempotencyKey("a".repeat(128))).toBe(true);
    expect(isValidSipIdempotencyKey("1234567")).toBe(false);
    expect(isValidSipIdempotencyKey("a".repeat(129))).toBe(false);
    expect(isValidSipIdempotencyKey("has space")).toBe(false);
    expect(isValidSipIdempotencyKey("bad/slash")).toBe(false);
  });

  it("maps server validation codes to form fields", () => {
    expect(sipFieldForServerError("sip_invalid_fund_code", "x")).toBe("fundCode");
    expect(sipFieldForServerError("sip_invalid_amount", "x")).toBe("amount");
    expect(sipFieldForServerError("sip_invalid_fee_rate", "x")).toBe("feeRate");
    expect(
      sipFieldForServerError("sip_invalid_schedule", "开始日期不能早于今天。")
    ).toBe("startDate");
    expect(
      sipFieldForServerError("sip_invalid_schedule", "结束日期不能早于开始日期。")
    ).toBe("endDate");
    expect(
      sipFieldForServerError("sip_invalid_schedule", "每月计划的 day 必须在 1–28 之间。")
    ).toBe("day");
    expect(
      sipFieldForServerError("sip_invalid_schedule", "weekday 必须在 1–5 之间（周一至周五）。")
    ).toBe("weekday");
    expect(sipFieldForServerError("sip_invalid_schedule", "周期仅支持 daily、weekly、biweekly、monthly。"))
      .toBe("form");
    expect(sipFieldForServerError("sip_entry_unavailable", "定投计划暂未开放。")).toBe("form");
    expect(sipFieldForServerError("sip_idempotency_conflict", "冲突")).toBe("form");
  });
});
