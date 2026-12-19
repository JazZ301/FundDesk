import { cleanup, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView } from "../../api";
import { MobileContext, type MobileContextValue } from "../context";
import type { NativeUpdateController, NativeUpdateState } from "../nativeUpdate";
import { useNativeUpdate } from "../nativeUpdate";
import { AboutScreen, CommunityScreen, VersionNotesScreen } from "./DataPages";
import { HelpScreen } from "./Hubs";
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
    dataDir: "/tmp/funddesk-test",
    updatedAt: "2026-12-12 12:00:00"
  };
}

function updateController(
  state: Partial<NativeUpdateState>,
  actions: Partial<NativeUpdateController> = {}
): NativeUpdateController {
  const base: NativeUpdateState = {
    phase: "idle",
    version: null,
    notes: null,
    bundleSize: null,
    downloaded: 0,
    total: null,
    error: "",
    checkedAt: null
  };
  const next = { ...base, ...state };
  return {
    ...next,
    hasUpdate: next.version != null
      && ["available", "downloading", "ready", "activating", "error"].includes(next.phase),
    checkNow: vi.fn(async () => {}),
    prepareUpdate: vi.fn(async () => {}),
    restartToUpdate: vi.fn(async () => {}),
    ...actions
  };
}

function renderWithUpdate(
  screenComponent: ReactNode,
  nativeUpdate?: NativeUpdateController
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
    nativeUpdate
  };
  return {
    context,
    ...render(
      <MobileContext.Provider value={context}>
        {screenComponent}
      </MobileContext.Provider>
    )
  };
}

describe("mobile update UI", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    document.querySelectorAll("script[data-test-entry]").forEach((script) => script.remove());
  });

  it("shows the web build on the help hub instead of a native update badge", () => {
    const update = updateController({ phase: "ready", version: "1.1.2" });
    renderWithUpdate(<HelpScreen />, update);

    expect(screen.getByText(`版本 ${WEB_BUILD} · 网页版`)).toBeInTheDocument();
    expect(screen.queryByLabelText("有新版本")).not.toBeInTheDocument();
  });

  it("does not expose the native update controller on web", () => {
    const { result } = renderHook(() => useNativeUpdate(false, false));

    expect(result.current).toBeUndefined();
  });

  it("offers restart after the bundle is ready", () => {
    const update = updateController({ phase: "ready", version: "1.1.2" });
    renderWithUpdate(<AboutScreen />, update);

    expect(screen.getByText("新版本 1.1.2 已下载，重启后生效。")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重启以更新" }));
    expect(update.restartToUpdate).toHaveBeenCalledOnce();
  });

  it("shows download progress and disables restart until verification completes", () => {
    const update = updateController({
      phase: "downloading",
      version: "1.1.2",
      downloaded: 512,
      total: 1024,
      bundleSize: 1024
    });
    renderWithUpdate(<AboutScreen />, update);

    expect(screen.getByRole("button", { name: "正在准备更新 50%" })).toBeDisabled();
    expect(screen.getByLabelText("更新下载进度")).toBeInTheDocument();
  });

  it("opens the version notes from the about page", () => {
    const { context } = renderWithUpdate(<AboutScreen />);

    fireEvent.click(screen.getByRole("button", { name: /应用版本说明/ }));

    expect(context.push).toHaveBeenCalledWith({ kind: "version-notes" });
    expect(screen.queryByText(/Tauri 2|Rust 内核/)).not.toBeInTheDocument();
  });

  it("shows the current build and recent changes on the version notes page", () => {
    renderWithUpdate(<VersionNotesScreen />);

    expect(screen.getByText("网页版")).toBeInTheDocument();
    expect(screen.getByText(WEB_BUILD)).toBeInTheDocument();
    expect(screen.getByText("自动刷新间隔调整为 30 秒，手动刷新仍保留 10 秒保护。")).toBeInTheDocument();
    expect(screen.queryByText("v1.0.38")).not.toBeInTheDocument();
    expect(screen.queryByText(/兼容 Android/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Tauri|Rust|WebView|PWA/)).not.toBeInTheDocument();
  });

  it("shows immediate checking feedback and ignores repeated taps", async () => {
    addCurrentEntry("/assets/index-current.js");
    let resolveFetch!: (response: Response) => void;
    const pending = new Promise<Response>((resolve) => {
      resolveFetch = resolve;
    });
    const fetchMock = vi.fn(() => pending);
    vi.stubGlobal("fetch", fetchMock);
    const { context } = renderWithUpdate(<AboutScreen />);

    fireEvent.click(screen.getByRole("button", { name: "检查更新" }));

    expect(screen.getByText("正在检查网页版是否有更新…")).toBeInTheDocument();
    const checkingButton = screen.getByRole("button", { name: "正在检查…" });
    expect(checkingButton).toBeDisabled();
    fireEvent.click(checkingButton);
    expect(fetchMock).toHaveBeenCalledOnce();

    resolveFetch(responseFor("/assets/index-current.js"));
    expect(await screen.findByText("当前已是最新网页版。")).toBeInTheDocument();
    expect(screen.getByText(/上次检查 \d{2}:\d{2}:\d{2}/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重新检查" })).toBeInTheDocument();
    expect(context.toast).toHaveBeenCalledWith("当前已是最新网页版");
  });

  it("offers a refresh when a new web build is deployed", async () => {
    addCurrentEntry("/assets/index-current.js");
    vi.stubGlobal("fetch", vi.fn(async () => responseFor("/assets/index-next.js")));
    const { context } = renderWithUpdate(<AboutScreen />);

    fireEvent.click(screen.getByRole("button", { name: "检查更新" }));

    expect(await screen.findByText("发现新网页版本，刷新页面后生效。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "刷新页面使用新版本" })).toBeInTheDocument();
    expect(context.toast).toHaveBeenCalledWith("发现新网页版本，可刷新页面");
  });

  it("shows an actionable error when the build cannot be checked", async () => {
    addCurrentEntry("/assets/index-current.js");
    vi.stubGlobal("fetch", vi.fn(async () => ({
      ok: false,
      status: 503,
      text: async () => ""
    } as Response)));
    const { context } = renderWithUpdate(<AboutScreen />);

    fireEvent.click(screen.getByRole("button", { name: "检查更新" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("读取网页版本失败（503）");
    expect(screen.getByRole("button", { name: "重新检查" })).toBeInTheDocument();
    expect(context.toast).toHaveBeenCalledWith("检查失败，请稍后重试");
  });

  it("saves the community QR through the shared image API", async () => {
    vi.spyOn(globalThis, "fetch").mockRejectedValue(new Error("offline"));
    class FakeImage {
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      naturalWidth = 32;
      naturalHeight = 32;
      complete = true;
      set src(_value: string) {
        queueMicrotask(() => this.onload?.());
      }
    }
    vi.stubGlobal("Image", FakeImage);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      drawImage: vi.fn()
    } as unknown as CanvasRenderingContext2D);
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL")
      .mockReturnValue("data:image/png;base64,QUJD");
    const save = vi.spyOn(api, "saveMobileImage").mockResolvedValue(true);
    const { context } = renderWithUpdate(<CommunityScreen />);

    const saveButtons = screen.getAllByRole("button", { name: "保存二维码" });
    expect(saveButtons).toHaveLength(2);
    fireEvent.click(saveButtons[0]);

    await waitFor(() => {
      expect(save).toHaveBeenCalledWith("微信交流.png", "QUJD");
    });
    expect(context.toast).toHaveBeenCalledWith("二维码已保存");
  });
});

function addCurrentEntry(path: string) {
  const script = document.createElement("script");
  script.type = "module";
  script.src = path;
  script.dataset.testEntry = "true";
  document.head.appendChild(script);
}

function responseFor(entry: string): Response {
  return {
    ok: true,
    status: 200,
    text: async () => `<!doctype html><html><body><script type="module" src="${entry}"></script></body></html>`
  } as Response;
}
