type CacheEntry = {
  savedAt: number;
  value?: unknown;
  pending?: Promise<unknown>;
};

const entries = new Map<string, CacheEntry>();

export function clearReadCache(prefix?: string) {
  if (!prefix) {
    entries.clear();
    return;
  }
  for (const key of [...entries.keys()]) {
    if (key.startsWith(prefix)) entries.delete(key);
  }
}

export function peekReadCache<T>(key: string, ttlMs: number): T | undefined {
  const entry = entries.get(key);
  if (entry?.value === undefined || Date.now() - entry.savedAt > ttlMs) return undefined;
  return entry.value as T;
}

export async function readCached<T>(
  key: string,
  ttlMs: number,
  load: () => Promise<T>,
  options?: { force?: boolean }
): Promise<T> {
  const entry = entries.get(key);
  if (!options?.force && peekReadCache<T>(key, ttlMs) !== undefined) {
    return entry?.value as T;
  }
  if (entry?.pending) return entry.pending as Promise<T>;

  const savedAt = entry?.value === undefined ? 0 : entry.savedAt;
  let pending: Promise<T>;
  pending = load()
    .then((value) => {
      entries.set(key, { savedAt: Date.now(), value });
      return value;
    })
    .catch((error) => {
      const current = entries.get(key);
      if (current?.pending === pending) {
        if (current.value === undefined) entries.delete(key);
        else entries.set(key, { savedAt: current.savedAt, value: current.value });
      }
      throw error;
    });
  entries.set(key, { savedAt, value: entry?.value, pending });
  return pending;
}
