import { describe, expect, it } from "vitest";
import {
  describeSipFeeLookup,
  lookupSipFeeFundCode,
  type SipFeeLookupState
} from "./sipFee";

function ready(overrides: Partial<Extract<SipFeeLookupState, { status: "ready" }>["fee"]> = {}): SipFeeLookupState {
  return {
    status: "ready",
    code: "008163",
    fee: {
      code: "008163",
      purchaseFee: "0.12%",
      originalFee: "1.20%",
      feeRate: "0.0012",
      feeSource: "purchase",
      ...overrides
    }
  };
}

describe("lookupSipFeeFundCode", () => {
  it("accepts only trimmed 6-digit fund codes", () => {
    expect(lookupSipFeeFundCode(" 008163 ")).toBe("008163");
    expect(lookupSipFeeFundCode("00816")).toBeNull();
    expect(lookupSipFeeFundCode("0081630")).toBeNull();
    expect(lookupSipFeeFundCode("00816a")).toBeNull();
    expect(lookupSipFeeFundCode("")).toBeNull();
  });
});

describe("describeSipFeeLookup", () => {
  it("stays silent before a fund code triggers a lookup", () => {
    expect(describeSipFeeLookup({ status: "idle" }, "")).toBeNull();
  });

  it("reports loading, failure and empty public fee without blocking input", () => {
    expect(describeSipFeeLookup({ status: "loading", code: "008163" }, ""))
      .toEqual({ tone: "loading", text: "正在读取公开申购费率…" });
    expect(describeSipFeeLookup({ status: "error", code: "008163" }, ""))
      .toEqual({
        tone: "unavailable",
        text: "公开申购费率读取失败，可手动填写或留空按 0。"
      });
    expect(describeSipFeeLookup(ready({ feeRate: undefined, feeSource: undefined }), ""))
      .toEqual({
        tone: "unavailable",
        text: "暂未取得公开申购费率，可手动填写或留空按 0。"
      });
  });

  it("explains the discounted purchase fee when it was auto-filled", () => {
    const hint = describeSipFeeLookup(ready(), "0.0012");
    expect(hint).toEqual({
      tone: "filled",
      text: "已按公开优惠申购费率预填 0.0012（0.12%，原费率 1.20%），可按实际平台修改。"
    });
  });

  it("explains the original fund-company fee fallback when discounted fee is missing", () => {
    const hint = describeSipFeeLookup(
      ready({
        purchaseFee: undefined,
        originalFee: "1.20%",
        feeRate: "0.012",
        feeSource: "original"
      }),
      "0.012"
    );
    expect(hint).toEqual({
      tone: "filled",
      text: "已按基金公司原申购费率预填 0.012（1.20%），可按实际平台修改。"
    });
  });

  it("omits the original fee note when both fees are the same", () => {
    const hint = describeSipFeeLookup(
      ready({ purchaseFee: "1.20%", originalFee: "1.20%", feeRate: "0.012" }),
      "0.012"
    );
    expect(hint?.text).toBe("已按公开优惠申购费率预填 0.012（1.20%），可按实际平台修改。");
  });

  it("shows the reference rate after the user edits or clears the field", () => {
    expect(describeSipFeeLookup(ready(), "0.0015")).toEqual({
      tone: "unavailable",
      text: "未使用公开费率：公开优惠申购费率 0.12% 对应 0.0012，原费率 1.20%，可按需改回。"
    });
    expect(describeSipFeeLookup(ready(), "")).toEqual({
      tone: "unavailable",
      text: "未使用公开费率：公开优惠申购费率 0.12% 对应 0.0012，原费率 1.20%，可按需改回。"
    });
    expect(describeSipFeeLookup(
      ready({ purchaseFee: undefined, originalFee: "1.20%", feeRate: "0.012", feeSource: "original" }),
      "0.0015"
    )?.text).toBe("未使用公开费率：基金公司原申购费率 1.20% 对应 0.012，可按需改回。");
  });

  it("supports zero-fee funds", () => {
    const hint = describeSipFeeLookup(
      ready({ purchaseFee: "0.00%", originalFee: "0.00%", feeRate: "0" }),
      "0"
    );
    expect(hint?.tone).toBe("filled");
    expect(hint?.text).toContain("预填 0（0.00%）");
  });
});