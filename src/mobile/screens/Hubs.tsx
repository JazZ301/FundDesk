import { useState } from "react";
import { api, formatError } from "../../api";
import { copyTextToClipboard } from "../../appShare";
import { formatCleanupReport } from "../../cleanup";
import { useMobile } from "../context";
import {
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  DirectoryRow,
  Page,
  SectionTitle
} from "../ui";
import { WEB_BUILD } from "./Me";

export function HelpScreen() {
  const { back, push, toast } = useMobile();
  const [busy, setBusy] = useState<"cleanup" | "log" | "">("");
  const [error, setError] = useState("");
  const [storageNotice, setStorageNotice] = useState("");
  const [logText, setLogText] = useState("");
  const [logOpen, setLogOpen] = useState(false);

  const run = async (kind: "cleanup" | "log", action: () => Promise<void>) => {
    if (busy) return;
    setBusy(kind);
    setError("");
    try {
      await action();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy("");
    }
  };

  return (
    <Page>
      <AppBar title="帮助与关于" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <div className="m-directory-group">
            <DirectoryRow
              icon="info"
              title="关于与更新"
              subtitle={`版本 ${WEB_BUILD} · 网页版`}
              onClick={() => push({ kind: "about" })}
            />
            <DirectoryRow
              icon="shield"
              title="免责声明与数据来源"
              subtitle="行情来源与使用边界"
              onClick={() => push({ kind: "disclaimer" })}
            />
          </div>
          <SectionTitle title="存储清理" hint="只清理无用文件" />
          {error && <Banner tone="error">{error}</Banner>}
          <Card className="m-storage-card">
            <p>清理残留临时文件、超过 30 天的研究缓存和过大的应用日志。不会删除持仓、看板、备份文件或数据源设置。</p>
            <div className="m-storage-meta">
              <Button
                disabled={Boolean(busy)}
                onClick={() => void run("cleanup", async () => {
                  setStorageNotice("");
                  const report = await api.cleanupUselessFiles();
                  setStorageNotice(formatCleanupReport(report));
                })}
              >
                {busy === "cleanup" ? "正在清理…" : "清理无用文件"}
              </Button>
              <Button
                disabled={Boolean(busy)}
                onClick={() => void run("log", async () => {
                  const text = (await api.readFrontendLog()).trim();
                  if (!text) {
                    setStorageNotice("暂无错误记录。");
                    return;
                  }
                  setStorageNotice("");
                  setLogText(text);
                  setLogOpen(true);
                })}
              >
                {busy === "log" ? "正在读取…" : "查看错误日志"}
              </Button>
            </div>
            {storageNotice && <p className="m-storage-result" role="status">{storageNotice}</p>}
          </Card>
          <p className="m-directory-hint">
            FundDesk 是基金持仓记录与公开行情展示工具，不提供交易、开户、荐股或收益承诺。
          </p>
        </div>
      </div>
      <BottomSheet
        open={logOpen}
        onClose={() => setLogOpen(false)}
        title="最近错误日志"
        subtitle="最近 16 KB，保存在本机 frontend.log"
      >
        <pre style={{ margin: 0, whiteSpace: "pre-wrap", wordBreak: "break-word", fontSize: "12px", lineHeight: 1.5, maxHeight: "45vh", overflow: "auto" }}>
          {logText}
        </pre>
        <div className="m-button-row" style={{ marginTop: "12px" }}>
          <Button
            icon="copy"
            onClick={() => void (async () => {
              const copied = await copyTextToClipboard(logText);
              toast(copied ? "错误日志已复制" : "复制失败，请长按日志手动复制");
            })()}
          >
            复制日志
          </Button>
        </div>
      </BottomSheet>
    </Page>
  );
}

export function SocialScreen() {
  const { back, push } = useMobile();
  return (
    <Page>
      <AppBar title="交流与支持" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <p className="m-hub-intro">遇到问题、想提建议，或愿意支持开发，可以从这里找到我们。</p>
          <div className="m-directory-group">
            <DirectoryRow
              icon="share"
              title="分享给朋友"
              subtitle="复制文案，或发送到微信、QQ 群"
              onClick={() => push({ kind: "share" })}
            />
            <DirectoryRow
              icon="chat"
              title="加入社群"
              subtitle="QQ 群与微信群"
              onClick={() => push({ kind: "community" })}
            />
            <DirectoryRow
              icon="heart"
              title="支持开发"
              subtitle="微信或支付宝赞赏"
              onClick={() => push({ kind: "support" })}
            />
          </div>
          <p className="m-directory-hint">FundDesk · 仅供学习研究 · 不交易 · 不荐股</p>
        </div>
      </div>
    </Page>
  );
}