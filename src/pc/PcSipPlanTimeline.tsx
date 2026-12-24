import type { ReactNode } from "react";
import type {
  SipBatchView,
  SipHoldingProjectionView
} from "../api";
import {
  formatSipAmount,
  formatSipCostBasis,
  formatSipCostPerShare,
  formatSipDate,
  formatSipShares
} from "./planFormat";
import { PcHiddenMoney } from "./PcHiddenMoney";

type StepState = "done" | "waiting" | "skipped" | "reversed";

const STATE_LABELS: Record<StepState, string> = {
  done: "已完成",
  waiting: "等待中",
  skipped: "已跳过",
  reversed: "已撤回"
};

function costPerShareText(projection: SipHoldingProjectionView | null): string {
  if (!projection || projection.costPerShare == null) return "成本待补全";
  return formatSipCostPerShare(projection.costPerShare);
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
    <li className="pc-timeline-step" data-state={state}>
      <span className="pc-timeline-marker" aria-hidden="true" />
      <div className="pc-timeline-body">
        <div className="pc-timeline-head">
          <b>{label}</b>
          <span className="pc-timeline-state">{STATE_LABELS[state]}</span>
        </div>
        <p className="pc-timeline-detail">{detail}</p>
        {meta && <p className="pc-timeline-meta">{meta}</p>}
      </div>
    </li>
  );
}

export function PcSipBatchTimeline({
  batch,
  asOfDate,
  hidden
}: {
  batch: SipBatchView;
  asOfDate: string;
  hidden: boolean;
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
    <ol className="pc-timeline" aria-label="最近一期处理时间线">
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
                官方净值 <PcHiddenMoney hidden={hidden}>{posting.nav}</PcHiddenMoney>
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
                <PcHiddenMoney hidden={hidden}>
                  {formatSipShares(posting.shares)} 份
                </PcHiddenMoney>
                {reversed ? "（本期已撤回）" : ""}
              </>
            )
          : pending
            ? "取得官方净值后自动计算份额并计入持仓"
            : "本期未自动入账"}
        meta={posting
          ? (
              <>
                计入金额{" "}
                <PcHiddenMoney hidden={hidden}>
                  {formatSipAmount(posting.amount)}
                </PcHiddenMoney>
                {" · "}预计费率 {posting.feeRate}
              </>
            )
          : pending
            ? "按计划金额、预计费率与官方净值计算"
            : "不影响之后期次自动运行"}
      />
      <TimelineStep
        label="成本/收益更新"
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
              <PcHiddenMoney hidden={hidden}>
                {`持有份额 ${formatSipShares(batch.holdingAfter.shares)} 份 · 每份成本 ${batch.holdingAfter.costPerShare == null ? "成本待补全" : costPerShareText(batch.holdingAfter)}`}
              </PcHiddenMoney>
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

function projectionCell(
  projection: SipHoldingProjectionView | null,
  field: "shares" | "costBasis" | "costPerShare",
  hidden: boolean
) {
  if (!projection) return "—";
  if (field === "shares") {
    return (
      <PcHiddenMoney hidden={hidden}>
        {formatSipShares(projection.shares)} 份
      </PcHiddenMoney>
    );
  }
  if (field === "costBasis") {
    return (
      <PcHiddenMoney hidden={hidden}>
        {projection.costBasis == null ? "成本待补全" : formatSipCostBasis(projection.costBasis)}
      </PcHiddenMoney>
    );
  }
  return (
    <PcHiddenMoney hidden={hidden}>
      {projection.costPerShare == null
        ? "成本待补全"
        : formatSipCostPerShare(projection.costPerShare)}
    </PcHiddenMoney>
  );
}

export function PcSipHoldingChange({
  batch,
  hidden
}: {
  batch: SipBatchView;
  hidden: boolean;
}) {
  if (!batch.holdingBefore && !batch.holdingAfter) return null;
  return (
    <table className="pc-plan-change-table" aria-label="最近一期持仓前后变化">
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
