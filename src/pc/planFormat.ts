import type {
  BoardView,
  SipBatchStatus,
  SipNextExecutionView,
  SipPlanStatus,
  SipScheduleView
} from "../api";

const WEEKDAYS = ["", "周一", "周二", "周三", "周四", "周五"] as const;

function dateParts(value: string): { year: string; month: string; day: string } | null {
  const matched = value.match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!matched) return null;
  return { year: matched[1], month: matched[2], day: matched[3] };
}

export function formatSipDate(value: string | null | undefined, referenceDate?: string): string {
  if (!value) return "—";
  const parts = dateParts(value);
  if (!parts) return value;
  const currentYear = referenceDate ? dateParts(referenceDate)?.year ?? null : null;
  const day = `${Number(parts.month)}月${Number(parts.day)}日`;
  return currentYear && currentYear === parts.year ? day : `${parts.year}年${day}`;
}

export function formatSipDateTime(
  value: string | null | undefined,
  referenceDate?: string
): string {
  if (!value) return "—";
  const matched = value.match(/^(\d{4}-\d{2}-\d{2})[T ](\d{2}):(\d{2})/);
  if (!matched) return formatSipDate(value, referenceDate);
  return `${formatSipDate(matched[1], referenceDate)} ${matched[2]}:${matched[3]}`;
}

export function formatSipSchedule(schedule: SipScheduleView): string {
  switch (schedule.frequency) {
    case "daily":
      return "每日";
    case "weekly":
      return `每${WEEKDAYS[schedule.weekday ?? 0] ?? ""}`;
    case "biweekly":
      return `每两周${WEEKDAYS[schedule.weekday ?? 0] ?? ""}`;
    case "monthly":
      return `每月${schedule.day ?? "—"}日`;
  }
}

export function formatSipPlanStatus(status: SipPlanStatus): string {
  switch (status) {
    case "active":
      return "运行中";
    case "paused":
      return "已暂停";
    case "stopped":
      return "已停止";
  }
}

export function formatSipBatchStatus(status: SipBatchStatus): string {
  switch (status) {
    case "pending":
      return "等待自动处理";
    case "applied":
      return "已自动入账";
    case "skipped":
      return "已跳过";
    case "reversed":
      return "已撤回";
  }
}

export function formatSipAmount(value: string): string {
  const [integer, fraction] = value.split(".");
  const grouped = (integer ?? "0").replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return fraction ? `¥${grouped}.${fraction}` : `¥${grouped}`;
}

export function formatSipFixed(
  value: string | null | undefined,
  digits: number
): string {
  if (value == null) return "—";
  const matched = /^(-?)(\d+)(?:\.(\d+))?$/.exec(value.trim());
  if (!matched) return value;
  const [, sign, integer, fraction = ""] = matched;
  const padded = fraction.padEnd(digits + 1, "0");
  const kept = padded.slice(0, digits);
  const roundUp = Number(padded[digits] ?? "0") >= 5;
  const scaled = BigInt(integer + kept) + (roundUp ? 1n : 0n);
  const raw = scaled.toString().padStart(digits + 1, "0");
  const intRounded = raw.slice(0, raw.length - digits);
  const fracRounded = raw.slice(raw.length - digits);
  const grouped = intRounded.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const body = digits > 0 ? `${grouped}.${fracRounded}` : grouped;
  return scaled === 0n ? body : `${sign}${body}`;
}

/** 持有份额展示：与支付宝一致，四舍五入保留 2 位小数。 */
export function formatSipShares(value: string | null | undefined): string {
  return formatSipFixed(value, 2);
}

/** 每份成本展示：与主看板和支付宝一致，四舍五入保留 4 位小数。 */
export function formatSipCostPerShare(value: string | null | undefined): string {
  if (value == null) return "—";
  return `¥${formatSipFixed(value, 4)}`;
}

/** 成本基数/金额展示：四舍五入保留 2 位小数。 */
export function formatSipCostBasis(value: string | null | undefined): string {
  if (value == null) return "—";
  return `¥${formatSipFixed(value, 2)}`;
}

export function sipFundName(board: BoardView | null | undefined, fundCode: string): string {
  const row = board?.rows.find((item) => item.code === fundCode);
  return row?.name?.trim() || `基金 ${fundCode}`;
}

export function planNextText(
  status: SipPlanStatus,
  next: SipNextExecutionView | null,
  asOfDate: string
): string {
  if (status === "active") {
    return next ? formatSipDate(next.effectiveDate, asOfDate) : "以系统排期为准";
  }
  if (status === "paused") return "暂停期间不生成新期次";
  return "停止后不再执行";
}
