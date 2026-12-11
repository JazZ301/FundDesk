import { useState } from "react";
import { api, formatError, isNative } from "../../api";
import { useMobile } from "../context";
import { MOBILE_REFRESH_SECONDS } from "../config";
import {
  ActionRow,
  AppBar,
  Banner,
  Button,
  Card,
  Icon,
  IconButton,
  Page,
  SectionTitle
} from "../ui";

export const MOBILE_VERSION = "1.1.0";

export default function MeScreen() {
  const { board, push, toast } = useMobile();
  const [busy, setBusy] = useState<"backup" | "holdings" | "template" | "">("");
  const [error, setError] = useState("");
  const observationCount = board.rows.filter((row) => row.hasObservation).length;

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

  return (
    <Page className="m-me-page">
      <AppBar
        title="我的"
        subtitle={isNative ? "本地数据与偏好" : "账号数据与偏好"}
        actions={<IconButton icon="guide" label="使用向导" onClick={() => push({ kind: "guide" })} />}
      />
      <div className="m-scroll">
        <div className="m-container">
          <section className="m-brand-card">
            <div className="m-brand-mark"><Icon name="dashboard" size={28} /></div>
            <div>
              <h2>基金看板</h2>
              <p>{isNative ? "Android 版 · 数据只保存在本机" : "网页版 · 数据保存在当前实例"}</p>
            </div>
            <span className="m-version">v{MOBILE_VERSION}</span>
          </section>

          <div className="m-data-stats">
            <div><b>{board.counts.all}</b><span>自选</span></div>
            <div><b>{board.counts.holding}</b><span>持仓</span></div>
            <div><b>{observationCount}</b><span>观察</span></div>
            <div><b>{board.counts.snapshots}</b><span>快照</span></div>
          </div>

          {error && <Banner tone="error">{error}</Banner>}

          <SectionTitle title="我的数据" hint="与电脑手动互通" action={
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
              <span><Icon name="cloud" size={18} />{isNative ? "本机数据" : "数据目录"}</span>
              <Icon name="next" size={16} />
            </div>
            <strong>{board.dataDir}</strong>
            <p>完整备份 v4 · 便携备份 v3 · 持仓 TSV。恢复前会自动建立恢复点。</p>
          </Card>

          <SectionTitle title="设置与帮助" />
          <div className="m-settings-group">
            <ActionRow icon="theme" title="外观" subtitle={`当前 ${board.settings.theme === "system" ? "跟随系统" : board.settings.theme === "dark" ? "深色" : "浅色"} · 行情 ${MOBILE_REFRESH_SECONDS} 秒刷新`} onClick={() => push({ kind: "appearance" })} />
            <ActionRow icon="guide" title="使用向导" subtitle="添加基金、导入持仓、了解估算" onClick={() => push({ kind: "guide" })} />
            <ActionRow icon="info" title="关于与更新" subtitle={`版本 ${MOBILE_VERSION} · ${isNative ? "Android 版" : "网页版"}`} onClick={() => push({ kind: "about" })} />
            <ActionRow icon="shield" title="免责声明与数据来源" onClick={() => push({ kind: "disclaimer" })} />
          </div>

          <SectionTitle title="交流与支持" />
          <div className="m-settings-group">
            <ActionRow icon="chat" title="加入社群" subtitle="QQ 群与微信群" onClick={() => push({ kind: "community" })} />
            <ActionRow icon="heart" title="支持开发" subtitle="微信或支付宝赞赏" onClick={() => push({ kind: "support" })} />
          </div>

          <div className="m-me-foot">
            <span>FundDesk · 仅供学习研究</span>
            <span>不交易 · 不荐股 · 不上传持仓</span>
          </div>
        </div>
      </div>
    </Page>
  );
}
