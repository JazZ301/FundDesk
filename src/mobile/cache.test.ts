import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BoardView } from "../api";
import {
  DRAFT_CLEARED_EVENT,
  cacheScope,
  clearAllMobileCaches,
  clearDraft,
  readDraft,
  readMobileCache,
  writeDraft,
  writeMobileCache
} from "./cache";

function board(): BoardView {
  return {
    rows: [],
    summary: {
      holdingCount: 0,
      coveredCount: 0,
      costCount: 0,
      profitCount: 0,
      estimatedCount: 0,
      publishedCount: 0,
      missingCount: 0,
      exclusions: [],
      estimateHealth: {
        marketClosure: null,
        afterClose: false,
        trading: true,
        navFailedCount: 0,
        freshCount: 0,
        staleCount: 0,
        failedCount: 0,
        missingCount: 0
      }
    },
    counts: { all: 0, holding: 0, macd: 0, red: 0, snapshots: 0 },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["code", "name"],
    visibleColumns: ["code", "name"],
    detailTabs: ["estimate"],
    dataDir: "<web-root>/fund/users/server-only",
    updatedAt: "2026-12-12 15:00:00"
  };
}

describe("mobile cache", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    localStorage.clear();
    vi.restoreAllMocks();
  });

  it("never persists the server data directory", () => {
    writeMobileCache(cacheScope(1), board(), null, 0, 1);

    const raw = JSON.parse(localStorage.getItem("funddesk.mobile.cache.v2:u:1") ?? "{}");
    expect(raw.board.dataDir).toBe("");
    expect(readMobileCache(cacheScope(1))?.board.dataDir).toBe("");
  });

  it("keeps cached Asian index quotes when a later snapshot has none", () => {
    const quotes = [
      {
        index: "jpN225",
        value: 57_564.61,
        change: -2_249.43,
        rate: -3.76,
        timestamp: "2026-12-11 15:30:00"
      }
    ];

    writeMobileCache(cacheScope(1), board(), null, 0, 1, quotes);
    writeMobileCache(cacheScope(1), board(), null, 0, 2);

    expect(readMobileCache(cacheScope(1))?.asianIndices).toEqual(quotes);
  });

  it("clears all cached boards but keeps drafts", () => {
    writeMobileCache(cacheScope(1), board(), null, 0, 1);
    writeDraft({
      userId: 1,
      savedAt: Date.now(),
      version: 4,
      funds: 0,
      text: "draft"
    });

    clearAllMobileCaches();

    expect(readMobileCache(cacheScope(1))).toBeNull();
    expect(readDraft(1)?.text).toBe("draft");
  });

  it("announces when a draft is cleared", () => {
    const listener = vi.fn();
    window.addEventListener(DRAFT_CLEARED_EVENT, listener);
    writeDraft({
      userId: 1,
      savedAt: Date.now(),
      version: 4,
      funds: 0,
      text: "draft"
    });

    clearDraft(1);

    expect(readDraft(1)).toBeNull();
    expect(listener).toHaveBeenCalledOnce();
    window.removeEventListener(DRAFT_CLEARED_EVENT, listener);
  });
});
