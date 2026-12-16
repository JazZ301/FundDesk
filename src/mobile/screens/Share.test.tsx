import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BoardView } from "../../api";
import {
  APP_SHARE_BODY,
  APP_SHARE_COPY,
  APP_SHARE_TITLE,
  APP_SHARE_URL
} from "../../appShare";
import { MobileContext, type MobileContextValue } from "../context";
import { ShareScreen } from "./DataPages";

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
    updatedAt: "2026-12-16 10:00:00"
  };
}

const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const originalShare = Object.getOwnPropertyDescriptor(navigator, "share");

function renderShare(overrides: Partial<MobileContextValue> = {}) {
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
    <MobileContext.Provider value={context}>
      <ShareScreen />
    </MobileContext.Provider>
  );
  return context;
}

afterEach(() => {
  cleanup();
  if (originalClipboard) Object.defineProperty(navigator, "clipboard", originalClipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
  if (originalShare) Object.defineProperty(navigator, "share", originalShare);
  else Reflect.deleteProperty(navigator, "share");
  vi.clearAllMocks();
});

describe("mobile share screen", () => {
  it("copies the share message and the official link", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    const toast = vi.fn();
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    renderShare({ toast });

    expect(screen.getByText("基金看板 FundDesk")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "复制分享文案" }));

    expect(writeText).toHaveBeenCalledWith(APP_SHARE_COPY);
    expect(toast).toHaveBeenCalledWith("分享文案已复制");
    expect(await screen.findByRole("status")).toHaveTextContent("打开微信或 QQ 群，粘贴并发送即可");

    await user.click(screen.getByRole("button", { name: "复制官网链接" }));
    expect(writeText).toHaveBeenLastCalledWith(APP_SHARE_URL);
    expect(await screen.findByRole("status")).toHaveTextContent("官网链接已复制");
  });

  it("opens the native share sheet for WeChat and QQ targets", async () => {
    const user = userEvent.setup();
    const share = vi.fn().mockResolvedValue(undefined);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    Object.defineProperty(navigator, "share", { configurable: true, value: share });
    renderShare();

    await user.click(screen.getByRole("button", { name: "分享到微信、QQ 等" }));

    await waitFor(() => expect(share).toHaveBeenCalledWith({
      title: APP_SHARE_TITLE,
      text: APP_SHARE_BODY,
      url: APP_SHARE_URL
    }));
    expect(screen.getByRole("status")).toHaveTextContent("请选择微信或 QQ");
  });

  it("falls back to copying when the mobile environment cannot open system share", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    const toast = vi.fn();
    Reflect.deleteProperty(navigator, "share");
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    renderShare({ toast });

    await user.click(screen.getByRole("button", { name: "分享到微信、QQ 等" }));

    await waitFor(() => expect(writeText).toHaveBeenCalledWith(APP_SHARE_COPY));
    expect(toast).toHaveBeenCalledWith("已复制分享文案");
    expect(screen.getByRole("status")).toHaveTextContent("已复制分享文案");
  });

  it("does not show an error after the user cancels the share sheet", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    const share = vi.fn().mockRejectedValue({ name: "AbortError" });
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    Object.defineProperty(navigator, "share", { configurable: true, value: share });
    renderShare();

    await user.click(screen.getByRole("button", { name: "分享到微信、QQ 等" }));

    await waitFor(() => expect(share).toHaveBeenCalledOnce());
    expect(writeText).not.toHaveBeenCalled();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
