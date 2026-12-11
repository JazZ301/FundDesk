import type { BoardView, IndexRefresh } from "../api";

const CACHE_KEY = "funddesk.mobile.cache.v1";

export type MobileCacheSnapshot = {
  savedAt: number;
  syncedAt: number;
  board: BoardView;
  indices: IndexRefresh | null;
};

export function readMobileCache(): MobileCacheSnapshot | null {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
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
  board: BoardView,
  indices: IndexRefresh | null,
  syncedAt?: number
) {
  try {
    const previous = readMobileCache();
    const nextIndices = indices && (indices.quotes.length > 0 || indices.checkedAt)
      ? indices
      : previous?.indices ?? null;
    const snapshot: MobileCacheSnapshot = {
      savedAt: Date.now(),
      syncedAt: syncedAt ?? previous?.syncedAt ?? 0,
      board,
      indices: nextIndices
    };
    localStorage.setItem(CACHE_KEY, JSON.stringify(snapshot));
  } catch {
    // 手机存储已满或被系统清理时，缓存只作为加速层，失败不影响正常使用。
  }
}
