import { api, type FrontendLogEntry } from "./api";

const MAX_PENDING = 20;
const FLUSH_DELAY_MS = 500;

const pending: FrontendLogEntry[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;
let flushing = false;
let installed = false;

function clip(value: string, limit: number): string {
  return value.length > limit ? `${value.slice(0, limit)}…` : value;
}

function scheduleFlush(delay = FLUSH_DELAY_MS) {
  if (timer !== null) return;
  timer = setTimeout(() => {
    timer = null;
    void flush();
  }, delay);
}

function enqueue(entry: FrontendLogEntry) {
  pending.push(entry);
  if (pending.length > MAX_PENDING) pending.splice(0, pending.length - MAX_PENDING);
  scheduleFlush();
}

export function describeError(reason: unknown): { message: string; detail: string } {
  if (reason instanceof Error) {
    return {
      message: reason.message || reason.name,
      detail: reason.stack || `${reason.name}: ${reason.message}`
    };
  }
  if (typeof reason === "string") return { message: reason, detail: reason };
  try {
    return { message: String(reason), detail: JSON.stringify(reason) };
  } catch {
    return { message: String(reason), detail: "" };
  }
}

/// 记录前端异常到后端 frontend.log，便于重启后仍能定位黑屏等问题。
export function reportFrontendError(source: string, reason: unknown, extra = "") {
  const { message, detail } = describeError(reason);
  try {
    console.error(`[funddesk:${source}]`, message, detail);
  } catch {
    // 忽略控制台异常
  }
  enqueue({
    level: "error",
    source,
    message: clip(message, 500),
    detail: clip(extra ? `${detail}\n${extra}` : detail, 4000)
  });
}

export function reportFrontendMessage(source: string, message: string, detail = "") {
  enqueue({
    level: "info",
    source,
    message: clip(message, 500),
    detail: clip(detail, 4000)
  });
}

async function flush() {
  if (flushing || pending.length === 0) return;
  flushing = true;
  const batch = pending.splice(0, pending.length);
  try {
    const context = typeof navigator === "undefined" ? "" : navigator.userAgent;
    const stamp = new Date().toISOString();
    await api.logFrontend(
      batch.map((entry) => ({
        ...entry,
        detail: clip(`${entry.detail ?? ""}\n@ ${stamp} ${context}`.trim(), 4000)
      }))
    );
  } catch {
    // 日志是旁路能力，失败不能影响页面本身，也不能递归报错。
  } finally {
    flushing = false;
    if (pending.length > 0) scheduleFlush(1000);
  }
}

export function installGlobalErrorLogging() {
  if (installed || typeof window === "undefined") return;
  installed = true;

  window.addEventListener(
    "error",
    (event) => {
      const error = (event as ErrorEvent).error;
      const location = `${event.filename ?? ""}:${event.lineno ?? 0}:${event.colno ?? 0}`;
      if (error !== undefined && error !== null) {
        reportFrontendError("window.error", error, location);
      } else if (event.message) {
        enqueue({
          level: "error",
          source: "window.error",
          message: clip(event.message, 500),
          detail: clip(location, 4000)
        });
      }
    },
    true
  );

  window.addEventListener("unhandledrejection", (event) => {
    reportFrontendError("unhandledrejection", (event as PromiseRejectionEvent).reason);
  });
}