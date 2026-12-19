import type { SipBatchView } from "../api";
import {
  formatSipAmount,
  formatSipDate
} from "./sipFormat";
import { SipBatchPill, SipHiddenMoney } from "./sipBatchView";
import { Banner, Card } from "./ui";

export function SipNotDebitedConfirmBody({
  effectiveDate,
  asOfDate,
  batch,
  hidden,
  error
}: {
  effectiveDate: string;
  asOfDate: string;
  batch: SipBatchView | null;
  hidden: boolean;
  error: string;
}) {
  const dateText = formatSipDate(effectiveDate, asOfDate);
  return (
    <>
      {error && <Banner tone="error">{error}</Banner>}
      <Banner tone="info" icon="info">
        仅撤回 {dateText} 这一期，不停止计划，也不影响以后各期自动运行。
      </Banner>
      {batch && (
        <Card className="m-sip-manage-summary">
          <div className="m-sip-manage-summary-head">
            <b>{dateText} 这一期</b>
            <SipBatchPill status={batch.status} />
          </div>
          <dl className="m-sip-kv-grid">
            <div>
              <dt>计划金额</dt>
              <dd>
                <SipHiddenMoney hidden={hidden}>
                  {formatSipAmount(batch.plannedAmount)}
                </SipHiddenMoney>
              </dd>
            </div>
            <div>
              <dt>计划版本</dt>
              <dd>v{batch.planVersion}</dd>
            </div>
            <div>
              <dt>底稿状态</dt>
              <dd>{batch.absorbed ? "已并入当前总持仓底稿" : "独立自动批次"}</dd>
            </div>
            <div>
              <dt>撤回范围</dt>
              <dd>仅本期</dd>
            </div>
          </dl>
        </Card>
      )}
      <p className="m-sip-manage-note">
        已入账批次撤回后会从当前云端持仓中扣除这一期；已跳过或已撤回的期次不会重复处理。
        已并入手动总持仓底稿或已处理的批次由服务端判定，若不允许会原样提示并保留当前数据。
      </p>
    </>
  );
}
