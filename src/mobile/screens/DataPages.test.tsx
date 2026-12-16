import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  api,
  authApi,
  type AuthPayload,
  type BoardView,
  type SyncStatus
} from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MobileContext, type MobileContextValue } from "../context";
import { clearCommunityQrCache } from "../../communityQr";
import { CommunityScreen, DataScreen } from "./DataPages";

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

function syncStatus(version: number): SyncStatus {
  return {
    version,
    syncedAt: "2026-12-12T15:00:00",
    syncedAtUnix: 1_765_520_400,
    dirty: false,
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

describe("DataScreen cloud backup", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.spyOn(api, "restorePoints").mockResolvedValue([]);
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

  it("blocks sync and restore while a local draft is pending", async () => {
    renderDataScreen(authValue(syncStatus(4)), { draftRecoveryPending: true });

    expect(await screen.findByText(/本机有未同步草稿待处理/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "先处理草稿" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "恢复云端最新版" })).toBeDisabled();
  });

  it("restores a selected cloud version and saves it as a new version", async () => {
    const restored = boardView();
    const restoredSync = syncStatus(5);
    vi.spyOn(authApi, "syncSnapshotRestore").mockResolvedValue({
      board: restored,
      sync: restoredSync,
      restoredVersion: 3,
      savedVersion: 5
    });
    const { auth, updateBoard } = renderDataScreen();

    fireEvent.click(await screen.findByText("版本 3"));
    expect(await screen.findByText("恢复云端备份？")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "确认恢复" }));

    await waitFor(() => {
      expect(authApi.syncSnapshotRestore).toHaveBeenCalledWith(3, 4);
      expect(updateBoard).toHaveBeenCalledWith(restored);
      expect(auth.setSync).toHaveBeenCalledWith(restoredSync);
    });
    expect(await screen.findByText("已恢复云端版本 3，并保存为新版本 5。")).toBeInTheDocument();
  });

  it("restores a file into the workspace without auto-uploading", async () => {
    const restored = boardView();
    vi.spyOn(api, "readBoardBackup").mockResolvedValue({
      text: "{\"version\":4,\"board\":{}}",
      funds: 2,
      includesSettings: true,
      includesSnapshots: true
    });
    vi.spyOn(api, "restoreBoardBackup").mockResolvedValue(restored);
    const syncUpload = vi.spyOn(authApi, "syncUpload").mockResolvedValue({ sync: syncStatus(5) });
    const { auth, updateBoard } = renderDataScreen();

    fireEvent.click(screen.getByRole("button", { name: /选择备份文件并预览/ }));
    expect(await screen.findByText("恢复预览")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "确认覆盖并恢复" }));

    await waitFor(() => {
      expect(api.restoreBoardBackup).toHaveBeenCalledOnce();
      expect(updateBoard).toHaveBeenCalledWith(restored);
    });
    expect(syncUpload).not.toHaveBeenCalled();
    expect(auth.setSync).not.toHaveBeenCalled();
    expect(await screen.findByText(
      "文件备份已恢复到当前工作区，尚未保存到云端。请点击「同步到云端」。"
    )).toBeInTheDocument();
  });

  it("reports a failed read instead of claiming there are no backups", async () => {
    vi.spyOn(authApi, "syncSnapshots").mockRejectedValue(new Error("network"));
    vi.spyOn(api, "restorePoints").mockRejectedValue(new Error("network"));
    renderDataScreen();

    expect(await screen.findByText("云端备份读取失败")).toBeInTheDocument();
    expect(await screen.findByText("恢复前备份读取失败")).toBeInTheDocument();
    expect(screen.queryByText("还没有云端备份")).not.toBeInTheDocument();
    expect(screen.queryByText("还没有恢复前备份")).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "重新读取" })).toHaveLength(2);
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

  it("keeps storage cleanup and log reading feedback on their own buttons", async () => {
    let resolveLog!: (value: string) => void;
    let resolveCleanup!: (value: {
      removedTempFiles: number;
      removedCacheFiles: number;
      truncatedLogs: number;
      freedBytes: number;
    }) => void;
    vi.spyOn(api, "readFrontendLog").mockReturnValue(new Promise((resolve) => { resolveLog = resolve; }));
    vi.spyOn(api, "cleanupUselessFiles").mockReturnValue(new Promise((resolve) => { resolveCleanup = resolve; }));
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    const { toast } = renderDataScreen();

    const cleanupButton = await screen.findByRole("button", { name: "清理无用文件" });
    const card = cleanupButton.closest(".m-storage-card") as HTMLElement;
    fireEvent.click(within(card).getByRole("button", { name: "查看错误日志" }));

    // 读取日志期间：日志按钮显示「正在读取…」，清理按钮不能变成「正在清理…」。
    expect(within(card).getByRole("button", { name: "正在读取…" })).toBeDisabled();
    expect(within(card).getByRole("button", { name: "清理无用文件" })).toBeDisabled();
    expect(within(card).queryByRole("button", { name: "正在清理…" })).not.toBeInTheDocument();

    resolveLog("2026-12-16T09:00:00Z [error] [window.error] boom\n");
    expect(await screen.findByText("最近错误日志")).toBeInTheDocument();
    expect(screen.getByText(/boom/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "复制日志" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(expect.stringContaining("boom")));
    expect(toast).toHaveBeenCalledWith("错误日志已复制");

    fireEvent.click(screen.getByRole("button", { name: /关闭/ }));
    fireEvent.click(within(card).getByRole("button", { name: "清理无用文件" }));
    expect(within(card).getByRole("button", { name: "正在清理…" })).toBeDisabled();
    expect(within(card).getByRole("button", { name: "查看错误日志" })).toBeDisabled();

    resolveCleanup({ removedTempFiles: 2, removedCacheFiles: 3, truncatedLogs: 1, freedBytes: 456789 });
    // 结果必须出现在清理卡片内，而不是只出现在页面顶部。
    await waitFor(() => {
      expect(within(card).getByRole("status")).toHaveTextContent(
        "已清理 2 个残留临时文件、3 个过期缓存、1 个过大日志已精简，释放 446.1 KB。"
      );
    });
    expect(within(card).getByRole("button", { name: "清理无用文件" })).toBeEnabled();
  });

  it("reports no error log inside the storage card instead of the top banner", async () => {
    vi.spyOn(api, "readFrontendLog").mockResolvedValue("  \n ");
    renderDataScreen();

    const cleanupButton = await screen.findByRole("button", { name: "清理无用文件" });
    const card = cleanupButton.closest(".m-storage-card") as HTMLElement;
    fireEvent.click(within(card).getByRole("button", { name: "查看错误日志" }));

    expect(await within(card).findByRole("status")).toHaveTextContent("暂无错误记录。");
    expect(screen.queryByText("最近错误日志")).not.toBeInTheDocument();
  });
});

describe("CommunityScreen", () => {
  afterEach(() => {
    cleanup();
    clearCommunityQrCache();
  });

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
