import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView, type FundRow } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import { HoldingEditorScreen, TableScreen } from "./Tools";

function fund(
  code: string,
  name: string,
  value: number,
  estimateRate: number,
  dayProfit: number
): FundRow {
  return {
    code,
    name,
    kind: "指数型",
    groups: [],
    value,
    estimateRate,
    dayProfit,
    estimateFresh: true,
    hasObservation: false
  };
}

const rows = [
  fund("000001", "基金甲", 30, -1, 5),
  fund("000002", "基金乙", 10, 2, -3),
  fund("000003", "基金丙", 20, 0.5, 8)
];

function boardView(): BoardView {
  return {
    rows,
    summary: {
      holdingCount: 3,
      coveredCount: 3,
      costCount: 3,
      profitCount: 3,
      estimatedCount: 3,
      publishedCount: 0,
      missingCount: 0,
      exclusions: [],
      estimateHealth: {
        marketClosure: null,
        afterClose: false,
        trading: true,
        navFailedCount: 0,
        freshCount: 3,
        staleCount: 0,
        failedCount: 0,
        missingCount: 0
      }
    },
    counts: { all: 3, holding: 3, macd: 0, red: 0, snapshots: 3 },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["code", "name", "value", "estimateRate", "dayProfit", "profit", "profitRate"],
    visibleColumns: ["code", "name", "value", "estimateRate", "dayProfit", "profit", "profitRate"],
    detailTabs: ["estimate", "history", "returns", "holdings", "profile"],
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-12 11:00:00"
  };
}

function renderTable() {
  const board = boardView();
  const context: MobileContextValue = {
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
  const view = (
    <MobileContext.Provider value={context}>
      <TableScreen />
    </MobileContext.Provider>
  );
  const result = render(view);
  return {
    board,
    context,
    rerenderWith(nextBoard: BoardView) {
      result.rerender(
        <MobileContext.Provider value={{ ...context, board: nextBoard }}>
          <TableScreen />
        </MobileContext.Provider>
      );
    }
  };
}

function renderedFundNames(): string[] {
  return screen.getAllByRole("row")
    .slice(1)
    .map((row) => row.querySelector(".m-table-name b")?.textContent ?? "");
}

function pointerEvent(
  element: HTMLElement,
  type: "pointerdown" | "pointermove" | "pointerup",
  clientY: number
) {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperties(event, {
    clientY: { value: clientY },
    clientX: { value: 10 },
    pointerId: { value: 1 }
  });
  fireEvent(element, event);
}

describe("TableScreen", () => {
  const originalElementFromPoint = document.elementFromPoint;

  beforeEach(() => {
    vi.spyOn(api, "saveVisibleColumns").mockResolvedValue(boardView());
    vi.spyOn(api, "reorderColumns").mockResolvedValue(boardView());
    vi.spyOn(api, "moveFund").mockImplementation(async () => boardView());
  });

  afterEach(() => {
    cleanup();
    document.elementFromPoint = originalElementFromPoint;
  });

  it("starts in manual order and shows drag handles", () => {
    renderTable();
    expect(renderedFundNames()).toEqual(["基金甲", "基金乙", "基金丙"]);
    expect(screen.getByRole("button", { name: "拖动基金甲调整顺序" })).toBeInTheDocument();
  });

  it("refreshes from the header and shows the update time", () => {
    const { context } = renderTable();
    expect(screen.getByText("3 只 · 11:00 更新")).toBeInTheDocument();
    expect(screen.getByText(/前台每 30 秒自动刷新/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "刷新行情" }));
    expect(context.refresh).toHaveBeenCalledTimes(1);
  });

  it("sorts from a header and toggles direction on the second tap", () => {
    renderTable();
    const header = screen.getByRole("button", { name: /持有金额/ });
    fireEvent.click(header);
    expect(renderedFundNames()).toEqual(["基金甲", "基金丙", "基金乙"]);
    expect(screen.queryByRole("button", { name: "拖动基金甲调整顺序" })).not.toBeInTheDocument();

    fireEvent.click(header);
    expect(renderedFundNames()).toEqual(["基金乙", "基金丙", "基金甲"]);
  });

  it("applies a sort from the sheet and closes it", () => {
    const { context } = renderTable();
    fireEvent.click(screen.getByRole("button", { name: /^排序$/ }));
    const dialog = screen.getByRole("dialog", { name: "列与排序" });
    fireEvent.click(within(dialog).getByRole("button", { name: /估算涨跌/ }));
    expect(screen.queryByRole("dialog", { name: "列与排序" })).not.toBeInTheDocument();
    expect(renderedFundNames()).toEqual(["基金乙", "基金丙", "基金甲"]);
    expect(context.toast).toHaveBeenCalledWith("已按估算涨跌从高到低排序");
  });

  it("returns to manual order and restores row drag handles", () => {
    renderTable();
    fireEvent.click(screen.getByRole("button", { name: /^排序$/ }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /估算涨跌/ }));
    expect(renderedFundNames()).toEqual(["基金乙", "基金丙", "基金甲"]);
    fireEvent.click(screen.getByRole("button", { name: /估算涨跌 ↓/ }));
    fireEvent.click(screen.getByRole("button", { name: /添加顺序/ }));
    expect(renderedFundNames()).toEqual(["基金甲", "基金乙", "基金丙"]);
    expect(screen.getByRole("button", { name: "拖动基金甲调整顺序" })).toBeInTheDocument();
  });

  it("saves visibility first and then an exact visible-column order", async () => {
    const { context } = renderTable();
    fireEvent.click(screen.getByRole("button", { name: "列设置" }));
    fireEvent.click(screen.getByRole("button", { name: "恢复推荐顺序" }));
    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));

    await waitFor(() => {
      expect(api.saveVisibleColumns).toHaveBeenCalledWith([
        "name",
        "estimateRate",
        "value",
        "dayProfit",
        "profit",
        "profitRate"
      ]);
      expect(api.reorderColumns).toHaveBeenCalledWith([
        "name",
        "estimateRate",
        "value",
        "dayProfit",
        "profit",
        "profitRate"
      ]);
    });
    const visibilityCall = vi.mocked(api.saveVisibleColumns).mock.invocationCallOrder[0];
    const orderCall = vi.mocked(api.reorderColumns).mock.invocationCallOrder[0];
    expect(visibilityCall).toBeLessThan(orderCall);
    expect(context.updateBoard).toHaveBeenCalled();
  });

  it("reorders columns from the keyboard on the drag handle", () => {
    renderTable();
    fireEvent.click(screen.getByRole("button", { name: "列设置" }));
    fireEvent.keyDown(
      screen.getByRole("button", { name: "拖动估算涨跌调整顺序" }),
      { key: "ArrowUp" }
    );
    const dialog = screen.getByRole("dialog", { name: "列与排序" });
    const labels = [...dialog.querySelectorAll(".m-column-row label span")]
      .map((element) => element.textContent)
      .slice(0, 3);
    expect(labels).toEqual(["基金名称", "估算涨跌", "持有金额"]);
  });

  it("reorders columns by dragging the handle", () => {
    renderTable();
    fireEvent.click(screen.getByRole("button", { name: "列设置" }));
    const target = document.querySelector('[data-column-row="value"]') as HTMLElement;
    target.getBoundingClientRect = () => ({
      x: 0,
      y: 100,
      top: 100,
      right: 300,
      bottom: 150,
      left: 0,
      width: 300,
      height: 50,
      toJSON: () => ({})
    });
    document.elementFromPoint = vi.fn(() => target);
    const grip = screen.getByRole("button", { name: "拖动估算涨跌调整顺序" });
    pointerEvent(grip, "pointerdown", 10);
    pointerEvent(grip, "pointermove", 145);
    pointerEvent(grip, "pointerup", 145);
    const dialog = screen.getByRole("dialog", { name: "列与排序" });
    const labels = [...dialog.querySelectorAll(".m-column-row label span")]
      .map((element) => element.textContent)
      .slice(0, 3);
    expect(labels).toEqual(["基金名称", "持有金额", "估算涨跌"]);
  });

  it("commits a column drag from the pointer-up position", () => {
    renderTable();
    fireEvent.click(screen.getByRole("button", { name: "列设置" }));
    const target = document.querySelector('[data-column-row="value"]') as HTMLElement;
    target.getBoundingClientRect = () => ({
      x: 0,
      y: 100,
      top: 100,
      right: 300,
      bottom: 150,
      left: 0,
      width: 300,
      height: 50,
      toJSON: () => ({})
    });
    document.elementFromPoint = vi.fn(() => target);
    const grip = screen.getByRole("button", { name: "拖动估算涨跌调整顺序" });
    pointerEvent(grip, "pointerdown", 10);
    pointerEvent(grip, "pointerup", 145);
    const dialog = screen.getByRole("dialog", { name: "列与排序" });
    const labels = [...dialog.querySelectorAll(".m-column-row label span")]
      .map((element) => element.textContent)
      .slice(0, 3);
    expect(labels).toEqual(["基金名称", "持有金额", "估算涨跌"]);
  });

  it("keeps an unsaved column draft when a board refresh arrives", () => {
    const { board, rerenderWith } = renderTable();
    fireEvent.click(screen.getByRole("button", { name: "列设置" }));
    fireEvent.keyDown(
      screen.getByRole("button", { name: "拖动估算涨跌调整顺序" }),
      { key: "ArrowUp" }
    );
    rerenderWith({ ...board, columns: [...board.columns], visibleColumns: [...board.visibleColumns] });
    const dialog = screen.getByRole("dialog", { name: "列与排序" });
    const labels = [...dialog.querySelectorAll(".m-column-row label span")]
      .map((element) => element.textContent)
      .slice(0, 3);
    expect(labels).toEqual(["基金名称", "估算涨跌", "持有金额"]);
  });

  it("moves a fund once after a pointer drag", async () => {
    renderTable();
    const sourceRow = document.querySelector('[data-fund-code="000001"]') as HTMLElement;
    const targetRow = document.querySelector('[data-fund-code="000003"]') as HTMLElement;
    targetRow.getBoundingClientRect = () => ({
      x: 0,
      y: 100,
      top: 100,
      right: 300,
      bottom: 150,
      left: 0,
      width: 300,
      height: 50,
      toJSON: () => ({})
    });
    document.elementFromPoint = vi.fn(() => targetRow);

    const grip = within(sourceRow).getByRole("button", { name: "拖动基金甲调整顺序" });
    pointerEvent(grip, "pointerdown", 10);
    pointerEvent(grip, "pointermove", 145);
    pointerEvent(grip, "pointerup", 145);

    await waitFor(() => {
      expect(api.moveFund).toHaveBeenCalledWith(
        "000001",
        "000003",
        true,
        ["000001", "000002", "000003"]
      );
    });
  });

  it("commits a fund drag from the pointer-up position", async () => {
    renderTable();
    const sourceRow = document.querySelector('[data-fund-code="000001"]') as HTMLElement;
    const targetRow = document.querySelector('[data-fund-code="000003"]') as HTMLElement;
    targetRow.getBoundingClientRect = () => ({
      x: 0,
      y: 100,
      top: 100,
      right: 300,
      bottom: 150,
      left: 0,
      width: 300,
      height: 50,
      toJSON: () => ({})
    });
    document.elementFromPoint = vi.fn(() => targetRow);
    const grip = within(sourceRow).getByRole("button", { name: "拖动基金甲调整顺序" });
    pointerEvent(grip, "pointerdown", 10);
    pointerEvent(grip, "pointerup", 145);
    await waitFor(() => {
      expect(api.moveFund).toHaveBeenCalledWith(
        "000001",
        "000003",
        true,
        ["000001", "000002", "000003"]
      );
    });
  });
});

describe("HoldingEditorScreen", () => {
  afterEach(() => {
    cleanup();
  });

  it("prefills holding inputs without binary float noise", () => {
    const noisyRow: FundRow = {
      ...fund("008701", "华夏黄金ETF联接A", 14165.68, -0.29, -904.42),
      shares: 8111.360000000001,
      cost: 1.8579000000000001
    };
    const board = { ...boardView(), rows: [noisyRow] };
    const context: MobileContextValue = {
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
    render(
      <MobileContext.Provider value={context}>
        <HoldingEditorScreen code="008701" />
      </MobileContext.Provider>
    );

    expect(screen.getByDisplayValue("8111.36")).toBeInTheDocument();
    expect(screen.getByDisplayValue("1.8579")).toBeInTheDocument();
  });

  it("shows 2-decimal shares and 4-decimal cost while preserving untouched precision on save", async () => {
    const preciseRow: FundRow = {
      ...fund("005693", "广发中证军工ETF联接C", 46067.85, -2.31, -1087.62),
      shares: 49770.79892648397,
      cost: 1.000421955724421,
      nav: 0.9256
    };
    const board = { ...boardView(), rows: [preciseRow] };
    const updateBoard = vi.fn();
    const back = vi.fn();
    const context: MobileContextValue = {
      board,
      indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
      asianIndices: [],
      loading: false,
      refreshing: false,
      error: "",
      updateBoard,
      refresh: vi.fn(async () => {}),
      push: vi.fn(),
      back,
      selectTab: vi.fn(),
      toast: vi.fn(),
      syncNoticeVersion: 0,
      syncReminderDismissed: false,
      dismissSyncReminder: vi.fn(),
      showSyncReminder: vi.fn(),
      draftRecoveryPending: false,
      openDraftRecovery: vi.fn()
    };
    const setHolding = vi.spyOn(api, "setHolding").mockResolvedValue(board);
    render(
      <MobileContext.Provider value={context}>
        <HoldingEditorScreen code="005693" />
      </MobileContext.Provider>
    );

    expect(screen.getByDisplayValue("49770.8")).toBeInTheDocument();
    expect(screen.getByDisplayValue("1.0004")).toBeInTheDocument();
    fireEvent.change(screen.getByDisplayValue("1.0004"), { target: { value: "1.0005" } });
    fireEvent.click(screen.getByRole("button", { name: "保存持仓" }));
    await waitFor(() =>
      expect(setHolding).toHaveBeenCalledWith("005693", 49770.79892648397, 1.0005)
    );
    setHolding.mockRestore();
  });
});
