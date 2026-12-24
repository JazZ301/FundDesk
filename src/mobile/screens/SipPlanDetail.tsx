import { useCallback, useEffect, useRef, useState } from "react";
import {
  ApiError,
  formatError,
  sipApi,
  type SipBatchView,
  type SipPlanStatus,
  type SipStatusChangeRequest
} from "../../api";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { useMobileHideMoney } from "../hideMoney";
import { useSipOverview } from "../sipContext";
import {
  appendSipBatchPage,
  findSipBatch,
  mergeSipBatchFirstPage,
  SIP_BATCH_PAGE_SIZE
} from "../sipBatches";
import {
  addSipDays,
  buildSipStatusPayload,
  defaultSipFutureEditForm,
  defaultSipHoldingCalibrationForm,
  validateSipFutureEdit,
  validateSipHoldingCalibration,
  type SipFutureEditField,
  type SipFutureEditFormState,
  type SipHoldingCalibrationFormState,
  type SipStatusAction
} from "../sipManage";
import {
  SIP_FREQUENCY_OPTIONS,
  SIP_MAX_DATE,
  SIP_MONTH_DAY_OPTIONS,
  SIP_WEEKDAY_OPTIONS
} from "../sipForm";
import {
  readSipBatchesCache,
  writeSipBatchesCache,
  type SipPlanBatchesCache
} from "../sipCache";
import {
  formatSipAmount,
  formatSipDate,
  formatSipPlanStatus,
  formatSipShares,
  formatSipSchedule,
  sipFundName
} from "../sipFormat";
import {
  SipBatchPill,
  SipBatchTimeline,
  SipHiddenMoney,
  SipHoldingSummary
} from "../sipBatchView";
import { SipNotDebitedConfirmBody } from "../sipManageView";
import {
  ActionRow,
  AppBar,
  Banner,
  Button,
  Card,
  EmptyState,
  Icon,
  IconButton,
  Page,
  SectionTitle,
  BottomSheet
} from "../ui";

type ManagePanel =
  | { kind: "menu" }
  | { kind: "status"; action: SipStatusAction }
  | { kind: "edit" }
  | { kind: "calibrate" }
  | { kind: "notDebitedPick" }
  | { kind: "notDebitedConfirm"; effectiveDate: string };

const STATUS_COPY: Record<
  SipStatusAction,
  { title: string; confirm: string; success: string; impact: string }
> = {
  pause: {
    title: "暂停计划",
    confirm: "确认暂停",
    success: "计划已暂停",
    impact: "暂停从生效日起不再生成新期次；生效日（含）之前已经生成的批次仍会等待官方净值并自动入账，已有持仓和已确认历史保持不变。"
  },
  resume: {
    title: "继续计划",
    confirm: "确认继续",
    success: "计划已继续",
    impact: "继续后从生效日起恢复自动运行；暂停期间不会补扣或补记，历史批次不会改变。"
  },
  stop: {
    title: "停止计划",
    confirm: "确认停止",
    success: "计划已停止",
    impact: "停止是终态，从生效日起不再生成任何新期次；生效日（含）之前已经生成的批次仍会等待官方净值并自动入账，不会撤销已入账批次或已确认持仓。"
  }
};

function processNote(status: SipBatchView["status"]): string {
  switch (status) {
    case "applied":
      return "系统已完成本期处理，无需确认或录入任何数字。";
    case "pending":
      return "等待确认份额（普通基金 T+1、QDII 通常 T+2），确认后系统会自动处理；无需保持页面打开。";
    case "skipped":
      return "本期已跳过，不影响之后期次自动运行。";
    case "reversed":
      return "本期仅撤回这一期，后续期次仍由云端按计划处理。";
  }
}

function nextExecutionText(
  status: SipPlanStatus,
  hasNext: boolean,
  nextDate: string
): string {
  if (status === "paused") return "暂停期间不生成新期次";
  if (status === "stopped") return "停止后不再执行";
  return hasNext ? `下次 ${nextDate}` : "以系统排期为准";
}

function DetailSkeleton() {
  return (
    <div
      className="m-sip-skeleton"
      role="status"
      aria-label="正在读取计划详情"
      aria-busy="true"
      data-sip-loading="true"
    >
      <div className="m-card m-sip-skeleton-summary" aria-hidden="true">
        <span className="m-sip-skeleton-bar short" />
        <span className="m-sip-skeleton-bar medium" />
        <div className="m-sip-skeleton-row">
          <span className="m-sip-skeleton-chip" />
          <span className="m-sip-skeleton-chip" />
        </div>
      </div>
      <div className="m-card m-sip-skeleton-card" aria-hidden="true">
        <span className="m-sip-skeleton-bar wide" />
        <span className="m-sip-skeleton-bar medium" />
        <span className="m-sip-skeleton-bar wide" />
      </div>
    </div>
  );
}

export default function SipPlanDetailScreen({ planId }: { planId: string }) {
  const { back, board, push, toast } = useMobile();
  const auth = useOptionalAuth();
  const sip = useSipOverview();
  const [hidden, setHidden] = useMobileHideMoney();
  const userId = auth?.user.id ?? null;
  const snapshot = sip?.snapshot ?? null;
  const overview = snapshot?.plans.find(
    (item) => item.detail.plan.planId === planId
  ) ?? null;
  const canView = Boolean(
    snapshot?.capability.entryEnabled || snapshot?.capability.existingAccess
  );
  const browserOffline = typeof navigator !== "undefined" && navigator.onLine === false;

  const [batchData, setBatchData] = useState<SipPlanBatchesCache | null>(() =>
    readSipBatchesCache(userId, planId)
  );
  const batchDataRef = useRef<SipPlanBatchesCache | null>(batchData);
  const [batchLoading, setBatchLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [batchError, setBatchError] = useState("");
  const [batchReauth, setBatchReauth] = useState(false);
  const fetchSeq = useRef(0);
  const loadingFirstRef = useRef(false);
  const loadingMoreRef = useRef(false);
  const [managePanel, setManagePanel] = useState<ManagePanel | null>(null);
  const [writeError, setWriteError] = useState("");
  const [writing, setWriting] = useState(false);
  const writingRef = useRef(false);
  const [writeReauth, setWriteReauth] = useState(false);
  const [statusEffectiveFrom, setStatusEffectiveFrom] = useState("");
  const [statusDateError, setStatusDateError] = useState("");
  const [editForm, setEditForm] = useState<SipFutureEditFormState | null>(null);
  const [editTouched, setEditTouched] = useState<
    Partial<Record<SipFutureEditField, boolean>>
  >({});
  const [editAttempted, setEditAttempted] = useState(false);
  const [calibrateForm, setCalibrateForm] =
    useState<SipHoldingCalibrationFormState | null>(null);
  const [calibrateAttempted, setCalibrateAttempted] = useState(false);
  const composingRef = useRef(false);

  const assignBatchData = useCallback((next: SipPlanBatchesCache | null) => {
    batchDataRef.current = next;
    setBatchData(next);
  }, []);

  useEffect(() => {
    fetchSeq.current += 1;
    loadingFirstRef.current = false;
    loadingMoreRef.current = false;
    setBatchLoading(false);
    setLoadingMore(false);
    setBatchError("");
    setBatchReauth(false);
    assignBatchData(readSipBatchesCache(userId, planId));
  }, [assignBatchData, planId, userId]);

  useEffect(() => {
    if (canView) return;
    fetchSeq.current += 1;
    loadingFirstRef.current = false;
    loadingMoreRef.current = false;
    setBatchLoading(false);
    setLoadingMore(false);
  }, [canView]);

  const loadFirst = useCallback(async (force = false) => {
    if (!userId || !canView || browserOffline) return;
    if (!force && loadingFirstRef.current) return;
    loadingFirstRef.current = true;
    const seq = ++fetchSeq.current;
    setBatchLoading(true);
    try {
      const page = await sipApi.batches(planId, { limit: SIP_BATCH_PAGE_SIZE });
      if (seq !== fetchSeq.current) return;
      const merged = mergeSipBatchFirstPage(batchDataRef.current, page);
      const saved = writeSipBatchesCache(userId, merged);
      assignBatchData(saved);
      setBatchError("");
      setBatchReauth(false);
    } catch (reason) {
      if (seq !== fetchSeq.current) return;
      setBatchError(formatError(reason));
      if (reason instanceof ApiError && reason.status === 401) setBatchReauth(true);
    } finally {
      if (seq === fetchSeq.current) {
        loadingFirstRef.current = false;
        setBatchLoading(false);
      }
    }
  }, [assignBatchData, browserOffline, canView, planId, userId]);

  const hasOverview = Boolean(overview);
  useEffect(() => {
    if (!userId || !canView || !hasOverview || browserOffline) return;
    void loadFirst();
  }, [browserOffline, canView, hasOverview, loadFirst, userId]);

  const loadMore = useCallback(async () => {
    const current = batchDataRef.current;
    if (
      !userId
      || browserOffline
      || !current
      || !current.hasMore
      || !current.nextBefore
      || loadingMoreRef.current
      || loadingFirstRef.current
    ) {
      return;
    }
    loadingMoreRef.current = true;
    const seq = fetchSeq.current;
    setLoadingMore(true);
    try {
      const page = await sipApi.batches(planId, {
        limit: SIP_BATCH_PAGE_SIZE,
        before: current.nextBefore
      });
      if (seq !== fetchSeq.current) return;
      const merged = appendSipBatchPage(current, page);
      const saved = writeSipBatchesCache(userId, merged);
      assignBatchData(saved);
      setBatchError("");
      setBatchReauth(false);
    } catch (reason) {
      if (seq !== fetchSeq.current) return;
      setBatchError(formatError(reason));
      if (reason instanceof ApiError && reason.status === 401) setBatchReauth(true);
    } finally {
      loadingMoreRef.current = false;
      setLoadingMore(false);
    }
  }, [assignBatchData, browserOffline, planId, userId]);

  const reloading = Boolean(sip?.refreshing) || batchLoading;
  const reload = useCallback(async () => {
    if (browserOffline || !userId) return;
    await Promise.allSettled([
      sip ? sip.refresh({ force: true }) : Promise.resolve(),
      canView && overview ? loadFirst(true) : Promise.resolve()
    ]);
  }, [browserOffline, canView, loadFirst, overview, sip, userId]);
  const refreshAfterWrite = useCallback(async () => {
    if (browserOffline || !userId) return;
    await Promise.allSettled([
      sip ? sip.refresh({ force: true }) : Promise.resolve(),
      canView ? loadFirst(true) : Promise.resolve()
    ]);
  }, [browserOffline, canView, loadFirst, sip, userId]);

  if (!auth) {
    return (
      <Page className="m-sip-page">
        <AppBar title="计划详情" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="lock"
              title="登录移动端 FundDesk 账号"
              body="全自动定投计划保存在云端账号中。请在 FundDesk 移动网页版登录后查看计划详情与运行记录。"
            />
          </div>
        </div>
      </Page>
    );
  }

  const initialLoading = !sip || (sip.loading && !snapshot);

  if (initialLoading) {
    return (
      <Page className="m-sip-page">
        <AppBar title="计划详情" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container m-sip-container">
            <DetailSkeleton />
          </div>
        </div>
      </Page>
    );
  }

  if (!snapshot) {
    const offline = browserOffline || Boolean(sip?.offline);
    const reauthRequired = Boolean(sip?.reauthRequired);
    return (
      <Page className="m-sip-page">
        <AppBar title="计划详情" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon={reauthRequired ? "lock" : offline ? "cloud" : "warning"}
              title={
                reauthRequired
                  ? "登录已失效"
                  : offline
                    ? "当前离线"
                    : "定投状态读取失败"
              }
              body={
                offline
                  ? "没有可用的云端缓存。恢复网络后会自动重新读取。"
                  : sip?.error || "暂时无法读取云端定投状态，请稍后重试。"
              }
            >
              {reauthRequired ? (
                <Button variant="primary" onClick={() => void auth.signOut()}>
                  重新登录
                </Button>
              ) : !browserOffline ? (
                <Button
                  variant="primary"
                  icon="refresh"
                  disabled={sip?.refreshing}
                  onClick={() => void reload()}
                >
                  {sip?.refreshing ? "正在读取…" : "重新读取"}
                </Button>
              ) : null}
            </EmptyState>
          </div>
        </div>
      </Page>
    );
  }

  if (!canView) {
    return (
      <Page className="m-sip-page">
        <AppBar title="计划详情" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="lock"
              title="定投计划暂未开放"
              body="当前账号未开放定投入口，开放后可在这里查看云端计划、计算依据与运行记录。"
            />
          </div>
        </div>
      </Page>
    );
  }

  if (!overview) {
    const offline = browserOffline || Boolean(sip?.offline);
    const reauthRequired = Boolean(sip?.reauthRequired);
    const loadError = sip?.error ?? "";
    if (reauthRequired || loadError || offline) {
      return (
        <Page className="m-sip-page">
          <AppBar title="计划详情" onBack={back} compact />
          <div className="m-scroll">
            <div className="m-container">
              <EmptyState
                icon={reauthRequired ? "lock" : offline ? "cloud" : "warning"}
                title={
                  reauthRequired
                    ? "登录已失效"
                    : offline
                      ? "当前离线"
                      : "定投状态读取失败"
                }
                body={
                  reauthRequired
                    ? (sip?.error || "登录状态已失效，请重新登录。")
                    : offline
                      ? "当前没有该计划的云端缓存。恢复网络后会自动重新读取。"
                      : loadError
                }
              >
                {reauthRequired ? (
                  <Button variant="primary" onClick={() => void auth.signOut()}>
                    重新登录
                  </Button>
                ) : !browserOffline ? (
                  <Button
                    variant="primary"
                    icon="refresh"
                    disabled={sip?.refreshing}
                    onClick={() => void reload()}
                  >
                    {sip?.refreshing ? "正在读取…" : "重新读取"}
                  </Button>
                ) : null}
              </EmptyState>
            </div>
          </div>
        </Page>
      );
    }
    return (
      <Page className="m-sip-page">
        <AppBar title="计划详情" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="warning"
              title="计划不存在或已不可用"
              body="该计划可能已被删除，或不属于当前账号。可以返回计划列表重新选择。"
            >
              <Button variant="primary" onClick={back}>
                返回定投计划
              </Button>
            </EmptyState>
          </div>
        </div>
      </Page>
    );
  }

  const plan = overview.detail.plan;
  const next = overview.detail.nextExecution ?? overview.summary.nextExecution ?? null;
  const asOfDate = snapshot.asOfDate || batchData?.asOfDate || "";
  const name = sipFundName(board, plan.fundCode);
  const holding = batchData?.holding ?? overview.detail.holding;
  const latestBatch = batchData?.batches[0] ?? null;
  const offline = browserOffline || Boolean(sip?.offline);
  const errorText = sip?.error || batchError;
  const nextText = nextExecutionText(
    plan.status,
    Boolean(next),
    next ? formatSipDate(next.effectiveDate, asOfDate) : ""
  );
  const nextScheduled = next?.scheduledDates
    .map((date) => formatSipDate(date, asOfDate))
    .join("、");
  const nextMerged = Boolean(
    next
    && next.scheduledDates.length > 0
    && (next.scheduledDates.length > 1 || next.scheduledDates[0] !== next.effectiveDate)
  );
  const editValidation = editForm
    ? validateSipFutureEdit(editForm, plan, asOfDate)
    : null;
  const editVisibleError = (field: SipFutureEditField): string | undefined => {
    if (!editAttempted && !editTouched[field]) return undefined;
    return editValidation?.errors[field];
  };
  const reauthRequired = Boolean(sip?.reauthRequired) || batchReauth || writeReauth;
  const canManage = Boolean(
    snapshot.capability.existingAccess
    && sip?.capabilityFresh
    && !offline
    && !sip?.error
    && !batchError
    && !reauthRequired
  );
  const confirmBatch = managePanel?.kind === "notDebitedConfirm"
    ? findSipBatch(batchData?.batches ?? [], managePanel.effectiveDate)
    : null;
  const sheetTitle = !managePanel
    ? ""
    : managePanel.kind === "menu"
      ? "计划管理"
      : managePanel.kind === "status"
        ? STATUS_COPY[managePanel.action].title
        : managePanel.kind === "edit"
          ? "编辑未来"
          : managePanel.kind === "calibrate"
            ? "校准总持仓"
            : managePanel.kind === "notDebitedPick"
              ? "本期未扣款"
              : "确认本期未扣款";
  const sheetSubtitle = !managePanel
    ? undefined
    : managePanel.kind === "menu"
      ? "低频操作，不影响正常自动运行"
      : managePanel.kind === "edit"
        ? "只影响未来，不改变已确认与已入账历史"
        : managePanel.kind === "calibrate"
          ? "把云端总持仓对齐到支付宝/基金公司的真实数字"
          : managePanel.kind === "notDebitedConfirm"
            ? "仅撤回指定的一期"
            : managePanel.kind === "notDebitedPick"
              ? "选择需要撤回的那一期"
              : "可选生效日期，留空由服务端自动排期";

  const openManagePanel = (panel: ManagePanel) => {
    if (writingRef.current || !canManage) return;
    setWriteError("");
    setStatusDateError("");
    setStatusEffectiveFrom("");
    if (panel.kind === "edit") {
      setEditForm(defaultSipFutureEditForm(plan, asOfDate));
      setEditTouched({});
      setEditAttempted(false);
    }
    if (panel.kind === "calibrate") {
      setCalibrateForm(defaultSipHoldingCalibrationForm(holding));
      setCalibrateAttempted(false);
    }
    setManagePanel(panel);
  };

  const closeManagePanel = () => {
    if (writingRef.current) return;
    setManagePanel(null);
    setWriteError("");
    setStatusDateError("");
  };

  const withWriteLock = async (task: () => Promise<void>) => {
    if (writingRef.current) return;
    writingRef.current = true;
    setWriting(true);
    setWriteError("");
    try {
      await task();
    } finally {
      writingRef.current = false;
      setWriting(false);
    }
  };

  const handleWriteError = async (
    reason: unknown,
    options: { conflictToMenu: boolean }
  ) => {
    const message = reason instanceof ApiError ? reason.message : formatError(reason);
    setWriteError(message);
    const status = reason instanceof ApiError ? reason.status : 0;
    if (status === 401) {
      setWriteReauth(true);
      setManagePanel(null);
      await refreshAfterWrite();
    } else if (status === 409) {
      await refreshAfterWrite();
      if (options.conflictToMenu) setManagePanel({ kind: "menu" });
    }
  };

  const submitStatus = async () => {
    if (!managePanel || managePanel.kind !== "status") return;
    if (writingRef.current) return;
    if (!canManage) {
      setWriteError("当前离线或云端状态读取失败，暂不能修改计划；已保留当前只读数据。");
      return;
    }
    const action = managePanel.action;
    const built = buildSipStatusPayload(plan.revision, statusEffectiveFrom, asOfDate);
    if (!built.payload) {
      setStatusDateError(built.error ?? "请检查生效日期。");
      return;
    }
    const payload: SipStatusChangeRequest = built.payload;
    setStatusDateError("");
    await withWriteLock(async () => {
      try {
        if (action === "pause") {
          await sipApi.pausePlan(planId, payload);
        } else if (action === "resume") {
          await sipApi.resumePlan(planId, payload);
        } else {
          await sipApi.stopPlan(planId, payload);
        }
        toast(STATUS_COPY[action].success);
        setManagePanel(null);
        await refreshAfterWrite();
      } catch (reason) {
        await handleWriteError(reason, { conflictToMenu: true });
      }
    });
  };

  const updateEditForm = (patch: Partial<SipFutureEditFormState>) => {
    setEditForm((current) => (current ? { ...current, ...patch } : current));
    setWriteError("");
  };
  const touchEdit = (field: SipFutureEditField) => {
    setEditTouched((current) => (
      current[field] ? current : { ...current, [field]: true }
    ));
  };
  const chooseEditFrequency = (frequency: SipFutureEditFormState["frequency"]) => {
    if (!editForm) return;
    updateEditForm({
      frequency,
      weekday: editForm.weekday ?? 1,
      day: editForm.day ?? 1
    });
  };
  const submitEdit = async () => {
    if (!editForm || writingRef.current) return;
    setEditAttempted(true);
    if (composingRef.current) return;
    if (!canManage) {
      setWriteError("当前离线或云端状态读取失败，暂不能修改计划；已保留当前只读数据。");
      return;
    }
    const validation = validateSipFutureEdit(editForm, plan, asOfDate);
    if (!validation.payload) {
      setWriteError("请先修正表单中标记为无效的内容。");
      return;
    }
    const payload = validation.payload;
    await withWriteLock(async () => {
      try {
        await sipApi.revisePlan(planId, payload);
        toast("未来期次已更新");
        setManagePanel(null);
        await refreshAfterWrite();
      } catch (reason) {
        await handleWriteError(reason, { conflictToMenu: false });
      }
    });
  };

  const submitNotDebited = async (effectiveDate: string) => {
    if (writingRef.current) return;
    if (!canManage) {
      setWriteError("当前离线或云端状态读取失败，暂不能修改计划；已保留当前只读数据。");
      return;
    }
    await withWriteLock(async () => {
      try {
        const response = await sipApi.notDebited(planId, effectiveDate);
        toast(response.changed ? "已撤回所选这一期" : "这一期已处理，无需重复撤回");
        setManagePanel(null);
        await refreshAfterWrite();
      } catch (reason) {
        await handleWriteError(reason, { conflictToMenu: false });
      }
    });
  };

  const calibrateValidation = calibrateForm
    ? validateSipHoldingCalibration(calibrateForm)
    : null;

  const submitCalibrate = async () => {
    if (!calibrateForm || writingRef.current) return;
    setCalibrateAttempted(true);
    if (composingRef.current) return;
    if (!canManage) {
      setWriteError("当前离线或云端状态读取失败，暂不能修改计划；已保留当前只读数据。");
      return;
    }
    const validation = validateSipHoldingCalibration(calibrateForm);
    if (!validation.payload) {
      setWriteError("请先修正表单中标记为无效的内容。");
      return;
    }
    const payload = validation.payload;
    await withWriteLock(async () => {
      try {
        const response = await sipApi.setTotalHolding(plan.fundCode, payload);
        toast(response.changed ? "总持仓已校准" : "总持仓与云端一致，无需校准");
        setManagePanel(null);
        await refreshAfterWrite();
      } catch (reason) {
        await handleWriteError(reason, { conflictToMenu: false });
      }
    });
  };

  const sheetFooter = managePanel?.kind === "status" ? (
    <div className="m-sip-manage-actions">
      <Button onClick={closeManagePanel} disabled={writing}>取消</Button>
      <Button
        variant={managePanel.action === "stop" ? "danger" : "primary"}
        disabled={writing || !canManage}
        onClick={() => void submitStatus()}
      >
        {writing ? "正在提交…" : STATUS_COPY[managePanel.action].confirm}
      </Button>
    </div>
  ) : managePanel?.kind === "notDebitedConfirm" ? (
    <div className="m-sip-manage-actions">
      <Button onClick={closeManagePanel} disabled={writing}>取消</Button>
      <Button
        variant="danger"
        disabled={writing || !canManage}
        onClick={() => void submitNotDebited(managePanel.effectiveDate)}
      >
        {writing ? "正在提交…" : "确认仅撤回这一期"}
      </Button>
    </div>
  ) : managePanel?.kind === "calibrate" ? (
    <div className="m-sip-manage-actions">
      <Button onClick={closeManagePanel} disabled={writing}>取消</Button>
      <Button
        variant="primary"
        disabled={writing || !canManage}
        onClick={() => void submitCalibrate()}
      >
        {writing ? "正在提交…" : "确认校准总持仓"}
      </Button>
    </div>
  ) : managePanel?.kind === "notDebitedPick" ? (
    <div className="m-sip-manage-actions">
      <Button onClick={() => openManagePanel({ kind: "menu" })} disabled={writing}>
        返回计划管理
      </Button>
    </div>
  ) : undefined;

  const editPreviewSchedule = editForm ? {
    frequency: editForm.frequency,
    weekday: editForm.frequency === "weekly" || editForm.frequency === "biweekly"
      ? editForm.weekday
      : null,
    day: editForm.frequency === "monthly" ? editForm.day : null,
    startDate: plan.schedule.startDate,
    endDate: editForm.endDate.trim() || null
  } : null;

  return (
    <Page className="m-sip-page m-sip-detail-page">
      <AppBar
        title="计划详情"
        subtitle={`${name} · 云端自动运行`}
        onBack={back}
        compact
        actions={(
          <>
            <IconButton
              icon={hidden ? "eyeOff" : "eye"}
              label={hidden ? "显示金额" : "隐藏金额"}
              onClick={() => setHidden()}
            />
            <IconButton
              icon="refresh"
              label={
                offline
                  ? "离线中，联网后自动刷新"
                  : reloading
                    ? "正在读取定投详情"
                    : "重新读取计划详情"
              }
              onClick={() => void reload()}
              disabled={offline || reloading}
            />
            {canManage && (
              <IconButton
                icon="more"
                label="计划管理"
                onClick={() => openManagePanel({ kind: "menu" })}
              />
            )}
          </>
        )}
      />
      <div className="m-scroll">
        <div className="m-container m-sip-container">
          {reauthRequired && (
            <Banner tone="error">
              <div className="m-sip-banner-row">
                <span>{sip?.error || "登录状态已失效，请重新登录。"}</span>
                <Button variant="primary" onClick={() => void auth.signOut()}>
                  重新登录
                </Button>
              </div>
            </Banner>
          )}
          {!reauthRequired && offline && (
            <Banner tone="warn" icon="cloud">
              离线中，仅显示上次同步的云端结果；恢复联网后会自动重新读取。
            </Banner>
          )}
          {!reauthRequired && !offline && errorText && (
            <Banner tone="error">
              <div className="m-sip-banner-row">
                <span>
                  {batchData
                    ? `本次读取失败，继续显示上次成功结果：${errorText}`
                    : `运行记录读取失败：${errorText}`}
                </span>
                <Button
                  variant="primary"
                  icon="refresh"
                  disabled={reloading}
                  onClick={() => void reload()}
                >
                  {reloading ? "正在读取…" : "重新读取"}
                </Button>
              </div>
            </Banner>
          )}

          <Card className="m-sip-detail-head">
            <div className="m-sip-plan-head">
              <span className="m-sip-plan-icon"><Icon name="timer" size={18} /></span>
              <div className="m-sip-plan-title">
                <b>{name}</b>
                <small>{plan.fundCode} · 计划 {plan.planId}</small>
              </div>
              <span className={`m-sip-pill ${plan.status}`}>
                {formatSipPlanStatus(plan.status)}
              </span>
            </div>
            <div className="m-sip-plan-amount">
              <strong>
                <SipHiddenMoney hidden={hidden}>{formatSipAmount(plan.amount)}</SipHiddenMoney>
              </strong>
              <span>{formatSipSchedule(plan.schedule)}</span>
            </div>
            <div className="m-sip-clause-grid">
              <div>
                <span>预计费率</span>
                <b>{plan.feeRate}</b>
              </div>
              <div>
                <span>开始日期</span>
                <b>{formatSipDate(plan.schedule.startDate, asOfDate)}</b>
              </div>
              <div>
                <span>结束日期</span>
                <b>
                  {plan.schedule.endDate
                    ? formatSipDate(plan.schedule.endDate, asOfDate)
                    : "长期"}
                </b>
              </div>
              <div>
                <span>计划版本</span>
                <b>v{plan.version}</b>
              </div>
              {plan.confirmedThrough && (
                <div>
                  <span>已处理至</span>
                  <b>{formatSipDate(plan.confirmedThrough, asOfDate)}</b>
                </div>
              )}
            </div>
            <div className="m-sip-next-card">
              <span>下一次执行</span>
              <b>{nextText}</b>
              {plan.status === "active" && next && (
                <small>
                  计划金额{" "}
                  <SipHiddenMoney hidden={hidden}>{formatSipAmount(next.amount)}</SipHiddenMoney>
                  {" · "}预计费率 {next.feeRate}
                  {" · "}版本 v{next.planVersion}
                  {nextMerged ? ` · ${next.scheduledDates.length > 1 ? "合并原计划日" : "原计划日"} ${nextScheduled}` : ""}
                </small>
              )}
              <small>
                {plan.status === "active"
                  ? "按计划自动运行，无需逐期操作，不会发起真实扣款。"
                  : plan.status === "paused"
                    ? "暂停期间不会生成新期次；已有批次与持仓保持不变。"
                    : "停止后不再生成新期次；已入账持仓不会被撤销。"}
              </small>
            </div>
          </Card>

          <Card className="m-sip-detail-holding">
            <SectionTitle title="当前云端持仓" hint="云端计算 · 份额2位 / 每份成本4位" />
            <SipHoldingSummary holding={holding} hidden={hidden} />
          </Card>

          <Card className="m-sip-detail-process">
            <SectionTitle
              title="本期处理过程"
              hint={latestBatch ? formatSipDate(latestBatch.effectiveDate, asOfDate) : undefined}
              action={latestBatch ? <SipBatchPill status={latestBatch.status} /> : undefined}
            />
            {latestBatch ? (
              <>
                <SipBatchTimeline batch={latestBatch} hidden={hidden} asOfDate={asOfDate} />
                <p className="m-sip-process-note">{processNote(latestBatch.status)}</p>
              </>
            ) : batchLoading || !batchData ? (
              <p className="m-sip-inline-loading" role="status">正在读取运行记录…</p>
            ) : (
              <p className="m-sip-inline-empty">
                还没有自动处理记录。到达计划日后，云端会等待官方净值与确认日并自动入账。
              </p>
            )}
          </Card>

          <Card className="m-sip-detail-records">
            <SectionTitle title="运行记录" hint="只保留本计划批次" />
            {batchData && batchData.batches.length > 0 ? (
              <>
                <div className="m-sip-batch-list">
                  {batchData.batches.map((batch) => (
                    <button
                      key={batch.effectiveDate}
                      type="button"
                      className="m-sip-batch-row"
                      aria-label={`查看 ${formatSipDate(batch.effectiveDate, asOfDate)} 期计算依据`}
                      onClick={() => push({
                        kind: "sip-batch-detail",
                        planId,
                        effectiveDate: batch.effectiveDate
                      })}
                    >
                      <span className="m-sip-batch-main">
                        <span className="m-sip-batch-date">
                          <b>{formatSipDate(batch.effectiveDate, asOfDate)}</b>
                          <SipBatchPill status={batch.status} />
                        </span>
                        <span className="m-sip-batch-copy">
                          {batch.posting ? (
                            <>
                              <SipHiddenMoney hidden={hidden}>
                                {formatSipAmount(batch.posting.amount)}
                              </SipHiddenMoney>
                              {" · "}
                              <SipHiddenMoney hidden={hidden}>
                                {formatSipShares(batch.posting.shares)} 份
                              </SipHiddenMoney>
                              {" · "}官方净值{" "}
                              <SipHiddenMoney hidden={hidden}>{batch.posting.nav}</SipHiddenMoney>
                            </>
                          ) : (
                            <>
                              计划金额{" "}
                              <SipHiddenMoney hidden={hidden}>
                                {formatSipAmount(batch.plannedAmount)}
                              </SipHiddenMoney>
                              {" · "}
                              {batch.status === "pending" ? "等待确认份额" : "未自动入账"}
                            </>
                          )}
                        </span>
                      </span>
                      <Icon name="next" size={16} />
                    </button>
                  ))}
                </div>
                {batchData.hasMore ? (
                  <Button
                    block
                    disabled={loadingMore || offline || loadingFirstRef.current}
                    onClick={() => void loadMore()}
                  >
                    {loadingMore
                      ? "正在加载…"
                      : offline
                        ? "离线中，联网后可加载更多"
                        : "加载更多记录"}
                  </Button>
                ) : (
                  <p className="m-sip-batch-end">已显示全部记录</p>
                )}
              </>
            ) : batchLoading || !batchData ? (
              <p className="m-sip-inline-loading" role="status">正在读取运行记录…</p>
            ) : (
              <p className="m-sip-inline-empty">暂无运行记录</p>
            )}
          </Card>

          <Card className="m-sip-disclaimer">
            <Icon name="info" size={16} />
            <p>
              这是按计划与公开净值自动计算的结果，不代表销售平台成交回执。
              按计划与公开净值自动更新 FundDesk 持仓，不会发起真实扣款。
            </p>
          </Card>
        </div>
      </div>
      {managePanel && (
        <BottomSheet
          open
          onClose={closeManagePanel}
          title={sheetTitle}
          subtitle={sheetSubtitle}
          footer={sheetFooter}
        >
          {managePanel.kind === "menu" && (
            <>
              {writeError && <Banner tone="error">{writeError}</Banner>}
              {writeError && managePanel.kind === "menu" && (
                <p className="m-sip-manage-note">
                  已重新读取最新计划状态，请确认后再操作。
                </p>
              )}
              <Banner tone="info" icon="info">
                计划平时由云端自动运行，无需逐期操作；仅在需要暂停、继续、修改未来、停止或更正“本期未扣款”时使用本菜单。
              </Banner>
              {plan.status === "stopped" && (
                <Banner tone="warn">
                  计划已停止，无法继续、编辑或再次停止；仍可单独撤回某一期已入账记录。
                </Banner>
              )}
              <div className="m-action-list">
                {plan.status === "active" && (
                  <ActionRow
                    icon="timer"
                    title="暂停计划"
                    subtitle="停止生成未来期次，保留已有持仓与历史批次"
                    onClick={() => openManagePanel({ kind: "status", action: "pause" })}
                  />
                )}
                {plan.status === "paused" && (
                  <ActionRow
                    icon="refresh"
                    title="继续计划"
                    subtitle="从生效日起恢复自动运行；不会补扣暂停期间"
                    onClick={() => openManagePanel({ kind: "status", action: "resume" })}
                  />
                )}
                {plan.status !== "stopped" && (
                  <ActionRow
                    icon="edit"
                    title="编辑未来"
                    subtitle="只修改未来的金额、费率或周期，历史不变"
                    onClick={() => openManagePanel({ kind: "edit" })}
                  />
                )}
                {plan.status !== "stopped" && (
                  <ActionRow
                    icon="warning"
                    danger
                    title="停止计划"
                    subtitle="只停止未来且不可恢复，不撤销已入账持仓"
                    onClick={() => openManagePanel({ kind: "status", action: "stop" })}
                  />
                )}
                <ActionRow
                  icon="trash"
                  danger
                  title="本期未扣款"
                  subtitle="只撤回指定一期；不停止计划、不影响以后期次"
                  onClick={() => openManagePanel({ kind: "notDebitedPick" })}
                />
                <ActionRow
                  icon="check"
                  title="校准总持仓"
                  subtitle="把云端总份额与总成本对齐到支付宝/基金公司的真实数字"
                  onClick={() => openManagePanel({ kind: "calibrate" })}
                />
              </div>
              <p className="m-sip-manage-note">
                当前状态：{formatSipPlanStatus(plan.status)} · 计划版本 v{plan.revision}。
                状态与版本均来自服务端最新读取结果。
              </p>
            </>
          )}

          {managePanel.kind === "status" && (
            <>
              {writeError && <Banner tone="error">{writeError}</Banner>}
              <Banner tone={managePanel.action === "stop" ? "warn" : "info"}>
                {STATUS_COPY[managePanel.action].impact}
              </Banner>
              <Card className="m-sip-manage-summary">
                <div className="m-sip-manage-summary-head">
                  <b>当前状态：{formatSipPlanStatus(plan.status)}</b>
                  <span>计划版本 v{plan.revision}</span>
                </div>
                <label className="m-field" htmlFor="sip-status-effective-date">
                  <span>生效日期（选填）</span>
                  <input
                    id="sip-status-effective-date"
                    name="statusEffectiveFrom"
                    aria-label="生效日期（选填）"
                    type="date"
                    min={asOfDate || undefined}
                    max={SIP_MAX_DATE}
                    value={statusEffectiveFrom}
                    aria-invalid={statusDateError ? true : undefined}
                    onChange={(event) => {
                      setStatusEffectiveFrom(event.target.value);
                      setStatusDateError("");
                    }}
                  />
                </label>
                <p className="m-sip-field-hint">
                  留空由服务端自动选择最近可用日期（不早于今天并避开已处理批次）；填写时不得早于今天（上海时间 {asOfDate}）。
                </p>
                {statusDateError && (
                  <p className="m-sip-field-error">{statusDateError}</p>
                )}
              </Card>
              <p className="m-sip-manage-note">
                提交使用当前计划版本 v{plan.revision} 进行乐观并发校验；如状态或版本已变化，服务端会拒绝并重新读取最新状态。
              </p>
            </>
          )}

          {managePanel.kind === "edit" && editForm && editValidation && (
            <form
              className="m-sip-form"
              noValidate
              aria-label="编辑未来定投计划"
              onSubmit={(event) => {
                event.preventDefault();
                void submitEdit();
              }}
              onCompositionStart={() => { composingRef.current = true; }}
              onCompositionEnd={() => { composingRef.current = false; }}
              onKeyDown={(event) => {
                if (
                  event.key === "Enter"
                  && (event.nativeEvent.isComposing || event.keyCode === 229)
                ) {
                  event.preventDefault();
                }
              }}
            >
              {writeError && <Banner tone="error">{writeError}</Banner>}
              <section className="m-sip-manage-impact" aria-label="编辑未来影响范围">
                <h3>影响范围</h3>
                <p>
                  仅影响生效日及之后尚未确认的未来期次；生效日前的期次继续按当前版本执行。
                </p>
                <p>
                  不改变已确认或已入账的历史批次、金额、费率和当前云端持仓；生效日及之后未确认的未来版本会被替换。
                </p>
                {plan.confirmedThrough && (
                  <p>
                    当前已确认/入账历史处理至 {formatSipDate(plan.confirmedThrough, asOfDate)}，该日期及之前不会被追溯修改。
                  </p>
                )}
                <p>
                  排期基准沿用当前开始日期 {formatSipDate(plan.schedule.startDate, asOfDate)}，不改变双周锚定。
                </p>
              </section>
              <div className="m-sip-manage-compare" aria-label="条款前后对比">
                <div>
                  <span>当前条款</span>
                  <b>
                    <SipHiddenMoney hidden={hidden}>
                      {formatSipAmount(plan.amount)}
                    </SipHiddenMoney>
                    {" · "}{formatSipSchedule(plan.schedule)}
                    {" · "}费率 {plan.feeRate}
                  </b>
                </div>
                <div>
                  <span>新条款（生效日起）</span>
                  <b>
                    <SipHiddenMoney hidden={hidden}>
                      {editForm.amount.trim()
                        ? formatSipAmount(editForm.amount.trim())
                        : "—"}
                    </SipHiddenMoney>
                    {" · "}{editPreviewSchedule
                      ? formatSipSchedule(editPreviewSchedule)
                      : "—"}
                    {" · "}费率 {editForm.feeRate.trim() || "0"}
                  </b>
                </div>
              </div>
              <Card className="m-sip-form-card">
                <label className="m-field" htmlFor="sip-edit-effective-from">
                  <span>生效日期</span>
                  <input
                    id="sip-edit-effective-from"
                    name="effectiveFrom"
                    aria-label="生效日期"
                    type="date"
                    min={asOfDate ? addSipDays(asOfDate, 1) : undefined}
                    max={SIP_MAX_DATE}
                    value={editForm.effectiveFrom}
                    aria-invalid={editVisibleError("effectiveFrom") ? true : undefined}
                    onChange={(event) =>
                      updateEditForm({ effectiveFrom: event.target.value })}
                    onBlur={() => touchEdit("effectiveFrom")}
                  />
                </label>
                <p className="m-sip-field-hint">
                  必须晚于今天（上海时间 {asOfDate}），且不会追溯修改已确认或已入账历史。
                </p>
                {editVisibleError("effectiveFrom") && (
                  <p className="m-sip-field-error">
                    {editVisibleError("effectiveFrom")}
                  </p>
                )}

                <label className="m-field" htmlFor="sip-edit-amount">
                  <span>每期金额（元）</span>
                  <input
                    id="sip-edit-amount"
                    name="amount"
                    aria-label="每期金额"
                    type={hidden ? "password" : "text"}
                    inputMode="decimal"
                    autoComplete="off"
                    value={editForm.amount}
                    aria-invalid={editVisibleError("amount") ? true : undefined}
                    onChange={(event) => updateEditForm({ amount: event.target.value })}
                    onBlur={() => touchEdit("amount")}
                  />
                </label>
                <p className="m-sip-field-hint">
                  大于 0、最多 2 位小数，单期不超过 99999999.99 元。
                </p>
                {editVisibleError("amount") && (
                  <p className="m-sip-field-error">{editVisibleError("amount")}</p>
                )}

                <label className="m-field" htmlFor="sip-edit-fee-rate">
                  <span>预计费率（选填）</span>
                  <input
                    id="sip-edit-fee-rate"
                    name="feeRate"
                    aria-label="预计费率"
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    value={editForm.feeRate}
                    aria-invalid={editVisibleError("feeRate") ? true : undefined}
                    onChange={(event) => updateEditForm({ feeRate: event.target.value })}
                    onBlur={() => touchEdit("feeRate")}
                  />
                </label>
                <p className="m-sip-field-hint">
                  小数比率（0.15% 填 0.0015），最多 6 位小数且须小于 1；留空按 0。
                </p>
                {editVisibleError("feeRate") && (
                  <p className="m-sip-field-error">{editVisibleError("feeRate")}</p>
                )}
              </Card>

              <Card className="m-sip-form-card">
                <fieldset className="m-sip-fieldset">
                  <legend>定投周期</legend>
                  <div className="m-sip-choice-grid" role="radiogroup" aria-label="定投周期">
                    {SIP_FREQUENCY_OPTIONS.map((option) => (
                      <label
                        key={option.value}
                        className={`m-sip-choice ${editForm.frequency === option.value ? "active" : ""}`}
                      >
                        <input
                          type="radio"
                          name="sip-edit-frequency"
                          value={option.value}
                          checked={editForm.frequency === option.value}
                          onChange={() => chooseEditFrequency(option.value)}
                        />
                        <span>{option.label}</span>
                      </label>
                    ))}
                  </div>
                </fieldset>

                {editForm.frequency === "daily" && (
                  <div className="m-sip-rule-note">
                    <p>每日：每个自然日都是计划日。</p>
                    <p>遇非工作日自动顺延到下一个适用工作日；同一计划多个原计划日顺延重合时只执行一次。</p>
                  </div>
                )}

                {(editForm.frequency === "weekly" || editForm.frequency === "biweekly") && (
                  <div className="m-sip-subfield">
                    <span className="m-sip-subfield-label">
                      {editForm.frequency === "biweekly" ? "每两周的星期" : "每周的星期"}
                    </span>
                    <div className="m-sip-weekday" role="radiogroup" aria-label="每周定投日">
                      {SIP_WEEKDAY_OPTIONS.map((option) => (
                        <label
                          key={option.value}
                          className={`m-sip-day-chip ${editForm.weekday === option.value ? "active" : ""}`}
                        >
                          <input
                            type="radio"
                            name="sip-edit-weekday"
                            value={option.value}
                            checked={editForm.weekday === option.value}
                            onChange={() => updateEditForm({ weekday: option.value })}
                          />
                          <span>{option.label}</span>
                        </label>
                      ))}
                    </div>
                    <p className="m-sip-field-hint">仅可选择周一至周五（工作日）。</p>
                    {editVisibleError("weekday") && (
                      <p className="m-sip-field-error">{editVisibleError("weekday")}</p>
                    )}
                  </div>
                )}

                {editForm.frequency === "monthly" && (
                  <div className="m-sip-subfield">
                    <label className="m-field" htmlFor="sip-edit-month-day">
                      <span>每月日期</span>
                      <select
                        id="sip-edit-month-day"
                        name="day"
                        aria-label="每月日期"
                        value={editForm.day ?? ""}
                        aria-invalid={editVisibleError("day") ? true : undefined}
                        onChange={(event) => {
                          const next = Number(event.target.value);
                          updateEditForm({ day: Number.isInteger(next) ? next : null });
                        }}
                      >
                        {SIP_MONTH_DAY_OPTIONS.map((day) => (
                          <option key={day} value={day}>{day} 日</option>
                        ))}
                      </select>
                    </label>
                    <p className="m-sip-field-hint">每月只允许 1–28 日，不提供月底选项。</p>
                    {editVisibleError("day") && (
                      <p className="m-sip-field-error">{editVisibleError("day")}</p>
                    )}
                  </div>
                )}
              </Card>

              <Card className="m-sip-form-card">
                <label className="m-field" htmlFor="sip-edit-end-date">
                  <span>结束日期（选填）</span>
                  <input
                    id="sip-edit-end-date"
                    name="endDate"
                    aria-label="结束日期"
                    type="date"
                    min={plan.schedule.startDate}
                    max={SIP_MAX_DATE}
                    value={editForm.endDate}
                    aria-invalid={editVisibleError("endDate") ? true : undefined}
                    onChange={(event) => updateEditForm({ endDate: event.target.value })}
                    onBlur={() => touchEdit("endDate")}
                  />
                </label>
                <p className="m-sip-field-hint">
                  不填表示长期有效；结束日期不能早于开始日期（{formatSipDate(plan.schedule.startDate, asOfDate)}）。
                </p>
                {editVisibleError("endDate") && (
                  <p className="m-sip-field-error">{editVisibleError("endDate")}</p>
                )}
              </Card>

              <div className="m-sip-manage-actions">
                <Button onClick={closeManagePanel} disabled={writing}>取消</Button>
                <button
                  type="submit"
                  className="m-button primary"
                  disabled={writing || !canManage}
                >
                  {writing ? "正在保存…" : "保存未来修改"}
                </button>
              </div>
              <p className="m-sip-manage-note">
                提交使用当前计划版本 v{plan.revision}；不会修改已确认或已入账的历史批次，也不会在客户端计算份额、成本或收益。
              </p>
            </form>
          )}

          {managePanel.kind === "calibrate" && calibrateForm && (
            <form
              className="m-sip-form"
              noValidate
              aria-label="校准总持仓"
              onSubmit={(event) => {
                event.preventDefault();
                void submitCalibrate();
              }}
              onCompositionStart={() => { composingRef.current = true; }}
              onCompositionEnd={() => { composingRef.current = false; }}
              onKeyDown={(event) => {
                if (
                  event.key === "Enter"
                  && (event.nativeEvent.isComposing || event.keyCode === 229)
                ) {
                  event.preventDefault();
                }
              }}
            >
              {writeError && <Banner tone="error">{writeError}</Banner>}
              <Banner tone="warn" icon="warning">
                校准会把当前所有已入账期次并入底稿，之后云端持仓以「底稿 + 之后新期次」计算。
                请填写支付宝或基金公司显示的<strong>总份额</strong>（不是定投新增部分）。
              </Banner>
              <Card className="m-sip-form-card">
                <label className="m-field" htmlFor="sip-calibrate-shares">
                  <span>总份额</span>
                  <input
                    id="sip-calibrate-shares"
                    name="calibrateShares"
                    aria-label="总份额"
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    value={calibrateForm.shares}
                    aria-invalid={
                      calibrateAttempted && calibrateValidation?.field === "shares"
                        ? true
                        : undefined
                    }
                    onChange={(event) => {
                      setCalibrateForm((current) => (
                        current ? { ...current, shares: event.target.value } : current
                      ));
                      setWriteError("");
                    }}
                  />
                </label>
                <p className="m-sip-field-hint">
                  当前云端持仓 {formatSipShares(holding.shares)} 份；按支付宝「持有份额」填写，最多 28 位小数。
                </p>
                {calibrateAttempted && calibrateValidation?.field === "shares" && (
                  <p className="m-sip-field-error">{calibrateValidation.error}</p>
                )}
              </Card>

              <Card className="m-sip-form-card">
                <label className="m-field" htmlFor="sip-calibrate-cost">
                  <span>总成本（选填）</span>
                  <input
                    id="sip-calibrate-cost"
                    name="calibrateCostBasis"
                    aria-label="总成本（选填）"
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    value={calibrateForm.costBasis}
                    aria-invalid={
                      calibrateAttempted && calibrateValidation?.field === "costBasis"
                        ? true
                        : undefined
                    }
                    onChange={(event) => {
                      setCalibrateForm((current) => (
                        current ? { ...current, costBasis: event.target.value } : current
                      ));
                      setWriteError("");
                    }}
                  />
                </label>
                <p className="m-sip-field-hint">
                  留空则每份成本显示「成本待补全」；填 0 不允许（份额大于 0 时总成本必须大于 0）。
                </p>
                {calibrateAttempted && calibrateValidation?.field === "costBasis" && (
                  <p className="m-sip-field-error">{calibrateValidation.error}</p>
                )}
              </Card>

              <p className="m-sip-manage-note">
                提交后云端立即按新底稿重算该基金持仓；历史批次记录保留不变。已入账期次
                {holding.accountWatermark > 0 ? "（当前账号水位 " + holding.accountWatermark + "）" : ""}
                会被并入底稿，不会重复计入。
              </p>
            </form>
          )}

          {managePanel.kind === "notDebitedPick" && (
            <>
              {writeError && <Banner tone="error">{writeError}</Banner>}
              <Banner tone="info" icon="info">
                仅撤回选定的一期，不停止计划，也不影响以后各期自动运行。
              </Banner>
              <p className="m-sip-manage-note">
                该入口仅用于真实发生“这期没投成”的例外；平时无需操作，也不会出现在看板待办中。
              </p>
              {batchData?.hasMore && (
                <p className="m-sip-manage-note">
                  还有更早记录未加载；可先在运行记录中加载更多，或进入对应期次后再标记未扣款。
                </p>
              )}
              {(batchData?.batches ?? []).length > 0 ? (
                <div className="m-sip-manage-picks">
                  {(batchData?.batches ?? []).map((batch) => (
                    <button
                      key={batch.effectiveDate}
                      type="button"
                      className="m-sip-manage-pick"
                      aria-label={`选择 ${formatSipDate(batch.effectiveDate, asOfDate)} 这一期`}
                      disabled={writing}
                      onClick={() => {
                        setWriteError("");
                        setManagePanel({
                          kind: "notDebitedConfirm",
                          effectiveDate: batch.effectiveDate
                        });
                      }}
                    >
                      <span className="m-sip-manage-pick-main">
                        <b>{formatSipDate(batch.effectiveDate, asOfDate)}</b>
                        <SipBatchPill status={batch.status} />
                      </span>
                      <span className="m-sip-manage-pick-copy">
                        计划金额{" "}
                        <SipHiddenMoney hidden={hidden}>
                          {formatSipAmount(batch.plannedAmount)}
                        </SipHiddenMoney>
                        {" · "}
                        {batch.absorbed ? "已并入手动总持仓底稿" : "独立自动批次"}
                      </span>
                    </button>
                  ))}
                </div>
              ) : (
                <p className="m-sip-inline-empty">
                  暂无可撤回的期次。到达计划日后，云端会生成批次；只有已存在的批次才能标记未扣款。
                </p>
              )}
            </>
          )}

          {managePanel.kind === "notDebitedConfirm" && (
            <SipNotDebitedConfirmBody
              effectiveDate={managePanel.effectiveDate}
              asOfDate={asOfDate}
              batch={confirmBatch}
              hidden={hidden}
              error={writeError}
            />
          )}
        </BottomSheet>
      )}
    </Page>
  );
}
