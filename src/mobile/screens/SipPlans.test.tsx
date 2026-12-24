import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, sipApi, type SipCapability, type SipPlanListResponse } from "../../api";
import SipPlansDefault from "./SipPlans";
import { MOBILE_HIDE_MONEY_KEY } from "../hideMoney";
import { writeSipCache } from "../sipCache";
import {
  DEFAULT_SIP_CAPABILITY,
  sipCacheData,
  sipPlanOverview
} from "../../test/sipFixtures";
import {
  SipTestProviders,
  testAuth,
  testMobileContext
} from "../../test/sipTestRender";

const Screen = SipPlansDefault;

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

describe("SipPlansScreen", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("reads capability first, then reviews plans and details without confirmation tasks", async () => {
    const order: string[] = [];
    const push = vi.fn();
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockImplementation(async () => {
      order.push("capability");
      return DEFAULT_SIP_CAPABILITY;
    });
    vi.spyOn(sipApi, "plans").mockImplementation(async () => {
      order.push("plans");
      return listResponse([overview]);
    });
    vi.spyOn(sipApi, "plan").mockImplementation(async () => {
      order.push("detail");
      return overview.detail;
    });

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ push })}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("示例成长混合A")).toBeInTheDocument();
    const card = screen.getByRole("article", { name: "示例成长混合A定投计划" });
    expect(screen.getAllByText("¥1,000").length).toBeGreaterThan(0);
    expect(within(card).getByText("每月18日")).toBeInTheDocument();
    expect(within(card).getByText("运行中")).toBeInTheDocument();
    expect(screen.getAllByText(/12月25日/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/已自动入账/).length).toBeGreaterThan(0);
    expect(screen.getByText("934.03 份")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "新建计划" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "新建计划" }));
    expect(push).toHaveBeenCalledWith({ kind: "sip-plan-new" });
    expect(order).toEqual(["capability", "plans", "detail"]);
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试/)).not.toBeInTheDocument();
  });

  it("shows the next execution amount instead of a not-yet-effective new version", async () => {
    const overview = sipPlanOverview({ amount: "2000", nextAmount: "1000" });
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    const card = await screen.findByRole("article", { name: "示例成长混合A定投计划" });
    expect(within(card).getByText("¥1,000")).toBeInTheDocument();
    expect(within(card).queryByText("¥2,000")).not.toBeInTheDocument();
    expect(within(card).getByText(/下一期仍按版本 1 执行/)).toBeInTheDocument();
    expect(within(card).getByText(/新版本 ¥2,000/)).toBeInTheDocument();
  });

  it("keeps existing plans visible read-only when only existing access remains", async () => {
    const capability: SipCapability = {
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: true
    };
    const overview = sipPlanOverview({ status: "paused" });
    vi.spyOn(sipApi, "capability").mockResolvedValue(capability);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("示例成长混合A")).toBeInTheDocument();
    const card = screen.getByRole("article", { name: "示例成长混合A定投计划" });
    expect(within(card).getByText("已暂停")).toBeInTheDocument();
    expect(within(card).getByText("暂停期间不生成新期次")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "新建计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "开启全自动定投" })).not.toBeInTheDocument();
  });

  it("opens the read-only plan detail from a plan card without adding a tab", async () => {
    const push = vi.fn();
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ push })}>
        <Screen />
      </SipTestProviders>
    );

    const card = await screen.findByRole("article", { name: "示例成长混合A定投计划" });
    fireEvent.click(card);
    expect(push).toHaveBeenLastCalledWith({
      kind: "sip-plan-detail",
      planId: overview.detail.plan.planId
    });
    fireEvent.click(within(card).getByRole("button", { name: "查看计算依据与运行记录" }));
    expect(push).toHaveBeenCalledTimes(2);
    expect(push).toHaveBeenLastCalledWith({
      kind: "sip-plan-detail",
      planId: overview.detail.plan.planId
    });
  });

  it("does not call plans when capability closes both entry and existing access", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: false
    });
    const plans = vi.spyOn(sipApi, "plans");

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("定投计划暂未开放")).toBeInTheDocument();
    expect(plans).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "新建计划" })).not.toBeInTheDocument();
  });

  it("never derives a half-open entry from a 404 plan response", async () => {
    const capability = vi.spyOn(sipApi, "capability")
      .mockRejectedValueOnce(new ApiError("定投计划暂未开放。", 404, "sip_entry_unavailable"))
      .mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("定投状态读取失败")).toBeInTheDocument();
    expect(screen.queryByText("定投计划暂未开放")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "重新读取" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
    expect(await screen.findByText("示例成长混合A")).toBeInTheDocument();
    expect(capability).toHaveBeenCalledTimes(2);
  });

  it("shows exactly one create guide in an empty state and opens the create route", async () => {
    const push = vi.fn();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ push })}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("还没有定投计划")).toBeInTheDocument();
    const createButtons = screen.getAllByRole("button", { name: /新建计划|开启全自动定投/ });
    expect(createButtons).toHaveLength(1);
    expect(createButtons[0]).toHaveTextContent("开启全自动定投");

    fireEvent.click(createButtons[0]);
    expect(push).toHaveBeenCalledWith({ kind: "sip-plan-new" });
    expect(screen.queryByRole("dialog", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("does not show a create guide in the empty state when new entry is closed", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: true,
      entryEnabled: false,
      existingAccess: true
    });
    vi.spyOn(sipApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("还没有定投计划")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /新建计划|开启全自动定投/ })).not.toBeInTheDocument();
    expect(screen.getByText(/新入口暂未开放/)).toBeInTheDocument();
  });

  it("renders a non-interactive fixed-size skeleton while loading", async () => {
    const pending = deferred<SipCapability>();
    vi.spyOn(sipApi, "capability").mockReturnValue(pending.promise);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    const skeleton = screen.getByRole("status", { name: "正在读取云端定投计划" });
    expect(skeleton).toHaveAttribute("aria-busy", "true");
    expect(skeleton).toHaveClass("m-sip-skeleton");
    expect(within(skeleton).queryByRole("button")).not.toBeInTheDocument();

    pending.resolve({
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: false
    });
    expect(await screen.findByText("定投计划暂未开放")).toBeInTheDocument();
  });

  it("shows only the cached cloud result offline and hides create actions", async () => {
    const overview = sipPlanOverview({ amount: "1000", shares: "50" });
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [overview]));
    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);
    const capability = vi.spyOn(sipApi, "capability");
    const plans = vi.spyOn(sipApi, "plans");

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("示例成长混合A")).toBeInTheDocument();
    expect(screen.getByText("¥1,000")).toBeInTheDocument();
    expect(screen.getByText("50.00 份")).toBeInTheDocument();
    expect(screen.getAllByText(/离线/).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "新建计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "开启全自动定投" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /保存|确认|入账|扣款/ })).not.toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
    expect(plans).not.toHaveBeenCalled();
  });

  it("keeps the last successful result on failure and lets the user retry", async () => {
    const first = sipPlanOverview({ amount: "1000" });
    const second = sipPlanOverview({ amount: "2000" });
    vi.spyOn(sipApi, "capability")
      .mockResolvedValueOnce(DEFAULT_SIP_CAPABILITY)
      .mockRejectedValueOnce(new ApiError("服务暂时不可用，请稍后重试。", 503, "internal"))
      .mockResolvedValueOnce(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans")
      .mockResolvedValueOnce(listResponse([first]))
      .mockResolvedValueOnce(listResponse([second]));
    vi.spyOn(sipApi, "plan")
      .mockResolvedValueOnce(first.detail)
      .mockResolvedValueOnce(second.detail);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("¥1,000")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "刷新定投计划" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "刷新定投计划" }));
    expect(await screen.findByText(/继续显示上次成功结果/)).toBeInTheDocument();
    expect(screen.getByText("¥1,000")).toBeInTheDocument();
    expect(screen.queryByText("¥2,000")).not.toBeInTheDocument();

    await waitFor(() => expect(screen.getByRole("button", { name: "重新读取" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
    expect(await screen.findByText("¥2,000")).toBeInTheDocument();
    expect(screen.queryByText(/继续显示上次成功结果/)).not.toBeInTheDocument();
  });

  it("applies the shared hide-money preference to list amounts and holdings", async () => {
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, "1");
    const overview = sipPlanOverview();
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([overview]));
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("示例成长混合A")).toBeInTheDocument();
    expect(screen.queryByText("¥1,000")).not.toBeInTheDocument();
    expect(screen.queryByText(/934\.03/)).not.toBeInTheDocument();
    expect(screen.getAllByText("••••").length).toBeGreaterThanOrEqual(3);

    fireEvent.click(screen.getByRole("button", { name: "显示金额" }));
    expect(screen.getByText("¥1,000")).toBeInTheDocument();
    expect(screen.getByText("934.03 份")).toBeInTheDocument();
    expect(localStorage.getItem(MOBILE_HIDE_MONEY_KEY)).toBe("0");
  });

  it("sends 401 users back to login instead of showing cached data as valid", async () => {
    const auth = testAuth(1);
    vi.spyOn(sipApi, "capability").mockRejectedValue(new ApiError("请先登录", 401, "unauthorized"));

    render(
      <SipTestProviders auth={auth}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("登录已失效")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重新登录" }));
    expect(auth?.signOut).toHaveBeenCalledOnce();
  });

  it("shows the account gate without reading capability when no account is signed in", () => {
    const capability = vi.spyOn(sipApi, "capability");

    render(
      <SipTestProviders auth={null}>
        <Screen />
      </SipTestProviders>
    );

    expect(screen.getByText("登录移动端 FundDesk 账号")).toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
  });

  it("does not expose create actions from cached capability before a fresh capability read", async () => {
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, []));
    const pending = deferred<SipCapability>();
    vi.spyOn(sipApi, "capability").mockReturnValue(pending.promise);

    render(
      <SipTestProviders auth={testAuth(1)}>
        <Screen />
      </SipTestProviders>
    );

    expect(await screen.findByText("还没有定投计划")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "开启全自动定投" })).not.toBeInTheDocument();
    pending.reject(new ApiError("请稍后重试", 503, "internal"));
    await waitFor(() => expect(screen.getByText(/本次读取失败/)).toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "开启全自动定投" })).not.toBeInTheDocument();
  });
});
