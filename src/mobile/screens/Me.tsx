import { isNative } from "../../api";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { MOBILE_REFRESH_SECONDS } from "../config";
import { describeSipEntry } from "../SipEntryCard";
import { useSipOverview } from "../sipContext";
import { readStoredMobileTheme } from "../theme";
import { AppBar, DirectoryRow, Icon, Page } from "../ui";

export const MOBILE_VERSION = "1.1.0";
export const WEB_BUILD = "2026.12.24.1";

export default function MeScreen() {
  const { push, draftRecoveryPending } = useMobile();
  const auth = useOptionalAuth();
  const sip = useSipOverview();
  const sipEntry = describeSipEntry(sip, Boolean(auth));

  const versionLabel = isNative ? `v${MOBILE_VERSION}` : `网页 ${WEB_BUILD}`;
  const needsSync = Boolean(auth && (auth.sync.dirty || auth.sync.version === 0));
  const syncStateLabel = draftRecoveryPending ? "待处理" : needsSync ? "未同步" : "已同步";
  const syncStateDirty = draftRecoveryPending || needsSync;
  const themeSetting = readStoredMobileTheme();
  const themeLabel = themeSetting === "system"
    ? "跟随系统"
    : themeSetting === "dark"
      ? "黑色"
      : "白色";

  return (
    <Page className="m-me-page">
      <AppBar
        title="我的"
        subtitle={isNative ? "本地数据与偏好" : "账号、同步与偏好"}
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

          {auth && (
            <div className="m-directory-group">
              <DirectoryRow
                icon="lock"
                title="账号与安全"
                subtitle={`${auth.user.phoneMasked} · ${auth.offline ? "当前离线" : "手机号账号"}`}
                onClick={() => push({ kind: "account" })}
              />
            </div>
          )}

          <div className="m-section-title"><h2>云端服务</h2></div>
          <div className="m-directory-group">
            <DirectoryRow
              icon="timer"
              title="定投计划"
              subtitle={sipEntry.subtitle}
              pill={<span className={`m-sip-pill ${sipEntry.tone}`}>{sipEntry.badge}</span>}
              onClick={() => push({ kind: "sip-plans" })}
            />
          </div>

          <div className="m-section-title"><h2>数据与偏好</h2></div>
          <div className="m-directory-group">
            <DirectoryRow
              icon={isNative ? "folder" : "cloud"}
              title="数据与备份"
              subtitle={isNative ? "本机数据" : "云端备份与恢复"}
              pill={auth ? (
                <span className={`m-sync-state ${syncStateDirty ? "dirty" : "clean"}`}>
                  {syncStateLabel}
                </span>
              ) : undefined}
              onClick={() => push({ kind: "data" })}
            />
            <DirectoryRow
              icon="theme"
              title="外观与显示"
              subtitle={`当前 ${themeLabel} · 每 ${MOBILE_REFRESH_SECONDS} 秒自动更新`}
              onClick={() => push({ kind: "appearance" })}
            />
          </div>

          <div className="m-section-title"><h2>帮助与支持</h2></div>
          <div className="m-directory-group">
            <DirectoryRow
              icon="guide"
              title="使用向导"
              subtitle="添加基金、填写持仓、了解估算"
              onClick={() => push({ kind: "guide" })}
            />
            <DirectoryRow
              icon="info"
              title="帮助与关于"
              subtitle="存储清理、版本更新与免责声明"
              onClick={() => push({ kind: "help" })}
            />
            <DirectoryRow
              icon="chat"
              title="交流与支持"
              subtitle="分享给朋友、加入社群、赞赏支持"
              onClick={() => push({ kind: "social" })}
            />
          </div>

          <div className="m-me-foot">
            <span>FundDesk · 仅供学习研究</span>
            <span>{isNative ? "不交易 · 不荐股 · 不上传持仓" : "不交易 · 不荐股 · 同步前请确认"}</span>
          </div>
        </div>
      </div>
    </Page>
  );
}
