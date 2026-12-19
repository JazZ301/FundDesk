import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { clearAllMobileCaches } from "./cache";
import {
  clearAllSipCaches,
  clearSipCache,
  readSipBatchDetailCache,
  readSipBatchesCache,
  readSipCache,
  SIP_CACHE_PREFIX,
  writeSipBatchDetailCache,
  writeSipBatchesCache,
  writeSipCache
} from "./sipCache";
import {
  DEFAULT_SIP_CAPABILITY,
  sipBatch,
  sipBatchesResponse,
  sipCacheData,
  sipHolding,
  sipPlanOverview
} from "../test/sipFixtures";

describe("SIP account cache", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    localStorage.clear();
  });

  it("isolates cached plans by account id", () => {
    writeSipCache(1, sipCacheData(DEFAULT_SIP_CAPABILITY, [sipPlanOverview({ planId: "sp_a" })]));
    writeSipCache(2, sipCacheData(DEFAULT_SIP_CAPABILITY, [sipPlanOverview({ planId: "sp_b" })]));

    expect(readSipCache(1)?.plans[0].summary.planId).toBe("sp_a");
    expect(readSipCache(2)?.plans[0].summary.planId).toBe("sp_b");

    clearSipCache(1);

    expect(readSipCache(1)).toBeNull();
    expect(readSipCache(2)?.plans[0].summary.planId).toBe("sp_b");
  });

  it("clears every SIP cache together with the existing logout cleanup", () => {
    writeSipCache(1, sipCacheData());
    writeSipCache(2, sipCacheData());

    clearAllMobileCaches();

    expect(readSipCache(1)).toBeNull();
    expect(readSipCache(2)).toBeNull();
    expect(
      [...Array(localStorage.length).keys()]
        .map((index) => localStorage.key(index))
        .filter((key) => key?.startsWith(SIP_CACHE_PREFIX))
    ).toEqual([]);
  });

  it("rejects malformed cache without leaking another account's data", () => {
    localStorage.setItem(`${SIP_CACHE_PREFIX}1`, JSON.stringify({
      savedAt: Date.now(),
      capability: DEFAULT_SIP_CAPABILITY,
      asOfDate: "2026-12-18",
      plans: [{ summary: { planId: "sp_bad" }, detail: {} }]
    }));

    expect(readSipCache(1)).toBeNull();
    expect(readSipCache(2)).toBeNull();
  });

  it("provides an explicit all-account cache clear helper", () => {
    writeSipCache(1, sipCacheData());
    writeSipCache(2, sipCacheData());
    clearAllSipCaches();
    expect(readSipCache(1)).toBeNull();
    expect(readSipCache(2)).toBeNull();
  });

  it("isolates batch pages and batch details by account and plan", () => {
    writeSipBatchesCache(1, {
      ...sipBatchesResponse({ planId: "sp_a", hasMore: true, nextBefore: "2026-11-18" })
    });
    writeSipBatchesCache(1, {
      ...sipBatchesResponse({ planId: "sp_b", batches: [sipBatch({ effectiveDate: "2026-11-18" })] })
    });
    writeSipBatchesCache(2, { ...sipBatchesResponse({ planId: "sp_a" }) });
    writeSipBatchDetailCache(1, {
      planId: "sp_a",
      fundCode: "900001",
      asOfDate: "2026-12-18",
      batch: sipBatch(),
      holding: sipHolding()
    });

    expect(readSipBatchesCache(1, "sp_a")?.batches[0].effectiveDate).toBe("2026-12-18");
    expect(readSipBatchesCache(1, "sp_a")?.hasMore).toBe(true);
    expect(readSipBatchesCache(1, "sp_b")?.batches[0].effectiveDate).toBe("2026-11-18");
    expect(readSipBatchesCache(2, "sp_a")?.batches[0].effectiveDate).toBe("2026-12-18");
    expect(readSipBatchesCache(1, "sp_missing")).toBeNull();
    expect(readSipBatchDetailCache(1, "sp_a", "2026-12-18")?.batch.posting?.nav).toBe("1.198");
    expect(readSipBatchDetailCache(1, "sp_a", "2026-11-18")).toBeNull();
    expect(readSipBatchDetailCache(2, "sp_a", "2026-12-18")).toBeNull();
  });

  it("clears batch caches with the owning account and with the all-account cleanup", () => {
    writeSipCache(1, sipCacheData());
    writeSipBatchesCache(1, { ...sipBatchesResponse({ planId: "sp_a" }) });
    writeSipBatchDetailCache(1, {
      planId: "sp_a",
      fundCode: "900001",
      asOfDate: "2026-12-18",
      batch: sipBatch(),
      holding: sipHolding()
    });
    writeSipBatchesCache(2, { ...sipBatchesResponse({ planId: "sp_a" }) });
    writeSipBatchesCache(10, { ...sipBatchesResponse({ planId: "sp_a" }) });

    clearSipCache(1);

    expect(readSipCache(1)).toBeNull();
    expect(readSipBatchesCache(1, "sp_a")).toBeNull();
    expect(readSipBatchDetailCache(1, "sp_a", "2026-12-18")).toBeNull();
    expect(readSipBatchesCache(2, "sp_a")).not.toBeNull();
    expect(readSipBatchesCache(10, "sp_a")).not.toBeNull();

    clearAllMobileCaches();
    expect(readSipBatchesCache(2, "sp_a")).toBeNull();
    expect(readSipBatchesCache(10, "sp_a")).toBeNull();
  });

  it("rejects malformed or cross-plan batch caches", () => {
    localStorage.setItem(
      `${SIP_CACHE_PREFIX}1:batches:sp_a`,
      JSON.stringify({
        savedAt: Date.now(),
        planId: "sp_b",
        fundCode: "900001",
        asOfDate: "2026-12-18",
        batches: [sipBatch()],
        hasMore: false,
        nextBefore: null,
        holding: sipHolding()
      })
    );
    localStorage.setItem(
      `${SIP_CACHE_PREFIX}1:batch:sp_a:2026-12-18`,
      JSON.stringify({
        savedAt: Date.now(),
        planId: "sp_a",
        fundCode: "900001",
        asOfDate: "2026-12-18",
        batch: { effectiveDate: "2026-12-18" },
        holding: sipHolding()
      })
    );

    expect(readSipBatchesCache(1, "sp_a")).toBeNull();
    expect(readSipBatchDetailCache(1, "sp_a", "2026-12-18")).toBeNull();
  });
});
