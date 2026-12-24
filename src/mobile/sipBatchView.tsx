import type { ReactNode } from "react";
import type {
  SipBatchStatus,
  SipBatchView,
  SipHoldingProjectionView,
  SipHoldingView
} from "../api";
import {
  formatSipAmount,
  formatSipBatchStatus,
  formatSipCostBasis,
  formatSipCostPerShare,
  formatSipDate,
  formatSipShares
} from "./sipFormat";
import { Icon } from "./ui";

export const SIP_HIDDEN_MONEY = "••••";

export function SipHiddenMoney({
  hidden,
  children
}: {
  hidden: boolean;
  children: ReactNode;
}) {
  if (!hidden) return <>{children}</>;
  return <span aria-label="金额已隐藏">{SIP_HIDDEN_MONEY}</span>;
}

export function SipBatchPill({ status }: { status: SipBatchStatus }) {
  return <span className={`m-sip-pill ${status}`}>{formatSipBatchStatus(status)}</span>;
}

type StepState = "done" | "waiting" | "skipped" | "reversed";

function stateLabel(state: StepState): string {
  switch (state) {
    case "done":
      return "已完成";
    case "waiting":
      return "等待中";
    case "skipped":
      return "已跳过";
    case "reversed":
      return "已撤回";
  }
}

function stateIcon(state: StepState): string {
  switch (state) {
    case "done":
      return "check";
    case "waiting":
      return "timer";
    case "skipped":
      return "close";
    case "reversed":
      return "back";
  }
}

function TimelineStep({
  label,
  state,
  detail,
  meta
}: {
  label: string;
  state: StepState;
  detail: ReactNode;
  meta?: ReactNode;
}) {
  return (
    <li className="m-sip-timeline-step" data-state={state}>
      <span className="m-sip-timeline-marker" aria-hidden="true">
        <Icon name={stateIcon(state)} size={13} />
      </span>
      <div className="m-sip-timeline-body">
        <div className="m-sip-timeline-head">
          <b>{label}</b>
          <span className="m-sip-timeline-state">{stateLabel(state)}</span>
        </div>
        <p className="m-sip-timeline-detail">{detail}</p>
        {meta && <p className="m-sip-timeline-meta">{meta}</p>}
      </div>
    </li>
  );
}

function costPerShareText(projection: SipHoldingProjectionView | null): string {
  if (!projection || projection.costPerShare == null) return "成本待补全";
  return formatSipCostPerShare(projection.costPerShare);
}

export function SipBatchTimeline({
  batch,
  hidden,
  asOfDate
}: {
  batch: SipBatchView;
  hidden: boolean;
  asOfDate: string;
}) {
  const posting = batch.posting;
  const pending = batch.status === "pending";
  const reversed = batch.status === "reversed";
  const scheduledText = batch.scheduledDates
    .map((date) => formatSipDate(date, asOfDate))
    .join("、");
  const showOriginalDates = batch.scheduledDates.length > 0
    && (batch.scheduledDates.length > 1 || batch.scheduledDates[0] !== batch.effectiveDate);
  const navState: StepState = posting ? "done" : pending ? "waiting" : "skipped";
  const postingState: StepState = posting
    ? (reversed ? "reversed" : "done")
    : pending
      ? "waiting"
      : "skipped";
  const returnState: StepState = batch.status === "applied"
    ? "done"
    : reversed
      ? "reversed"
      : pending
        ? "waiting"
        : "skipped";

  return (
    <ol className="m-sip-timeline" aria-label="本期处理时间线">
      <TimelineStep
        label="到计划日"
        state="done"
        detail={`实际执行日 ${formatSipDate(batch.effectiveDate, asOfDate)}`}
        meta={showOriginalDates
          ? `${batch.scheduledDates.length > 1 ? "合并原计划日" : "原计划日"} ${scheduledText}`
          : undefined}
      />
      <TimelineStep
        label="官方净值"
        state={navState}
        detail={posting
          ? `采用 ${formatSipDate(posting.navDate, asOfDate)} 官方净值`
          : pending
            ? "等待确认份额，系统会自动处理"
            : "本期未取得官方净值"}
        meta={posting
          ? (
            <>
              官方净值 <SipHiddenMoney hidden={hidden}>{posting.nav}</SipHiddenMoney>
              {" · "}来源：{posting.navSource ?? "来源未记录"}
            </>
          )
          : pending
            ? "采用实际执行日当天或之后第一份官方披露净值"
            : "本期已跳过，不采用估值替代"}
      />
      <TimelineStep
        label="自动入账"
        state={postingState}
        detail={posting
          ? (
            <>
              自动入账份额{" "}
              <SipHiddenMoney hidden={hidden}>
                {formatSipShares(posting.shares)} 份
              </SipHiddenMoney>
              {reversed ? "（本期已撤回）" : ""}
            </>
          )
          : pending
            ? "取得官方净值后自动计算份额并计入持仓"
            : "本期未自动入账"}
        meta={posting
          ? (
            <>
              计入金额 <SipHiddenMoney hidden={hidden}>{formatSipAmount(posting.amount)}</SipHiddenMoney>
              {" · "}预计费率 {posting.feeRate}
            </>
          )
          : pending
            ? "按计划金额、预计费率与官方净值计算"
            : "不影响之后期次自动运行"}
      />
      <TimelineStep
        label="收益更新"
        state={returnState}
        detail={batch.status === "applied"
          ? "持仓与成本已由云端更新"
          : reversed
            ? "本期已撤回，不重复计入当前持仓"
            : pending
              ? "入账后按最新官方净值更新"
              : "未发生持仓变化"}
        meta={batch.status === "applied" && batch.holdingAfter
          ? (
            <>
              持有份额{" "}
              <SipHiddenMoney hidden={hidden}>
                {formatSipShares(batch.holdingAfter.shares)} 份
              </SipHiddenMoney>
              {" · "}每份成本{" "}
              {batch.holdingAfter.costPerShare == null
                ? "成本待补全"
                : <SipHiddenMoney hidden={hidden}>{costPerShareText(batch.holdingAfter)}</SipHiddenMoney>}
            </>
          )
          : reversed
            ? "仅撤回这一期，历史批次保留"
            : pending
              ? "无需保持页面打开"
              : undefined}
      />
    </ol>
  );
}

export function SipHoldingSummary({
  holding,
  hidden
}: {
  holding: SipHoldingView;
  hidden: boolean;
}) {
  const costIncomplete = holding.costIncomplete || holding.costPerShare == null;
  return (
    <div className="m-sip-holding-grid">
      <div className="m-sip-holding-cell">
        <span>持有份额</span>
        <b>
          <SipHiddenMoney hidden={hidden}>
            {formatSipShares(holding.shares)} 份
          </SipHiddenMoney>
        </b>
      </div>
      <div className="m-sip-holding-cell">
        <span>每份成本</span>
        <b>
          {costIncomplete
            ? "成本待补全"
            : (
              <SipHiddenMoney hidden={hidden}>
                {formatSipCostPerShare(holding.costPerShare)}
              </SipHiddenMoney>
            )}
        </b>
      </div>
      <div className="m-sip-holding-cell">
        <span>成本基数</span>
        <b>
          {costIncomplete || holding.costBasis == null
            ? "成本待补全"
            : (
              <SipHiddenMoney hidden={hidden}>
                {formatSipCostBasis(holding.costBasis)}
              </SipHiddenMoney>
            )}
        </b>
      </div>
    </div>
  );
}

function projectionCell(
  projection: SipHoldingProjectionView | null,
  field: "shares" | "costBasis" | "costPerShare",
  hidden: boolean
) {
  if (!projection) return "—";
  if (field === "shares") {
    return (
      <SipHiddenMoney hidden={hidden}>
        {formatSipShares(projection.shares)} 份
      </SipHiddenMoney>
    );
  }
  if (field === "costBasis") {
    if (projection.costBasis == null) return "成本待补全";
    return (
      <SipHiddenMoney hidden={hidden}>
        {formatSipCostBasis(projection.costBasis)}
      </SipHiddenMoney>
    );
  }
  if (projection.costPerShare == null) return "成本待补全";
  return (
    <SipHiddenMoney hidden={hidden}>
      {formatSipCostPerShare(projection.costPerShare)}
    </SipHiddenMoney>
  );
}

export function SipHoldingChange({
  batch,
  hidden
}: {
  batch: SipBatchView;
  hidden: boolean;
}) {
  if (!batch.holdingBefore && !batch.holdingAfter) return null;
  return (
    <table className="m-sip-change-table" aria-label="持仓前后变化">
      <thead>
        <tr>
          <th scope="col">项目</th>
          <th scope="col">追加前</th>
          <th scope="col">追加后</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <th scope="row">持有份额</th>
          <td>{projectionCell(batch.holdingBefore, "shares", hidden)}</td>
          <td>{projectionCell(batch.holdingAfter, "shares", hidden)}</td>
        </tr>
        <tr>
          <th scope="row">成本基数</th>
          <td>{projectionCell(batch.holdingBefore, "costBasis", hidden)}</td>
          <td>{projectionCell(batch.holdingAfter, "costBasis", hidden)}</td>
        </tr>
        <tr>
          <th scope="row">每份成本</th>
          <td>{projectionCell(batch.holdingBefore, "costPerShare", hidden)}</td>
          <td>{projectionCell(batch.holdingAfter, "costPerShare", hidden)}</td>
        </tr>
      </tbody>
    </table>
  );
}
