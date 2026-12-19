import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sipApi } from "../../api";
import DashboardScreen from "./Dashboard";
import { DEFAULT_SIP_CAPABILITY, sipPlanOverview } from "../../test/sipFixtures";
import {
  SipTestProviders,
  testAuth,
  testMobileContext
} from "../../test/sipTestRender";

describe("Dashboard SIP entry", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("shows the next execution and latest automatic update without confirmation tasks", async () => {
    const overview = sipPlanOverview({
      nextDate: "2026-12-25",
      latestBatch: {
        effectiveDate: "2026-12-18",
        status: "applied",
        appliedAt: "2026-12-18T22:00:00.000000"
      }
    });
    vi.spyOn(sipApi, "capability").mockResolvedValue(DEFAULT_SIP_CAPABILITY);
    vi.spyOn(sipApi, "plans").mockResolvedValue({
      asOfDate: "2026-12-18",
      plans: [overview.summary]
    });
    vi.spyOn(sipApi, "plan").mockResolvedValue(overview.detail);
    const push = vi.fn();
    const mobile = testMobileContext({ push });

    render(
      <SipTestProviders auth={testAuth(1)} mobile={mobile}>
        <DashboardScreen />
      </SipTestProviders>
    );

    expect(await screen.findByText(/下次 12月25日/)).toBeInTheDocument();
    expect(screen.getByText(/最近自动入账 12月18日/)).toBeInTheDocument();
    expect(screen.queryByText(/待确认|核对平台|保存实际份额|手动重试/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /定投计划/ }));
    expect(push).toHaveBeenCalledWith({ kind: "sip-plans" });
  });

  it("keeps the entry available on an otherwise empty dashboard", async () => {
    const base = testMobileContext();
    const emptyBoard = {
      ...base.board,
      rows: [],
      counts: { all: 0, holding: 0, macd: 0, red: 0, snapshots: 0 },
      summary: {
        ...base.board.summary,
        holdingCount: 0,
        coveredCount: 0,
        costCount: 0,
        profitCount: 0,
        estimatedCount: 0,
        publishedCount: 0,
        missingCount: 0
      }
    };
    vi.spyOn(sipApi, "capability").mockResolvedValue({
      buildEnabled: true,
      entryEnabled: false,
      existingAccess: false
    });

    render(
      <SipTestProviders auth={testAuth(1)} mobile={testMobileContext({ board: emptyBoard })}>
        <DashboardScreen />
      </SipTestProviders>
    );

    expect(screen.getByText("从第一只基金开始")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("当前账号暂未开放")).toBeInTheDocument());
  });
});
