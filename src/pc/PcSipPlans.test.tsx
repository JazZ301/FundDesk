import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  type BoardView,
  type SipCapability,
  type SipPlanDetailResponse
} from "../api";
import { pcAccountApi, type PcAccount } from "./account";
import { pcPlanApi } from "./planApi";
import {
  readPcPlanDetailCache,
  readPcPlanOverviewCache,
  readPcSelectedPlanId,
  writeLastPcAccount,
  writePcCloudCache,
  writePcPlanBatchCache,
  writePcPlanDetailCache,
  writePcPlanOverviewCache,
  writePcSelectedPlanId
} from "./cache";
import {
  sipBatch,
  sipBatchDetailResponse,
  sipPlanOverview,
  sipSchedule
} from "../test/sipFixtures";
import PcSipWorkspace from "./PcSipWorkspace";

function account(userId = 1, phoneMasked = "138****0001", version = 3): PcAccount {
  return {
    userId,
    phoneMasked,
    status: 1,
    mustChangePassword: false,
    sync: {
      version,
      syncedAt: "2026-12-19T10:00:00",
      dirty: false,
      funds: 2,
      bytes: 2048,
      snapshotCount: 2
    }
  };
}

function board(fundName = "云端成长混合", fundCode = "900001", value = 120): BoardView {
  return {
    rows: [{
      code: fundCode,
      name: fundName,
      kind: "混合型",
      groups: [],
      shares: 100,
      cost: 1.2,
      value,
      estimateFresh: false,
      hasObservation: false
    }],
    summary: {
      value,
      totalCost: 120,
      holdingCount: 1,
      coveredCount: 1,
      costCount: 1,
      profitCount: 1,
      estimatedCount: 0,
      publishedCount: 0,
      missingCount: 0,
      exclusions: [],
      estimateHealth: {
        marketClosure: null,
        afterClose: false,
        trading: false,
        navFailedCount: 0,
        freshCount: 0,
        staleCount: 0,
        failedCount: 0,
        missingCount: 0
      }
    },
    counts: { all: 2, holding: 1, macd: 0, red: 0, snapshots: 0 },
    settings: {
      theme: "system",
      refreshInterval: 10,
      menuBarVisible: true,
      menuBarItems: []
    },
    columns: [],
    visibleColumns: [],
    detailTabs: [],
    dataDir: "",
    updatedAt: "2026-12-19 10:00:00"
  };
}

function workspace(fundName = "云端成长混合", fundCode = "900001", version = 3) {
  return {
    board: board(fundName, fundCode),
    sync: account(1, "138****0001", version).sync
  };
}

function capability(overrides: Partial<SipCapability> = {}): SipCapability {
  return {
    buildEnabled: true,
    entryEnabled: true,
    existingAccess: true,
    ...overrides
  };
}

function setOnline(value: boolean) {
  Object.defineProperty(window.navigator, "onLine", {
    configurable: true,
    value
  });
}

function mockSignedIn(options: {
  account?: PcAccount;
  capability?: SipCapability;
  cloud?: ReturnType<typeof workspace>;
} = {}) {
  const current = options.account ?? account();
  vi.spyOn(pcAccountApi, "session").mockResolvedValue({
    state: "authenticated",
    account: current
  });
  vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(options.capability ?? capability());
  vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(options.cloud ?? workspace());
  vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
  return current;
}

describe("PC SIP-20 plan table and read-only drawer", () => {
  beforeEach(() => {
    setOnline(true);
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    setOnline(true);
    localStorage.clear();
  });

  it("T-UI-P-11/12: renders five server-backed columns without confirmation columns or writes", async () => {
    mockSignedIn();
    const active = sipPlanOverview({ planId: "sp_active", fundCode: "900001", amount: "1000" });
    const stopped = sipPlanOverview({
      planId: "sp_stopped",
      fundCode: "900002",
      status: "stopped",
      amount: "500",
      schedule: sipSchedule({ frequency: "weekly", day: null, weekday: 3 }),
      latestBatch: null
    });
    const plansSpy = vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [active.summary, stopped.summary]
    });
    const planSpy = vi.spyOn(pcPlanApi, "plan").mockResolvedValue(active.detail);
    const batchSpy = vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).getAllByRole("columnheader").map((cell) => cell.textContent))
      .toEqual(["基金", "金额/周期", "下一次自动处理", "最近自动入账", "运行状态"]);
    const rows = within(grid).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(within(grid).getByText("云端成长混合")).toBeInTheDocument();
    expect(within(grid).getByText("900001 · 版本 v1")).toBeInTheDocument();
    expect(within(grid).getByText("¥1,000")).toBeInTheDocument();
    expect(within(grid).getByText("每月18日")).toBeInTheDocument();
    expect(within(grid).getByText("12月25日")).toBeInTheDocument();
    expect(within(grid).getByText("已自动入账")).toBeInTheDocument();
    expect(within(grid).getByText("12月18日 22:00")).toBeInTheDocument();
    expect(within(grid).getByText("运行中")).toBeInTheDocument();
    expect(within(grid).getByText("基金 900002")).toBeInTheDocument();
    expect(within(grid).getByText("¥500")).toBeInTheDocument();
    expect(within(grid).getByText("每周三")).toBeInTheDocument();
    expect(within(grid).getByText("停止后不再执行")).toBeInTheDocument();
    expect(within(grid).getByText("暂无自动结果")).toBeInTheDocument();
    expect(within(grid).getByText("已停止")).toBeInTheDocument();

    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试/)).not.toBeInTheDocument();
    expect(within(grid).queryByRole("columnheader", { name: /确认|操作|重试/ })).not.toBeInTheDocument();
    expect(within(grid).queryAllByRole("button")).toHaveLength(0);
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(plansSpy).toHaveBeenCalledTimes(1);
    expect(planSpy).not.toHaveBeenCalled();
    expect(batchSpy).not.toHaveBeenCalled();
    expect(screen.queryByRole("region", { name: "计划只读详情" })).not.toBeInTheDocument();
  });

  it("T-UI-P-13: filters by server plan status with matched counts and aria-pressed state", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const plans = [
      sipPlanOverview({ planId: "sp_a", fundCode: "900001" }).summary,
      sipPlanOverview({ planId: "sp_b", fundCode: "900002" }).summary,
      sipPlanOverview({ planId: "sp_c", fundCode: "900003", status: "paused" }).summary,
      sipPlanOverview({ planId: "sp_d", fundCode: "900004", status: "stopped" }).summary
    ];
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(sipPlanOverview().detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    const group = screen.getByRole("group", { name: "按运行状态筛选计划" });
    const allButton = within(group).getByRole("button", { name: /全部/ });
    const activeButton = within(group).getByRole("button", { name: /自动运行/ });
    const pausedButton = within(group).getByRole("button", { name: /已暂停/ });
    const stoppedButton = within(group).getByRole("button", { name: /已停止/ });
    expect(allButton).toHaveAttribute("aria-pressed", "true");
    expect(activeButton.textContent).toBe("自动运行2");
    expect(pausedButton.textContent).toBe("已暂停1");
    expect(stoppedButton.textContent).toBe("已停止1");
    expect(within(grid).getAllByRole("row")).toHaveLength(5);

    await user.click(activeButton);
    expect(activeButton).toHaveAttribute("aria-pressed", "true");
    expect(within(grid).getAllByRole("row")).toHaveLength(3);
    expect(within(grid).getAllByText("运行中")).toHaveLength(2);
    expect(within(grid).queryByText("已暂停")).not.toBeInTheDocument();
    expect(within(grid).queryByText("已停止")).not.toBeInTheDocument();

    await user.click(pausedButton);
    expect(within(grid).getAllByRole("row")).toHaveLength(2);
    expect(within(grid).getByText("已暂停")).toBeInTheDocument();
    expect(within(grid).queryByText("运行中")).not.toBeInTheDocument();

    await user.click(stoppedButton);
    expect(within(grid).getAllByRole("row")).toHaveLength(2);
    expect(within(grid).getByText("已停止")).toBeInTheDocument();

    await user.click(allButton);
    expect(within(grid).getAllByRole("row")).toHaveLength(5);
  });

  it("T-UI-P-14: selecting a row opens the read-only drawer with terms, version, status, next run and holding", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const overview = sipPlanOverview({
      planId: "sp_plan_a",
      fundCode: "900001",
      amount: "1000",
      nextDate: "2026-12-25"
    });
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    const planSpy = vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    const batchSpy = vi.spyOn(pcPlanApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({ planId: "sp_plan_a" })
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    const row = within(grid).getAllByRole("row")[1];
    await user.click(row);
    expect(row).toHaveAttribute("aria-selected", "true");

    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(within(drawer).getByRole("heading", { name: "云端成长混合" })).toBeInTheDocument();
    expect(within(drawer).getByText("900001 · 计划 sp_plan_a")).toBeInTheDocument();
    expect(within(drawer).getByText("¥1,000")).toBeInTheDocument();
    expect(within(drawer).getByText("每月18日")).toBeInTheDocument();
    expect(within(drawer).getByText("0.001")).toBeInTheDocument();
    expect(within(drawer).getByText("v1")).toBeInTheDocument();
    expect(within(drawer).getByText("12月25日")).toBeInTheDocument();
    expect(within(drawer).getAllByText("934.03 份").length).toBeGreaterThan(0);
    expect(within(drawer).getAllByText("¥1.1830").length).toBeGreaterThan(0);
    expect(within(drawer).getAllByText("¥1,105.00").length).toBeGreaterThan(0);

    await waitFor(() => expect(planSpy).toHaveBeenCalledWith("sp_plan_a"));
    expect(batchSpy).toHaveBeenCalledWith("sp_plan_a", "2026-12-18");
  });

  it("T-UI-P-15: explains the latest period from plan day to cost/return update with server values", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const overview = sipPlanOverview({ planId: "sp_plan_a", fundCode: "900001" });
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({
        planId: "sp_plan_a",
        batch: sipBatch({ effectiveDate: "2026-12-18", absorbed: true })
      })
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });

    const timeline = await within(drawer).findByRole("list", { name: "最近一期处理时间线" });
    const steps = within(timeline).getAllByRole("listitem");
    expect(steps.map((step) => step.querySelector("b")?.textContent)).toEqual([
      "到计划日",
      "官方净值",
      "自动入账",
      "成本/收益更新"
    ]);
    steps.forEach((step) => {
      expect(within(step).getByText("已完成")).toBeInTheDocument();
    });
    expect(within(timeline).getByText("实际执行日 12月18日")).toBeInTheDocument();
    expect(within(timeline).getByText("采用 12月18日 官方净值")).toBeInTheDocument();
    expect(within(timeline).getByText("官方净值 1.198 · 来源：天天基金")).toBeInTheDocument();
    expect(within(timeline).getByText("自动入账份额 834.03 份")).toBeInTheDocument();
    expect(within(timeline).getByText("计入金额 ¥1,000 · 预计费率 0.001")).toBeInTheDocument();
    expect(within(timeline).getByText("持仓与成本已由云端更新")).toBeInTheDocument();
    expect(within(timeline).getByText("持有份额 934.03 份 · 每份成本 ¥1.1830")).toBeInTheDocument();

    const change = within(drawer).getByRole("table", { name: "最近一期持仓前后变化" });
    expect(within(change).getByText("100.00 份")).toBeInTheDocument();
    expect(within(change).getAllByText("934.03 份")).toHaveLength(1);
    expect(within(change).getByText("¥105.00")).toBeInTheDocument();
    expect(within(change).getByText("¥1,105.00")).toBeInTheDocument();
    expect(
      within(drawer).getByText("该批次已并入手动总持仓底稿，前后数值按当前底稿展示。")
    ).toBeInTheDocument();
    expect(within(drawer).getByText(/自动结果为估算口径/)).toBeInTheDocument();
  });

  it("T-UI-P-15: pending and reversed periods never fabricate NAV, shares or holdings", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const pendingPlan = sipPlanOverview({
      planId: "sp_pending",
      fundCode: "900001",
      latestBatch: { effectiveDate: "2026-12-25", status: "pending", appliedAt: null }
    });
    const pausedPlan = sipPlanOverview({
      planId: "sp_reversed",
      fundCode: "900002",
      status: "paused",
      latestBatch: { effectiveDate: "2026-12-18", status: "reversed", appliedAt: null }
    });
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [pendingPlan.summary, pausedPlan.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockImplementation(async (planId) =>
      planId === "sp_pending" ? pendingPlan.detail : pausedPlan.detail);
    vi.spyOn(pcPlanApi, "batch").mockImplementation(async (planId) =>
      planId === "sp_pending"
        ? sipBatchDetailResponse({
            planId,
            batch: sipBatch({ effectiveDate: "2026-12-25", status: "pending" })
          })
        : sipBatchDetailResponse({
            planId,
            batch: sipBatch({ effectiveDate: "2026-12-18", status: "reversed" })
          }));

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });

    await user.click(within(grid).getAllByRole("row")[1]);
    let drawer = await screen.findByRole("region", { name: "计划只读详情" });
    const pendingTimeline = await within(drawer).findByRole("list", {
      name: "最近一期处理时间线"
    });
    expect(within(pendingTimeline).getByText("等待确认份额，系统会自动处理")).toBeInTheDocument();
    expect(within(pendingTimeline).getAllByText("等待中").length).toBeGreaterThan(0);
    expect(within(pendingTimeline).queryByText(/1\.198/)).not.toBeInTheDocument();
    expect(within(pendingTimeline).queryByText(/834\.03/)).not.toBeInTheDocument();
    expect(within(drawer).queryByRole("table", { name: "最近一期持仓前后变化" }))
      .not.toBeInTheDocument();
    expect(
      within(drawer).getByText("等待确认份额（普通基金 T+1、QDII 通常 T+2），确认后由云端自动完成，无需保持页面打开。")
    ).toBeInTheDocument();

    await user.click(within(grid).getAllByRole("row")[2]);
    drawer = await screen.findByRole("region", { name: "计划只读详情" });
    await waitFor(() => {
      expect(within(drawer).getByText("本期已撤回，不重复计入当前持仓")).toBeInTheDocument();
    });
    expect(within(drawer).getAllByText("已撤回").length).toBeGreaterThan(0);
    expect(within(drawer).getByText("自动入账份额 834.03 份（本期已撤回）")).toBeInTheDocument();
    expect(
      within(drawer).getByText("本期已撤回，保留撤回前记录，不重复计入当前持仓。")
    ).toBeInTheDocument();
  });

  it("T-UI-P-16: the drawer is purely read-only with no inline inputs, write actions or management menu", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const overview = sipPlanOverview();
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });

    expect(drawer.querySelectorAll("input, textarea, select, [contenteditable]")).toHaveLength(0);
    expect(within(drawer).queryByRole("textbox")).not.toBeInTheDocument();
    expect(within(drawer).queryByRole("spinbutton")).not.toBeInTheDocument();
    expect(within(drawer).queryByRole("combobox")).not.toBeInTheDocument();
    expect(within(drawer).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(drawer).getAllByRole("button").map((button) => button.getAttribute("aria-label")))
      .toEqual(["关闭计划详情"]);
    expect(within(drawer).queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    const namedWriteButtons = within(drawer).queryAllByRole("button", {
      name: /暂停|继续|编辑|停止|未扣款|保存|确认|提交|重试|新建|计划管理/
    });
    expect(namedWriteButtons).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(within(drawer).getByText(/请到手机网页版「我的 → 定投计划」操作/)).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /批量确认|全部确认/ })).not.toBeInTheDocument();
  });

  it("T-UI-P-17: supports arrow/enter/escape keyboard navigation with focus restoration", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const plans = [
      sipPlanOverview({ planId: "sp_first", fundCode: "900001" }),
      sipPlanOverview({ planId: "sp_second", fundCode: "900002" }),
      sipPlanOverview({ planId: "sp_third", fundCode: "900003" })
    ];
    const detailById: Record<string, SipPlanDetailResponse> = {};
    plans.forEach((item) => {
      detailById[item.detail.plan.planId] = item.detail;
    });
    const plansSpy = vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: plans.map((item) => item.summary)
    });
    vi.spyOn(pcPlanApi, "plan").mockImplementation(async (planId) => detailById[planId]);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    const rows = within(grid).getAllByRole("row").slice(1);
    expect(rows[0]).toHaveAttribute("tabindex", "0");
    expect(rows[1]).toHaveAttribute("tabindex", "-1");

    await act(async () => {
      rows[0].focus();
    });
    expect(rows[0]).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(rows[1]).toHaveFocus();
    expect(rows[1]).toHaveAttribute("tabindex", "0");

    await user.keyboard("{Enter}");
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(within(drawer).getByRole("heading", { name: "基金 900002" })).toHaveFocus();
    await waitFor(() => expect(pcPlanApi.plan).toHaveBeenCalledWith("sp_second"));

    await user.keyboard("{Escape}");
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "计划只读详情" })).not.toBeInTheDocument());
    expect(rows[1]).toHaveFocus();

    await user.keyboard("{Enter}");
    await screen.findByRole("region", { name: "计划只读详情" });
    await user.click(screen.getByRole("button", { name: "关闭计划详情" }));
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "计划只读详情" })).not.toBeInTheDocument());
    expect(rows[1]).toHaveFocus();

    await user.click(rows[2]);
    await waitFor(() => expect(readPcSelectedPlanId(1)).toBe("sp_third"));
    expect(await screen.findByRole("heading", { name: "基金 900003" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "刷新云端" }));
    await waitFor(() => expect(plansSpy).toHaveBeenCalledTimes(2));
    expect(await screen.findByRole("region", { name: "计划只读详情" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "基金 900003" })).toBeInTheDocument();
    expect(rows[2]).toHaveAttribute("aria-selected", "true");
    expect(readPcSelectedPlanId(1)).toBe("sp_third");
  });

  it("T-UI-P-18: keeps long fund names truncated with full title and five key columns", async () => {
    const longName = "超长基金名称超长基金名称超长基金名称超长基金名称超长基金名称超长基金名称";
    mockSignedIn({ cloud: workspace(longName, "900001") });
    const overview = sipPlanOverview({ planId: "sp_long", fundCode: "900001" });
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    const rows = within(grid).getAllByRole("row");
    expect(rows[1]).toHaveClass("pc-plan-row");
    const nameCell = within(rows[1]).getByTitle(longName);
    expect(nameCell).toHaveClass("pc-plan-fund-name");
    expect(within(grid).getAllByRole("columnheader")).toHaveLength(5);
    expect(rows[1].querySelectorAll("td")).toHaveLength(5);
    expect(within(grid).getByText("12月25日")).toBeInTheDocument();
    expect(within(grid).getByText("运行中")).toBeInTheDocument();
  });

  it("offline reads only the account-scoped plan cache and marks the last successful time", async () => {
    const current = account();
    const overview = sipPlanOverview();
    writeLastPcAccount(current);
    writePcCloudCache(current, workspace(), capability(), 1_766_000_000_000);
    writePcPlanOverviewCache(
      1,
      { asOfDate: "2026-12-18", plans: [overview.summary] },
      1_766_000_100_000
    );
    writePcPlanDetailCache(
      1,
      { asOfDate: "2026-12-18", plan: overview.detail },
      1_766_000_100_000
    );
    writePcPlanBatchCache(
      1,
      { asOfDate: "2026-12-18", batch: sipBatchDetailResponse() },
      1_766_000_100_000
    );
    writePcSelectedPlanId(1, overview.detail.plan.planId);
    setOnline(false);
    const session = vi.spyOn(pcAccountApi, "session");
    const capabilitySpy = vi.spyOn(pcAccountApi, "sipCapability");
    const workspaceSpy = vi.spyOn(pcAccountApi, "cloudWorkspace");
    const plansSpy = vi.spyOn(pcPlanApi, "plans");
    const planSpy = vi.spyOn(pcPlanApi, "plan");
    const batchSpy = vi.spyOn(pcPlanApi, "batch");

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByText(/离线只读缓存 · 最后成功更新/)).toBeInTheDocument();
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).getByText("云端成长混合")).toBeInTheDocument();
    expect(within(grid).getByText("¥1,000")).toBeInTheDocument();
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(within(drawer).getAllByText("934.03 份").length).toBeGreaterThan(0);
    expect(within(drawer).getByText("自动入账份额 834.03 份")).toBeInTheDocument();
    expect(within(drawer).queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(screen.getByText(/当前仅显示账号云端最后成功缓存/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(session).not.toHaveBeenCalled();
    expect(capabilitySpy).not.toHaveBeenCalled();
    expect(workspaceSpy).not.toHaveBeenCalled();
    expect(plansSpy).not.toHaveBeenCalled();
    expect(planSpy).not.toHaveBeenCalled();
    expect(batchSpy).not.toHaveBeenCalled();
  });

  it("401 on the plan overview keeps the snapshot, prompts re-login and never calls logout", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const overview = sipPlanOverview({ amount: "1000" });
    const plansSpy = vi.spyOn(pcPlanApi, "plans")
      .mockResolvedValueOnce({ asOfDate: "2026-12-18", plans: [overview.summary] })
      .mockRejectedValueOnce(new ApiError("登录已过期，请重新登录。", 401, "unauthorized"));
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).getByText("¥1,000")).toBeInTheDocument();
    await user.click(within(grid).getAllByRole("row")[1]);
    expect(await screen.findByRole("region", { name: "计划只读详情" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "刷新云端" }));

    expect(await screen.findByRole("button", { name: "重新登录" })).toBeInTheDocument();
    expect(await screen.findByText(/当前缓存只读，不会自动重试写操作/)).toBeInTheDocument();
    expect(screen.getByRole("grid", { name: "云端定投计划表" })).toBeInTheDocument();
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(plansSpy).toHaveBeenCalledTimes(2);
    expect(pcAccountApi.logout).not.toHaveBeenCalled();
    expect(readPcPlanOverviewCache(1)).not.toBeNull();
  });

  it("overview read failure keeps the last success and retry refreshes the table", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const first = sipPlanOverview({ planId: "sp_first", amount: "1000" });
    const second = sipPlanOverview({ planId: "sp_first", amount: "2000" });
    const plansSpy = vi.spyOn(pcPlanApi, "plans")
      .mockResolvedValueOnce({ asOfDate: "2026-12-18", plans: [first.summary] })
      .mockRejectedValueOnce(new ApiError("服务暂时不可用。", 503, "unavailable"))
      .mockResolvedValueOnce({ asOfDate: "2026-12-18", plans: [second.summary] });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(first.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).getByText("¥1,000")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "刷新云端" }));
    expect(await screen.findByText(/本次计划总览读取失败，继续显示上次成功结果：服务暂时不可用/))
      .toBeInTheDocument();
    expect(within(grid).getByText("¥1,000")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "重新读取" }));
    await waitFor(() => expect(within(grid).getByText("¥2,000")).toBeInTheDocument());
    expect(screen.queryByText(/本次计划总览读取失败/)).not.toBeInTheDocument();
    expect(plansSpy).toHaveBeenCalledTimes(3);
  });

  it("a plan detail 404 is only a read failure and retry recovers without closing the entry", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const overview = sipPlanOverview({ planId: "sp_plan_a" });
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan")
      .mockRejectedValueOnce(new ApiError("计划不存在。", 404, "sip_plan_not_found"))
      .mockResolvedValueOnce(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(await within(drawer).findByText("计划详情读取失败：计划不存在。")).toBeInTheDocument();
    expect(screen.queryByText(/定投计划暂未开放/)).not.toBeInTheDocument();
    expect(screen.getByRole("grid", { name: "云端定投计划表" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.getByText(/定投的注册、创建与管理只在手机网页版提供/)).toBeInTheDocument();

    await user.click(within(drawer).getByRole("button", { name: "重新读取" }));
    expect((await within(drawer).findAllByText("934.03 份")).length).toBeGreaterThan(0);
    expect(within(drawer).queryByText(/计划详情读取失败/)).not.toBeInTheDocument();
  });

  it("a batch detail 404 keeps plan terms and holding while marking the timeline unavailable", async () => {
    const user = userEvent.setup();
    mockSignedIn();
    const overview = sipPlanOverview({ planId: "sp_plan_a" });
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch")
      .mockRejectedValueOnce(new ApiError("批次记录不存在。", 404, "sip_batch_not_found"))
      .mockResolvedValueOnce(sipBatchDetailResponse({ planId: "sp_plan_a" }));

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(
      await within(drawer).findByText(/最近一期计算依据读取失败：批次记录不存在/)
    ).toBeInTheDocument();
    expect(within(drawer).getAllByText("934.03 份").length).toBeGreaterThan(0);
    expect(within(drawer).queryByRole("list", { name: "最近一期处理时间线" }))
      .not.toBeInTheDocument();
    expect(screen.getByRole("grid", { name: "云端定投计划表" })).toBeInTheDocument();
    expect(screen.queryByText(/暂未开放/)).not.toBeInTheDocument();

    await user.click(within(drawer).getByRole("button", { name: "重新读取" }));
    expect(
      await within(drawer).findByRole("list", { name: "最近一期处理时间线" })
    ).toBeInTheDocument();
    expect(within(drawer).queryByText(/最近一期计算依据读取失败/)).not.toBeInTheDocument();
  });

  it("T-UI-P-10 / T-SEC-03: logout and account switch clear plan overview, detail, batch and selection", async () => {
    const user = userEvent.setup();
    const first = account(1, "138****0001");
    const second = account(2, "139****0002", 7);
    const firstPlan = sipPlanOverview({ planId: "sp_account_one" });
    const secondPlan = sipPlanOverview({ planId: "sp_account_two", fundCode: "900002" });
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: first
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
    vi.spyOn(pcAccountApi, "cloudWorkspace")
      .mockResolvedValueOnce(workspace("第一账号基金", "900001", 3))
      .mockResolvedValueOnce(workspace("第二账号基金", "900002", 7));
    vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
    vi.spyOn(pcAccountApi, "login").mockResolvedValue(second);
    vi.spyOn(pcPlanApi, "plans")
      .mockResolvedValueOnce({ asOfDate: "2026-12-18", plans: [firstPlan.summary] })
      .mockResolvedValueOnce({ asOfDate: "2026-12-18", plans: [secondPlan.summary] });
    vi.spyOn(pcPlanApi, "plan").mockImplementation(async (planId) =>
      planId === secondPlan.detail.plan.planId ? secondPlan.detail : firstPlan.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    await user.click(within(grid).getAllByRole("row")[1]);
    await screen.findByRole("region", { name: "计划只读详情" });
    await waitFor(() => expect(readPcPlanDetailCache(1, "sp_account_one")).not.toBeNull());
    expect(readPcSelectedPlanId(1)).toBe("sp_account_one");
    expect(within(grid).getByText("第一账号基金")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "退出登录" }));
    await waitFor(() => expect(pcAccountApi.logout).toHaveBeenCalledOnce());
    expect(await screen.findByText(/云端定投计划继续运行/)).toBeInTheDocument();
    expect(screen.queryByText("第一账号基金")).not.toBeInTheDocument();
    expect(screen.queryByRole("grid", { name: "云端定投计划表" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "计划只读详情" })).not.toBeInTheDocument();
    expect(readPcPlanOverviewCache(1)).toBeNull();
    expect(readPcPlanDetailCache(1, "sp_account_one")).toBeNull();
    expect(readPcSelectedPlanId(1)).toBeNull();
    const leftover = Object.keys(localStorage).filter((key) =>
      key.startsWith("funddesk.pc.plan.v1:1"));
    expect(leftover).toEqual([]);

    await user.click(screen.getByRole("button", { name: "登录移动端账号" }));
    await user.type(screen.getByLabelText("手机号"), "13900139000");
    await user.type(screen.getByLabelText("密码"), "{{SECRET_pl4n20pw}}");
    await user.click(screen.getByRole("button", { name: "登录" }));

    const secondGrid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(secondGrid).getByText("第二账号基金")).toBeInTheDocument();
    expect(screen.queryByText("第一账号基金")).not.toBeInTheDocument();
    expect(screen.queryByText("138****0001")).not.toBeInTheDocument();
    expect(screen.getAllByText("139****0002").length).toBeGreaterThan(0);
    expect(readPcPlanOverviewCache(1)).toBeNull();
    expect(readPcPlanOverviewCache(2)).not.toBeNull();
    expect(readPcSelectedPlanId(1)).toBeNull();
  });

  it("keeps entryEnabled=false + existingAccess=true readable and hides new-plan entry", async () => {
    mockSignedIn({
      capability: capability({ entryEnabled: false, existingAccess: true })
    });
    const overview = sipPlanOverview();
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    expect(await screen.findByRole("grid", { name: "云端定投计划表" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
  });
});
