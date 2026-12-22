import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { cloudApi, isNative, type CloudAutoSyncConflict, type CloudAutoSyncView } from "./api";

export type AutoSyncReason = "startup" | "timer" | "event" | "login" | "manual";

export type AutoSyncUiStatus =
  | "unknown"
  | "checking"
  | "notLoggedIn"
  | "idle"
  | "upToDate"
  | "pulled"
  | "pushed"
  | "conflict"
  | "reauth"
  | "disabled"
  | "error";

export type AutoSyncUiState = {
  status: AutoSyncUiStatus;
  message: string | null;
  syncedAt: string | null;
  lastAutoDate: string | null;
  lastAutoAt: number | null;
  /** 晚间纠错窗口（22:00+错峰）已完成校验的日期；白天同步过也会在晚间再条件检查一次。 */
  lastEveningDate: string | null;
  failureCount: number;
  failDate: string | null;
  nextRetryAt: number | null;
  userId: number | null;
  boardVersion: number | null;
  sipRevision: number | null;
  conflict: CloudAutoSyncConflict | null;
  running: boolean;
  updated: boolean;
};

const STORAGE_KEY = "funddesk.cloudAutoSync.ui.v2";
export const AUTO_SYNC_START_MINUTE = 22 * 60;
export const AUTO_SYNC_WINDOW_MINUTES = 90;
export const AUTO_SYNC_EVENT_GAP_MS = 8 * 60 * 60 * 1000;
export const AUTO_SYNC_MAX_DAILY_FAILURES = 3;
const BACKOFF_MS = [15 * 60 * 1000, 60 * 60 * 1000, 4 * 60 * 60 * 1000];
const VALID_STATUSES: AutoSyncUiStatus[] = [
  "unknown",
  "checking",
  "notLoggedIn",
  "idle",
  "upToDate",
  "pulled",
  "pushed",
  "conflict",
  "reauth",
  "disabled",
  "error"
];

export function defaultAutoSyncState(): AutoSyncUiState {
  return {
    status: "unknown",
    message: null,
    syncedAt: null,
    lastAutoDate: null,
    lastAutoAt: null,
    lastEveningDate: null,
    failureCount: 0,
    failDate: null,
    nextRetryAt: null,
    userId: null,
    boardVersion: null,
    sipRevision: null,
    conflict: null,
    running: false,
    updated: false
  };
}

function readPersisted(): AutoSyncUiState {
  const base = defaultAutoSyncState();
  try {
    if (typeof window === "undefined") return base;
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return base;
    const parsed = JSON.parse(raw) as Partial<AutoSyncUiState> | null;
    if (!parsed || typeof parsed !== "object") return base;
    const status = typeof parsed.status === "string" && VALID_STATUSES.includes(parsed.status as AutoSyncUiStatus)
      ? parsed.status as AutoSyncUiStatus
      : "unknown";
    return {
      ...base,
      ...parsed,
      status: status === "checking" ? "unknown" : status,
      running: false,
      updated: Boolean(parsed.updated),
      conflict: parsed.conflict && typeof parsed.conflict === "object" ? parsed.conflict : null
    };
  } catch {
    return base;
  }
}

function persist(state: AutoSyncUiState) {
  try {
    if (typeof window !== "undefined") {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    }
  } catch {
    // localStorage may be unavailable in restricted webviews; in-memory state still works.
  }
}

let snapshot: AutoSyncUiState = readPersisted();
const subscribers = new Set<() => void>();

function publish(next: AutoSyncUiState) {
  snapshot = next;
  persist(next);
  subscribers.forEach((listener) => listener());
}

export function subscribeAutoSync(listener: () => void): () => void {
  subscribers.add(listener);
  return () => {
    subscribers.delete(listener);
  };
}

export function getAutoSyncSnapshot(): AutoSyncUiState {
  return snapshot;
}

export function useAutoSyncState(): AutoSyncUiState {
  return useSyncExternalStore(subscribeAutoSync, getAutoSyncSnapshot, getAutoSyncSnapshot);
}

export function localDateKey(now: number): string {
  const date = new Date(now);
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

export function autoSyncSlotMinute(userId: number | null): number {
  if (userId == null || !Number.isFinite(userId)) return 30;
  return (Math.imul(Math.trunc(userId), 2654435761) >>> 0) % AUTO_SYNC_WINDOW_MINUTES;
}

export function autoSyncEveningWindow(
  userId: number | null,
  now: number
): { start: number; end: number } {
  const date = new Date(now);
  const startOfDay = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const start = startOfDay + (AUTO_SYNC_START_MINUTE + autoSyncSlotMinute(userId)) * 60 * 1000;
  return { start, end: startOfDay + 24 * 60 * 60 * 1000 };
}

export function inAutoSyncEveningWindow(userId: number | null, now: number): boolean {
  const { start, end } = autoSyncEveningWindow(userId, now);
  return now >= start && now < end;
}

export function canRunAutoSync(state: AutoSyncUiState, now: number, reason: AutoSyncReason): boolean {
  if (state.running) return false;
  if (reason === "manual" || reason === "login") return true;
  if (state.status === "reauth" || state.status === "disabled") return false;
  const today = localDateKey(now);
  if (state.failDate === today) {
    if (state.failureCount >= AUTO_SYNC_MAX_DAILY_FAILURES) return false;
    if (state.nextRetryAt != null && now < state.nextRetryAt) return false;
  } else if (state.nextRetryAt != null && now < state.nextRetryAt) {
    return false;
  }
  if (reason === "timer") {
    const { start, end } = autoSyncEveningWindow(state.userId, now);
    if (now < start || now >= end) return false;
    if (state.lastAutoDate === today) {
      // 白天已自动同步过（例如早间启动补同步）：晚间窗口仍补一次条件校验，
      // 让傍晚才入账的定投份额能及时反映到本机；晚间已校验过则不再重复请求。
      if (state.lastAutoAt == null || state.lastAutoAt >= start) return false;
      return state.lastEveningDate !== today;
    }
    return true;
  }
  if (state.lastAutoDate === today) return false;
  if (state.lastAutoAt == null) return true;
  return now - state.lastAutoAt >= AUTO_SYNC_EVENT_GAP_MS;
}

type ParsedError = { message: string; retryAfter: number | null };

function parseError(reason: unknown): ParsedError {
  if (reason && typeof reason === "object") {
    const record = reason as { message?: unknown; retryAfter?: unknown };
    const message = typeof record.message === "string" && record.message.trim()
      ? record.message.trim()
      : "自动同步失败，请稍后重试。";
    const retryAfter = typeof record.retryAfter === "number" && Number.isFinite(record.retryAfter) && record.retryAfter > 0
      ? record.retryAfter
      : null;
    return { message, retryAfter };
  }
  if (typeof reason === "string" && reason.trim()) {
    return { message: reason.trim(), retryAfter: null };
  }
  return { message: "自动同步失败，请稍后重试。", retryAfter: null };
}

function applyResult(result: CloudAutoSyncView) {
  const now = Date.now();
  const today = localDateKey(now);
  const userId = result.userId ?? snapshot.userId;
  const lastEveningDate = inAutoSyncEveningWindow(userId, now) ? today : snapshot.lastEveningDate;
  const base: AutoSyncUiState = {
    ...snapshot,
    running: false,
    message: result.message ?? null,
    syncedAt: result.syncedAt ?? snapshot.syncedAt,
    userId,
    boardVersion: result.boardVersion ?? snapshot.boardVersion,
    sipRevision: result.sipRevision ?? snapshot.sipRevision,
    updated: Boolean(result.updated)
  };
  switch (result.status) {
    case "notLoggedIn":
      publish({ ...base, status: "notLoggedIn", conflict: null });
      break;
    case "reauth":
      publish({ ...base, status: "reauth", conflict: null });
      break;
    case "disabled":
      publish({ ...base, status: "disabled", conflict: null });
      break;
    case "conflict":
      publish({
        ...base,
        status: "conflict",
        conflict: result.conflict ?? null,
        lastAutoDate: today,
        lastAutoAt: now,
        lastEveningDate,
        failureCount: 0,
        failDate: null,
        nextRetryAt: null
      });
      break;
    case "upToDate":
    case "pulled":
    case "pushed":
    case "idle":
      publish({
        ...base,
        status: result.status,
        conflict: null,
        message: result.status === "idle" ? base.message : null,
        lastAutoDate: result.status === "idle" ? snapshot.lastAutoDate : today,
        lastAutoAt: result.status === "idle" ? snapshot.lastAutoAt : now,
        lastEveningDate: result.status === "idle" ? snapshot.lastEveningDate : lastEveningDate,
        failureCount: 0,
        failDate: null,
        nextRetryAt: null
      });
      break;
  }
}

function applyError(reason: unknown) {
  const parsed = parseError(reason);
  const now = Date.now();
  const today = localDateKey(now);
  const failureCount = snapshot.failDate === today ? snapshot.failureCount + 1 : 1;
  const backoff = parsed.retryAfter != null
    ? parsed.retryAfter * 1000
    : BACKOFF_MS[Math.min(failureCount - 1, BACKOFF_MS.length - 1)];
  publish({
    ...snapshot,
    running: false,
    status: "error",
    message: parsed.message,
    conflict: null,
    failureCount,
    failDate: today,
    nextRetryAt: now + backoff,
    updated: false
  });
}

let inFlight: Promise<CloudAutoSyncView | null> | null = null;

export function runAutoSync(reason: AutoSyncReason = "manual"): Promise<CloudAutoSyncView | null> {
  if (!isNative) return Promise.resolve(null);
  if (inFlight) return inFlight;
  if (!canRunAutoSync(snapshot, Date.now(), reason)) return Promise.resolve(null);
  publish({ ...snapshot, running: true, status: "checking", message: null, updated: false });
  inFlight = cloudApi.autoSync()
    .then((result) => {
      applyResult(result);
      return result;
    })
    .catch((reason) => {
      applyError(reason);
      return null;
    })
    .finally(() => {
      inFlight = null;
    });
  return inFlight;
}

export function resolveAutoSyncConflict(keep: "cloud" | "local"): Promise<CloudAutoSyncView | null> {
  if (!isNative || inFlight) return Promise.resolve(null);
  publish({ ...snapshot, running: true, status: "checking", message: null, updated: false });
  inFlight = cloudApi.resolveAutoSyncConflict(keep)
    .then((result) => {
      applyResult(result);
      return result;
    })
    .catch((reason) => {
      applyError(reason);
      return null;
    })
    .finally(() => {
      inFlight = null;
    });
  return inFlight;
}

function applyInitialStatus(result: CloudAutoSyncView) {
  if (snapshot.status === "conflict" || snapshot.running) return;
  publish({
    ...snapshot,
    status: result.status,
    message: result.message ?? snapshot.message,
    syncedAt: result.syncedAt ?? snapshot.syncedAt,
    userId: result.userId ?? snapshot.userId,
    boardVersion: result.boardVersion ?? snapshot.boardVersion,
    sipRevision: result.sipRevision ?? snapshot.sipRevision,
    conflict: null
  });
}

function applyBackendEvent(result: CloudAutoSyncView) {
  if (snapshot.running) return;
  if (result.status === "conflict") return;
  applyResult(result);
}

export function startCloudAutoSyncScheduler(): () => void {
  if (!isNative) return () => {};
  let stopped = false;
  let lastFocusCheck = 0;
  const trigger = (reason: AutoSyncReason) => {
    if (!stopped) void runAutoSync(reason);
  };
  const startupTimer = window.setTimeout(() => trigger("startup"), 6000);
  const timer = window.setInterval(() => trigger("timer"), 60_000);
  const onOnline = () => trigger("event");
  const onVisible = () => {
    if (document.visibilityState === "visible") trigger("event");
  };
  const onFocus = () => {
    const now = Date.now();
    if (now - lastFocusCheck < 5 * 60 * 1000) return;
    lastFocusCheck = now;
    trigger("event");
  };
  const onAutoSyncNow = () => trigger("login");
  window.addEventListener("online", onOnline);
  document.addEventListener("visibilitychange", onVisible);
  window.addEventListener("focus", onFocus);
  window.addEventListener("funddesk:cloud-auto-sync-now", onAutoSyncNow);
  let unlisten: (() => void) | null = null;
  void listen<CloudAutoSyncView>("cloud://auto-sync", (event) => {
    if (!stopped) applyBackendEvent(event.payload);
  })
    .then((off) => {
      if (stopped) off();
      else unlisten = off;
    })
    .catch(() => {});
  void cloudApi.autoSyncStatus()
    .then((result) => {
      if (!stopped) applyInitialStatus(result);
    })
    .catch(() => {});
  return () => {
    stopped = true;
    window.clearTimeout(startupTimer);
    window.clearInterval(timer);
    window.removeEventListener("online", onOnline);
    document.removeEventListener("visibilitychange", onVisible);
    window.removeEventListener("focus", onFocus);
    window.removeEventListener("funddesk:cloud-auto-sync-now", onAutoSyncNow);
    unlisten?.();
  };
}
