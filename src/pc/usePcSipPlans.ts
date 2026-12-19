import { useCallback, useEffect, useRef, useState } from "react";
import type {
  SipBatchDetailResponse,
  SipCapability,
  SipPlanDetailResponse,
  SipPlanListItem
} from "../api";
import { parsePcError, type PcAccount } from "./account";
import {
  clearPcPlanCaches,
  readPcPlanBatchCache,
  readPcPlanDetailCache,
  readPcPlanOverviewCache,
  readPcSelectedPlanId,
  writePcPlanBatchCache,
  writePcPlanDetailCache,
  writePcPlanOverviewCache,
  writePcSelectedPlanId
} from "./cache";
import { pcPlanApi } from "./planApi";

export type PcPlanOverviewSnapshot = {
  asOfDate: string;
  plans: SipPlanListItem[];
  savedAt: number;
  source: "fresh" | "cache";
};

export type PcPlanDetailSnapshot = {
  asOfDate: string;
  plan: SipPlanDetailResponse;
  batch: SipBatchDetailResponse | null;
  savedAt: number;
  source: "fresh" | "cache";
};

export function usePcSipPlans(options: {
  account: PcAccount | null;
  capability: SipCapability | null;
  fresh: boolean;
  onAuthFailure: (reason: unknown) => boolean;
}) {
  const { account, capability, fresh, onAuthFailure } = options;
  const userId = account?.userId ?? null;
  const existingAccess = capability?.existingAccess ?? false;

  const [overview, setOverview] = useState<PcPlanOverviewSnapshot | null>(null);
  const [overviewLoading, setOverviewLoading] = useState(false);
  const [overviewError, setOverviewError] = useState("");
  const [selectedPlanId, setSelectedPlanId] = useState<string | null>(null);
  const [detail, setDetail] = useState<PcPlanDetailSnapshot | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState("");
  const [overviewReloadKey, setOverviewReloadKey] = useState(0);
  const [detailReloadKey, setDetailReloadKey] = useState(0);

  const overviewSeq = useRef(0);
  const detailSeq = useRef(0);
  const selectedRef = useRef<string | null>(null);
  const pendingSelectRef = useRef<string | null>(null);
  const suppressDetailEffectRef = useRef(false);

  useEffect(() => {
    overviewSeq.current += 1;
    detailSeq.current += 1;
    setOverview(null);
    setOverviewLoading(false);
    setOverviewError("");
    setSelectedPlanId(null);
    selectedRef.current = null;
    pendingSelectRef.current = null;
    setDetail(null);
    setDetailLoading(false);
    setDetailError("");
    if (!userId) return;
    const cached = readPcPlanOverviewCache(userId);
    if (cached) {
      setOverview({
        asOfDate: cached.asOfDate,
        plans: cached.plans,
        savedAt: cached.savedAt,
        source: "cache"
      });
    }
    const saved = readPcSelectedPlanId(userId);
    if (saved) {
      selectedRef.current = saved;
      setSelectedPlanId(saved);
    }
  }, [userId]);

  useEffect(() => () => {
    overviewSeq.current += 1;
    detailSeq.current += 1;
  }, []);

  const loadOverview = useCallback(async (targetUserId: number) => {
    const seq = ++overviewSeq.current;
    setOverviewLoading(true);
    setOverviewError("");
    try {
      const result = await pcPlanApi.plans();
      if (seq !== overviewSeq.current) return;
      const savedAt = Date.now();
      setOverview({
        asOfDate: result.asOfDate,
        plans: result.plans,
        savedAt,
        source: "fresh"
      });
      writePcPlanOverviewCache(
        targetUserId,
        { asOfDate: result.asOfDate, plans: result.plans },
        savedAt
      );
      const pending = pendingSelectRef.current;
      if (pending) {
        if (result.plans.some((plan) => plan.planId === pending)) {
          pendingSelectRef.current = null;
          selectedRef.current = pending;
          setSelectedPlanId(pending);
          writePcSelectedPlanId(targetUserId, pending);
        } else {
          pendingSelectRef.current = null;
          if (selectedRef.current === pending) {
            detailSeq.current += 1;
            selectedRef.current = null;
            setSelectedPlanId(null);
            setDetail(null);
            setDetailLoading(false);
            setDetailError("");
            writePcSelectedPlanId(targetUserId, null);
          }
        }
      }
    } catch (reason) {
      if (seq !== overviewSeq.current) return;
      pendingSelectRef.current = null;
      if (onAuthFailure(reason)) {
        const cached = readPcPlanOverviewCache(targetUserId);
        if (cached) {
          setOverview((current) => current ?? {
            asOfDate: cached.asOfDate,
            plans: cached.plans,
            savedAt: cached.savedAt,
            source: "cache"
          });
        }
        return;
      }
      const error = parsePcError(reason);
      setOverviewError(error.message || "计划总览读取失败。");
      const cached = readPcPlanOverviewCache(targetUserId);
      if (cached) {
        setOverview((current) => current ?? {
          asOfDate: cached.asOfDate,
          plans: cached.plans,
          savedAt: cached.savedAt,
          source: "cache"
        });
      }
    } finally {
      if (seq === overviewSeq.current) setOverviewLoading(false);
    }
  }, [onAuthFailure]);

  useEffect(() => {
    if (!userId) return;
    if (!fresh || !capability) return;
    if (!existingAccess) {
      overviewSeq.current += 1;
      detailSeq.current += 1;
      setOverview(null);
      setOverviewLoading(false);
      setOverviewError("");
      setSelectedPlanId(null);
      selectedRef.current = null;
      pendingSelectRef.current = null;
      setDetail(null);
      setDetailLoading(false);
      setDetailError("");
      clearPcPlanCaches(userId);
      return;
    }
    void loadOverview(userId);
  }, [capability, existingAccess, fresh, loadOverview, overviewReloadKey, userId]);

  useEffect(() => {
    if (!selectedPlanId || !overview) return;
    if (overview.plans.some((plan) => plan.planId === selectedPlanId)) return;
    if (pendingSelectRef.current === selectedPlanId) return;
    detailSeq.current += 1;
    setSelectedPlanId(null);
    selectedRef.current = null;
    setDetail(null);
    setDetailLoading(false);
    setDetailError("");
    if (userId) writePcSelectedPlanId(userId, null);
  }, [overview, selectedPlanId, userId]);

  const loadDetail = useCallback(async (
    targetUserId: number,
    planId: string,
    latestBatchDate: string | null
  ) => {
    const seq = ++detailSeq.current;
    setDetailLoading(true);
    setDetailError("");
    const cachedPlan = readPcPlanDetailCache(targetUserId, planId);
    const cachedBatch = latestBatchDate
      ? readPcPlanBatchCache(targetUserId, planId, latestBatchDate)
      : null;
    setDetail((current) => {
      if (current && current.plan.plan.planId === planId) return current;
      if (!cachedPlan) return null;
      return {
        asOfDate: cachedPlan.asOfDate,
        plan: cachedPlan.plan,
        batch: cachedBatch?.batch ?? null,
        savedAt: cachedPlan.savedAt,
        source: "cache"
      };
    });

    const [planOutcome, batchOutcome] = await Promise.allSettled([
      pcPlanApi.plan(planId),
      latestBatchDate ? pcPlanApi.batch(planId, latestBatchDate) : Promise.resolve(null)
    ]);
    if (seq !== detailSeq.current) return;

    let authHandled = false;
    if (planOutcome.status === "rejected" && onAuthFailure(planOutcome.reason)) {
      authHandled = true;
    }
    if (batchOutcome.status === "rejected" && onAuthFailure(batchOutcome.reason)) {
      authHandled = true;
    }
    if (authHandled) {
      setDetailLoading(false);
      return;
    }

    if (planOutcome.status === "rejected") {
      const error = parsePcError(planOutcome.reason);
      setDetailError(`计划详情读取失败：${error.message}`);
      setDetailLoading(false);
      return;
    }

    const planDetail = planOutcome.value;
    let batchDetail: SipBatchDetailResponse | null = null;
    let batchError = "";
    if (batchOutcome.status === "fulfilled") {
      batchDetail = batchOutcome.value;
    } else if (latestBatchDate) {
      const error = parsePcError(batchOutcome.reason);
      batchError = `最近一期计算依据读取失败：${error.message}`;
      batchDetail = cachedBatch?.batch ?? null;
    }

    const savedAt = Date.now();
    setDetail({
      asOfDate: planDetail.asOfDate,
      plan: planDetail,
      batch: batchDetail,
      savedAt,
      source: "fresh"
    });
    writePcPlanDetailCache(
      targetUserId,
      { asOfDate: planDetail.asOfDate, plan: planDetail },
      savedAt
    );
    if (batchDetail) {
      writePcPlanBatchCache(
        targetUserId,
        { asOfDate: batchDetail.asOfDate, batch: batchDetail },
        savedAt
      );
    }
    setDetailError(batchError);
    setDetailLoading(false);
  }, [onAuthFailure]);

  useEffect(() => {
    if (!userId || !selectedPlanId) return;
    if (suppressDetailEffectRef.current) {
      suppressDetailEffectRef.current = false;
      return;
    }
    const summary = overview?.plans.find((plan) => plan.planId === selectedPlanId) ?? null;
    const latestBatchDate = summary?.latestBatch?.effectiveDate ?? null;
    if (fresh && capability?.existingAccess) {
      void loadDetail(userId, selectedPlanId, latestBatchDate);
      return;
    }
    if (fresh && capability && !capability.existingAccess) return;

    setDetail((current) => {
      if (
        current
        && current.plan.plan.planId === selectedPlanId
        && current.source === "fresh"
      ) {
        return current;
      }
      const cachedPlan = readPcPlanDetailCache(userId, selectedPlanId);
      if (!cachedPlan) {
        return current && current.plan.plan.planId === selectedPlanId ? current : null;
      }
      const cachedBatch = latestBatchDate
        ? readPcPlanBatchCache(userId, selectedPlanId, latestBatchDate)
        : null;
      return {
        asOfDate: cachedPlan.asOfDate,
        plan: cachedPlan.plan,
        batch: cachedBatch?.batch
          ?? (current && current.plan.plan.planId === selectedPlanId ? current.batch : null),
        savedAt: cachedPlan.savedAt,
        source: "cache"
      };
    });
  }, [
    capability,
    detailReloadKey,
    fresh,
    loadDetail,
    overview,
    selectedPlanId,
    userId
  ]);

  const selectPlan = useCallback((planId: string) => {
    if (!userId) return;
    if (selectedPlanId !== planId) {
      setDetail(null);
      setDetailError("");
      setDetailLoading(false);
    }
    selectedRef.current = planId;
    pendingSelectRef.current = null;
    setSelectedPlanId(planId);
    writePcSelectedPlanId(userId, planId);
  }, [selectedPlanId, userId]);

  const closePlan = useCallback(() => {
    detailSeq.current += 1;
    setSelectedPlanId(null);
    selectedRef.current = null;
    pendingSelectRef.current = null;
    setDetail(null);
    setDetailLoading(false);
    setDetailError("");
    if (userId) writePcSelectedPlanId(userId, null);
  }, [userId]);

  const retryOverview = useCallback(() => {
    setOverviewReloadKey((value) => value + 1);
  }, []);

  const retryDetail = useCallback(() => {
    setDetailReloadKey((value) => value + 1);
  }, []);

  const refreshAll = useCallback(async (preferredPlanId?: string | null) => {
    if (!userId) return;
    if (preferredPlanId) {
      pendingSelectRef.current = preferredPlanId;
      selectedRef.current = preferredPlanId;
      setSelectedPlanId(preferredPlanId);
      writePcSelectedPlanId(userId, preferredPlanId);
    }
    const seq = ++overviewSeq.current;
    setOverviewLoading(true);
    setOverviewError("");
    try {
      const result = await pcPlanApi.plans();
      if (seq !== overviewSeq.current) return;
      const savedAt = Date.now();
      const candidate = preferredPlanId ?? selectedRef.current;
      const target = candidate
        && result.plans.some((plan) => plan.planId === candidate)
        ? candidate
        : null;
      if (target) suppressDetailEffectRef.current = true;
      setOverview({
        asOfDate: result.asOfDate,
        plans: result.plans,
        savedAt,
        source: "fresh"
      });
      writePcPlanOverviewCache(
        userId,
        { asOfDate: result.asOfDate, plans: result.plans },
        savedAt
      );
      if (target) {
        pendingSelectRef.current = null;
        selectedRef.current = target;
        setSelectedPlanId(target);
        writePcSelectedPlanId(userId, target);
        const latestBatchDate = result.plans
          .find((plan) => plan.planId === target)
          ?.latestBatch?.effectiveDate ?? null;
        await loadDetail(userId, target, latestBatchDate);
      } else {
        pendingSelectRef.current = null;
        selectedRef.current = null;
        setSelectedPlanId(null);
        setDetail(null);
        setDetailLoading(false);
        setDetailError("");
        writePcSelectedPlanId(userId, null);
      }
    } catch (reason) {
      if (seq !== overviewSeq.current) return;
      if (onAuthFailure(reason)) return;
      const error = parsePcError(reason);
      setOverviewError(error.message || "计划总览读取失败。");
    } finally {
      if (seq === overviewSeq.current) setOverviewLoading(false);
    }
  }, [loadDetail, onAuthFailure, userId]);

  return {
    overview,
    overviewLoading,
    overviewError,
    selectedPlanId,
    detail,
    detailLoading,
    detailError,
    selectPlan,
    closePlan,
    retryOverview,
    retryDetail,
    refreshAll
  };
}
