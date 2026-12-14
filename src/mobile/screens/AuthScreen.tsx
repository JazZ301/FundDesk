import { useEffect, useState } from "react";
import { ApiError, authApi, formatError, type AuthPayload, type RegistrationMode } from "../../api";
import { Banner, Button, Icon } from "../ui";

type Mode = "login" | "register";

function normalizeRegistrationMode(value: unknown): RegistrationMode {
  return value === "invite" || value === "closed" ? value : "open";
}

export default function AuthScreen({
  onAuthenticated
}: {
  onAuthenticated: (payload: AuthPayload) => void;
}) {
  const [mode, setMode] = useState<Mode>("login");
  const [phone, setPhone] = useState("");
  const [password, setPassword] = useState("");
  const [inviteCode, setInviteCode] = useState("");
  const [captcha, setCaptcha] = useState("");
  const [captchaTicket, setCaptchaTicket] = useState("");
  const [captchaImage, setCaptchaImage] = useState("");
  const [captchaRequired, setCaptchaRequired] = useState(false);
  const [consent, setConsent] = useState(false);
  const [policyOpen, setPolicyOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [registrationMode, setRegistrationMode] = useState<RegistrationMode>("invite");
  const [configLoaded, setConfigLoaded] = useState(false);

  const loadConfig = async () => {
    try {
      const config = await authApi.config();
      setRegistrationMode(normalizeRegistrationMode(config.registrationMode));
    } catch {
      setRegistrationMode("invite");
    } finally {
      setConfigLoaded(true);
    }
  };

  useEffect(() => {
    void loadConfig();
  }, []);

  useEffect(() => {
    if (registrationMode === "closed" && mode === "register") {
      setMode("login");
    }
  }, [mode, registrationMode]);

  const loadCaptcha = async () => {
    try {
      const value = await authApi.captcha(mode === "register" ? "register" : "login");
      setCaptchaTicket(value.ticket);
      setCaptchaImage(value.image);
      setCaptcha("");
    } catch (reason) {
      setError(formatError(reason));
    }
  };

  useEffect(() => {
    if (mode === "register" || captchaRequired) {
      void loadCaptcha();
    }
  }, [mode, captchaRequired]);

  const switchMode = (next: Mode) => {
    if (busy) return;
    setMode(next);
    setError("");
    setCaptcha("");
    setCaptchaTicket("");
    setCaptchaImage("");
    setCaptchaRequired(false);
  };

  const submit = async () => {
    if (busy) return;
    if (!phone.trim()) {
      setError("请输入手机号。");
      return;
    }
    if (password.length < 6) {
      setError("密码至少需要 6 位。");
      return;
    }
    if (mode === "register" && registrationMode === "invite") {
      const normalizedInvite = inviteCode.replace(/[^0-9a-zA-Z]/g, "");
      if (normalizedInvite.length !== 6) {
        setError("请输入 6 位邀请码，字母和数字均可，不区分大小写。");
        return;
      }
    }
    if (mode === "register") {
      if (registrationMode === "closed") {
        setError("当前暂未开放注册。");
        return;
      }
      if (!captchaTicket || !captcha.trim()) {
        setError("请输入图形验证码。");
        return;
      }
      if (!consent) {
        setError("请先阅读并同意隐私政策。");
        return;
      }
    }
    if (mode === "login" && captchaRequired && (!captchaTicket || !captcha.trim())) {
      setError("请输入图形验证码。");
      return;
    }
    setBusy(true);
    setError("");
    try {
      const payload = mode === "register"
        ? await authApi.register({
            phone: phone.trim(),
            password,
            inviteCode: registrationMode === "invite"
              ? inviteCode.replace(/[^0-9a-zA-Z]/g, "").toUpperCase()
              : "",
            captchaTicket,
            captcha: captcha.trim(),
            consentVersion: "2026-12-11"
          })
        : await authApi.login({
            phone: phone.trim(),
            password,
            captchaTicket: captchaRequired ? captchaTicket : undefined,
            captcha: captchaRequired ? captcha.trim() : undefined
          });
      onAuthenticated(payload);
    } catch (reason) {
      setError(formatError(reason));
      if (reason instanceof ApiError && reason.captchaRequired) {
        setCaptchaRequired(true);
        await loadCaptcha();
      } else if (reason instanceof ApiError && reason.code === "registration_closed") {
        await loadConfig();
      } else if (mode === "register") {
        await loadCaptcha();
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="m-auth-page">
      <div className="m-auth-glow" />
      <header className="m-auth-head">
        <span className="m-auth-mark"><Icon name="dashboard" size={30} /></span>
        <div>
          <h1>基金看板</h1>
          <p>手机号登录 · 持仓手动同步</p>
        </div>
      </header>

      <section className="m-auth-card">
        <div className="m-auth-tabs" role="tablist">
          <button
            type="button"
            className={mode === "login" ? "active" : ""}
            onClick={() => switchMode("login")}
          >
            登录
          </button>
          <button
            type="button"
            className={mode === "register" ? "active" : ""}
            disabled={registrationMode === "closed" || !configLoaded}
            onClick={() => switchMode("register")}
          >
            注册
          </button>
        </div>

        <p className="m-auth-hint">
          {registrationMode === "closed"
            ? "当前暂未开放注册。"
            : mode === "login"
              ? "使用已注册的手机号和密码登录。"
              : registrationMode === "invite"
                ? "当前为邀请制注册，邀请码由管理员发放。"
                : "当前为开放注册，无需邀请码。"}
        </p>

        {error && <Banner tone="error">{error}</Banner>}

        <label className="m-field">
          <span>手机号</span>
          <div className="m-phone-input">
            <b>+86</b>
            <input
              type="tel"
              inputMode="numeric"
              autoComplete="tel-national"
              maxLength={11}
              value={phone}
              placeholder="请输入 11 位手机号"
              onChange={(event) => setPhone(event.target.value.replace(/\D/g, "").slice(0, 11))}
            />
          </div>
        </label>

        <label className="m-field">
          <span>密码</span>
          <input
            type="password"
            autoComplete={mode === "register" ? "new-password" : "current-password"}
            minLength={6}
            maxLength={64}
            value={password}
            placeholder="至少 6 位，由你自己设置"
            onChange={(event) => setPassword(event.target.value)}
          />
        </label>

        {mode === "register" && registrationMode === "invite" && (
          <label className="m-field">
            <span>邀请码</span>
            <input
              type="text"
              autoComplete="off"
              inputMode="text"
              maxLength={6}
              autoCapitalize="characters"
              spellCheck={false}
              value={inviteCode}
              placeholder="6 位字母或数字"
              onChange={(event) =>
                setInviteCode(event.target.value.replace(/[^0-9a-zA-Z]/g, "").toUpperCase())
              }
            />
          </label>
        )}

        {(mode === "register" || captchaRequired) && (
          <label className="m-field">
            <span>图形验证码</span>
            <div className="m-captcha-row">
              <input
                type="text"
                inputMode="numeric"
                autoComplete="off"
                maxLength={5}
                value={captcha}
                placeholder="5 位数字"
                onChange={(event) => setCaptcha(event.target.value.replace(/\D/g, "").slice(0, 5))}
              />
              <button
                type="button"
                className="m-captcha-image"
                onClick={() => void loadCaptcha()}
                aria-label="刷新验证码"
              >
                {captchaImage ? <img src={captchaImage} alt="图形验证码" /> : "刷新"}
              </button>
            </div>
          </label>
        )}

        {mode === "register" && (
          <label className="m-consent">
            <input
              type="checkbox"
              checked={consent}
              onChange={(event) => setConsent(event.target.checked)}
            />
            <span>
              我已阅读并同意
              <button
                type="button"
                onClick={(event) => {
                  event.preventDefault();
                  setPolicyOpen((value) => !value);
                }}
              >
                《隐私政策》
              </button>
            </span>
          </label>
        )}

        <Button
          variant="primary"
          block
          disabled={busy}
          onClick={() => void submit()}
        >
          {busy ? "正在提交…" : mode === "login" ? "登录" : "注册并登录"}
        </Button>

        {mode === "login" ? (
          <button
            type="button"
            className="m-auth-link"
            onClick={() => {
              setError("");
              setPolicyOpen(false);
              window.alert("忘记密码请联系管理员重置。管理员会生成一次性临时密码，登录后需要立即修改。");
            }}
          >
            忘记密码？
          </button>
        ) : (
          <p className="m-auth-footnote">
            同一网络累计最多注册 3 个账号。注册后请自行保存密码；当前未接入短信，忘记密码需联系管理员。
          </p>
        )}

        {policyOpen && (
          <div className="m-auth-policy">
            <h2>隐私政策（摘要）</h2>
            <p>我们保存你的手机号、密码哈希、登录会话，以及你主动同步的持仓看板。为了账号安全，还会记录登录时间与结果、设备标识、设备型号、系统版本和 IP 地址；这些登录安全信息仅用于安全审计和异常排查，保留 180 天。</p>
            <p>为执行“同一 IP 累计最多注册 3 个账号”的限制，系统会长期保存注册 IP 的 SHA-256 摘要，不额外保存注册 IP 明文。</p>
            <p>网页版编辑会进入账号工作区，点击「同步到云端」后生成可恢复的云端备份。Android、macOS 和 Windows 版仍只保存在本机。</p>
            <p>你可以在“我的”中修改密码或退出登录。如需删除账号，请联系管理员处理。</p>
            <button type="button" onClick={() => setPolicyOpen(false)}>我知道了</button>
          </div>
        )}
      </section>

      <footer className="m-auth-footer">
        <span>不交易 · 不荐股</span>
        <span>数据仅用于个人查看</span>
      </footer>
    </div>
  );
}
