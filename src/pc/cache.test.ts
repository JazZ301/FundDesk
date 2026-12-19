import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { BoardView, SipCapability } from "../api";
import { MOBILE_STORED_SESSION_KEY } from "../shared/storageKeys";
import type { PcAccount } from "./account";
import {
  clearLastPcAccount,
  clearPcAccountCaches,
  readPcPlanBatchCache,
  readPcPlanDetailCache,
  readPcPlanOverviewCache,
  readPcSelectedPlanId,
  readLastPcAccount,
  readPcCloudCache,
  writePcPlanBatchCache,
  writePcPlanDetailCache,
  writePcPlanOverviewCache,
  writePcSelectedPlanId,
  writeLastPcAccount,
  writePcCloudCache
} from "./cache";
import { sipBatchDetailResponse, sipPlanOverview } from "../test/sipFixtures";

function account(userId: number): PcAccount {
  return {
    userId,
    phoneMasked: `138****000${userId}`,
    status: 1,
    mustChangePassword: false,
    sync: {
      version: 2,
      syncedAt: "2026-12-19T10:00:00",
      dirty: false,
      funds: 1,
      bytes: 512,
      snapshotCount: 1
    }
  };
}

function board(dataDir = "/Users/test/private"): BoardView {
  return {
    rows: [{
      code: "900001",
      name: "缓存基金",
      kind: "混合型",
      groups: [],
      shares: 10,
      cost: 1,
      value: 10,
      estimateFresh: false,
      hasObservation: false
    }],
    summary: {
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
    counts: { all: 1, holding: 1, macd: 0, red: 0, snapshots: 0 },
    settings: { theme: "system", refreshInterval: 10, menuBarVisible: true, menuBarItems: [] },
    columns: [],
    visibleColumns: [],
    detailTabs: [],
    dataDir,
    updatedAt: "2026-12-19 10:00:00"
  };
}

function capability(entryEnabled = true): SipCapability {
  return { buildEnabled: true, entryEnabled, existingAccess: true };
}

describe("PC account-scoped cache", () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => localStorage.clear());

  it("stores the cloud board, sync and capability under the account id without server paths", () => {
    const current = account(1);
    writePcCloudCache(
      current,
      { board: board(), sync: current.sync },
      capability(),
      1_766_000_000_000
    );

    const cached = readPcCloudCache(1);
    expect(cached?.fetchedAt).toBe(1_766_000_000_000);
    expect(cached?.workspace.board?.dataDir).toBe("");
    expect(cached?.capability.entryEnabled).toBe(true);
    expect(readPcCloudCache(2)).toBeNull();
  });

  it("clears only the selected account's cloud, SIP plan and fund-result caches", () => {
    writeLastPcAccount(account(1));
    writePcCloudCache(account(1), { board: board(), sync: account(1).sync }, capability());
    writePcCloudCache(account(2), { board: board(), sync: account(2).sync }, capability());
    localStorage.setItem("funddesk.mobile.sip.v1:1", "account-1-plan");
    localStorage.setItem("funddesk.mobile.sip.v1:10", "account-10-plan");
    localStorage.setItem("funddesk.mobile.cache.v2:u:1", "account-1-board");
    localStorage.setItem(MOBILE_STORED_SESSION_KEY, JSON.stringify({
      user: { id: 1, phoneMasked: "138****0001" }
    }));

    clearPcAccountCaches(1);

    expect(readPcCloudCache(1)).toBeNull();
    expect(readPcCloudCache(2)).not.toBeNull();
    expect(localStorage.getItem("funddesk.mobile.sip.v1:1")).toBeNull();
    expect(localStorage.getItem("funddesk.mobile.sip.v1:10")).toBe("account-10-plan");
    expect(localStorage.getItem("funddesk.mobile.cache.v2:u:1")).toBeNull();
    expect(localStorage.getItem(MOBILE_STORED_SESSION_KEY)).toBeNull();
    expect(readLastPcAccount()).toBeNull();
  });

  it("keeps another account's mobile session summary when clearing caches", () => {
    localStorage.setItem(MOBILE_STORED_SESSION_KEY, JSON.stringify({
      user: { id: 2, phoneMasked: "139****0002" }
    }));

    clearPcAccountCaches(1);

    expect(localStorage.getItem(MOBILE_STORED_SESSION_KEY)).not.toBeNull();
  });

  it("ignores malformed cache data and can clear the last-account summary", () => {
    localStorage.setItem("funddesk.pc.cloud.v1:1", "{broken");
    expect(readPcCloudCache(1)).toBeNull();
    writeLastPcAccount(account(3));
    expect(readLastPcAccount()?.userId).toBe(3);
    clearLastPcAccount();
    expect(readLastPcAccount()).toBeNull();
  });

  it("stores plan overview, detail and batch read-only caches under the account id", () => {
    const overview = sipPlanOverview({ planId: "sp_plan_a" });
    const batch = sipBatchDetailResponse({ planId: "sp_plan_a" });
    writePcPlanOverviewCache(
      1,
      { asOfDate: "2026-12-18", plans: [overview.summary] },
      1_766_000_000_000
    );
    writePcPlanDetailCache(
      1,
      { asOfDate: "2026-12-18", plan: overview.detail },
      1_766_000_000_100
    );
    writePcPlanBatchCache(
      1,
      { asOfDate: "2026-12-18", batch },
      1_766_000_000_200
    );
    writePcSelectedPlanId(1, "sp_plan_a");

    expect(readPcPlanOverviewCache(1)?.plans[0].planId).toBe("sp_plan_a");
    expect(readPcPlanOverviewCache(1)?.savedAt).toBe(1_766_000_000_000);
    expect(readPcPlanDetailCache(1, "sp_plan_a")?.plan.plan.amount).toBe("1000");
    expect(readPcPlanBatchCache(1, "sp_plan_a", "2026-12-18")?.batch.batch.posting?.shares)
      .toBe("834.03");
    expect(readPcSelectedPlanId(1)).toBe("sp_plan_a");

    expect(readPcPlanOverviewCache(2)).toBeNull();
    expect(readPcPlanDetailCache(2, "sp_plan_a")).toBeNull();
    expect(readPcPlanBatchCache(2, "sp_plan_a", "2026-12-18")).toBeNull();
    expect(readPcPlanDetailCache(1, "sp_other")).toBeNull();
    expect(readPcPlanBatchCache(1, "sp_plan_a", "2026-12-19")).toBeNull();
  });

  it("clears plan caches and selection for the current account only and ignores malformed data", () => {
    const overview = sipPlanOverview({ planId: "sp_plan_a" });
    const batch = sipBatchDetailResponse({ planId: "sp_plan_a" });
    for (const userId of [1, 2]) {
      writePcPlanOverviewCache(
        userId,
        { asOfDate: "2026-12-18", plans: [overview.summary] }
      );
      writePcPlanDetailCache(userId, { asOfDate: "2026-12-18", plan: overview.detail });
      writePcPlanBatchCache(userId, { asOfDate: "2026-12-18", batch });
      writePcSelectedPlanId(userId, "sp_plan_a");
    }

    clearPcAccountCaches(1);

    expect(Object.keys(localStorage).filter((key) =>
      key.startsWith("funddesk.pc.plan.v1:1"))).toEqual([]);
    expect(readPcPlanOverviewCache(1)).toBeNull();
    expect(readPcPlanDetailCache(1, "sp_plan_a")).toBeNull();
    expect(readPcPlanBatchCache(1, "sp_plan_a", "2026-12-18")).toBeNull();
    expect(readPcSelectedPlanId(1)).toBeNull();
    expect(readPcPlanOverviewCache(2)).not.toBeNull();
    expect(readPcPlanDetailCache(2, "sp_plan_a")).not.toBeNull();
    expect(readPcPlanBatchCache(2, "sp_plan_a", "2026-12-18")).not.toBeNull();
    expect(readPcSelectedPlanId(2)).toBe("sp_plan_a");

    localStorage.setItem("funddesk.pc.plan.v1:3:overview", "{broken");
    localStorage.setItem("funddesk.pc.plan.v1:3:selected", "../sp");
    expect(readPcPlanOverviewCache(3)).toBeNull();
    expect(readPcSelectedPlanId(3)).toBeNull();
  });
});
