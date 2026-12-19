import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView } from "../../api";
import { MOBILE_THEME_STORAGE_KEY } from "../theme";
import { MobileContext, type MobileContextValue } from "../context";
import { AppearanceScreen } from "./DataPages";

function boardView(theme: string, refreshInterval = 30): BoardView {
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
      theme,
      refreshInterval,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["code", "name", "value"],
    visibleColumns: ["code", "name", "value"],
    detailTabs: ["estimate"],
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-12 12:00:00"
  };
}

function setSystemDark(dark: boolean) {
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: vi.fn((query: string) => ({
      matches: query === "(prefers-color-scheme: dark)" ? dark : false,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false
    }))
  });
}

function renderAppearance(board: BoardView, overrides: Partial<MobileContextValue> = {}) {
  const context: MobileContextValue = {
    board,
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
  const view = render(
    <MobileContext.Provider value={context}>
      <AppearanceScreen />
    </MobileContext.Provider>
  );
  return { context, view };
}

describe("AppearanceScreen", () => {
  beforeEach(() => {
    document.head.innerHTML = "";
    document.documentElement.removeAttribute("data-theme");
    document.documentElement.style.colorScheme = "";
    localStorage.clear();
    setSystemDark(false);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("previews an explicit theme immediately and restores it when discarded", () => {
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "light");
    setSystemDark(true);
    const { view } = renderAppearance(boardView("dark"));

    fireEvent.click(screen.getByRole("tab", { name: "白色" }));
    expect(document.documentElement.dataset.theme).toBe("light");

    fireEvent.click(screen.getByRole("tab", { name: "黑色" }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(localStorage.getItem(MOBILE_THEME_STORAGE_KEY)).toBe("light");

    view.unmount();
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("uses the locally stored theme instead of the account board theme", () => {
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "dark");
    renderAppearance(boardView("light"));

    expect(screen.getByRole("tab", { name: "黑色" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tab", { name: "白色" })).toHaveAttribute("aria-selected", "false");
  });

  it("saves the theme locally without updating the board or triggering sync", () => {
    const saveSettings = vi.spyOn(api, "saveSettings");
    const dirty = vi.fn();
    window.addEventListener("funddesk:dirty", dirty);
    const { context } = renderAppearance(boardView("light", 15));

    fireEvent.click(screen.getByRole("tab", { name: "黑色" }));
    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));

    expect(api.saveSettings).not.toHaveBeenCalled();
    expect(saveSettings).not.toHaveBeenCalled();
    expect(dirty).not.toHaveBeenCalled();
    expect(context.updateBoard).not.toHaveBeenCalled();
    expect(context.toast).toHaveBeenCalledWith("外观设置已保存");
    expect(context.back).toHaveBeenCalled();
    expect(localStorage.getItem(MOBILE_THEME_STORAGE_KEY)).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    window.removeEventListener("funddesk:dirty", dirty);
  });

  it("follows the phone theme only in system mode", () => {
    setSystemDark(true);
    renderAppearance(boardView("light"));

    fireEvent.click(screen.getByRole("tab", { name: "跟随系统" }));
    expect(document.documentElement.dataset.theme).toBe("dark");

    fireEvent.click(screen.getByRole("button", { name: "保存设置" }));
    expect(localStorage.getItem(MOBILE_THEME_STORAGE_KEY)).toBe("system");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });
});
