import { describe, expect, it } from "vitest";
import { indexForFund } from "./redIndexMatch";

describe("indexForFund", () => {
  it("matches the four supported dividend indices", () => {
    expect(indexForFund("中证红利ETF联接A")).toBe("000922");
    expect(indexForFund("华泰柏瑞红利低波ETF联接A")).toBe("H30269");
    expect(indexForFund("红利低波100指数基金")).toBe("930955");
    expect(indexForFund("东证红利低波ETF")).toBe("931446");
  });

  it("returns undefined for a non-dividend fund", () => {
    expect(indexForFund("中证军工ETF联接C")).toBeUndefined();
  });
});
