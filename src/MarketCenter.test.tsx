import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type IndexHistorySeries, type IndexQuote, type IndexTrend, type MarketCenter as MarketCenterData, type NationalTeam as NationalTeamData } from "./api";
import MarketCenter from "./MarketCenter";

vi.mock("./chart", () => ({
  IndexSessionChart: () => <div data-testid="session-chart" />,
  IndexHistoryChart: () => <div data-testid="history-chart" />,
  TrendChart: (props: {
    labels: string[];
    values: number[];
    fill?: boolean;
    baseline?: number;
    valueLabel?: string;
  }) => (
    <div
      data-testid="trend-chart"
      data-fill={String(Boolean(props.fill))}
      data-baseline={props.baseline === undefined ? "" : String(props.baseline)}
      data-value-label={props.valueLabel ?? ""}
      data-last-value={props.values.at(-1) === undefined ? "" : String(props.values.at(-1))}
    />
  ),
  SignedBarChart: (props: {
    labels: string[];
    values: number[];
    tips?: (string | undefined)[];
  }) => (
    <div
      data-testid="signed-bar-chart"
      data-count={props.values.length}
      data-last-value={props.values.at(-1) === undefined ? "" : String(props.values.at(-1))}
      data-last-tip={props.tips?.at(-1) ?? ""}
    />
  )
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

  it("shows quote stats in a compact strip without repeating the index header or price", async () => {
    const main = renderMarket();
    await screen.findByTestId("session-chart");

    const strip = main.querySelector(".index-quote-panel");
    expect(strip).toBeTruthy();
    expect(strip?.querySelector(".index-quote-head")).toBeNull();
    expect(strip?.textContent).toContain("今开");
    expect(strip?.textContent).toContain("3,630.06");
    expect(strip?.textContent).toContain("昨收");
    expect(strip?.textContent).toContain("3,629.10");
    expect(screen.queryByRole("heading", { level: 2 })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /刷新行情/ })).not.toBeInTheDocument();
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

const SWIFT_EPOCH = 978307200;

function swiftAt(hour: number, minute: number) {
  return Math.floor(Date.UTC(2026, 11, 21, hour - 8, minute) / 1000) - SWIFT_EPOCH;
}

function overviewData(): MarketCenterData {
  return {
    breadth: {
      turnover: 1344472000000,
      advancing: 4434,
      flat: 107,
      declining: 751,
      asOf: swiftAt(14, 57),
      source: "东方财富"
    },
    flows: {
      intraday: true,
      source: "东方财富",
      points: [{
        time: swiftAt(14, 59),
        main: 216.05e8,
        huge: 196.45e8,
        large: 19.61e8,
        medium: -208.37e8,
        small: -7.72e8
      }]
    },
    sectors: [],
    errors: []
  };
}

function renderOverview() {
  render(
    <main className="main">
      <MarketCenter
        indexStrip={<div />}
        quotes={[]}
        selectedIndex={null}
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

describe("desktop MarketCenter overview (大盘资金)", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("merges breadth and fund flow into one compact panel with a filled chart", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue(overviewData());
    const main = renderOverview();

    await screen.findByText("13,444.72");
    const panel = main.querySelector(".market-overview-panel");
    expect(panel).toBeTruthy();
    expect(panel?.querySelector(".market-stats")).toBeNull();
    expect(panel?.querySelector(".market-meta-row")).toBeNull();

    const breadth = panel?.querySelector(".market-breadth");
    expect(breadth?.textContent).toContain("沪深两市");
    expect(breadth?.textContent).toContain("13,444.72");
    expect(breadth?.textContent).toContain("4,434");
    expect(breadth?.textContent).toContain("107");
    expect(breadth?.textContent).toContain("751");
    expect(breadth?.textContent).toContain("上涨占比 83.8%");
    expect(breadth?.textContent).toContain("行情 12-21 14:57");
    expect(breadth?.textContent).toContain("东方财富");

    const segments = Array.from(panel?.querySelectorAll<HTMLElement>(".market-breadth-track i") ?? []);
    expect(segments).toHaveLength(3);
    expect(parseFloat(segments[0].style.width)).toBeCloseTo(4434 / 5292 * 100, 1);
    expect(parseFloat(segments[2].style.width)).toBeCloseTo(751 / 5292 * 100, 1);

    const switches = Array.from(panel?.querySelectorAll<HTMLButtonElement>(".market-flow-switch button") ?? []);
    expect(switches).toHaveLength(5);
    expect(switches[0]).toHaveAttribute("aria-pressed", "true");
    expect(switches[0].textContent).toContain("主力");
    expect(switches[0].textContent).toContain("+216.05 亿");
    expect(switches[4].textContent).toContain("小单");
    expect(switches[4].textContent).toContain("−7.72 亿");

    // 合并后整个大盘资金区只保留一个面板级刷新按钮，不再每个子卡片各一个
    expect(panel?.querySelectorAll("button.ghost.small")).toHaveLength(1);

    const chart = screen.getByTestId("trend-chart");
    expect(chart).toHaveAttribute("data-fill", "true");
    expect(chart).toHaveAttribute("data-baseline", "0");
    expect(chart).toHaveAttribute("data-value-label", "净流入(亿)");
    expect(chart).toHaveAttribute("data-last-value", "216.05");
    expect(panel?.textContent).toContain("主力净流入 · 分时 · 12-21 14:59 · 东方财富");
    expect(panel?.textContent).toContain("单位：亿元");
  });

  it("switches the flow caliber and chart series from the compact selector", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue(overviewData());
    const main = renderOverview();

    await screen.findByText("13,444.72");
    const switches = Array.from(main.querySelectorAll<HTMLButtonElement>(".market-flow-switch button"));
    fireEvent.click(switches[1]);

    expect(switches[1]).toHaveAttribute("aria-pressed", "true");
    expect(switches[0]).toHaveAttribute("aria-pressed", "false");
    await waitFor(() => expect(screen.getByTestId("trend-chart")).toHaveAttribute("data-last-value", "196.45"));
    expect(main.querySelector(".market-flow-caption")?.textContent).toContain("超大单净流入");
  });

  it("keeps the last overview data and marks a failed refresh", async () => {
    const spy = vi.spyOn(api, "marketCenter").mockResolvedValue(overviewData());
    renderOverview();

    await screen.findByText("13,444.72");
    spy.mockRejectedValueOnce(new Error("网络错误"));
    fireEvent.click(screen.getByRole("button", { name: "⟳ 刷新" }));

    await waitFor(() =>
      expect(screen.getByText(/刷新失败 · 显示上次数据，获取于/)).toBeInTheDocument()
    );
    expect(screen.getByText("13,444.72")).toBeInTheDocument();
  });

  it("explains a failed fund-flow refresh while keeping the last series", async () => {
    const spy = vi.spyOn(api, "marketCenter").mockResolvedValue(overviewData());
    renderOverview();

    await screen.findByText("13,444.72");
    spy.mockResolvedValueOnce({
      ...overviewData(),
      flows: undefined,
      errors: ["资金流：上游超时"]
    });
    fireEvent.click(screen.getByRole("button", { name: "⟳ 刷新" }));

    await waitFor(() =>
      expect(screen.getByText(/刷新失败 · 显示上次数据/)).toBeInTheDocument()
    );
    expect(screen.getByTestId("trend-chart")).toHaveAttribute("data-last-value", "216.05");
    expect(screen.getByText(/资金流：上游超时/)).toBeInTheDocument();
  });
});

function nationalTeamData(): NationalTeamData {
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
      },
      {
        code: "159919",
        name: "嘉实沪深300ETF",
        index: "沪深300",
        exchange: "sz",
        shares: 2_125_101.66,
        shareDelta: null,
        nav: 4.154,
        netInflow: null,
        fiveDay: null,
        twentyDay: null,
        firstDay: "2026-12-25"
      }
    ],
    sources: ["上海证券交易所 ETF 份额（日度）", "深圳证券交易所 基金列表（最新份额）", "天天基金 历史单位净值"],
    notes: [
      "估算口径：样本 ETF 当日份额变动（万份）× 10,000 × 当日单位净值，合计为净申购估算金额；不代表国家队实际买卖金额。"
    ],
    errors: []
  };
}

describe("desktop MarketCenter national team (国家队)", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("shows estimated net subscription, trend chart and sample table on the 国家队 tab", async () => {
    const marketSpy = vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    const teamSpy = vi.spyOn(api, "nationalTeam").mockResolvedValue(nationalTeamData());
    renderOverview();
    await waitFor(() => expect(marketSpy).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: "国家队" }));

    expect(await screen.findByText("+91.49")).toBeInTheDocument();
    expect(screen.getByText("估算值")).toBeInTheDocument();
    expect(screen.getByText("+562.58")).toBeInTheDocument();
    expect(screen.getByText(/当日参与汇总 15\/23 只样本/)).toBeInTheDocument();
    const chart = screen.getByTestId("signed-bar-chart");
    expect(chart).toHaveAttribute("data-count", "2");
    expect(chart).toHaveAttribute("data-last-value", "91.4902654");
    expect(chart).toHaveAttribute("data-last-tip", "样本 15/23 · 未满样本");
    expect(screen.getByText("华泰柏瑞沪深300ETF")).toBeInTheDocument();
    expect(screen.getByText("+13.68")).toBeInTheDocument();
    expect(screen.getByText("嘉实沪深300ETF")).toBeInTheDocument();
    expect(screen.getByText(/不代表国家队实际买卖金额/)).toBeInTheDocument();
    expect(teamSpy).toHaveBeenCalledWith(false);
    expect(marketSpy.mock.calls.some(([category]) => category === "national")).toBe(false);
  });

  it("forces a refresh from the panel button and keeps the last data on failure", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    const teamSpy = vi.spyOn(api, "nationalTeam").mockResolvedValue(nationalTeamData());
    renderOverview();
    fireEvent.click(screen.getByRole("button", { name: "国家队" }));
    await screen.findByText("+91.49");

    fireEvent.click(screen.getByRole("button", { name: "⟳ 刷新" }));
    await waitFor(() => expect(teamSpy).toHaveBeenLastCalledWith(true));

    teamSpy.mockRejectedValueOnce(new Error("上游超时"));
    fireEvent.click(screen.getByRole("button", { name: "⟳ 刷新" }));
    await waitFor(() => expect(screen.getByText(/刷新失败 · 显示上次数据/)).toBeInTheDocument());
    expect(screen.getByText("+91.49")).toBeInTheDocument();
  });
});

describe("desktop MarketCenter treemap (大盘云图)", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("embeds the 52etf treemap in an iframe without requesting market_center", async () => {
    const marketSpy = vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    renderOverview();
    await waitFor(() => expect(marketSpy).toHaveBeenCalled());
    const callsBefore = marketSpy.mock.calls.length;

    fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));

    const frame = screen.getByTitle("大盘云图 · 52etf.site");
    expect(frame.tagName).toBe("IFRAME");
    expect(frame).toHaveAttribute("src", "https://52etf.site/");
    expect(frame).toHaveAttribute("allowfullscreen");
    expect(screen.getByText(/数据来自 52etf\.site（爱盯盘）/)).toBeInTheDocument();
    expect(screen.getByText(/延迟行情/)).toBeInTheDocument();
    expect(marketSpy.mock.calls.length).toBe(callsBefore);
    expect(marketSpy.mock.calls.some(([category]) => category === "treemap")).toBe(false);
  });

  it("hides the loading hint after load and reloads the iframe from the panel button", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    renderOverview();
    fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));
    const frame = screen.getByTitle("大盘云图 · 52etf.site");
    expect(screen.getByText("正在加载大盘云图…")).toBeInTheDocument();

    fireEvent.load(frame);
    await waitFor(() =>
      expect(screen.queryByText("正在加载大盘云图…")).not.toBeInTheDocument()
    );

    fireEvent.click(screen.getByRole("button", { name: "⟳ 重新加载" }));
    const reloaded = screen.getByTitle("大盘云图 · 52etf.site");
    expect(reloaded).not.toBe(frame);
    expect(screen.getByText("正在加载大盘云图…")).toBeInTheDocument();

    fireEvent.load(reloaded);
    await waitFor(() =>
      expect(screen.queryByText("正在加载大盘云图…")).not.toBeInTheDocument()
    );
  });

  it("reloads the iframe from the topbar refresh button while on the treemap tab", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    const refresh = vi.fn(async () => {});
    render(
      <main className="main">
        <MarketCenter
          indexStrip={<div />}
          quotes={[]}
          selectedIndex={null}
          onSelect={vi.fn()}
          onBack={vi.fn()}
          backLabel="返回行情分类"
          onRefreshIndices={refresh}
          indicesRefreshing={false}
          refreshSeconds={60}
        />
      </main>
    );
    fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));
    const frame = screen.getByTitle("大盘云图 · 52etf.site");

    fireEvent.click(screen.getByRole("button", { name: "刷新本页" }));
    expect(screen.getByTitle("大盘云图 · 52etf.site")).not.toBe(frame);
    expect(refresh).toHaveBeenCalled();
  });

  it("opens 52etf.site in a new browser window from the panel button", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    const openSpy = vi.spyOn(window, "open").mockReturnValue(null);
    renderOverview();
    fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));

    fireEvent.click(screen.getByRole("button", { name: "在新窗口打开 ↗" }));
    await waitFor(() =>
      expect(openSpy).toHaveBeenCalledWith("https://52etf.site/", "_blank", "noopener,noreferrer")
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows a slow-load fallback with an external link after 12 seconds", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    renderOverview();
    await waitFor(() => expect(api.marketCenter).toHaveBeenCalled());
    vi.useFakeTimers();
    try {
      fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));
      expect(screen.queryByText(/加载较慢或站点暂不可用/)).not.toBeInTheDocument();
      act(() => {
        vi.advanceTimersByTime(12000);
      });
      expect(screen.getByText(/加载较慢或站点暂不可用/)).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "在新窗口打开" })).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("gives the treemap the height of the index strip and restores it on other tabs", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    render(
      <main className="main">
        <MarketCenter
          indexStrip={<div data-testid="index-strip" />}
          quotes={[]}
          selectedIndex={null}
          onSelect={vi.fn()}
          onBack={vi.fn()}
          backLabel="返回行情分类"
          onRefreshIndices={vi.fn(async () => {})}
          indicesRefreshing={false}
          refreshSeconds={60}
        />
      </main>
    );
    expect(screen.getByTestId("index-strip")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));
    expect(screen.queryByTestId("index-strip")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "行业板块" }));
    expect(screen.getByTestId("index-strip")).toBeInTheDocument();
  });

  it("renders the embedded page at a 1200px logical width scaled to fit the panel", async () => {
    vi.spyOn(api, "marketCenter").mockResolvedValue({ errors: [] });
    const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get: () => 900
    });
    try {
      renderOverview();
      fireEvent.click(screen.getByRole("button", { name: "大盘云图" }));
      const frame = screen.getByTitle("大盘云图 · 52etf.site");
      expect(frame.style.transform).toBe("scale(0.75)");
      expect(parseFloat(frame.style.width)).toBeCloseTo(133.33, 1);
      expect(parseFloat(frame.style.height)).toBeCloseTo(133.33, 1);
    } finally {
      if (original) Object.defineProperty(HTMLElement.prototype, "clientWidth", original);
      else delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
    }
  });
});
