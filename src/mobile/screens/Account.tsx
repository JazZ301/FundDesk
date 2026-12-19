import { useState } from "react";
import {
  authApi,
  formatError
} from "../../api";
import { useOptionalAuth } from "../auth";
import { readDraft } from "../cache";
import { useMobile } from "../context";
import {
  ActionRow,
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  Icon,
  Page,
  SectionTitle
} from "../ui";

export default function AccountScreen() {
  const { back, toast } = useMobile();
  const auth = useOptionalAuth();
  const [busy, setBusy] = useState<"password" | "logout" | "">("");
  const [error, setError] = useState("");
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");

  if (!auth) {
    return (
      <Page>
        <AppBar title="账号与安全" onBack={back} compact />
        <div className="m-scroll">
          <div className="m-container">
            <Banner tone="warn">当前未登录账号。</Banner>
          </div>
        </div>
      </Page>
    );
  }

  const logout = async () => {
    if (busy) return;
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
    if (busy) return;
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
    <Page>
      <AppBar title="账号与安全" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          {error && <Banner tone="error">{error}</Banner>}

          <Card className="m-account-card">
            <div className="m-account-head">
              <span className="m-account-icon"><Icon name="lock" size={18} /></span>
              <div>
                <strong>{auth.user.phoneMasked}</strong>
                <small>{auth.offline ? "当前离线" : "手机号账号"}</small>
              </div>
            </div>
          </Card>

          <SectionTitle title="账号安全" />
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
              icon="external"
              title="退出登录"
              subtitle="本机草稿仍会保留"
              onClick={() => void logout()}
            />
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
    </Page>
  );
}