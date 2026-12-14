import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type IndexHistorySeries, type IndexQuote, type IndexTrend } from "./api";
import MarketCenter from "./MarketCenter";

vi.mock("./chart", () => ({
  IndexSessionChart: () => <div data-testid="session-chart" />,
  IndexHistoryChart: () => <div data-testid="history-chart" />,
  TrendChart: () => null
}));

const quote: IndexQuote = {
  index: "sh000001",
  value: 3632.59,
  previousClose: 3629.1,
  open: 3630.06,
  high: 3648.41,
  low: 3622.7,
  change: 3.49,
  rate: 0.1,
  timestamp: "2026-12-14 15:00:00"
};

function trend(): IndexTrend {
  return {
    session: {
      time_zone: "Asia/Shanghai",
      time_zone_label: "北京时间",
      windows: [{ start_minute: 570, end_minute: 690 }],
      axis_marks: [{ position: 0, title: "09:30" }]
    },
    source: "腾讯指数",
    points: [{ time: 1, value: 3632.59 }],
    previousClose: 3629.1,
    volumes: []
  };
}

function history(months: number): IndexHistorySeries {
  return {
    source: "腾讯指数",
    interval: months <= 3 ? "day" : months <= 12 ? "week" : "month",
    bars: [
      { day: "2026-12-11", open: 3500, high: 3600, low: 3490, close: 3550, volume: 1000, amount: 10000 },
      { day: "2026-12-14", open: 3550, high: 3650, low: 3540, close: 3600, volume: 1100, amount: 11000 }
    ]
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((next, fail) => {
    resolve = next;
    reject = fail;
  });
  return { promise, resolve, reject };
}

function renderMarket() {
  render(
    <main className="main">
      <MarketCenter
        indexStrip={<div />}
        quotes={[quote]}
        selectedIndex="sh000001"
        onSelect={vi.fn()}
        onBack={vi.fn()}
        backLabel="返回行情分类"
        onRefreshIndices={vi.fn(async () => {})}
        indicesRefreshing={false}
        refreshSeconds={60}
      />
    </main>
  );
  return screen.getByRole("main");
}

function mockScroll(main: HTMLElement, start: { scrollTop: number; clientHeight: number; scrollHeight: number }) {
  let scrollHeight = start.scrollHeight;
  Object.defineProperty(main, "clientHeight", { configurable: true, get: () => start.clientHeight });
  Object.defineProperty(main, "scrollHeight", { configurable: true, get: () => scrollHeight });
  main.scrollTop = start.scrollTop;
  return {
    setScrollHeight: (value: number) => {
      scrollHeight = value;
    }
  };
}

describe("desktop MarketCenter index chart", () => {
  beforeEach(() => {
    vi.spyOn(api, "indexTrend").mockResolvedValue(trend());
  });

  afterEach(() => {
    cleanup();
  });

  it("keeps the displayed chart while another period loads", async () => {
    renderMarket();
    await screen.findByTestId("session-chart");
    const pending = deferred<IndexHistorySeries>();
    vi.spyOn(api, "indexBars").mockReturnValue(pending.promise);

    fireEvent.click(screen.getByRole("button", { name: "近1月" }));

    expect(screen.getByTestId("session-chart")).toBeInTheDocument();
    expect(screen.queryByText("正在获取历史 K 线…")).not.toBeInTheDocument();
    expect(screen.getByText("正在获取…")).toBeInTheDocument();

    await act(async () => {
      pending.resolve(history(1));
      await pending.promise;
    });

    await waitFor(() => expect(screen.getByTestId("history-chart")).toBeInTheDocument());
    expect(screen.queryByTestId("session-chart")).not.toBeInTheDocument();
  });

  it("pins a bottom-scrolled view to the bottom after a period switch", async () => {
    const main = renderMarket();
    const scroll = mockScroll(main, { scrollTop: 500, clientHeight: 500, scrollHeight: 1000 });
    await screen.findByTestId("session-chart");
    const pending = deferred<IndexHistorySeries>();
    vi.spyOn(api, "indexBars").mockReturnValue(pending.promise);

    fireEvent.click(screen.getByRole("button", { name: "近5年" }));
    expect(main.scrollTop).toBe(500);

    scroll.setScrollHeight(1100);
    await act(async () => {
      pending.resolve(history(60));
      await pending.promise;
    });

    await waitFor(() => expect(screen.getByTestId("history-chart")).toBeInTheDocument());
    expect(main.scrollTop).toBe(600);
  });

  it("does not move a view that is not at the bottom", async () => {
    const main = renderMarket();
    const scroll = mockScroll(main, { scrollTop: 120, clientHeight: 500, scrollHeight: 1000 });
    await screen.findByTestId("session-chart");
    const pending = deferred<IndexHistorySeries>();
    vi.spyOn(api, "indexBars").mockReturnValue(pending.promise);

    fireEvent.click(screen.getByRole("button", { name: "近5年" }));
    scroll.setScrollHeight(1100);
    await act(async () => {
      pending.resolve(history(60));
      await pending.promise;
    });

    await waitFor(() => expect(screen.getByTestId("history-chart")).toBeInTheDocument());
    expect(main.scrollTop).toBe(120);
  });

  it("keeps the previous chart and scroll position when loading fails", async () => {
    const main = renderMarket();
    mockScroll(main, { scrollTop: 500, clientHeight: 500, scrollHeight: 1000 });
    await screen.findByTestId("session-chart");
    const pending = deferred<IndexHistorySeries>();
    vi.spyOn(api, "indexBars").mockReturnValue(pending.promise);

    fireEvent.click(screen.getByRole("button", { name: "近5年" }));
    await act(async () => {
      pending.reject(new Error("网络错误"));
      await pending.promise.catch(() => undefined);
    });

    expect(await screen.findByRole("alert")).toHaveTextContent("网络错误");
    expect(screen.getByTestId("session-chart")).toBeInTheDocument();
    expect(main.scrollTop).toBe(500);
  });
});
