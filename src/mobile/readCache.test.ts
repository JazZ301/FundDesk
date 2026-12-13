import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { clearReadCache, peekReadCache, readCached } from "./readCache";

describe("mobile read cache", () => {
  beforeEach(() => {
    clearReadCache();
    vi.useFakeTimers();
    vi.setSystemTime(1_000);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("reuses a value until its ttl expires", async () => {
    const load = vi.fn(async () => "first");
    expect(await readCached("test:ttl", 1_000, load)).toBe("first");
    expect(await readCached("test:ttl", 1_000, load)).toBe("first");
    expect(load).toHaveBeenCalledTimes(1);
    expect(peekReadCache("test:ttl", 1_000)).toBe("first");

    vi.setSystemTime(2_001);
    load.mockResolvedValueOnce("second");
    expect(await readCached("test:ttl", 1_000, load)).toBe("second");
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("bypasses the cache when forced", async () => {
    const load = vi.fn(async () => "first");
    await readCached("test:force", 60_000, load);
    load.mockResolvedValueOnce("second");
    expect(await readCached("test:force", 60_000, load, { force: true })).toBe("second");
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("shares one in-flight request", async () => {
    let resolve: (value: string) => void = () => undefined;
    const load = vi.fn(() => new Promise<string>((done) => { resolve = done; }));
    const first = readCached("test:pending", 60_000, load);
    const second = readCached("test:pending", 60_000, load);
    expect(load).toHaveBeenCalledTimes(1);
    resolve("shared");
    await expect(first).resolves.toBe("shared");
    await expect(second).resolves.toBe("shared");
  });

  it("keeps a stale value available after a failed refresh", async () => {
    await readCached("test:stale", 1_000, async () => "cached");
    vi.setSystemTime(2_001);
    await expect(
      readCached("test:stale", 1_000, async () => {
        throw new Error("offline");
      })
    ).rejects.toThrow("offline");
    expect(peekReadCache("test:stale", 5_000)).toBe("cached");
  });
});
