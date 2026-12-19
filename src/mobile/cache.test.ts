import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AuthPayload, BoardView } from "../api";
import {
  DRAFT_CLEARED_EVENT,
  cacheScope,
  clearAllMobileCaches,
  clearDraft,
  readDraft,
  readMobileCache,
  readStoredSession,
  writeDraft,
  writeMobileCache,
  writeStoredSession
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

  it("stores the session summary for optimistic startup and clears it with account data", () => {
    const payload: AuthPayload = {
      mustChangePassword: false,
      user: {
        id: 1,
        phoneMasked: "138****0000",
        mustChangePassword: false,
        status: 1,
        createdAt: "2026-12-01T10:00:00",
        lastLoginAt: null,
        lastSyncAt: "2026-12-17T09:30:00"
      },
      sync: {
        version: 4,
        syncedAt: "2026-12-17T09:30:00",
        syncedAtUnix: 1765935000,
        dirty: false,
        funds: 2,
        bytes: 2048,
        snapshotCount: 3
      }
    };
    writeStoredSession(payload);
    expect(readStoredSession()?.user.phoneMasked).toBe("138****0000");
    expect(readStoredSession()?.sync.version).toBe(4);

    writeMobileCache(cacheScope(1), board(), null, 0, 4);
    clearAllMobileCaches();
    expect(readStoredSession()).toBeNull();
    expect(readMobileCache(cacheScope(1))).toBeNull();
  });

  it("ignores malformed or incomplete stored sessions", () => {
    localStorage.setItem("funddesk.mobile.session.v1", "{bad json");
    expect(readStoredSession()).toBeNull();
    localStorage.setItem("funddesk.mobile.session.v1", JSON.stringify({ user: { id: 1 } }));
    expect(readStoredSession()).toBeNull();
  });
});
