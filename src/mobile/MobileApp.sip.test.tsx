import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, sipApi, type FundDetail } from "../api";
import { AuthContext } from "./auth";
import MobileApp from "./MobileApp";
import { testAuth, testBoard } from "../test/sipTestRender";
import {
  DEFAULT_SIP_CAPABILITY,
  sipBatch,
  sipBatchDetailResponse,
  sipBatchesResponse,
  sipHolding,
  sipPlanOverview
} from "../test/sipFixtures";

function mockAppBoot() {
  const board = testBoard();
  vi.spyOn(api, "bootstrap").mockResolvedValue({
    board,
    platform: "web",
    trayMode: ""
  });
  vi.spyOn(api, "refreshBoard").mockResolvedValue(board);
  vi.spyOn(api, "indices").mockResolvedValue({
    quotes: [],
    checkedAt: null,
    failed: false,
    incomplete: false
  });
  vi.spyOn(api, "asianIndices").mockResolvedValue([]);
  return board;
}

function mockFundDetail() {
  return {
    code: "900001",
    name: "示例成长混合A",
    kind: "混合型",
    snapshot: { history: [] },
    history: { navs: [], accumulated: [] },
    returns: {},
    estimateSeries: [],
    estimateFailed: false,
    stockQuotes: {},
    stockQuoteFailed: false,
    observation: { updatedDay: "2026-12-18", source: "测试数据", metrics: [] },
    theme: "测试",
    errors: []
  } as unknown as FundDetail;
}

function mockSipReads() {
  vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
  vi.spyOn(sipApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });
  vi.spyOn(sipApi, "preview").mockResolvedValue({
    asOfDate: "2026-12-18",
    nextExecution: null
  });
  vi.spyOn(api, "fundFeeRate").mockImplementation(async (code: string) => ({ code }));
}

describe("MobileApp SIP route", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("opens the SIP overview from 我的 without adding a fifth bottom tab", async () => {
    mockAppBoot();
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: false
    });

    render(
      <AuthContext.Provider value={testAuth(1)}>
        <MobileApp />
      </AuthContext.Provider>
    );

    await screen.findByRole("navigation", { name: "主要导航" });
    fireEvent.click(screen.getByRole("button", { name: "我的" }));
    expect(await screen.findByRole("heading", { name: "我的" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("当前账号暂未开放")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: /定投计划/ }));

    expect(await screen.findByRole("heading", { name: "定投计划" })).toBeInTheDocument();
    expect(await screen.findByText("定投计划暂未开放")).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "主要导航" })).not.toBeInTheDocument();
  });

  it("opens creation from 我的/定投计划 with an empty fund selector and returns to the overview", async () => {
    mockAppBoot();
    mockSipReads();

    render(
      <AuthContext.Provider value={testAuth(1)}>
        <MobileApp />
      </AuthContext.Provider>
    );

    await screen.findByRole("navigation", { name: "主要导航" });
    fireEvent.click(screen.getByRole("button", { name: "我的" }));
    fireEvent.click(await screen.findByRole("button", { name: /定投计划/ }));
    expect(await screen.findByRole("heading", { name: "定投计划" })).toBeInTheDocument();
    fireEvent.click(await screen.findByRole("button", { name: "开启全自动定投" }));

    expect(await screen.findByRole("heading", { name: "新建定投计划" })).toBeInTheDocument();
    expect(await screen.findByLabelText("基金代码")).toHaveValue("");
    expect(screen.queryByRole("navigation", { name: "主要导航" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByRole("heading", { name: "定投计划" })).toBeInTheDocument();
  });

  it("opens creation from fund detail with the fund prefilled", async () => {
    mockAppBoot();
    mockSipReads();
    vi.spyOn(api, "fundDetail").mockImplementation(async () => mockFundDetail());

    render(
      <AuthContext.Provider value={testAuth(1)}>
        <MobileApp />
      </AuthContext.Provider>
    );

    await screen.findByRole("navigation", { name: "主要导航" });
    fireEvent.click(screen.getByText("示例成长混合A"));
    const entry = await screen.findByRole("button", { name: /开启全自动定投/ });
    fireEvent.click(entry);

    expect(await screen.findByRole("heading", { name: "新建定投计划" })).toBeInTheDocument();
    expect(await screen.findByLabelText("基金代码")).toHaveValue("900001");
    expect(await screen.findByText("已选基金：示例成长混合A（900001）")).toBeInTheDocument();
  });

  it("opens plan detail and batch basis, keeps the back stack and restores overview scroll", async () => {
    mockAppBoot();
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [sipBatch()] })
    );
    vi.spyOn(sipApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    render(
      <AuthContext.Provider value={testAuth(1)}>
        <MobileApp />
      </AuthContext.Provider>
    );

    await screen.findByRole("navigation", { name: "主要导航" });
    fireEvent.click(screen.getByRole("button", { name: "我的" }));
    fireEvent.click(await screen.findByRole("button", { name: /定投计划/ }));
    const card = await screen.findByRole("article", { name: "示例成长混合A定投计划" });
    const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
    expect(scroller).not.toBeNull();
    scroller!.scrollTop = 240;

    fireEvent.click(within(card).getByRole("button", { name: "查看计算依据与运行记录" }));
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    const batchRow = await screen.findByRole("button", { name: "查看 12月18日 期计算依据" });
    expect(screen.queryByRole("navigation", { name: "主要导航" })).not.toBeInTheDocument();

    fireEvent.click(batchRow);
    expect(await screen.findByRole("heading", { name: "计算依据" })).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "持仓前后变化" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByRole("heading", { name: "定投计划" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "主要导航" })).not.toBeInTheDocument();
    await waitFor(() => {
      const restored = document.querySelector<HTMLElement>(".m-route .m-scroll");
      expect(restored?.scrollTop).toBe(240);
    });
  });

  it("manages from the low-frequency menus and restores plan and overview scroll after returning", async () => {
    mockAppBoot();
    const planId = "sp_0123456789abcdef01234567";
    let currentOverview = sipPlanOverview();
    let currentBatch = sipBatch();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockImplementation(async () => ({
      asOfDate: "2026-12-18",
      plans: [currentOverview.summary]
    }));
    vi.spyOn(sipApi, "plan").mockImplementation(async () => currentOverview.detail);
    vi.spyOn(sipApi, "batches").mockImplementation(async () =>
      sipBatchesResponse({ batches: [currentBatch] })
    );
    vi.spyOn(sipApi, "batch").mockImplementation(async () =>
      sipBatchDetailResponse({ batch: currentBatch })
    );
    const pauseSpy = vi.spyOn(sipApi, "pausePlan").mockImplementation(async () => {
      const plan = {
        ...currentOverview.detail.plan,
        status: "paused" as const,
        revision: 2
      };
      currentOverview = {
        summary: { ...currentOverview.summary, ...plan },
        detail: { ...currentOverview.detail, plan }
      };
      return currentOverview.detail;
    });
    const notDebited = vi.spyOn(sipApi, "notDebited").mockImplementation(
      async (_planId, effectiveDate) => {
        currentBatch = sipBatch({ effectiveDate, status: "reversed" });
        return {
          asOfDate: "2026-12-18",
          planId,
          fundCode: "900001",
          changed: true,
          batch: currentBatch,
          holding: sipHolding()
        };
      }
    );

    render(
      <AuthContext.Provider value={testAuth(1)}>
        <MobileApp />
      </AuthContext.Provider>
    );

    await screen.findByRole("navigation", { name: "主要导航" });
    fireEvent.click(screen.getByRole("button", { name: "我的" }));
    fireEvent.click(await screen.findByRole("button", { name: /定投计划/ }));
    const card = await screen.findByRole("article", { name: "示例成长混合A定投计划" });
    const overviewScroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
    overviewScroller!.scrollTop = 240;
    fireEvent.click(within(card).getByRole("button", { name: "查看计算依据与运行记录" }));
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    const detailScroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
    detailScroller!.scrollTop = 160;
    expect(screen.queryByRole("navigation", { name: "主要导航" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /暂停计划/ })
    );
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "暂停计划" }))
        .getByRole("button", { name: "确认暂停" })
    );
    await waitFor(() => expect(pauseSpy).toHaveBeenCalledOnce());
    expect((await screen.findAllByText("已暂停")).length).toBeGreaterThan(0);
    await waitFor(() => {
      const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
      expect(scroller?.scrollTop).toBe(160);
    });

    const batchRow = await screen.findByRole("button", { name: "查看 12月18日 期计算依据" });
    fireEvent.click(batchRow);
    expect(await screen.findByRole("heading", { name: "计算依据" })).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "持仓前后变化" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    await waitFor(() => {
      const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
      expect(scroller?.scrollTop).toBe(160);
    });

    fireEvent.click(
      await screen.findByRole("button", { name: "查看 12月18日 期计算依据" })
    );
    expect(await screen.findByRole("heading", { name: "计算依据" })).toBeInTheDocument();
    fireEvent.click(await screen.findByRole("button", { name: "本期管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "本期管理" }))
        .getByRole("button", { name: /本期未扣款/ })
    );
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "确认本期未扣款" }))
        .getByRole("button", { name: "确认仅撤回这一期" })
    );
    await waitFor(() => expect(notDebited).toHaveBeenCalledOnce());
    expect(notDebited).toHaveBeenCalledWith(planId, "2026-12-18");
    expect((await screen.findAllByText("已撤回")).length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByRole("heading", { name: "定投计划" })).toBeInTheDocument();
    await waitFor(() => {
      const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
      expect(scroller?.scrollTop).toBe(240);
    });
  });

  it("completes login-to-create-to-automatic-result without per-period confirmation tasks", async () => {
    mockAppBoot();
    let created = false;
    const createdOverview = sipPlanOverview({
      amount: "100",
      schedule: {
        frequency: "daily",
        weekday: null,
        day: null,
        startDate: "2026-12-18",
        endDate: null
      },
      shares: "834.03",
      costBasis: "1000",
      costPerShare: "1.199"
    });
    createdOverview.detail.plan.amount = "100";
    createdOverview.summary.amount = "100";
    const appliedBatch = sipBatch({
      effectiveDate: "2026-12-18",
      plannedAmount: "100",
      posting: {
        navDate: "2026-12-18",
        nav: "1.199",
        navSource: "天天基金",
        amount: "100",
        feeRate: "0",
        shares: "83.403",
        costBasisDelta: "100"
      }
    });

    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockImplementation(async () => ({
      asOfDate: "2026-12-18",
      plans: created ? [createdOverview.summary] : []
    }));
    vi.spyOn(sipApi, "plan").mockResolvedValue(createdOverview.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({
        batches: [appliedBatch],
        holding: sipHolding({
          shares: "834.03",
          costBasis: "1000",
          costPerShare: "1.199"
        })
      })
    );
    vi.spyOn(sipApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({
        batch: appliedBatch,
        holding: sipHolding({
          shares: "834.03",
          costBasis: "1000",
          costPerShare: "1.199"
        })
      })
    );
    vi.spyOn(sipApi, "preview").mockResolvedValue({
      asOfDate: "2026-12-18",
      nextExecution: {
        effectiveDate: "2026-12-18",
        scheduledDates: ["2026-12-18"],
        planVersion: 1,
        amount: "100",
        feeRate: "0"
      }
    });
    const createPlan = vi.spyOn(sipApi, "createPlan").mockImplementation(async () => {
      created = true;
      return createdOverview.detail;
    });

    render(
      <AuthContext.Provider value={testAuth(1)}>
        <MobileApp />
      </AuthContext.Provider>
    );

    await screen.findByRole("navigation", { name: "主要导航" });
    fireEvent.click(screen.getByRole("button", { name: "我的" }));
    fireEvent.click(await screen.findByRole("button", { name: /定投计划/ }));
    fireEvent.click(await screen.findByRole("button", { name: "开启全自动定投" }));
    expect(await screen.findByRole("heading", { name: "新建定投计划" })).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("基金代码"), { target: { value: "900001" } });
    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    fireEvent.click(screen.getByRole("radio", { name: "每日" }));
    fireEvent.change(screen.getByLabelText("开始日期"), {
      target: { value: "2026-12-18" }
    });
    fireEvent.click(screen.getByRole("button", { name: "开启全自动定投" }));

    await waitFor(() => expect(createPlan).toHaveBeenCalledOnce());
    expect(await screen.findByText("已开启全自动定投")).toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试|去确认/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "完成" }));

    expect(await screen.findByRole("heading", { name: "定投计划" })).toBeInTheDocument();
    const card = await screen.findByRole("article", { name: "示例成长混合A定投计划" });
    fireEvent.click(within(card).getByRole("button", { name: "查看计算依据与运行记录" }));
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    expect((await screen.findAllByText("已自动入账")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("834.03 份").length).toBeGreaterThan(0);
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试|去确认/)).not.toBeInTheDocument();
  });
});
