import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, formatError, sipApi } from "../../api";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { useMobileHideMoney } from "../hideMoney";
import { useSipOverview } from "../sipContext";
import {
  readSipBatchDetailCache,
  readSipBatchesCache,
  writeSipBatchesCache,
  writeSipBatchDetailCache,
  type SipBatchDetailCache
} from "../sipCache";
import {
  findSipBatch,
  mergeSipBatchFirstPage,
  SIP_BATCH_PAGE_SIZE
} from "../sipBatches";
import {
  formatSipAmount,
  formatSipBatchStatus,
  formatSipDate,
  formatSipDateTime,
  formatSipDecimalFull,
  formatSipSchedule,
  sipFundName
} from "../sipFormat";
import {
  SipBatchPill,
  SipBatchTimeline,
  SipHiddenMoney,
  SipHoldingChange,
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

function cachedBatchDetail(
  userId: number | null | undefined,
  planId: string,
  effectiveDate: string
): SipBatchDetailCache | null {
  const exact = readSipBatchDetailCache(userId, planId, effectiveDate);
  if (exact) return exact;
  const list = readSipBatchesCache(userId, planId);
  if (!list) return null;
  const batch = findSipBatch(list.batches, effectiveDate);
  if (!batch) return null;
  return {
    planId: list.planId,
    fundCode: list.fundCode,
    asOfDate: list.asOfDate,
    batch,
    holding: list.holding,
    savedAt: list.savedAt
  };
}

function missingPostingCopy(status: SipBatchDetailCache["batch"]["status"]): {
  title: string;
  body: string;
} {
  switch (status) {
    case "pending":
      return {
        title: "等待确认份额",
        body: "到计划日后，云端等待官方净值，并在确认日（普通基金 T+1、QDII 通常 T+2）后才计算份额并计入持仓；确认前不提前计入，无需手动操作。"
      };
    case "skipped":
      return {
        title: "本期已跳过",
        body: "本期未自动入账，不影响之后期次自动运行。"
      };
    case "reversed":
      return {
        title: "本期已撤回",
        body: "本期已撤回，不再计入当前持仓。"
      };
    default:
      return {
        title: "计算依据读取中",
        body: "正在读取云端计算依据。"
      };
  }
}

function BatchSkeleton() {
  return (
    <div
      className="m-sip-skeleton"
      role="status"
      aria-label="正在读取计算依据"
      aria-busy="true"
      data-sip-loading="true"
    >
      <div className="m-card m-sip-skeleton-summary" aria-hidden="true">
        <span className="m-sip-skeleton-bar short" />
        <span className="m-sip-skeleton-bar medium" />
        <span className="m-sip-skeleton-bar wide" />
      </div>
      <div className="m-card m-sip-skeleton-card" aria-hidden="true">
        <span className="m-sip-skeleton-bar wide" />
        <span className="m-sip-skeleton-bar medium" />
        <span className="m-sip-skeleton-bar wide" />
      </div>
    </div>
  );
}

export default function SipBatchDetailScreen({
  planId,
  effectiveDate
}: {
  planId: string;
  effectiveDate: string;
}) {
  const { back, board, toast } = useMobile();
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

  const [detail, setDetail] = useState<SipBatchDetailCache | null>(() =>
    cachedBatchDetail(userId, planId, effectiveDate)
  );
  const detailRef = useRef<SipBatchDetailCache | null>(detail);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [batchReauth, setBatchReauth] = useState(false);
  const [notFound, setNotFound] = useState(false);
  const requestSeq = useRef(0);
  const loadingRef = useRef(false);
  const [managePanel, setManagePanel] = useState<"menu" | "confirm" | null>(null);
  const [writeError, setWriteError] = useState("");
  const [writing, setWriting] = useState(false);
  const writingRef = useRef(false);
  const [writeReauth, setWriteReauth] = useState(false);

  const assignDetail = useCallback((next: SipBatchDetailCache | null) => {
    detailRef.current = next;
    setDetail(next);
  }, []);

  useEffect(() => {
    requestSeq.current += 1;
    loadingRef.current = false;
    setLoading(false);
    setError("");
    setBatchReauth(false);
    setNotFound(false);
    assignDetail(cachedBatchDetail(userId, planId, effectiveDate));
  }, [assignDetail, effectiveDate, planId, userId]);

  useEffect(() => {
    if (canView) return;
    requestSeq.current += 1;
    loadingRef.current = false;
    setLoading(false);
  }, [canView]);

  const loadBatch = useCallback(async (force = false) => {
    if (!userId || !canView || browserOffline) return;
    if (loadingRef.current && !force) return;
    loadingRef.current = true;
    const seq = ++requestSeq.current;
    setLoading(true);
    try {
      const response = await sipApi.batch(planId, effectiveDate);
      if (seq !== requestSeq.current) return;
      const saved = writeSipBatchDetailCache(userId, {
        planId: response.planId,
        fundCode: response.fundCode,
        asOfDate: response.asOfDate,
        batch: response.batch,
        holding: response.holding
      });
      assignDetail(saved);
      setError("");
      setBatchReauth(false);
      setNotFound(false);
    } catch (reason) {
      if (seq !== requestSeq.current) return;
      setError(formatError(reason));
      if (reason instanceof ApiError && reason.status === 401) {
        setBatchReauth(true);
      }
      if (reason instanceof ApiError && reason.status === 404) {
        setNotFound(true);
      }
    } finally {
      if (seq === requestSeq.current) {
        loadingRef.current = false;
        setLoading(false);
      }
    }
  }, [assignDetail, browserOffline, canView, effectiveDate, planId, userId]);

  useEffect(() => {
    if (!userId || !canView || browserOffline) return;
    void loadBatch();
  }, [browserOffline, canView, loadBatch, userId]);

  const refreshBatchPage = useCallback(async () => {
    if (!userId || !canView || browserOffline) return;
    const page = await sipApi.batches(planId, { limit: SIP_BATCH_PAGE_SIZE });
    const merged = mergeSipBatchFirstPage(readSipBatchesCache(userId, planId), page);
    writeSipBatchesCache(userId, merged);
  }, [browserOffline, canView, planId, userId]);

  const reload = useCallback(async () => {
    if (browserOffline || !userId) return;
    await Promise.allSettled([
      sip ? sip.refresh({ force: true }) : Promise.resolve(),
      canView ? loadBatch(true) : Promise.resolve()
    ]);
  }, [browserOffline, canView, loadBatch, sip, userId]);

  const refreshAfterWrite = useCallback(async () => {
    if (browserOffline || !userId) return;
    const tasks: Promise<void>[] = [];
    if (sip) tasks.push(sip.refresh({ force: true }));
    if (canView) {
      tasks.push(loadBatch(true));
      tasks.push(refreshBatchPage().catch((reason) => {
        setError(formatError(reason));
        if (reason instanceof ApiError && reason.status === 401) {
          setBatchReauth(true);
        }
      }));
    }
    await Promise.allSettled(tasks);
  }, [browserOffline, canView, loadBatch, refreshBatchPage, sip, userId]);

  if (!auth) {
    return (
      <Page className="m-sip-page">
        <AppBar title="计算依据" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="lock"
              title="登录移动端 FundDesk 账号"
              body="全自动定投计划保存在云端账号中。请在 FundDesk 移动网页版登录后查看本期计算依据。"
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
        <AppBar title="计算依据" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container m-sip-container">
            <BatchSkeleton />
          </div>
        </div>
      </Page>
    );
  }

  if (!snapshot) {
    const offline = browserOffline || Boolean(sip?.offline);
    const reauthRequired = Boolean(sip?.reauthRequired) || writeReauth;
    return (
      <Page className="m-sip-page">
        <AppBar title="计算依据" onBack={back} compact />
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
        <AppBar title="计算依据" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="lock"
              title="定投计划暂未开放"
              body="当前账号未开放定投入口，开放后可在这里查看云端计算依据。"
            />
          </div>
        </div>
      </Page>
    );
  }

  const reauthRequired = Boolean(sip?.reauthRequired) || batchReauth || writeReauth;
  const offline = browserOffline || Boolean(sip?.offline);
  const errorText = sip?.error || error;
  const reloading = Boolean(sip?.refreshing) || loading;

  if (!detail) {
    if (loading || (!errorText && !notFound && !offline)) {
      return (
        <Page className="m-sip-page m-sip-detail-page">
          <AppBar
            title="计算依据"
            subtitle="只读展示采用净值、费率、份额与持仓变化"
            onBack={back}
            compact
          />
          <div className="m-scroll">
            <div className="m-container m-sip-container">
              <BatchSkeleton />
            </div>
          </div>
        </Page>
      );
    }
    return (
      <Page className="m-sip-page">
        <AppBar
          title="计算依据"
          subtitle="只读展示采用净值、费率、份额与持仓变化"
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
                      ? "正在读取计算依据"
                      : "重新读取计算依据"
                }
                onClick={() => void reload()}
                disabled={offline || reloading}
              />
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
            <EmptyState
              icon={reauthRequired ? "lock" : offline ? "cloud" : notFound ? "warning" : "warning"}
              title={
                reauthRequired
                  ? "登录已失效"
                  : offline
                    ? "当前离线"
                    : notFound
                      ? "本期记录不存在或已不可用"
                      : "计算依据读取失败"
              }
              body={
                offline
                  ? "没有可用的本期计算依据缓存。恢复网络后会自动重新读取。"
                  : errorText || "暂时无法读取本期计算依据，请稍后重试。"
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
                  disabled={reloading}
                  onClick={() => void reload()}
                >
                  {reloading ? "正在读取…" : "重新读取"}
                </Button>
              ) : null}
            </EmptyState>
          </div>
        </div>
      </Page>
    );
  }

  const batch = detail.batch;
  const posting = batch.posting;
  const asOfDate = detail.asOfDate || snapshot.asOfDate || "";
  const fundCode = detail.fundCode || overview?.detail.plan.fundCode || "";
  const name = sipFundName(board, fundCode);
  const plan = overview?.detail.plan ?? null;
  const scheduledText = batch.scheduledDates
    .map((date) => formatSipDate(date, asOfDate))
    .join("、");
  const mergedScheduled = batch.scheduledDates.length > 0
    && (batch.scheduledDates.length > 1 || batch.scheduledDates[0] !== batch.effectiveDate);
  const missingCopy = missingPostingCopy(batch.status);
  const canManage = Boolean(
    snapshot.capability.existingAccess
    && sip?.capabilityFresh
    && !offline
    && !sip?.error
    && !error
    && !reauthRequired
  );
  const openManage = () => {
    if (writingRef.current || !canManage) return;
    setWriteError("");
    setManagePanel("menu");
  };
  const closeManage = () => {
    if (writingRef.current) return;
    setManagePanel(null);
    setWriteError("");
  };
  const submitNotDebited = async () => {
    if (writingRef.current) return;
    if (!canManage) {
      setWriteError("当前离线或云端状态读取失败，暂不能修改计划；已保留当前只读数据。");
      return;
    }
    writingRef.current = true;
    setWriting(true);
    setWriteError("");
    try {
      const response = await sipApi.notDebited(planId, effectiveDate);
      toast(response.changed ? "已撤回所选这一期" : "这一期已处理，无需重复撤回");
      setManagePanel(null);
      await refreshAfterWrite();
    } catch (reason) {
      setWriteError(reason instanceof ApiError ? reason.message : formatError(reason));
      const status = reason instanceof ApiError ? reason.status : 0;
      if (status === 401) {
        setWriteReauth(true);
        setManagePanel(null);
        await refreshAfterWrite();
      } else if (status === 409) {
        await refreshAfterWrite();
      }
    } finally {
      writingRef.current = false;
      setWriting(false);
    }
  };

  return (
    <Page className="m-sip-page m-sip-detail-page">
      <AppBar
        title="计算依据"
        subtitle={`${name} · ${formatSipDate(effectiveDate, asOfDate)}这一期`}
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
                    ? "正在读取计算依据"
                    : "重新读取计算依据"
              }
              onClick={() => void reload()}
              disabled={offline || reloading}
            />
            {canManage && (
              <IconButton
                icon="more"
                label="本期管理"
                onClick={openManage}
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
                <span>本次读取失败，继续显示上次成功结果：{errorText}</span>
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
                <small>{fundCode} · {formatSipDate(effectiveDate, asOfDate)}这一期</small>
              </div>
              <SipBatchPill status={batch.status} />
            </div>
            <div className="m-sip-plan-amount">
              <strong>
                <SipHiddenMoney hidden={hidden}>{formatSipAmount(batch.plannedAmount)}</SipHiddenMoney>
              </strong>
              {plan && <span>{formatSipSchedule(plan.schedule)}</span>}
            </div>
            {mergedScheduled && (
              <p className="m-sip-merge-note">
                <Icon name="info" size={14} />
                <span>
                  由 {scheduledText} 的原计划日合并为 {formatSipDate(batch.effectiveDate, asOfDate)} 一次自动批次。
                </span>
              </p>
            )}
          </Card>

          <Card className="m-sip-detail-process">
            <SectionTitle title="本期处理过程" hint="只读时间线" />
            <SipBatchTimeline batch={batch} hidden={hidden} asOfDate={asOfDate} />
          </Card>

          {posting ? (
            <Card className="m-sip-basis-card">
              <SectionTitle
                title="采用净值与计算份额"
                hint="数值由云端计算并保存"
              />
              <dl className="m-sip-kv-grid">
                <div>
                  <dt>净值日期</dt>
                  <dd>{formatSipDate(posting.navDate, asOfDate)}</dd>
                </div>
                <div>
                  <dt>官方净值</dt>
                  <dd><SipHiddenMoney hidden={hidden}>{posting.nav}</SipHiddenMoney></dd>
                </div>
                <div>
                  <dt>净值来源</dt>
                  <dd>{posting.navSource ?? "来源未记录"}</dd>
                </div>
                <div>
                  <dt>预计费率</dt>
                  <dd>{posting.feeRate}</dd>
                </div>
                <div>
                  <dt>计算份额</dt>
                  <dd>
                    <SipHiddenMoney hidden={hidden}>
                      {formatSipDecimalFull(posting.shares)} 份
                    </SipHiddenMoney>
                  </dd>
                </div>
                <div>
                  <dt>计入金额</dt>
                  <dd>
                    <SipHiddenMoney hidden={hidden}>
                      {formatSipAmount(posting.amount)}
                    </SipHiddenMoney>
                  </dd>
                </div>
                <div>
                  <dt>计入成本</dt>
                  <dd>
                    <SipHiddenMoney hidden={hidden}>
                      {formatSipAmount(posting.costBasisDelta)}
                    </SipHiddenMoney>
                  </dd>
                </div>
              </dl>
              {batch.status === "reversed" && (
                <p className="m-sip-batch-note">
                  本期已撤回，以上为撤回前保留的云端计算记录，不重复计入当前持仓。
                </p>
              )}
            </Card>
          ) : (
            <Card className="m-sip-basis-card">
              <SectionTitle title={missingCopy.title} hint="只读" />
              <p className="m-sip-inline-empty">{missingCopy.body}</p>
            </Card>
          )}

          <Card className="m-sip-basis-card">
            <SectionTitle title="本期条款" hint="计划快照" />
            <dl className="m-sip-kv-grid">
              <div>
                <dt>实际执行日</dt>
                <dd>{formatSipDate(batch.effectiveDate, asOfDate)}</dd>
              </div>
              <div>
                <dt>原计划日</dt>
                <dd>{scheduledText || "—"}</dd>
              </div>
              <div>
                <dt>计划金额</dt>
                <dd>
                  <SipHiddenMoney hidden={hidden}>
                    {formatSipAmount(batch.plannedAmount)}
                  </SipHiddenMoney>
                </dd>
              </div>
              <div>
                <dt>计划费率</dt>
                <dd>{batch.plannedFeeRate}</dd>
              </div>
              <div>
                <dt>计划版本</dt>
                <dd>v{batch.planVersion}</dd>
              </div>
              <div>
                <dt>批次序号</dt>
                <dd>{batch.sequence == null ? "待分配" : `#${batch.sequence}`}</dd>
              </div>
              <div>
                <dt>底稿状态</dt>
                <dd>{batch.absorbed ? "已并入手动总持仓底稿" : "独立自动批次"}</dd>
              </div>
              {batch.appliedAt && (
                <div>
                  <dt>自动入账时间</dt>
                  <dd>{formatSipDateTime(batch.appliedAt, asOfDate)}</dd>
                </div>
              )}
            </dl>
          </Card>

          <Card className="m-sip-basis-card">
            <SectionTitle title="持仓前后变化" hint="云端按账号批次顺序计算" />
            {batch.holdingBefore || batch.holdingAfter ? (
              <>
                <SipHoldingChange batch={batch} hidden={hidden} />
                {batch.absorbed && (
                  <p className="m-sip-batch-note">
                    该批次已并入手动总持仓底稿，前后数值按当前底稿展示。
                  </p>
                )}
              </>
            ) : (
              <p className="m-sip-inline-empty">本期尚无持仓变化。</p>
            )}
          </Card>

          <Card className="m-sip-detail-holding">
            <SectionTitle title="当前云端持仓" hint="最近一次云端结果" />
            <SipHoldingSummary holding={detail.holding} hidden={hidden} />
          </Card>

          <Card className="m-sip-disclaimer">
            <Icon name="info" size={16} />
            <p>
              这是按计划与公开净值自动计算的结果，不代表销售平台成交回执。
              不连接交易账户，不代扣、不下单。
            </p>
          </Card>
        </div>
      </div>
      {managePanel && (
        <BottomSheet
          open
          onClose={closeManage}
          title={managePanel === "menu" ? "本期管理" : "确认本期未扣款"}
          subtitle={
            managePanel === "menu"
              ? "低频例外操作，不影响正常自动运行"
              : "仅撤回指定的一期"
          }
          footer={managePanel === "confirm" ? (
            <div className="m-sip-manage-actions">
              <Button onClick={closeManage} disabled={writing}>取消</Button>
              <Button
                variant="danger"
                disabled={writing || !canManage}
                onClick={() => void submitNotDebited()}
              >
                {writing ? "正在提交…" : "确认仅撤回这一期"}
              </Button>
            </div>
          ) : undefined}
        >
          {managePanel === "menu" && (
            <>
              {writeError && <Banner tone="error">{writeError}</Banner>}
              <Banner tone="info" icon="info">
                仅在真实发生“这期没投成”时标记；只撤回指定一期，不停止计划，也不影响以后各期自动运行。
              </Banner>
              {(batch.status === "pending" || batch.status === "applied") ? (
                <div className="m-action-list">
                  <ActionRow
                    icon="trash"
                    danger
                    title="本期未扣款"
                    subtitle={`只撤回 ${formatSipDate(effectiveDate, asOfDate)} 这一期；不会影响以后期次`}
                    onClick={() => {
                      setWriteError("");
                      setManagePanel("confirm");
                    }}
                  />
                </div>
              ) : (
                <Banner tone="info">
                  本期已是{formatSipBatchStatus(batch.status)}，无需重复标记。
                </Banner>
              )}
              {batch.absorbed && (
                <p className="m-sip-manage-note">
                  该批次显示已并入手动总持仓底稿；提交后由服务端判定是否允许撤回，若不允许会原样提示并保留当前数据。
                </p>
              )}
              <p className="m-sip-manage-note">
                这是低频例外入口，不形成日常待办，也不提供手动重试或确认份额。
              </p>
            </>
          )}

          {managePanel === "confirm" && (
            <SipNotDebitedConfirmBody
              effectiveDate={effectiveDate}
              asOfDate={asOfDate}
              batch={batch}
              hidden={hidden}
              error={writeError}
            />
          )}
        </BottomSheet>
      )}
    </Page>
  );
}
