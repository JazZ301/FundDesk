import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView, type FundDetail, type FundRow } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import FundDetailScreen from "./FundDetail";

function summary(count: number) {
  return {
    holdingCount: count,
    coveredCount: count,
    costCount: count,
    profitCount: count,
    estimatedCount: 0,
    publishedCount: 0,
    missingCount: 0,
    exclusions: [],
    estimateHealth: {
      marketClosure: null,
      afterClose: false,
      trading: true,
      navFailedCount: 0,
      freshCount: count,
      staleCount: 0,
      failedCount: 0,
      missingCount: 0
    }
  };
}

function board(row: FundRow): BoardView {
  return {
    rows: [row],
    summary: summary(1),
    counts: {
      all: 1,
      holding: 1,
      macd: row.groups.includes("macd") ? 1 : 0,
      red: row.groups.includes("red") ? 1 : 0,
      snapshots: 1
    },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["name", "value", "estimateRate"],
    visibleColumns: ["name", "value", "estimateRate"],
    detailTabs: ["estimate", "history", "returns", "holdings", "profile", "observation", "news"],
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-13 12:00:00"
  };
}

function detail(code: string): FundDetail {
  return {
    code,
    name: "测试基金",
    kind: "指数型",
    snapshot: { history: [], estimate: undefined },
    history: { navs: [], accumulated: [] },
    returns: {},
    estimateSeries: [],
    estimateFailed: false,
    stockQuotes: {},
    stockQuoteFailed: false,
    observation: {
      updatedDay: "2026-12-12",
      source: "测试数据",
      metrics: []
    },
    theme: "军工",
    errors: []
  } as FundDetail;
}

function renderDetail(groups: string[]) {
  const row: FundRow = {
    code: "000001",
    name: "测试基金",
    kind: "指数型",
    groups,
    value: 1000,
    estimateRate: 0.5,
    dayProfit: 5,
    estimateFresh: true,
    hasObservation: groups.length > 0
  };
  const context: MobileContextValue = {
    board: board(row),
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
      <FundDetailScreen code={row.code} />
    </MobileContext.Provider>
  );
}

describe("mobile FundDetail default tab", () => {
  beforeEach(() => {
    vi.spyOn(api, "fundDetail").mockImplementation(async (code) => detail(code));
  });

  afterEach(() => {
    cleanup();
  });

  it.each(["macd", "red"])("opens observation data for the %s group", async (group) => {
    renderDetail([group]);

    await waitFor(() =>
      expect(screen.getByRole("tab", { name: "观察数据" })).toHaveAttribute("aria-selected", "true")
    );
    expect(
      within(screen.getByRole("tablist", { name: "基金详情标签" })).getAllByRole("tab")
    ).toHaveLength(7);
  });

  it("keeps holdings as the default outside observation groups", async () => {
    renderDetail([]);

    await waitFor(() =>
      expect(screen.getByRole("tab", { name: "持仓明细" })).toHaveAttribute("aria-selected", "true")
    );
  });
});
