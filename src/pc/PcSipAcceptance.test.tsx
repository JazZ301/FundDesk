import {
  act,
  cleanup,
  render,
  screen,
  waitFor,
  within
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn(async () => undefined)
}));
import {
  ApiError,
  api,
  sipApi,
  type BoardView,
  type SipCapability
} from "../api";
import { pcAccountApi, type PcAccount } from "./account";
import { pcPlanApi } from "./planApi";
import {
  readLastPcAccount,
  readPcCloudCache,
  readPcPlanDetailCache,
  readPcPlanOverviewCache,
  readPcSelectedPlanId,
  writeLastPcAccount,
  writePcCloudCache,
  writePcPlanDetailCache,
  writePcPlanOverviewCache,
  writePcSelectedPlanId
} from "./cache";
import {
  sipBatch,
  sipBatchDetailResponse,
  sipBatchesResponse,
  sipPlanOverview,
  sipSchedule
} from "../test/sipFixtures";
import { MOBILE_HIDE_MONEY_KEY } from "../shared/hideMoney";
import { MOBILE_STORED_SESSION_KEY } from "../shared/storageKeys";
import PcSipWorkspace from "./PcSipWorkspace";
import SipPlanDetail from "../mobile/screens/SipPlanDetail";
import { SipTestProviders, testAuth } from "../test/sipTestRender";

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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

function mockSignedIn(overviews = [sipPlanOverview({ planId: "sp_acceptance" })]) {
  const current = account();
  vi.spyOn(pcAccountApi, "session").mockResolvedValue({
    state: "authenticated",
    account: current
  });
  vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
  vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());
  vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
  vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
    asOfDate: "2026-12-18",
    plans: overviews.map((item) => item.summary)
  });
  vi.spyOn(pcPlanApi, "plan").mockImplementation(async (planId) => {
    const matched = overviews.find((item) => item.detail.plan.planId === planId);
    return matched?.detail ?? overviews[0].detail;
  });
  vi.spyOn(pcPlanApi, "batch").mockImplementation(async (planId, effectiveDate) =>
    sipBatchDetailResponse({
      planId,
      batch: sipBatch({ effectiveDate })
    })
  );
  vi.spyOn(api, "fundFeeRate").mockImplementation(async (code: string) => ({ code }));
  return current;
}

describe("PC SIP-22 offline, error and cross-end acceptance", () => {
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

  it("T-UI-P-27/28: keeps offline cache time, waits for fresh capability, then pulls latest data and caches", async () => {
    const user = userEvent.setup();
    let now = 1_766_000_000_000;
    const nowSpy = vi.spyOn(Date, "now").mockImplementation(() => now);
    const current = account();
    const oldOverview = sipPlanOverview({
      planId: "sp_offline",
      amount: "1000",
      nextDate: "2026-12-25"
    });
    const newOverview = sipPlanOverview({
      planId: "sp_offline",
      amount: "2000",
      nextDate: "2026-12-28",
      latestBatch: {
        effectiveDate: "2026-12-25",
        status: "applied",
        appliedAt: "2026-12-25T22:00:00.000000"
      }
    });
    const oldBatch = sipBatchDetailResponse({ planId: "sp_offline" });
    const newBatch = sipBatchDetailResponse({
      planId: "sp_offline",
      asOfDate: "2026-12-25",
      batch: sipBatch({
        effectiveDate: "2026-12-25",
        plannedAmount: "2000",
        posting: {
          navDate: "2026-12-25",
          nav: "1.220",
          navSource: "天天基金",
          amount: "2000",
          feeRate: "0.001",
          shares: "1639.34",
          costBasisDelta: "2000"
        }
      })
    });
    let latest = false;
    const session = vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: current
    });
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());
    const reconnectCapability = deferred<SipCapability>();
    let capabilityCalls = 0;
    vi.spyOn(pcAccountApi, "sipCapability").mockImplementation(async () => {
      capabilityCalls += 1;
      if (capabilityCalls === 1) return capability();
      return reconnectCapability.promise;
    });
    const plans = vi.spyOn(pcPlanApi, "plans").mockImplementation(async () =>
      latest
        ? { asOfDate: "2026-12-25", plans: [newOverview.summary] }
        : { asOfDate: "2026-12-18", plans: [oldOverview.summary] }
    );
    vi.spyOn(pcPlanApi, "plan").mockImplementation(async () =>
      latest ? newOverview.detail : oldOverview.detail
    );
    vi.spyOn(pcPlanApi, "batch").mockImplementation(async () =>
      latest ? newBatch : oldBatch
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).getByText("¥1,000")).toBeInTheDocument();
    await user.click(within(grid).getAllByRole("row")[1]);
    expect(await screen.findByText("自动入账份额 834.03 份")).toBeInTheDocument();
    await waitFor(() => expect(readPcPlanDetailCache(1, "sp_offline")?.savedAt).toBe(now));
    expect(readPcPlanOverviewCache(1)?.savedAt).toBe(now);
    expect(plans).toHaveBeenCalledTimes(1);

    setOnline(false);
    await act(async () => {
      window.dispatchEvent(new Event("offline"));
    });
    expect(await screen.findByText(/当前仅显示账号云端最后成功缓存/)).toBeInTheDocument();
    expect(screen.getByText(/离线只读缓存 · 最后成功更新/)).toBeInTheDocument();
    expect(within(screen.getByRole("grid")).getByText("¥1,000")).toBeInTheDocument();
    await new Promise((resolve) => window.setTimeout(resolve, 20));
    expect(plans).toHaveBeenCalledTimes(1);

    latest = true;
    now = 1_766_100_000_000;
    setOnline(true);
    await act(async () => {
      window.dispatchEvent(new Event("online"));
    });
    await waitFor(() => expect(session).toHaveBeenCalledTimes(2));
    expect(plans).toHaveBeenCalledTimes(1);

    await act(async () => {
      reconnectCapability.resolve(capability());
    });
    await waitFor(() => {
      expect(within(screen.getByRole("grid")).getByText("¥2,000")).toBeInTheDocument();
    });
    expect(within(screen.getByRole("grid")).getByText("12月28日")).toBeInTheDocument();
    await waitFor(() => expect(readPcPlanOverviewCache(1)?.savedAt).toBe(now));
    await waitFor(() => expect(readPcPlanDetailCache(1, "sp_offline")?.savedAt).toBe(now));
    expect(await screen.findByText(/官方净值 1\.220/)).toBeInTheDocument();
    expect(readPcCloudCache(1)?.fetchedAt).toBe(now);
    nowSpy.mockRestore();
  });

  it("T-UI-P-30: shares the mobile hide-money setting across board, plans and drawer", async () => {
    const user = userEvent.setup();
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, "1");
    mockSignedIn();
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).queryByText("¥1,000")).not.toBeInTheDocument();
    expect(screen.getByText("每月18日")).toBeInTheDocument();
    expect(screen.getAllByLabelText("金额已隐藏").length).toBeGreaterThan(0);

    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(await within(drawer).findByText("自动入账份额", { exact: false })).toBeInTheDocument();
    expect(within(drawer).queryByText(/934\.03 份/)).not.toBeInTheDocument();
    expect(within(drawer).getAllByText("0.001").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "显示金额" }));
    expect(localStorage.getItem(MOBILE_HIDE_MONEY_KEY)).toBe("0");
    expect(within(screen.getByRole("grid")).getByText("¥1,000")).toBeInTheDocument();
    expect(await screen.findByText("934.03 份", { selector: "dd *, dd" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "隐藏金额" })).toBeInTheDocument();
  });

  it("T-UI-P-29: a 403 disabled read clears cloud, plan, detail, selection and mobile session caches", async () => {
    const user = userEvent.setup();
    const overview = sipPlanOverview({ planId: "sp_disabled" });
    const current = account();
    localStorage.setItem(MOBILE_STORED_SESSION_KEY, JSON.stringify({
      user: { id: current.userId, phoneMasked: current.phoneMasked }
    }));
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: current
    });
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());
    vi.spyOn(pcAccountApi, "sipCapability")
      .mockResolvedValueOnce(capability())
      .mockRejectedValueOnce(new ApiError("账号已停用，请联系管理员。", 403, "account_disabled"));
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({ planId: "sp_disabled" })
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    await user.click(within(grid).getAllByRole("row")[1]);
    await waitFor(() => expect(readPcPlanDetailCache(1, "sp_disabled")).not.toBeNull());
    expect(readPcSelectedPlanId(1)).toBe("sp_disabled");

    await user.click(screen.getByRole("button", { name: "刷新云端" }));
    expect(await screen.findByRole("heading", { name: "账号已停用" })).toBeInTheDocument();
    expect(screen.queryByText("云端成长混合")).not.toBeInTheDocument();
    expect(screen.queryByText("¥1,000")).not.toBeInTheDocument();
    expect(readPcCloudCache(1)).toBeNull();
    expect(readPcPlanOverviewCache(1)).toBeNull();
    expect(readPcPlanDetailCache(1, "sp_disabled")).toBeNull();
    expect(readPcSelectedPlanId(1)).toBeNull();
    expect(localStorage.getItem(MOBILE_STORED_SESSION_KEY)).toBeNull();
    expect(readLastPcAccount()).toBeNull();
  });

  it("keeps a cached account readable when the session check rejects with 401", async () => {
    const current = account();
    const overview = sipPlanOverview({ planId: "sp_reauth" });
    writeLastPcAccount(current);
    writePcCloudCache(current, workspace(), capability());
    writePcPlanOverviewCache(1, {
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    writePcPlanDetailCache(1, {
      asOfDate: "2026-12-18",
      plan: overview.detail
    });
    writePcSelectedPlanId(1, "sp_reauth");
    vi.spyOn(pcAccountApi, "session").mockRejectedValue(
      new ApiError("登录已过期，请重新登录。", 401, "unauthorized")
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByRole("button", { name: "重新登录" })).toBeInTheDocument();
    expect(screen.getByRole("grid", { name: "云端定投计划表" })).toBeInTheDocument();
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
    expect(readPcPlanOverviewCache(1)).not.toBeNull();
    expect(readPcPlanDetailCache(1, "sp_reauth")).not.toBeNull();
  });

  it("treats a single overview 404 as a read failure and keeps the PC view read-only", async () => {
    mockSignedIn([]);
    vi.mocked(pcPlanApi.plans).mockRejectedValue(
      new ApiError("计划不存在。", 404, "sip_plan_not_found")
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByText("计划总览读取失败：计划不存在。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "打开手机网页版" })).toBeInTheDocument();
    expect(screen.getByText(/新建或管理定投计划请到手机网页版/)).toBeInTheDocument();
    expect(screen.queryByText(/定投计划暂未开放/)).not.toBeInTheDocument();
  });

  it("T-UI-P-33: PC and mobile render the same next date, latest batch and automatic result", async () => {
    const overview = sipPlanOverview({
      planId: "sp_cross",
      amount: "1000",
      nextDate: "2026-12-25"
    });
    const current = account();
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: current
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());
    vi.spyOn(sipApi, "capability").mockResolvedValue(capability());
    vi.spyOn(sipApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(sipApi, "batch").mockResolvedValue(
      sipBatchDetailResponse({ planId: "sp_cross" })
    );
    vi.spyOn(sipApi, "batches").mockResolvedValue(
      sipBatchesResponse({ planId: "sp_cross", batches: [sipBatch()] })
    );

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    const pcGrid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(pcGrid).getByText("12月25日")).toBeInTheDocument();
    expect(within(pcGrid).getByText("已自动入账")).toBeInTheDocument();
    expect(within(pcGrid).getByText("¥1,000")).toBeInTheDocument();
    await userEvent.setup().click(within(pcGrid).getAllByRole("row")[1]);
    const pcDrawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(await within(pcDrawer).findByText(/官方净值 1\.198/)).toBeInTheDocument();
    expect(within(pcDrawer).getAllByText(/834\.03 份/).length).toBeGreaterThan(0);

    cleanup();
    localStorage.clear();
    render(
      <SipTestProviders auth={testAuth(1)}>
        <SipPlanDetail planId="sp_cross" />
      </SipTestProviders>
    );
    expect(await screen.findByRole("heading", { name: "计划详情" })).toBeInTheDocument();
    expect(await screen.findByText("下次 12月25日")).toBeInTheDocument();
    expect(screen.getAllByText("已自动入账").length).toBeGreaterThan(0);
    expect(screen.getAllByText(/官方净值 1\.198/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/834\.03 份/).length).toBeGreaterThan(0);
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
  });

  it("T-UI-P-34: completes gate, login and read-only viewing with no PC write path", async () => {
    const user = userEvent.setup();
    const current = account();
    let signedIn = false;
    const overview = sipPlanOverview({
      planId: "sp_flow",
      amount: "100",
      schedule: sipSchedule({ day: 1 })
    });
    vi.spyOn(pcAccountApi, "session").mockImplementation(async () =>
      signedIn ? { state: "authenticated", account: current } : { state: "anonymous" }
    );
    vi.spyOn(pcAccountApi, "login").mockImplementation(async () => {
      signedIn = true;
      return current;
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());
    vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(pcPlanApi, "plan").mockResolvedValue(overview.detail);
    vi.spyOn(pcPlanApi, "batch").mockImplementation(async (planId, effectiveDate) =>
      sipBatchDetailResponse({
        planId,
        batch: sipBatch({ effectiveDate })
      })
    );
    const previewSpy = vi.spyOn(pcPlanApi, "preview");
    const createSpy = vi.spyOn(pcPlanApi, "createPlan");
    const reviseSpy = vi.spyOn(pcPlanApi, "revisePlan");
    const pauseSpy = vi.spyOn(pcPlanApi, "pausePlan");
    const resumeSpy = vi.spyOn(pcPlanApi, "resumePlan");
    const stopSpy = vi.spyOn(pcPlanApi, "stopPlan");
    const notDebitedSpy = vi.spyOn(pcPlanApi, "notDebited");

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    expect(await screen.findByRole("heading", {
      name: "定投只在手机网页版设置，PC 端仅查看"
    })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "注册移动端账号" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "登录移动端账号" }));
    await user.type(screen.getByLabelText("手机号"), "13800138000");
    await user.type(screen.getByLabelText("密码"), "secret123");
    await user.click(screen.getByRole("button", { name: "登录" }));

    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(grid).getByText("¥100")).toBeInTheDocument();
    expect(within(grid).getByText("每月1日")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "打开手机网页版" })).toBeInTheDocument();

    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(await within(drawer).findByText("自动入账份额", { exact: false })).toBeInTheDocument();
    expect(within(drawer).queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /暂停计划|继续计划|编辑未来|停止计划|本期未扣款/ })
    ).not.toBeInTheDocument();
    expect(previewSpy).not.toHaveBeenCalled();
    expect(createSpy).not.toHaveBeenCalled();
    expect(reviseSpy).not.toHaveBeenCalled();
    expect(pauseSpy).not.toHaveBeenCalled();
    expect(resumeSpy).not.toHaveBeenCalled();
    expect(stopSpy).not.toHaveBeenCalled();
    expect(notDebitedSpy).not.toHaveBeenCalled();
  });
});
