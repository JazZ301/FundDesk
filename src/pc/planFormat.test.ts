import { describe, expect, it } from "vitest";
import {
  formatSipCostBasis,
  formatSipCostPerShare,
  formatSipFixed,
  formatSipShares
} from "./planFormat";

describe("PC SIP display formatting", () => {
  it("rounds shares to 2 decimals, cost per share to 4 and cost basis to 2", () => {
    expect(formatSipShares("49770.798926483969322900869549")).toBe("49,770.80");
    expect(formatSipCostPerShare("1.0004219557244208835602585708")).toBe("¥1.0004");
    expect(formatSipCostBasis("49791.8")).toBe("¥49,791.80");
    expect(formatSipFixed("999.999", 2)).toBe("1,000.00");
    expect(formatSipCostPerShare("999.99995")).toBe("¥1,000.0000");
    expect(formatSipShares(null)).toBe("—");
    expect(formatSipCostPerShare(null)).toBe("—");
  });
});
