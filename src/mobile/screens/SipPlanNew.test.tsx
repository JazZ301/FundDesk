import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  api,
  sipApi,
  type FundFeeRate,
  type SipCapability,
  type SipPlanDetailResponse,
  type SipPlanListResponse,
  type SipScheduleView
} from "../../api";
import SipPlanNewDefault from "./SipPlanNew";
import { MOBILE_HIDE_MONEY_KEY } from "../hideMoney";
import { isValidSipIdempotencyKey } from "../sipForm";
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
import type { MobileContextValue } from "../context";

const Screen = SipPlanNewDefault;

function listResponse(plans: ReturnType<typeof sipPlanOverview>[] = []): SipPlanListResponse {
  return {
    asOfDate: "2026-12-18",
    plans: plans.map((item) => item.summary)
  };
}

function previewOf(overrides: {
  effectiveDate?: string | null;
  scheduledDates?: string[];
  amount?: string;
  feeRate?: string;
} = {}) {
  if (overrides.effectiveDate === null) {
    return { asOfDate: "2026-12-18", nextExecution: null };
  }
  return {
    asOfDate: "2026-12-18",
    nextExecution: {
      effectiveDate: overrides.effectiveDate ?? "2026-12-28",
      scheduledDates: overrides.scheduledDates ?? [overrides.effectiveDate ?? "2026-12-28"],
      planVersion: 1,
      amount: overrides.amount ?? "100",
      feeRate: overrides.feeRate ?? "0"
    }
  };
}

function mockSipReads(plans = [] as ReturnType<typeof sipPlanOverview>[]) {
  const capability = vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
  const list = vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse(plans));
  const detail = vi.spyOn(sipApi, "plan").mockImplementation(async (planId: string) => {
    const match = plans.find((item) => item.detail.plan.planId === planId);
    if (!match) throw new Error(`missing detail fixture for ${planId}`);
    return match.detail;
  });
  const preview = vi.spyOn(sipApi, "preview").mockResolvedValue(previewOf());
  const createPlan = vi.spyOn(sipApi, "createPlan").mockResolvedValue(sipPlanOverview().detail);
  const fundFeeRate = vi.spyOn(api, "fundFeeRate").mockImplementation(
    async (code: string) => ({ code })
  );
  return { capability, list, detail, preview, createPlan, fundFeeRate };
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

function renderScreen(options: {
  fundCode?: string;
  auth?: ReturnType<typeof testAuth> | null;
  mobile?: MobileContextValue;
} = {}) {
  const mobile = options.mobile ?? testMobileContext();
  const view = render(
    <SipTestProviders
      auth={options.auth === undefined ? testAuth(1) : options.auth}
      mobile={mobile}
    >
      <Screen fundCode={options.fundCode} />
    </SipTestProviders>
  );
  return { ...view, mobile };
}

async function waitForForm() {
  return await screen.findByLabelText("每期金额");
}

function submitButton() {
  return screen.getByRole("button", { name: "开启全自动定投" });
}

describe("SipPlanNewScreen", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-18T04:00:00.000Z"));
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("prefills the fund when opened from fund detail", async () => {
    const { createPlan } = mockSipReads();
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    expect(screen.getByLabelText("基金代码")).toHaveValue("900001");
    expect(screen.getByText("已选基金：示例成长混合A（900001）")).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    fireEvent.click(submitButton());
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
    expect(createPlan.mock.calls[0][0].fundCode).toBe("900001");
  });

  it("prefills the estimated fee rate from the public fund fee and sends it by default", async () => {
    const { createPlan, fundFeeRate } = mockSipReads();
    fundFeeRate.mockResolvedValue({
      code: "900001",
      purchaseFee: "0.12%",
      originalFee: "1.20%",
      feeRate: "0.0012",
      feeSource: "purchase"
    });
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    await waitFor(() => expect(screen.getByLabelText("预计费率")).toHaveValue("0.0012"));
    expect(fundFeeRate).toHaveBeenCalledWith("900001");
    expect(screen.getByText(
      "已按公开优惠申购费率预填 0.0012（0.12%，原费率 1.20%），可按实际平台修改。"
    )).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    fireEvent.click(submitButton());
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
    expect(createPlan.mock.calls[0][0].feeRate).toBe("0.0012");
  });

  it("uses the original fund-company fee when no discounted fee is published", async () => {
    const { fundFeeRate, createPlan } = mockSipReads();
    fundFeeRate.mockResolvedValue({
      code: "900001",
      originalFee: "1.20%",
      feeRate: "0.012",
      feeSource: "original"
    });
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    await waitFor(() => expect(screen.getByLabelText("预计费率")).toHaveValue("0.012"));
    expect(screen.getByText("已按基金公司原申购费率预填 0.012（1.20%），可按实际平台修改。"))
      .toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    fireEvent.click(submitButton());
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
    expect(createPlan.mock.calls[0][0].feeRate).toBe("0.012");
  });

  it("keeps a manually entered fee rate when the public fee arrives later", async () => {
    const { fundFeeRate } = mockSipReads();
    const pending = deferred<FundFeeRate>();
    fundFeeRate.mockReturnValue(pending.promise);
    renderScreen({ fundCode: "900001" });
    await waitForForm();

    fireEvent.change(screen.getByLabelText("预计费率"), { target: { value: "0.0015" } });
    await act(async () => {
      pending.resolve({
        code: "900001",
        purchaseFee: "0.12%",
        originalFee: "1.20%",
        feeRate: "0.0012",
        feeSource: "purchase"
      });
    });

    expect(await screen.findByText(
      "未使用公开费率：公开优惠申购费率 0.12% 对应 0.0012，原费率 1.20%，可按需改回。"
    )).toBeInTheDocument();
    expect(screen.getByLabelText("预计费率")).toHaveValue("0.0015");
  });

  it("updates the auto-filled fee when switching funds and clears it when none is published", async () => {
    const { fundFeeRate } = mockSipReads();
    fundFeeRate.mockImplementation(async (code: string) => {
      if (code === "008163") {
        return {
          code,
          purchaseFee: "0.12%",
          originalFee: "1.20%",
          feeRate: "0.0012",
          feeSource: "purchase" as const
        };
      }
      if (code === "110022") {
        return {
          code,
          purchaseFee: "0.15%",
          originalFee: "1.50%",
          feeRate: "0.0015",
          feeSource: "purchase" as const
        };
      }
      return { code };
    });
    renderScreen({ fundCode: "008163" });
    await waitForForm();
    await waitFor(() => expect(screen.getByLabelText("预计费率")).toHaveValue("0.0012"));

    fireEvent.change(screen.getByLabelText("基金代码"), { target: { value: "110022" } });
    await waitFor(() => expect(screen.getByLabelText("预计费率")).toHaveValue("0.0015"));

    fireEvent.change(screen.getByLabelText("基金代码"), { target: { value: "000198" } });
    expect(screen.getByLabelText("预计费率")).toHaveValue("");
    expect(await screen.findByText("暂未取得公开申购费率，可手动填写或留空按 0。"))
      .toBeInTheDocument();
  });

  it("does not block creation when the public fee lookup fails", async () => {
    const { fundFeeRate, createPlan } = mockSipReads();
    fundFeeRate.mockRejectedValue(new Error("network down"));
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    expect(await screen.findByText("公开申购费率读取失败，可手动填写或留空按 0。"))
      .toBeInTheDocument();
    expect(screen.getByLabelText("预计费率")).toHaveValue("");

    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    fireEvent.click(submitButton());
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
    expect("feeRate" in createPlan.mock.calls[0][0]).toBe(false);
  });

  it("lets the 我的/定投计划 flow choose a fund from the board or type a code", async () => {
    const { preview } = mockSipReads();
    renderScreen();
    await waitForForm();
    const fundInput = screen.getByLabelText("基金代码");
    expect(fundInput).toHaveValue("");

    fireEvent.click(submitButton());
    expect(await screen.findByText("请选择或输入基金代码。")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /示例成长混合A/ }));
    expect(fundInput).toHaveValue("900001");
    expect(screen.getByText("已选基金：示例成长混合A（900001）")).toBeInTheDocument();

    fireEvent.change(fundInput, { target: { value: "abc-123" } });
    expect(await screen.findByText("基金代码需为 1–16 位字母或数字。")).toBeInTheDocument();
    fireEvent.change(fundInput, { target: { value: "007300" } });
    expect(screen.queryByText("基金代码需为 1–16 位字母或数字。")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    await waitFor(() => expect(preview).toHaveBeenCalled());
    expect(preview.mock.calls.at(-1)?.[0].fundCode).toBe("007300");
  });

  it("blocks empty, zero, negative, non-numeric, over-precision and over-limit amounts", async () => {
    const { createPlan, preview } = mockSipReads();
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    const amount = screen.getByLabelText("每期金额");

    fireEvent.click(submitButton());
    expect(await screen.findByText("请输入每期金额。")).toBeInTheDocument();
    expect(createPlan).not.toHaveBeenCalled();

    const cases: Array<[string, string]> = [
      ["0", "金额必须大于 0。"],
      ["-5", "金额需为大于 0 的数字，不能包含负号、字母或百分号。"],
      ["abc", "金额需为大于 0 的数字，不能包含负号、字母或百分号。"],
      ["12.345", "金额最多保留 2 位小数。"],
      ["100000000", "金额不能超过 99999999.99。"],
      ["1e3", "金额需为大于 0 的数字，不能包含负号、字母或百分号。"]
    ];
    for (const [value, message] of cases) {
      fireEvent.change(amount, { target: { value } });
      expect(await screen.findByText(message)).toBeInTheDocument();
      fireEvent.click(submitButton());
      expect(createPlan).not.toHaveBeenCalled();
    }
    expect(preview).not.toHaveBeenCalled();
  });

  it("controls precision and blocks submit during Chinese IME composition", async () => {
    const { createPlan, preview } = mockSipReads();
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    const form = screen.getByRole("form", { name: "新建定投计划表单" });
    const amount = screen.getByLabelText("每期金额");
    const feeRate = screen.getByLabelText("预计费率");

    fireEvent.change(amount, { target: { value: "100.555" } });
    fireEvent.change(feeRate, { target: { value: "0.1234567" } });
    fireEvent.click(submitButton());
    expect(await screen.findByText("金额最多保留 2 位小数。")).toBeInTheDocument();
    expect(screen.getByText("费率最多保留 6 位小数。")).toBeInTheDocument();
    expect(createPlan).not.toHaveBeenCalled();
    expect(preview).not.toHaveBeenCalled();

    fireEvent.change(feeRate, { target: { value: "1" } });
    expect(await screen.findByText("费率必须小于 1；0.15% 请填写 0.0015。")).toBeInTheDocument();
    fireEvent.change(feeRate, { target: { value: "0.0015" } });
    fireEvent.change(amount, { target: { value: "100" } });
    expect(await screen.findByText(/下一次实际执行/)).toBeInTheDocument();

    fireEvent.compositionStart(amount);
    fireEvent.change(amount, { target: { value: "一百" } });
    const enterResult = fireEvent.keyDown(amount, { key: "Enter", keyCode: 229 });
    expect(enterResult).toBe(false);
    fireEvent.submit(form);
    expect(createPlan).not.toHaveBeenCalled();

    fireEvent.compositionEnd(amount);
    fireEvent.change(amount, { target: { value: "100" } });
    fireEvent.click(submitButton());
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
    const [payload, key] = createPlan.mock.calls[0];
    expect(payload.amount).toBe("100");
    expect(typeof payload.amount).toBe("string");
    expect(typeof payload.feeRate).toBe("string");
    expect(payload.feeRate).toBe("0.0015");
    expect(payload.schedule).toEqual({
      frequency: "monthly",
      weekday: null,
      day: 1,
      startDate: "2026-12-18",
      endDate: null
    });
    expect(isValidSipIdempotencyKey(key)).toBe(true);
  });

  it("shows only the four Alipay frequencies with daily rules and bounded period fields", async () => {
    mockSipReads();
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    const group = screen.getByRole("radiogroup", { name: "定投周期" });
    const radios = within(group).getAllByRole("radio");
    expect(radios).toHaveLength(4);
    expect(radios.map((radio) => radio.closest("label")?.textContent?.trim())).toEqual([
      "每日",
      "每周",
      "每两周",
      "每月"
    ]);
    expect(screen.queryByText(/每季度|每年|季度定投/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("每月日期")).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup", { name: "每周定投日" })).not.toBeInTheDocument();

    fireEvent.click(within(group).getByRole("radio", { name: "每日" }));
    expect(screen.getByText(/每个自然日都是计划日/)).toBeInTheDocument();
    expect(screen.getByText(/非工作日自动顺延到下一个适用工作日/)).toBeInTheDocument();
    expect(screen.getByText(/顺延后重合时只执行一次/)).toBeInTheDocument();
    expect(screen.queryByLabelText("每月日期")).not.toBeInTheDocument();

    fireEvent.click(within(group).getByRole("radio", { name: "每周" }));
    const weekdays = within(screen.getByRole("radiogroup", { name: "每周定投日" }))
      .getAllByRole("radio");
    expect(weekdays).toHaveLength(5);
    expect(weekdays.map((radio) => radio.closest("label")?.textContent?.trim())).toEqual([
      "周一",
      "周二",
      "周三",
      "周四",
      "周五"
    ]);
    expect(screen.queryByRole("radio", { name: "周六" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "周日" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "周四" }));
    expect(screen.queryByText(/锚定星期/)).not.toBeInTheDocument();

    fireEvent.click(within(group).getByRole("radio", { name: "每两周" }));
    expect(screen.getByText(/锚定星期：周四/)).toBeInTheDocument();
    expect(screen.getByText(/按开始日期所在周锚定/)).toBeInTheDocument();

    fireEvent.click(within(group).getByRole("radio", { name: "每月" }));
    const daySelect = screen.getByLabelText("每月日期");
    const options = within(daySelect).getAllByRole("option");
    expect(options).toHaveLength(28);
    expect(options[0]).toHaveTextContent("1 日");
    expect(options[27]).toHaveTextContent("28 日");
    expect(within(daySelect).queryByRole("option", { name: /29 日/ })).not.toBeInTheDocument();
    expect(within(daySelect).queryByRole("option", { name: /31 日/ })).not.toBeInTheDocument();
  });

  it("submits mutually exclusive schedule fields for all four frequencies", async () => {
    const cases: Array<{
      label: string;
      frequency: SipScheduleView["frequency"];
      prepare?: () => Promise<void> | void;
      assert: (schedule: SipScheduleView) => void;
    }> = [
      {
        label: "每日",
        frequency: "daily",
        assert: (schedule) => {
          expect(schedule.weekday).toBeNull();
          expect(schedule.day).toBeNull();
        }
      },
      {
        label: "每周",
        frequency: "weekly",
        prepare: () => {
          fireEvent.click(screen.getByRole("radio", { name: "周三" }));
        },
        assert: (schedule) => {
          expect(schedule.weekday).toBe(3);
          expect(schedule.day).toBeNull();
        }
      },
      {
        label: "每两周",
        frequency: "biweekly",
        prepare: () => {
          fireEvent.click(screen.getByRole("radio", { name: "周五" }));
        },
        assert: (schedule) => {
          expect(schedule.weekday).toBe(5);
          expect(schedule.day).toBeNull();
        }
      },
      {
        label: "每月",
        frequency: "monthly",
        prepare: () => {
          fireEvent.change(screen.getByLabelText("每月日期"), { target: { value: "18" } });
        },
        assert: (schedule) => {
          expect(schedule.weekday).toBeNull();
          expect(schedule.day).toBe(18);
        }
      }
    ];
    for (const item of cases) {
      cleanup();
      vi.restoreAllMocks();
      const { createPlan } = mockSipReads();
      renderScreen({ fundCode: "900001" });
      await waitForForm();
      fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
      fireEvent.click(
        within(screen.getByRole("radiogroup", { name: "定投周期" }))
          .getByRole("radio", { name: item.label })
      );
      await item.prepare?.();
      fireEvent.click(submitButton());
      await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
      const [payload] = createPlan.mock.calls[0];
      expect(payload.schedule.frequency).toBe(item.frequency);
      expect(payload.schedule.startDate).toBe("2026-12-18");
      expect(payload.schedule.endDate).toBeNull();
      item.assert(payload.schedule);
    }
  });

  it("renders the server-provided next execution preview and merged plan days", async () => {
    const { preview } = mockSipReads();
    preview.mockResolvedValue({
      asOfDate: "2026-12-18",
      nextExecution: {
        effectiveDate: "2026-12-21",
        scheduledDates: ["2026-12-19", "2026-12-20", "2026-12-21"],
        planVersion: 1,
        amount: "100",
        feeRate: "0"
      }
    });
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });

    expect(await screen.findByText("下一次实际执行：")).toBeInTheDocument();
    expect(screen.getByText("12月21日")).toBeInTheDocument();
    expect(screen.getByText(/包含原计划日\s*12月19日、12月20日、12月21日，顺延重合只执行一次/))
      .toBeInTheDocument();

    const [payload] = preview.mock.calls.at(-1) ?? [];
    expect(payload?.amount).toBe("100");
    expect(payload?.schedule).toEqual({
      frequency: "monthly",
      weekday: null,
      day: 1,
      startDate: "2026-12-18",
      endDate: null
    });
  });

  it("falls back to system scheduling when preview is null or fails, without blocking creation", async () => {
    const { preview, createPlan } = mockSipReads();
    preview.mockResolvedValueOnce(previewOf({ effectiveDate: null }));
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    expect(await screen.findByText("以系统排期为准")).toBeInTheDocument();
    expect(screen.getByText(/创建后由云端排期确定/)).toBeInTheDocument();

    preview.mockRejectedValueOnce(new Error("network down"));
    fireEvent.change(screen.getByLabelText("预计费率"), { target: { value: "0.001" } });
    expect(await screen.findByText(/预览暂不可用，以系统排期为准；不影响创建/)).toBeInTheDocument();

    fireEvent.click(submitButton());
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(1));
  });

  it("locks repeated clicks, reuses the same idempotency key on retry, and keeps the form on failure", async () => {
    const createdOverview = sipPlanOverview({
      planId: "sp_abcdefabcdefabcdefabcdef",
      amount: "200"
    });
    const { list, detail, createPlan } = mockSipReads();
    list.mockReset();
    list.mockResolvedValueOnce(listResponse([]))
      .mockResolvedValue(listResponse([createdOverview]));
    detail.mockReset();
    detail.mockResolvedValue(createdOverview.detail);

    let rejectFirst!: (reason: unknown) => void;
    let rejectSecond!: (reason: unknown) => void;
    let resolveThird!: (value: SipPlanDetailResponse) => void;
    createPlan
      .mockImplementationOnce(() => new Promise((_resolve, reject) => { rejectFirst = reject; }))
      .mockImplementationOnce(() => new Promise((_resolve, reject) => { rejectSecond = reject; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveThird = resolve; }));

    const mobile = testMobileContext();
    renderScreen({ fundCode: "900001", mobile });
    await waitForForm();
    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });
    const submit = submitButton();

    fireEvent.click(submit);
    fireEvent.click(submit);
    fireEvent.click(submit);
    expect(createPlan).toHaveBeenCalledTimes(1);
    expect(submit).toBeDisabled();
    expect(submit).toHaveTextContent("正在创建…");
    const firstKey = createPlan.mock.calls[0][1];
    expect(isValidSipIdempotencyKey(firstKey)).toBe(true);
    expect(createPlan.mock.calls[0][0].amount).toBe("100");

    await act(async () => {
      rejectFirst(new ApiError("服务暂时不可用，请稍后重试。", 503, "sip_service_unavailable"));
    });
    expect(await screen.findByText("服务暂时不可用，请稍后重试。")).toBeInTheDocument();
    expect(screen.getByLabelText("每期金额")).toHaveValue("100");
    expect(screen.queryByText("已开启全自动定投")).not.toBeInTheDocument();
    expect(submit).toBeEnabled();

    fireEvent.click(submit);
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(2));
    const secondKey = createPlan.mock.calls[1][1];
    expect(secondKey).toBe(firstKey);
    expect(createPlan.mock.calls[1][0]).toEqual(createPlan.mock.calls[0][0]);
    await act(async () => {
      rejectSecond(new ApiError(
        "金额必须大于 0、不超过 2 位小数且不超过 99999999.99。",
        400,
        "sip_invalid_amount"
      ));
    });
    expect(
      await screen.findByText("金额必须大于 0、不超过 2 位小数且不超过 99999999.99。")
    ).toBeInTheDocument();
    expect(screen.getByLabelText("每期金额")).toHaveValue("100");

    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "200" } });
    fireEvent.click(submit);
    await waitFor(() => expect(createPlan).toHaveBeenCalledTimes(3));
    const thirdKey = createPlan.mock.calls[2][1];
    expect(thirdKey).not.toBe(firstKey);
    expect(isValidSipIdempotencyKey(thirdKey)).toBe(true);
    expect(createPlan.mock.calls[2][0].amount).toBe("200");
    await act(async () => {
      resolveThird(createdOverview.detail);
    });

    expect(await screen.findByText("已开启全自动定投")).toBeInTheDocument();
    expect(screen.getByText(/云端账号/)).toBeInTheDocument();
    expect(screen.getByText(/自动运行并更新持仓/)).toBeInTheDocument();
    expect(screen.getByText("¥200")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试/)).not.toBeInTheDocument();
    expect(mobile.toast).toHaveBeenCalledWith("定投计划已创建，云端将自动运行");
    await waitFor(() => {
      expect(list).toHaveBeenCalledTimes(2);
      const cached = JSON.parse(localStorage.getItem("funddesk.mobile.sip.v1:1") ?? "{}");
      expect(cached.plans?.[0]?.summary?.planId).toBe("sp_abcdefabcdefabcdefabcdef");
    });
  });

  it("refreshes the account plan cache after a successful create", async () => {
    const createdOverview = sipPlanOverview({
      planId: "sp_111111111111111111111111",
      amount: "300"
    });
    const { list, detail, createPlan } = mockSipReads();
    list.mockReset();
    list.mockResolvedValueOnce(listResponse([])).mockResolvedValue(listResponse([createdOverview]));
    detail.mockReset();
    detail.mockResolvedValue(createdOverview.detail);
    createPlan.mockResolvedValue(createdOverview.detail);

    renderScreen({ fundCode: "900001" });
    await waitForForm();
    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "300" } });
    fireEvent.click(submitButton());
    expect(await screen.findByText("已开启全自动定投")).toBeInTheDocument();
    await waitFor(() => {
      const cached = JSON.parse(localStorage.getItem("funddesk.mobile.sip.v1:1") ?? "{}");
      expect(cached.plans).toHaveLength(1);
      expect(cached.plans[0].summary.planId).toBe("sp_111111111111111111111111");
      expect(cached.plans[0].detail.plan.amount).toBe("300");
    });
    expect(detail).toHaveBeenCalledWith("sp_111111111111111111111111");
  });

  it("respects global hide-money on the amount input and preview, and persists toggles", async () => {
    mockSipReads();
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, "1");
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    const amount = screen.getByLabelText("每期金额");
    expect(amount).toHaveAttribute("type", "password");

    fireEvent.change(amount, { target: { value: "100" } });
    expect(await screen.findByText("••••")).toBeInTheDocument();
    expect(screen.queryByText("¥100")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "显示金额" }));
    expect(amount).toHaveAttribute("type", "text");
    expect(await screen.findByText("¥100")).toBeInTheDocument();
    expect(localStorage.getItem(MOBILE_HIDE_MONEY_KEY)).toBe("0");
  });

  it("blocks creation offline with only a cached entry-enabled snapshot", async () => {
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, []));
    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);
    const capability = vi.spyOn(sipApi, "capability");
    const preview = vi.spyOn(sipApi, "preview");
    const createPlan = vi.spyOn(sipApi, "createPlan");

    renderScreen({ fundCode: "900001" });
    expect(await screen.findByText("当前离线")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "开启全自动定投" })).not.toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
    expect(preview).not.toHaveBeenCalled();
    expect(createPlan).not.toHaveBeenCalled();
  });

  it("shows the offline gate without a cache and makes no requests", async () => {
    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);
    const capability = vi.spyOn(sipApi, "capability");
    renderScreen({ fundCode: "900001" });
    expect(await screen.findByText("当前离线")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
  });

  it("keeps creation hidden when entry is disabled even if existing access remains", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: true
    });
    const plans = vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([]));
    const preview = vi.spyOn(sipApi, "preview");
    renderScreen({ fundCode: "900001" });
    expect(await screen.findByText("暂不能新建计划")).toBeInTheDocument();
    expect(screen.getByText(/既有计划仍会由云端继续运行/)).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(plans).toHaveBeenCalledTimes(1);
    expect(preview).not.toHaveBeenCalled();
  });

  it("shows not-yet-open when both entry and existing access are closed", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: false
    });
    const plans = vi.spyOn(sipApi, "plans");
    renderScreen({ fundCode: "900001" });
    expect(await screen.findByText("定投计划暂未开放")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(plans).not.toHaveBeenCalled();
  });

  it("does not trust cached entryEnabled before a fresh capability arrives", async () => {
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, []));
    let resolveCapability!: (value: SipCapability) => void;
    vi.spyOn(sipApi, "capability").mockReturnValue(
      new Promise<SipCapability>((resolve) => { resolveCapability = resolve; })
    );
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([]));
    const preview = vi.spyOn(sipApi, "preview");
    renderScreen({ fundCode: "900001" });

    expect(await screen.findByText("正在确认定投入口…")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    await act(async () => {
      resolveCapability({ buildEnabled: false, entryEnabled: false, existingAccess: true });
    });
    expect(await screen.findByText("暂不能新建计划")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(preview).not.toHaveBeenCalled();
  });

  it("treats a capability 404 as a readable error with retry, not as entry closed", async () => {
    const capability = vi.spyOn(sipApi, "capability")
      .mockRejectedValueOnce(new ApiError("定投计划暂未开放。", 404, "sip_entry_unavailable"))
      .mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([]));
    renderScreen({ fundCode: "900001" });

    expect(await screen.findByText("定投状态读取失败")).toBeInTheDocument();
    expect(screen.queryByText("定投计划暂未开放")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
    expect(await waitForForm()).toBeInTheDocument();
    expect(capability).toHaveBeenCalledTimes(2);
  });

  it("revokes creation when a fresh refresh reports entry disabled", async () => {
    vi.spyOn(sipApi, "capability")
      .mockResolvedValueOnce(DEFAULT_SIP_CAPABILITY)
      .mockResolvedValue({
        buildEnabled: false,
        entryEnabled: false,
        existingAccess: true
      });
    vi.spyOn(sipApi, "plans").mockResolvedValue(listResponse([]));
    vi.spyOn(sipApi, "preview").mockResolvedValue(previewOf({ effectiveDate: null }));
    const createPlan = vi.spyOn(sipApi, "createPlan");
    renderScreen({ fundCode: "900001" });
    await waitForForm();
    fireEvent.change(screen.getByLabelText("每期金额"), { target: { value: "100" } });

    await act(async () => {
      window.dispatchEvent(new Event("online"));
    });
    expect(await screen.findByText("暂不能新建计划")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "开启全自动定投" })).not.toBeInTheDocument();
    expect(createPlan).not.toHaveBeenCalled();
  });

  it("requires login and shows no form without an authenticated account", async () => {
    const capability = vi.spyOn(sipApi, "capability");
    renderScreen({ auth: null });
    expect(await screen.findByText("登录移动端 FundDesk 账号")).toBeInTheDocument();
    expect(screen.queryByLabelText("每期金额")).not.toBeInTheDocument();
    expect(capability).not.toHaveBeenCalled();
  });
});
