import type { BoardView, IndexQuote, IndexRefresh } from "../api";
import { clearReadCache } from "./readCache";

const CACHE_PREFIX = "funddesk.mobile.cache.v2:";
const DRAFT_PREFIX = "funddesk.mobile.draft.v1:";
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
    for (let index = localStorage.length - 1; index >= 0; index -= 1) {
      const key = localStorage.key(index);
      if (key?.startsWith(CACHE_PREFIX)) {
        localStorage.removeItem(key);
      }
    }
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
