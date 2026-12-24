import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  type BoardView,
  type SipCapability,
  type SipPlanListItem
} from "../api";
import { pcAccountApi, type PcAccount } from "./account";
import { pcPlanApi } from "./planApi";
import {
  readPcPlanOverviewCache,
  readLastPcAccount,
  writeLastPcAccount,
  writePcCloudCache,
  writePcPlanOverviewCache
} from "./cache";
import { sipPlanOverview } from "../test/sipFixtures";
import PcSipWorkspace from "./PcSipWorkspace";

const { openUrlMock } = vi.hoisted(() => ({ openUrlMock: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: openUrlMock
}));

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
      funds: 3,
      bytes: 1024,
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
    counts: { all: 3, holding: 1, macd: 0, red: 0, snapshots: 0 },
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

async function expandHoldings(user: ReturnType<typeof userEvent.setup>) {
  const toggle = await screen.findByRole("button", { name: /持仓基金列表/ });
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  await user.click(toggle);
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  return toggle;
}

function mockAuthenticated(overrides: {
  account?: PcAccount;
  capability?: SipCapability;
  cloud?: ReturnType<typeof workspace>;
  plans?: SipPlanListItem[];
} = {}) {
  const current = overrides.account ?? account();
  vi.spyOn(pcAccountApi, "session").mockResolvedValue({
    state: "authenticated",
    account: current
  });
  vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(
    overrides.capability ?? capability()
  );
  vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(
    overrides.cloud ?? workspace()
  );
  vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
    asOfDate: "2026-12-18",
    plans: overrides.plans ?? []
  });
  vi.spyOn(pcPlanApi, "plan").mockResolvedValue(sipPlanOverview().detail);
  vi.spyOn(pcPlanApi, "batch").mockRejectedValue(new Error("unexpected batch request"));
  return current;
}

describe("PC SIP-19 account gate and cloud workspace", () => {
  beforeEach(() => {
    setOnline(true);
    localStorage.clear();
    openUrlMock.mockClear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    setOnline(true);
    localStorage.clear();
  });

  it("T-UI-P-02: unauthenticated gate points to the mobile site for signup/SIP setup and exposes no local create", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText }
    });
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({ state: "anonymous" });
    const capabilitySpy = vi.spyOn(pcAccountApi, "sipCapability");
    const workspaceSpy = vi.spyOn(pcAccountApi, "cloudWorkspace");
    const onGoLocal = vi.fn();

    render(<PcSipWorkspace onGoLocal={onGoLocal} />);

    expect(await screen.findByRole("heading", {
      name: "定投只在手机网页版设置，PC 端仅查看"
    })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "打开手机网页版" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "复制手机网页版地址" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "登录移动端账号" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "注册移动端账号" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText(/开启全自动定投/)).not.toBeInTheDocument();
    expect(capabilitySpy).not.toHaveBeenCalled();
    expect(workspaceSpy).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "打开手机网页版" }));
    expect(openUrlMock).toHaveBeenCalledWith("https://fund.52310.cn/?desktop=1");
    await user.click(screen.getByRole("button", { name: "复制手机网页版地址" }));
    expect(writeText).toHaveBeenCalledWith("https://fund.52310.cn");
    expect(await screen.findByText("手机网页版地址已复制。")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "暂不登录，继续使用本地功能" }));
    expect(onGoLocal).toHaveBeenCalledOnce();
  });

  it("T-UI-P-03: logs in with phone, password and handles captcha challenge without QR-only entry", async () => {
    const user = userEvent.setup();
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({ state: "anonymous" });
    const login = vi.spyOn(pcAccountApi, "login")
      .mockRejectedValueOnce(new ApiError("请输入正确的验证码。", 401, "captcha_required", true))
      .mockResolvedValueOnce(account());
    vi.spyOn(pcAccountApi, "captcha").mockResolvedValue({
      ticket: "login-ticket",
      image: "data:image/png;base64,login"
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    await screen.findByRole("heading", {
      name: "定投只在手机网页版设置，PC 端仅查看"
    });
    await user.click(screen.getByRole("button", { name: "登录移动端账号" }));
    await user.type(screen.getByLabelText("手机号"), "13800138000");
    await user.type(screen.getByLabelText("密码"), "secret123");
    await user.click(screen.getByRole("button", { name: "登录" }));

    expect(await screen.findByLabelText("图形验证码")).toBeInTheDocument();
    expect(pcAccountApi.captcha).toHaveBeenCalledWith("login");
    await user.type(screen.getByLabelText("图形验证码"), "12345");
    await user.click(screen.getByRole("button", { name: "登录" }));

    await waitFor(() => expect(login).toHaveBeenLastCalledWith({
      phone: "13800138000",
      password: "secret123",
      captchaTicket: "login-ticket",
      captcha: "12345"
    }));
    expect(await screen.findByRole("heading", { name: "云端账号看板" })).toBeInTheDocument();
    expect(screen.queryByAltText(/扫码/)).not.toBeInTheDocument();
  });

  it("T-UI-P-02: PC login panel has no registration form and directs new users to the mobile site", async () => {
    const user = userEvent.setup();
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({ state: "anonymous" });
    const register = vi.spyOn(pcAccountApi, "register");

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    await screen.findByRole("heading", {
      name: "定投只在手机网页版设置，PC 端仅查看"
    });
    await user.click(screen.getByRole("button", { name: "登录移动端账号" }));

    expect(await screen.findByRole("heading", { name: "登录移动端账号" })).toBeInTheDocument();
    expect(screen.queryByRole("tablist", { name: "账号操作" })).not.toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "注册" })).not.toBeInTheDocument();
    expect(screen.queryByLabelText("邀请码")).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "注册并登录" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "注册移动端账号" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "打开手机网页版" })).toBeInTheDocument();
    expect(screen.getByText(/PC 端不提供注册入口/)).toBeInTheDocument();
    expect(register).not.toHaveBeenCalled();
  });

  it("T-UI-P-04/05: switches to a clearly labelled cloud workspace and keeps local workspace switchable", async () => {
    const user = userEvent.setup();
    mockAuthenticated();
    const onGoLocal = vi.fn();
    render(<PcSipWorkspace onGoLocal={onGoLocal} />);

    expect(await screen.findByText("云端账号工作区")).toBeInTheDocument();
    expect(screen.getByText("138****0001")).toBeInTheDocument();
    expect(screen.getByText(/已切换到云端账号工作区/)).toBeInTheDocument();
    expect(screen.getByText("来源：账号云端工作区")).toBeInTheDocument();
    expect(screen.queryByText("云端成长混合")).not.toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "云端账号持仓只读快照" })).not.toBeInTheDocument();

    const holdingsToggle = screen.getByRole("button", { name: /持仓基金列表/ });
    expect(holdingsToggle).toHaveAttribute("aria-expanded", "false");
    await user.click(holdingsToggle);
    expect(holdingsToggle).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("云端成长混合")).toBeInTheDocument();
    expect(screen.getAllByText("¥120.00").length).toBeGreaterThan(0);
    await user.click(holdingsToggle);
    expect(holdingsToggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("云端成长混合")).not.toBeInTheDocument();
    expect(screen.getByText(/本地账套保持独立，不混算、不互相回写/)).toBeInTheDocument();
    expect(screen.queryByText("本地持仓基金")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "切回本地账套" }));
    expect(onGoLocal).toHaveBeenCalledOnce();
  });

  it("shows an empty holdings hint without a collapse toggle when the cloud board has no holdings", async () => {
    const empty = workspace();
    empty.board.rows = [];
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: account()
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(empty);
    vi.spyOn(pcPlanApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByText("云端账号看板当前没有持仓记录。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /持仓基金列表/ })).not.toBeInTheDocument();
  });

  it("T-UI-P-05: capability combinations gate create and the read-only plan overview", async () => {
    mockAuthenticated({
      capability: capability({ entryEnabled: false, existingAccess: true }),
      plans: [sipPlanOverview().summary]
    });
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    const table = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(within(table).getByText("900001 · 版本 v1")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(within(table).queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "计划只读详情" })).not.toBeInTheDocument();

    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
    writePcPlanOverviewCache(1, {
      asOfDate: "2026-12-18",
      plans: [sipPlanOverview().summary]
    });
    mockAuthenticated({
      capability: capability({ entryEnabled: false, existingAccess: false })
    });
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    expect(await screen.findByText(/当前账号暂未开设定投功能/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("grid", { name: "云端定投计划表" })).not.toBeInTheDocument();
    expect(pcPlanApi.plans).not.toHaveBeenCalled();
    expect(readPcPlanOverviewCache(1)).toBeNull();
  });

  it("T-UI-P-05: the authenticated PC view is read-only, with no create or manage entry", async () => {
    const user = userEvent.setup();
    mockAuthenticated({ plans: [sipPlanOverview().summary] });
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    const grid = await screen.findByRole("grid", { name: "云端定投计划表" });
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "打开手机网页版" })).toBeInTheDocument();
    expect(screen.getByText(/新建或管理定投计划请到手机网页版/)).toBeInTheDocument();
    await user.click(within(grid).getAllByRole("row")[1]);
    const drawer = await screen.findByRole("region", { name: "计划只读详情" });
    expect(within(drawer).queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(within(drawer).getByText(/请到手机网页版「我的 → 定投计划」操作/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    for (const label of ["计划管理", "暂停计划", "继续计划", "编辑未来", "停止计划", "本期未扣款"]) {
      expect(screen.queryByRole("button", { name: label })).not.toBeInTheDocument();
    }
  });

  it("treats a capability 404 as a read error and never infers that the entry is closed", async () => {
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: account()
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockRejectedValue(
      new ApiError("定投计划暂未开放。", 404, "sip_entry_unavailable")
    );
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue(workspace());

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByText(/定投状态读取失败，本次仅显示只读缓存/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重新读取" })).toBeInTheDocument();
    expect(screen.queryByText("当前账号暂未开设定投功能")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
  });

  it("T-UI-P-06: logout exits only this device, keeps the cloud plan running and removes cached amounts", async () => {
    const user = userEvent.setup();
    const current = mockAuthenticated();
    vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByRole("heading", { name: "云端账号看板" })).toBeInTheDocument();
    await expandHoldings(user);
    expect(screen.getByText("云端成长混合")).toBeInTheDocument();
    expect(localStorage.getItem(`funddesk.pc.cloud.v1:${current.userId}`)).not.toBeNull();
    await user.click(screen.getByRole("button", { name: "退出登录" }));

    await waitFor(() => expect(pcAccountApi.logout).toHaveBeenCalledOnce());
    expect(await screen.findByText(/云端定投计划继续运行/)).toBeInTheDocument();
    expect(screen.queryByText("138****0001")).not.toBeInTheDocument();
    expect(screen.queryByText("云端成长混合")).not.toBeInTheDocument();
    expect(localStorage.getItem(`funddesk.pc.cloud.v1:${current.userId}`)).toBeNull();
    expect(readLastPcAccount()).toBeNull();
  });

  it("T-UI-P-08: offline shows only the cached cloud workspace with timestamp and no create controls", async () => {
    const user = userEvent.setup();
    const current = account();
    writeLastPcAccount(current);
    writePcCloudCache(current, workspace(), capability({ entryEnabled: true }), 1_766_000_000_000);
    setOnline(false);
    const session = vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: current
    });
    const capabilitySpy = vi.spyOn(pcAccountApi, "sipCapability");
    const workspaceSpy = vi.spyOn(pcAccountApi, "cloudWorkspace");

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByText(/当前仅显示账号云端最后成功缓存/)).toBeInTheDocument();
    await expandHoldings(user);
    expect(screen.getByText("云端成长混合")).toBeInTheDocument();
    expect(screen.getByText(/最后成功更新/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "进入既有计划只读区域" })).not.toBeInTheDocument();
    expect(session).not.toHaveBeenCalled();
    expect(capabilitySpy).not.toHaveBeenCalled();
    expect(workspaceSpy).not.toHaveBeenCalled();

    const freshAccount = account();
    const freshCapability = deferred<SipCapability>();
    const plansSpy = vi.spyOn(pcPlanApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: []
    });
    session.mockResolvedValue({ state: "authenticated", account: freshAccount });
    capabilitySpy.mockReturnValue(freshCapability.promise);
    workspaceSpy.mockResolvedValue(workspace());
    setOnline(true);
    await act(async () => {
      window.dispatchEvent(new Event("online"));
    });
    await waitFor(() => expect(session).toHaveBeenCalledTimes(1));
    expect(plansSpy).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    await act(async () => {
      freshCapability.resolve(capability({ entryEnabled: true, existingAccess: true }));
    });
    expect(await screen.findByText(/请到手机网页版「我的 → 定投计划」新建/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
  });

  it("T-UI-P-09: a 401 keeps cached data readable, prompts re-login and does not auto-retry writes", async () => {
    const user = userEvent.setup();
    const current = mockAuthenticated();
    const logout = vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
    const capabilitySpy = vi.spyOn(pcAccountApi, "sipCapability")
      .mockResolvedValueOnce(capability())
      .mockRejectedValueOnce(new ApiError("登录已过期，请重新登录。", 401, "unauthorized"));
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    await expandHoldings(user);
    expect(screen.getByText("云端成长混合")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "刷新云端" }));

    expect(await screen.findByRole("button", { name: "重新登录" })).toBeInTheDocument();
    expect(screen.getByText("云端成长混合")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "计划管理" })).not.toBeInTheDocument();
    expect(screen.getByText(/缓存只读，不会自动重试写操作/)).toBeInTheDocument();
    expect(capabilitySpy).toHaveBeenCalledTimes(2);
    expect(logout).not.toHaveBeenCalled();
    expect(localStorage.getItem(`funddesk.pc.cloud.v1:${current.userId}`)).not.toBeNull();

    await act(async () => {
      window.dispatchEvent(new Event("online"));
    });
    await new Promise((resolve) => window.setTimeout(resolve, 20));
    expect(capabilitySpy).toHaveBeenCalledTimes(2);
  });

  it("T-UI-P-10 / T-SEC-03: switching account revokes current session and removes previous caches", async () => {
    const user = userEvent.setup();
    const first = account(1, "138****0001");
    const second = account(2, "139****0002", 7);
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: first
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue(capability());
    vi.spyOn(pcAccountApi, "cloudWorkspace")
      .mockResolvedValueOnce(workspace("第一账号基金", "900001", 3))
      .mockResolvedValueOnce(workspace("第二账号基金", "900002", 7));
    const logout = vi.spyOn(pcAccountApi, "logout").mockResolvedValue(undefined);
    const login = vi.spyOn(pcAccountApi, "login").mockResolvedValue(second);

    render(<PcSipWorkspace onGoLocal={vi.fn()} />);
    await expandHoldings(user);
    expect(screen.getByText("第一账号基金")).toBeInTheDocument();
    expect(localStorage.getItem("funddesk.pc.cloud.v1:1")).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "切换账号" }));
    await waitFor(() => expect(logout).toHaveBeenCalledOnce());
    expect(localStorage.getItem("funddesk.pc.cloud.v1:1")).toBeNull();
    expect(await screen.findByRole("heading", { name: "登录移动端账号" })).toBeInTheDocument();

    await user.type(screen.getByLabelText("手机号"), "13900139000");
    await user.type(screen.getByLabelText("密码"), "second123");
    await user.click(screen.getByRole("button", { name: "登录" }));

    await waitFor(() => expect(login).toHaveBeenCalledOnce());
    await expandHoldings(user);
    expect(screen.getByText("第二账号基金")).toBeInTheDocument();
    expect(screen.queryByText("第一账号基金")).not.toBeInTheDocument();
    expect(screen.queryByText("138****0001")).not.toBeInTheDocument();
    expect(screen.getByText("139****0002")).toBeInTheDocument();
    expect(localStorage.getItem("funddesk.pc.cloud.v1:1")).toBeNull();
    expect(localStorage.getItem("funddesk.pc.cloud.v1:2")).not.toBeNull();
  });

  it("shows account-disabled state without stale amounts or write entry", async () => {
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "disabled",
      message: "账号已停用，请联系管理员。"
    });
    render(<PcSipWorkspace onGoLocal={vi.fn()} />);

    expect(await screen.findByRole("heading", { name: "账号已停用" })).toBeInTheDocument();
    expect(screen.getByText(/不显示旧账号金额或计划/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
  });
});
