import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RedFundsPanel } from "./App";
import type { BoardView, FundRow } from "./api";

function fund(
  code: string,
  name: string,
  level: string,
  score: number,
  value: number,
  profit: number
): FundRow {
  return {
    code,
    name,
    kind: "指数型-股票",
    groups: ["red"],
    shares: 1000,
    value,
    profit,
    profitRate: profit / value * 100,
    estimateRate: 0.42,
    estimateFresh: true,
    hasObservation: true,
    redTotal: score,
    redLevel: level
  };
}

const rows = [
  fund("090010", "大成中证红利指数A", "观察区", -3, 27021, -979),
  fund("022951", "华泰柏瑞中证红利低波ETF联接Y", "定投区", 2, 7200.4, 310.5),
  fund("021399", "广发中证红利ETF联接C", "持有区", 1, 13500, 460)
];

const board = {
  rows,
  columns: ["name", "value", "profit", "estimateRate"],
  visibleColumns: ["name", "value", "profit", "estimateRate"]
} as unknown as BoardView;

function renderPanel(overrides: Partial<Parameters<typeof RedFundsPanel>[0]> = {}) {
  const props: Parameters<typeof RedFundsPanel>[0] = {
    board,
    rows,
    query: "",
    onQuery: vi.fn(),
    sort: null,
    onChooseSort: vi.fn(),
    onSelect: vi.fn(),
    onChanged: vi.fn(),
    onError: vi.fn(),
    onRemoveFund: vi.fn(),
    onSetGroups: vi.fn(),
    onChooseIndex: vi.fn(),
    ...overrides
  };
  render(<RedFundsPanel {...props} />);
  return props;
}

describe("RedFundsPanel", () => {
  afterEach(() => {
    cleanup();
  });

  it("turns valuation buckets into filters and keeps totals in the section header", async () => {
    const user = userEvent.setup();
    renderPanel();

    expect(screen.getByLabelText("组内持有汇总")).toHaveTextContent("¥47,721.40");
    expect(screen.getByRole("button", { name: "定投 1" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "定投 1" }));
    expect(screen.getByText("华泰柏瑞中证红利低波ETF联接Y")).toBeInTheDocument();
    expect(screen.queryByText("大成中证红利指数A")).toBeNull();
    expect(screen.queryByText("广发中证红利ETF联接C")).toBeNull();
  });

  it("links a fund card to its corresponding dividend index", async () => {
    const onChooseIndex = vi.fn();
    const onSelect = vi.fn();
    const user = userEvent.setup();
    renderPanel({ onChooseIndex, onSelect });

    await user.click(screen.getByRole("button", { name: /对应指数 红利低波/ }));
    expect(onChooseIndex).toHaveBeenCalledWith("H30269");
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("keeps search and card actions available", async () => {
    const onQuery = vi.fn();
    const onSetGroups = vi.fn();
    const user = userEvent.setup();
    renderPanel({ onQuery, onSetGroups });

    const search = screen.getByRole("searchbox", { name: "查找红利基金名称或代码" });
    fireEvent.change(search, { target: { value: "红利低波" } });
    expect(onQuery).toHaveBeenCalledWith("红利低波");

    await user.click(screen.getByRole("button", { name: "大成中证红利指数A 的更多操作" }));
    await waitFor(() => expect(screen.getByRole("menu")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "移出红利观察" }));
    expect(onSetGroups).toHaveBeenCalledWith(rows[0], []);
  });
});
