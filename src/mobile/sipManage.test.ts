import { describe, expect, it } from "vitest";
import {
  addSipDays,
  buildSipStatusPayload,
  defaultSipFutureEditForm,
  defaultSipHoldingCalibrationForm,
  validateSipEffectiveFrom,
  validateSipFutureEdit,
  validateSipHoldingCalibration,
  validateSipStatusDate,
  type SipFutureEditFormState
} from "./sipManage";
import { sipSchedule } from "../test/sipFixtures";
import type { SipPlanView } from "../api";

function plan(overrides: Partial<SipPlanView> = {}): SipPlanView {
  const schedule = sipSchedule();
  return {
    planId: "sp_0123456789abcdef01234567",
    fundCode: "900001",
    revision: 3,
    status: "active",
    confirmedThrough: "2026-12-18",
    version: 2,
    effectiveFrom: "2026-12-18",
    amount: "1000",
    feeRate: "0.001",
    schedule,
    versions: [],
    statusChanges: [],
    createdAt: "2026-12-18T10:00:00.000000",
    updatedAt: "2026-12-18T10:00:00.000000",
    ...overrides
  };
}

function editForm(
  overrides: Partial<SipFutureEditFormState> = {}
): SipFutureEditFormState {
  return {
    effectiveFrom: "2026-12-19",
    amount: "200.50",
    feeRate: "0.002",
    frequency: "monthly",
    weekday: 1,
    day: 18,
    endDate: "",
    ...overrides
  };
}

describe("SIP management validation", () => {
  it("defaults future edits after today and after confirmed history", () => {
    expect(addSipDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(defaultSipFutureEditForm(plan(), "2026-12-18")).toEqual({
      effectiveFrom: "2026-12-19",
      amount: "1000",
      feeRate: "0.001",
      frequency: "monthly",
      weekday: 1,
      day: 18,
      endDate: ""
    });
    expect(
      defaultSipFutureEditForm(
        plan({ confirmedThrough: "2026-12-21" }),
        "2026-12-18"
      ).effectiveFrom
    ).toBe("2026-12-22");
  });

  it("validates status effective dates with optional today", () => {
    expect(validateSipStatusDate("", "2026-12-18")).toEqual({});
    expect(validateSipStatusDate("2026-12-18", "2026-12-18")).toEqual({
      value: "2026-12-18"
    });
    expect(validateSipStatusDate("2026-12-17", "2026-12-18")).toEqual({
      error: "生效日期不能早于今天。"
    });
    expect(validateSipStatusDate("2026-02-30", "2026-12-18").error).toBeTruthy();
    expect(buildSipStatusPayload(5, "", "2026-12-18")).toEqual({
      payload: { expectedRevision: 5 }
    });
    expect(buildSipStatusPayload(5, "2026-12-20", "2026-12-18")).toEqual({
      payload: { expectedRevision: 5, effectiveFrom: "2026-12-20" }
    });
  });

  it("requires future edits to start after today", () => {
    expect(validateSipEffectiveFrom("2026-12-18", "2026-12-18", {
      requireAfterToday: true
    })).toEqual({ error: "修改未来必须从今天之后的日期生效。" });
    expect(validateSipEffectiveFrom("2026-12-19", "2026-12-18", {
      requireAfterToday: true
    })).toEqual({ value: "2026-12-19" });
    expect(validateSipEffectiveFrom("2019-12-31", "2026-12-18", {
      requireAfterToday: true
    }).error).toContain("格式无效");
  });

  it("builds only frozen future-edit fields with decimal strings", () => {
    const result = validateSipFutureEdit(editForm(), plan(), "2026-12-18");
    expect(result.errors).toEqual({});
    expect(result.payload).toEqual({
      expectedRevision: 3,
      effectiveFrom: "2026-12-19",
      amount: "200.50",
      feeRate: "0.002",
      schedule: {
        frequency: "monthly",
        weekday: null,
        day: 18,
        startDate: null,
        endDate: null
      }
    });
    expect(typeof result.payload?.amount).toBe("string");
    expect(typeof result.payload?.feeRate).toBe("string");

    const daily = validateSipFutureEdit(
      editForm({ frequency: "daily", feeRate: "" }),
      plan(),
      "2026-12-18"
    );
    expect(daily.payload).toEqual({
      expectedRevision: 3,
      effectiveFrom: "2026-12-19",
      amount: "200.50",
      schedule: {
        frequency: "daily",
        weekday: null,
        day: null,
        startDate: null,
        endDate: null
      }
    });
    expect(daily.payload && "feeRate" in daily.payload).toBe(false);
  });

  it("rejects invalid amounts, fee rates, dates, periods and end dates", () => {
    const today = validateSipFutureEdit(
      editForm({ effectiveFrom: "2026-12-18" }),
      plan(),
      "2026-12-18"
    );
    expect(today.payload).toBeNull();
    expect(today.errors.effectiveFrom).toContain("今天之后");

    const retroactive = validateSipFutureEdit(
      editForm({ effectiveFrom: "2026-12-18" }),
      plan({ confirmedThrough: "2026-12-18" }),
      "2026-12-17"
    );
    expect(retroactive.payload).toBeNull();
    expect(retroactive.errors.effectiveFrom).toContain("已确认或已入账历史");

    const invalid = validateSipFutureEdit(
      editForm({
        amount: "1.234",
        feeRate: "1",
        frequency: "weekly",
        weekday: 6,
        endDate: "2026-01-01"
      }),
      plan(),
      "2026-12-18"
    );
    expect(invalid.payload).toBeNull();
    expect(invalid.errors.amount).toContain("2 位小数");
    expect(invalid.errors.feeRate).toContain("小于 1");
    expect(invalid.errors.weekday).toBeTruthy();
    expect(invalid.errors.endDate).toBeTruthy();
  });
});

describe("总持仓校准校验", () => {
  it("接受非负份额与总成本，并去掉首尾空格", () => {
    const result = validateSipHoldingCalibration({
      shares: " 49770.80 ",
      costBasis: " 46000.12 "
    });
    expect(result.error).toBeNull();
    expect(result.payload).toEqual({ shares: "49770.80", costBasis: "46000.12" });
  });

  it("总成本留空时只提交份额", () => {
    const result = validateSipHoldingCalibration({ shares: "100", costBasis: "" });
    expect(result.error).toBeNull();
    expect(result.payload).toEqual({ shares: "100" });
  });

  it("拒绝负数、非数字与超过 28 位小数", () => {
    expect(validateSipHoldingCalibration({ shares: "-1", costBasis: "" }).field).toBe("shares");
    expect(validateSipHoldingCalibration({ shares: "abc", costBasis: "" }).field).toBe("shares");
    expect(validateSipHoldingCalibration({ shares: "", costBasis: "" }).field).toBe("shares");
    const long = `1.${"1".repeat(29)}`;
    expect(validateSipHoldingCalibration({ shares: long, costBasis: "" }).field).toBe("shares");
    expect(validateSipHoldingCalibration({ shares: "100", costBasis: "1e3" }).field)
      .toBe("costBasis");
  });

  it("份额与总成本的零值组合与服务端口径一致", () => {
    expect(validateSipHoldingCalibration({ shares: "100", costBasis: "0" }).field)
      .toBe("costBasis");
    expect(validateSipHoldingCalibration({ shares: "0", costBasis: "100" }).field)
      .toBe("costBasis");
    expect(validateSipHoldingCalibration({ shares: "0", costBasis: "0" }).payload)
      .toEqual({ shares: "0", costBasis: "0" });
    expect(validateSipHoldingCalibration({ shares: "0", costBasis: "" }).payload)
      .toEqual({ shares: "0" });
  });

  it("默认值来自云端持仓，缺失成本留空", () => {
    expect(defaultSipHoldingCalibrationForm({ shares: "105.54", costBasis: "100" }))
      .toEqual({ shares: "105.54", costBasis: "100" });
    expect(defaultSipHoldingCalibrationForm({ shares: "105.54", costBasis: null }))
      .toEqual({ shares: "105.54", costBasis: "" });
  });
});
