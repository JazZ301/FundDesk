import { useState } from "react";
import { authApi, formatError } from "../../api";
import { Banner, Button, Icon, Page } from "../ui";

export default function ChangePasswordScreen({
  forced = false,
  onDone
}: {
  forced?: boolean;
  onDone: () => Promise<void> | void;
}) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const submit = async () => {
    if (busy) return;
    if (next.length < 6) {
      setError("新密码至少需要 6 位。");
      return;
    }
    if (next !== confirm) {
      setError("两次输入的新密码不一致。");
      return;
    }
    setBusy(true);
    setError("");
    try {
      await authApi.changePassword(current, next);
      await onDone();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page className="m-auth-loading">
      <section className="m-password-card">
        <span className="m-auth-mark"><Icon name="lock" size={28} /></span>
        <h1>{forced ? "请先修改临时密码" : "修改密码"}</h1>
        <p>
          {forced
            ? "管理员已为你重置密码。设置新密码后才能继续使用基金看板。"
            : "输入当前密码，并设置至少 6 位的新密码。"}
        </p>
        {error && <Banner tone="error">{error}</Banner>}
        <label className="m-field">
          <span>{forced ? "临时密码" : "当前密码"}</span>
          <input
            type="password"
            autoComplete="current-password"
            value={current}
            onChange={(event) => setCurrent(event.target.value)}
          />
        </label>
        <label className="m-field">
          <span>新密码</span>
          <input
            type="password"
            autoComplete="new-password"
            minLength={6}
            maxLength={64}
            value={next}
            onChange={(event) => setNext(event.target.value)}
          />
        </label>
        <label className="m-field">
          <span>确认新密码</span>
          <input
            type="password"
            autoComplete="new-password"
            minLength={6}
            maxLength={64}
            value={confirm}
            onChange={(event) => setConfirm(event.target.value)}
          />
        </label>
        <Button variant="primary" block disabled={busy} onClick={() => void submit()}>
          {busy ? "正在保存…" : "保存新密码"}
        </Button>
        {forced && (
          <button
            type="button"
            className="m-auth-link"
            onClick={async () => {
              await authApi.logout().catch(() => undefined);
              window.location.reload();
            }}
          >
            退出登录
          </button>
        )}
      </section>
    </Page>
  );
}
