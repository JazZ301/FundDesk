import { describe, expect, it } from "vitest";
import { defaultDetailTab } from "./detailTab";

const TABS = ["estimate", "history", "returns", "holdings", "profile", "observation", "news"];

describe("defaultDetailTab", () => {
  it("opens observation data for MACD observation funds", () => {
    expect(defaultDetailTab(["macd"], TABS)).toBe("observation");
  });

  it("opens observation data for red dividend funds", () => {
    expect(defaultDetailTab(["red"], TABS)).toBe("observation");
  });

  it("keeps holdings as the default for funds outside observation groups", () => {
    expect(defaultDetailTab([], TABS)).toBe("holdings");
    expect(defaultDetailTab(undefined, TABS)).toBe("holdings");
    expect(defaultDetailTab(["other"], TABS)).toBe("holdings");
  });

  it("falls back safely when the configured tab list has no observation tab", () => {
    expect(defaultDetailTab(["macd"], ["estimate", "holdings"])).toBe("holdings");
    expect(defaultDetailTab(["red"], ["estimate", "history"])).toBe("estimate");
  });
});
