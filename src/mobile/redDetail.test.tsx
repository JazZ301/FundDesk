import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type RedIndexBoard, type RedIndexValuation, type RedValuation } from "../api";
import { clearReadCache } from "./readCache";
import { MobileRedDetail } from "./redDetail";

const valuation: RedValuation = {
  total: -3,
  maximum: 8,
  level: "观察区",
  levelDescription: "估值偏高",
  advice: "估值偏高，保持观察，暂缓加仓。",
  anchors: [
    {
      key: "one_year",
      name: "一年分位锚",
      value: "71.4%",
      score: -1,
      label: "偏高",
      rule: "≤20% +2 · 20–40% +1 · 40–60% 0 · 60–80% −1 · >80% −2"
    },
    {
      key: "drawdown",
      name: "回撤锚",
      value: "-2.1%",
      score: -1,
      label: "接近高点",
      rule: "≤−20% +2 · ≤−10% +1 · ≤−3% 0 · >−3% −1"
    },
    {
      key: "relative",
      name: "相对强弱锚",
      value: "+8.6pp",
      score: -1,
      label: "略强于大盘",
      rule: "近 40 个交易日相对沪深300"
    },
    {
      key: "long",
      name: "长期分位锚",
      value: "55.2%",
      score: 0,
      label: "中性",
      rule: "按可用历史区间计算分位"
    }
  ],
  oneYearPercentile: 71.4,
  oneYearLow: 1.8234,
  oneYearHigh: 2.315,
  oneYearReturn: 6.7,
  fromHigh: -2.1,
  relativeDifference: 8.6,
  relativeLabel: "🟡 黄灯 · 略强于大盘",
  relativeAdvice: "红利阶段性强于大盘，继续观察持续性。"
};

const indexBase: RedIndexValuation = {
  code: "H30269",
  name: "红利低波",
  asOf: "20261212",
  historyStart: "20140101",
  tenYearComplete: true,
  close: 2315.12,
  changePct: 0.52,
  pe: 6.82,
  pb: 0.71,
  pbPercentile: 28,
  dividendYield: 5.12,
  spread: 2.34,
  bondYield: 1.78,
  pePercentiles: { tenYear: 34 },
  spreadPercentiles: { tenYear: 76 },
  ma250Deviation: 3.2,
  ma250Percentile: 64,
  pricePosition: 63,
  pricePositionPercentile: 63,
  return52w: 12.4,
  drawdown52w: -2.1,
  high52w: 2315,
  low52w: 1842,
  temperature: 36.8,
  temperatureLabel: "偏低",
  temperatureCoverage: 0.96,
  pbSource: "官方估值表",
  dividendSource: "官方估值表",
  rsi: 47,
  rsiZone: "neutral",
  history: []
};

const board: RedIndexBoard = {
  asOf: "20261212",
  updatedAt: "2026-12-12 18:00:00",
  bondYield: 1.78,
  source: "测试指数数据",
  warnings: [],
  indices: [
    indexBase,
    {
      ...indexBase,
      code: "000922",
      name: "中证红利",
      temperature: 52,
      temperatureLabel: "中性",
      pe: 7.1,
      pb: 0.8
    }
  ]
};

function renderDetail(value: RedValuation | null = valuation) {
  render(
    <MobileRedDetail
      valuation={value ?? undefined}
      source="测试数据"
      updatedDay="2026-12-12"
      fundName="华泰柏瑞红利低波ETF联接A"
    />
  );
}

describe("MobileRedDetail", () => {
  beforeEach(() => {
    clearReadCache();
    vi.spyOn(api, "redIndexValuation").mockResolvedValue(board);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("shows the conclusion and three position rows first", () => {
    renderDetail();

    expect(screen.getByText(/−3/)).toBeInTheDocument();
    expect(screen.getAllByText("观察区").length).toBeGreaterThan(0);
    expect(screen.getByText("一眼看懂")).toBeInTheDocument();
    expect(screen.getAllByText("71.4%").length).toBeGreaterThan(0);
    expect(screen.getAllByText("+8.6pp").length).toBeGreaterThan(0);
    expect(screen.getByText("四锚摘要")).toBeInTheDocument();
  });

  it("opens the four anchor detail and explains the scoring", async () => {
    const user = userEvent.setup();
    renderDetail();

    await user.click(screen.getByRole("tab", { name: "四锚明细" }));

    expect(screen.getByText("四锚逐个看")).toBeInTheDocument();
    expect(screen.getByText("一年分位锚")).toBeInTheDocument();
    expect(screen.getByText("计分：60–80% → −1")).toBeInTheDocument();
    expect(screen.getByText("55.2%")).toBeInTheDocument();
    expect(screen.getByText("四锚合计")).toBeInTheDocument();
  });

  it("loads index temperature and metrics on demand", async () => {
    const user = userEvent.setup();
    renderDetail();

    expect(api.redIndexValuation).not.toHaveBeenCalled();
    await user.click(screen.getByRole("tab", { name: "指数估值" }));
    expect(await screen.findByText("PE TTM")).toBeInTheDocument();

    expect(screen.getByText("36.8")).toBeInTheDocument();
    expect(screen.getByText("股息率")).toBeInTheDocument();
    expect(screen.getByText("股债利差")).toBeInTheDocument();
    expect(screen.getByText("52 周位置")).toBeInTheDocument();
    expect(screen.getByText("52 周涨幅")).toBeInTheDocument();
    expect(api.redIndexValuation).toHaveBeenCalledTimes(1);
  });

  it("switches indices through the in-app picker instead of a native select", async () => {
    const user = userEvent.setup();
    renderDetail();

    await user.click(screen.getByRole("tab", { name: "指数估值" }));
    await screen.findByText("PE TTM");
    await user.click(screen.getByRole("button", { name: "切换红利指数" }));

    expect(screen.getByRole("dialog", { name: "切换红利指数" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /中证红利/ }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "切换红利指数" })).not.toBeInTheDocument()
    );
    expect(screen.getAllByText("中证红利").length).toBeGreaterThan(0);
  });

  it("keeps the index tab available when valuation is missing", async () => {
    const user = userEvent.setup();
    renderDetail(null);

    expect(screen.getByText(/红利估值锚暂不可用/)).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "指数估值" }));
    expect(await screen.findByText("PE TTM")).toBeInTheDocument();
  });
});
