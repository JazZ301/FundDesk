import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BoardView } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import TreemapScreen from "./Treemap";

function renderTreemap() {
  const context: MobileContextValue = {
    board: {} as BoardView,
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
      <TreemapScreen />
    </MobileContext.Provider>
  );
  return context;
}

describe("mobile 大盘云图 screen", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("embeds 52etf.site under the 大盘云图 app bar and goes back", () => {
    const context = renderTreemap();

    expect(screen.getByRole("heading", { name: "大盘云图" })).toBeInTheDocument();
    expect(screen.getByText("52etf.site · 延迟行情 · 非 Level-2")).toBeInTheDocument();
    const frame = screen.getByTitle("大盘云图 · 52etf.site");
    expect(frame.tagName).toBe("IFRAME");
    expect(frame).toHaveAttribute("src", "https://52etf.site/");
    expect(frame).toHaveAttribute("allowfullscreen");
    expect(screen.getByText("正在加载大盘云图…")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(context.back).toHaveBeenCalled();
  });

  it("hides the loading overlay after load and shows the rotate bar", async () => {
    renderTreemap();
    const frame = screen.getByTitle("大盘云图 · 52etf.site");
    expect(screen.queryByText("横屏查看，文字与个股更清楚")).not.toBeInTheDocument();

    fireEvent.load(frame);

    await waitFor(() =>
      expect(screen.queryByText("正在加载大盘云图…")).not.toBeInTheDocument()
    );
    expect(screen.getByText("横屏查看，文字与个股更清楚")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /横屏查看/ })).toBeInTheDocument();
    expect(screen.getByText(/数据来自 52etf\.site（爱盯盘）· 页面内约 8 秒自动刷新/)).toBeInTheDocument();
  });

  it("reloads the iframe from the app bar refresh button", async () => {
    renderTreemap();
    const frame = screen.getByTitle("大盘云图 · 52etf.site");
    fireEvent.load(frame);
    await waitFor(() =>
      expect(screen.queryByText("正在加载大盘云图…")).not.toBeInTheDocument()
    );

    fireEvent.click(screen.getByRole("button", { name: "重新加载大盘云图" }));

    const reloaded = screen.getByTitle("大盘云图 · 52etf.site");
    expect(reloaded).not.toBe(frame);
    expect(screen.getByText("正在加载大盘云图…")).toBeInTheDocument();
  });

  it("opens 52etf.site in a new browser window", () => {
    const openSpy = vi.spyOn(window, "open").mockReturnValue(null);
    renderTreemap();

    fireEvent.click(screen.getByRole("button", { name: "在浏览器打开大盘云图" }));

    expect(openSpy).toHaveBeenCalledWith("https://52etf.site/", "_blank", "noopener,noreferrer");
  });

  it("shows the slow tip after 12 seconds and the failure view after 25 seconds", async () => {
    vi.useFakeTimers();
    renderTreemap();

    expect(screen.queryByText(/加载较慢/)).not.toBeInTheDocument();
    act(() => {
      vi.advanceTimersByTime(12_000);
    });
    expect(screen.getByText("加载较慢，可去浏览器打开")).toBeInTheDocument();
    expect(screen.queryByText("云图暂时打不开")).not.toBeInTheDocument();

    act(() => {
      vi.advanceTimersByTime(13_000);
    });
    expect(screen.getByText("云图暂时打不开")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重试" })).toBeInTheDocument();
    expect(screen.queryByText("正在加载大盘云图…")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(screen.getByText("正在加载大盘云图…")).toBeInTheDocument();
    expect(screen.queryByText("云图暂时打不开")).not.toBeInTheDocument();
  });

  it("recovers from the failure view when the iframe finally loads", () => {
    vi.useFakeTimers();
    renderTreemap();
    act(() => {
      vi.advanceTimersByTime(25_000);
    });
    expect(screen.getByText("云图暂时打不开")).toBeInTheDocument();

    fireEvent.load(screen.getByTitle("大盘云图 · 52etf.site"));
    expect(screen.queryByText("云图暂时打不开")).not.toBeInTheDocument();
    expect(screen.getByText("横屏查看，文字与个股更清楚")).toBeInTheDocument();
  });

  it("renders the embedded page at a 1200px logical width scaled to the stage", () => {
    const original = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get: () => 360
    });
    try {
      renderTreemap();
      const frame = screen.getByTitle("大盘云图 · 52etf.site");
      expect(frame.style.transform).toBe("scale(0.3)");
      expect(parseFloat(frame.style.width)).toBeCloseTo(333.33, 1);
      expect(parseFloat(frame.style.height)).toBeCloseTo(333.33, 1);
    } finally {
      if (original) Object.defineProperty(HTMLElement.prototype, "clientWidth", original);
      else delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
    }
  });

  it("enters a CSS-rotated landscape mode and exits back to the portrait layout", async () => {
    const context = renderTreemap();
    fireEvent.load(screen.getByTitle("大盘云图 · 52etf.site"));

    fireEvent.click(await screen.findByRole("button", { name: /横屏查看/ }));

    const page = document.querySelector(".m-treemap-page");
    expect(page).toHaveClass("m-treemap-forced");
    expect(screen.getByText("横屏模式 · 点返回退出横屏")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(page).not.toHaveClass("m-treemap-forced");
    expect(context.back).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(context.back).toHaveBeenCalled();
  });

  it("leaves the forced landscape mode when the device is actually rotated", async () => {
    renderTreemap();
    fireEvent.load(screen.getByTitle("大盘云图 · 52etf.site"));
    fireEvent.click(await screen.findByRole("button", { name: /横屏查看/ }));
    expect(document.querySelector(".m-treemap-page")).toHaveClass("m-treemap-forced");

    const originalWidth = window.innerWidth;
    const originalHeight = window.innerHeight;
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 844 });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 390 });
    act(() => {
      window.dispatchEvent(new Event("resize"));
    });
    expect(document.querySelector(".m-treemap-page")).not.toHaveClass("m-treemap-forced");
    Object.defineProperty(window, "innerWidth", { configurable: true, value: originalWidth });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: originalHeight });
  });
});
