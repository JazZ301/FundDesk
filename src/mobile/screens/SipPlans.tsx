import type { ReactNode } from "react";
import type { BoardView, SipHoldingView } from "../../api";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { useMobileHideMoney } from "../hideMoney";
import { useSipOverview } from "../sipContext";
import type { SipPlanOverview } from "../sipCache";
import {
  formatSipAmount,
  formatSipBatchStatus,
  formatSipCostPerShare,
  formatSipDate,
  formatSipDateTime,
  formatSipPlanStatus,
  formatSipShares,
  formatSipSchedule,
  latestSipResult,
  nextSipExecution,
  sipFundName,
  sipStatusSummary
} from "../sipFormat";
import {
  AppBar,
  Banner,
  Button,
  Card,
  EmptyState,
  Icon,
  IconButton,
  Page
} from "../ui";

const HIDDEN_MONEY = "••••";

function HiddenMoney({ hidden, children }: { hidden: boolean; children: ReactNode }) {
  if (!hidden) return <>{children}</>;
  return <span aria-label="金额已隐藏">{HIDDEN_MONEY}</span>;
}

function SipSkeleton() {
  return (
    <div
      className="m-sip-skeleton"
      role="status"
      aria-label="正在读取云端定投计划"
      aria-busy="true"
      data-sip-loading="true"
    >
      <div className="m-card m-sip-skeleton-summary" aria-hidden="true">
        <span className="m-sip-skeleton-bar short" />
        <span className="m-sip-skeleton-bar medium" />
        <div className="m-sip-skeleton-row">
          <span className="m-sip-skeleton-chip" />
          <span className="m-sip-skeleton-chip" />
          <span className="m-sip-skeleton-chip" />
        </div>
      </div>
      {[0, 1].map((item) => (
        <div className="m-card m-sip-skeleton-card" aria-hidden="true" key={item}>
          <div className="m-sip-skeleton-row">
            <span className="m-sip-skeleton-circle" />
            <span className="m-sip-skeleton-lines">
              <span className="m-sip-skeleton-bar short" />
              <span className="m-sip-skeleton-bar medium" />
            </span>
            <span className="m-sip-skeleton-pill" />
          </div>
          <span className="m-sip-skeleton-bar wide" />
          <div className="m-sip-skeleton-row">
            <span className="m-sip-skeleton-chip grow" />
            <span className="m-sip-skeleton-chip grow" />
          </div>
          <span className="m-sip-skeleton-bar wide" />
        </div>
      ))}
    </div>
  );
}

function holdingCostText(holding: SipHoldingView): string {
  if (holding.costIncomplete || holding.costPerShare == null) return "成本待补全";
  return formatSipCostPerShare(holding.costPerShare);
}

function SipPlanCard({
  overview,
  board,
  asOfDate,
  hidden,
  onOpen
}: {
  overview: SipPlanOverview;
  board: BoardView;
  asOfDate: string;
  hidden: boolean;
  onOpen: () => void;
}) {
  const plan = overview.detail.plan;
  const next = overview.detail.nextExecution ?? overview.summary.nextExecution;
  const holding = overview.detail.holding;
  const latest = overview.summary.latestBatch;
  const name = sipFundName(board, plan.fundCode);
  // 卡片金额以"下一期实际会执行的金额"为准：改过金额但新版本尚未生效时，
  // 最新版本金额并不是下一期要扣的金额。
  const nextAmount = plan.status === "active" && next ? next.amount : null;
  const shownAmount = nextAmount ?? plan.amount;
  const amountNote = next && nextAmount && nextAmount !== plan.amount
    ? `下一期仍按版本 ${next.planVersion} 执行；新版本 ${formatSipAmount(plan.amount)} 自 ${formatSipDate(plan.effectiveFrom, asOfDate)} 生效`
    : null;
  const nextText = plan.status === "active"
    ? next
      ? formatSipDate(next.effectiveDate, asOfDate)
      : "以系统排期为准"
    : plan.status === "paused"
      ? "暂停期间不生成新期次"
      : "停止后不再执行";
  const latestText = latest
    ? `${formatSipBatchStatus(latest.status)} · ${
        latest.status === "applied" && latest.appliedAt
          ? formatSipDateTime(latest.appliedAt, asOfDate)
          : formatSipDate(latest.effectiveDate, asOfDate)
      }`
    : "暂无自动结果";

  return (
    <article
      className="m-card m-sip-plan-card"
      aria-label={`${name}定投计划`}
      onClick={onOpen}
    >
      <div className="m-sip-plan-head">
        <span className="m-sip-plan-icon"><Icon name="timer" size={18} /></span>
        <div className="m-sip-plan-title">
          <b>{name}</b>
          <small>{plan.fundCode} · 版本 {plan.version}</small>
        </div>
        <span className={`m-sip-pill ${plan.status}`}>{formatSipPlanStatus(plan.status)}</span>
      </div>
      <div className="m-sip-plan-amount">
        <strong>
          <HiddenMoney hidden={hidden}>{formatSipAmount(shownAmount)}</HiddenMoney>
        </strong>
        <span>{formatSipSchedule(plan.schedule)}</span>
      </div>
      {amountNote && (
        <p className="m-sip-plan-amount-note">
          <HiddenMoney hidden={hidden}>{amountNote}</HiddenMoney>
        </p>
      )}
      <div className="m-sip-plan-facts">
        <div className="m-sip-fact">
          <span>下一次执行</span>
          <b>{nextText}</b>
        </div>
        <div className="m-sip-fact">
          <span>最近自动结果</span>
          <b>{latestText}</b>
        </div>
      </div>
      <div className="m-sip-holding-row">
        <span>
          云端持仓{" "}
          <b>
            <HiddenMoney hidden={hidden}>{formatSipShares(holding.shares)} 份</HiddenMoney>
          </b>
        </span>
        <span>
          每份成本{" "}
          <b>
            <HiddenMoney hidden={hidden}>{holdingCostText(holding)}</HiddenMoney>
          </b>
        </span>
      </div>
      <button
        type="button"
        className="m-sip-plan-open"
        onClick={(event) => {
          event.stopPropagation();
          onOpen();
        }}
      >
        <span>查看计算依据与运行记录</span>
        <Icon name="next" size={15} />
      </button>
    </article>
  );
}

export default function SipPlansScreen() {
  const { back, board, push } = useMobile();
  const auth = useOptionalAuth();
  const sip = useSipOverview();
  const [hidden, setHidden] = useMobileHideMoney();
  const browserOffline = typeof navigator !== "undefined" && navigator.onLine === false;

  if (!auth) {
    return (
      <Page className="m-sip-page">
        <AppBar title="定投计划" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="lock"
              title="登录移动端 FundDesk 账号"
              body="全自动定投计划保存在云端账号中。请在 FundDesk 移动网页版登录后查看计划与自动结果。"
            />
          </div>
        </div>
      </Page>
    );
  }

  const snapshot = sip?.snapshot ?? null;
  const plans = snapshot?.plans ?? [];
  const capability = snapshot?.capability;
  const initialLoading = !sip || (sip.loading && !snapshot);
  const canCreate = Boolean(
    capability?.entryEnabled
    && sip?.capabilityFresh
    && !sip.offline
    && !sip.error
    && !sip.reauthRequired
  );
  const canView = Boolean(capability?.entryEnabled || capability?.existingAccess);
  const counts = sipStatusSummary(plans);
  const next = nextSipExecution(plans);
  const latest = latestSipResult(plans);

  const subtitle = initialLoading
    ? "正在读取云端状态"
    : snapshot && plans.length > 0
      ? `${plans.length} 个计划 · 云端自动运行`
      : "云端自动运行与只读结果";

  const retry = () => {
    if (sip) void sip.refresh();
  };

  return (
    <Page className="m-sip-page">
      <AppBar
        title="定投计划"
        subtitle={subtitle}
        onBack={back}
        compact
        actions={auth && snapshot ? (
          <>
            <IconButton
              icon={hidden ? "eyeOff" : "eye"}
              label={hidden ? "显示金额" : "隐藏金额"}
              onClick={() => setHidden()}
            />
            {canCreate && plans.length > 0 && (
              <IconButton
                icon="plus"
                label="新建计划"
                onClick={() => push({ kind: "sip-plan-new" })}
              />
            )}
            <IconButton
              icon="refresh"
              label={
                browserOffline
                  ? "离线中，联网后自动刷新"
                  : sip?.refreshing
                    ? "正在刷新定投计划"
                    : "刷新定投计划"
              }
              onClick={retry}
              disabled={browserOffline || Boolean(sip?.refreshing)}
            />
          </>
        ) : undefined}
      />
      <div className="m-scroll">
        <div className="m-container m-sip-container">
          {initialLoading && <SipSkeleton />}

          {!initialLoading && sip && !snapshot && (
            <EmptyState
              icon={sip.reauthRequired ? "lock" : sip.offline ? "cloud" : "warning"}
              title={
                sip.reauthRequired
                  ? "登录已失效"
                  : sip.offline
                    ? "当前离线"
                    : "定投状态读取失败"
              }
              body={
                sip.offline
                  ? "没有可用的云端缓存。恢复网络后会自动重新读取。"
                  : sip.error || "暂时无法读取云端定投状态，请稍后重试。"
              }
            >
              {sip.reauthRequired ? (
                <Button variant="primary" onClick={() => void auth.signOut()}>
                  重新登录
                </Button>
              ) : !browserOffline ? (
                <Button
                  variant="primary"
                  icon="refresh"
                  disabled={sip.refreshing}
                  onClick={retry}
                >
                  {sip.refreshing ? "正在读取…" : "重新读取"}
                </Button>
              ) : null}
            </EmptyState>
          )}

          {snapshot && (
            <>
              {sip?.reauthRequired && (
                <Banner tone="error">
                  <div className="m-sip-banner-row">
                    <span>{sip.error || "登录状态已失效，请重新登录。"}</span>
                    <Button variant="primary" onClick={() => void auth.signOut()}>
                      重新登录
                    </Button>
                  </div>
                </Banner>
              )}
              {!sip?.reauthRequired && sip?.offline && (
                <Banner tone="warn" icon="cloud">
                  离线中，仅显示上次同步的云端结果；恢复联网后会自动重新读取。
                </Banner>
              )}
              {!sip?.reauthRequired && !sip?.offline && sip?.error && (
                <Banner tone="error">
                  <div className="m-sip-banner-row">
                    <span>本次读取失败，继续显示上次成功结果：{sip.error}</span>
                    <Button
                      variant="primary"
                      icon="refresh"
                      disabled={sip.refreshing}
                      onClick={retry}
                    >
                      {sip.refreshing ? "正在读取…" : "重新读取"}
                    </Button>
                  </div>
                </Banner>
              )}

              {!canView ? (
                <EmptyState
                  icon="lock"
                  title="定投计划暂未开放"
                  body="当前账号未开放定投入口，开放后可在这里查看云端计划、下一次执行与自动结果。"
                />
              ) : plans.length === 0 ? (
                <EmptyState
                  icon="timer"
                  title="还没有定投计划"
                  body={
                    canCreate
                      ? "创建一次后，由云端按计划自动运行并更新持仓，不需要逐期操作。"
                      : "当前没有可显示的计划。新入口暂未开放，本页仅展示云端已有计划与自动结果。"
                  }
                >
                  {canCreate && (
                    <Button
                      variant="primary"
                      icon="plus"
                      onClick={() => push({ kind: "sip-plan-new" })}
                    >
                      开启全自动定投
                    </Button>
                  )}
                </EmptyState>
              ) : (
                <>
                  <Card className="m-sip-overview">
                    <div className="m-sip-overview-head">
                      <div>
                        <span>计划总览</span>
                        <strong>
                          {counts.active > 0
                            ? `${counts.active} 个运行中`
                            : counts.paused > 0
                              ? `${counts.paused} 个已暂停`
                              : "全部已停止"}
                        </strong>
                      </div>
                      <span className="m-sip-overview-next">
                        {next
                          ? `下次 ${formatSipDate(next.next.effectiveDate, snapshot.asOfDate)}`
                          : "暂无未来排期"}
                      </span>
                    </div>
                    <div className="m-sip-overview-counts">
                      <span>运行中 <b>{counts.active}</b></span>
                      <span>已暂停 <b>{counts.paused}</b></span>
                      <span>已停止 <b>{counts.stopped}</b></span>
                    </div>
                    {latest && (
                      <p className="m-sip-overview-latest">
                        最近自动结果：{formatSipBatchStatus(latest.batch.status)}
                        {" · "}
                        {formatSipDate(
                          latest.batch.appliedAt ?? latest.batch.effectiveDate,
                          snapshot.asOfDate
                        )}
                      </p>
                    )}
                  </Card>
                  <div className="m-sip-plan-list">
                    {plans.map((overview) => (
                      <SipPlanCard
                        key={overview.detail.plan.planId}
                        overview={overview}
                        board={board}
                        asOfDate={snapshot.asOfDate}
                        hidden={hidden}
                        onOpen={() =>
                          push({
                            kind: "sip-plan-detail",
                            planId: overview.detail.plan.planId
                          })}
                      />
                    ))}
                  </div>
                  <Card className="m-sip-disclaimer">
                    <Icon name="info" size={16} />
                    <p>按计划与公开净值自动计算并更新云端持仓，不会发起真实扣款；结果不代表销售平台成交回执。</p>
                  </Card>
                </>
              )}
            </>
          )}
        </div>
      </div>
    </Page>
  );
}
