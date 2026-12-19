import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, sipApi, type BoardView, type FundDetail, type FundRow } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import FundDetailScreen from "./FundDetail";
import { DEFAULT_SIP_CAPABILITY } from "../../test/sipFixtures";
import { SipTestProviders, testAuth, testMobileContext } from "../../test/sipTestRender";

function summary(count: number) {
  return {
    holdingCount: count,
    coveredCount: count,
    costCount: count,
    profitCount: count,
    estimatedCount: 0,
    publishedCount: 0,
    missingCount: 0,
    exclusions: [],
    estimateHealth: {
      marketClosure: null,
      afterClose: false,
      trading: true,
      navFailedCount: 0,
      freshCount: count,
      staleCount: 0,
      failedCount: 0,
      missingCount: 0
    }
  };
}

function board(row: FundRow): BoardView {
  return {
    rows: [row],
    summary: summary(1),
    counts: {
      all: 1,
      holding: 1,
      macd: row.groups.includes("macd") ? 1 : 0,
      red: row.groups.includes("red") ? 1 : 0,
      snapshots: 1
    },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["name", "value", "estimateRate"],
    visibleColumns: ["name", "value", "estimateRate"],
    detailTabs: ["estimate", "history", "returns", "holdings", "profile", "observation", "news"],
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-13 12:00:00"
  };
}

function detail(code: string): FundDetail {
  return {
    code,
    name: "测试基金",
    kind: "指数型",
    snapshot: { history: [], estimate: undefined },
    history: { navs: [], accumulated: [] },
    returns: {},
    estimateSeries: [],
    estimateFailed: false,
    stockQuotes: {},
    stockQuoteFailed: false,
    observation: {
      updatedDay: "2026-12-12",
      source: "测试数据",
      metrics: []
    },
    theme: "军工",
    errors: []
  } as FundDetail;
}

function renderDetail(groups: string[]) {
  const row: FundRow = {
    code: "000001",
    name: "测试基金",
    kind: "指数型",
    groups,
    value: 1000,
    estimateRate: 0.5,
    dayProfit: 5,
    estimateFresh: true,
    hasObservation: groups.length > 0
  };
  const context: MobileContextValue = {
    board: board(row),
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
      <FundDetailScreen code={row.code} />
    </MobileContext.Provider>
  );
}

describe("mobile FundDetail default tab", () => {
  beforeEach(() => {
    vi.spyOn(api, "fundDetail").mockImplementation(async (code) => detail(code));
  });

  afterEach(() => {
    cleanup();
  });

  it.each(["macd", "red"])("opens observation data for the %s group", async (group) => {
    renderDetail([group]);

    await waitFor(() =>
      expect(screen.getByRole("tab", { name: "观察数据" })).toHaveAttribute("aria-selected", "true")
    );
    expect(
      within(screen.getByRole("tablist", { name: "基金详情标签" })).getAllByRole("tab")
    ).toHaveLength(7);
  });

  it("keeps holdings as the default outside observation groups", async () => {
    renderDetail([]);

    await waitFor(() =>
      expect(screen.getByRole("tab", { name: "持仓明细" })).toHaveAttribute("aria-selected", "true")
    );
  });
});

describe("mobile FundDetail SIP entry", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.spyOn(api, "fundDetail").mockImplementation(async (code) => detail(code));
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  function renderWithSip(push = vi.fn()) {
    const row: FundRow = {
      code: "000001",
      name: "测试基金",
      kind: "指数型",
      groups: [],
      value: 1000,
      estimateRate: 0.5,
      dayProfit: 5,
      estimateFresh: true,
      hasObservation: false
    };
    const mobile = {
      ...testMobileContext({ push }),
      board: board(row)
    };
    render(
      <SipTestProviders auth={testAuth(1)} mobile={mobile}>
        <FundDetailScreen code={row.code} />
      </SipTestProviders>
    );
    return push;
  }

  it("opens creation prefilled with this fund only after fresh entry capability", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });
    const push = renderWithSip();

    const entry = await screen.findByRole("button", { name: /开启全自动定投/ });
    expect(within(entry).getByText("预填本基金，创建一次后由云端自动运行")).toBeInTheDocument();
    fireEvent.click(entry);
    expect(push).toHaveBeenCalledWith({ kind: "sip-plan-new", fundCode: "000001" });
  });

  it("hides the entry when only existing access remains", async () => {
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: false,
      entryEnabled: false,
      existingAccess: true
    });
    const plans = vi.spyOn(sipApi, "plans")
      .mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });
    renderWithSip();

    await waitFor(() => expect(plans).toHaveBeenCalled());
    await waitFor(() =>
      expect(localStorage.getItem("funddesk.mobile.sip.v1:1")).toContain("\"entryEnabled\":false")
    );
    expect(screen.queryByRole("button", { name: /开启全自动定投/ })).not.toBeInTheDocument();
  });

  it("hides the entry when capability has not been fetched yet", async () => {
    vi.spyOn(sipApi, "capability").mockReturnValue(new Promise(() => {}));
    renderWithSip();

    await waitFor(() =>
      expect(screen.getByRole("tab", { name: "持仓明细" })).toHaveAttribute("aria-selected", "true")
    );
    expect(screen.queryByRole("button", { name: /开启全自动定投/ })).not.toBeInTheDocument();
  });
});
