import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  COMMUNITY_QR_CACHE_KEY,
  COMMUNITY_QR_CHECK_INTERVAL_MS,
  clearCommunityQrCache,
  formatCommunityQrExpiry,
  peekCommunityQr,
  refreshCommunityQr
} from "./communityQr";

const NOW = 1_700_000_000_000;
const DAY_MS = 24 * 60 * 60 * 1000;
const PNG_BYTES = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);

function jsonResponse(body: unknown, ok = true, status = 200): Response {
  return { ok, status, json: async () => body } as unknown as Response;
}

function imageResponse(bytes: Uint8Array, contentType = "image/png"): Response {
  return {
    ok: true,
    status: 200,
    headers: new Headers({ "content-type": contentType }),
    arrayBuffer: async () => bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)
  } as unknown as Response;
}

function qrPayload(overrides: Record<string, unknown> = {}) {
  return {
    available: true,
    expired: false,
    version: "v1",
    updatedAt: "2026-12-16T00:00:00Z",
    expiresAt: "2026-12-23T00:00:00Z",
    ttlSeconds: 7 * 24 * 3600,
    imageUrl: "/api/community/qr/image?v=v1",
    ...overrides
  };
}

function mockFetch(meta: unknown, image: Response = imageResponse(PNG_BYTES)) {
  return vi.fn(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.endsWith("/api/community/qr")) return jsonResponse(meta);
    if (url.includes("/api/community/qr/image")) return image;
    throw new Error(`unexpected ${url}`);
  });
}

describe("communityQr", () => {
  beforeEach(() => {
    clearCommunityQrCache();
  });

  it("fetches metadata and image, converts to data URL and caches it", async () => {
    const fetcher = mockFetch(qrPayload());
    const first = await refreshCommunityQr({ now: NOW, fetchImpl: fetcher as unknown as typeof fetch });

    expect(fetcher).toHaveBeenCalledTimes(2);
    expect(first.source).toBe("remote");
    expect(first.imageUrl).toMatch(/^data:image\/png;base64,/);
    expect(first.expiresAt).toBe(NOW + 7 * DAY_MS);
    expect(peekCommunityQr(NOW + 1000).imageUrl).toBe(first.imageUrl);

    const second = await refreshCommunityQr({
      now: NOW + 60_000,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(fetcher).toHaveBeenCalledTimes(2);
    expect(second.source).toBe("cache");
    expect(second.imageUrl).toBe(first.imageUrl);
  });

  it("re-checks the server after the daily check interval", async () => {
    const fetcher = mockFetch(qrPayload());
    await refreshCommunityQr({ now: NOW, fetchImpl: fetcher as unknown as typeof fetch });

    const later = NOW + COMMUNITY_QR_CHECK_INTERVAL_MS + 1;
    expect(peekCommunityQr(later).needsRefresh).toBe(true);
    const refreshed = await refreshCommunityQr({
      now: later,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(refreshed.source).toBe("cache");
    expect(refreshed.imageUrl).toMatch(/^data:image\/png;base64,/);
  });

  it("refreshes early when the code is close to expiring", async () => {
    const fetcher = mockFetch(qrPayload({ ttlSeconds: 12 * 3600 }));
    await refreshCommunityQr({ now: NOW, fetchImpl: fetcher as unknown as typeof fetch });

    const peeked = peekCommunityQr(NOW + 1000);
    expect(peeked.imageUrl).toMatch(/^data:image\/png/);
    expect(peeked.needsRefresh).toBe(true);

    await refreshCommunityQr({
      now: NOW + 1000,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(fetcher).toHaveBeenCalledTimes(3);
  });

  it("keeps using a still-valid cache when the network fails", async () => {
    const okFetcher = mockFetch(qrPayload());
    const cached = await refreshCommunityQr({
      now: NOW,
      fetchImpl: okFetcher as unknown as typeof fetch
    });

    const failing = vi.fn(async () => {
      throw new Error("offline");
    });
    const result = await refreshCommunityQr({
      now: NOW + DAY_MS + 1,
      fetchImpl: failing as unknown as typeof fetch
    });
    expect(result.source).toBe("cache");
    expect(result.imageUrl).toBe(cached.imageUrl);
  });

  it("falls back to the bundled image when there is no cache and the request fails", async () => {
    const failing = vi.fn(async () => {
      throw new Error("offline");
    });
    const result = await refreshCommunityQr({
      now: NOW,
      fetchImpl: failing as unknown as typeof fetch
    });
    expect(result).toMatchObject({ imageUrl: null, expiresAt: null, source: "fallback" });
  });

  it("drops an expired cache when refresh fails", async () => {
    localStorage.setItem(
      COMMUNITY_QR_CACHE_KEY,
      JSON.stringify({
        kind: "image",
        version: "old",
        image: "data:image/png;base64,QUJD",
        expiresAt: NOW - 1,
        checkedAt: NOW - 2 * DAY_MS
      })
    );
    const failing = vi.fn(async () => {
      throw new Error("offline");
    });
    const result = await refreshCommunityQr({
      now: NOW,
      fetchImpl: failing as unknown as typeof fetch
    });
    expect(result.source).toBe("fallback");
    expect(result.imageUrl).toBeNull();
  });

  it("treats an unavailable or expired server QR as fallback and negative-caches briefly", async () => {
    const fetcher = mockFetch(
      qrPayload({ available: false, expired: true, ttlSeconds: 0, imageUrl: null })
    );
    const first = await refreshCommunityQr({
      now: NOW,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(first.source).toBe("fallback");
    expect(fetcher).toHaveBeenCalledTimes(1);

    const second = await refreshCommunityQr({
      now: NOW + 60_000,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(second.source).toBe("fallback");
    expect(fetcher).toHaveBeenCalledTimes(1);
  });

  it("revalidates past negative cache and picks up a newly uploaded QR", async () => {
    const missing = mockFetch(qrPayload({ available: false, expired: false, ttlSeconds: 0, imageUrl: null }));
    const first = await refreshCommunityQr({
      now: NOW,
      fetchImpl: missing as unknown as typeof fetch
    });
    expect(first.source).toBe("fallback");

    const available = mockFetch(qrPayload({ version: "v2", imageUrl: "/api/community/qr/image?v=v2" }));
    const refreshed = await refreshCommunityQr({
      now: NOW + 60_000,
      force: true,
      fetchImpl: available as unknown as typeof fetch
    });
    expect(refreshed.source).toBe("remote");
    expect(refreshed.imageUrl).toMatch(/^data:image\/png;base64,/);
    expect(available).toHaveBeenCalledTimes(2);
  });

  it("reuses cached image bytes when forced revalidation sees the same version", async () => {
    const fetcher = mockFetch(qrPayload());
    const first = await refreshCommunityQr({
      now: NOW,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(fetcher).toHaveBeenCalledTimes(2);

    const revalidated = await refreshCommunityQr({
      now: NOW + 60_000,
      force: true,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(fetcher.mock.calls[2][0]).toBe("/api/community/qr");
    expect(revalidated.source).toBe("cache");
    expect(revalidated.imageUrl).toBe(first.imageUrl);
  });

  it("ignores non-image responses", async () => {
    const fetcher = mockFetch(qrPayload(), imageResponse(PNG_BYTES, "text/html"));
    const result = await refreshCommunityQr({
      now: NOW,
      fetchImpl: fetcher as unknown as typeof fetch
    });
    expect(result.source).toBe("fallback");
    expect(localStorage.getItem(COMMUNITY_QR_CACHE_KEY)).toBeNull();
  });

  it("formats the expiry date for display", () => {
    const date = new Date(2026, 11, 23, 12, 0, 0).getTime();
    expect(formatCommunityQrExpiry(date)).toBe("12月23日");
    expect(formatCommunityQrExpiry(null)).toBe("");
  });

  it("uses the public origin for native desktop and Android clients", async () => {
    const scope = window as unknown as Record<string, unknown>;
    scope.__TAURI_INTERNALS__ = {};
    try {
      const fetcher = mockFetch(qrPayload());
      const result = await refreshCommunityQr({
        now: NOW,
        fetchImpl: fetcher as unknown as typeof fetch
      });
      expect(fetcher.mock.calls[0][0]).toBe("https://fund.52310.cn/api/community/qr");
      expect(fetcher.mock.calls[1][0]).toBe("https://fund.52310.cn/api/community/qr/image?v=v1");
      expect(result.source).toBe("remote");
    } finally {
      delete scope.__TAURI_INTERNALS__;
    }
  });
});