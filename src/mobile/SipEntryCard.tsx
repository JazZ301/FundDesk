import { useOptionalAuth } from "./auth";
import { useMobile } from "./context";
import { useSipOverview, type SipOverviewState } from "./sipContext";
import {
  formatSipBatchStatus,
  formatSipDate,
  latestSipResult,
  nextSipExecution,
  sipStatusSummary
} from "./sipFormat";
import { Card, Icon } from "./ui";

export type SipEntryTone =
  | "active"
  | "paused"
  | "stopped"
  | "readonly"
  | "offline"
  | "error"
  | "loading"
  | "guest";

export type SipEntrySummary = {
  subtitle: string;
  badge: string;
  tone: SipEntryTone;
};

export function describeSipEntry(
  sip: SipOverviewState | null,
  authenticated: boolean
): SipEntrySummary {
  if (!authenticated) {
    return {
      subtitle: "登录移动端 FundDesk 账号后查看",
      badge: "需登录",
      tone: "guest"
    };
  }
  if (!sip || (sip.loading && !sip.snapshot)) {
    return {
      subtitle: "正在读取云端状态…",
      badge: "读取中",
      tone: "loading"
    };
  }
  if (!sip.snapshot) {
    if (sip.offline) {
      return {
        subtitle: "当前离线，暂无云端缓存",
        badge: "离线",
        tone: "offline"
      };
    }
    return {
      subtitle: sip.error ? `读取失败：${sip.error}` : "正在读取云端状态…",
      badge: sip.error ? "错误" : "读取中",
      tone: sip.error ? "error" : "loading"
    };
  }

  const { capability, plans, asOfDate } = sip.snapshot;
  const canCreate = capability.entryEnabled
    && sip.capabilityFresh
    && !sip.offline
    && !sip.error;
  let summary: SipEntrySummary;

  if (!capability.existingAccess && !capability.entryEnabled) {
    summary = {
      subtitle: "当前账号暂未开放",
      badge: "暂未开放",
      tone: "readonly"
    };
  } else if (plans.length === 0) {
    summary = canCreate
      ? {
          subtitle: "创建一次，由云端自动运行并更新持仓",
          badge: "可创建",
          tone: "active"
        }
      : capability.existingAccess
        ? {
            subtitle: "暂无计划，云端已有记录仍会继续显示",
            badge: "只读",
            tone: "readonly"
          }
        : {
            subtitle: "当前账号暂未开放",
            badge: "暂未开放",
            tone: "readonly"
          };
  } else {
    const counts = sipStatusSummary(plans);
    const next = nextSipExecution(plans);
    const latest = latestSipResult(plans);
    const parts: string[] = [`${plans.length} 个计划`];
    if (counts.active > 0) parts.push(`${counts.active} 个运行中`);
    else if (counts.paused > 0) parts.push(`${counts.paused} 个已暂停`);
    else parts.push(`${counts.stopped} 个已停止`);
    if (next) parts.push(`下次 ${formatSipDate(next.next.effectiveDate, asOfDate)}`);
    if (latest) {
      if (latest.batch.status === "applied") {
        parts.push(
          `最近自动入账 ${formatSipDate(latest.batch.appliedAt ?? latest.batch.effectiveDate, asOfDate)}`
        );
      } else {
        parts.push(`最近${formatSipBatchStatus(latest.batch.status)}`);
      }
    }
    summary = {
      subtitle: parts.join(" · "),
      badge: counts.active > 0 ? "自动运行" : counts.paused > 0 ? "已暂停" : "已停止",
      tone: counts.active > 0 ? "active" : counts.paused > 0 ? "paused" : "stopped"
    };
  }

  if (sip.reauthRequired) {
    return {
      subtitle: "登录已失效，请重新登录",
      badge: "需登录",
      tone: "error"
    };
  }
  if (sip.offline) {
    return {
      subtitle: `${summary.subtitle} · 离线`,
      badge: "离线",
      tone: "offline"
    };
  }
  if (sip.error) {
    return {
      subtitle: `${summary.subtitle} · 本次同步失败`,
      badge: "同步失败",
      tone: "error"
    };
  }
  return summary;
}

export function SipEntryCard() {
  const { push } = useMobile();
  const auth = useOptionalAuth();
  const sip = useSipOverview();

  if (auth && sip && sip.loading && !sip.snapshot) {
    return (
      <div
        className="m-card m-sip-entry m-sip-entry-skeleton"
        role="status"
        aria-label="正在读取定投计划"
        data-sip-loading="true"
      >
        <span className="m-sip-skeleton-circle" aria-hidden="true" />
        <span className="m-sip-skeleton-lines" aria-hidden="true">
          <span className="m-sip-skeleton-bar short" />
          <span className="m-sip-skeleton-bar" />
        </span>
      </div>
    );
  }

  const summary = describeSipEntry(sip, Boolean(auth));
  return (
    <Card className={`m-sip-entry ${summary.tone}`} onClick={() => push({ kind: "sip-plans" })}>
      <span className="m-sip-entry-icon"><Icon name="timer" size={20} /></span>
      <span className="m-sip-entry-copy">
        <b>定投计划</b>
        <span>{summary.subtitle}</span>
      </span>
      <span className={`m-sip-pill ${summary.tone}`}>{summary.badge}</span>
      <Icon name="next" size={16} className="m-sip-entry-next" />
    </Card>
  );
}
