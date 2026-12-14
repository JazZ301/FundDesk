import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api, type RedIndexBoard, type RedIndexValuation } from "./api";
import { RedIndexPanel } from "./RedIndexPanel";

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

describe("RedIndexPanel accordion", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders one temperature record per index instead of a ranking and matrix", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const { container } = render(<RedIndexPanel />);

    await waitFor(() => expect(container.querySelectorAll(".red-index-trigger")).toHaveLength(4));
    expect(container.querySelector(".red-index-ranking")).toBeNull();
    expect(container.querySelector(".red-index-matrix")).toBeNull();
    expect(container.querySelectorAll(".red-index-accordion-body")).toHaveLength(1);
    expect(screen.getByRole("button", { name: /红利低波 H30269/ })).toHaveAttribute("aria-expanded", "true");
  });

  it("expands the chosen index in place without repeating its identity inside the body", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const user = userEvent.setup();
    render(<RedIndexPanel />);

    const trigger = await screen.findByRole("button", { name: /中证红利 000922/ });
    await user.click(trigger);

    expect(trigger).toHaveAttribute("aria-expanded", "true");
    const bodyId = trigger.getAttribute("aria-controls");
    const body = document.getElementById(bodyId ?? "");
    expect(body).not.toBeNull();
    expect(body).toHaveTextContent("8.94");
    expect(body).toHaveTextContent("10年分位 81.2%");
    expect(body).toHaveTextContent("52 周位置");
    expect(body).toHaveTextContent("分位越低越便宜");
    expect(body).toHaveTextContent("股息率越高");
    expect(body).toHaveTextContent("相对债券越有性价比");
    expect(body).toHaveTextContent("40 附近偏冷");
    expect(body).toHaveTextContent("位置越高越接近一年高位");
    expect(within(body as HTMLElement).queryByText("中证红利")).toBeNull();
    expect(body?.querySelector("details.red-index-detail-more")).toHaveAttribute("open");

    const spreadFrame = body?.querySelector<HTMLElement>(".red-index-chart-frame");
    expect(spreadFrame).not.toBeNull();
    vi.spyOn(spreadFrame as HTMLElement, "getBoundingClientRect").mockReturnValue({
      x: 0, y: 0, left: 0, top: 0, right: 280, bottom: 164, width: 280, height: 164,
      toJSON: () => ({})
    } as DOMRect);
    await user.pointer([{ target: spreadFrame as HTMLElement, coords: { x: 270, y: 40 } }]);
    expect(body?.querySelector(".red-index-chart-tooltip")).toHaveTextContent("2026-12-14");
    expect(body?.querySelector(".red-index-chart-tooltip")).toHaveTextContent("9.68pp");

    await user.click(within(body as HTMLElement).getByRole("tab", { name: "周线 RSI" }));
    expect(within(body as HTMLElement).getByRole("tab", { name: "周线 RSI" })).toHaveAttribute("aria-selected", "true");
    expect(body).toHaveTextContent("53.0*");
    expect(body?.querySelectorAll(".red-index-chart-y-label")).toHaveLength(4);
    const rsiFrame = body?.querySelector<HTMLElement>(".red-index-chart-frame");
    expect(rsiFrame).not.toBeNull();
    vi.spyOn(rsiFrame as HTMLElement, "getBoundingClientRect").mockReturnValue({
      x: 0, y: 0, left: 0, top: 0, right: 280, bottom: 164, width: 280, height: 164,
      toJSON: () => ({})
    } as DOMRect);
    await user.pointer([{ target: rsiFrame as HTMLElement, coords: { x: 270, y: 40 } }]);
    expect(body?.querySelector(".red-index-chart-tooltip")).toHaveTextContent("2026-12-14");
    expect(body?.querySelector(".red-index-chart-tooltip")).toHaveTextContent("RSI 53.0");
  });

  it("accepts selection from the linked fund card and reports user changes", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const onSelectCode = vi.fn();
    const user = userEvent.setup();
    render(<RedIndexPanel selectedCode="930955" onSelectCode={onSelectCode} />);

    expect(await screen.findByRole("button", { name: /红利低波100 930955/ })).toHaveAttribute("aria-expanded", "true");
    await user.click(screen.getByRole("button", { name: /红利低波 H30269/ }));
    expect(onSelectCode).toHaveBeenLastCalledWith("H30269");
  });

  it("collapses the open header when its full clickable row is pressed again", async () => {
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
    const onSelectCode = vi.fn();
    const user = userEvent.setup();
    const { rerender } = render(<RedIndexPanel selectedCode="930955" onSelectCode={onSelectCode} />);

    const trigger = await screen.findByRole("button", { name: /红利低波100 930955/ });
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    await user.click(trigger);
    expect(onSelectCode).toHaveBeenLastCalledWith(null);

    rerender(<RedIndexPanel selectedCode={null} onSelectCode={onSelectCode} />);
    expect(screen.getByRole("button", { name: /红利低波100 930955/ })).toHaveAttribute("aria-expanded", "false");
    expect(document.querySelectorAll(".red-index-accordion-body")).toHaveLength(0);

    await user.click(screen.getByRole("button", { name: /红利低波100 930955/ }));
    expect(onSelectCode).toHaveBeenLastCalledWith("930955");
  });
});
