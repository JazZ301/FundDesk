export const COMMUNITY_QR_API_BASE = "https://fund.52310.cn";
export const COMMUNITY_QR_CACHE_KEY = "funddesk.community.qr.v1";
export const COMMUNITY_QR_CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;
export const COMMUNITY_QR_REFRESH_MARGIN_MS = 24 * 60 * 60 * 1000;
const NEGATIVE_CACHE_MS = 60 * 60 * 1000;
const META_TIMEOUT_MS = 4000;
const IMAGE_TIMEOUT_MS = 6000;
const MAX_IMAGE_BYTES = 1024 * 1024;

type CachedImage = {
  kind: "image";
  version: string;
  image: string;
  expiresAt: number;
  checkedAt: number;
};

type CachedUnavailable = {
  kind: "unavailable";
  checkedAt: number;
};

type CommunityQrCache = CachedImage | CachedUnavailable;

type CommunityQrPayload = {
  available?: unknown;
  expired?: unknown;
  version?: unknown;
  updatedAt?: unknown;
  expiresAt?: unknown;
  ttlSeconds?: unknown;
  imageUrl?: unknown;
};

export type CommunityQrState = {
  imageUrl: string | null;
  expiresAt: number | null;
  source: "remote" | "cache" | "fallback";
  needsRefresh: boolean;
};

type RefreshOptions = {
  force?: boolean;
  now?: number;
  fetchImpl?: typeof fetch;
};

function isTauriNative(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function apiBase(): string {
  return isTauriNative() ? COMMUNITY_QR_API_BASE : "";
}

function resolveUrl(url: string): string {
  if (/^https?:\/\//i.test(url)) return url;
  const base = apiBase();
  if (!base) return url;
  return `${base}${url.startsWith("/") ? "" : "/"}${url}`;
}

function readCache(): CommunityQrCache | null {
  try {
    const raw = localStorage.getItem(COMMUNITY_QR_CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<CachedImage> & Partial<CachedUnavailable>;
    if (parsed.kind === "image") {
      if (
        typeof parsed.version !== "string"
        || typeof parsed.image !== "string"
        || !parsed.image.startsWith("data:image/")
        || typeof parsed.expiresAt !== "number"
        || !Number.isFinite(parsed.expiresAt)
        || typeof parsed.checkedAt !== "number"
        || !Number.isFinite(parsed.checkedAt)
      ) {
        return null;
      }
      return {
        kind: "image",
        version: parsed.version,
        image: parsed.image,
        expiresAt: parsed.expiresAt,
        checkedAt: parsed.checkedAt
      };
    }
    if (parsed.kind === "unavailable" && typeof parsed.checkedAt === "number" && Number.isFinite(parsed.checkedAt)) {
      return { kind: "unavailable", checkedAt: parsed.checkedAt };
    }
    return null;
  } catch {
    return null;
  }
}

function writeCache(cache: CommunityQrCache): void {
  try {
    localStorage.setItem(COMMUNITY_QR_CACHE_KEY, JSON.stringify(cache));
  } catch {
    // 缓存写入失败（例如存储空间不足）不影响本次展示。
  }
}

export function clearCommunityQrCache(): void {
  try {
    localStorage.removeItem(COMMUNITY_QR_CACHE_KEY);
  } catch {
    // 忽略无法访问本地存储的情况。
  }
}

function fallbackState(needsRefresh: boolean): CommunityQrState {
  return { imageUrl: null, expiresAt: null, source: "fallback", needsRefresh };
}

export function peekCommunityQr(now = Date.now()): CommunityQrState {
  const cached = readCache();
  if (cached?.kind === "image") {
    if (now < cached.expiresAt) {
      const nearExpiry = now >= cached.expiresAt - COMMUNITY_QR_REFRESH_MARGIN_MS;
      const stale = now - cached.checkedAt >= COMMUNITY_QR_CHECK_INTERVAL_MS;
      return {
        imageUrl: cached.image,
        expiresAt: cached.expiresAt,
        source: "cache",
        needsRefresh: nearExpiry || stale
      };
    }
    return fallbackState(true);
  }
  if (cached?.kind === "unavailable" && now - cached.checkedAt < NEGATIVE_CACHE_MS) {
    return fallbackState(false);
  }
  return fallbackState(true);
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunkSize = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunkSize));
  }
  return btoa(binary);
}

async function fetchWithTimeout(
  fetcher: typeof fetch,
  input: string,
  init: RequestInit,
  timeoutMs: number
): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetcher(input, { ...init, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

async function runRefresh(options: RefreshOptions): Promise<CommunityQrState> {
  const now = options.now ?? Date.now();
  const fetcher = options.fetchImpl ?? fetch;
  const cached = readCache();
  if (!options.force) {
    if (cached?.kind === "image") {
      const fresh = now < cached.expiresAt - COMMUNITY_QR_REFRESH_MARGIN_MS
        && now - cached.checkedAt < COMMUNITY_QR_CHECK_INTERVAL_MS;
      if (fresh) {
        return {
          imageUrl: cached.image,
          expiresAt: cached.expiresAt,
          source: "cache",
          needsRefresh: false
        };
      }
    } else if (cached?.kind === "unavailable" && now - cached.checkedAt < NEGATIVE_CACHE_MS) {
      return fallbackState(false);
    }
  }
  try {
    const base = apiBase();
    const response = await fetchWithTimeout(
      fetcher,
      `${base}/api/community/qr`,
      { method: "GET", cache: "no-store" },
      META_TIMEOUT_MS
    );
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const payload = (await response.json()) as CommunityQrPayload;
    if (typeof payload?.available !== "boolean") throw new Error("invalid payload");
    const ttlSeconds = typeof payload.ttlSeconds === "number" && Number.isFinite(payload.ttlSeconds)
      ? payload.ttlSeconds
      : 0;
    if (!payload.available || typeof payload.imageUrl !== "string" || !payload.imageUrl || ttlSeconds <= 0) {
      writeCache({ kind: "unavailable", checkedAt: now });
      return fallbackState(false);
    }
    const version = typeof payload.version === "string" ? payload.version : "";
    if (cached?.kind === "image" && version && cached.version === version) {
      const expiresAt = now + Math.round(ttlSeconds * 1000);
      writeCache({
        kind: "image",
        version,
        image: cached.image,
        expiresAt,
        checkedAt: now
      });
      return { imageUrl: cached.image, expiresAt, source: "cache", needsRefresh: false };
    }
    const imageResponse = await fetchWithTimeout(
      fetcher,
      resolveUrl(payload.imageUrl),
      { method: "GET" },
      IMAGE_TIMEOUT_MS
    );
    if (!imageResponse.ok) throw new Error(`HTTP ${imageResponse.status}`);
    const contentType = (imageResponse.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
    if (!contentType.startsWith("image/")) throw new Error("invalid image content type");
    const buffer = await imageResponse.arrayBuffer();
    if (buffer.byteLength === 0 || buffer.byteLength > MAX_IMAGE_BYTES) {
      throw new Error("invalid image size");
    }
    const image = `data:${contentType};base64,${bytesToBase64(new Uint8Array(buffer))}`;
    const expiresAt = now + Math.round(ttlSeconds * 1000);
    writeCache({
      kind: "image",
      version,
      image,
      expiresAt,
      checkedAt: now
    });
    return { imageUrl: image, expiresAt, source: "remote", needsRefresh: false };
  } catch {
    if (cached?.kind === "image" && now < cached.expiresAt) {
      return {
        imageUrl: cached.image,
        expiresAt: cached.expiresAt,
        source: "cache",
        needsRefresh: false
      };
    }
    return fallbackState(false);
  }
}

let inflight: Promise<CommunityQrState> | null = null;

export function refreshCommunityQr(options: RefreshOptions = {}): Promise<CommunityQrState> {
  if (!options.fetchImpl && inflight) return inflight;
  const task = runRefresh(options).finally(() => {
    if (inflight === task) inflight = null;
  });
  if (!options.fetchImpl) inflight = task;
  return task;
}

export function formatCommunityQrExpiry(expiresAt: number | null): string {
  if (!expiresAt || !Number.isFinite(expiresAt)) return "";
  const date = new Date(expiresAt);
  return `${date.getMonth() + 1}月${date.getDate()}日`;
}