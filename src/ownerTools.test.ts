import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  OWNER_TOOLS_REQUIRED_TAPS,
  OWNER_TOOLS_STORAGE_KEY,
  ownerToolsEnabled,
  resetOwnerToolsForTest,
  setOwnerToolsEnabled,
  tapOwnerToolsTrigger
} from "./ownerTools";

function tap(times: number) {
  let result: boolean | null = null;
  for (let index = 0; index < times; index += 1) result = tapOwnerToolsTrigger();
  return result;
}

beforeEach(() => {
  vi.useFakeTimers();
  localStorage.clear();
  resetOwnerToolsForTest();
});

afterEach(() => {
  setOwnerToolsEnabled(false);
  resetOwnerToolsForTest();
  vi.useRealTimers();
});

describe("owner tools hidden switch", () => {
  it("stays off until the sixth tap, then persists enabled", () => {
    expect(tap(OWNER_TOOLS_REQUIRED_TAPS - 1)).toBeNull();
    expect(ownerToolsEnabled()).toBe(false);

    expect(tapOwnerToolsTrigger()).toBe(true);
    expect(ownerToolsEnabled()).toBe(true);
    expect(localStorage.getItem(OWNER_TOOLS_STORAGE_KEY)).toBe("1");
  });

  it("toggles back off after another six taps", () => {
    tap(OWNER_TOOLS_REQUIRED_TAPS);
    expect(ownerToolsEnabled()).toBe(true);

    expect(tap(OWNER_TOOLS_REQUIRED_TAPS)).toBe(false);
    expect(ownerToolsEnabled()).toBe(false);
    expect(localStorage.getItem(OWNER_TOOLS_STORAGE_KEY)).toBe("0");
  });

  it("forgets a partial sequence after the tap window", () => {
    tap(OWNER_TOOLS_REQUIRED_TAPS - 1);
    vi.advanceTimersByTime(2001);
    expect(tapOwnerToolsTrigger()).toBeNull();

    expect(tap(OWNER_TOOLS_REQUIRED_TAPS - 1)).toBe(true);
  });

  it("restores the persisted state", () => {
    localStorage.setItem(OWNER_TOOLS_STORAGE_KEY, "1");
    resetOwnerToolsForTest();
    expect(ownerToolsEnabled()).toBe(true);
  });
});
