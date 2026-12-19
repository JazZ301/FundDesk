import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  authApi,
  type AuthPayload,
  type BoardView,
  type SyncStatus
} from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MobileContext, type MobileContextValue } from "../context";
import { clearCommunityQrCache } from "../../communityQr";
import { CommunityScreen, DataScreen, SupportScreen } from "./DataPages";

function boardView(): BoardView {
  return {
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
    counts: { all: 2, holding: 2, macd: 0, red: 0, snapshots: 2 },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["code", "name", "value"],
    visibleColumns: ["code", "name", "value"],
    detailTabs: ["estimate"],
    dataDir: "<web-root>/data/users/server-only",
    updatedAt: "2026-12-12 15:00:00"
  };
}

function syncStatus(version: number, dirty = false): SyncStatus {
  return {
    version,
    syncedAt: "2026-12-12T15:00:00",
    syncedAtUnix: 1_765_520_400,
    dirty,
    funds: 2,
    bytes: 2048,
    snapshotCount: 5
  };
}

function authValue(sync = syncStatus(4)): AuthContextValue {
  const user = {
    id: 1,
    phoneMasked: "138****0000",
    mustChangePassword: false,
    status: 1,
    createdAt: "2026-12-01 10:00:00",
    lastLoginAt: "2026-12-12 14:00:00",
    lastSyncAt: "2026-12-12 15:00:00"
  };
  const payload: AuthPayload = { user, sync, mustChangePassword: false };
  let busy = false;
  return {
    user,
    sync,
    offline: false,
    syncBusy: busy,
    payload,
    setSyncBusy: (next) => { busy = next; },
    refresh: vi.fn(async () => {}),
    setSync: vi.fn(),
    markDirty: vi.fn(),
    signOut: vi.fn(async () => {})
  };
}

function renderDataScreen(
  auth = authValue(),
  overrides: Partial<MobileContextValue> = {}
) {
  const updateBoard = vi.fn();
  const context: MobileContextValue = {
    board: boardView(),
    indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
    asianIndices: [],
    loading: false,
    refreshing: false,
    error: "",
    updateBoard,
    refresh: vi.fn(async () => {}),
    push: vi.fn(),
    back: vi.fn(),
    selectTab: vi.fn(),
    toast: vi.fn(),
    syncNoticeVersion: 0,
    syncReminderDismissed: false,
    dismissSyncReminder: vi.fn(),
    showSyncReminder: vi.fn(),
    draftRecoveryPending: false,
    openDraftRecovery: vi.fn(),
    ...overrides
  };
  render(
    <AuthContext.Provider value={auth}>
      <MobileContext.Provider value={context}>
        <DataScreen />
      </MobileContext.Provider>
    </AuthContext.Provider>
  );
  return { auth, updateBoard, toast: context.toast };
}

function mobileContext(): MobileContextValue {
  return {
    board: boardView(),
    indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
    asianIndices: [],
    loading: false,
    refreshing: false,
    error: "",
    updateBoard: vi.fn(),
    refresh: vi.fn(async () => {}),
    push: vi.fn(),
    back: vi.fn(),
    selectTab: vi.fn(),
    toast: vi.fn(),
    syncNoticeVersion: 0,
    syncReminderDismissed: false,
    dismissSyncReminder: vi.fn(),
    showSyncReminder: vi.fn(),
    draftRecoveryPending: false,
    openDraftRecovery: vi.fn()
  };
}


describe("DataScreen cloud backup", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.spyOn(authApi, "syncSnapshots").mockResolvedValue({
      snapshots: [
        { version: 4, bytes: 4096, createdAt: "2026-12-12 15:00:00" },
        { version: 3, bytes: 2048, createdAt: "2026-12-12 14:00:00" }
      ]
    });
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows cloud account data instead of the server data directory", async () => {
    renderDataScreen();

    expect(await screen.findByText("手机号账号 · 云端数据")).toBeInTheDocument();
    expect(screen.getByText("138****0000")).toBeInTheDocument();
    expect(screen.queryByText("本机数据目录")).not.toBeInTheDocument();
    expect(screen.queryByText(/wwwroot/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "同步到云端" })).toBeInTheDocument();
    expect(screen.getByText(/2 个 · 保留最近 10 个/)).toBeInTheDocument();
    expect(await screen.findByText("版本 4 · 最新")).toBeInTheDocument();
  });

  it("blocks sync and restore while a local draft is pending and opens draft recovery here", async () => {
    const openDraftRecovery = vi.fn();
    renderDataScreen(authValue(syncStatus(4)), { draftRecoveryPending: true, openDraftRecovery });

    expect(await screen.findByText(/本机有未同步草稿待处理/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "先处理草稿" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "恢复云端最新版" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "处理" }));
    expect(openDraftRecovery).toHaveBeenCalledOnce();
  });

  it("previews a cloud version before restoring it and only restores after confirmation", async () => {
    const restored = boardView();
    const restoredSync = syncStatus(5);
    const preview = vi.spyOn(authApi, "syncSnapshotPreview").mockResolvedValue({
      version: 3,
      createdAt: "2026-12-12 14:00:00",
      bytes: 2048,
      funds: 2,
      holdingFunds: 1,
      futures: [{ symbol: "VX", title: "VIX 恐慌指数期货" }, { symbol: "S", title: "美国大豆" }],
      items: [
        { code: "005693", name: "广发中证军工ETF联接C", shares: "10000.00", costPerShare: "0.9500", groups: ["macd"] },
        { code: "000001", name: "华夏成长", shares: null, costPerShare: null, groups: [] }
      ]
    });
    const restore = vi.spyOn(authApi, "syncSnapshotRestore").mockResolvedValue({
      board: restored,
      sync: restoredSync,
      restoredVersion: 3,
      savedVersion: 5
    });
    const { auth, updateBoard } = renderDataScreen();

    fireEvent.click(await screen.findByText("版本 3"));
    expect(preview).toHaveBeenCalledWith(3);
    expect(await screen.findByText("云端备份预览")).toBeInTheDocument();
    expect(await screen.findByText("广发中证军工ETF联接C")).toBeInTheDocument();
    expect(screen.getByText(/份额 10000.00 · 成本 0.9500/)).toBeInTheDocument();
    expect(screen.getByText(/仅自选/)).toBeInTheDocument();
    expect(screen.getByText("VIX 恐慌指数期货")).toBeInTheDocument();
    expect(screen.getByText("美国大豆")).toBeInTheDocument();
    expect(screen.getByText("含持仓")).toBeInTheDocument();
    expect(screen.getByText("1 只")).toBeInTheDocument();
    expect(restore).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "确认恢复" }));

    await waitFor(() => {
      expect(restore).toHaveBeenCalledWith(3, 4);
      expect(updateBoard).toHaveBeenCalledWith(restored);
      expect(auth.setSync).toHaveBeenCalledWith(restoredSync);
    });
    expect(await screen.findByText("已恢复云端版本 3，并保存为新版本 5。")).toBeInTheDocument();
  });

  it("shows a retryable error when a cloud version preview fails to load", async () => {
    const preview = vi.spyOn(authApi, "syncSnapshotPreview").mockRejectedValue(new Error("network"));
    const restore = vi.spyOn(authApi, "syncSnapshotRestore");
    renderDataScreen();

    fireEvent.click(await screen.findByText("版本 3"));
    expect(await screen.findByText("云端备份预览")).toBeInTheDocument();
    expect(await screen.findByText(/network/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重新读取" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "确认恢复" })).not.toBeInTheDocument();
    expect(restore).not.toHaveBeenCalled();
    expect(preview).toHaveBeenCalledTimes(1);
  });

  it("reports a failed read instead of claiming there are no backups", async () => {
    vi.spyOn(authApi, "syncSnapshots").mockRejectedValue(new Error("network"));
    renderDataScreen();

    expect(await screen.findByText("云端备份读取失败")).toBeInTheDocument();
    expect(screen.queryByText("还没有云端备份")).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "重新读取" })).toHaveLength(1);
    expect(screen.queryByText("恢复前备份")).not.toBeInTheDocument();
  });

  it("keeps only cloud restore on mobile without local import or export", async () => {
    renderDataScreen();

    expect(await screen.findByText("版本 4 · 最新")).toBeInTheDocument();
    expect(screen.queryByText("导入与恢复")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /选择备份文件并预览/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /粘贴或导入持仓表格/ })).not.toBeInTheDocument();
    expect(screen.queryByText("导出")).not.toBeInTheDocument();
    expect(screen.queryByText("完整备份")).not.toBeInTheDocument();
    expect(screen.queryByText("便携备份")).not.toBeInTheDocument();
    expect(screen.queryByText("持仓表格")).not.toBeInTheDocument();
    expect(screen.queryByText("AI 导入模板")).not.toBeInTheDocument();
    expect(screen.getByText("恢复云端最新版")).toBeInTheDocument();
  });

  it("keeps the last known list and warns when a refresh fails", async () => {
    const syncSnapshots = vi.spyOn(authApi, "syncSnapshots");
    syncSnapshots.mockResolvedValueOnce({
      snapshots: [{ version: 4, bytes: 4096, createdAt: "2026-12-12 15:00:00" }]
    });
    renderDataScreen();

    expect(await screen.findByText("版本 4 · 最新")).toBeInTheDocument();
    syncSnapshots.mockRejectedValueOnce(new Error("network"));
    fireEvent.click(screen.getAllByRole("button", { name: "刷新" })[0]);

    expect(await screen.findByText("刷新失败，下面仍是上次读取到的云端备份。请检查网络后重试。"))
      .toBeInTheDocument();
    expect(screen.getByText("版本 4 · 最新")).toBeInTheDocument();
    expect(screen.queryByText("云端备份读取失败")).not.toBeInTheDocument();
  });

  it("warns that the oldest cloud version will be replaced at the 10-version limit", async () => {
    vi.spyOn(authApi, "syncSnapshots").mockResolvedValue({
      snapshots: Array.from({ length: 10 }, (_, index) => ({
        version: 10 - index,
        bytes: 4096,
        createdAt: "2026-12-12 15:00:00"
      }))
    });
    renderDataScreen();

    expect(await screen.findByText(/云端备份已达 10 个上限/)).toBeInTheDocument();
    expect(screen.getByText(/10 个 · 保留最近 10 个/)).toBeInTheDocument();
  });

  it("marks the newest listed version when another device synced ahead", async () => {
    vi.spyOn(authApi, "syncSnapshots").mockResolvedValue({
      snapshots: [
        { version: 5, bytes: 5120, createdAt: "2026-12-12 16:00:00" },
        { version: 4, bytes: 4096, createdAt: "2026-12-12 15:00:00" }
      ]
    });
    renderDataScreen(authValue(syncStatus(4)));

    expect(await screen.findByText("版本 5 · 最新")).toBeInTheDocument();
    expect(screen.getByText("版本 4")).toBeInTheDocument();
    expect(screen.queryByText("版本 4 · 最新")).not.toBeInTheDocument();
    expect(screen.getByText(/另一台设备已同步到版本 5/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "恢复云端最新版" })).toBeEnabled();
  });

  it("keeps storage cleanup on the help page instead of data and backup", async () => {
    renderDataScreen();

    expect(await screen.findByText("手机号账号 · 云端数据")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "清理无用文件" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "查看错误日志" })).not.toBeInTheDocument();
  });
});

describe("CommunityScreen", () => {
  afterEach(() => {
    cleanup();
    clearCommunityQrCache();
  });


  it("shows WeChat above QQ instead of switching between channels", () => {
    vi.spyOn(globalThis, "fetch").mockRejectedValue(new Error("offline"));
    const context = mobileContext();
    render(
      <MobileContext.Provider value={context}>
        <CommunityScreen />
      </MobileContext.Provider>
    );

    const wechat = screen.getByText("微信交流");
    const qq = screen.getByText("基金看板交流群");
    expect(wechat.compareDocumentPosition(qq) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByRole("button", { name: "复制微信号" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "复制QQ 群号" })).toBeInTheDocument();
    expect(screen.queryByRole("tablist")).not.toBeInTheDocument();
  });

  it("shows the remote WeChat group QR with its expiry date", async () => {
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);
    const fetcher = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith("/api/community/qr")) {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            available: true,
            expired: false,
            version: "v1",
            ttlSeconds: 2 * 24 * 3600,
            imageUrl: "/api/community/qr/image?v=v1"
          })
        } as unknown as Response;
      }
      return {
        ok: true,
        status: 200,
        headers: new Headers({ "content-type": "image/png" }),
        arrayBuffer: async () => png.buffer
      } as unknown as Response;
    });
    vi.spyOn(globalThis, "fetch").mockImplementation(fetcher as unknown as typeof fetch);
    const context = mobileContext();
    render(
      <MobileContext.Provider value={context}>
        <CommunityScreen />
      </MobileContext.Provider>
    );

    expect(await screen.findByText("微信群")).toBeInTheDocument();
    const image = screen.getByAltText("微信群二维码");
    expect(image.getAttribute("src")).toMatch(/^data:image\/png;base64,/);
    expect(screen.getByText(/群二维码有效期至/)).toBeInTheDocument();
  });

  it("opens an enlarged QR preview on tap and closes it", async () => {
    vi.spyOn(globalThis, "fetch").mockRejectedValue(new Error("offline"));
    const context = mobileContext();
    render(
      <MobileContext.Provider value={context}>
        <CommunityScreen />
      </MobileContext.Provider>
    );

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "放大查看微信交流二维码" }));
    const dialog = screen.getByRole("dialog", { name: "微信交流二维码大图" });
    expect(dialog).toBeInTheDocument();
    expect(screen.getByAltText("微信交流二维码大图")).toBeInTheDocument();
    // 浮层打开时锁住底层滚动并把焦点放到关闭按钮。
    expect(document.body.style.overflow).toBe("hidden");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "关闭二维码预览" }));

    fireEvent.click(screen.getByRole("button", { name: "关闭二维码预览" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(document.body.style.overflow).toBe("");

    fireEvent.click(screen.getByRole("button", { name: "放大查看基金看板交流群二维码" }));
    expect(screen.getByRole("dialog", { name: "基金看板交流群二维码大图" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("SupportScreen", () => {
  it("renders both payment QR cards with zoom buttons and a working enlarged preview", () => {
    const context = mobileContext();
    render(
      <MobileContext.Provider value={context}>
        <SupportScreen />
      </MobileContext.Provider>
    );

    expect(screen.getByAltText("微信赞赏二维码")).toBeInTheDocument();
    expect(screen.getByAltText("支付宝赞赏二维码")).toBeInTheDocument();
    expect(screen.getByText("微信赞赏")).toBeInTheDocument();
    expect(screen.getByText("支付宝赞赏")).toBeInTheDocument();
    // 二维码应包在 m-qr-zoom 里，CSS 才能把它固定成 108px 缩略图，避免把文字挤成竖排。
    expect(screen.getByAltText("微信赞赏二维码").closest("button")).toHaveClass("m-qr-zoom");
    expect(screen.getByAltText("支付宝赞赏二维码").closest("button")).toHaveClass("m-qr-zoom");

    fireEvent.click(screen.getByRole("button", { name: "放大查看微信赞赏二维码" }));
    const dialog = screen.getByRole("dialog", { name: "微信赞赏二维码大图" });
    expect(dialog).toBeInTheDocument();
    expect(within(dialog).getByAltText("微信赞赏二维码大图")).toBeInTheDocument();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "关闭二维码预览" }));

    fireEvent.click(screen.getByRole("button", { name: "关闭二维码预览" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "放大查看支付宝赞赏二维码" }));
    expect(screen.getByRole("dialog", { name: "支付宝赞赏二维码大图" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
