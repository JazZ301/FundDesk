import { useEffect, useRef, useState, type FormEvent } from "react";
import { formatChinaDateTime, formatMoney, SWIFT_EPOCH } from "../api";
import { parsePcError, pcAccountApi } from "./account";
import { usePcAccount, type PcAccountPhase } from "./usePcAccount";
import { copyMobileAddress, MOBILE_ADDRESS, openMobilePage } from "../mobileWeb";
import PcSipPlans from "./PcSipPlans";
import { PcHiddenMoney } from "./PcHiddenMoney";
import { useMobileHideMoney } from "../shared/hideMoney";
import "./pc-sip.css";

type AuthPanel = "none" | "login";

export type PcSipAccountIndicator = {
  phase: PcAccountPhase;
  phoneMasked: string | null;
};

function cacheTime(value: number | null): string {
  if (!value) return "尚未取得";
  return formatChinaDateTime(Math.floor(value / 1000) - SWIFT_EPOCH);
}

function syncTime(value: string | null): string {
  if (!value) return "尚未同步";
  return value.replace("T", " ").slice(0, 16);
}

function sourceBadge(account: ReturnType<typeof usePcAccount>): string {
  if (account.phase === "reauth") return "登录已失效 · 只读";
  if (account.offline || account.phase === "offline") return "离线只读";
  if (account.syncing) return "正在重新连接云端…";
  return "云端账号工作区";
}

export default function PcSipWorkspace({
  onGoLocal,
  onAccountStateChange
}: {
  onGoLocal: () => void;
  onAccountStateChange?: (state: PcSipAccountIndicator | null) => void;
}) {
  const account = usePcAccount();
  const [hidden, setHidden] = useMobileHideMoney();
  const [authPanel, setAuthPanel] = useState<AuthPanel>("none");
  const [phone, setPhone] = useState("");
  const [credential, setCredential] = useState("");
  const [captcha, setCaptcha] = useState("");
  const [captchaTicket, setCaptchaTicket] = useState("");
  const [captchaImage, setCaptchaImage] = useState("");
  const [captchaRequired, setCaptchaRequired] = useState(false);
  const [captchaBusy, setCaptchaBusy] = useState(false);
  const [authBusy, setAuthBusy] = useState(false);
  const [formError, setFormError] = useState("");
  const [siteNotice, setSiteNotice] = useState("");
  const [siteError, setSiteError] = useState("");
  const [holdingsOpen, setHoldingsOpen] = useState(false);
  const captchaAttempt = useRef(0);

  const openMobileSite = async () => {
    setSiteNotice("");
    setSiteError("");
    try {
      await openMobilePage();
    } catch {
      setSiteError(`无法打开浏览器，请手动访问 ${MOBILE_ADDRESS}`);
    }
  };

  const copyMobileSite = async () => {
    setSiteNotice("");
    setSiteError("");
    try {
      await copyMobileAddress();
      setSiteNotice("手机网页版地址已复制。");
    } catch {
      setSiteError(`无法复制，请手动访问 ${MOBILE_ADDRESS}`);
    }
  };

  const refreshCaptcha = async () => {
    const attempt = ++captchaAttempt.current;
    setCaptchaBusy(true);
    setCaptcha("");
    try {
      const next = await pcAccountApi.captcha("login");
      if (attempt !== captchaAttempt.current) return;
      setCaptchaTicket(next.ticket);
      setCaptchaImage(next.image);
    } catch (reason) {
      if (attempt !== captchaAttempt.current) return;
      setFormError(parsePcError(reason).message);
    } finally {
      if (attempt === captchaAttempt.current) setCaptchaBusy(false);
    }
  };

  const resetAuthForm = () => {
    setPhone("");
    setCredential("");
    setCaptcha("");
    setCaptchaRequired(false);
    setCaptchaTicket("");
    setCaptchaImage("");
    setFormError("");
    setAuthBusy(false);
    captchaAttempt.current += 1;
  };

  const openLogin = () => {
    resetAuthForm();
    setAuthPanel("login");
  };

  const closeAuth = () => {
    if (authBusy) return;
    resetAuthForm();
    setAuthPanel("none");
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (authBusy) return;
    if (!phone.trim()) {
      setFormError("请输入手机号。");
      return;
    }
    if (credential.length < 6) {
      setFormError("密码至少需要 6 位。");
      return;
    }
    if (captchaRequired && (!captchaTicket || !captcha.trim())) {
      setFormError("请输入图形验证码。");
      return;
    }
    setAuthBusy(true);
    setFormError("");
    try {
      await account.signIn({
        phone: phone.trim(),
        password: credential,
        captchaTicket: captchaRequired ? captchaTicket : undefined,
        captcha: captchaRequired ? captcha.trim() : undefined
      });
      setAuthPanel("none");
      resetAuthForm();
      window.dispatchEvent(new Event("funddesk:cloud-auto-sync-now"));
    } catch (reason) {
      const error = parsePcError(reason);
      setFormError(error.message);
      if (error.captchaRequired) {
        setCaptchaRequired(true);
        await refreshCaptcha();
      }
    } finally {
      setAuthBusy(false);
    }
  };

  useEffect(() => {
    if (account.phase === "authenticated") {
      setAuthPanel("none");
      setFormError("");
    }
  }, [account.phase]);

  useEffect(() => {
    onAccountStateChange?.({
      phase: account.phase,
      phoneMasked: account.account?.phoneMasked ?? null
    });
  }, [account.account?.phoneMasked, account.phase, onAccountStateChange]);

  const accountUserId = account.account?.userId ?? null;
  useEffect(() => {
    setHoldingsOpen(false);
  }, [accountUserId]);

  const logout = async () => {
    await account.signOut(false);
    window.dispatchEvent(new Event("funddesk:cloud-auto-sync-now"));
    setAuthPanel("none");
  };

  const switchAccount = async () => {
    await account.signOut(true);
    window.dispatchEvent(new Event("funddesk:cloud-auto-sync-now"));
    resetAuthForm();
    setAuthPanel("login");
  };

  const relogin = async () => {
    await account.signOut(false);
    window.dispatchEvent(new Event("funddesk:cloud-auto-sync-now"));
    resetAuthForm();
    setAuthPanel("login");
  };

  const gate = account.phase === "idle" || account.phase === "checking";
  const authVisible = authPanel !== "none" && (account.phase === "anonymous" || account.phase === "authenticating");
  const mustChangePassword = Boolean(account.account?.mustChangePassword);

  if (gate && !account.account) {
    return (
      <div className="pc-sip-page">
        <header className="topbar pc-sip-topbar">
          <div className="page-heading">
            <h1>定投计划</h1>
            <p className="subtitle">云端运行 · 账号门禁</p>
          </div>
        </header>
        <section className="settings-card pc-sip-card pc-sip-loading" aria-live="polite">
          <p>正在检查云端账号登录状态…</p>
        </section>
      </div>
    );
  }

  const authFeedback = (
    <>
      {siteNotice && <div className="banner notice" role="status">{siteNotice}</div>}
      {siteError && <div className="banner error" role="alert">{siteError}</div>}
    </>
  );

  if (authVisible) {
    return (
      <div className="pc-sip-page">
        <header className="topbar pc-sip-topbar">
          <div className="page-heading">
            <h1>定投计划</h1>
            <p className="subtitle">移动端 FundDesk 账号 · 仅查看云端定投</p>
          </div>
        </header>
        <section className="settings-card pc-sip-card pc-auth-card" aria-labelledby="pc-sip-auth-title">
          <div className="pc-auth-head">
            <div>
              <span className="pc-sip-source-badge local">账号门禁</span>
              <h2 id="pc-sip-auth-title">登录移动端账号</h2>
              <p>登录后切换到云端账号工作区（只读）；新建或管理定投计划请使用手机网页版。</p>
            </div>
            <button type="button" className="ghost small" onClick={closeAuth} disabled={authBusy}>
              返回说明
            </button>
          </div>
          {formError && <div className="banner error" role="alert">{formError}</div>}
          <form className="pc-auth-form" onSubmit={(event) => void submit(event)} noValidate>
            <label htmlFor="pc-sip-phone">手机号</label>
            <input
              id="pc-sip-phone"
              type="tel"
              inputMode="numeric"
              autoComplete="tel-national"
              maxLength={11}
              value={phone}
              placeholder="请输入 11 位手机号"
              disabled={authBusy}
              onChange={(event) => setPhone(event.target.value.replace(/\D/g, "").slice(0, 11))}
            />
            <label htmlFor="pc-sip-credential">密码</label>
            <input
              id="pc-sip-credential"
              type="password"
              autoComplete="current-password"
              minLength={6}
              maxLength={64}
              value={credential}
              placeholder="至少 6 位，由你自己设置"
              disabled={authBusy}
              onChange={(event) => setCredential(event.target.value)}
            />
            {captchaRequired && (
              <div className="pc-auth-captcha">
                <label htmlFor="pc-sip-captcha">图形验证码</label>
                <div>
                  <input
                    id="pc-sip-captcha"
                    type="text"
                    inputMode="numeric"
                    autoComplete="off"
                    maxLength={5}
                    value={captcha}
                    placeholder="5 位数字"
                    disabled={authBusy}
                    onChange={(event) => setCaptcha(event.target.value.replace(/\D/g, "").slice(0, 5))}
                  />
                  <button
                    type="button"
                    className="ghost small"
                    aria-label="刷新图形验证码"
                    disabled={captchaBusy || authBusy}
                    onClick={() => void refreshCaptcha()}
                  >
                    {captchaBusy ? "加载中…" : captchaImage
                      ? <img src={captchaImage} alt="图形验证码" />
                      : "刷新验证码"}
                  </button>
                </div>
              </div>
            )}
            <div className="pc-auth-actions">
              <button type="submit" className="primary" disabled={authBusy}>
                {authBusy ? "正在登录…" : "登录"}
              </button>
              <span className="hint">当前未接入短信；忘记密码请联系管理员重置。</span>
            </div>
          </form>
          <div className="pc-sip-actions">
            <button type="button" className="ghost" onClick={() => void openMobileSite()}>
              打开手机网页版
            </button>
            <button type="button" className="ghost" onClick={() => void copyMobileSite()}>
              复制手机网页版地址
            </button>
          </div>
          {authFeedback}
          <p className="hint">
            还没有移动端账号？定投必须先在手机网页版 {MOBILE_ADDRESS} 注册并设置，PC 端不提供注册入口。
          </p>
        </section>
      </div>
    );
  }

  if (account.phase === "anonymous") {
    return (
      <div className="pc-sip-page">
        <header className="topbar pc-sip-topbar">
          <div className="page-heading">
            <h1>定投计划</h1>
            <p className="subtitle">移动端 FundDesk 账号功能</p>
          </div>
        </header>
        {account.notice && <div className="banner notice" role="status">{account.notice}</div>}
        <section className="settings-card pc-sip-card pc-sip-hero" aria-labelledby="pc-sip-gate-title">
          <span className="pc-sip-source-badge local">账号门禁</span>
          <h2 id="pc-sip-gate-title">定投只在手机网页版设置，PC 端仅查看</h2>
          <p className="pc-sip-lead">
            全自动定投的注册、新建与管理只在手机网页版 FundDesk（{MOBILE_ADDRESS}）提供。
            PC 端不提供注册与设置入口；已有移动端账号可在这里登录，只读查看云端计划、批次与持仓。
          </p>
          <ul className="pc-sip-points">
            <li>想设置定投：请在手机浏览器打开 {MOBILE_ADDRESS}，注册移动端账号后进入「我的 → 定投计划」新建或管理。</li>
            <li>已有移动端账号：点击「登录移动端账号」只读查看云端账号看板、计划总览、计划详情与最近一期处理过程。</li>
            <li>关闭 PC、电脑休眠或退出客户端不会停止或暂停云端计划；本地账套与云端账号工作区隔离，不混算、不互相回写。</li>
          </ul>
          <div className="pc-sip-actions">
            <button type="button" className="primary" onClick={() => void openMobileSite()}>
              打开手机网页版
            </button>
            <button type="button" className="ghost" onClick={() => void copyMobileSite()}>
              复制手机网页版地址
            </button>
            <button type="button" className="ghost" onClick={openLogin}>登录移动端账号</button>
            <button type="button" className="link" onClick={onGoLocal}>暂不登录，继续使用本地功能</button>
          </div>
          {formError && <div className="banner error" role="alert">{formError}</div>}
          {authFeedback}
          <p className="hint">
            PC 端不提供注册、新建定投计划或计划管理入口；如需设置定投，请使用手机网页版。本地持仓、行情、期货与设置仍免账号使用。
          </p>
        </section>
      </div>
    );
  }

  if (account.phase === "offline" && !account.account) {
    return (
      <div className="pc-sip-page">
        <header className="topbar pc-sip-topbar">
          <div className="page-heading">
            <h1>定投计划</h1>
            <p className="subtitle">离线只读 · 无可用缓存</p>
          </div>
        </header>
        <section className="settings-card pc-sip-card" aria-labelledby="pc-sip-offline-title">
          <span className="pc-sip-source-badge warning">离线只读</span>
          <h2 id="pc-sip-offline-title">当前离线，且没有账号云端缓存</h2>
          <p role="status">
            未把本地账套当作云端来源。联网后会先确认账号会话，再拉取最新云端工作区与定投能力；
            离线期间仅显示只读内容，不本地计算或写入。
          </p>
          <div className="pc-sip-actions">
            <button type="button" className="primary" onClick={() => void account.refresh()}>重新连接</button>
            <button type="button" className="ghost" onClick={onGoLocal}>切回本地账套</button>
          </div>
        </section>
      </div>
    );
  }

  if (account.phase === "disabled") {
    return (
      <div className="pc-sip-page">
        <header className="topbar pc-sip-topbar">
          <div className="page-heading">
            <h1>定投计划</h1>
            <p className="subtitle">账号状态</p>
          </div>
        </header>
        <section className="settings-card pc-sip-card" aria-labelledby="pc-sip-disabled-title">
          <span className="pc-sip-source-badge warning">账号停用</span>
          <h2 id="pc-sip-disabled-title">账号已停用</h2>
          <p role="alert">{account.authError || "账号已停用，请联系管理员。"}</p>
          <p>已清除本机上的该账号云端缓存，不显示旧账号金额或计划。</p>
          <div className="pc-sip-actions">
            <button
              type="button"
              className="primary"
              onClick={() => {
                resetAuthForm();
                setAuthPanel("login");
              }}
            >
              使用其他账号登录
            </button>
            <button type="button" className="ghost" onClick={onGoLocal}>切回本地账套</button>
          </div>
        </section>
      </div>
    );
  }

  if (mustChangePassword) {
    return (
      <div className="pc-sip-page">
        <header className="topbar pc-sip-topbar">
          <div className="page-heading">
            <h1>定投计划</h1>
            <p className="subtitle">云端账号工作区</p>
          </div>
        </header>
        <section className="settings-card pc-sip-card" aria-labelledby="pc-sip-change-title">
          <span className="pc-sip-source-badge warning">需要修改临时密码</span>
          <h2 id="pc-sip-change-title">请先修改临时密码</h2>
          <p>该账号使用临时密码，需先到移动网页版完成修改后再使用云端工作区与定投计划。</p>
          <div className="pc-sip-actions">
            <button type="button" className="ghost" onClick={() => void logout()}>退出登录</button>
            <button type="button" className="link" onClick={onGoLocal}>切回本地账套</button>
          </div>
        </section>
      </div>
    );
  }

  const workspace = account.workspace;
  const board = workspace?.board ?? null;
  const holdings = board?.rows.filter((row) => (row.shares ?? 0) > 0) ?? [];
  const canUseFresh = account.fresh && account.phase === "authenticated" && !account.offline;

  return (
    <div className="pc-sip-page">
      <header className="topbar pc-sip-topbar">
        <div className="page-heading">
          <h1>定投计划</h1>
          <p className="subtitle">云端账号工作区 · {account.account?.phoneMasked ?? "账号"}</p>
        </div>
        <div className="topbar-actions">
          <button
            type="button"
            className="ghost"
            onClick={() => setHidden()}
          >
            {hidden ? "显示金额" : "隐藏金额"}
          </button>
          <button
            type="button"
            className="ghost"
            disabled={
              account.syncing
              || account.offline
              || account.phase === "offline"
              || account.phase === "reauth"
            }
            onClick={() => void account.refresh()}
          >
            {account.syncing ? "正在读取…" : "刷新云端"}
          </button>
          <button type="button" className="ghost" onClick={() => void switchAccount()}>切换账号</button>
          <button type="button" className="ghost" onClick={() => void logout()}>退出登录</button>
          <button type="button" className="primary" onClick={onGoLocal}>切回本地账套</button>
        </div>
      </header>

      {account.notice && <div className="banner notice" role="status">{account.notice}</div>}
      {account.phase === "reauth" && (
        <div className="banner error pc-sip-reauth" role="alert">
          <span>{account.authError || "登录状态已失效，请重新登录。"} 当前缓存只读，不会自动重试写操作。</span>
          <button type="button" className="ghost small" onClick={() => void relogin()}>重新登录</button>
        </div>
      )}
      {(account.offline || account.phase === "offline") && (
        <div className="banner warning" role="status">
          离线只读：当前仅显示账号云端最后成功缓存，最后成功更新 {cacheTime(account.fetchedAt)}；
          不在本地计算份额/成本/收益，不追加入账，不写入云端。重连后先校验会话并拉取最新云端工作区。
        </div>
      )}
      {account.capabilityError && (
        <div className="banner error" role="alert">
          <span>{account.capabilityError}</span>
          {account.phase === "authenticated" && (
            <button type="button" className="ghost small" onClick={() => void account.refresh()}>重新读取</button>
          )}
        </div>
      )}
      {account.readError && (
        <div className="banner error" role="alert">
          <span>{account.readError} 保留只读缓存，不据此推断入口关闭。</span>
          {account.phase === "authenticated" && (
            <button type="button" className="ghost small" onClick={() => void account.refresh()}>重新读取</button>
          )}
        </div>
      )}

      <section className="settings-card pc-sip-source-card" aria-label="工作区来源">
        <div className="pc-sip-source-main">
          <span className={`pc-sip-source-badge ${account.offline || account.phase === "offline" ? "warning" : "cloud"}`}>
            {sourceBadge(account)}
          </span>
          <strong>{account.account?.phoneMasked ?? "云端账号"}</strong>
          <span className="pc-sip-source-meta">
            同步版本 v{workspace?.sync.version ?? account.account?.sync.version ?? 0}
            {" · "}最后同步 {syncTime(workspace?.sync.syncedAt ?? account.account?.sync.syncedAt ?? null)}
          </span>
        </div>
        <p>
          已切换到云端账号工作区。当前显示云端账号数据；本地账套保持独立，不混算、不互相回写。
          {account.readOnly ? " 当前为只读状态。" : ""}
        </p>
      </section>

      {account.syncing && !workspace && (
        <section className="settings-card pc-sip-card" aria-live="polite">
          <p>正在加载云端工作区、同步状态与定投能力…</p>
        </section>
      )}

      {workspace && (
        <section className="settings-card pc-sip-card" aria-label="云端账号看板只读快照">
          <div className="pc-sip-card-head">
            <div>
              <span className="pc-sip-source-badge cloud">来源：账号云端工作区</span>
              <h2>云端账号看板</h2>
            </div>
            <span className="pc-sip-readonly-badge">只读快照</span>
          </div>
          {board ? (
            <>
              <div className="pc-sip-stats">
                <div><span>全部自选</span><strong>{board.counts.all}</strong></div>
                <div><span>持仓基金</span><strong>{board.counts.holding}</strong></div>
                <div>
                  <span>持有金额</span>
                  <strong>
                    <PcHiddenMoney hidden={hidden}>
                      ¥{formatMoney(board.summary.value)}
                    </PcHiddenMoney>
                  </strong>
                </div>
                <div>
                  <span>总成本</span>
                  <strong>
                    <PcHiddenMoney hidden={hidden}>
                      ¥{formatMoney(board.summary.totalCost)}
                    </PcHiddenMoney>
                  </strong>
                </div>
              </div>
              <p className="hint">
                云端快照时间：{board.updatedAt || "—"} · 本机缓存时间：{cacheTime(account.fetchedAt)}
                {account.readOnly ? " · 只读，不可编辑或写回云端" : ""}
              </p>
              {holdings.length > 0 ? (
                <div className="pc-sip-holdings" id="pc-sip-holdings-panel">
                  <button
                    type="button"
                    className="pc-sip-holdings-toggle"
                    aria-expanded={holdingsOpen}
                    aria-controls="pc-sip-holdings-panel"
                    onClick={() => setHoldingsOpen((open) => !open)}
                  >
                    <svg
                      className="pc-sip-holdings-chevron"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="2.2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      aria-hidden="true"
                    >
                      <path d="m9 6 6 6-6 6" />
                    </svg>
                    <span className="pc-sip-holdings-title">持仓基金列表</span>
                    <span className="pc-sip-holdings-count">共 {holdings.length} 只</span>
                    <span className="pc-sip-holdings-action">{holdingsOpen ? "收起" : "展开"}</span>
                  </button>
                  {holdingsOpen && (
                    <div className="pc-sip-table-wrap">
                      <table className="pc-sip-table" aria-label="云端账号持仓只读快照">
                        <thead>
                          <tr>
                            <th scope="col">基金</th>
                            <th scope="col">份额</th>
                            <th scope="col">每份成本</th>
                            <th scope="col">持有金额</th>
                          </tr>
                        </thead>
                        <tbody>
                          {holdings.map((row) => (
                            <tr key={row.code}>
                              <td><strong>{row.name}</strong><span>{row.code}</span></td>
                              <td className="num">
                                <PcHiddenMoney hidden={hidden}>
                                  {row.shares == null ? "—" : formatMoney(row.shares, 4)}
                                </PcHiddenMoney>
                              </td>
                              <td className="num">
                                <PcHiddenMoney hidden={hidden}>
                                  {row.cost == null ? "—" : formatMoney(row.cost, 4)}
                                </PcHiddenMoney>
                              </td>
                              <td className="num">
                                <PcHiddenMoney hidden={hidden}>
                                  {row.value == null ? "—" : `¥${formatMoney(row.value)}`}
                                </PcHiddenMoney>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>
              ) : (
                <p className="hint">云端账号看板当前没有持仓记录。</p>
              )}
            </>
          ) : (
            <p>云端账号尚无已同步的看板数据。定投资格与云端运行状态仍以服务端能力为准。</p>
          )}
        </section>
      )}

      <section className="settings-card pc-sip-card" aria-labelledby="pc-sip-cloud-title">
        <span className="pc-sip-source-badge cloud">云端运行 · 只读</span>
        <h2 id="pc-sip-cloud-title">云端定投计划</h2>
        <p>
          定投计划只在手机网页版注册、创建和管理，由云端统一运行；PC 端登录后仅查看云端计划与批次结果，
          不提供新建、修改、暂停、停止或本期未扣款入口，也不启动本机执行器或 worker。
          关闭 PC、休眠或退出客户端不影响云端计划；退出登录只退出当前设备，不会停止或暂停云端计划。
        </p>
        <div className="pc-sip-actions">
          <button type="button" className="primary" onClick={() => void openMobileSite()}>
            打开手机网页版
          </button>
          <button type="button" className="ghost" onClick={() => void copyMobileSite()}>
            复制手机网页版地址
          </button>
          <span className="hint">
            新建或管理定投计划请到手机网页版「我的 → 定投计划」操作（{MOBILE_ADDRESS}）。
          </span>
        </div>
        {authFeedback}

        {account.syncing && (
          <p className="hint" role="status">正在确认本次会话的新鲜定投能力…</p>
        )}
        {!account.syncing && !canUseFresh && (
          <p className="hint" role="status">
            {account.offline || account.phase === "offline"
              ? "离线只读：仅显示账号云端最后成功缓存，不请求计划数据。"
              : account.phase === "reauth"
                ? "登录已失效：保留可读缓存，重新登录前不请求计划数据。"
                : "本次会话尚未取得新鲜定投能力，仅显示只读缓存。"}
          </p>
        )}

        {canUseFresh && (
          <div className="pc-sip-capability">
            {!account.canCreate && !account.canReadExisting && (
              <p role="status">当前账号暂未开设定投功能，不显示计划入口。</p>
            )}
          </div>
        )}

        {account.account && (
          <PcSipPlans
            account={account.account}
            phase={account.phase}
            capability={account.capability}
            fresh={canUseFresh}
            offline={account.offline || account.phase === "offline"}
            board={board}
            onAuthFailure={account.reportAuthFailure}
          />
        )}
      </section>
    </div>
  );
}
