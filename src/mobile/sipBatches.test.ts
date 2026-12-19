import { describe, expect, it } from "vitest";
import {
  appendSipBatchPage,
  mergeSipBatchFirstPage,
  SIP_BATCH_PAGE_SIZE
} from "./sipBatches";
import { sipBatch, sipBatchesResponse, sipHolding } from "../test/sipFixtures";

describe("SIP batch pagination helpers", () => {
  it("uses the frozen server page size", () => {
    expect(SIP_BATCH_PAGE_SIZE).toBe(20);
  });

  it("merges a refreshed first page with older cached pages without duplicating dates", () => {
    const existing = {
      ...sipBatchesResponse({
        batches: [
          sipBatch({ effectiveDate: "2026-12-18" }),
          sipBatch({ effectiveDate: "2026-11-18" }),
          sipBatch({ effectiveDate: "2026-10-18" })
        ],
        hasMore: true,
        nextBefore: "2026-10-18"
      })
    };
    const fresh = sipBatchesResponse({
      batches: [
        sipBatch({ effectiveDate: "2026-12-25" }),
        sipBatch({ effectiveDate: "2026-12-18" })
      ],
      hasMore: true,
      nextBefore: "2026-12-18"
    });

    const merged = mergeSipBatchFirstPage(existing, fresh);

    expect(merged.batches.map((batch) => batch.effectiveDate)).toEqual([
      "2026-12-25",
      "2026-12-18",
      "2026-11-18",
      "2026-10-18"
    ]);
    expect(merged.hasMore).toBe(true);
    expect(merged.nextBefore).toBe("2026-10-18");
  });

  it("drops cached tails when the server reports no more records", () => {
    const existing = {
      ...sipBatchesResponse({
        batches: [sipBatch({ effectiveDate: "2026-12-18" }), sipBatch({ effectiveDate: "2026-11-18" })],
        hasMore: false
      })
    };
    const fresh = sipBatchesResponse({
      batches: [sipBatch({ effectiveDate: "2026-12-18" })],
      hasMore: false,
      nextBefore: null
    });

    const merged = mergeSipBatchFirstPage(existing, fresh);
    expect(merged.batches.map((batch) => batch.effectiveDate)).toEqual(["2026-12-18"]);
    expect(merged.hasMore).toBe(false);
    expect(merged.nextBefore).toBeNull();
  });

  it("appends older pages with deduplication and takes the latest holding snapshot", () => {
    const current = {
      ...sipBatchesResponse({
        batches: [sipBatch({ effectiveDate: "2026-12-18" })],
        hasMore: true,
        nextBefore: "2026-12-18"
      })
    };
    const page = sipBatchesResponse({
      batches: [
        sipBatch({ effectiveDate: "2026-12-18" }),
        sipBatch({ effectiveDate: "2026-11-18" })
      ],
      hasMore: false,
      nextBefore: null,
      holding: sipHolding({ shares: "2000" })
    });

    const merged = appendSipBatchPage(current, page);
    expect(merged.batches.map((batch) => batch.effectiveDate)).toEqual(["2026-12-18", "2026-11-18"]);
    expect(merged.hasMore).toBe(false);
    expect(merged.nextBefore).toBeNull();
    expect(merged.holding.shares).toBe("2000");
  });
});
