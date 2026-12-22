import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import mobileWebQr from "./assets/mobile-web-qr.svg";
import MobileHomeScreenDemo from "./MobileHomeScreenDemo";
import CloudAutoSyncPanel from "./CloudAutoSyncPanel";
import {
  cloudApi,
  type BoardView,
  type CloudAccountView,
  type CloudCommandError,
  type CloudSyncView
} from "./api";

export const MOBILE_PAGE = "https://fund.52310.cn";
export const MOBILE_ADDRESS = "fund.52310.cn";

export async function openMobilePage() {
  const url = new URL(MOBILE_PAGE);
  url.searchParams.set("desktop", "1");
  await openUrl(url.toString());
}

export async function copyMobileAddress() {
  await navigator.clipboard.writeText(MOBILE_PAGE);
}

function parseCloudError(reason: unknown): CloudCommandError {
  if (reason && typeof reason === "object") return reason as CloudCommandError;
  if (typeof reason === "string") {
    try {
      const parsed = JSON.parse(reason) as CloudCommandError;
      if (parsed && typeof parsed === "object") return parsed;
    } catch {
      // Plain command errors are still shown as-is.
    }
    return { message: reason };
  }
  return {};
}

function cloudErrorText(reason: unknown): string {
  const error = parseCloudError(reason);
  return error.message?.trim() || "云端操作失败，请稍后重试。";
}

function cloudTime(value: string | null) {
  return value ? value.replace("T", " ").slice(0, 16) : "尚未同步";
}

export function MobileWebCard({ icon }: { icon: ReactNode }) {
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [demoOpen, setDemoOpen] = useState(false);

  const open = async () => {
    setNotice("");
    setError("");
    try {
      await openMobilePage();
    } catch {
      setError(`无法打开浏览器，请手动访问 ${MOBILE_PAGE}`);
    }
  };

  const copy = async () => {
    setNotice("");
    setError("");
    try {
      await copyMobileAddress();
      setNotice("手机端地址已复制。");
    } catch {
      setError(`无法复制，请手动访问 ${MOBILE_PAGE}`);
    }
  };

  return (
    <>
    <section className="settings-card mobile-web-card">
      <h3>
        <span className="settings-icon">{icon}</span>手机网页版
        <span className="settings-badge">可选</span>
      </h3>
      <div className="mobile-web-layout">
        <div className="mobile-web-copy">
          <p>
            在手机浏览器打开 <strong>{MOBILE_ADDRESS}</strong>，无需安装包；
            也可以「添加到主屏幕」，之后像 App 一样全屏使用。
          </p>
          <p className="mobile-web-account-note">
            手机网页版需要手机号注册并登录，注册方式以手机端页面提示为准。桌面端不需要账号。
          </p>
          <p className="mobile-web-browser-warning">
            <span aria-hidden="true">!</span>
            <span><strong>必须用手机浏览器打开。</strong>微信、QQ 等 App 内置浏览器无法正常添加到桌面。</span>
          </p>
          <div className="mobile-web-address">
            <code>{MOBILE_PAGE}</code>
            <span>手机号账号</span>
          </div>
          <div className="section-actions">
            <button type="button" className="primary" onClick={() => void open()}>
              打开手机网页版
            </button>
            <button type="button" className="ghost" onClick={() => void copy()}>
              复制地址
            </button>
            <button type="button" className="ghost mobile-web-demo-button" onClick={() => setDemoOpen(true)}>
              <span className="mobile-web-demo-icon" aria-hidden="true" />
              添加到桌面演示
            </button>
          </div>
          {notice && <p className="hint" role="status">{notice}</p>}
          {error && <p className="error" role="alert">{error}</p>}
        </div>
        <figure className="mobile-web-qr">
          <img src={mobileWebQr} width={132} height={132} alt="手机网页版二维码" />
          <figcaption>手机扫码打开</figcaption>
        </figure>
      </div>
      <div className="settings-free-note">
        <strong>PC 端不需要账号</strong>
        <span>
          不使用手机端、不注册、不开启云同步，桌面端全部功能仍可免费使用，不会降级或锁定。
        </span>
      </div>
    </section>
    {demoOpen && (
      <MobileHomeScreenDemo
        onClose={() => setDemoOpen(false)}
        onOpenSite={() => void open()}
      />
    )}
    </>
  );
}

export function CloudSyncCard({
  icon,
  onBoardChange,
  onOpenCommunity,
  disabled = false
}: {
  icon: ReactNode;
  onBoardChange: (board: BoardView) => void;
  onOpenCommunity: () => void;
  disabled?: boolean;
}) {
  const [account, setAccount] = useState<CloudAccountView | null>(null);
  const [checking, setChecking] = useState(true);
  const [loginOpen, setLoginOpen] = useState(false);
  const [phone, setPhone] = useState("");
  const [password, setPassword] = useState("");
  const [captcha, setCaptcha] = useState("");
  const [captchaTicket, setCaptchaTicket] = useState("");
  const [captchaImage, setCaptchaImage] = useState("");
  const [captchaBusy, setCaptchaBusy] = useState(false);
  const [authBusy, setAuthBusy] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [conflict, setConflict] = useState("");
  const [overwriteConfirm, setOverwriteConfirm] = useState(false);
  const [restoreConfirm, setRestoreConfirm] = useState(false);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");

  const applySync = (sync: CloudSyncView) => {
    setAccount((current) => current ? { ...current, sync } : current);
  };

  const refreshCaptcha = async () => {
    setCaptchaBusy(true);
    try {
      const next = await cloudApi.captcha();
      setCaptchaTicket(next.ticket);
      setCaptchaImage(next.image);
      setCaptcha("");
    } catch (reason) {
      setError(cloudErrorText(reason));
    } finally {
      setCaptchaBusy(false);
    }
  };

  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const current = await cloudApi.session();
        if (active) setAccount(current);
      } catch (reason) {
        if (active) setError(cloudErrorText(reason));
      } finally {
        if (active) setChecking(false);
      }
    })();
    return () => {
      active = false;
    };
  }, []);

  const openLogin = () => {
    setLoginOpen(true);
    setNotice("");
    setError("");
    setConflict("");
    setRestoreConfirm(false);
    if (!captchaTicket) void refreshCaptcha();
  };

  const handleUnauthorized = (reason: unknown) => {
    const parsed = parseCloudError(reason);
    if (parsed.status === 401 || parsed.code === "unauthorized") {
      setAccount(null);
      setLoginOpen(true);
      void refreshCaptcha();
      setError("登录已过期，请重新登录。");
      return true;
    }
    return false;
  };

  const upload = async (baseVersion: number, force = false) => {
    if (syncing || disabled) return;
    setSyncing(true);
    setNotice("");
    setError("");
    try {
      const sync = await cloudApi.upload(baseVersion, force);
      applySync(sync);
      setConflict("");
      setOverwriteConfirm(false);
      setRestoreConfirm(false);
      setNotice(
        `已同步到云端，版本 ${sync.version}。手机端重新打开，或在` +
        "「我的 → 数据与备份 → 恢复云端最新版」即可获取本机持仓和期货自选。"
      );
    } catch (reason) {
      if (handleUnauthorized(reason)) return;
      const parsed = parseCloudError(reason);
      if (parsed.code === "version_conflict" || parsed.status === 409) {
        setConflict(parsed.message || "云端已有更新，请先确认保留哪一份。");
      } else {
        setError(cloudErrorText(reason));
      }
    } finally {
      setSyncing(false);
    }
  };

  const signIn = async (event: FormEvent) => {
    event.preventDefault();
    if (authBusy || disabled) return;
    if (!phone.trim() || !password || !captcha.trim() || !captchaTicket) {
      setError("请填写手机号、密码和验证码。");
      return;
    }
    setAuthBusy(true);
    setNotice("");
    setError("");
    setConflict("");
    try {
      const next = await cloudApi.login(phone.trim(), password, captchaTicket, captcha.trim());
      setAccount(next);
      window.dispatchEvent(new Event("funddesk:cloud-account-changed"));
      setPassword("");
      setCaptcha("");
      setCaptchaTicket("");
      setLoginOpen(false);
      setConflict("");
      setOverwriteConfirm(false);
      setRestoreConfirm(false);
      if (next.mustChangePassword) {
        setError("该账号需要先修改临时密码。请到手机网页版修改后再同步。");
        return;
      }
      if (next.sync.version > 0) {
        setOverwriteConfirm(true);
        setNotice(
          `已登录。云端已有版本 ${next.sync.version}，请确认是否用本机看板覆盖；` +
          "手机端仍可在「数据与备份」找回旧版本。"
        );
        return;
      }
      await upload(next.sync.version, false);
    } catch (reason) {
      setError(cloudErrorText(reason));
      void refreshCaptcha();
    } finally {
      setAuthBusy(false);
    }
  };

  const restore = async () => {
    if (syncing || disabled) return;
    setSyncing(true);
    setNotice("");
    setError("");
    setConflict("");
    try {
      const result = await cloudApi.restore();
      onBoardChange(result.board);
      applySync(result.sync);
      setRestoreConfirm(false);
      setNotice(`已从云端恢复版本 ${result.sync.version}。`);
    } catch (reason) {
      if (handleUnauthorized(reason)) return;
      setError(cloudErrorText(reason));
    } finally {
      setSyncing(false);
    }
  };

  const logout = async () => {
    if (syncing || authBusy) return;
    setNotice("");
    setError("");
    try {
      await cloudApi.logout();
    } catch {
      // Local session is still cleared by the command; network failure should not block logout.
    }
    setAccount(null);
    window.dispatchEvent(new Event("funddesk:cloud-account-changed"));
    window.dispatchEvent(new Event("funddesk:cloud-auto-sync-now"));
    setLoginOpen(false);
    setConflict("");
    setOverwriteConfirm(false);
    setRestoreConfirm(false);
    setPassword("");
    setCaptcha("");
    setCaptchaTicket("");
    setCaptchaImage("");
    setNotice("已退出云端账号。");
  };

  const copy = async () => {
    setNotice("");
    setError("");
    try {
      await copyMobileAddress();
      setNotice("手机端地址已复制。");
    } catch {
      setError(`无法复制，请手动访问 ${MOBILE_PAGE}`);
    }
  };

  const openSite = async () => {
    setNotice("");
    setError("");
    try {
      await openMobilePage();
    } catch {
      setError(`无法打开浏览器，请手动访问 ${MOBILE_PAGE}`);
    }
  };

  const busy = syncing || authBusy;
  const cloudEmpty = !account || account.sync.version === 0;
  const canSync = Boolean(account && !account.mustChangePassword);

  return (
    <section className="settings-card holdings-transfer cloud-sync-card" aria-labelledby="cloud-sync-title">
      <h3 id="cloud-sync-title">
        <span className="settings-icon">{icon}</span>同步到云端
        <span className="settings-badge">可选 · 手机号账号</span>
      </h3>
      <p>
        登录手机号账号后，可把本机的基金持仓（含分组）和期货自选与云端保持一致。
        每天会在 22:00 后错峰自动同步，白天已同步过时晚间再轻量校验一次，让当天入账的定投及时反映到本机：云端有更新就拉取，本机有修改就上传；主题、列顺序、隐藏列等个性设置只保留在当前设备，不会互相覆盖。
      </p>
      <div className="cloud-sync-prereq" role="note">
        <strong>使用前必须先注册手机号账号</strong>
        <span>
          请先在手机浏览器打开 <code>{MOBILE_ADDRESS}</code> 注册移动端账号并设置定投；
          注册后可在左侧「定投计划」入口登录查看云端计划，再回到这里登录同步。如果注册页提示需要邀请码，请
          <button type="button" className="cloud-inline-link" onClick={onOpenCommunity}>
            加管理员微信反馈
          </button>
          。
        </span>
      </div>

      {checking ? (
        <p className="hint" role="status">正在检查云端登录状态…</p>
      ) : account ? (
        <>
          <div className="cloud-account-bar">
            <span className="cloud-account-dot" aria-hidden="true" />
            <div>
              <strong>{account.phoneMasked}</strong>
              <small>
                云端版本 {account.sync.version || "—"} · 最后同步 {cloudTime(account.sync.syncedAt)}
              </small>
            </div>
            <button type="button" className="ghost small" disabled={busy} onClick={() => void logout()}>
              退出登录
            </button>
          </div>
          {account.mustChangePassword && (
            <p className="cloud-sync-caution">
              该账号需要先修改临时密码。请到手机网页版「我的 → 修改密码」完成后再同步。
            </p>
          )}
          {overwriteConfirm && (
            <div className="cloud-conflict" role="alert">
              <strong>云端已有版本 {account.sync.version}</strong>
              <span>
                同步会用这台电脑的基金持仓和期货自选覆盖云端，本机的显示设置不会上传。
                手机端仍可在「数据与备份」找回旧版本；如果手机端的持仓或期货更新，请先恢复云端。
              </span>
              <div className="section-actions">
                <button
                  type="button"
                  className="primary"
                  disabled={busy}
                  onClick={() => void upload(account.sync.version, false)}
                >
                  确认用本机覆盖
                </button>
                <button
                  type="button"
                  className="ghost"
                  disabled={busy}
                  onClick={() => {
                    setOverwriteConfirm(false);
                    setRestoreConfirm(true);
                  }}
                >
                  先从云端恢复
                </button>
                <button
                  type="button"
                  className="ghost"
                  disabled={busy}
                  onClick={() => setOverwriteConfirm(false)}
                >
                  取消
                </button>
              </div>
            </div>
          )}
          {conflict && (
            <div className="cloud-conflict" role="alert">
              <strong>云端已有更新</strong>
              <span>{conflict}</span>
              <div className="section-actions">
                <button
                  type="button"
                  className="primary"
                  disabled={busy}
                  onClick={() => void upload(account.sync.version, true)}
                >
                  用本机覆盖云端
                </button>
                <button
                  type="button"
                  className="ghost"
                  disabled={busy || cloudEmpty}
                  onClick={() => {
                    setConflict("");
                    setRestoreConfirm(true);
                  }}
                >
                  先从云端恢复
                </button>
                <button type="button" className="ghost" disabled={busy} onClick={() => setConflict("")}>
                  取消
                </button>
              </div>
            </div>
          )}
          {restoreConfirm ? (
            <div className="cloud-conflict" role="alert">
              <strong>从云端恢复会覆盖本机看板</strong>
              <span>恢复会覆盖本机当前看板，未同步的修改将无法找回；完成后可继续查看或编辑。</span>
              <div className="section-actions">
                <button type="button" className="primary" disabled={busy} onClick={() => void restore()}>
                  确认从云端恢复
                </button>
                <button type="button" className="ghost" disabled={busy} onClick={() => setRestoreConfirm(false)}>
                  取消
                </button>
              </div>
            </div>
          ) : (
            <div className="section-actions">
              <button
                type="button"
                className="primary"
                disabled={busy || disabled || !canSync}
                onClick={() => void upload(account.sync.version, false)}
              >
                {syncing ? "正在同步…" : "同步到云端"}
              </button>
              <button
                type="button"
                className="ghost"
                disabled={busy || disabled || cloudEmpty}
                onClick={() => {
                  setNotice("");
                  setError("");
                  setConflict("");
                  setRestoreConfirm(true);
                }}
              >
                从云端恢复
              </button>
            </div>
          )}
        </>
      ) : (
        <>
          <div className="section-actions">
            <button type="button" className="primary" disabled={disabled} onClick={openLogin}>
              同步到云端
            </button>
            <button type="button" className="ghost" disabled={disabled} onClick={() => void openSite()}>
              打开系统浏览器注册
            </button>
            <button type="button" className="ghost" disabled={disabled} onClick={() => void copy()}>
              复制地址
            </button>
          </div>
          {loginOpen && (
            <form className="cloud-login-form" onSubmit={(event) => void signIn(event)}>
              <div className="cloud-login-head">
                <strong>登录云端账号</strong>
                <button type="button" className="ghost small" disabled={busy} onClick={() => setLoginOpen(false)}>
                  取消
                </button>
              </div>
              <div className="cloud-login-grid">
                <label>
                  <span>手机号</span>
                  <input
                    value={phone}
                    inputMode="numeric"
                    autoComplete="username"
                    maxLength={11}
                    disabled={busy}
                    placeholder="11 位手机号"
                    onChange={(event) => setPhone(event.target.value)}
                  />
                </label>
                <label>
                  <span>密码</span>
                  <input
                    type="password"
                    value={password}
                    autoComplete="current-password"
                    disabled={busy}
                    onChange={(event) => setPassword(event.target.value)}
                  />
                </label>
              </div>
              <label className="cloud-captcha-field">
                <span>验证码</span>
                <div className="cloud-captcha-row">
                  <input
                    value={captcha}
                    inputMode="numeric"
                    autoComplete="one-time-code"
                    maxLength={5}
                    disabled={busy}
                    placeholder="5 位数字"
                    onChange={(event) => setCaptcha(event.target.value)}
                  />
                  <button
                    type="button"
                    className="cloud-captcha-image"
                    disabled={busy || captchaBusy}
                    onClick={() => void refreshCaptcha()}
                    title="点击换一张"
                  >
                    {captchaImage
                      ? <img src={captchaImage} alt="登录验证码，点击刷新" />
                      : <span>{captchaBusy ? "加载中…" : "点击加载验证码"}</span>}
                  </button>
                </div>
              </label>
              <div className="section-actions">
                <button type="submit" className="primary" disabled={busy}>
                  {authBusy ? "正在登录…" : "登录并同步"}
                </button>
                <button
                  type="button"
                  className="ghost"
                  disabled={busy || captchaBusy}
                  onClick={() => void refreshCaptcha()}
                >
                  换一张验证码
                </button>
              </div>
            </form>
          )}
        </>
      )}
      <CloudAutoSyncPanel />
      {notice && <p className="hint" role="status">{notice}</p>}
      {error && <p className="error" role="alert">{error}</p>}
      <p className="cloud-sync-reverse">
        手机端获取：重新打开手机端，或在「我的 → 数据与备份 → 恢复云端最新版」拉取本机刚上传的持仓和期货自选。
      </p>
      <div className="settings-free-note">
        <strong>云同步完全可选</strong>
        <span>
          不使用移动端和云同步，PC 端照常免费使用；本地导入、导出、备份和恢复都不受影响。
        </span>
      </div>
    </section>
  );
}
