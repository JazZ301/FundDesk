import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  type AuthPayload,
  type BoardView,
  type SyncStatus
} from "../../api";
import { AuthContext, type AuthContextValue } from "../auth";
import { MOBILE_REFRESH_SECONDS } from "../config";
import { MOBILE_THEME_STORAGE_KEY } from "../theme";
import { MobileContext, type MobileContextValue } from "../context";
import MeScreen from "./Me";

function boardView(theme: "light" | "dark" | "system" = "light"): BoardView {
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
      theme,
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
  const state = { busy: false, ...overrides };
  return {
    user,
    sync: state.sync ?? sync,
    offline: state.offline ?? false,
    syncBusy: false,
    payload,
    setSyncBusy: (next) => { state.busy = next; },
    refresh: vi.fn(async () => {}),
    setSync: vi.fn(),
    markDirty: vi.fn(),
    signOut: vi.fn(async () => {}),
    ...overrides
  };
}

function renderMe(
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
        <MeScreen />
      </MobileContext.Provider>
    </AuthContext.Provider>
  );
  return context;
}

describe("MeScreen two-level directory", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("renders one directory row per top-level destination", () => {
    renderMe(authValue());

    expect(screen.getByRole("button", { name: /账号与安全/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /数据与备份/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /外观与显示/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /使用向导/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /帮助与关于/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /交流与支持/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "数据与偏好" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "帮助与支持" })).toBeInTheDocument();
  });

  it("opens each second-level page from its directory row", () => {
    const context = renderMe(authValue());

    fireEvent.click(screen.getByRole("button", { name: /账号与安全/ }));
    fireEvent.click(screen.getByRole("button", { name: /数据与备份/ }));
    fireEvent.click(screen.getByRole("button", { name: /外观与显示/ }));
    fireEvent.click(screen.getByRole("button", { name: /使用向导/ }));
    fireEvent.click(screen.getByRole("button", { name: /帮助与关于/ }));
    fireEvent.click(screen.getByRole("button", { name: /交流与支持/ }));

    expect(context.push).toHaveBeenNthCalledWith(1, { kind: "account" });
    expect(context.push).toHaveBeenNthCalledWith(2, { kind: "data" });
    expect(context.push).toHaveBeenNthCalledWith(3, { kind: "appearance" });
    expect(context.push).toHaveBeenNthCalledWith(4, { kind: "guide" });
    expect(context.push).toHaveBeenNthCalledWith(5, { kind: "help" });
    expect(context.push).toHaveBeenNthCalledWith(6, { kind: "social" });
  });

  it("keeps sync, export and account actions out of the top-level page", () => {
    renderMe(authValue(syncStatus(4, true)));

    expect(screen.queryByRole("button", { name: "同步到云端" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "恢复云端最新版" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /导出完整备份/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /导入持仓/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /AI 导入模板/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /修改密码/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /退出登录/ })).not.toBeInTheDocument();
  });

  it("shows the unsynced pill on the data row and keeps the account row clean", () => {
    renderMe(authValue(syncStatus(4, true)));

    const accountRow = screen.getByRole("button", { name: /账号与安全/ });
    const dataRow = screen.getByRole("button", { name: /数据与备份/ });
    expect(screen.getByText("138****0000 · 手机号账号")).toBeInTheDocument();
    expect(within(accountRow).queryByText("未同步")).not.toBeInTheDocument();
    expect(within(dataRow).getByText("未同步")).toHaveClass("m-sync-state", "dirty");
  });

  it("shows a clean pill when the workspace matches the cloud", () => {
    renderMe(authValue(syncStatus(4, false)));

    expect(screen.getByText("已同步")).toHaveClass("m-sync-state", "clean");
  });

  it("flags a pending local draft as pending on the data row", () => {
    renderMe(authValue(syncStatus(4, false)), { draftRecoveryPending: true });

    expect(screen.getByText("待处理")).toHaveClass("m-sync-state", "dirty");
  });

  it("treats a version-zero account as not yet synced", () => {
    renderMe(authValue(syncStatus(0, false)));

    expect(screen.getByText("未同步")).toHaveClass("m-sync-state", "dirty");
  });

  it("notes offline mode in the account row subtitle", () => {
    renderMe(authValue(syncStatus(4, true), { offline: true }));

    expect(screen.getByText("138****0000 · 当前离线")).toBeInTheDocument();
    expect(screen.getByText("未同步")).toBeInTheDocument();
  });

  it("hides the account row when no account is signed in", () => {
    renderMe(null);

    expect(screen.queryByRole("button", { name: /账号与安全/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /数据与备份/ })).toBeInTheDocument();
    expect(screen.queryByText("已同步")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /帮助与关于/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /交流与支持/ })).toBeInTheDocument();
  });

  it("summarises the locally stored theme and refresh interval on the appearance row", () => {
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "light");
    renderMe(authValue(), { board: boardView("dark") });

    expect(screen.getByText(`当前 白色 · 每 ${MOBILE_REFRESH_SECONDS} 秒自动更新`)).toBeInTheDocument();
  });

  it("does not render native update badges on the web directory", () => {
    renderMe(authValue());
    expect(screen.queryByLabelText("有新版本")).not.toBeInTheDocument();
  });

  it("omits the fund count summary tiles", () => {
    renderMe(authValue(syncStatus(4, false)));

    expect(screen.queryByText("自选")).not.toBeInTheDocument();
    expect(screen.queryByText("持仓")).not.toBeInTheDocument();
    expect(screen.queryByText("观察")).not.toBeInTheDocument();
    expect(screen.queryByText("净值记录")).not.toBeInTheDocument();
  });

  it("does not offer self-service account deletion", () => {
    renderMe(authValue(syncStatus(4, false)));

    expect(screen.queryByText("注销账号")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /注销/ })).not.toBeInTheDocument();
  });

  it("keeps a stable SIP plans entry and routes to the overview", () => {
    const context = renderMe(authValue());

    fireEvent.click(screen.getByRole("button", { name: /定投计划/ }));

    expect(context.push).toHaveBeenCalledWith({ kind: "sip-plans" });
  });

  it("shows the login gate copy on the SIP row when no account is signed in", () => {
    renderMe(null);

    const row = screen.getByRole("button", { name: /定投计划/ });
    expect(within(row).getByText("登录移动端 FundDesk 账号后查看")).toBeInTheDocument();
    expect(within(row).getByText("需登录")).toBeInTheDocument();
  });
});
