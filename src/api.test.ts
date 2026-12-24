import { afterEach, describe, expect, it, vi } from "vitest";
import {
  authApi,
  chinaTodayText,
  formatChinaDateTime,
  formatChinaTime,
  formatFetchTime,
  formatInputDecimal,
  formatMoney,
  formatSigned,
  sipApi
} from "./api";

describe("money formatting", () => {
  it("groups integer digits without changing precision", () => {
    expect(formatMoney(1234567.8)).toBe("1,234,567.80");
    expect(formatMoney(999)).toBe("999.00");
    expect(formatMoney(-1234.5)).toBe("-1,234.50");
    expect(formatMoney(1234.5, 0)).toBe("1,235");
  });

  it("groups signed values after the sign", () => {
    expect(formatSigned(1234567.8)).toBe("+1,234,567.80");
    expect(formatSigned(-1234567.8)).toBe("−1,234,567.80");
  });

  it("formats holding inputs without binary float noise", () => {
    expect(formatInputDecimal(8111.360000000001)).toBe("8111.36");
    expect(formatInputDecimal(1.8579000000000001)).toBe("1.8579");
    expect(formatInputDecimal(100)).toBe("100");
    expect(formatInputDecimal(0.0000001)).toBe("0.0000001");
    expect(formatInputDecimal(49770.79892648397, 2)).toBe("49770.8");
    expect(formatInputDecimal(1.000421955724421, 4)).toBe("1.0004");
    expect(formatInputDecimal(0)).toBe("0");
    expect(formatInputDecimal(null)).toBe("");
    expect(formatInputDecimal(undefined)).toBe("");
    expect(formatInputDecimal(Number.NaN)).toBe("");
  });
});

describe("request timeout", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("aborts a hanging session check after the timeout", async () => {
    vi.useFakeTimers();
    vi.spyOn(globalThis, "fetch").mockImplementation((_input, init) => {
      return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener("abort", () => {
          reject(new DOMException("Aborted", "AbortError"));
        });
      });
    });

    const pending = authApi.me();
    const assertion = expect(pending).rejects.toThrow("请求超时，请稍后重试");
    await vi.advanceTimersByTimeAsync(10_000);
    await assertion;
  });
});

describe("SIP API requests", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("uses authenticated same-origin GET requests with device headers", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => JSON.stringify({
        buildEnabled: true,
        entryEnabled: true,
        existingAccess: true
      })
    } as Response);

    await sipApi.capability();

    const [url, init] = fetchSpy.mock.calls[0];
    expect(url).toBe("/api/sip/capability");
    expect(init).toMatchObject({
      credentials: "same-origin",
      cache: "no-store"
    });
    const headers = init?.headers as Record<string, string>;
    expect(headers["X-Requested-With"]).toBe("FundDesk");
    expect(headers["X-Device-Id"]).toBeTruthy();
    expect(init?.method).toBeUndefined();
  });

  it("encodes plan ids for the frozen detail route", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => "{}"
    } as Response);

    await sipApi.plan("sp_a/b");

    expect(fetchSpy.mock.calls[0][0]).toBe("/api/sip/plans/sp_a%2Fb");
  });

  it("reads batch pages and batch details through the frozen GET routes", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async () => ({
      ok: true,
      status: 200,
      text: async () => "{}"
    } as Response));

    await sipApi.batches("sp_a/b", { limit: 20 });
    await sipApi.batches("sp_a/b", { limit: 20, before: "2026-11-18" });
    await sipApi.batch("sp_a/b", "2026-12-18");

    expect(fetchSpy.mock.calls[0][0]).toBe("/api/sip/plans/sp_a%2Fb/batches?limit=20");
    expect(fetchSpy.mock.calls[1][0]).toBe(
      "/api/sip/plans/sp_a%2Fb/batches?limit=20&before=2026-11-18"
    );
    expect(fetchSpy.mock.calls[2][0]).toBe(
      "/api/sip/plans/sp_a%2Fb/batches/2026-12-18"
    );
    for (const [, init] of fetchSpy.mock.calls) {
      expect(init).toMatchObject({ credentials: "same-origin", cache: "no-store" });
      expect(init?.method).toBeUndefined();
      expect((init?.headers as Record<string, string>)["X-Requested-With"]).toBe("FundDesk");
    }
  });

  it("defaults the batch page limit to 20 without a before cursor", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => "{}"
    } as Response);

    await sipApi.batches("sp_a");

    expect(fetchSpy.mock.calls[0][0]).toBe("/api/sip/plans/sp_a/batches?limit=20");
  });

  it("previews a plan with POST JSON decimal strings and no idempotency key", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => JSON.stringify({ asOfDate: "2026-12-18", nextExecution: null })
    } as Response);
    const payload = {
      fundCode: "900001",
      amount: "100",
      feeRate: "0.0015",
      schedule: {
        frequency: "weekly" as const,
        weekday: 5,
        day: null,
        startDate: "2026-12-18",
        endDate: null
      }
    };

    await expect(sipApi.preview(payload)).resolves.toEqual({
      asOfDate: "2026-12-18",
      nextExecution: null
    });

    const [url, init] = fetchSpy.mock.calls[0];
    expect(url).toBe("/api/sip/plans/preview");
    expect(init?.method).toBe("POST");
    const headers = init?.headers as Record<string, string>;
    expect(headers["X-Requested-With"]).toBe("FundDesk");
    expect(headers["Content-Type"]).toBe("application/json");
    expect(headers["Idempotency-Key"]).toBeUndefined();
    const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
    expect(body).toEqual(payload);
    expect(typeof body.amount).toBe("string");
    expect(typeof body.feeRate).toBe("string");
  });

  it("creates a plan on the frozen route with Idempotency-Key and decimal strings", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 201,
      text: async () => JSON.stringify({
        asOfDate: "2026-12-18",
        plan: {},
        nextExecution: null,
        holding: {}
      })
    } as Response);
    const payload = {
      fundCode: "900001",
      amount: "100.50",
      schedule: {
        frequency: "daily" as const,
        weekday: null,
        day: null,
        startDate: "2026-12-18",
        endDate: null
      }
    };

    await sipApi.createPlan(payload, "create-key-0001");

    const [url, init] = fetchSpy.mock.calls[0];
    expect(url).toBe("/api/sip/plans");
    expect(init?.method).toBe("POST");
    const headers = init?.headers as Record<string, string>;
    expect(headers["Idempotency-Key"]).toBe("create-key-0001");
    expect(headers["Content-Type"]).toBe("application/json");
    const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
    expect(body).toEqual(payload);
    expect(typeof body.amount).toBe("string");
    expect(body.feeRate).toBeUndefined();
  });

  it("surfaces SIP error codes from create failures", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: false,
      status: 409,
      text: async () => JSON.stringify({
        code: "sip_idempotency_conflict",
        message: "该幂等键已用于内容不同的创建请求。"
      })
    } as Response);

    await expect(sipApi.createPlan({
      fundCode: "900001",
      amount: "100",
      schedule: {
        frequency: "daily",
        weekday: null,
        day: null,
        startDate: "2026-12-18",
        endDate: null
      }
    }, "create-key-0002")).rejects.toMatchObject({
      status: 409,
      code: "sip_idempotency_conflict"
    });
  });

  it("posts pause, resume and stop with the frozen optimistic payloads", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async () => ({
      ok: true,
      status: 200,
      text: async () => "{}"
    } as Response));

    await sipApi.pausePlan("sp_a/b", { expectedRevision: 3 });
    await sipApi.resumePlan("sp_a/b", {
      expectedRevision: 4,
      effectiveFrom: "2026-12-20"
    });
    await sipApi.stopPlan("sp_a/b", { expectedRevision: 5 });

    expect(fetchSpy.mock.calls.map(([url]) => url)).toEqual([
      "/api/sip/plans/sp_a%2Fb/pause",
      "/api/sip/plans/sp_a%2Fb/resume",
      "/api/sip/plans/sp_a%2Fb/stop"
    ]);
    const bodies = fetchSpy.mock.calls.map(([, init]) => JSON.parse(String(init?.body)));
    expect(bodies).toEqual([
      { expectedRevision: 3 },
      { expectedRevision: 4, effectiveFrom: "2026-12-20" },
      { expectedRevision: 5 }
    ]);
    for (const [, init] of fetchSpy.mock.calls) {
      expect(init?.method).toBe("POST");
      const headers = init?.headers as Record<string, string>;
      expect(headers["X-Requested-With"]).toBe("FundDesk");
      expect(headers["Content-Type"]).toBe("application/json");
      expect(headers["Idempotency-Key"]).toBeUndefined();
    }
  });

  it("posts future edits with only frozen fields and decimal strings", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => "{}"
    } as Response);
    const payload = {
      expectedRevision: 2,
      effectiveFrom: "2026-12-19",
      amount: "200.50",
      feeRate: "0.002",
      schedule: {
        frequency: "monthly" as const,
        weekday: null,
        day: 18,
        startDate: null,
        endDate: null
      }
    };

    await sipApi.revisePlan("sp_a/b", payload);

    const [url, init] = fetchSpy.mock.calls[0];
    expect(url).toBe("/api/sip/plans/sp_a%2Fb/versions");
    expect(init?.method).toBe("POST");
    expect(JSON.parse(String(init?.body))).toEqual(payload);
    const headers = init?.headers as Record<string, string>;
    expect(headers["Content-Type"]).toBe("application/json");
    expect(headers["Idempotency-Key"]).toBeUndefined();
  });

  it("marks one batch not debited without a request body", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => JSON.stringify({
        asOfDate: "2026-12-18",
        planId: "sp_a/b",
        fundCode: "900001",
        changed: true,
        batch: {},
        holding: {}
      })
    } as Response);

    await sipApi.notDebited("sp_a/b", "2026-12-18");

    const [url, init] = fetchSpy.mock.calls[0];
    expect(url).toBe("/api/sip/plans/sp_a%2Fb/batches/2026-12-18/not-debited");
    expect(init?.method).toBe("POST");
    expect(init?.body).toBeUndefined();
    const headers = init?.headers as Record<string, string>;
    expect(headers["X-Requested-With"]).toBe("FundDesk");
    expect(headers["Content-Type"]).toBeUndefined();
    expect(headers["Idempotency-Key"]).toBeUndefined();
  });
});

describe("china time formatters", () => {
  it("keeps the same output with shared formatters", () => {
    expect(formatChinaDateTime(0)).toBe("2001-01-01 08:00");
    expect(formatChinaTime(0)).toBe("08:00");
    expect(chinaTodayText()).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(formatFetchTime(Date.UTC(2001, 0, 1, 0, 5))).toBe("01-01 08:05");
    expect(formatChinaDateTime(0)).toBe("2001-01-01 08:00");
  });
});
