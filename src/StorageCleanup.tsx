import { useState, type ReactNode } from "react";
import { api, formatError } from "./api";
import { copyTextToClipboard } from "./appShare";
import { formatCleanupReport } from "./cleanup";

export default function StorageCleanup({ icon }: { icon: ReactNode }) {
  const [busy, setBusy] = useState<"cleanup" | "log" | "copy" | null>(null);
  const [notice, setNotice] = useState("");
  const [logText, setLogText] = useState("");
  const [error, setError] = useState("");

  async function run(area: "cleanup" | "log" | "copy", action: () => Promise<void>) {
    if (busy) return;
    setBusy(area);
    setNotice("");
    setError("");
    try {
      await action();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(null);
    }
  }

  return (
    <section className="settings-card" aria-labelledby="storage-cleanup-title">
      <h3 id="storage-cleanup-title">
        <span className="settings-icon">{icon}</span>清理无用文件
      </h3>
      <p className="hint">只清理残留的临时文件、超过 30 天的研究缓存和过大的应用日志；不会删除持仓、看板、备份文件、恢复点或数据源设置。</p>
      <div className="section-actions">
        <button type="button" className="ghost" disabled={Boolean(busy)} onClick={() => void run("cleanup", async () => {
          // 清理成功后旧的日志内容不再代表当前磁盘状态，先收起避免误导。
          setLogText("");
          const report = await api.cleanupUselessFiles();
          setNotice(formatCleanupReport(report));
        })}>清理无用文件</button>
        <button type="button" className="ghost" disabled={Boolean(busy)} onClick={() => void run("log", async () => {
          const text = (await api.readFrontendLog()).trim();
          if (!text) {
            setLogText("");
            setNotice("暂无错误记录。");
            return;
          }
          setLogText(text);
        })}>查看错误日志</button>
      </div>
      {logText && (
        <>
          <pre className="hint" style={{ whiteSpace: "pre-wrap", wordBreak: "break-word", maxHeight: "200px", overflow: "auto", userSelect: "text" }}>
            {logText}
          </pre>
          <div className="section-actions">
            <button type="button" className="ghost" disabled={Boolean(busy)} onClick={() => void run("copy", async () => {
              const copied = await copyTextToClipboard(logText);
              setNotice(copied ? "错误日志已复制到剪贴板。" : "复制失败，请选中日志后手动复制。");
            })}>{busy === "copy" ? "正在复制…" : "复制日志"}</button>
          </div>
        </>
      )}
      {busy === "cleanup" && <p className="hint" role="status">正在清理无用文件…</p>}
      {busy === "log" && <p className="hint" role="status">正在读取错误日志…</p>}
      {notice && <p className="hint" role="status">{notice}</p>}
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  );
}