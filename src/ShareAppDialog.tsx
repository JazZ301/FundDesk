import { useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  APP_SHARE_BODY,
  APP_SHARE_COPY,
  APP_SHARE_TITLE,
  APP_SHARE_URL,
  copyTextToClipboard,
  shareApp,
  systemShareSupported
} from "./appShare";
import Modal from "./Modal";
import shareSiteQr from "./assets/share-site-qr.svg";

type ShareAction = "message" | "link" | "share" | "open" | "";

export default function ShareAppDialog({ onClose }: { onClose: () => void }) {
  const [busy, setBusy] = useState<ShareAction>("");
  const [status, setStatus] = useState<{ text: string; error?: boolean } | null>(null);
  const selectedRef = useRef(false);
  const canSystemShare = systemShareSupported();

  const run = async (action: Exclude<ShareAction, "">, task: () => Promise<void>) => {
    if (busy) return;
    setBusy(action);
    try {
      await task();
    } finally {
      setBusy("");
    }
  };

  const copyMessage = () => run("message", async () => {
    const copied = await copyTextToClipboard(APP_SHARE_COPY);
    setStatus(copied
      ? { text: "分享文案已复制。打开微信或 QQ 群，粘贴并发送即可。" }
      : { text: "复制失败，请选中文案或链接后手动复制。", error: true });
  });

  const copyLink = () => run("link", async () => {
    const copied = await copyTextToClipboard(APP_SHARE_URL);
    setStatus(copied
      ? { text: "官网链接已复制。" }
      : { text: "复制失败，请选中官网链接后手动复制。", error: true });
  });

  const openSystemShare = () => run("share", async () => {
    const result = await shareApp();
    if (result === "shared") {
      setStatus({ text: "已打开系统分享。" });
    } else if (result === "unsupported") {
      setStatus({ text: "当前环境不支持系统分享，请复制分享文案后发送。", error: true });
    } else if (result === "failed") {
      setStatus({ text: "系统分享未完成，请复制分享文案后发送。", error: true });
    }
  });

  const openSite = () => run("open", async () => {
    try {
      await openUrl(APP_SHARE_URL);
      setStatus({ text: "已在浏览器打开官网。" });
    } catch {
      setStatus({ text: `无法打开浏览器，请手动访问 ${APP_SHARE_URL}`, error: true });
    }
  });

  const selectText = (textarea: HTMLTextAreaElement) => {
    if (selectedRef.current) return;
    selectedRef.current = true;
    textarea.select();
    window.setTimeout(() => { selectedRef.current = false; }, 0);
  };

  return (
    <Modal className="share-modal" title="分享基金看板" onClose={onClose}>
      <div className="share-dialog">
        <section className="share-preview-card">
          <span className="share-preview-kicker">FundDesk · 免费学习工具</span>
          <h3>{APP_SHARE_TITLE}</h3>
          <p>{APP_SHARE_BODY}</p>
          <div className="share-preview-tags" aria-label="主要功能">
            <span>持仓记录</span>
            <span>行情中心</span>
            <span>红利观察</span>
            <span>期货走势</span>
          </div>
          <div className="share-preview-url">
            <code>{APP_SHARE_URL}</code>
            <button type="button" disabled={Boolean(busy)} onClick={() => void copyLink()}>
              {busy === "link" ? "复制中…" : "复制链接"}
            </button>
          </div>
        </section>

        <aside className="share-qr-card" aria-label="官网二维码">
          <div className="share-qr-frame">
            <img src={shareSiteQr} width={144} height={144} alt="基金看板官网二维码" />
          </div>
          <strong>扫码打开官网</strong>
          <span>电脑下载 · 手机网页版</span>
        </aside>

        <section className="share-message-card">
          <div className="share-message-head">
            <label htmlFor="share-message-text">分享文案</label>
            <span>包含官网链接，可直接粘贴到群聊</span>
          </div>
          <textarea
            id="share-message-text"
            readOnly
            rows={3}
            value={APP_SHARE_COPY}
            onFocus={(event) => selectText(event.currentTarget)}
          />
          <div className="share-actions">
            <button
              type="button"
              className="primary"
              disabled={Boolean(busy)}
              onClick={() => void copyMessage()}
            >
              {busy === "message" ? "正在复制…" : "复制分享文案"}
            </button>
            {canSystemShare && (
              <button
                type="button"
                className="ghost"
                disabled={Boolean(busy)}
                onClick={() => void openSystemShare()}
              >
                {busy === "share" ? "正在打开…" : "系统分享"}
              </button>
            )}
            <button
              type="button"
              className="ghost"
              disabled={Boolean(busy)}
              onClick={() => void openSite()}
            >
              {busy === "open" ? "正在打开…" : "打开官网"}
            </button>
          </div>
          <p className="share-help">
            复制后打开微信或 QQ 群，粘贴并发送即可。手机上也可以直接调用系统分享，再选择微信、QQ 或群聊。
          </p>
          {status && (
            <p className={`share-status${status.error ? " error" : ""}`} role={status.error ? "alert" : "status"}>
              {status.text}
            </p>
          )}
        </section>
      </div>
    </Modal>
  );
}
