import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, authApi, type AuthPayload } from "../api";
import AuthGate from "./AuthGate";
import { cacheScope, readStoredSession, writeMobileCache, writeStoredSession } from "./cache";
import { readSipCache, writeSipCache } from "./sipCache";
import { sipCacheData } from "../test/sipFixtures";

vi.mock("./MobileApp", () => ({
  default: () => <div data-testid="mobile-app">已进入看板</div>
}));

function authPayload(version = 4): AuthPayload {
  return {
    mustChangePassword: false,
    user: {
      id: 1,
      phoneMasked: "138****0000",
      mustChangePassword: false,
      status: 1,
      createdAt: "2026-12-01T10:00:00",
      lastLoginAt: "2026-12-17T09:00:00",
      lastSyncAt: "2026-12-17T09:30:00"
    },
    sync: {
      version,
      syncedAt: "2026-12-17T09:30:00",
      syncedAtUnix: 1765935000,
      dirty: false,
      funds: 2,
      bytes: 2048,
      snapshotCount: 3
    }
  };
}

describe("AuthGate", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("does not open cached account data when the session cannot be verified", async () => {
    localStorage.setItem(
      "funddesk.mobile.user.v1",
      JSON.stringify({ id: 1, phoneMasked: "138****0000", status: 1 })
    );
    vi.spyOn(authApi, "me").mockRejectedValue(new ApiError("网络不可用", 0));

    render(<AuthGate />);

    expect(await screen.findByText(/手机号登录/)).toBeInTheDocument();
    expect(screen.queryByText("我的")).not.toBeInTheDocument();
    await waitFor(() => expect(authApi.me).toHaveBeenCalledOnce());
  });

  it("renders the cached app immediately while the session check is still pending", async () => {
    writeStoredSession(authPayload());
    let resolveMe: ((payload: AuthPayload) => void) | undefined;
    vi.spyOn(authApi, "me").mockReturnValue(
      new Promise<AuthPayload>((resolve) => { resolveMe = resolve; })
    );

    render(<AuthGate />);

    expect(screen.getByTestId("mobile-app")).toBeInTheDocument();
    expect(screen.queryByText(/正在检查登录状态/)).not.toBeInTheDocument();
    await waitFor(() => expect(authApi.me).toHaveBeenCalledOnce());

    resolveMe?.(authPayload(5));
    await waitFor(() => expect(readStoredSession()?.sync.version).toBe(5));
  });

  it("keeps the cached app usable when the background session check fails offline", async () => {
    writeStoredSession(authPayload());
    vi.spyOn(authApi, "me").mockRejectedValue(new ApiError("网络不可用", 0));

    render(<AuthGate />);

    expect(screen.getByTestId("mobile-app")).toBeInTheDocument();
    expect(screen.queryByText(/手机号登录/)).not.toBeInTheDocument();
    await waitFor(() => expect(authApi.me).toHaveBeenCalledOnce());
    expect(readStoredSession()?.user.id).toBe(1);
  });

  it("clears the stored session and cached board when the server rejects it", async () => {
    writeStoredSession(authPayload());
    writeSipCache(1, sipCacheData());
    writeMobileCache(cacheScope(1), {
      rows: [],
      summary: {
        holdingCount: 0,
        coveredCount: 0,
        costCount: 0,
        profitCount: 0,
        estimatedCount: 0,
        publishedCount: 0,
        missingCount: 0,
        exclusions: [],
        estimateHealth: {
          marketClosure: null,
          afterClose: false,
          trading: true,
          navFailedCount: 0,
          freshCount: 0,
          staleCount: 0,
          failedCount: 0,
          missingCount: 0
        }
      },
      counts: { all: 0, holding: 0, macd: 0, red: 0, snapshots: 0 },
      settings: {
        theme: "light",
        refreshInterval: 30,
        menuBarVisible: true,
        menuBarItems: ["points", "rate", "dayProfit"]
      },
      columns: [],
      visibleColumns: [],
      detailTabs: [],
      dataDir: "",
      updatedAt: "2026-12-17 10:00:00"
    }, null, 0, 4);
    vi.spyOn(authApi, "me").mockRejectedValue(new ApiError("请先登录", 401));

    render(<AuthGate />);

    expect(await screen.findByText(/手机号登录/)).toBeInTheDocument();
    expect(readStoredSession()).toBeNull();
    expect(localStorage.getItem("funddesk.mobile.cache.v2:u:1")).toBeNull();
    expect(readSipCache(1)).toBeNull();
  });

  it("stores the verified session after a cold start", async () => {
    vi.spyOn(authApi, "me").mockResolvedValue(authPayload());

    render(<AuthGate />);
    expect(await screen.findByTestId("mobile-app")).toBeInTheDocument();
    expect(readStoredSession()?.user.id).toBe(1);
  });

  it("clears the previous account's SIP cache when the verified session switches accounts", async () => {
    writeStoredSession(authPayload(4));
    writeSipCache(1, sipCacheData());
    const next = authPayload(5);
    next.user = { ...next.user, id: 2, phoneMasked: "139****1111" };
    vi.spyOn(authApi, "me").mockResolvedValue(next);

    render(<AuthGate />);

    await waitFor(() => expect(readStoredSession()?.user.id).toBe(2));
    expect(readSipCache(1)).toBeNull();
  });
});
