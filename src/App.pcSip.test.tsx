import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { api, type BoardView } from "./api";
import { pcAccountApi } from "./pc/account";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTheme: vi.fn(async () => undefined) })
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => undefined)
}));
vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn(async () => "1.0.53")
}));
vi.mock("@tauri-apps/plugin-updater", () => ({
  check: vi.fn(async () => null)
}));
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn(async () => undefined)
}));
vi.mock("@tauri-apps/plugin-process", () => ({
  relaunch: vi.fn(async () => undefined)
}));

function localBoard(): BoardView {
  return {
    rows: [{
      code: "000001",
      name: "本地持仓基金",
      kind: "混合型",
      groups: [],
      shares: 100,
      cost: 1,
      value: 100,
      estimateFresh: false,
      hasObservation: false
    }],
    summary: {
      value: 100,
      totalCost: 100,
      holdingCount: 1,
      coveredCount: 1,
      costCount: 1,
      profitCount: 1,
      estimatedCount: 0,
      publishedCount: 0,
      missingCount: 0,
      exclusions: [],
      estimateHealth: {
        marketClosure: null,
        afterClose: false,
        trading: false,
        navFailedCount: 0,
        freshCount: 0,
        staleCount: 0,
        failedCount: 0,
        missingCount: 0
      }
    },
    counts: { all: 1, holding: 1, macd: 0, red: 0, snapshots: 0 },
    settings: {
      theme: "system",
      refreshInterval: 10,
      menuBarVisible: true,
      menuBarItems: []
    },
    columns: ["name", "value"],
    visibleColumns: ["name", "value"],
    detailTabs: [],
    dataDir: "/local/only",
    updatedAt: "2026-12-19 10:00:00"
  };
}

describe("PC app local workspace and SIP entry boundary", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.spyOn(api, "bootstrap").mockResolvedValue({
      board: localBoard(),
      platform: "macos",
      trayMode: "visible"
    });
    vi.spyOn(api, "indices").mockResolvedValue({
      quotes: [],
      checkedAt: null,
      failed: false,
      incomplete: false
    });
    vi.spyOn(api, "asianIndices").mockResolvedValue([]);
    vi.spyOn(api, "boardRefreshRemaining").mockResolvedValue(30);
    vi.spyOn(api, "refreshBoard").mockResolvedValue(localBoard());
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("T-UI-P-01/02: local features stay account-free and only the SIP entry mounts the account gate", async () => {
    const user = userEvent.setup();
    const session = vi.spyOn(pcAccountApi, "session").mockResolvedValue({ state: "anonymous" });
    render(<App />);

    expect(await screen.findByText("本地持仓基金")).toBeInTheDocument();
    expect(session).not.toHaveBeenCalled();
    expect(screen.queryByText("登录移动端账号")).not.toBeInTheDocument();
    expect(screen.getByText("本地账套")).toBeInTheDocument();
    expect(screen.getByText("仅本机 · 免账号")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^我的持仓/ }));
    expect(screen.getByText("本地持仓基金")).toBeInTheDocument();
    expect(session).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "定投计划" }));
    expect(await screen.findByRole("heading", {
      name: "定投只在手机网页版设置，PC 端仅查看"
    })).toBeInTheDocument();
    expect(session).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: "新建定投计划" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "注册移动端账号" })).not.toBeInTheDocument();
    expect(screen.queryByText("本地持仓基金")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "暂不登录，继续使用本地功能" }));
    await waitFor(() => expect(screen.getByText("本地持仓基金")).toBeInTheDocument());
    expect(screen.queryByRole("heading", {
      name: "定投只在手机网页版设置，PC 端仅查看"
    })).not.toBeInTheDocument();
  });

  it("T-UI-P-04/05: an authenticated user can switch back to the isolated local workspace", async () => {
    const user = userEvent.setup();
    const cloudBoard = localBoard();
    cloudBoard.rows = [{ ...cloudBoard.rows[0], name: "云端账号基金", value: 900 }];
    cloudBoard.summary = { ...cloudBoard.summary, value: 900 };
    vi.spyOn(pcAccountApi, "session").mockResolvedValue({
      state: "authenticated",
      account: {
        userId: 1,
        phoneMasked: "138****0001",
        status: 1,
        mustChangePassword: false,
        sync: {
          version: 3,
          syncedAt: "2026-12-19T10:00:00",
          dirty: false,
          funds: 1,
          bytes: 512,
          snapshotCount: 1
        }
      }
    });
    vi.spyOn(pcAccountApi, "sipCapability").mockResolvedValue({
      buildEnabled: true,
      entryEnabled: true,
      existingAccess: true
    });
    vi.spyOn(pcAccountApi, "cloudWorkspace").mockResolvedValue({
      board: cloudBoard,
      sync: {
        version: 3,
        syncedAt: "2026-12-19T10:00:00",
        dirty: false,
        funds: 1,
        bytes: 512,
        snapshotCount: 1
      }
    });
    render(<App />);

    expect(await screen.findByText("本地持仓基金")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "定投计划" }));
    expect(screen.queryByText("云端账号基金")).not.toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: /持仓基金列表/ }));
    expect(await screen.findByText("云端账号基金")).toBeInTheDocument();
    expect(screen.queryByText("本地持仓基金")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "切回本地账套" }));

    expect(await screen.findByText("本地持仓基金")).toBeInTheDocument();
    expect(screen.queryByText("云端账号基金")).not.toBeInTheDocument();
    expect(screen.getByText("已登录 138****0001")).toBeInTheDocument();
    expect(screen.getByText("本地数据仍仅本机")).toBeInTheDocument();
    expect(screen.getAllByText("¥100.00").length).toBeGreaterThan(0);
  });
});
