import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  sipApi,
  type SipBatchActionResponse,
  type SipPlanListResponse
} from "../../api";
import SipBatchDetail from "./SipBatchDetail";
import { MOBILE_HIDE_MONEY_KEY } from "../hideMoney";
import {
  readSipBatchDetailCache,
  writeSipBatchDetailCache,
  writeSipBatchesCache,
  writeSipCache
} from "../sipCache";
import {
  DEFAULT_SIP_CAPABILITY,
  sipBatch,
  sipBatchDetailResponse,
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
const EFFECTIVE_DATE = "2026-12-18";
const Screen = SipBatchDetail;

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

function mockOnlineOverview(overview = sipPlanOverview()) {
  vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
  vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
  vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
  return overview;
}

function renderScreen() {
  return render(
    <SipTestProviders auth={testAuth(1)} mobile={testMobileContext()}>
      <Screen planId={PLAN_ID} effectiveDate={EFFECTIVE_DATE} />
    </SipTestProviders>
  );
}

describe("SipBatchDetailScreen", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("shows adopted nav date, official nav, source, fee rate, calculated shares and holding changes", async () => {
    mockOnlineOverview();
    const batch = sipBatch({
      posting: sipPosting({
        navDate: "2026-12-19",
        nav: "2.468",
        navSource: "招商基金",
        amount: "1000",
        feeRate: "0.0025",
        shares: "405.186123",
        costBasisDelta: "1000"
      }),
      plannedFeeRate: "0.0025",
      holdingBefore: { shares: "10", costBasis: "20", costPerShare: "2" },
      holdingAfter: {
        shares: "415.186123",
        costBasis: "1020",
        costPerShare: "2.45678"
      }
    });
    const batchApi = vi.spyOn(sipApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({
        batch,
        holding: sipHolding({
          shares: "415.186123",
          costBasis: "1020",
          costPerShare: "2.45678"
        })
      })
    );

    renderScreen();

    expect(await screen.findByRole("heading", { name: "计算依据" })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: /采用净值与计算份额/ })).toBeInTheDocument();
    expect(batchApi).toHaveBeenCalledWith(PLAN_ID, EFFECTIVE_DATE);
    expect(screen.getByText("净值日期")).toBeInTheDocument();
    expect(screen.getByText("12月19日")).toBeInTheDocument();
    expect(screen.getAllByText("官方净值").length).toBeGreaterThan(1);
    expect(screen.getByText("2.468")).toBeInTheDocument();
    expect(screen.getByText("净值来源")).toBeInTheDocument();
    expect(screen.getByText("招商基金")).toBeInTheDocument();
    expect(screen.getAllByText("0.0025").length).toBe(2);
    expect(screen.getByText("计算份额")).toBeInTheDocument();
    expect(screen.getAllByText("405.19 份").length).toBeGreaterThan(0);
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);

    const table = screen.getByRole("table", { name: "持仓前后变化" });
    expect(within(table).getByText("10.00 份")).toBeInTheDocument();
    expect(within(table).getByText("415.19 份")).toBeInTheDocument();
    expect(within(table).getByText("¥20.00")).toBeInTheDocument();
    expect(within(table).getByText("¥1,020.00")).toBeInTheDocument();
    expect(within(table).getByText("¥2.0000")).toBeInTheDocument();
    expect(within(table).getByText("¥2.4568")).toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试|去确认/)).not.toBeInTheDocument();
  });

  it("keeps the calculation basis read-only with only the low-frequency management menu", async () => {
    mockOnlineOverview();
    vi.spyOn(sipApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    renderScreen();

    expect(await screen.findByRole("heading", { name: "计算依据" })).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "持仓前后变化" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("spinbutton")).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(document.querySelector("[contenteditable='true']")).toBeNull();
    const buttonNames = screen.getAllByRole("button").map(
      (button) => button.getAttribute("aria-label") ?? button.textContent ?? ""
    );
    expect(buttonNames).toEqual([
      "返回",
      "隐藏金额",
      "重新读取计算依据",
      "本期管理"
    ]);
    expect(screen.queryByRole("button", {
      name: /保存|确认|提交|入账|扣款|编辑|暂停|继续|停止|本期未扣款|手动重试/
    })).not.toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试|去确认/)).not.toBeInTheDocument();
    expect(screen.queryByText(/通用流水|全部流水|交易记录|全部计划/)).not.toBeInTheDocument();
  });

  it("keeps pending batches waiting without fabricated nav, shares or holding changes", async () => {
    mockOnlineOverview();
    vi.spyOn(sipApi, "batch").mockResolvedValue(sipBatchDetailResponse({
      batch: sipBatch({
        status: "pending",
        posting: null,
        holdingBefore: null,
        holdingAfter: null
      })
    }));

    renderScreen();

    expect(await screen.findByRole("heading", { name: /等待确认份额/ })).toBeInTheDocument();
    expect(screen.getByText(/后才计算份额并计入持仓/)).toBeInTheDocument();
    expect(screen.getByText("本期尚无持仓变化。")).toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "持仓前后变化" })).not.toBeInTheDocument();
    expect(screen.queryByText("净值日期")).not.toBeInTheDocument();
    expect(screen.getByText("等待自动处理")).toBeInTheDocument();
    expect(screen.getByText(/等待确认份额，系统会自动处理/)).toBeInTheDocument();
  });

  it("marks reversed batches and absorbed baselines without changing the retained posting", async () => {
    mockOnlineOverview();
    vi.spyOn(sipApi, "batch").mockResolvedValueOnce(sipBatchDetailResponse({
      batch: sipBatch({ status: "reversed", absorbed: true })
    }));

    renderScreen();

    expect(await screen.findByText(/以上为撤回前保留的云端计算记录/)).toBeInTheDocument();
    expect(screen.getAllByText(/1\.198/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/已并入手动总持仓底稿/).length).toBeGreaterThan(0);
    expect(screen.getByText("本期尚无持仓变化。")).toBeInTheDocument();
    expect(screen.getAllByText("已撤回").length).toBeGreaterThan(0);

    cleanup();
    vi.restoreAllMocks();
    mockOnlineOverview();
    vi.spyOn(sipApi, "batch").mockResolvedValue(sipBatchDetailResponse({
      batch: sipBatch({ status: "skipped", posting: null, absorbed: false })
    }));
    renderScreen();
    expect(await screen.findByRole("heading", { name: /本期已跳过/ })).toBeInTheDocument();
    expect(screen.getByText("本期尚无持仓变化。")).toBeInTheDocument();
    expect(screen.getAllByText("已跳过").length).toBeGreaterThan(0);
  });

  it("renders cached batch data offline without any network read", async () => {
    const overview = sipPlanOverview();
    const batch = sipBatch({ posting: sipPosting({ nav: "3.21", shares: "311.526" }) });
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    writeSipBatchesCache(1, { ...sipBatchesResponse({ batches: [batch] }) });
    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);
    const capability = vi.spyOn(sipApi, "capability");
    const plans = vi.spyOn(sipApi, "plans");
    const plan = vi.spyOn(sipApi, "plan");
    const batchApi = vi.spyOn(sipApi, "batch");

    renderScreen();

    expect(await screen.findByText(/离线中，仅显示上次同步的云端结果/)).toBeInTheDocument();
    expect(screen.getByText("3.21")).toBeInTheDocument();
    expect(screen.getAllByText(/311\.53 份/).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "离线中，联网后自动刷新" })).toBeDisabled();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "本期管理" })).not.toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
    expect(plans).not.toHaveBeenCalled();
    expect(plan).not.toHaveBeenCalled();
    expect(batchApi).not.toHaveBeenCalled();
  });

  it("keeps the last successful calculation basis on failure and reloads on retry", async () => {
    const overview = sipPlanOverview();
    const cachedBatch = sipBatch({ posting: sipPosting({ nav: "1.111", shares: "555.55" }) });
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    writeSipBatchDetailCache(1, {
      planId: PLAN_ID,
      fundCode: "900001",
      asOfDate: "2026-12-18",
      batch: cachedBatch,
      holding: sipHolding()
    });
    mockOnlineOverview(overview);
    vi.spyOn(sipApi, "batch")
      .mockRejectedValueOnce(new ApiError("服务暂时不可用，请稍后重试。", 503, "internal"))
      .mockResolvedValueOnce(sipBatchDetailResponse({
        batch: sipBatch({ posting: sipPosting({ nav: "2.222", shares: "666.66" }) })
      }));

    renderScreen();

    expect(await screen.findByText(/本次读取失败，继续显示上次成功结果/)).toBeInTheDocument();
    expect(screen.getByText("1.111")).toBeInTheDocument();
    expect(screen.getAllByText(/555\.55 份/).length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));

    expect(await screen.findByText("2.222")).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.queryByText(/本次读取失败，继续显示上次成功结果/)).not.toBeInTheDocument();
    });
    expect(screen.getAllByText(/666\.66 份/).length).toBeGreaterThan(0);
    expect(screen.queryByText("1.111")).not.toBeInTheDocument();
  });

  it("offers re-login on 401 while keeping cached calculation data", async () => {
    const overview = sipPlanOverview();
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    writeSipBatchDetailCache(1, {
      planId: PLAN_ID,
      fundCode: "900001",
      asOfDate: "2026-12-18",
      batch: sipBatch(),
      holding: sipHolding()
    });
    mockOnlineOverview(overview);
    vi.spyOn(sipApi, "batch").mockRejectedValue(new ApiError("请先登录", 401, "unauthorized"));
    const auth = testAuth(1);

    render(
      <SipTestProviders auth={auth} mobile={testMobileContext()}>
        <Screen planId={PLAN_ID} effectiveDate={EFFECTIVE_DATE} />
      </SipTestProviders>
    );

    expect(await screen.findByText("登录状态已失效，请重新登录。")).toBeInTheDocument();
    expect(screen.getAllByText(/834\.03 份/).length).toBeGreaterThan(0);
    fireEvent.click(screen.getByRole("button", { name: "重新登录" }));
    expect(auth?.signOut).toHaveBeenCalledOnce();
  });

  it("does not describe a missing batch 404 as a closed entry", async () => {
    mockOnlineOverview();
    vi.spyOn(sipApi, "batch").mockRejectedValue(
      new ApiError("该期批次不存在。", 404, "sip_batch_not_found")
    );

    renderScreen();

    expect(await screen.findByText("本期记录不存在或已不可用")).toBeInTheDocument();
    expect(screen.queryByText("定投计划暂未开放")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重新读取" })).toBeInTheDocument();
  });

  it("applies the shared hide-money preference across the basis card and holding table", async () => {
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, "1");
    mockOnlineOverview();
    vi.spyOn(sipApi, "batch").mockResolvedValue(sipBatchDetailResponse());

    renderScreen();

    expect(await screen.findByRole("table", { name: "持仓前后变化" })).toBeInTheDocument();
    expect(screen.queryByText(/¥1,000/)).not.toBeInTheDocument();
    expect(screen.queryByText(/834\.03/)).not.toBeInTheDocument();
    expect(screen.queryByText("1.198")).not.toBeInTheDocument();
    expect(screen.queryByText(/934\.03/)).not.toBeInTheDocument();
    expect(screen.queryByText("¥1.1830")).not.toBeInTheDocument();
    expect(screen.getAllByText("••••").length).toBeGreaterThanOrEqual(6);
    expect(screen.getAllByText("0.001").length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("button", { name: "显示金额" }));
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
    expect(screen.getByText("1.198")).toBeInTheDocument();
    expect(localStorage.getItem(MOBILE_HIDE_MONEY_KEY)).toBe("0");
  });

  it("marks the current period not debited from the low-frequency menu with one in-flight request", async () => {
    let currentBatch = sipBatch();
    const action = deferred<SipBatchActionResponse>();
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    const plans = vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    const batchApi = vi.spyOn(sipApi, "batch").mockImplementation(
      async () => sipBatchDetailResponse({ batch: currentBatch })
    );
    const batchesApi = vi.spyOn(sipApi, "batches").mockImplementation(
      async () => sipBatchesResponse({ batches: [currentBatch] })
    );
    const notDebited = vi.spyOn(sipApi, "notDebited").mockReturnValue(action.promise);

    renderScreen();

    fireEvent.click(await screen.findByRole("button", { name: "本期管理" }));
    const menu = await screen.findByRole("dialog", { name: "本期管理" });
    expect(
      within(menu).getByText(/只撤回指定一期，不停止计划，也不影响以后各期自动运行/)
    ).toBeInTheDocument();
    fireEvent.click(within(menu).getByRole("button", { name: /本期未扣款/ }));
    const confirm = await screen.findByRole("dialog", { name: "确认本期未扣款" });
    expect(
      within(confirm).getByText(
        "仅撤回 12月18日 这一期，不停止计划，也不影响以后各期自动运行。"
      )
    ).toBeInTheDocument();
    const button = within(confirm).getByRole("button", { name: "确认仅撤回这一期" });
    fireEvent.click(button);
    fireEvent.click(button);

    await waitFor(() => expect(notDebited).toHaveBeenCalledTimes(1));
    expect(notDebited).toHaveBeenCalledWith(PLAN_ID, EFFECTIVE_DATE);
    expect(
      within(confirm).getByRole("button", { name: "正在提交…" })
    ).toBeDisabled();

    currentBatch = sipBatch({ status: "reversed" });
    action.resolve({
      asOfDate: "2026-12-18",
      planId: PLAN_ID,
      fundCode: "900001",
      changed: true,
      batch: currentBatch,
      holding: sipHolding()
    });

    await waitFor(() => {
      expect(
        readSipBatchDetailCache(1, PLAN_ID, EFFECTIVE_DATE)?.batch.status
      ).toBe("reversed");
    });
    expect((await screen.findAllByText("已撤回")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(batchApi.mock.calls.length).toBeGreaterThanOrEqual(2);
    expect(batchesApi.mock.calls.length).toBeGreaterThanOrEqual(1);
    expect(plans.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it("shows an absorbed-batch 409 verbatim without faking a skipped or reversed state", async () => {
    mockOnlineOverview();
    const batch = sipBatch({ absorbed: true });
    vi.spyOn(sipApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({ batch })
    );
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ batches: [batch] })
    );
    const message = "该批次已并入手动总持仓底稿，不能标记未扣款。";
    const notDebited = vi.spyOn(sipApi, "notDebited").mockRejectedValue(
      new ApiError(message, 409, "sip_batch_absorbed")
    );
    const toast = vi.fn();

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ toast })}>
        <Screen planId={PLAN_ID} effectiveDate={EFFECTIVE_DATE} />
      </SipTestProviders>
    );

    fireEvent.click(await screen.findByRole("button", { name: "本期管理" }));
    fireEvent.click(
      within(await screen.findByRole("dialog", { name: "本期管理" }))
        .getByRole("button", { name: /本期未扣款/ })
    );
    const confirm = await screen.findByRole("dialog", { name: "确认本期未扣款" });
    fireEvent.click(
      within(confirm).getByRole("button", { name: "确认仅撤回这一期" })
    );

    expect(await within(confirm).findByText(message)).toBeInTheDocument();
    expect(notDebited).toHaveBeenCalledOnce();
    await waitFor(() => {
      expect(readSipBatchDetailCache(1, PLAN_ID, EFFECTIVE_DATE)?.batch.status)
        .toBe("applied");
    });
    expect(screen.getAllByText("已自动入账").length).toBeGreaterThan(0);
    expect(screen.queryByRole("dialog", { name: "确认本期未扣款" })).toBeInTheDocument();
    expect(toast).not.toHaveBeenCalledWith("已撤回所选这一期");
  });
});
