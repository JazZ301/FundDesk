import { describe, expect, it } from "vitest";
import {
  formatSipAmount,
  formatSipBatchStatus,
  formatSipDate,
  formatSipDateTime,
  formatSipCostBasis,
  formatSipCostPerShare,
  formatSipDecimal,
  formatSipFixed,
  formatSipPlanStatus,
  formatSipShares,
  formatSipSchedule,
  latestSipResult,
  nextSipExecution
} from "./sipFormat";
import { sipPlanOverview, sipSchedule } from "../test/sipFixtures";

describe("SIP display formatting", () => {
  it("formats schedule labels for the four frozen frequencies", () => {
    expect(formatSipSchedule(sipSchedule({ frequency: "daily", day: null }))).toBe("每日");
    expect(formatSipSchedule(sipSchedule({
      frequency: "weekly",
      weekday: 5,
      day: null
    }))).toBe("每周五");
    expect(formatSipSchedule(sipSchedule({
      frequency: "biweekly",
      weekday: 1,
      day: null
    }))).toBe("每两周周一");
    expect(formatSipSchedule(sipSchedule({ frequency: "monthly", day: 18 }))).toBe("每月18日");
  });

  it("formats statuses and server decimal strings without recalculating them", () => {
    expect(formatSipPlanStatus("active")).toBe("运行中");
    expect(formatSipPlanStatus("paused")).toBe("已暂停");
    expect(formatSipPlanStatus("stopped")).toBe("已停止");
    expect(formatSipBatchStatus("pending")).toBe("等待自动处理");
    expect(formatSipBatchStatus("applied")).toBe("已自动入账");
    expect(formatSipBatchStatus("skipped")).toBe("已跳过");
    expect(formatSipBatchStatus("reversed")).toBe("已撤回");
    expect(formatSipAmount("1000.50")).toBe("¥1,000.50");
    expect(formatSipDecimal("834.030000")).toBe("834.03");
    expect(formatSipDecimal("0.12345678")).toBe("0.123456…");
    expect(formatSipDecimal("0.000000001")).toBe("0.000000…");
    expect(formatSipFixed("1234.567890123456", 2)).toBe("1,234.57");
    expect(formatSipShares("934.0312345")).toBe("934.03");
    expect(formatSipShares("49770.798926483969")).toBe("49,770.80");
    expect(formatSipShares("1.005")).toBe("1.01");
    expect(formatSipShares("999.999")).toBe("1,000.00");
    expect(formatSipCostPerShare("1.0004219557244208")).toBe("¥1.0004");
    expect(formatSipCostPerShare("1.1835")).toBe("¥1.1835");
    expect(formatSipCostPerShare("999.99995")).toBe("¥1,000.0000");
    expect(formatSipCostPerShare(null)).toBe("—");
    expect(formatSipCostBasis("49791.8")).toBe("¥49,791.80");
    expect(formatSipCostBasis("105")).toBe("¥105.00");
    expect(formatSipCostBasis(null)).toBe("—");
  });

  it("formats dates from server values without timezone conversion", () => {
    expect(formatSipDate("2026-12-25", "2026-12-18")).toBe("12月25日");
    expect(formatSipDate("2027-01-02", "2026-12-18")).toBe("2027年1月2日");
    expect(formatSipDateTime("2026-12-18T22:05:00.000000", "2026-12-18"))
      .toBe("12月18日 22:05");
  });

  it("derives dashboard summaries only from server-provided next and latest fields", () => {
    const first = sipPlanOverview({
      planId: "sp_a",
      nextDate: "2026-12-25",
      latestBatch: {
        effectiveDate: "2026-12-18",
        status: "applied",
        appliedAt: "2026-12-18T22:00:00.000000"
      }
    });
    const second = sipPlanOverview({
      planId: "sp_b",
      status: "active",
      nextDate: "2026-12-21",
      latestBatch: {
        effectiveDate: "2026-12-18",
        status: "skipped",
        appliedAt: null
      }
    });
    expect(nextSipExecution([first, second])?.next.effectiveDate).toBe("2026-12-21");
    expect(latestSipResult([first, second])?.batch.status).toBe("applied");
  });
});
