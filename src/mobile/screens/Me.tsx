import { useState } from "react";
import {
  ApiError,
  api,
  authApi,
  formatError,
  isNative
} from "../../api";
import { useOptionalAuth } from "../auth";
import { readDraft } from "../cache";
import {
  formatCloudTime,
  restoreCloudLatest,
  syncToCloud
} from "../cloudSync";
import { useMobile } from "../context";
import { MOBILE_REFRESH_SECONDS } from "../config";
import {
  ActionRow,
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  Icon,
  IconButton,
  Page,
  SectionTitle
} from "../ui";

export const MOBILE_VERSION = "1.1.0";
export const WEB_BUILD = "2026.12.16.6";

export default function MeScreen() {
  const {
    board,
    push,
    toast,
    updateBoard,
    nativeUpdate,
    syncReminderDismissed,
    dismissSyncReminder,
    showSyncReminder: reopenSyncReminder,
    draftRecoveryPending,
    openDraftRecovery
  } = useMobile();
  const auth = useOptionalAuth();
  const [busy, setBusy] = useState<"backup" | "holdings" | "template" | "download" | "password" | "logout" | "">("");
  const [error, setError] = useState("");
  const [conflict, setConflict] = useState<{
    message: string;
    localVersion: number;
    localSyncedAt: string | null;
  } | null>(null);
  const [conflictBusy, setConflictBusy] = useState<"force" | "cloud" | "">("");
  const [conflictError, setConflictError] = useState("");
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const observationCount = board.rows.filter((row) => row.hasObservation).length;
  const versionLabel = isNative ? `v${MOBILE_VERSION}` : `网页 ${WEB_BUILD}`;
  const needsSync = Boolean(auth && (auth.sync.dirty || auth.sync.version === 0));
  const showSyncReminder = Boolean(auth && needsSync && !draftRecoveryPending && !syncReminderDismissed);
  const syncStateLabel = draftRecoveryPending ? "待处理" : needsSync ? "未同步" : "已同步";
  const syncStateDirty = draftRecoveryPending || needsSync;
  const firstBackup = auth?.sync.version === 0;
  const syncReminderTitle = firstBackup ? "还没有云端备份" : "有修改尚未同步";
  const syncReminderBody = auth?.offline
    ? "当前离线，修改已保存在本机。联网后可以同步到云端。"
    : firstBackup
      ? "创建首个云端版本后，换设备或重新安装时可以恢复。"
      : "持仓和分组目前只保存在本机。换设备或清理浏览器前请同步；显示设置不会同步到桌面端。";
  const syncNote = draftRecoveryPending
    ? "先处理本机草稿，再决定是否同步。"
    : needsSync
      ? firstBackup
        ? "首次同步会创建云端版本，之后可随时恢复。"
        : "同步会生成新的云端版本，旧版本可在云端备份中找回。"
      : "当前工作区已与云端同步。";

  const run = async (kind: "backup" | "holdings" | "template") => {
    if (busy) return;
    setBusy(kind);
    setError("");
    try {
      if (kind === "backup") {
        if (await api.exportBoardBackup()) toast("完整备份已保存，可发送到电脑恢复。");
      } else if (kind === "holdings") {
        if (await api.exportHoldingsBackup()) toast("持仓表格已保存。");
      } else {
        if (await api.copyHoldingsImportTemplate()) toast("AI 导入模板已复制，可直接粘贴给豆包等 AI。");
      }
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy("");
    }
  };

  const syncUpload = async () => {
    if (!auth || busy || auth.syncBusy) return;
    setError("");
    setConflictError("");
    try {
      const result = await syncToCloud(auth);
      setConflict(null);
      toast(`已同步到云端，版本 ${result.sync.version}`);
    } catch (reason) {
      if (reason instanceof Error && reason.message === "正在同步，请稍后再试。") return;
      if (reason instanceof ApiError && reason.status === 409) {
        setConflict({
          message: reason.message || "云端已有更新。",
          localVersion: auth.sync.version,
          localSyncedAt: auth.sync.syncedAt
        });
      } else {
        setError(formatError(reason));
      }
    }
  };

  const syncDownload = async () => {
    if (!auth || busy || auth.syncBusy) return;
    if (!window.confirm("将用云端最新版覆盖当前工作区；当前工作区有数据时会先创建恢复前备份。继续？")) {
      return;
    }
    setBusy("download");
    setError("");
    try {
      const result = await restoreCloudLatest(auth);
      updateBoard(result.board);
      toast(`已恢复云端最新版，版本 ${result.sync.version}`);
    } catch (reason) {
      if (!(reason instanceof Error && reason.message === "正在同步，请稍后再试。")) {
        setError(formatError(reason));
      }
    } finally {
      setBusy("");
    }
  };

  const forceSync = async () => {
    if (!auth || !conflict || conflictBusy) return;
    setConflictBusy("force");
    setConflictError("");
    try {
      const result = await syncToCloud(auth, true);
      setConflict(null);
      toast(`已同步到云端，版本 ${result.sync.version}`);
    } catch (reason) {
      setConflictError(formatError(reason));
    } finally {
      setConflictBusy("");
    }
  };

  const restoreConflictCloud = async () => {
    if (!auth || !conflict || conflictBusy) return;
    setConflictBusy("cloud");
    setConflictError("");
    try {
      const result = await restoreCloudLatest(auth);
      updateBoard(result.board);
      setConflict(null);
      toast(`已恢复云端最新版，版本 ${result.sync.version}`);
    } catch (reason) {
      setConflictError(formatError(reason));
    } finally {
      setConflictBusy("");
    }
  };

  const logout = async () => {
    if (!auth || busy) return;
    const draft = readDraft(auth.user.id);
    if ((auth.sync.dirty || draft) && !window.confirm("当前有未同步修改。退出登录会清除本机看板缓存；本机草稿仍会保留，但云端已有更新工作区时会以服务端为准。确定退出？")) {
      return;
    }
    setBusy("logout");
    try {
      await auth.signOut();
    } finally {
      setBusy("");
    }
  };

  const changePassword = async () => {
    if (!auth || busy) return;
    if (newPassword.length < 6) {
      setError("新密码至少需要 6 位。");
      return;
    }
    if (newPassword !== confirmPassword) {
      setError("两次输入的新密码不一致。");
      return;
    }
    setBusy("password");
    setError("");
    try {
      await authApi.changePassword(currentPassword, newPassword);
      setPasswordOpen(false);
      setCurrentPassword("");
      setNewPassword("");
      setConfirmPassword("");
      toast("密码已更新，其他设备已退出登录");
      try {
        await auth.refresh();
      } catch {
        toast("密码已更新，但登录状态刷新失败，请刷新页面或重新登录。");
      }
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy("");
    }
  };

  return (
    <Page className="m-me-page">
      <AppBar
        title="我的"
        subtitle={isNative ? "本地数据与偏好" : "账号、同步与偏好"}
        actions={<IconButton icon="guide" label="使用向导" onClick={() => push({ kind: "guide" })} />}
      />
      <div className="m-scroll">
        <div className="m-container">
          <section className="m-brand-card">
            <div className="m-brand-mark"><Icon name="dashboard" size={28} /></div>
            <div>
              <h2>基金看板</h2>
              <p>{isNative ? "Android 版 · 数据只保存在本机" : "网页版 · 账号数据与手动同步"}</p>
            </div>
            <span className="m-version">{versionLabel}</span>
          </section>

          <div className="m-data-stats">
            <div><b>{board.counts.all}</b><span>自选</span></div>
            <div><b>{board.counts.holding}</b><span>持仓</span></div>
            <div><b>{observationCount}</b><span>观察</span></div>
            <div><b>{board.counts.snapshots}</b><span>净值记录</span></div>
          </div>

          {error && <Banner tone="error">{error}</Banner>}

          {auth && !isNative && (
            <>
              <SectionTitle title="账号与同步" hint={auth.offline ? "离线" : "默认不自动同步"} />
              <Card className="m-account-card">
                <div className="m-account-head">
                  <span className="m-account-icon"><Icon name="lock" size={18} /></span>
                  <div>
                    <strong>{auth.user.phoneMasked}</strong>
                    <small>{auth.offline ? "当前离线，无法同步" : "手机号账号"}</small>
                  </div>
                  <span className={`m-sync-state ${syncStateDirty ? "dirty" : "clean"}`}>
                    {syncStateLabel}
                  </span>
                </div>
                <div className="m-sync-meta">
                  <span>云端版本 {auth.sync.version || "—"}</span>
                  <span>最后同步 {formatCloudTime(auth.sync.syncedAt)}</span>
                </div>
                {draftRecoveryPending && (
                  <div className="m-sync-reminder" role="status">
                    <span className="m-sync-reminder-icon"><Icon name="warning" size={18} /></span>
                    <div className="m-sync-reminder-copy">
                      <strong>本机有未同步草稿</strong>
                      <p>上次关闭页面前的修改还没有恢复到工作区。处理后仍需同步到云端。</p>
                    </div>
                    <button
                      type="button"
                      className="m-sync-ignore"
                      onClick={openDraftRecovery}
                    >
                      处理
                    </button>
                  </div>
                )}
                {!draftRecoveryPending && showSyncReminder && (
                  <div className="m-sync-reminder" role="status">
                    <span className="m-sync-reminder-icon"><Icon name="cloud" size={18} /></span>
                    <div className="m-sync-reminder-copy">
                      <strong>{syncReminderTitle}</strong>
                      <p>{syncReminderBody}</p>
                    </div>
                    <button
                      type="button"
                      className="m-sync-ignore"
                      disabled={Boolean(busy) || auth.syncBusy}
                      onClick={dismissSyncReminder}
                    >
                      忽略
                    </button>
                  </div>
                )}
                {!draftRecoveryPending && needsSync && !showSyncReminder && (
                  <button type="button" className="m-sync-reopen" onClick={reopenSyncReminder}>
                    有修改尚未同步 · 查看提醒
                  </button>
                )}
                <p className="m-sync-note">{syncNote}</p>
                <div className="m-button-row">
                  <Button
                    variant="primary"
                    disabled={Boolean(busy) || auth.syncBusy || auth.offline || draftRecoveryPending}
                    onClick={() => void syncUpload()}
                  >
                    {draftRecoveryPending
                      ? "先处理草稿"
                      : auth.syncBusy
                        ? "正在同步…"
                        : firstBackup
                          ? "创建云端备份"
                          : "同步到云端"}
                  </Button>
                  <Button
                    disabled={Boolean(busy) || auth.syncBusy || auth.offline || draftRecoveryPending || auth.sync.version === 0}
                    onClick={() => void syncDownload()}
                  >
                    {busy === "download" ? "正在恢复…" : "恢复云端最新版"}
                  </Button>
                </div>
              </Card>

              <div className="m-settings-group">
                <ActionRow
                  icon="lock"
                  title="修改密码"
                  subtitle="修改后其他设备会被退出登录"
                  onClick={() => {
                    setError("");
                    setPasswordOpen(true);
                  }}
                />
                <ActionRow
                  icon="cloud"
                  title="退出登录"
                  subtitle="本机草稿仍会保留"
                  onClick={() => void logout()}
                />
              </div>
            </>
          )}

          <SectionTitle title="我的数据" hint={isNative ? "导入导出文件" : "云端备份与导出文件"} action={
            <button type="button" className="m-text-link" onClick={() => push({ kind: "data" })}>管理</button>
          } />
          <div className="m-quick-actions">
            <Button icon="download" disabled={Boolean(busy)} onClick={() => void run("backup")}>
              {busy === "backup" ? "正在导出…" : "导出完整备份"}
            </Button>
            <Button icon="upload" disabled={Boolean(busy)} onClick={() => push({ kind: "import" })}>导入持仓</Button>
            <Button icon="folder" disabled={Boolean(busy)} onClick={() => void run("template")}>AI 导入模板</Button>
          </div>
          <Card className="m-data-card" onClick={() => push({ kind: "data" })}>
            <div className="m-data-card-head">
              <span><Icon name={isNative ? "folder" : "cloud"} size={18} />{isNative ? "本机数据" : "账号数据"}</span>
              <Icon name="next" size={16} />
            </div>
            <strong>{isNative ? "自动保存在本机，可随时导出" : "浏览器草稿与账号同步分开保存"}</strong>
            <p>支持完整备份、便携备份和持仓表格；恢复前会自动创建恢复前备份。</p>
          </Card>

          <SectionTitle title="设置与帮助" />
          <div className="m-settings-group">
            <ActionRow icon="theme" title="外观" subtitle={`当前 ${board.settings.theme === "system" ? "跟随系统" : board.settings.theme === "dark" ? "黑色" : "白色"} · 每 ${MOBILE_REFRESH_SECONDS} 秒自动更新`} onClick={() => push({ kind: "appearance" })} />
            <ActionRow icon="guide" title="使用向导" subtitle="添加基金、导入持仓、了解估算" onClick={() => push({ kind: "guide" })} />
            <ActionRow
              icon="info"
              title="关于与更新"
              subtitle={nativeUpdate?.hasUpdate
                ? `发现 ${nativeUpdate.version ?? "新版本"}，点击更新`
                : `版本 ${isNative ? MOBILE_VERSION : WEB_BUILD} · ${isNative ? "Android 版" : "网页版"}`}
              badge={nativeUpdate?.hasUpdate
                ? <span className="m-update-dot" role="status" aria-label="有新版本" />
                : undefined}
              onClick={() => push({ kind: "about" })}
            />
            <ActionRow icon="shield" title="免责声明与数据来源" onClick={() => push({ kind: "disclaimer" })} />
          </div>

          <SectionTitle title="交流与支持" />
          <div className="m-settings-group">
            <ActionRow
              icon="share"
              title="分享给朋友"
              subtitle="复制文案，或发送到微信、QQ 群"
              onClick={() => push({ kind: "share" })}
            />
            <ActionRow icon="chat" title="加入社群" subtitle="QQ 群与微信群" onClick={() => push({ kind: "community" })} />
            <ActionRow icon="heart" title="支持开发" subtitle="微信或支付宝赞赏" onClick={() => push({ kind: "support" })} />
          </div>

          <div className="m-me-foot">
            <span>FundDesk · 仅供学习研究</span>
            <span>{isNative ? "不交易 · 不荐股 · 不上传持仓" : "不交易 · 不荐股 · 同步前请确认"}</span>
          </div>
        </div>
      </div>

      <BottomSheet
        open={passwordOpen}
        onClose={() => setPasswordOpen(false)}
        title="修改密码"
        subtitle="至少 6 位；修改后其他设备需要重新登录"
        footer={
          <Button variant="primary" block disabled={Boolean(busy)} onClick={() => void changePassword()}>
            {busy === "password" ? "正在保存…" : "保存新密码"}
          </Button>
        }
      >
        <label className="m-field">
          <span>当前密码</span>
          <input type="password" autoComplete="current-password" value={currentPassword} onChange={(event) => setCurrentPassword(event.target.value)} />
        </label>
        <label className="m-field">
          <span>新密码</span>
          <input type="password" autoComplete="new-password" minLength={6} value={newPassword} onChange={(event) => setNewPassword(event.target.value)} />
        </label>
        <label className="m-field">
          <span>确认新密码</span>
          <input type="password" autoComplete="new-password" minLength={6} value={confirmPassword} onChange={(event) => setConfirmPassword(event.target.value)} />
        </label>
      </BottomSheet>

      <BottomSheet
        open={Boolean(conflict)}
        onClose={() => {
          if (conflictBusy) return;
          setConflict(null);
          setConflictError("");
        }}
        title="云端已有更新"
        subtitle="请选择保留哪一份工作区"
      >
        {conflict && (
          <>
            <Banner tone="warn">
              {conflict.message}另一台设备已经生成了更新的云端版本。旧版本仍保留在云端备份中。
            </Banner>
            <div className="m-sync-meta">
              <span>本机基于版本 {conflict.localVersion || "—"}</span>
              <span>{formatCloudTime(conflict.localSyncedAt)}</span>
            </div>
            {conflictError && <Banner tone="error">{conflictError}</Banner>}
            <div className="m-button-row">
              <Button
                disabled={Boolean(conflictBusy)}
                onClick={() => void restoreConflictCloud()}
              >
                {conflictBusy === "cloud" ? "正在恢复…" : "改用云端最新版"}
              </Button>
              <Button
                variant="primary"
                disabled={Boolean(conflictBusy)}
                onClick={() => void forceSync()}
              >
                {conflictBusy === "force" ? "正在覆盖…" : "用本机覆盖云端"}
              </Button>
            </div>
            <button
              type="button"
              className="m-text-link m-conflict-cancel"
              disabled={Boolean(conflictBusy)}
              onClick={() => {
                setConflict(null);
                setConflictError("");
              }}
            >
              先不同步
            </button>
          </>
        )}
      </BottomSheet>
    </Page>
  );
}
