import { useState } from "react";
import {
  ApiError,
  api,
  authApi,
  formatError,
  isNative
} from "../../api";
import { useOptionalAuth } from "../auth";
import { cacheScope, clearDraft, clearMobileCache, readDraft } from "../cache";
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
export const WEB_BUILD = "2026.12.11";

function formatSyncTime(value: string | null | undefined): string {
  if (!value) return "尚未同步";
  return value.replace("T", " ").slice(0, 16);
}

export default function MeScreen() {
  const { board, push, toast, updateBoard } = useMobile();
  const auth = useOptionalAuth();
  const [busy, setBusy] = useState<"backup" | "holdings" | "template" | "sync" | "download" | "password" | "logout" | "delete" | "">("");
  const [error, setError] = useState("");
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [deletePassword, setDeletePassword] = useState("");
  const [deleteConfirm, setDeleteConfirm] = useState("");
  const observationCount = board.rows.filter((row) => row.hasObservation).length;
  const versionLabel = isNative ? `v${MOBILE_VERSION}` : `网页 ${WEB_BUILD}`;

  const run = async (kind: "backup" | "holdings" | "template") => {
    if (busy) return;
    setBusy(kind);
    setError("");
    try {
      if (kind === "backup") {
        if (await api.exportBoardBackup()) toast("完整备份已保存，可发送到电脑恢复。");
      } else if (kind === "holdings") {
        if (await api.exportHoldingsBackup()) toast("持仓 TSV 已保存。");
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
    if (!auth || busy) return;
    setBusy("sync");
    setError("");
    const upload = async (force: boolean) => {
      const draft = readDraft(auth.user.id);
      return authApi.syncUpload(
        draft?.version ?? auth.sync.version,
        draft?.text ?? "",
        force
      );
    };
    try {
      const draft = readDraft(auth.user.id);
      const result = await upload(false);
      auth.setSync(result.sync);
      if (draft) clearDraft(auth.user.id);
      toast("已同步到服务端");
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 409) {
        const detail = reason.message || "服务端已有更新。";
        const local = `本机版本 ${auth.sync.version || "—"} · ${formatSyncTime(auth.sync.syncedAt)}`;
        if (window.confirm(
          `${detail}\n\n本机：${local}\n覆盖后服务端会生成新版本，并保留最近 5 个同步快照。\n\n确定用当前工作区覆盖服务端吗？`
        )) {
          try {
            const draft = readDraft(auth.user.id);
            const result = await upload(true);
            auth.setSync(result.sync);
            if (draft) clearDraft(auth.user.id);
            toast("已同步到服务端");
          } catch (forceError) {
            setError(formatError(forceError));
          }
          return;
        }
      } else {
        setError(formatError(reason));
      }
    } finally {
      setBusy("");
    }
  };

  const syncDownload = async () => {
    if (!auth || busy) return;
    if (!window.confirm("将用服务端最近一次同步的版本覆盖当前工作区；当前工作区有数据时会先创建恢复点。继续？")) {
      return;
    }
    setBusy("download");
    setError("");
    try {
      const result = await authApi.syncDownload();
      updateBoard(result.board);
      auth.setSync(result.sync);
      if (auth.user.id) clearDraft(auth.user.id);
      toast("已从服务端恢复");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy("");
    }
  };

  const logout = async () => {
    if (!auth || busy) return;
    const draft = readDraft(auth.user.id);
    if ((auth.sync.dirty || draft) && !window.confirm("当前有未同步修改。退出登录不会删除本机草稿，下次登录仍可恢复。确定退出？")) {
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

  const deleteAccount = async () => {
    if (!auth || busy) return;
    if (deleteConfirm.trim() !== "注销") {
      setError("请输入“注销”完成二次确认。");
      return;
    }
    setBusy("delete");
    setError("");
    try {
      await authApi.deleteAccount(deletePassword, deleteConfirm);
      clearDraft(auth.user.id);
      clearMobileCache(cacheScope(auth.user.id));
      setDeleteOpen(false);
      await auth.signOut();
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
            <div><b>{board.counts.snapshots}</b><span>快照</span></div>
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
                  <span className={`m-sync-state ${auth.sync.dirty || auth.sync.version === 0 ? "dirty" : "clean"}`}>
                    {auth.sync.dirty || auth.sync.version === 0 ? "未同步" : "已同步"}
                  </span>
                </div>
                <div className="m-sync-meta">
                  <span>服务端版本 {auth.sync.version || "—"}</span>
                  <span>最后同步 {formatSyncTime(auth.sync.syncedAt)}</span>
                </div>
                <p className="m-sync-note">
                  只有点「同步到服务端」才写入账号；编辑后的本机草稿会保留在当前浏览器。
                </p>
                <div className="m-button-row">
                  <Button
                    variant="primary"
                    disabled={Boolean(busy) || auth.offline}
                    onClick={() => void syncUpload()}
                  >
                    {busy === "sync" ? "正在同步…" : "同步到服务端"}
                  </Button>
                  <Button
                    disabled={Boolean(busy) || auth.offline || auth.sync.version === 0}
                    onClick={() => void syncDownload()}
                  >
                    {busy === "download" ? "正在恢复…" : "从服务端恢复"}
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
                <ActionRow
                  icon="trash"
                  title="注销账号"
                  subtitle="删除账号、看板、快照与登录会话"
                  danger
                  onClick={() => {
                    setError("");
                    setDeleteOpen(true);
                  }}
                />
              </div>
            </>
          )}

          <SectionTitle title="我的数据" hint={auth ? "与电脑手动互通" : "与电脑手动互通"} action={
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
              <span><Icon name="cloud" size={18} />{isNative ? "本机数据" : "账号数据"}</span>
              <Icon name="next" size={16} />
            </div>
            <strong>{board.dataDir}</strong>
            <p>完整备份 v4 · 便携备份 v3 · 持仓 TSV。当前看板有数据时，恢复前会自动建立恢复点。</p>
          </Card>

          <SectionTitle title="设置与帮助" />
          <div className="m-settings-group">
            <ActionRow icon="theme" title="外观" subtitle={`当前 ${board.settings.theme === "system" ? "跟随系统" : board.settings.theme === "dark" ? "深色" : "浅色"} · 行情 ${MOBILE_REFRESH_SECONDS} 秒刷新`} onClick={() => push({ kind: "appearance" })} />
            <ActionRow icon="guide" title="使用向导" subtitle="添加基金、导入持仓、了解估算" onClick={() => push({ kind: "guide" })} />
            <ActionRow icon="info" title="关于与更新" subtitle={`版本 ${isNative ? MOBILE_VERSION : WEB_BUILD} · ${isNative ? "Android 版" : "网页版"}`} onClick={() => push({ kind: "about" })} />
            <ActionRow icon="shield" title="免责声明与数据来源" onClick={() => push({ kind: "disclaimer" })} />
          </div>

          <SectionTitle title="交流与支持" />
          <div className="m-settings-group">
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
        open={deleteOpen}
        onClose={() => setDeleteOpen(false)}
        title="注销账号"
        subtitle="此操作不可恢复，建议先导出完整备份"
        footer={
          <Button variant="danger" block disabled={Boolean(busy)} onClick={() => void deleteAccount()}>
            {busy === "delete" ? "正在注销…" : "确认注销"}
          </Button>
        }
      >
        <Banner tone="warn">
          注销会立即删除账号、服务端看板、同步快照、设备记录、登录日志和全部登录会话，并清除本机缓存和草稿。
        </Banner>
        <label className="m-field">
          <span>登录密码</span>
          <input type="password" autoComplete="current-password" value={deletePassword} onChange={(event) => setDeletePassword(event.target.value)} />
        </label>
        <label className="m-field">
          <span>输入“注销”确认</span>
          <input type="text" value={deleteConfirm} onChange={(event) => setDeleteConfirm(event.target.value)} placeholder="注销" />
        </label>
      </BottomSheet>
    </Page>
  );
}
