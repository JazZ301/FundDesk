import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  authApi,
  type AuthPayload,
  type BoardView,
  type SyncStatus
} from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MobileContext, type MobileContextValue } from "../context";
import AccountScreen from "./Account";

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
    updatedAt: "2026-12-17 10:00:00"
  };
}

function syncStatus(version: number, dirty: boolean): SyncStatus {
  return {
    version,
    syncedAt: version > 0 ? "2026-12-17T10:00:00" : null,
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
    lastLoginAt: "2026-12-17 09:00:00",
    lastSyncAt: "2026-12-17 10:00:00"
  };
  const payload: AuthPayload = { user, sync, mustChangePassword: false };
  const state = { busy: false };
  return {
    user,
    sync,
    offline: false,
    syncBusy: state.busy,
    payload,
    setSyncBusy: (next) => { state.busy = next; },
    refresh: vi.fn(async () => {}),
    setSync: vi.fn(),
    markDirty: vi.fn(),
    signOut: vi.fn(async () => {}),
    ...overrides
  };
}

function renderAccount(
  auth: AuthContextValue | null,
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
        <AccountScreen />
      </MobileContext.Provider>
    </AuthContext.Provider>
  );
  return context;
}

describe("AccountScreen", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders the account header without duplicate sync controls and goes back", () => {
    const context = renderAccount(authValue(syncStatus(4, false)));

    expect(screen.getByRole("heading", { name: "账号与安全" })).toBeInTheDocument();
    expect(screen.getByText("138****0000")).toBeInTheDocument();
    expect(screen.getByText("手机号账号")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /修改密码/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^退出登录/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "同步到云端" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "恢复云端最新版" })).not.toBeInTheDocument();
    expect(screen.queryByText(/云端版本/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(context.back).toHaveBeenCalledOnce();
  });

  it("does not offer self-service account deletion", () => {
    renderAccount(authValue(syncStatus(4, false)));

    expect(screen.getByRole("button", { name: /^退出登录/ })).toBeInTheDocument();
    expect(screen.queryByText("注销账号")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /注销/ })).not.toBeInTheDocument();
  });

  it("shows a fallback when opened without an account", () => {
    renderAccount(null);

    expect(screen.getByText("当前未登录账号。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /修改密码/ })).not.toBeInTheDocument();
  });

  it("validates and saves a new password", async () => {
    const auth = authValue(syncStatus(4, false));
    const change = vi.spyOn(authApi, "changePassword").mockResolvedValue({
      user: auth.user,
      sync: auth.sync,
      mustChangePassword: false
    });
    const toast = vi.fn();
    renderAccount(auth, { toast });

    fireEvent.click(screen.getByRole("button", { name: /修改密码/ }));
    expect(screen.getByRole("dialog", { name: "修改密码" })).toBeInTheDocument();

    const [current, next, confirm] = screen.getAllByLabelText(/密码/) as HTMLInputElement[];
    fireEvent.change(current, { target: { value: "oldpass" } });
    fireEvent.change(next, { target: { value: "123" } });
    fireEvent.change(confirm, { target: { value: "123" } });
    fireEvent.click(screen.getByRole("button", { name: "保存新密码" }));
    expect(await screen.findByText("新密码至少需要 6 位。")).toBeInTheDocument();
    expect(change).not.toHaveBeenCalled();

    fireEvent.change(next, { target: { value: "newpass1" } });
    fireEvent.change(confirm, { target: { value: "newpass2" } });
    fireEvent.click(screen.getByRole("button", { name: "保存新密码" }));
    expect(await screen.findByText("两次输入的新密码不一致。")).toBeInTheDocument();
    expect(change).not.toHaveBeenCalled();

    fireEvent.change(confirm, { target: { value: "newpass1" } });
    fireEvent.click(screen.getByRole("button", { name: "保存新密码" }));

    await waitFor(() => {
      expect(change).toHaveBeenCalledWith("oldpass", "newpass1");
      expect(auth.refresh).toHaveBeenCalled();
      expect(toast).toHaveBeenCalledWith("密码已更新，其他设备已退出登录");
    });
  });

  it("asks for confirmation before signing out with unsynced changes", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    const auth = authValue(syncStatus(4, true));
    renderAccount(auth);

    fireEvent.click(screen.getByRole("button", { name: /^退出登录/ }));

    expect(confirm).toHaveBeenCalledOnce();
    expect(auth.signOut).not.toHaveBeenCalled();

    confirm.mockReturnValue(true);
    fireEvent.click(screen.getByRole("button", { name: /^退出登录/ }));
    await waitFor(() => expect(auth.signOut).toHaveBeenCalledOnce());
  });

  it("signs out without prompting when everything is synced", async () => {
    const confirm = vi.spyOn(window, "confirm");
    const auth = authValue(syncStatus(4, false));
    renderAccount(auth);

    fireEvent.click(screen.getByRole("button", { name: /^退出登录/ }));

    expect(confirm).not.toHaveBeenCalled();
    await waitFor(() => expect(auth.signOut).toHaveBeenCalledOnce());
  });
});
