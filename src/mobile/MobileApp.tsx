import { listen } from "@tauri-apps/api/event";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  authApi,
  formatError,
  isNative,
  type BoardView,
  type IndexRefresh,
  type SyncStatus
} from "../api";
import {
  MobileContext,
  type MobileContextValue,
  type Route,
  type TabId
} from "./context";
import { useOptionalAuth } from "./auth";
import { Icon, Page, Spinner } from "./ui";
import DashboardScreen from "./screens/Dashboard";
import MeScreen from "./screens/Me";
import {
  AboutScreen,
  AppearanceScreen,
  CommunityScreen,
  DataScreen,
  DisclaimerScreen,
  GuideScreen,
  ImportScreen,
  SupportScreen
} from "./screens/DataPages";
import {
  cacheScope,
  readMobileCache,
  writeDraft,
  writeMobileCache
} from "./cache";
import { MOBILE_MIN_REFRESH_GAP_MS, MOBILE_REFRESH_SECONDS } from "./config";
import "./mobile.css";

const FundDetailScreen = lazy(() => import("./screens/FundDetail"));
const MarketScreen = lazy(() => import("./screens/Market"));
const IndexDetailScreen = lazy(() =>
  import("./screens/Market").then((module) => ({ default: module.IndexDetailScreen }))
);
const FuturesScreen = lazy(() => import("./screens/Futures"));
const RedIndexScreen = lazy(() =>
  import("./screens/RedTemperature").then((module) => ({ default: module.RedIndexScreen }))
);
const TemperatureScreen = lazy(() =>
  import("./screens/RedTemperature").then((module) => ({ default: module.TemperatureScreen }))
);
const StockScreen = lazy(() =>
  import("./screens/Tools").then((module) => ({ default: module.StockScreen }))
);
const TableScreen = lazy(() =>
  import("./screens/Tools").then((module) => ({ default: module.TableScreen }))
);
const AddFundScreen = lazy(() =>
  import("./screens/Tools").then((module) => ({ default: module.AddFundScreen }))
);
const HoldingEditorScreen = lazy(() =>
  import("./screens/Tools").then((module) => ({ default: module.HoldingEditorScreen }))
);

const EMPTY_INDICES: IndexRefresh = {
  quotes: [],
  checkedAt: null,
  failed: false,
  incomplete: false
};

function syncEpoch(sync: SyncStatus | null | undefined): number {
  if (sync?.syncedAtUnix) return sync.syncedAtUnix * 1000;
  if (!sync?.syncedAt) return 0;
  const parsed = Date.parse(sync.syncedAt.replace(" ", "T"));
  return Number.isFinite(parsed) ? parsed : 0;
}

const TABS: { id: TabId; label: string; icon: string }[] = [
  { id: "dashboard", label: "看板", icon: "dashboard" },
  { id: "market", label: "行情", icon: "market" },
  { id: "futures", label: "期货", icon: "futures" },
  { id: "me", label: "我的", icon: "me" }
];

function storedTab(): TabId {
  const value = localStorage.getItem("funddesk.mobile.tab");
  return value === "market" || value === "futures" || value === "me" ? value : "dashboard";
}

function TabBar({
  active,
  onChange,
  refreshing
}: {
  active: TabId;
  onChange: (tab: TabId) => void;
  refreshing: boolean;
}) {
  return (
    <nav className="m-tabbar" aria-label="主要导航">
      {TABS.map((tab) => (
        <button
          type="button"
          key={tab.id}
          className={`m-tab ${active === tab.id ? "active" : ""}`}
          aria-current={active === tab.id ? "page" : undefined}
          onClick={() => onChange(tab.id)}
        >
          <span className="m-tab-icon">
            <Icon name={tab.icon} size={22} />
            {tab.id === "dashboard" && refreshing && <i className="m-tab-pulse" />}
          </span>
          <span>{tab.label}</span>
        </button>
      ))}
    </nav>
  );
}

function LoadingSplash({ text = "正在打开基金看板…" }: { text?: string }) {
  return (
    <div className="m-splash">
      <div className="m-splash-mark"><Icon name="dashboard" size={34} /></div>
      <h1>基金看板</h1>
      <p>持仓记录 · 公开行情 · 不连接交易账户</p>
      <Spinner label={text} />
    </div>
  );
}

export default function MobileApp() {
  const auth = useOptionalAuth();
  const scope = cacheScope(auth?.user.id);
  const [cachedSnapshot] = useState(() => readMobileCache(scope));
  const [board, setBoard] = useState<BoardView | null>(cachedSnapshot?.board ?? null);
  const [indices, setIndices] = useState<IndexRefresh>(cachedSnapshot?.indices ?? EMPTY_INDICES);
  const [loading, setLoading] = useState(!cachedSnapshot?.board);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const [toastText, setToastText] = useState("");
  const [systemDark, setSystemDark] = useState(() =>
    window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false
  );
  const [routes, setRoutes] = useState<Route[]>([
    { kind: "tab", tab: storedTab() }
  ]);
  const routesRef = useRef(routes);
  const refreshBusy = useRef(false);
  const lastAttemptAt = useRef(cachedSnapshot?.syncedAt ?? 0);
  const toastTimer = useRef<number | undefined>(undefined);
  const draftTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    routesRef.current = routes;
  }, [routes]);

  const updateBoard = useCallback((next: BoardView) => {
    setBoard(next);
  }, []);

  const toast = useCallback((message: string) => {
    window.clearTimeout(toastTimer.current);
    setToastText(message);
    toastTimer.current = window.setTimeout(() => setToastText(""), 2600);
  }, []);

  const push = useCallback((route: Route) => {
    const next = [...routesRef.current, route];
    setRoutes(next);
    window.history.pushState({ funddeskDepth: next.length }, "");
  }, []);

  const back = useCallback(() => {
    if (routesRef.current.length > 1) window.history.back();
  }, []);

  const selectTab = useCallback((tab: TabId) => {
    localStorage.setItem("funddesk.mobile.tab", tab);
    const current = routesRef.current[routesRef.current.length - 1];
    if (current?.kind === "tab" && current.tab === tab) return;
    push({ kind: "tab", tab });
  }, [push]);

  const refresh = useCallback(async (options?: { silent?: boolean }) => {
    if (refreshBusy.current) return;
    if (Date.now() - lastAttemptAt.current < MOBILE_MIN_REFRESH_GAP_MS) {
      if (!options?.silent) toast("数据刚刚更新过，请稍后再试");
      return;
    }
    lastAttemptAt.current = Date.now();
    refreshBusy.current = true;
    setRefreshing(true);
    try {
      await api.refreshBoard();
      const latest = await api.bootstrap();
      setBoard(latest.board);
      setError("");
      const latestIndices = await api.indices(false);
      if (latestIndices) setIndices(latestIndices);
      const syncedAt = syncEpoch(auth?.sync);
      writeMobileCache(
        scope,
        latest.board,
        latestIndices ?? null,
        Number.isFinite(syncedAt) ? syncedAt : 0,
        auth?.sync.version ?? 0
      );
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      refreshBusy.current = false;
      setRefreshing(false);
    }
  }, [auth?.sync.version, scope, toast]);

  useEffect(() => {
    window.history.replaceState({ funddeskDepth: routesRef.current.length }, "");
    const onPopState = (event: PopStateEvent) => {
      const depth = Number(event.state?.funddeskDepth ?? 1);
      setRoutes((current) => current.slice(0, Math.max(1, Math.min(current.length, depth))));
    };
    window.addEventListener("popstate", onPopState);
    return () => window.removeEventListener("popstate", onPopState);
  }, []);

  useEffect(() => {
    let active = true;
    const unlisteners: (() => void)[] = [];
    void (async () => {
      try {
        const bootstrap = await api.bootstrap();
        if (!active) return;
        setBoard(bootstrap.board);
        setError("");
      } catch (reason) {
        if (active) setError(formatError(reason));
      } finally {
        if (active) setLoading(false);
      }
      if (!active) return;
      if (isNative) {
        const boardListener = await listen<BoardView>("board://updated", (event) => {
          if (active) setBoard(event.payload);
        });
        const indexListener = await listen<IndexRefresh>("market://indices", (event) => {
          if (active) setIndices(event.payload);
        });
        if (!active) {
          boardListener();
          indexListener();
          return;
        }
        unlisteners.push(boardListener, indexListener);
      }
      void refresh({ silent: true });
    })();
    return () => {
      active = false;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [refresh]);

  useEffect(() => {
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!media) return;
    const update = (event: MediaQueryListEvent) => setSystemDark(event.matches);
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);

  const effectiveTheme = board?.settings.theme === "dark"
    || (board?.settings.theme !== "light" && systemDark)
    ? "dark"
    : "light";

  useEffect(() => {
    document.documentElement.dataset.theme = effectiveTheme;
    document.documentElement.style.colorScheme = effectiveTheme;
    document.body.classList.add("funddesk-mobile");
  }, [effectiveTheme]);

  useEffect(() => {
    const interval = MOBILE_REFRESH_SECONDS * 1000;
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh({ silent: true });
    }, interval);
    const onVisible = () => {
      if (document.visibilityState === "visible") void refresh({ silent: true });
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [refresh]);

  useEffect(() => {
    if (!board) return;
    const syncedAt = syncEpoch(auth?.sync);
    writeMobileCache(
      scope,
      board,
      indices,
      Number.isFinite(syncedAt) ? syncedAt : 0,
      auth?.sync.version ?? 0
    );
  }, [auth?.sync.syncedAt, auth?.sync.syncedAtUnix, auth?.sync.version, board, indices, scope]);

  useEffect(() => {
    if (isNative || !auth?.user.id) return;
    const schedule = () => {
      auth.markDirty();
      window.clearTimeout(draftTimer.current);
      draftTimer.current = window.setTimeout(() => {
        void authApi.syncDraft()
          .then((draft) => {
            writeDraft({
              userId: auth.user.id,
              savedAt: Date.now(),
              version: draft.version,
              funds: draft.funds,
              text: draft.text
            });
          })
          .catch(() => undefined);
      }, 1200);
    };
    window.addEventListener("funddesk:dirty", schedule);
    return () => {
      window.removeEventListener("funddesk:dirty", schedule);
      window.clearTimeout(draftTimer.current);
    };
  }, [auth?.user.id]);

  useEffect(() => () => {
    window.clearTimeout(toastTimer.current);
    window.clearTimeout(draftTimer.current);
  }, []);

  const current = routes[routes.length - 1] ?? { kind: "tab", tab: "dashboard" } as Route;
  const tab = current.kind === "tab" ? current.tab : null;

  const context = useMemo<MobileContextValue | null>(() => {
    if (!board) return null;
    return {
      board,
      indices,
      loading,
      refreshing,
      error,
      updateBoard,
      refresh,
      push,
      back,
      selectTab,
      toast
    };
  }, [
    board,
    indices,
    loading,
    refreshing,
    error,
    updateBoard,
    refresh,
    push,
    back,
    selectTab,
    toast
  ]);

  if (loading && !board) {
    return <LoadingSplash />;
  }

  if (!board || !context) {
    return (
      <Page className="m-fatal">
        <div className="m-fatal-card">
          <Icon name="warning" size={30} />
          <h1>看板暂时无法打开</h1>
          <p>{error || "没有取得本地数据，请稍后重试。"}</p>
          <button
            type="button"
            className="m-button primary"
            onClick={() => window.location.reload()}
          >
            重新打开
          </button>
        </div>
      </Page>
    );
  }

  const routeContent = (() => {
    switch (current.kind) {
      case "fund":
        return <FundDetailScreen code={current.code} />;
      case "stock":
        return <StockScreen symbol={current.symbol} title={current.title} />;
      case "index":
        return <IndexDetailScreen code={current.code} />;
      case "red-index":
        return <RedIndexScreen selected={current.selected} />;
      case "temperature":
        return <TemperatureScreen code={current.code} />;
      case "table":
        return <TableScreen />;
      case "add-fund":
        return <AddFundScreen group={current.group} />;
      case "holding":
        return <HoldingEditorScreen code={current.code} />;
      case "data":
        return <DataScreen />;
      case "import":
        return <ImportScreen />;
      case "appearance":
        return <AppearanceScreen />;
      case "about":
        return <AboutScreen />;
      case "disclaimer":
        return <DisclaimerScreen />;
      case "community":
        return <CommunityScreen />;
      case "support":
        return <SupportScreen />;
      case "guide":
        return <GuideScreen />;
      case "tab":
        switch (current.tab) {
          case "market":
            return <MarketScreen />;
          case "futures":
            return <FuturesScreen />;
          case "me":
            return <MeScreen />;
          default:
            return <DashboardScreen />;
        }
    }
  })();

  return (
    <MobileContext.Provider value={context}>
      <div className={`m-app ${tab ? "with-tabbar" : ""}`}>
        {error && (
          <div className="m-global-error">
            <Icon name="warning" size={16} />
            <span>{error}</span>
            <button type="button" onClick={() => void refresh()}>重试</button>
            <button type="button" aria-label="关闭提示" onClick={() => setError("")}>
              <Icon name="close" size={15} />
            </button>
          </div>
        )}
        <main className="m-route" key={`${current.kind}-${routes.length}`}>
          <Suspense fallback={<div className="m-inline-loading"><Spinner label="正在加载页面…" /></div>}>
            {routeContent}
          </Suspense>
        </main>
        {tab && <TabBar active={tab} onChange={selectTab} refreshing={refreshing} />}
        {toastText && <div className="m-toast" role="status">{toastText}</div>}
      </div>
    </MobileContext.Provider>
  );
}
