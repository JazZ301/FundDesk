import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api, type RedIndexBoard, type RedIndexValuation } from "./api";
import { RedIndexPanel, orderRedIndices } from "./RedIndexPanel";

function index(
  code: string,
  name: string,
  temperature: number,
  temperatureLabel: string,
  overrides: Partial<RedIndexValuation> = {}
): RedIndexValuation {
  return {
    code,
    name,
    asOf: "20261214",
    historyStart: "20170101",
    tenYearComplete: true,
    close: 2.88,
    changePct: 0.31,
    pe: 8.94,
    pb: 0.88,
    pbPercentile: 45,
    dividendYield: 4.58,
    spread: 9.68,
    bondYield: 1.51,
    pePercentiles: { oneYear: 72, fiveYear: 76, tenYear: 81.2 },
    spreadPercentiles: { oneYear: 42, fiveYear: 39, tenYear: 35.6 },
    ma250Deviation: 4.1,
    pricePosition: 64,
    return52w: 0.31,
    drawdown52w: -3.2,
    high52w: 2.9954,
    low52w: 2.6023,
    temperature,
    temperatureLabel,
    temperatureCoverage: 0.94,
    dividendSource: "中证官方估值表",
    rsi: 53,
    rsiAsOf: "20261214",
    rsiZone: "neutral",
    rsiProvisional: true,
    rsiHistory: [
      { day: "20261201", close: 2.82, rsi: 51, provisional: false },
      { day: "20261214", close: 2.88, rsi: 53, provisional: true }
    ],
    rsiSignals: [],
    history: [
      { day: "20170101", close: 1.2, spread: 8.1 },
      { day: "20261214", close: 2.88, spread: 9.68 }
    ],
    ...overrides
  };
}

const board: RedIndexBoard = {
  asOf: "20261214",
  updatedAt: "2026-12-14 14:30:00",
  bondYield: 1.51,
  source: "测试数据",
  warnings: [],
  indices: [
    index("000922", "中证红利", 58.8, "中性"),
    index("H30269", "红利低波", 68, "偏高", {
      pe: 8.31,
      dividendYield: 4.8,
      spread: 10.53,
      return52w: -1.35
    }),
    index("930955", "红利低波100", 75.1, "偏高", {
      pe: 9.03,
      pb: undefined,
      dividendYield: 4.71,
      spread: 9.57,
      return52w: -0.26
    }),
    index("931446", "东证红利低波", 76.6, "偏高", {
      pe: 9.07,
      pb: undefined,
      dividendYield: 4.31,
      spread: 9.52,
      return52w: -0.37
    })
  ]
};

function tabList(container: HTMLElement): HTMLElement {
  const list = container.querySelector<HTMLElement>(".red-index-tabs");
  if (!list) throw new Error("tab list not rendered");
  return list;
}

function tabNames(container: HTMLElement): string[] {
  return within(tabList(container))
    .getAllByRole("tab")
    .map((tab) => tab.querySelector(".red-index-tab-name")?.textContent ?? "");
}

describe("RedIndexPanel tabs", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("keeps 中证红利 third and sorts the rest by temperature", () => {
    const ordered = orderRedIndices([
      index("931446", "东证红利低波", 76.6, "偏高"),
      index("000922", "中证红利", 58.8, "中性"),
      index("930955", "红利低波100", 75.1, "偏高"),
      index("H30269", "红利低波", 68, "偏高")
    ]);
    expect(ordered.map((item) => item.code)).toEqual(["H30269", "930955", "000922", "931446"]);

    const withMissing = orderRedIndices([
      index("000922", "中证红利", 58.8, "中性"),
      index("H30269", "红利低波", 68, "偏高"),
      index("930955", "红利低波100", 75.1, "偏高"),
      index("931446", "东证红利低波", 76.6, "偏高"),
      index("990001", "温度缺失", undefined as unknown as number, "数据不足")
    ]);
    expect(withMissing.map((item) => item.code)).toEqual(["H30269", "930955", "000922", "931446", "990001"]);
  });

  it("renders one tab per index with name and temperature and opens 红利低波 by default", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const { container } = render(<RedIndexPanel />);

    await waitFor(() => expect(container.querySelectorAll(".red-index-tab")).toHaveLength(4));
    expect(container.querySelector(".red-index-accordion")).toBeNull();
    expect(container.querySelector(".red-index-ranking")).toBeNull();
    expect(container.querySelector(".red-index-matrix")).toBeNull();
    expect(tabNames(container)).toEqual(["红利低波", "红利低波100", "中证红利", "东证红利低波"]);

    const tabs = within(tabList(container)).getAllByRole("tab");
    expect(tabs.map((tab) => tab.querySelector(".red-index-tab-ordinal")?.textContent)).toEqual(["01", "02", "03", "04"]);
    expect(tabs[0]).toHaveTextContent("68.0°");
    expect(tabs[1]).toHaveTextContent("75.1°");
    expect(tabs[2]).toHaveTextContent("58.8°");
    expect(tabs[3]).toHaveTextContent("76.6°");
    expect(tabs[0]).toHaveAttribute("aria-selected", "true");
    expect(tabs[0]).toHaveAttribute("tabindex", "0");
    expect(tabs[1]).toHaveAttribute("aria-selected", "false");
    expect(tabs[1]).toHaveAttribute("tabindex", "-1");
    expect(tabs[2]).toHaveAttribute("aria-controls", "red-index-tabpanel");

    const panel = container.querySelector<HTMLElement>('[role="tabpanel"]#red-index-tabpanel');
    expect(panel).not.toBeNull();
    expect(panel).toHaveAttribute("aria-labelledby", "red-index-tab-H30269");
    expect(panel).toHaveTextContent("红利低波");
    expect(panel).toHaveTextContent("H30269");
  });

  it("renders the full breakdown for the active tab with a collapsed detail section by default", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const { container } = render(<RedIndexPanel />);
    await waitFor(() => expect(container.querySelectorAll(".red-index-tab")).toHaveLength(4));

    const panel = container.querySelector<HTMLElement>("#red-index-tabpanel") as HTMLElement;
    expect(panel.querySelector(".red-index-summary")).toHaveTextContent("温度覆盖 94%");
    expect(panel.querySelector(".red-index-summary-temp")).toHaveTextContent("68.0°");
    expect(panel.querySelector(".red-index-summary-temp")).toHaveTextContent("偏高");
    expect(panel.querySelectorAll(".red-index-gauge-track .seg")).toHaveLength(5);
    expect(panel.querySelectorAll(".red-index-evidence")).toHaveLength(4);
    expect(panel).toHaveTextContent("8.31");
    expect(panel).toHaveTextContent("PB 0.88");
    expect(panel).toHaveTextContent("4.80%");
    expect(panel).toHaveTextContent("10.53pp");
    expect(panel).toHaveTextContent("53.0*");

    const columns = panel.querySelector(".red-index-detail-columns");
    expect(columns?.querySelector(".red-index-price-band")).not.toBeNull();
    expect(columns?.querySelector(".red-index-trend-card")).not.toBeNull();
    expect(columns).toHaveTextContent("52 周位置");
    expect(columns).toHaveTextContent("位置越高越接近一年高位");

    const more = panel.querySelector("details.red-index-detail-more");
    expect(more).not.toBeNull();
    expect(more).not.toHaveAttribute("open");
    expect(more).toHaveTextContent("回测、1 / 5 年分位与数据口径");
  });

  it("switches the whole detail panel when choosing another tab and keeps the tab selected on a second click", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const user = userEvent.setup();
    const { container } = render(<RedIndexPanel />);
    await waitFor(() => expect(container.querySelectorAll(".red-index-tab")).toHaveLength(4));

    const zzTrigger = within(tabList(container)).getByRole("tab", { name: /中证红利\s*000922/ });
    await user.click(zzTrigger);

    expect(zzTrigger).toHaveAttribute("aria-selected", "true");
    const panel = container.querySelector<HTMLElement>("#red-index-tabpanel") as HTMLElement;
    expect(panel).toHaveAttribute("aria-labelledby", "red-index-tab-000922");
    expect(panel.querySelector(".red-index-summary-title strong")).toHaveTextContent("中证红利");
    expect(panel).toHaveTextContent("8.94");
    expect(panel).toHaveTextContent("10年分位 81.2%");
    expect(panel).toHaveTextContent("分位越低越便宜");
    expect(panel).toHaveTextContent("股息率越高");
    expect(panel).toHaveTextContent("相对债券越有性价比");
    expect(panel).toHaveTextContent("40 附近偏冷");
    expect(panel.querySelector("details.red-index-detail-more")).not.toHaveAttribute("open");

    const spreadFrame = panel.querySelector<HTMLElement>(".red-index-chart-frame");
    expect(spreadFrame).not.toBeNull();
    vi.spyOn(spreadFrame as HTMLElement, "getBoundingClientRect").mockReturnValue({
      x: 0, y: 0, left: 0, top: 0, right: 280, bottom: 132, width: 280, height: 132,
      toJSON: () => ({})
    } as DOMRect);
    await user.pointer([{ target: spreadFrame as HTMLElement, coords: { x: 270, y: 40 } }]);
    expect(panel.querySelector(".red-index-chart-tooltip")).toHaveTextContent("2026-12-14");
    expect(panel.querySelector(".red-index-chart-tooltip")).toHaveTextContent("9.68pp");

    await user.click(within(panel).getByRole("tab", { name: "周线 RSI" }));
    expect(within(panel).getByRole("tab", { name: "周线 RSI" })).toHaveAttribute("aria-selected", "true");
    expect(panel).toHaveTextContent("53.0*");
    expect(panel.querySelectorAll(".red-index-chart-y-label")).toHaveLength(4);
    const rsiFrame = panel.querySelector<HTMLElement>(".red-index-chart-frame");
    expect(rsiFrame).not.toBeNull();
    vi.spyOn(rsiFrame as HTMLElement, "getBoundingClientRect").mockReturnValue({
      x: 0, y: 0, left: 0, top: 0, right: 280, bottom: 132, width: 280, height: 132,
      toJSON: () => ({})
    } as DOMRect);
    await user.pointer([{ target: rsiFrame as HTMLElement, coords: { x: 270, y: 40 } }]);
    expect(panel.querySelector(".red-index-chart-tooltip")).toHaveTextContent("2026-12-14");
    expect(panel.querySelector(".red-index-chart-tooltip")).toHaveTextContent("RSI 53.0");

    await user.click(zzTrigger);
    expect(zzTrigger).toHaveAttribute("aria-selected", "true");
    expect(container.querySelector<HTMLElement>("#red-index-tabpanel")).toHaveTextContent("中证红利");
  });

  it("accepts selection from the linked fund card and reports user changes without clearing selection", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const onSelectCode = vi.fn();
    const user = userEvent.setup();
    const { container } = render(<RedIndexPanel selectedCode="930955" onSelectCode={onSelectCode} />);

    const lowVol100 = await screen.findByRole("tab", { name: /红利低波100\s*930955/ });
    expect(lowVol100).toHaveAttribute("aria-selected", "true");
    expect(container.querySelector(".red-index-tabpanel")).toHaveTextContent("红利低波100");

    await user.click(lowVol100);
    expect(onSelectCode).not.toHaveBeenCalled();

    await user.click(screen.getByRole("tab", { name: /红利低波\s*H30269/ }));
    expect(onSelectCode).toHaveBeenLastCalledWith("H30269");
  });

  it("moves between tabs with the arrow, Home and End keys", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const user = userEvent.setup();
    const { container } = render(<RedIndexPanel />);
    await waitFor(() => expect(container.querySelectorAll(".red-index-tab")).toHaveLength(4));

    const tabs = () => within(tabList(container)).getAllByRole("tab");
    tabs()[0].focus();
    await user.keyboard("{ArrowRight}");
    expect(tabs()[1]).toHaveAttribute("aria-selected", "true");
    expect(tabs()[1]).toHaveFocus();
    expect(container.querySelector("#red-index-tabpanel")).toHaveTextContent("红利低波100");

    await user.keyboard("{End}");
    expect(tabs()[3]).toHaveAttribute("aria-selected", "true");
    expect(tabs()[3]).toHaveFocus();
    expect(container.querySelector("#red-index-tabpanel")).toHaveTextContent("东证红利低波");

    await user.keyboard("{ArrowRight}");
    expect(tabs()[0]).toHaveAttribute("aria-selected", "true");

    await user.keyboard("{ArrowLeft}");
    expect(tabs()[3]).toHaveAttribute("aria-selected", "true");

    await user.keyboard("{Home}");
    expect(tabs()[0]).toHaveAttribute("aria-selected", "true");
    expect(tabs()[0]).toHaveFocus();
  });
});