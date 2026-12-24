import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject
} from "react";
import {
  formatChinaDateTime,
  SWIFT_EPOCH,
  type BoardView,
  type SipBatchView,
  type SipCapability,
  type SipPlanListItem
} from "../api";
import type { PcAccount } from "./account";
import type { PcAccountPhase } from "./usePcAccount";
import { usePcSipPlans } from "./usePcSipPlans";
import {
  formatSipAmount,
  formatSipBatchStatus,
  formatSipCostBasis,
  formatSipCostPerShare,
  formatSipDate,
  formatSipDateTime,
  formatSipPlanStatus,
  formatSipShares,
  formatSipSchedule,
  planNextText,
  sipFundName
} from "./planFormat";
import {
  PcSipBatchTimeline,
  PcSipHoldingChange
} from "./PcSipPlanTimeline";
import { PcHiddenMoney } from "./PcHiddenMoney";
import { useMobileHideMoney } from "../shared/hideMoney";

type PlanFilter = "all" | "active" | "paused" | "stopped";

const FILTERS: { key: PlanFilter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "active", label: "自动运行" },
  { key: "paused", label: "已暂停" },
  { key: "stopped", label: "已停止" }
];

function cacheTime(value: number): string {
  if (!value) return "尚未取得";
  return formatChinaDateTime(Math.floor(value / 1000) - SWIFT_EPOCH);
}

function processNote(batch: SipBatchView): string {
  if (batch.absorbed) {
    return "该批次已并入手动总持仓底稿，前后数值按当前底稿展示。";
  }
  switch (batch.status) {
    case "applied":
      return "自动结果为估算口径：按公开净值、计划金额与预计费率计算，不连接交易平台，也不代表成交回执。";
    case "pending":
      return "等待确认份额（普通基金 T+1、QDII 通常 T+2），确认后由云端自动完成，无需保持页面打开。";
    case "skipped":
      return "本期未自动入账，不影响之后期次。";
    case "reversed":
      return "本期已撤回，保留撤回前记录，不重复计入当前持仓。";
  }
}

export default function PcSipPlans({
  account,
  phase,
  capability,
  fresh,
  offline,
  board,
  onAuthFailure
}: {
  account: PcAccount | null;
  phase: PcAccountPhase;
  capability: SipCapability | null;
  fresh: boolean;
  offline: boolean;
  board: BoardView | null;
  onAuthFailure: (reason: unknown) => boolean;
}) {
  const {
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
    retryDetail
  } = usePcSipPlans({ account, capability, fresh, onAuthFailure });
  const [hidden] = useMobileHideMoney();

  const [filter, setFilter] = useState<PlanFilter>("all");
  const [activeRowId, setActiveRowId] = useState<string | null>(null);
  const [focusTick, setFocusTick] = useState(0);
  const rowRefs = useRef(new Map<string, HTMLTableRowElement>());
  const filterRefs = useRef(new Map<PlanFilter, HTMLButtonElement>());
  const drawerHeadingRef = useRef<HTMLHeadingElement>(null);
  const focusDrawerRef = useRef(false);
  const restoreRowRef = useRef<string | null>(null);

  const userId = account?.userId ?? null;
  useEffect(() => {
    setFilter("all");
    setActiveRowId(null);
    restoreRowRef.current = null;
  }, [userId]);

  const plans = useMemo(() => overview?.plans ?? [], [overview]);
  const counts = useMemo(() => ({
    all: plans.length,
    active: plans.filter((plan) => plan.status === "active").length,
    paused: plans.filter((plan) => plan.status === "paused").length,
    stopped: plans.filter((plan) => plan.status === "stopped").length
  }), [plans]);
  const filtered = useMemo(
    () => (filter === "all" ? plans : plans.filter((plan) => plan.status === filter)),
    [filter, plans]
  );

  useEffect(() => {
    if (filtered.length === 0) {
      setActiveRowId(null);
      return;
    }
    if (activeRowId && filtered.some((plan) => plan.planId === activeRowId)) return;
    const preferred = selectedPlanId
      && filtered.some((plan) => plan.planId === selectedPlanId)
      ? selectedPlanId
      : filtered[0].planId;
    setActiveRowId(preferred);
  }, [activeRowId, filtered, selectedPlanId]);

  useEffect(() => {
    if (!selectedPlanId || !focusDrawerRef.current) return;
    focusDrawerRef.current = false;
    drawerHeadingRef.current?.focus();
  }, [focusTick, selectedPlanId]);

  const focusRow = (planId: string | null): boolean => {
    if (!planId) return false;
    const element = rowRefs.current.get(planId);
    if (!element) return false;
    element.focus();
    setActiveRowId(planId);
    return true;
  };

  useEffect(() => {
    if (selectedPlanId !== null) return;
    const target = restoreRowRef.current;
    if (!target) return;
    restoreRowRef.current = null;
    if (focusRow(target)) return;
    filterRefs.current.get(filter)?.focus();
  }, [filter, selectedPlanId]);

  const openPlan = (planId: string, fromKeyboard: boolean) => {
    restoreRowRef.current = null;
    setActiveRowId(planId);
    if (fromKeyboard) {
      focusDrawerRef.current = true;
      setFocusTick((value) => value + 1);
    }
    selectPlan(planId);
  };

  const closeDrawer = () => {
    restoreRowRef.current = selectedPlanId;
    closePlan();
  };

  const onDrawerKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    closeDrawer();
  };

  const onRowKeyDown = (
    event: KeyboardEvent<HTMLTableRowElement>,
    planId: string,
    index: number
  ) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openPlan(planId, true);
      return;
    }
    let targetIndex = -1;
    if (event.key === "ArrowDown") targetIndex = Math.min(index + 1, filtered.length - 1);
    else if (event.key === "ArrowUp") targetIndex = Math.max(index - 1, 0);
    else if (event.key === "Home") targetIndex = 0;
    else if (event.key === "End") targetIndex = filtered.length - 1;
    if (targetIndex < 0) return;
    event.preventDefault();
    const target = filtered[targetIndex];
    if (target) focusRow(target.planId);
  };

  const offlineMode = offline || phase === "offline";
  const reauthMode = phase === "reauth";
  const freshOverview = Boolean(fresh && overview?.source === "fresh");
  const sourceText = !overview
    ? ""
    : freshOverview
      ? `云端只读 · 更新于 ${cacheTime(overview.savedAt)}`
      : offlineMode
        ? `离线只读缓存 · 最后成功更新 ${cacheTime(overview.savedAt)}`
        : reauthMode
          ? `登录已失效 · 只读缓存 · 更新于 ${cacheTime(overview.savedAt)}`
          : `显示上次成功结果 · 更新于 ${cacheTime(overview.savedAt)}`;

  const selected = selectedPlanId
    ? plans.find((plan) => plan.planId === selectedPlanId) ?? null
    : null;
  const selectedDetail = selected && detail
    && detail.plan.plan.planId === selected.planId
    ? detail
    : null;

  if (!overview && !overviewLoading && !overviewError) return null;

  const tabbableId = activeRowId
    && filtered.some((plan) => plan.planId === activeRowId)
    ? activeRowId
    : filtered[0]?.planId ?? null;

  return (
    <section className="pc-plan-overview" aria-labelledby="pc-plan-overview-title">
      <div className="pc-plan-head">
        <div>
          <h3 id="pc-plan-overview-title">计划总览</h3>
          <p className="pc-plan-meta">
            {overview
              ? `${plans.length} 个计划 · 运行中 ${counts.active} · 已暂停 ${counts.paused} · 已停止 ${counts.stopped}`
              : overviewLoading
                ? "正在读取云端计划总览…"
                : ""}
          </p>
        </div>
        <div className="pc-plan-head-actions">
          {overview && (
            <span className={`pc-sip-readonly-badge pc-plan-source${freshOverview ? "" : " stale"}`}>
              {sourceText}
            </span>
          )}
        </div>
      </div>

      {overviewError && (
        <div className="banner error pc-plan-error" role="alert">
          <span>
            {overview
              ? `本次计划总览读取失败，继续显示上次成功结果：${overviewError}`
              : `计划总览读取失败：${overviewError}`}
          </span>
          {fresh && capability?.existingAccess && (
            <button type="button" className="ghost small" onClick={retryOverview}>
              重新读取
            </button>
          )}
        </div>
      )}

      {!overview && overviewLoading && (
        <p className="pc-plan-loading" role="status">正在读取云端计划总览…</p>
      )}

      {!overview && !overviewLoading && !overviewError && (
        <p className="pc-plan-empty">
          当前账号还没有云端定投计划。请到手机网页版「我的 → 定投计划」设置一次，
          之后由云端按计划自动运行，无需逐期操作。
        </p>
      )}

      {overview && (
        <>
          <div className="pc-plan-toolbar">
            <div className="pc-plan-filters" role="group" aria-label="按运行状态筛选计划">
              {FILTERS.map((item) => (
                <button
                  key={item.key}
                  type="button"
                  ref={(element) => {
                    if (element) filterRefs.current.set(item.key, element);
                    else filterRefs.current.delete(item.key);
                  }}
                  className={`pc-plan-filter${filter === item.key ? " active" : ""}`}
                  aria-pressed={filter === item.key}
                  onClick={() => setFilter(item.key)}
                >
                  <span>{item.label}</span>
                  <b>{counts[item.key]}</b>
                </button>
              ))}
            </div>
            <span className="pc-plan-data-date">
              数据日期 {formatSipDate(overview.asOfDate, overview.asOfDate)} · 状态与下一日期来自服务端
            </span>
          </div>

          {overviewLoading && (
            <p className="hint pc-plan-refreshing" role="status">正在刷新云端计划总览…</p>
          )}

          {plans.length === 0 ? (
            <p className="pc-plan-empty">
              当前账号还没有云端定投计划。请到手机网页版「我的 → 定投计划」新建，之后由云端自动运行。
            </p>
          ) : (
            <div className={`pc-plan-layout${selected ? " open" : ""}`}>
              <div className="pc-plan-main">
                {filtered.length === 0 ? (
                  <p className="pc-plan-empty">当前筛选条件下没有计划。</p>
                ) : (
                  <div className="pc-sip-table-wrap pc-plan-table-wrap">
                    <table
                      className="pc-sip-table pc-plan-table"
                      role="grid"
                      aria-label="云端定投计划表"
                    >
                      <caption className="pc-visually-hidden">
                        云端定投计划：基金、金额/周期、下一次自动处理、最近自动入账与运行状态
                      </caption>
                      <colgroup>
                        <col className="pc-plan-col-fund" />
                        <col className="pc-plan-col-amount" />
                        <col className="pc-plan-col-next" />
                        <col className="pc-plan-col-latest" />
                        <col className="pc-plan-col-status" />
                      </colgroup>
                      <thead>
                        <tr>
                          <th scope="col">基金</th>
                          <th scope="col">金额/周期</th>
                          <th scope="col">下一次自动处理</th>
                          <th scope="col">最近自动入账</th>
                          <th scope="col">运行状态</th>
                        </tr>
                      </thead>
                      <tbody>
                        {filtered.map((plan, index) => {
                          const name = sipFundName(board, plan.fundCode);
                          const asOfDate = overview.asOfDate;
                          const nextText = planNextText(
                            plan.status,
                            plan.nextExecution,
                            asOfDate
                          );
                          const latest = plan.latestBatch;
                          const latestStatus = latest
                            ? formatSipBatchStatus(latest.status)
                            : "暂无自动结果";
                          const latestDate = latest
                            ? latest.status === "applied" && latest.appliedAt
                              ? formatSipDateTime(latest.appliedAt, asOfDate)
                              : formatSipDate(latest.effectiveDate, asOfDate)
                            : "";
                          return (
                            <tr
                              key={plan.planId}
                              ref={(element) => {
                                if (element) rowRefs.current.set(plan.planId, element);
                                else rowRefs.current.delete(plan.planId);
                              }}
                              className={`pc-plan-row${
                                selectedPlanId === plan.planId ? " selected" : ""
                              }`}
                              tabIndex={tabbableId === plan.planId ? 0 : -1}
                              aria-selected={selectedPlanId === plan.planId}
                              onClick={() => openPlan(plan.planId, false)}
                              onFocus={() => setActiveRowId(plan.planId)}
                              onKeyDown={(event) => onRowKeyDown(event, plan.planId, index)}
                            >
                              <td className="pc-plan-fund">
                                <strong className="pc-plan-fund-name" title={name}>{name}</strong>
                                <span>{plan.fundCode} · 版本 v{plan.version}</span>
                              </td>
                              <td className="num pc-plan-amount">
                                <strong>
                                  <PcHiddenMoney hidden={hidden}>
                                    {formatSipAmount(plan.amount)}
                                  </PcHiddenMoney>
                                </strong>
                                <span>{formatSipSchedule(plan.schedule)}</span>
                              </td>
                              <td className="pc-plan-next-cell">
                                <strong>{nextText}</strong>
                              </td>
                              <td className="pc-plan-latest-cell">
                                <strong>{latestStatus}</strong>
                                {latestDate && <span>{latestDate}</span>}
                              </td>
                              <td className="pc-plan-status-cell">
                                <span className={`pc-sip-pill ${plan.status}`}>
                                  {formatSipPlanStatus(plan.status)}
                                </span>
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                )}
                <p className="hint pc-plan-footnote">
                  只读计划表：定投的注册、创建与管理只在手机网页版提供，本页只查看云端运行结果。
                </p>
              </div>

              {selected && (
                <aside
                  className="pc-plan-drawer"
                  role="region"
                  aria-label="计划只读详情"
                  onKeyDown={onDrawerKeyDown}
                >
                  <DrawerContent
                    selected={selected}
                    selectedDetail={selectedDetail}
                    board={board}
                    asOfDate={selectedDetail?.asOfDate ?? overview.asOfDate}
                    fresh={freshOverview}
                    offlineMode={offlineMode}
                    reauthMode={reauthMode}
                    detailLoading={detailLoading}
                    detailError={detailError}
                    canRetry={Boolean(fresh && capability?.existingAccess)}
                    onRetry={retryDetail}
                    onClose={closeDrawer}
                    headingRef={drawerHeadingRef}
                    hidden={hidden}
                  />
                </aside>
              )}
            </div>
          )}
        </>
      )}
    </section>
  );
}

function DrawerContent({
  selected,
  selectedDetail,
  board,
  asOfDate,
  fresh,
  offlineMode,
  reauthMode,
  detailLoading,
  detailError,
  canRetry,
  onRetry,
  onClose,
  headingRef,
  hidden
}: {
  selected: SipPlanListItem;
  selectedDetail: ReturnType<typeof usePcSipPlans>["detail"];
  board: BoardView | null;
  asOfDate: string;
  fresh: boolean;
  offlineMode: boolean;
  reauthMode: boolean;
  detailLoading: boolean;
  detailError: string;
  canRetry: boolean;
  onRetry: () => void;
  onClose: () => void;
  headingRef: RefObject<HTMLHeadingElement>;
  hidden: boolean;
}) {
  const plan = selectedDetail?.plan.plan ?? selected;
  const next = selectedDetail?.plan.nextExecution ?? selected.nextExecution;
  const holding = selectedDetail?.plan.holding ?? null;
  const batch = selectedDetail?.batch ?? null;
  const latest = selected.latestBatch;
  const name = sipFundName(board, plan.fundCode);
  const nextText = planNextText(plan.status, next, asOfDate);
  const nextMerged = Boolean(
    next
    && next.scheduledDates.length > 0
    && (
      next.scheduledDates.length > 1
      || next.scheduledDates[0] !== next.effectiveDate
    )
  );
  const nextScheduled = next
    ? next.scheduledDates.map((date) => formatSipDate(date, asOfDate)).join("、")
    : "";
  const badgeText = offlineMode
    ? "离线只读缓存"
    : reauthMode
      ? "登录已失效 · 只读缓存"
      : fresh
        ? "云端只读"
        : "上次成功结果 · 只读";

  return (
    <>
      <header className="pc-plan-drawer-head">
        <div className="pc-plan-drawer-titles">
          <span className="pc-sip-source-badge cloud">{badgeText}</span>
          <h3
            id="pc-plan-drawer-title"
            ref={headingRef}
            tabIndex={-1}
          >
            {name}
          </h3>
          <p>{plan.fundCode} · 计划 {plan.planId}</p>
        </div>
        <div className="pc-plan-drawer-actions">
          <span className={`pc-sip-pill ${plan.status}`}>
            {formatSipPlanStatus(plan.status)}
          </span>
          <button
            type="button"
            className="ghost small"
            aria-label="关闭计划详情"
            onClick={onClose}
          >
            关闭
          </button>
        </div>
      </header>

      {detailLoading && !selectedDetail && (
        <p className="pc-plan-loading" role="status">
          正在读取计划详情与最近一期计算依据…
        </p>
      )}
      {detailLoading && selectedDetail && (
        <p className="hint" role="status">正在刷新计划详情…</p>
      )}
      {detailError && (
        <div className="banner error pc-plan-error" role="alert">
          <span>
            {selectedDetail
              ? `本次读取失败，继续显示上次成功结果：${detailError}`
              : detailError}
          </span>
          {canRetry && (
            <button type="button" className="ghost small" onClick={onRetry}>
              重新读取
            </button>
          )}
        </div>
      )}

      <section className="pc-plan-block" aria-label="计划条款">
        <h4>计划条款</h4>
        <dl className="pc-plan-terms">
          <div>
            <dt>每期金额</dt>
            <dd className="num">
              <PcHiddenMoney hidden={hidden}>
                {formatSipAmount(plan.amount)}
              </PcHiddenMoney>
            </dd>
          </div>
          <div>
            <dt>定投周期</dt>
            <dd>{formatSipSchedule(plan.schedule)}</dd>
          </div>
          <div>
            <dt>预计费率</dt>
            <dd className="num">{plan.feeRate}</dd>
          </div>
          <div>
            <dt>开始日期</dt>
            <dd>{formatSipDate(plan.schedule.startDate, asOfDate)}</dd>
          </div>
          <div>
            <dt>结束日期</dt>
            <dd>
              {plan.schedule.endDate
                ? formatSipDate(plan.schedule.endDate, asOfDate)
                : "长期"}
            </dd>
          </div>
          <div>
            <dt>计划版本</dt>
            <dd>v{plan.version}</dd>
          </div>
          {plan.confirmedThrough && (
            <div>
              <dt>已处理至</dt>
              <dd>{formatSipDate(plan.confirmedThrough, asOfDate)}</dd>
            </div>
          )}
        </dl>
      </section>

      <section className="pc-plan-block pc-plan-next-card" aria-label="下一次执行">
        <span className="pc-plan-block-label">下一次自动处理</span>
        <strong>{nextText}</strong>
        {plan.status === "active" && next && (
          <p>
            计划金额{" "}
            <PcHiddenMoney hidden={hidden}>
              {formatSipAmount(next.amount)}
            </PcHiddenMoney>
            {" · "}预计费率 {next.feeRate} · 版本 v{next.planVersion}
            {nextMerged
              ? ` · ${next.scheduledDates.length > 1 ? "合并原计划日" : "原计划日"} ${nextScheduled}`
              : ""}
          </p>
        )}
        <p>
          {plan.status === "active"
            ? "按计划自动运行，无需逐期操作，不会发起真实扣款。"
            : plan.status === "paused"
              ? "暂停期间不会生成新期次；已有批次与持仓保持不变。"
              : "停止后不再生成新期次；已入账持仓不会被撤销。"}
        </p>
      </section>

      <section className="pc-plan-block" aria-label="当前云端持仓">
        <h4>当前云端持仓</h4>
        {holding ? (
          <>
            <dl className="pc-plan-holding">
              <div>
                <dt>持有份额</dt>
                <dd className="num">
                  <PcHiddenMoney hidden={hidden}>
                    {formatSipShares(holding.shares)} 份
                  </PcHiddenMoney>
                </dd>
              </div>
              <div>
                <dt>每份成本</dt>
                <dd className="num">
                  <PcHiddenMoney hidden={hidden}>
                    {holding.costIncomplete || holding.costPerShare == null
                      ? "成本待补全"
                      : formatSipCostPerShare(holding.costPerShare)}
                  </PcHiddenMoney>
                </dd>
              </div>
              <div>
                <dt>成本基数</dt>
                <dd className="num">
                  <PcHiddenMoney hidden={hidden}>
                    {holding.costIncomplete || holding.costBasis == null
                      ? "成本待补全"
                      : formatSipCostBasis(holding.costBasis)}
                  </PcHiddenMoney>
                </dd>
              </div>
            </dl>
            <p className="hint">由云端按自动批次与底稿计算；份额保留 2 位、每份成本保留 4 位小数，底层计算仍使用精确值。</p>
          </>
        ) : (
          <p className="hint">当前云端持仓尚未缓存；联网读取计划详情后显示。</p>
        )}
      </section>

      <section className="pc-plan-block" aria-label="最近一期处理过程">
        <div className="pc-plan-block-head">
          <h4>最近一期处理过程</h4>
          {latest && (
            <span className={`pc-sip-pill ${latest.status}`}>
              {formatSipBatchStatus(latest.status)}
            </span>
          )}
        </div>
        {batch ? (
          <>
            <p className="hint">
              实际执行日 {formatSipDate(batch.batch.effectiveDate, asOfDate)} · 版本 v{batch.batch.planVersion}
              {" · "}序号 {batch.batch.sequence ?? "—"}
            </p>
            <PcSipBatchTimeline batch={batch.batch} asOfDate={asOfDate} hidden={hidden} />
            <PcSipHoldingChange batch={batch.batch} hidden={hidden} />
            <p className="pc-plan-note">{processNote(batch.batch)}</p>
          </>
        ) : detailLoading ? (
          <p className="hint" role="status">正在读取最近一期计算依据…</p>
        ) : detailError ? (
          <p className="hint">最近一期计算依据暂不可用，见上方读取错误。</p>
        ) : latest ? (
          <p className="hint">
            最近一期批次明细尚未缓存；联网后可查看采用净值、自动入账份额与成本变化。
          </p>
        ) : (
          <p className="hint">
            还没有自动处理记录。到达计划日后，云端会等待官方净值与确认日并自动入账。
          </p>
        )}
      </section>

      <p className="hint pc-plan-disclaimer">
        计划条款与自动结果只读展示；新建、编辑、暂停/继续、停止与「本期未扣款」请到手机网页版「我的 → 定投计划」操作。
        自动结果为估算口径，不连接交易平台。
      </p>
    </>
  );
}
