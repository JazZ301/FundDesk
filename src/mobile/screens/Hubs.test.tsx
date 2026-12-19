import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import { HelpScreen, SocialScreen } from "./Hubs";
import { WEB_BUILD } from "./Me";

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
    counts: { all: 0, holding: 0, macd: 0, red: 0, snapshots: 0 },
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

function renderHub(node: ReactNode) {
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
    openDraftRecovery: vi.fn()
  };
  render(
    <MobileContext.Provider value={context}>
      {node}
    </MobileContext.Provider>
  );
  return context;
}

describe("HelpScreen", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("pushes the about and disclaimer pages without a guide entry", () => {
    const context = renderHub(<HelpScreen />);

    expect(screen.getByRole("heading", { name: "帮助与关于" })).toBeInTheDocument();
    expect(screen.getByText(`版本 ${WEB_BUILD} · 网页版`)).toBeInTheDocument();
    expect(screen.queryByLabelText("有新版本")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /使用向导/ })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /关于与更新/ }));
    fireEvent.click(screen.getByRole("button", { name: /免责声明与数据来源/ }));
    fireEvent.click(screen.getByRole("button", { name: "返回" }));

    expect(context.push).toHaveBeenNthCalledWith(1, { kind: "about" });
    expect(context.push).toHaveBeenNthCalledWith(2, { kind: "disclaimer" });
    expect(context.back).toHaveBeenCalledOnce();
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
    const context = renderHub(<HelpScreen />);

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
    expect(context.toast).toHaveBeenCalledWith("错误日志已复制");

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
    renderHub(<HelpScreen />);

    const cleanupButton = await screen.findByRole("button", { name: "清理无用文件" });
    const card = cleanupButton.closest(".m-storage-card") as HTMLElement;
    fireEvent.click(within(card).getByRole("button", { name: "查看错误日志" }));

    expect(await within(card).findByRole("status")).toHaveTextContent("暂无错误记录。");
    expect(screen.queryByText("最近错误日志")).not.toBeInTheDocument();
  });
});

describe("SocialScreen", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("pushes share, community and support pages", () => {
    const context = renderHub(<SocialScreen />);

    expect(screen.getByRole("heading", { name: "交流与支持" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /分享给朋友/ }));
    fireEvent.click(screen.getByRole("button", { name: /加入社群/ }));
    fireEvent.click(screen.getByRole("button", { name: /支持开发/ }));
    fireEvent.click(screen.getByRole("button", { name: "返回" }));

    expect(context.push).toHaveBeenNthCalledWith(1, { kind: "share" });
    expect(context.push).toHaveBeenNthCalledWith(2, { kind: "community" });
    expect(context.push).toHaveBeenNthCalledWith(3, { kind: "support" });
    expect(context.back).toHaveBeenCalledOnce();
  });
});