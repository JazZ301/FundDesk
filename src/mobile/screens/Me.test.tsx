import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ApiError,
  authApi,
  type AuthPayload,
  type BoardView,
  type SyncStatus
} from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MobileContext, type MobileContextValue } from "../context";
import MeScreen from "./Me";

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
    dataDir: "",
    updatedAt: "2026-12-13 10:00:00"
  };
}

function syncStatus(version: number, dirty: boolean): SyncStatus {
  return {
    version,
    syncedAt: version > 0 ? "2026-12-13T10:00:00" : null,
    syncedAtUnix: version > 0 ? 1_766_000_400 : null,
    dirty,
    funds: 2,
    bytes: 2048,
    snapshotCount: 5
  };
}

function authValue(
  sync = syncStatus(4, false),
  overrides: Partial<AuthContextValue> = {}
): AuthContextValue {
  const user = {
    id: 1,
    phoneMasked: "138****0000",
    mustChangePassword: false,
    status: 1,
    createdAt: "2026-12-01 10:00:00",
    lastLoginAt: "2026-12-13 09:00:00",
    lastSyncAt: "2026-12-13 10:00:00"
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
    signOut: vi.fn(async () => {}),
    ...overrides
  };
}

function renderMe(
  auth: AuthContextValue,
  overrides: Partial<MobileContextValue> = {}
) {
  const context: MobileContextValue = {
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
    openDraftRecovery: vi.fn(),
    ...overrides
  };
  render(
    <AuthContext.Provider value={auth}>
      <MobileContext.Provider value={context}>
        <MeScreen />
      </MobileContext.Provider>
    </AuthContext.Provider>
  );
  return context;
}

describe("MeScreen sync reminder", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("keeps unsynced changes in an inline reminder and syncs on demand", async () => {
    const auth = authValue(syncStatus(4, true));
    const syncUpload = vi.spyOn(authApi, "syncUpload").mockResolvedValue({
      sync: syncStatus(5, false)
    });
    const toast = vi.fn();
    renderMe(auth, { toast });

    expect(screen.getByText("有修改尚未同步")).toBeInTheDocument();
    expect(screen.getByText(/持仓和分组目前只保存在本机/)).toBeInTheDocument();
    expect(screen.queryByText("有修改尚未保存到云端")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "同步到云端" }));

    await waitFor(() => {
      expect(syncUpload).toHaveBeenCalledWith(4, "", false);
      expect(toast).toHaveBeenCalledWith("已同步到云端，版本 5");
    });
  });

  it("collapses the reminder without hiding the unsynced state", () => {
    const show = vi.fn();
    renderMe(authValue(syncStatus(4, true)), {
      syncReminderDismissed: true,
      showSyncReminder: show
    });

    expect(screen.queryByText("有修改尚未同步")).not.toBeInTheDocument();
    expect(screen.getByText("未同步")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "有修改尚未同步 · 查看提醒" }));
    expect(show).toHaveBeenCalledOnce();
  });

  it("treats a version-zero account as first cloud backup", () => {
    renderMe(authValue(syncStatus(0, false)));

    expect(screen.getByText("还没有云端备份")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "创建云端备份" })).toBeEnabled();
  });

  it("does not offer self-service account deletion", () => {
    renderMe(authValue(syncStatus(4, false)));

    expect(screen.getByText("退出登录")).toBeInTheDocument();
    expect(screen.queryByText("注销账号")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /注销/ })).not.toBeInTheDocument();
  });

  it("opens the app sharing page from the communication section", () => {
    const context = renderMe(authValue(syncStatus(4, false)));

    fireEvent.click(screen.getByRole("button", { name: /分享给朋友/ }));

    expect(context.push).toHaveBeenCalledWith({ kind: "share" });
  });

  it("asks the user to resolve a pending local draft before syncing", () => {
    const open = vi.fn();
    renderMe(authValue(syncStatus(4, false)), {
      draftRecoveryPending: true,
      openDraftRecovery: open
    });

    expect(screen.getByText("本机有未同步草稿")).toBeInTheDocument();
    expect(screen.getByText("待处理")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "先处理草稿" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "处理" }));
    expect(open).toHaveBeenCalledOnce();
  });

  it("turns a sync conflict into a three-way choice", async () => {
    const auth = authValue(syncStatus(4, true));
    const syncUpload = vi.spyOn(authApi, "syncUpload")
      .mockRejectedValueOnce(new ApiError("云端已有更新。", 409))
      .mockResolvedValueOnce({ sync: syncStatus(5, false) });
    const toast = vi.fn();
    renderMe(auth, { toast });

    fireEvent.click(screen.getByRole("button", { name: "同步到云端" }));

    const sheet = await screen.findByRole("dialog", { name: "云端已有更新" });
    expect(sheet).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "改用云端最新版" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "先不同步" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "用本机覆盖云端" }));

    await waitFor(() => {
      expect(syncUpload).toHaveBeenLastCalledWith(4, "", true);
      expect(toast).toHaveBeenCalledWith("已同步到云端，版本 5");
    });
  });

  it("disables sync while offline and explains local safety", () => {
    renderMe(authValue(syncStatus(4, true), { offline: true }));

    expect(screen.getByText(/当前离线，修改已保存在本机/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "同步到云端" })).toBeDisabled();
  });

  it("ignores a second sync tap while the first request is in flight", async () => {
    let finishUpload!: (value: { sync: SyncStatus }) => void;
    const syncUpload = vi.spyOn(authApi, "syncUpload").mockReturnValue(
      new Promise((resolve) => {
        finishUpload = resolve;
      })
    );
    const toast = vi.fn();
    renderMe(authValue(syncStatus(4, true)), { toast });

    const button = screen.getByRole("button", { name: "同步到云端" });
    fireEvent.click(button);
    fireEvent.click(button);

    expect(syncUpload).toHaveBeenCalledOnce();
    finishUpload({ sync: syncStatus(5, false) });
    await waitFor(() => expect(toast).toHaveBeenCalledWith("已同步到云端，版本 5"));
  });
});
