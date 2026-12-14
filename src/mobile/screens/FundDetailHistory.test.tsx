import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView, type FundDetail, type FundRow } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import FundDetailScreen from "./FundDetail";

const chartProps = vi.hoisted(() => ({ line: [] as Record<string, unknown>[] }));

vi.mock("../../chart", () => ({
  EstimateIntradayChart: () => null,
  MacdChart: () => null,
  LineChart: (props: Record<string, unknown>) => {
    chartProps.line.push(props);
    return null;
  }
}));

const SWIFT_EPOCH = 978_307_200;
const navs = [
  { day: "2026-10-20", value: 1.1, source: "测试数据" },
  { day: "2026-11-20", value: 1.15, source: "测试数据" },
  { day: "2026-12-14", value: 1.2, source: "测试数据" }
];
const accumulated = [
  { time: Date.parse("2026-10-20T00:00:00+08:00") / 1000 - SWIFT_EPOCH, value: 1.8 },
  { time: Date.parse("2026-11-20T00:00:00+08:00") / 1000 - SWIFT_EPOCH, value: 1.9 },
  { time: Date.parse("2026-12-14T00:00:00+08:00") / 1000 - SWIFT_EPOCH, value: 2.0 }
];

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

function context(): MobileContextValue {
  const row: FundRow = {
    code: "006327",
    name: "测试基金",
    kind: "指数型",
    groups: [],
    value: 1000,
    estimateRate: 0.5,
    dayProfit: 5,
    estimateFresh: true,
    hasObservation: false
  };
  const board: BoardView = {
    rows: [row],
    summary: summary(1),
    counts: { all: 1, holding: 1, macd: 0, red: 0, snapshots: 0 },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["name", "value"],
    visibleColumns: ["name", "value"],
    detailTabs: ["estimate", "history", "returns", "holdings", "profile"],
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-14 15:00:00"
  };
  return {
    board,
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
}

function detail(): FundDetail {
  return {
    code: "006327",
    name: "测试基金",
    kind: "指数型",
    snapshot: { history: navs },
    history: { navs, accumulated },
    returns: {},
    estimateSeries: [],
    estimateFailed: false,
    stockQuotes: {},
    stockQuoteFailed: false,
    managers: { current: [], tenures: [] },
    errors: []
  };
}

describe("mobile FundDetail history chart", () => {
  beforeEach(() => {
    chartProps.line.length = 0;
    vi.spyOn(api, "fundDetail").mockImplementation(async () => detail());
  });

  it("uses compact period tabs, keeps accumulated values, and formats long ranges by year", async () => {
    render(
      <MobileContext.Provider value={context()}>
        <FundDetailScreen code="006327" />
      </MobileContext.Provider>
    );

    fireEvent.click(await screen.findByRole("tab", { name: "历史净值" }));
    expect(screen.getByRole("tab", { name: "全部" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "1年" })).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("tab", { name: "近1月" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("tab", { name: "1月" }));
    fireEvent.click(screen.getByRole("button", { name: "累计净值" }));
    await waitFor(() => expect(screen.getAllByText("2.0000").length).toBeGreaterThan(0));
    const first = chartProps.line.at(-1);
    expect(first?.points).toHaveLength(2);
    expect((first?.axisLabel as (value: string) => string)("2026-12-14")).toBe("12-14");
    expect(first?.maxTicks).toBe(6);

    fireEvent.click(screen.getByRole("tab", { name: "5年" }));
    await waitFor(() => {
      const latest = chartProps.line.at(-1);
      expect((latest?.axisLabel as (value: string) => string)("2026-12-14")).toBe("2026-12");
      expect(latest?.maxTicks).toBe(4);
    });
  });
});
