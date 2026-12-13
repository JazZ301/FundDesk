import { describe, expect, it } from "vitest";
import { formatMoney, formatSigned } from "./api";

describe("money formatting", () => {
  it("groups integer digits without changing precision", () => {
    expect(formatMoney(1234567.8)).toBe("1,234,567.80");
    expect(formatMoney(999)).toBe("999.00");
    expect(formatMoney(-1234.5)).toBe("-1,234.50");
    expect(formatMoney(1234.5, 0)).toBe("1,235");
  });

  it("groups signed values after the sign", () => {
    expect(formatSigned(1234567.8)).toBe("+1,234,567.80");
    expect(formatSigned(-1234567.8)).toBe("−1,234,567.80");
  });
});
