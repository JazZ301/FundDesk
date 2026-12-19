import type {
  BoardView,
  SipBatchStatus,
  SipNextExecutionView,
  SipPlanListItem,
  SipPlanStatus,
  SipScheduleView
} from "../api";
import type { SipPlanOverview } from "./sipCache";

const WEEKDAYS = ["", "周一", "周二", "周三", "周四", "周五"] as const;

function dateParts(value: string): { year: string; month: string; day: string } | null {
  const matched = value.match(/^(\d{4})-(\d{2})-(\d{2})/);
  if (!matched) return null;
  return { year: matched[1], month: matched[2], day: matched[3] };
}

function referenceYear(referenceDate?: string): string | null {
  if (!referenceDate) return null;
  return dateParts(referenceDate)?.year ?? null;
}

export function formatSipDate(value: string | null | undefined, referenceDate?: string): string {
  if (!value) return "—";
  const parts = dateParts(value);
  if (!parts) return value;
  const currentYear = referenceYear(referenceDate);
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

export function formatSipDecimal(value: string | null | undefined, maxFraction = 6): string {
  if (value == null) return "—";
  const [integer, fraction = ""] = value.split(".");
  if (!fraction) return integer;
  const truncated = fraction.length > maxFraction;
  const clippedRaw = fraction.slice(0, maxFraction);
  const clipped = clippedRaw.replace(/0+$/, "");
  if (!clipped) return truncated ? `${integer}.${clippedRaw}…` : integer;
  return `${integer}.${clipped}${truncated ? "…" : ""}`;
}

export function formatSipDecimalFull(value: string | null | undefined): string {
  if (value == null) return "—";
  const [integer, fraction = ""] = value.split(".");
  const grouped = (integer ?? "0").replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return fraction ? `${grouped}.${fraction}` : grouped;
}

export function sipFundName(board: BoardView | null | undefined, fundCode: string): string {
  const row = board?.rows.find((item) => item.code === fundCode);
  return row?.name?.trim() || `基金 ${fundCode}`;
}

export type SipLatestResult = {
  overview: SipPlanOverview;
  batch: NonNullable<SipPlanListItem["latestBatch"]>;
};

export function latestSipResult(plans: SipPlanOverview[]): SipLatestResult | null {
  let latest: SipLatestResult | null = null;
  let latestKey = "";
  for (const overview of plans) {
    const batch = overview.summary.latestBatch;
    if (!batch) continue;
    const key = batch.appliedAt ?? `${batch.effectiveDate}T00:00:00`;
    if (!latest || key > latestKey) {
      latest = { overview, batch };
      latestKey = key;
    }
  }
  return latest;
}

export type SipNextPlan = {
  overview: SipPlanOverview;
  next: SipNextExecutionView;
};

export function nextSipExecution(plans: SipPlanOverview[]): SipNextPlan | null {
  let next: SipNextPlan | null = null;
  for (const overview of plans) {
    if (overview.detail.plan.status !== "active") continue;
    const candidate = overview.detail.nextExecution ?? overview.summary.nextExecution;
    if (!candidate) continue;
    if (!next || candidate.effectiveDate < next.next.effectiveDate) {
      next = { overview, next: candidate };
    }
  }
  return next;
}

export function sipStatusSummary(plans: SipPlanOverview[]): {
  active: number;
  paused: number;
  stopped: number;
} {
  return plans.reduce(
    (summary, overview) => {
      summary[overview.detail.plan.status] += 1;
      return summary;
    },
    { active: 0, paused: 0, stopped: 0 }
  );
}
