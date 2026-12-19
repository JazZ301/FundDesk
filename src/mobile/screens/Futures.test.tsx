import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type FuturesDetail, type FuturesQuote } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import FuturesScreen, { FuturesDetailScreen } from "./Futures";

vi.mock("../../chart", () => ({
  FuturesIntradayChart: () => <div data-testid="futures-intraday" />,
  LineChart: () => <div data-testid="line-chart" />,
  CandleChart: () => <div data-testid="candle-chart" />,
  MacdChart: () => <div data-testid="macd-chart" />
}));

const quote: FuturesQuote = {
  instrument: "GC",
  title: "纽约黄金",
  kind: "外盘期货",
  price: 2650.5,
  reference: 2640,
  time: 1_765_520_400,
  open: 2642,
  high: 2660,
  low: 2635,
  openInterest: 420_000
};

const detail: FuturesDetail = {
  instrument: "GC",
  title: "纽约黄金",
  quote,
  intraday: {
    reference: 2640,
    points: Array.from({ length: 40 }, (_, index) => ({
      time: 1_765_500_000 + index * 60,
      value: 2645 + index * 0.2
    }))
  },
  daily: Array.from({ length: 30 }, (_, index) => ({
    day: 1_765_000_000 + index * 86_400,
    open: 2630 + index,
    high: 2660 + index,
    close: 2640 + index,
    low: 2620 + index
  })),
  weekly: [],
  monthly: [],
  five: {
    sessions: [{ day: 1_765_500_000, prices: [2641, 2642, 2643, 2644] }],
    isMinuteSeries: true,
    reference: 2640
  },
  errors: []
};

function context(overrides: Partial<MobileContextValue> = {}): MobileContextValue {
  return {
    board: {} as MobileContextValue["board"],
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
    openDraftRecovery: vi.fn(),
    ...overrides
  };
}

describe("mobile FuturesScreen navigation", () => {
  beforeEach(() => {
    vi.spyOn(api, "futuresQuotes").mockResolvedValue([quote]);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("opens the detail as a subpage route instead of a bottom sheet", async () => {
    const push = vi.fn();
    render(
      <MobileContext.Provider value={context({ push })}>
        <FuturesScreen />
      </MobileContext.Provider>
    );

    const row = await screen.findByRole("button", { name: /纽约黄金/ });
    fireEvent.click(row);

    expect(push).toHaveBeenCalledWith({
      kind: "futures",
      symbol: "GC",
      title: "纽约黄金",
      quote
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("mobile FuturesDetailScreen", () => {
  beforeEach(() => {
    vi.spyOn(api, "futuresDetail").mockResolvedValue(detail);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders as a page with back navigation, quote terminal and chart tabs", async () => {
    const back = vi.fn();
    render(
      <MobileContext.Provider value={context({ back })}>
        <FuturesDetailScreen symbol="GC" title="纽约黄金" quote={quote} />
      </MobileContext.Provider>
    );

    expect(screen.getByRole("heading", { name: "纽约黄金" })).toBeInTheDocument();
    expect(screen.getByText("行情快照")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(back).toHaveBeenCalled();

    const tabs = screen.getByRole("tablist", { name: "期货图表周期" });
    expect(tabs.querySelectorAll('[role="tab"]')).toHaveLength(5);

    await waitFor(() => expect(api.futuresDetail).toHaveBeenCalledWith("GC"));
    expect(await screen.findByTestId("futures-intraday")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("tab", { name: "日K" }));
    expect(await screen.findByTestId("candle-chart")).toBeInTheDocument();
    expect(screen.getByText("日K走势")).toBeInTheDocument();
  });

  it("refreshes the detail from the app bar action", async () => {
    render(
      <MobileContext.Provider value={context()}>
        <FuturesDetailScreen symbol="GC" title="纽约黄金" quote={quote} />
      </MobileContext.Provider>
    );

    await waitFor(() => expect(api.futuresDetail).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole("button", { name: "刷新期货详情" }));
    await waitFor(() => expect(api.futuresDetail).toHaveBeenCalledTimes(2));
  });
});