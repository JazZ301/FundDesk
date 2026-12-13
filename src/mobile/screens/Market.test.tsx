import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type AuthPayload, type BoardView, type IndexQuote, type SyncStatus } from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MobileContext, type MobileContextValue } from "../context";
import MarketScreen from "./Market";

function boardView(): BoardView {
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
    dataDir: "",
    updatedAt: "2026-12-12 15:00:00"
  };
}

function authValue(): AuthContextValue {
  const sync: SyncStatus = {
    version: 4,
    syncedAt: "2026-12-12T15:00:00",
    syncedAtUnix: 1_765_520_400,
    dirty: false,
    funds: 2,
    bytes: 2048,
    snapshotCount: 5
  };
  const user = {
    id: 1,
    phoneMasked: "138****0000",
    mustChangePassword: false,
    status: 1,
    createdAt: "2026-12-01 10:00:00",
    lastLoginAt: "2026-12-12 14:00:00",
    lastSyncAt: "2026-12-12 15:00:00"
  };
  const payload: AuthPayload = { user, sync, mustChangePassword: false };
  let busy = false;
  return {
    user,
    sync,
    offline: false,
    syncBusy: busy,
    payload,
    setSyncBusy: (next) => { busy = next; },
    refresh: vi.fn(async () => {}),
    setSync: vi.fn(),
    markDirty: vi.fn(),
    signOut: vi.fn(async () => {})
  };
}

function renderMarket(auth: AuthContextValue | null, asianIndices: IndexQuote[] = []) {
  const context: MobileContextValue = {
    board: boardView(),
    indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
    asianIndices,
    loading: false,
    refreshing: false,
    error: "",
    updateBoard: vi.fn(),
    refresh: vi.fn(async () => {}),
    push: vi.fn(),
    back: vi.fn(),
    selectTab: vi.fn(),
    toast: vi.fn(),
    syncNoticeVersion: 0,
    syncReminderDismissed: false,
    dismissSyncReminder: vi.fn(),
    showSyncReminder: vi.fn(),
    draftRecoveryPending: false,
    openDraftRecovery: vi.fn()
  };
  render(
    <AuthContext.Provider value={auth}>
      <MobileContext.Provider value={context}>
        <MarketScreen />
      </MobileContext.Provider>
    </AuthContext.Provider>
  );
}

describe("MarketScreen data ownership note", () => {
  beforeEach(() => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("describes cloud storage for a signed-in account", () => {
    renderMarket(authValue());

    expect(screen.getByText(/编辑会进入手机号账号的云端工作区/)).toBeInTheDocument();
    expect(screen.queryByText(/持仓数据始终保存在本机/)).not.toBeInTheDocument();
  });

  it("keeps the local wording without an account", () => {
    renderMarket(null);

    expect(screen.getByText(/持仓数据始终保存在本机/)).toBeInTheDocument();
    expect(screen.queryByText(/编辑会进入手机号账号的云端工作区/)).not.toBeInTheDocument();
  });

  it("renders cached Asian indices without a separate request", () => {
    renderMarket(authValue(), [
      { index: "jpN225", value: 57_564.61, change: -2_249.43, rate: -3.76, timestamp: "2026-12-11 15:30:00" },
      { index: "krKS11", value: 5_064.31, change: -286.78, rate: -5.36, timestamp: "2026-12-11 15:30:00" }
    ]);

    expect(screen.getByText("日经225")).toBeInTheDocument();
    expect(screen.getByText("韩国综合指数")).toBeInTheDocument();
  });
});
