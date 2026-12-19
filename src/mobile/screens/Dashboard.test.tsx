import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BoardView, FundRow } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import DashboardScreen from "./Dashboard";

function summary(holdingCount: number) {
  return {
    holdingCount,
    coveredCount: holdingCount,
    costCount: holdingCount,
    profitCount: holdingCount,
    estimatedCount: 0,
    publishedCount: 0,
    missingCount: 0,
    exclusions: [],
    estimateHealth: {
      marketClosure: null,
      afterClose: false,
      trading: true,
      navFailedCount: 0,
      freshCount: holdingCount,
      staleCount: 0,
      failedCount: 0,
      missingCount: 0
    }
  };
}

function board(rows: FundRow[]): BoardView {
  return {
    rows,
    summary: summary(rows.length),
    counts: {
      all: rows.length,
      holding: rows.length,
      macd: rows.filter((row) => row.groups.includes("macd")).length,
      red: rows.filter((row) => row.groups.includes("red")).length,
      snapshots: rows.length
    },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["name", "value", "estimateRate"],
    visibleColumns: ["name", "value", "estimateRate"],
    detailTabs: ["estimate", "history", "returns", "holdings", "profile"],
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-12 11:00:00"
  };
}

function renderDashboard(rows: FundRow[] = []) {
  const push = vi.fn();
  const context: MobileContextValue = {
    board: board(rows),
    indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
    asianIndices: [],
    loading: false,
    refreshing: false,
    error: "",
    updateBoard: vi.fn(),
    refresh: vi.fn(async () => {}),
    push,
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
      <DashboardScreen />
    </MobileContext.Provider>
  );
  return { push };
}

describe("DashboardScreen", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
  });

  it("starts an empty board with only the add action instead of empty summary cards", () => {
    const { push } = renderDashboard();

    expect(screen.getByText("从第一只基金开始")).toBeInTheDocument();
    expect(screen.queryByText("持有金额")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "搜索自选" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "表格视图" })).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "看板筛选" })).not.toBeInTheDocument();

    expect(screen.queryByRole("button", { name: "导入备份" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "添加基金" }));
    expect(push).toHaveBeenCalledWith({ kind: "add-fund" });
  });

  it("keeps the summary and hides table actions for an empty filter", () => {
    renderDashboard([{
      code: "000001",
      name: "测试基金",
      kind: "指数型",
      groups: [],
      value: 1000,
      estimateRate: 0.5,
      dayProfit: 5,
      estimateFresh: true,
      hasObservation: false
    }]);

    fireEvent.click(screen.getByRole("button", { name: /红利观察 0/ }));

    expect(screen.getByText("观察组还是空的")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "表格视图" })).not.toBeInTheDocument();
  });

  it("keeps amounts hidden after reopening the dashboard until shown again", () => {
    const rows: FundRow[] = [{
      code: "000001",
      name: "测试基金",
      kind: "指数型",
      groups: [],
      value: 1000,
      estimateRate: 0.5,
      dayProfit: 5,
      estimateFresh: true,
      hasObservation: false
    }];
    renderDashboard(rows);

    fireEvent.click(screen.getByRole("button", { name: "隐藏金额" }));
    expect(screen.getByRole("button", { name: "显示金额" })).toBeInTheDocument();
    expect(screen.getAllByText("••••").length).toBeGreaterThan(0);

    cleanup();
    renderDashboard(rows);

    expect(screen.getByRole("button", { name: "显示金额" })).toBeInTheDocument();
    expect(screen.getAllByText("••••").length).toBeGreaterThan(0);
    expect(localStorage.getItem("funddesk.mobile.hideMoney")).toBe("1");

    fireEvent.click(screen.getByRole("button", { name: "显示金额" }));
    expect(screen.getByText("¥1,000.00")).toBeInTheDocument();
    expect(localStorage.getItem("funddesk.mobile.hideMoney")).toBe("0");

    cleanup();
    renderDashboard(rows);

    expect(screen.getByRole("button", { name: "隐藏金额" })).toBeInTheDocument();
    expect(screen.getByText("¥1,000.00")).toBeInTheDocument();
  });

  it("does not offer temperature card generation for red observation funds", () => {
    renderDashboard([{
      code: "090010",
      name: "红利测试基金",
      kind: "指数型",
      groups: ["red"],
      value: 1000,
      estimateRate: 0.5,
      dayProfit: 5,
      estimateFresh: true,
      hasObservation: true,
      redTotal: 80,
      redLevel: "观察"
    }]);

    fireEvent.click(screen.getByRole("button", { name: "更多操作" }));

    expect(screen.queryByText("生成温度卡")).not.toBeInTheDocument();
    expect(screen.getByText("表格视图与排序")).toBeInTheDocument();
  });

  it("uses red for an expensive red-index score and green for a cheap one", () => {
    renderDashboard([
      {
        code: "090010",
        name: "偏贵红利基金",
        kind: "指数型",
        groups: ["red"],
        value: 1000,
        estimateRate: 0.5,
        dayProfit: 5,
        estimateFresh: true,
        hasObservation: true,
        redTotal: -3,
        redLevel: "减仓"
      },
      {
        code: "090011",
        name: "偏便宜红利基金",
        kind: "指数型",
        groups: ["red"],
        value: 1000,
        estimateRate: 0.5,
        dayProfit: 5,
        estimateFresh: true,
        hasObservation: true,
        redTotal: 3,
        redLevel: "加仓"
      }
    ]);

    fireEvent.click(screen.getByRole("button", { name: /红利观察 2/ }));

    expect(screen.getByText("-3.0")).toHaveClass("up");
    expect(screen.getByText("3.0")).toHaveClass("down");
  });
});
