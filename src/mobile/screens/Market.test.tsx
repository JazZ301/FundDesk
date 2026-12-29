import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type AuthPayload, type BoardView, type IndexQuote, type NationalTeam, type SyncStatus } from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MobileContext, type MobileContextValue } from "../context";
import MarketScreen from "./Market";

vi.mock("../../chart", () => ({
  IndexSessionChart: () => <div data-testid="session-chart" />,
  IndexHistoryChart: () => <div data-testid="history-chart" />,
  SignedBarChart: (props: { labels: string[]; values: number[] }) => (
    <div
      data-testid="signed-bar-chart"
      data-count={props.values.length}
      data-last-value={props.values.at(-1) === undefined ? "" : String(props.values.at(-1))}
    />
  )
}));

function nationalTeamData(): NationalTeam {
  return {
    asOf: "2026-12-25",
    complete: false,
    pending: false,
    updatedAt: "2026-12-27 17:20:00",
    sampleCount: 23,
    coveredCount: 15,
    latest: { day: "2026-12-25", netInflow: 9_149_026_540, fundCount: 15, complete: false },
    fiveDay: 56_257_514_890,
    twentyDay: 132_494_913_520,
    sixtyDay: 632_583_974_110,
    trend: [
      { day: "2026-12-24", netInflow: 8_086_000_000, fundCount: 15, complete: false },
      { day: "2026-12-25", netInflow: 9_149_026_540, fundCount: 15, complete: false }
    ],
    funds: [
      {
        code: "510300",
        name: "华泰柏瑞沪深300ETF",
        index: "沪深300",
        exchange: "sh",
        shares: 6_814_668.77,
        shareDelta: 34_380,
        nav: 3.9802,
        netInflow: 1_368_392_760,
        fiveDay: 3_000_000_000,
        twentyDay: 5_000_000_000,
        firstDay: "2026-09-28"
      }
    ],
    sources: ["上海证券交易所 ETF 份额（日度）"],
    notes: ["估算口径：样本 ETF 当日份额变动（万份）× 10,000 × 当日单位净值；不代表国家队实际买卖金额。"],
    errors: []
  };
}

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
  return context;
}

describe("MarketScreen data ownership note", () => {
  beforeEach(() => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    vi.spyOn(api, "nationalTeam").mockResolvedValue(nationalTeamData());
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

  it("shows the national team ETF estimate with daily trend bars and top movers", async () => {
    renderMarket(authValue());

    expect(await screen.findByText("国家队 ETF")).toBeInTheDocument();
    expect(await screen.findByText("+91.49 亿")).toBeInTheDocument();
    expect(screen.getByText("估算值")).toBeInTheDocument();
    expect(screen.getByText("+562.58 亿")).toBeInTheDocument();
    expect(screen.getByText(/数据日 12-25 · 样本 15\/23/)).toBeInTheDocument();
    expect(screen.getByText("华泰柏瑞沪深300ETF")).toBeInTheDocument();
    expect(screen.getByText("+13.68 亿")).toBeInTheDocument();
    const chart = screen.getByTestId("signed-bar-chart");
    expect(chart).toHaveAttribute("data-count", "2");
    expect(chart).toHaveAttribute("data-last-value", "91.4902654");
    expect(screen.getByText(/不代表国家队实际买卖金额/)).toBeInTheDocument();
  });
});

describe("MarketScreen treemap entry (大盘云图)", () => {
  beforeEach(() => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    vi.spyOn(api, "nationalTeam").mockResolvedValue(nationalTeamData());
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("shows the 大盘云图 entry between the national team card and the sector tabs", async () => {
    renderMarket(authValue());
    expect(await screen.findByText("国家队 ETF")).toBeInTheDocument();

    const entry = screen.getByRole("button", { name: /大盘云图/ });
    expect(entry).toHaveTextContent("A 股热力图 · 52etf.site");
    expect(entry).toHaveTextContent("面积=流通市值 · 红涨绿跌 · 延迟行情");
    const team = screen.getByText("国家队 ETF");
    expect(team.compareDocumentPosition(entry) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const tabs = screen.getByText("概览");
    expect(entry.compareDocumentPosition(tabs) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("opens the treemap route when the entry card is tapped", async () => {
    const context = renderMarket(authValue());
    const entry = await screen.findByRole("button", { name: /大盘云图/ });

    fireEvent.click(entry);

    expect(context.push).toHaveBeenCalledWith({ kind: "treemap" });
  });
});
