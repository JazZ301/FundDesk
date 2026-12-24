import {
  resolveAutoSyncConflict,
  runAutoSync,
  useAutoSyncState,
  type AutoSyncUiState
} from "./cloudAutoSync";

function formatSyncTime(value: string | null): string {
  if (!value) return "";
  return value.replace("T", " ").slice(0, 16);
}

function statusText(state: AutoSyncUiState): string {
  const synced = state.syncedAt ? ` · 上次同步 ${formatSyncTime(state.syncedAt)}` : "";
  switch (state.status) {
    case "checking":
      return state.running ? "正在检查云端更新…" : "正在加载同步状态…";
    case "notLoggedIn":
      return "未登录云端账号；登录后每天自动同步，保持本地持仓与云端一致。";
    case "idle":
      return "尚未同步；登录后会在每日窗口自动检查云端更新。";
    case "upToDate":
      return `本地与云端已是最新${synced}`;
    case "pulled":
      return `已从云端更新本地持仓${synced}`;
    case "pushed":
      return `已把本机修改同步到云端${synced}`;
    case "conflict":
      return "本地与云端都有修改，请选择保留哪一边。";
    case "reauth":
      return "云端登录已失效，请重新登录后再自动同步。";
    case "disabled":
      return state.message || "账号已被停用，自动同步已暂停。";
    case "error":
      return `自动同步失败：${state.message || "请稍后重试"}`;
    default:
      return "登录后每天自动同步，保持本地持仓与云端一致。";
  }
}

function conflictCodes(label: string, codes: string[]): string {
  if (!codes.length) return "";
  const shown = codes.slice(0, 6).join("、");
  return `${label} ${codes.length} 只（${shown}${codes.length > 6 ? " 等" : ""}）`;
}

export default function CloudAutoSyncPanel() {
  const state = useAutoSyncState();
  const conflict = state.conflict;
  const sipConflict = Boolean(conflict && (conflict.code === "sip_snapshot_conflict" || conflict.fundCode));
  // 只有"本机改了受管基金持仓"可以用底稿表达；删除受管基金（fund_removed）
  // 或服务端未给出细分原因时，仍必须以云端为准。
  const sipAdoptable = Boolean(sipConflict && conflict?.reason === "holding_changed");
  const sipBlocked = sipConflict && !sipAdoptable;
  const details = conflict
    ? [
        conflictCodes("仅本机", conflict.localOnly),
        conflictCodes("仅云端", conflict.cloudOnly),
        conflictCodes("不同", conflict.changed)
      ].filter(Boolean).join("；")
    : "";
  return (
    <div className="cloud-auto-sync" aria-label="每日自动同步">
      <div className="cloud-auto-sync-head">
        <strong>每日自动同步</strong>
        <span className="cloud-auto-sync-badge">每日定时 · 晚间校准</span>
      </div>
      <p className="cloud-auto-sync-status" role="status">{statusText(state)}</p>
      {conflict && (
        <div className="cloud-auto-sync-conflict" role="alert">
          <strong>{conflict.message}</strong>
          {details && <span>{details}</span>}
          {sipAdoptable && (
            <span>
              该基金已启用自动定投，云端份额与成本由定投管理。选择“以本机为准”会把本机份额和成本登记为云端定投底稿（已入账期次并入底稿），之后新期次继续叠加；想按支付宝或基金公司口径修正，请在移动端计划详情里用“校准总持仓”。
            </span>
          )}
          {sipBlocked && (
            <span>
              {conflict?.reason === "fund_removed"
                ? "本机删除了定投受管的基金，删除无法用定投底稿表达：请先在移动端停止该基金的定投计划，或选择“以云端为准”。"
                : "定投基金份额和成本由云端定投管理，不能用手动持仓覆盖，请选择“以云端为准”。"}
            </span>
          )}
          <div className="section-actions">
            <button
              type="button"
              className="primary"
              disabled={state.running}
              onClick={() => void resolveAutoSyncConflict("cloud")}
            >
              以云端为准（覆盖本机）
            </button>
            <button
              type="button"
              className="ghost"
              disabled={state.running || sipBlocked}
              onClick={() => void resolveAutoSyncConflict("local")}
            >
              以本机为准（上传云端）
            </button>
          </div>
        </div>
      )}
      <div className="cloud-auto-sync-actions">
        <button
          type="button"
          className="ghost small"
          disabled={state.running}
          onClick={() => void runAutoSync("manual")}
        >
          {state.running ? "正在同步…" : "立即检查"}
        </button>
        <span>
          每天 22:00 后错峰自动校验一次；若白天已同步过，晚间会再做一次轻量校验，让当天入账的定投及时反映到本机（云端没变不传数据）。仅同步持仓与期货自选，主题、列顺序等设置保留本机，PC 关机时下次启动补同步。
        </span>
      </div>
    </div>
  );
}
