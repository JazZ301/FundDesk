import type { AuthUser, BoardView, IndexRefresh } from "../api";

const CACHE_PREFIX = "funddesk.mobile.cache.v2:";
const DRAFT_PREFIX = "funddesk.mobile.draft.v1:";
const USER_KEY = "funddesk.mobile.user.v1";

export type MobileCacheSnapshot = {
  savedAt: number;
  syncedAt: number;
  version: number;
  board: BoardView;
  indices: IndexRefresh | null;
};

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
  version?: number
) {
  try {
    const previous = readMobileCache(scope);
    const nextIndices = indices && (indices.quotes.length > 0 || indices.checkedAt)
      ? indices
      : previous?.indices ?? null;
    const snapshot: MobileCacheSnapshot = {
      savedAt: Date.now(),
      syncedAt: syncedAt ?? previous?.syncedAt ?? 0,
      version: version ?? previous?.version ?? 0,
      board,
      indices: nextIndices
    };
    localStorage.setItem(cacheKey(scope), JSON.stringify(snapshot));
  } catch {
    // 手机存储已满或被系统清理时，缓存只作为加速层，失败不影响正常使用。
  }
}

export function clearMobileCache(scope: string) {
  try {
    localStorage.removeItem(cacheKey(scope));
  } catch {
    // ignore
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
  } catch {
    // ignore
  }
}

export function readCachedUser(): AuthUser | null {
  try {
    const raw = localStorage.getItem(USER_KEY);
    return raw ? (JSON.parse(raw) as AuthUser) : null;
  } catch {
    return null;
  }
}

export function writeCachedUser(user: AuthUser | null) {
  try {
    if (user) localStorage.setItem(USER_KEY, JSON.stringify(user));
    else localStorage.removeItem(USER_KEY);
  } catch {
    // ignore
  }
}

try {
  localStorage.removeItem("funddesk.mobile.cache.v1");
} catch {
  // ignore
}
