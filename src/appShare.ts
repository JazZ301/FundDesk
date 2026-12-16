export const APP_SHARE_URL = "https://funddesk-app.pages.dev";
export const APP_SHARE_TITLE = "基金看板 FundDesk";
export const APP_SHARE_BODY =
  "基金持仓、盘中估算、行情中心、红利观察与期货走势，一处查看。免费使用，不连接交易账户。";
export const APP_SHARE_COPY =
  `${APP_SHARE_TITLE}\n${APP_SHARE_BODY}\n电脑版与手机网页版：${APP_SHARE_URL}`;

export type AppShareResult = "shared" | "cancelled" | "unsupported" | "failed";

export function systemShareSupported(): boolean {
  return typeof navigator !== "undefined" && typeof navigator.share === "function";
}

export async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to the legacy path for WebViews without Clipboard API support.
  }

  const previousFocus = document.activeElement as HTMLElement | null;
  const textarea = document.createElement("textarea");
  textarea.value = text;
  textarea.readOnly = true;
  textarea.style.position = "fixed";
  textarea.style.left = "-9999px";
  textarea.style.top = "0";
  textarea.setAttribute("aria-hidden", "true");
  document.body.appendChild(textarea);
  textarea.focus();
  textarea.select();
  textarea.setSelectionRange(0, text.length);
  try {
    const copied = typeof document.execCommand === "function" && document.execCommand("copy");
    if (!copied) {
      document.body.removeChild(textarea);
      previousFocus?.focus?.();
      return false;
    }
  } catch {
    if (textarea.parentNode) textarea.parentNode.removeChild(textarea);
    previousFocus?.focus?.();
    return false;
  }
  if (textarea.parentNode) textarea.parentNode.removeChild(textarea);
  previousFocus?.focus?.();
  return true;
}

export async function shareApp(): Promise<AppShareResult> {
  if (!systemShareSupported()) return "unsupported";
  try {
    await navigator.share({
      title: APP_SHARE_TITLE,
      text: APP_SHARE_BODY,
      url: APP_SHARE_URL
    });
    return "shared";
  } catch (reason) {
    const name = reason && typeof reason === "object" && "name" in reason
      ? String(reason.name)
      : "";
    return name === "AbortError" ? "cancelled" : "failed";
  }
}
