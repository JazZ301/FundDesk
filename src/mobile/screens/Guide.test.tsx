import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BoardView } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import { GuideScreen } from "./DataPages";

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

function renderGuide() {
  const context: MobileContextValue = {
    board: boardView(),
    indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
    asianIndices: [],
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
    <MobileContext.Provider value={context}>
      <GuideScreen />
    </MobileContext.Provider>
  );
}

describe("GuideScreen web copy", () => {
  afterEach(() => {
    cleanup();
  });

  it("uses web wording and does not describe the Android flow", () => {
    renderGuide();

    expect(screen.getByText("六步了解网页版")).toBeInTheDocument();
    expect(screen.getByText("云端恢复")).toBeInTheDocument();
    expect(screen.getByText("同步到云端")).toBeInTheDocument();
    expect(screen.getByText(/点击云端版本先预览，确认后才恢复/)).toBeInTheDocument();
    expect(screen.getByText(/点击「同步到云端」才写入账号/)).toBeInTheDocument();
    expect(screen.getByText(/移动端不提供导入导出/)).toBeInTheDocument();
    expect(screen.queryByText(/FundDesk Android/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Android 选择文件恢复/)).not.toBeInTheDocument();
  });
});
