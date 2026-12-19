import type { AuthPayload, BoardView, IndexQuote, IndexRefresh } from "../api";
import { MOBILE_STORED_SESSION_KEY } from "../shared/storageKeys";
import { clearReadCache } from "./readCache";
import { SIP_CACHE_PREFIX } from "./sipCache";

const CACHE_PREFIX = "funddesk.mobile.cache.v2:";
const DRAFT_PREFIX = "funddesk.mobile.draft.v1:";
const SESSION_KEY = MOBILE_STORED_SESSION_KEY;
const LEGACY_USER_KEY = "funddesk.mobile.user.v1";

export const DRAFT_CLEARED_EVENT = "funddesk:draft-cleared";

export type MobileCacheSnapshot = {
  savedAt: number;
  syncedAt: number;
  version: number;
  board: BoardView;
  indices: IndexRefresh | null;
  asianIndices: IndexQuote[];
};

function validAsianIndex(value: unknown): value is IndexQuote {
  if (!value || typeof value !== "object") return false;
  const quote = value as Partial<IndexQuote>;
  return typeof quote.index === "string"
    && Number.isFinite(quote.value)
    && Number.isFinite(quote.change)
    && Number.isFinite(quote.rate)
    && typeof quote.timestamp === "string"
    && quote.timestamp.length > 0;
}

export type MobileDraft = {
  userId: number;
  savedAt: number;
  version: number;
  funds: number;
  text: string;
};

export function cacheScope(userId?: number | null): string {
  return userId ? `u:${userId}` : "local";
}

function cacheKey(scope: string): string {
  return `${CACHE_PREFIX}${scope}`;
}

function draftKey(userId: number): string {
  return `${DRAFT_PREFIX}${userId}`;
}

export function readMobileCache(scope: string): MobileCacheSnapshot | null {
  try {
    const raw = localStorage.getItem(cacheKey(scope));
    if (!raw) return null;
    const snapshot = JSON.parse(raw) as MobileCacheSnapshot;
    if (
      !snapshot
      || typeof snapshot.savedAt !== "number"
      || !snapshot.board
      || !Array.isArray(snapshot.board.rows)
    ) {
      return null;
    }
    if (snapshot.board.dataDir) {
      snapshot.board = { ...snapshot.board, dataDir: "" };
      try {
        localStorage.setItem(cacheKey(scope), JSON.stringify(snapshot));
      } catch {
        // 旧缓存清理失败时仍返回去掉路径的内存副本。
      }
    }
    snapshot.asianIndices = Array.isArray(snapshot.asianIndices)
      ? snapshot.asianIndices.filter(validAsianIndex)
      : [];
    return snapshot;
  } catch {
    return null;
  }
}

export function writeMobileCache(
  scope: string,
  board: BoardView,
  indices: IndexRefresh | null,
  syncedAt?: number,
  version?: number,
  asianIndices?: IndexQuote[]
) {
  try {
    const previous = readMobileCache(scope);
    const nextIndices = indices && (indices.quotes.length > 0 || indices.checkedAt)
      ? indices
      : previous?.indices ?? null;
    const nextAsian = Array.isArray(asianIndices) && asianIndices.length > 0
      ? asianIndices.filter(validAsianIndex)
      : previous?.asianIndices ?? [];
    const snapshot: MobileCacheSnapshot = {
      savedAt: Date.now(),
      syncedAt: syncedAt ?? previous?.syncedAt ?? 0,
      version: version ?? previous?.version ?? 0,
      board: { ...board, dataDir: "" },
      indices: nextIndices,
      asianIndices: nextAsian
    };
    localStorage.setItem(cacheKey(scope), JSON.stringify(snapshot));
  } catch {
    // 手机存储已满或被系统清理时，缓存只作为加速层，失败不影响正常使用。
  }
}

export function clearMobileCache(scope: string) {
  try {
    localStorage.removeItem(cacheKey(scope));
    clearReadCache();
  } catch {
    // ignore
  }
}

export function clearAllMobileCaches() {
  try {
    clearReadCache();
    localStorage.removeItem(SESSION_KEY);
    for (let index = localStorage.length - 1; index >= 0; index -= 1) {
      const key = localStorage.key(index);
      if (key?.startsWith(CACHE_PREFIX) || key?.startsWith(SIP_CACHE_PREFIX)) {
        localStorage.removeItem(key);
      }
    }
  } catch {
    // ignore
  }
}

function validStoredSession(value: unknown): value is AuthPayload {
  if (!value || typeof value !== "object") return false;
  const payload = value as Partial<AuthPayload>;
  const user = payload.user as Partial<AuthPayload["user"]> | undefined;
  const sync = payload.sync as Partial<AuthPayload["sync"]> | undefined;
  return Boolean(
    user
    && typeof user === "object"
    && typeof user.id === "number"
    && Number.isFinite(user.id)
    && typeof user.phoneMasked === "string"
    && sync
    && typeof sync === "object"
    && typeof sync.version === "number"
    && Number.isFinite(sync.version)
    && typeof sync.dirty === "boolean"
  );
}

/// 仅保存渲染所需的账号摘要（不含令牌，令牌仍在 HttpOnly Cookie 中），
/// 用于启动时先展示上次的看板和状态，再后台向服务端校验会话。
export function readStoredSession(): AuthPayload | null {
  try {
    const raw = localStorage.getItem(SESSION_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as unknown;
    return validStoredSession(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

export function writeStoredSession(payload: AuthPayload) {
  try {
    localStorage.setItem(SESSION_KEY, JSON.stringify({
      user: payload.user,
      sync: payload.sync,
      mustChangePassword: Boolean(payload.mustChangePassword)
    }));
  } catch {
    // 隐私模式或存储已满时忽略，下次仍以服务端校验结果为准。
  }
}

export function readDraft(userId: number): MobileDraft | null {
  try {
    const raw = localStorage.getItem(draftKey(userId));
    if (!raw) return null;
    const draft = JSON.parse(raw) as MobileDraft;
    if (!draft || draft.userId !== userId || typeof draft.text !== "string") {
      return null;
    }
    return draft;
  } catch {
    return null;
  }
}

export function writeDraft(draft: MobileDraft) {
  try {
    localStorage.setItem(draftKey(draft.userId), JSON.stringify(draft));
  } catch {
    // 草稿保存失败时提示用户尽快同步；不阻塞当前操作。
  }
}

export function clearDraft(userId: number) {
  try {
    localStorage.removeItem(draftKey(userId));
    if (typeof window !== "undefined") {
      window.dispatchEvent(new Event(DRAFT_CLEARED_EVENT));
    }
  } catch {
    // ignore
  }
}

try {
  localStorage.removeItem("funddesk.mobile.cache.v1");
  localStorage.removeItem(LEGACY_USER_KEY);
} catch {
  // ignore
}
