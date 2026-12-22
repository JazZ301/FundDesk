import { describe, expect, it } from "vitest";
import {
  AUTO_SYNC_EVENT_GAP_MS,
  AUTO_SYNC_MAX_DAILY_FAILURES,
  AUTO_SYNC_WINDOW_MINUTES,
  autoSyncSlotMinute,
  canRunAutoSync,
  defaultAutoSyncState,
  localDateKey,
  type AutoSyncUiState
} from "./cloudAutoSync";

function at(year: number, month: number, day: number, hour: number, minute: number): number {
  return new Date(year, month - 1, day, hour, minute, 0, 0).getTime();
}

describe("cloudAutoSync schedule", () => {
  it("assigns deterministic jitter slots inside the daily window", () => {
    for (const userId of [1, 2, 42, 999999, 123456789]) {
      const slot = autoSyncSlotMinute(userId);
      expect(slot).toBeGreaterThanOrEqual(0);
      expect(slot).toBeLessThan(AUTO_SYNC_WINDOW_MINUTES);
      expect(autoSyncSlotMinute(userId)).toBe(slot);
    }
    expect(autoSyncSlotMinute(null)).toBe(30);
  });

  it("timer only fires after the per-account target and at most once per day", () => {
    const userId = 42;
    const slot = autoSyncSlotMinute(userId);
    const state: AutoSyncUiState = { ...defaultAutoSyncState(), userId };
    const target = at(2026, 12, 19, 22, slot);
    expect(canRunAutoSync(state, target - 60_000, "timer")).toBe(false);
    expect(canRunAutoSync(state, target, "timer")).toBe(true);
    expect(canRunAutoSync({ ...state, lastAutoDate: "2026-12-19" }, target, "timer")).toBe(false);
    expect(canRunAutoSync({ ...state, lastAutoDate: "2026-12-19" }, at(2026, 12, 20, 22, slot), "timer")).toBe(true);
  });

  it("evening verification runs once after the day already synced earlier", () => {
    const userId = 42;
    const slot = autoSyncSlotMinute(userId);
    const target = at(2026, 12, 19, 22, slot);
    const state: AutoSyncUiState = {
      ...defaultAutoSyncState(),
      userId,
      lastAutoDate: "2026-12-19",
      lastAutoAt: at(2026, 12, 19, 9, 31)
    };
    expect(canRunAutoSync(state, target - 60_000, "timer")).toBe(false);
    expect(canRunAutoSync(state, target, "timer")).toBe(true);
    expect(
      canRunAutoSync({ ...state, lastEveningDate: "2026-12-19" }, target + 60_000, "timer")
    ).toBe(false);
    expect(
      canRunAutoSync({ ...state, lastAutoAt: target + 60_000 }, target + 120_000, "timer")
    ).toBe(false);
    expect(canRunAutoSync(state, at(2026, 12, 20, 22, slot), "timer")).toBe(true);
  });

  it("startup catch-up requires an eight-hour gap and respects same-day sync", () => {
    const last = at(2026, 12, 18, 22, 15);
    const state: AutoSyncUiState = {
      ...defaultAutoSyncState(),
      lastAutoAt: last,
      lastAutoDate: localDateKey(last)
    };
    expect(canRunAutoSync(state, last + 60 * 60 * 1000, "startup")).toBe(false);
    expect(canRunAutoSync(state, last + AUTO_SYNC_EVENT_GAP_MS, "startup")).toBe(true);
    expect(
      canRunAutoSync(
        { ...state, lastAutoDate: "2026-12-19" },
        at(2026, 12, 19, 10, 0),
        "startup"
      )
    ).toBe(false);
  });

  it("manual and login triggers bypass the schedule, reauth/disabled stop auto retries", () => {
    const state: AutoSyncUiState = {
      ...defaultAutoSyncState(),
      status: "reauth",
      userId: 1,
      lastAutoDate: "2026-12-19",
      lastAutoAt: at(2026, 12, 19, 22, 0)
    };
    const now = at(2026, 12, 19, 22, 30);
    expect(canRunAutoSync(state, now, "timer")).toBe(false);
    expect(canRunAutoSync(state, now, "startup")).toBe(false);
    expect(canRunAutoSync(state, now, "manual")).toBe(true);
    expect(canRunAutoSync(state, now, "login")).toBe(true);
    expect(canRunAutoSync({ ...state, status: "disabled" }, now, "timer")).toBe(false);
    expect(canRunAutoSync({ ...state, running: true }, now, "manual")).toBe(false);
  });

  it("backs off failures and caps automatic attempts per day", () => {
    const now = at(2026, 12, 19, 22, 30);
    const failed: AutoSyncUiState = {
      ...defaultAutoSyncState(),
      status: "error",
      failDate: "2026-12-19",
      failureCount: 1,
      nextRetryAt: now + 15 * 60 * 1000
    };
    expect(canRunAutoSync(failed, now + 5 * 60 * 1000, "event")).toBe(false);
    expect(canRunAutoSync(failed, now + 15 * 60 * 1000, "event")).toBe(true);
    expect(
      canRunAutoSync(
        {
          ...failed,
          failureCount: AUTO_SYNC_MAX_DAILY_FAILURES,
          nextRetryAt: now - 1
        },
        now,
        "event"
      )
    ).toBe(false);
    expect(
      canRunAutoSync(
        {
          ...failed,
          failDate: "2026-12-18",
          failureCount: AUTO_SYNC_MAX_DAILY_FAILURES,
          nextRetryAt: now - 1
        },
        now,
        "event"
      )
    ).toBe(true);
  });
});
