import type { SipBatchView, SipBatchesResponse } from "../api";
import type { SipBatchesData } from "./sipCache";

export const SIP_BATCH_PAGE_SIZE = 20;

function uniqueByEffectiveDate(batches: SipBatchView[]): SipBatchView[] {
  const seen = new Set<string>();
  const result: SipBatchView[] = [];
  for (const batch of batches) {
    if (seen.has(batch.effectiveDate)) continue;
    seen.add(batch.effectiveDate);
    result.push(batch);
  }
  return result;
}

export function mergeSipBatchFirstPage(
  existing: SipBatchesData | null,
  page: SipBatchesResponse
): SipBatchesData {
  const fresh = uniqueByEffectiveDate(page.batches);
  const base: SipBatchesData = {
    planId: page.planId,
    fundCode: page.fundCode,
    asOfDate: page.asOfDate,
    batches: fresh,
    hasMore: page.hasMore,
    nextBefore: page.hasMore ? page.nextBefore : null,
    holding: page.holding
  };
  if (!existing || existing.planId !== page.planId) return base;
  if (!page.hasMore || fresh.length === 0) return base;

  const lastFreshDate = fresh[fresh.length - 1].effectiveDate;
  const olderCached = existing.batches.filter(
    (batch) => batch.effectiveDate < lastFreshDate
  );
  if (olderCached.length === 0) return base;

  const merged = uniqueByEffectiveDate([...fresh, ...olderCached]);
  return {
    ...base,
    batches: merged,
    nextBefore: merged[merged.length - 1]?.effectiveDate ?? page.nextBefore
  };
}

export function appendSipBatchPage(
  current: SipBatchesData,
  page: SipBatchesResponse
): SipBatchesData {
  const merged = uniqueByEffectiveDate([...current.batches, ...page.batches]);
  return {
    planId: current.planId,
    fundCode: page.fundCode,
    asOfDate: page.asOfDate,
    batches: merged,
    hasMore: page.hasMore,
    nextBefore: page.hasMore ? page.nextBefore : null,
    holding: page.holding
  };
}

export function findSipBatch(
  batches: SipBatchView[],
  effectiveDate: string
): SipBatchView | null {
  return batches.find((batch) => batch.effectiveDate === effectiveDate) ?? null;
}
