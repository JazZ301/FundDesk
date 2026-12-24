import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  sipApi,
  type SipBatchActionResponse,
  type SipCapability,
  type SipPlanDetailResponse,
  type SipPlanListResponse,
  type SipPlanView
} from "../../api";
import SipPlanDetail from "./SipPlanDetail";
import { MOBILE_HIDE_MONEY_KEY } from "../hideMoney";
import {
  readSipCache,
  readSipBatchesCache,
  writeSipBatchesCache,
  writeSipCache
} from "../sipCache";
import {
  DEFAULT_SIP_CAPABILITY,
  sipBatch,
  sipBatchesResponse,
  sipCacheData,
  sipHolding,
  sipPlanOverview,
  sipPosting
} from "../../test/sipFixtures";
import {
  SipTestProviders,
  testAuth,
  testMobileContext
} from "../../test/sipTestRender";

const PLAN_ID = "sp_0123456789abcdef01234567";
const Screen = SipPlanDetail;

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function listResponse(plans = [sipPlanOverview()]): SipPlanListResponse {
  return {
    asOfDate: "2026-12-18",
    plans: plans.map((item) => item.summary)
  };
}

function mockOnlineOverview(
  overview = sipPlanOverview(),
  capability: SipCapability = DEFAULT_SIP_CAPABILITY
) {
  vi.spyOn(sipApi, "capability").mockResolvedValue(capability);
  vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
  vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
  return overview;
}

function withPlanPatch(
  overview: ReturnType<typeof sipPlanOverview>,
  patch: Partial<SipPlanView>
): ReturnType<typeof sipPlanOverview> {
  const plan = { ...overview.detail.plan, ...patch };
  return {
    summary: { ...overview.summary, ...patch },
    detail: { ...overview.detail, plan }
  };
}

describe("SipPlanDetailScreen", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("shows plan terms, next execution and the four-step read-only timeline", async () => {
    const overview = mockOnlineOverview(sipPlanOverview({
      amount: "1000",
      shares: "934.0312345",
      nextDate: "2026-12-25"
    }));
    const batches = vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({
        batches: [sipBatch()],
        holding: sipHolding({ shares: "934.0312345" })
      })
    );

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    const timeline = await screen.findByRole("list", { name: "本期处理时间线" });
    const steps = within(timeline).getAllByRole("listitem");
    expect(steps).toHaveLength(4);
    expect(steps.map((step) => step.textContent)).toEqual([
      expect.stringContaining("到计划日"),
      expect.stringContaining("官方净值"),
      expect.stringContaining("自动入账"),
      expect.stringContaining("收益更新")
    ]);
    expect(within(timeline).getAllByText("已完成")).toHaveLength(4);
    expect(within(timeline).getByText("采用 12月18日 官方净值")).toBeInTheDocument();
    expect(within(timeline).getByText(/来源：天天基金/)).toBeInTheDocument();
    expect(within(timeline).getByText(/官方净值 1\.198/)).toBeInTheDocument();
    expect(within(timeline).getByText(/自动入账份额/)).toBeInTheDocument();
    expect(within(timeline).getAllByText(/834\.03 份/).length).toBeGreaterThan(0);
    expect(within(timeline).getByText(/计入金额 ¥1,000/)).toBeInTheDocument();
    expect(within(timeline).getByText("持仓与成本已由云端更新")).toBeInTheDocument();
    expect(batches).toHaveBeenCalledWith(PLAN_ID, { limit: 20 });

    expect(screen.getByText("下次 12月25日")).toBeInTheDocument();
    expect(screen.getByText("934.03 份")).toBeInTheDocument();
    expect(screen.getAllByText("0.001").length).toBeGreaterThan(0);
    expect(screen.getByRole("heading", { name: /运行记录/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "查看 12月18日 期计算依据" })).toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试|去确认/)).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("spinbutton")).not.toBeInTheDocument();
    expect(overview.detail.plan.planId).toBe(PLAN_ID);
  });

  it("keeps pending batches in a waiting state without inventing nav, shares or costs", async () => {
    mockOnlineOverview(sipPlanOverview({ status: "paused" }));
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse({
      batches: [sipBatch({
        effectiveDate: "2026-12-21",
        scheduledDates: ["2026-12-19", "2026-12-20", "2026-12-21"],
        status: "pending",
        posting: null
      })]
    }));

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    const timeline = await screen.findByRole("list", { name: "本期处理时间线" });
    expect(screen.getByText("已暂停")).toBeInTheDocument();
    expect(screen.getByText("暂停期间不生成新期次")).toBeInTheDocument();
    expect(screen.getByText(/暂停期间不会生成新期次；已有批次与持仓保持不变/)).toBeInTheDocument();
    expect(within(timeline).getByText("等待确认份额，系统会自动处理")).toBeInTheDocument();
    expect(within(timeline).getByText(/合并原计划日 12月19日、12月20日、12月21日/)).toBeInTheDocument();
    expect(within(timeline).getAllByText("等待中").length).toBeGreaterThanOrEqual(2);
    expect(within(timeline).getByText("取得官方净值后自动计算份额并计入持仓")).toBeInTheDocument();
    expect(screen.getAllByText("等待自动处理").length).toBeGreaterThan(0);
    expect(screen.queryByText(/自动入账份额/)).not.toBeInTheDocument();
    expect(screen.queryByText(/834\.03/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /暂停|继续|停止|编辑|本期未扣款/ })).not.toBeInTheDocument();
  });

  it("pages older batches with before and guards repeated load-more taps", async () => {
    mockOnlineOverview();
    const secondPage = deferred<ReturnType<typeof sipBatchesResponse>>();
    const batches = vi.spyOn(sipApi, "batches").mockImplementation((_planId, options = {}) => {
      if (options.before === "2026-11-18") return secondPage.promise;
      return Promise.resolve(sipBatchesResponse({
        batches: [
          sipBatch({ effectiveDate: "2026-12-18", sequence: 2 }),
          sipBatch({ effectiveDate: "2026-11-18", sequence: 1 })
        ],
        hasMore: true,
        nextBefore: "2026-11-18"
      }));
    });

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByRole("button", { name: "查看 11月18日 期计算依据" })).toBeInTheDocument();
    const more = screen.getByRole("button", { name: "加载更多记录" });
    fireEvent.click(more);
    fireEvent.click(more);

    await waitFor(() => expect(batches).toHaveBeenCalledTimes(2));
    expect(batches.mock.calls[1]).toEqual([
      PLAN_ID,
      { limit: 20, before: "2026-11-18" }
    ]);
    expect(screen.getByRole("button", { name: "正在加载…" })).toBeDisabled();

    secondPage.resolve(sipBatchesResponse({
      batches: [sipBatch({ effectiveDate: "2026-10-18", sequence: 0 })],
      hasMore: false,
      nextBefore: null
    }));

    expect(await screen.findByRole("button", { name: "查看 10月18日 期计算依据" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "加载更多记录" })).not.toBeInTheDocument();
    expect(screen.getByText("已显示全部记录")).toBeInTheDocument();
    expect(batches).toHaveBeenCalledTimes(2);
    expect(readSipBatchesCache(1, PLAN_ID)?.batches.map((batch) => batch.effectiveDate))
      .toEqual(["2026-12-18", "2026-11-18", "2026-10-18"]);
  });

  it("keeps the last successful batch page on failure and updates after retry", async () => {
    const overview = sipPlanOverview();
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    writeSipBatchesCache(1, {
      ...sipBatchesResponse({
        batches: [sipBatch({
          posting: sipPosting({ shares: "777.77", nav: "1.111" })
        })]
      })
    });
    mockOnlineOverview(overview);
    vi.spyOn(sipApi, "batches")
      .mockRejectedValueOnce(new ApiError("服务暂时不可用，请稍后重试。", 503, "internal"))
      .mockResolvedValueOnce(sipBatchesResponse({
        batches: [sipBatch({
          posting: sipPosting({ shares: "888.88", nav: "1.222" })
        })]
      }));

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByText(/本次读取失败，继续显示上次成功结果/)).toBeInTheDocument();
    expect(screen.getAllByText(/777\.77/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/官方净值 1\.111/).length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));

    expect((await screen.findAllByText(/888\.88 份/)).length).toBeGreaterThan(0);
    await waitFor(() => {
      expect(screen.queryByText(/本次读取失败，继续显示上次成功结果/)).not.toBeInTheDocument();
    });
    expect(screen.queryByText(/777\.77/)).not.toBeInTheDocument();
    expect(screen.getAllByText(/官方净值 1\.222/).length).toBeGreaterThan(0);
  });

  it("renders the cached snapshot offline without network calls or editable controls", async () => {
    const overview = sipPlanOverview();
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    writeSipBatchesCache(1, {
      ...sipBatchesResponse({
        batches: [sipBatch()],
        hasMore: true,
        nextBefore: "2026-11-18"
      })
    });
    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);
    const capability = vi.spyOn(sipApi, "capability");
    const plans = vi.spyOn(sipApi, "plans");
    const batches = vi.spyOn(sipApi, "batches");

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByText(/离线中，仅显示上次同步的云端结果/)).toBeInTheDocument();
    expect(screen.getAllByText(/834\.03 份/).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "查看 12月18日 期计算依据" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "离线中，联网后自动刷新" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "离线中，联网后可加载更多" })).toBeDisabled();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /暂停|继续|停止|编辑|本期未扣款|新建计划/ }))
      .not.toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
    expect(plans).not.toHaveBeenCalled();
    expect(batches).not.toHaveBeenCalled();
  });

  it("does not infer a closed entry from a missing plan or a single 404", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });
    const batches = vi.spyOn(sipApi, "batches");

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId="sp_missing" />
      </SipTestProviders>
    );

    expect(await screen.findByText("计划不存在或已不可用")).toBeInTheDocument();
    expect(screen.queryByText("定投计划暂未开放")).not.toBeInTheDocument();
    expect(batches).not.toHaveBeenCalled();

    cleanup();
    vi.restoreAllMocks();

    vi.spyOn(sipApi, "capability").mockRejectedValue(
      new ApiError("定投计划暂未开放。", 404, "sip_entry_unavailable")
    );
    const plansAfter404 = vi.spyOn(sipApi, "plans");
    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByText("定投状态读取失败")).toBeInTheDocument();
    expect(screen.queryByText("定投计划暂未开放")).not.toBeInTheDocument();
    expect(plansAfter404).not.toHaveBeenCalled();
  });

  it("lets existing access manage plans while never exposing creation", async () => {
    mockOnlineOverview(sipPlanOverview(), {
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: true
    });
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse({
      batches: [sipBatch(), sipBatch({ effectiveDate: "2026-11-18", sequence: 0 })]
    }));

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByRole("list", { name: "本期处理时间线" })).toBeInTheDocument();
    expect(screen.getByText("运行中")).toBeInTheDocument();
    const manage = await screen.findByRole("button", { name: "计划管理" });
    fireEvent.click(manage);
    const dialog = await screen.findByRole("dialog", { name: "计划管理" });
    expect(within(dialog).getByRole("button", { name: /暂停计划/ })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: /编辑未来/ })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: /^停止计划/ })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: /本期未扣款/ })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "关闭" }));
    expect(screen.queryByRole("button", {
      name: /新建计划|开启全自动定投|保存|确认|提交|入账|扣款/
    })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("spinbutton")).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    expect(document.querySelector("[contenteditable='true']")).toBeNull();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试|去确认/)).not.toBeInTheDocument();
    expect(screen.queryByText(/通用流水|全部流水|交易记录|全部计划/)).not.toBeInTheDocument();
  });

  it("applies the shared hide-money preference to amounts, shares, costs and nav", async () => {
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, "1");
    mockOnlineOverview();
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse({ batches: [sipBatch()] }));

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByRole("list", { name: "本期处理时间线" })).toBeInTheDocument();
    expect(screen.queryByText(/¥1,000/)).not.toBeInTheDocument();
    expect(screen.queryByText(/834\.03/)).not.toBeInTheDocument();
    expect(screen.queryByText(/1\.198/)).not.toBeInTheDocument();
    expect(screen.queryByText(/934\.03/)).not.toBeInTheDocument();
    expect(screen.getAllByText("••••").length).toBeGreaterThanOrEqual(4);
    expect(screen.getAllByText("0.001").length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("button", { name: "显示金额" }));
    expect(screen.getByText("¥1,000")).toBeInTheDocument();
    expect(screen.getAllByText(/834\.03 份/).length).toBeGreaterThan(0);
    expect(localStorage.getItem(MOBILE_HIDE_MONEY_KEY)).toBe("0");
  });

  it("keeps cached data readable and offers re-login when batch refresh returns 401", async () => {
    const overview = sipPlanOverview();
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    writeSipBatchesCache(1, { ...sipBatchesResponse({ batches: [sipBatch()] }) });
    mockOnlineOverview(overview);
    vi.spyOn(sipApi, "batches").mockRejectedValue(new ApiError("请先登录", 401, "unauthorized"));
    const auth = testAuth(1);

    render(
      <SipTestProviders auth={auth}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByText("登录状态已失效，请重新登录。")).toBeInTheDocument();
    expect(screen.getAllByText(/834\.03 份/).length).toBeGreaterThan(0);
    fireEvent.click(screen.getByRole("button", { name: "重新登录" }));
    expect(auth?.signOut).toHaveBeenCalledOnce();
  });

  it("pushes the batch detail route for the current plan only", async () => {
    mockOnlineOverview();
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse({
      batches: [sipBatch(), sipBatch({ effectiveDate: "2026-11-18", sequence: 0 })]
    }));
    const push = vi.fn();

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ push })}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    const row = await screen.findByRole("button", { name: "查看 12月18日 期计算依据" });
    fireEvent.click(row);
    expect(push).toHaveBeenCalledWith({
      kind: "sip-batch-detail",
      planId: PLAN_ID,
      effectiveDate: "2026-12-18"
    });
    expect(screen.queryByRole("button", {
      name: /确认|核对|保存实际份额|手动重试|新建计划|编辑|暂停|继续|停止|本期未扣款/
    })).not.toBeInTheDocument();
  });

  it("uses the latest batch holding and formats cloud holdings to 2/4 decimals", async () => {
    mockOnlineOverview(sipPlanOverview({ shares: "100" }));
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse({
      batches: [sipBatch()],
      holding: sipHolding({
        shares: "49770.798926483969322900869549",
        costPerShare: "1.0004219557244208835602585708",
        costBasis: "49791.8"
      })
    }));

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByText("49,770.80 份")).toBeInTheDocument();
    expect(screen.getByText("¥1.0004")).toBeInTheDocument();
    expect(screen.getByText("¥49,791.80")).toBeInTheDocument();
    expect(screen.queryByText(/49,770\.7989/)).not.toBeInTheDocument();
    expect(screen.queryByText(/1\.0004219/)).not.toBeInTheDocument();
    expect(screen.queryByText("100.00 份")).not.toBeInTheDocument();
  });

  it("renders the maximum amount and long decimal holdings with display rounding", async () => {
    mockOnlineOverview(sipPlanOverview({ amount: "99999999.99" }));
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse({
      batches: [sipBatch()],
      holding: sipHolding({
        shares: "12345678901234567890.123456789",
        costPerShare: "1234567890.123456789"
      })
    }));

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByText("¥99,999,999.99")).toBeInTheDocument();
    expect(
      screen.getByText("12,345,678,901,234,567,890.12 份")
    ).toBeInTheDocument();
    expect(screen.getByText("¥1,234,567,890.1235")).toBeInTheDocument();
  });

  it("pauses and resumes from the low-frequency menu with a single in-flight write and refreshed cache", async () => {
    let current = sipPlanOverview();
    const pause = deferred<SipPlanDetailResponse>();
    const resume = deferred<SipPlanDetailResponse>();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockImplementation(async () => listResponse([current]));
    vi.spyOn(sipApi, "plan").mockImplementation(async () => current.detail);
    const batches = vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse());
    const pauseSpy = vi.spyOn(sipApi, "pausePlan").mockReturnValue(pause.promise);
    const resumeSpy = vi.spyOn(sipApi, "resumePlan").mockReturnValue(resume.promise);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    const menu = await screen.findByRole("dialog", { name: "计划管理" });
    fireEvent.click(within(menu).getByRole("button", { name: /暂停计划/ }));
    const statusPanel = await screen.findByRole("dialog", { name: "暂停计划" });
    expect(
      within(statusPanel).getByText(/已经生成的批次仍会等待官方净值并自动入账/)
    ).toBeInTheDocument();
    expect(
      within(statusPanel).getByText(/已有持仓和已确认历史保持不变/)
    ).toBeInTheDocument();

    const confirm = within(statusPanel).getByRole("button", { name: "确认暂停" });
    fireEvent.click(confirm);
    fireEvent.click(confirm);

    await waitFor(() => expect(pauseSpy).toHaveBeenCalledTimes(1));
    expect(pauseSpy).toHaveBeenCalledWith(PLAN_ID, { expectedRevision: 1 });
    expect(
      within(statusPanel).getByRole("button", { name: "正在提交…" })
    ).toBeDisabled();

    current = withPlanPatch(current, { status: "paused", revision: 2 });
    pause.resolve(current.detail);

    await waitFor(() => {
      expect(readSipCache(1)?.plans[0].detail.plan.status).toBe("paused");
    });
    expect((await screen.findAllByText("已暂停")).length).toBeGreaterThan(0);
    expect(screen.getByText("暂停期间不生成新期次")).toBeInTheDocument();
    expect(batches.mock.calls.length).toBeGreaterThanOrEqual(2);

    fireEvent.click(screen.getByRole("button", { name: "计划管理" }));
    const pausedMenu = await screen.findByRole("dialog", { name: "计划管理" });
    expect(
      within(pausedMenu).queryByRole("button", { name: /暂停计划/ })
    ).not.toBeInTheDocument();
    fireEvent.click(within(pausedMenu).getByRole("button", { name: /继续计划/ }));
    const resumePanel = await screen.findByRole("dialog", { name: "继续计划" });
    fireEvent.change(
      within(resumePanel).getByLabelText("生效日期（选填）"),
      { target: { value: "2026-12-20" } }
    );
    fireEvent.click(within(resumePanel).getByRole("button", { name: "确认继续" }));

    await waitFor(() => expect(resumeSpy).toHaveBeenCalledTimes(1));
    expect(resumeSpy).toHaveBeenCalledWith(PLAN_ID, {
      expectedRevision: 2,
      effectiveFrom: "2026-12-20"
    });
    current = withPlanPatch(current, { status: "active", revision: 3 });
    resume.resolve(current.detail);

    await waitFor(() => {
      expect(readSipCache(1)?.plans[0].detail.plan.status).toBe("active");
    });
  });

  it("edits only future terms with an explicit impact scope and history note", async () => {
    let current = withPlanPatch(sipPlanOverview(), {
      confirmedThrough: "2026-12-18"
    });
    const revised = deferred<SipPlanDetailResponse>();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockImplementation(async () => listResponse([current]));
    vi.spyOn(sipApi, "plan").mockImplementation(async () => current.detail);
    const batches = vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [sipBatch()] })
    );
    const reviseSpy = vi.spyOn(sipApi, "revisePlan").mockReturnValue(revised.promise);
    const notDebited = vi.spyOn(sipApi, "notDebited");

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    const menu = await screen.findByRole("dialog", { name: "计划管理" });
    fireEvent.click(within(menu).getByRole("button", { name: /编辑未来/ }));
    const dialog = await screen.findByRole("dialog", { name: "编辑未来" });

    const scope = within(dialog).getByRole("region", { name: "编辑未来影响范围" });
    expect(scope).toHaveTextContent("仅影响生效日及之后尚未确认的未来期次");
    expect(scope).toHaveTextContent("不改变已确认或已入账的历史批次");
    expect(scope).toHaveTextContent("处理至 12月18日");
    expect(within(dialog).getByLabelText("生效日期")).toHaveValue("2026-12-19");
    expect(within(dialog).getByLabelText("每期金额")).toHaveValue("1000");
    expect(within(dialog).getByLabelText("预计费率")).toHaveValue("0.001");
    expect(within(dialog).getByLabelText("每月日期")).toHaveValue("18");

    fireEvent.change(within(dialog).getByLabelText("生效日期"), {
      target: { value: "2026-12-20" }
    });
    fireEvent.change(within(dialog).getByLabelText("每期金额"), {
      target: { value: "200" }
    });
    fireEvent.change(within(dialog).getByLabelText("预计费率"), {
      target: { value: "0.002" }
    });
    fireEvent.click(within(dialog).getByRole("radio", { name: "每日" }));
    fireEvent.change(within(dialog).getByLabelText("结束日期"), {
      target: { value: "2027-01-31" }
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "保存未来修改" }));

    await waitFor(() => expect(reviseSpy).toHaveBeenCalledTimes(1));
    const [calledPlanId, payload] = reviseSpy.mock.calls[0];
    expect(calledPlanId).toBe(PLAN_ID);
    expect(payload).toEqual({
      expectedRevision: 1,
      effectiveFrom: "2026-12-20",
      amount: "200",
      feeRate: "0.002",
      schedule: {
        frequency: "daily",
        weekday: null,
        day: null,
        startDate: null,
        endDate: "2027-01-31"
      }
    });
    expect(Object.keys(payload).sort()).toEqual([
      "amount",
      "effectiveFrom",
      "expectedRevision",
      "feeRate",
      "schedule"
    ]);
    expect(Object.keys(payload.schedule).sort()).toEqual([
      "day",
      "endDate",
      "frequency",
      "startDate",
      "weekday"
    ]);
    expect(typeof payload.amount).toBe("string");
    expect(typeof payload.feeRate).toBe("string");

    current = withPlanPatch(current, {
      revision: 2,
      version: 2,
      effectiveFrom: "2026-12-20",
      amount: "200",
      feeRate: "0.002",
      schedule: {
        frequency: "daily",
        weekday: null,
        day: null,
        startDate: "2026-12-18",
        endDate: "2027-01-31"
      }
    });
    revised.resolve(current.detail);

    await waitFor(() => {
      expect(readSipCache(1)?.plans[0].detail.plan.revision).toBe(2);
    });
    expect((await screen.findAllByText("每日")).length).toBeGreaterThan(0);
    expect(screen.getAllByText("¥200").length).toBeGreaterThan(0);
    expect(screen.getAllByText(/¥1,000/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("已自动入账").length).toBeGreaterThan(0);
    expect(notDebited).not.toHaveBeenCalled();
    expect(batches.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it("validates edit inputs and protects Chinese IME composition from accidental submit", async () => {
    const current = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockImplementation(async () => listResponse([current]));
    vi.spyOn(sipApi, "plan").mockImplementation(async () => current.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse());
    const reviseSpy = vi.spyOn(sipApi, "revisePlan").mockResolvedValue(current.detail);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /编辑未来/ })
    );
    const dialog = await screen.findByRole("dialog", { name: "编辑未来" });
    const form = dialog.querySelector("form") as HTMLFormElement;
    const amount = within(dialog).getByLabelText("每期金额");
    fireEvent.change(amount, { target: { value: "abc" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "保存未来修改" }));
    expect(await within(dialog).findByText(/金额需为大于 0 的数字/)).toBeInTheDocument();
    expect(reviseSpy).not.toHaveBeenCalled();
    expect(amount).toHaveAttribute("aria-invalid", "true");

    fireEvent.change(amount, { target: { value: "100" } });
    expect(fireEvent.keyDown(form, { key: "Enter", keyCode: 229 })).toBe(false);
    fireEvent.compositionStart(form);
    fireEvent.submit(form);
    expect(reviseSpy).not.toHaveBeenCalled();
    fireEvent.compositionEnd(form);
    fireEvent.click(within(dialog).getByRole("button", { name: "保存未来修改" }));
    await waitFor(() => expect(reviseSpy).toHaveBeenCalledTimes(1));
    expect(reviseSpy.mock.calls[0][1].amount).toBe("100");
  });

  it("stops only the future and never withdraws posted history", async () => {
    let current = sipPlanOverview();
    const stopped = deferred<SipPlanDetailResponse>();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockImplementation(async () => listResponse([current]));
    vi.spyOn(sipApi, "plan").mockImplementation(async () => current.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [sipBatch()] })
    );
    const stopSpy = vi.spyOn(sipApi, "stopPlan").mockReturnValue(stopped.promise);
    const notDebited = vi.spyOn(sipApi, "notDebited");

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /^停止计划/ })
    );
    const panel = await screen.findByRole("dialog", { name: "停止计划" });
    expect(
      within(panel).getByText(/不会撤销已入账批次或已确认持仓/)
    ).toBeInTheDocument();
    fireEvent.click(within(panel).getByRole("button", { name: "确认停止" }));

    await waitFor(() => expect(stopSpy).toHaveBeenCalledTimes(1));
    expect(stopSpy).toHaveBeenCalledWith(PLAN_ID, { expectedRevision: 1 });
    current = withPlanPatch(current, { status: "stopped", revision: 2 });
    stopped.resolve(current.detail);

    await waitFor(() => {
      expect(readSipCache(1)?.plans[0].detail.plan.status).toBe("stopped");
    });
    expect((await screen.findAllByText("已停止")).length).toBeGreaterThan(0);
    expect(screen.getByText("停止后不再执行")).toBeInTheDocument();
    expect(screen.getAllByText("已自动入账").length).toBeGreaterThan(0);
    expect(notDebited).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "计划管理" }));
    const menu = await screen.findByRole("dialog", { name: "计划管理" });
    expect(
      within(menu).queryByRole("button", {
        name: /^(暂停计划|继续计划|编辑未来|停止计划)/
      })
    ).not.toBeInTheDocument();
    expect(within(menu).getByRole("button", { name: /本期未扣款/ })).toBeInTheDocument();
    expect(
      within(menu).getByText(/计划已停止，无法继续、编辑或再次停止/)
    ).toBeInTheDocument();
  });

  it("calibrates the total holding from the low-frequency menu with server-side payload", async () => {
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [sipBatch()], holding: sipHolding({ shares: "934.03" }) })
    );
    const setTotalHolding = vi.spyOn(sipApi, "setTotalHolding").mockResolvedValue({
      asOfDate: "2026-12-18",
      fundCode: overview.detail.plan.fundCode,
      changed: true,
      settledWatermark: 1,
      previousManualWatermark: 0,
      absorbedAppliedBatches: 1,
      holding: sipHolding({ shares: "49770.80", costBasis: "46000" })
    });

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /^校准总持仓/ })
    );
    const panel = await screen.findByRole("dialog", { name: "校准总持仓" });
    expect(within(panel).getByLabelText("总份额")).toBeInTheDocument();
    expect(within(panel).getByText(/当前云端持仓 934\.03 份/)).toBeInTheDocument();

    // 非法组合不会请求服务端。
    fireEvent.change(within(panel).getByLabelText("总成本（选填）"), {
      target: { value: "0" }
    });
    fireEvent.click(within(panel).getByRole("button", { name: "确认校准总持仓" }));
    expect(setTotalHolding).not.toHaveBeenCalled();
    expect(within(panel).getAllByText(/总成本必须大于 0/).length).toBeGreaterThan(0);

    fireEvent.change(within(panel).getByLabelText("总份额"), {
      target: { value: "49770.80" }
    });
    fireEvent.change(within(panel).getByLabelText("总成本（选填）"), {
      target: { value: "46000" }
    });
    fireEvent.click(within(panel).getByRole("button", { name: "确认校准总持仓" }));

    await waitFor(() => expect(setTotalHolding).toHaveBeenCalledTimes(1));
    expect(setTotalHolding).toHaveBeenCalledWith(overview.detail.plan.fundCode, {
      shares: "49770.80",
      costBasis: "46000"
    });
  });

  it("marks one period not debited only from the low-frequency menu with one-period confirmation", async () => {
    let batchesData = sipBatchesResponse({ batches: [sipBatch()] });
    const action = deferred<SipBatchActionResponse>();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([sipPlanOverview()]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(sipPlanOverview().detail);
    vi.spyOn(sipApi, "batches").mockImplementation(async () => batchesData);
    const notDebited = vi.spyOn(sipApi, "notDebited").mockReturnValue(action.promise);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByRole("button", { name: "计划管理" })).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /本期未扣款/ })
    ).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "计划管理" }));
    const menu = await screen.findByRole("dialog", { name: "计划管理" });
    fireEvent.click(within(menu).getByRole("button", { name: /本期未扣款/ }));
    const picker = await screen.findByRole("dialog", { name: "本期未扣款" });
    expect(within(picker).getByText(/仅撤回选定的一期/)).toBeInTheDocument();
    fireEvent.click(
      within(picker).getByRole("button", { name: "选择 12月18日 这一期" })
    );
    const confirm = await screen.findByRole("dialog", { name: "确认本期未扣款" });
    expect(
      within(confirm).getByText(
        "仅撤回 12月18日 这一期，不停止计划，也不影响以后各期自动运行。"
      )
    ).toBeInTheDocument();
    const confirmButton = within(confirm).getByRole("button", {
      name: "确认仅撤回这一期"
    });
    fireEvent.click(confirmButton);
    fireEvent.click(confirmButton);

    await waitFor(() => expect(notDebited).toHaveBeenCalledTimes(1));
    expect(notDebited).toHaveBeenCalledWith(PLAN_ID, "2026-12-18");
    expect(
      within(confirm).getByRole("button", { name: "正在提交…" })
    ).toBeDisabled();

    batchesData = sipBatchesResponse({
      batches: [sipBatch({ status: "reversed" })]
    });
    action.resolve({
      asOfDate: "2026-12-18",
      planId: PLAN_ID,
      fundCode: "900001",
      changed: true,
      batch: sipBatch({ status: "reversed" }),
      holding: sipHolding()
    });

    await waitFor(() => {
      expect(readSipBatchesCache(1, PLAN_ID)?.batches[0].status).toBe("reversed");
    });
    expect((await screen.findAllByText("已撤回")).length).toBeGreaterThan(0);
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试/)).not.toBeInTheDocument();
  });

  it("shows absorbed-batch conflicts verbatim and keeps the applied state", async () => {
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    const plans = vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [sipBatch({ absorbed: true })] })
    );
    const message = "该批次已并入手动总持仓底稿，不能标记未扣款。";
    const notDebited = vi.spyOn(sipApi, "notDebited").mockRejectedValue(
      new ApiError(message, 409, "sip_batch_absorbed")
    );
    const toast = vi.fn();

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ toast })}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /本期未扣款/ })
    );
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "本期未扣款" }))
        .getByRole("button", { name: "选择 12月18日 这一期" })
    );
    const confirm = await screen.findByRole("dialog", { name: "确认本期未扣款" });
    fireEvent.click(
      within(confirm).getByRole("button", { name: "确认仅撤回这一期" })
    );

    expect(await within(confirm).findByText(message)).toBeInTheDocument();
    expect(notDebited).toHaveBeenCalledOnce();
    await waitFor(() => expect(plans.mock.calls.length).toBeGreaterThanOrEqual(2));
    expect(readSipBatchesCache(1, PLAN_ID)?.batches[0].status).toBe("applied");
    expect(screen.getAllByText("已自动入账").length).toBeGreaterThan(0);
    expect(toast).not.toHaveBeenCalledWith("已撤回所选这一期");
  });

  it("keeps the read-only data and offers re-login when a write returns 401", async () => {
    mockOnlineOverview();
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse());
    vi.spyOn(sipApi, "pausePlan").mockRejectedValue(
      new ApiError("请先登录", 401, "unauthorized")
    );
    const auth = testAuth(1);

    render(
      <SipTestProviders auth={auth}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /暂停计划/ })
    );
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "暂停计划" }))
        .getByRole("button", { name: "确认暂停" })
    );

    expect(
      await screen.findByText("登录状态已失效，请重新登录。")
    ).toBeInTheDocument();
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
    expect(readSipCache(1)?.plans[0].detail.plan.status).toBe("active");
    fireEvent.click(screen.getByRole("button", { name: "重新登录" }));
    expect(auth?.signOut).toHaveBeenCalledOnce();
  });

  it("keeps failures honest and re-reads the latest state after a 409 conflict", async () => {
    let current = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    const plans = vi.spyOn(sipApi, "plans").mockImplementation(
      async () => listResponse([current])
    );
    vi.spyOn(sipApi, "plan").mockImplementation(async () => current.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse());
    const pauseSpy = vi.spyOn(sipApi, "pausePlan").mockRejectedValue(
      new ApiError("服务暂时不可用，请稍后重试。", 503, "sip_service_unavailable")
    );

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /暂停计划/ })
    );
    const panel = await screen.findByRole("dialog", { name: "暂停计划" });
    fireEvent.click(within(panel).getByRole("button", { name: "确认暂停" }));
    expect(
      await within(panel).findByText("服务暂时不可用，请稍后重试。")
    ).toBeInTheDocument();
    const retryConfirm = within(panel).getByRole("button", { name: "确认暂停" });
    await waitFor(() => expect(retryConfirm).toBeEnabled());
    expect(readSipCache(1)?.plans[0].detail.plan.status).toBe("active");
    expect(screen.getAllByText("运行中").length).toBeGreaterThan(0);

    pauseSpy.mockRejectedValueOnce(
      new ApiError("计划已被其他操作更新，请重新读取后再试。", 409, "sip_revision_conflict")
    );
    current = withPlanPatch(current, { status: "paused", revision: 2 });
    fireEvent.click(retryConfirm);
    await waitFor(() => expect(plans.mock.calls.length).toBeGreaterThanOrEqual(2));
    const menu = await screen.findByRole("dialog", { name: "计划管理" });
    expect(
      within(menu).getByText("计划已被其他操作更新，请重新读取后再试。")
    ).toBeInTheDocument();
    expect(
      within(menu).getByText("已重新读取最新计划状态，请确认后再操作。")
    ).toBeInTheDocument();
    expect(within(menu).getByText(/计划版本 v2/)).toBeInTheDocument();
    expect(within(menu).getByRole("button", { name: /继续计划/ })).toBeInTheDocument();
    expect(readSipCache(1)?.plans[0].detail.plan.revision).toBe(2);
  });

  it("waits for a fresh capability response before exposing management", async () => {
    const overview = sipPlanOverview();
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    const capability = deferred<SipCapability>();
    vi.spyOn(sipApi, "capability").mockReturnValue(capability.promise);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(sipApi, "batches").mockResolvedValue(sipBatchesResponse());

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();

    capability.resolve(DEFAULT_SIP_CAPABILITY);
    expect(
      await screen.findByRole("button", { name: "计划管理" })
    ).toBeInTheDocument();
  });

  it("applies hide-money to management summaries and edit inputs while keeping fee rates visible", async () => {
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, "1");
    mockOnlineOverview();
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [sipBatch()] })
    );

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen planId={PLAN_ID} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /编辑未来/ })
    );
    const editDialog = await screen.findByRole("dialog", { name: "编辑未来" });
    expect(within(editDialog).getByLabelText("每期金额")).toHaveAttribute(
      "type",
      "password"
    );
    expect(within(editDialog).getAllByText("••••").length).toBeGreaterThan(0);
    expect(within(editDialog).queryByText(/¥1,000/)).not.toBeInTheDocument();
    expect(within(editDialog).getAllByText(/0\.001/).length).toBeGreaterThan(0);
    fireEvent.click(within(editDialog).getByRole("button", { name: "取消" }));

    fireEvent.click(screen.getByRole("button", { name: "计划管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "计划管理" }))
        .getByRole("button", { name: /本期未扣款/ })
    );
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "本期未扣款" }))
        .getByRole("button", { name: "选择 12月18日 这一期" })
    );
    const confirm = await screen.findByRole("dialog", { name: "确认本期未扣款" });
    expect(within(confirm).getAllByText("••••").length).toBeGreaterThan(0);
    expect(within(confirm).queryByText(/¥1,000/)).not.toBeInTheDocument();
  });
});
