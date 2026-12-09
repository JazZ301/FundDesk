import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  formatError,
  type BoardView,
  type IndexRefresh
} from "../api";
import {
  MobileContext,
  type MobileContextValue,
  type Route,
  type TabId
} from "./context";
import { Icon, Page, Spinner } from "./ui";
import DashboardScreen from "./screens/Dashboard";
import FundDetailScreen from "./screens/FundDetail";
import MarketScreen, { IndexDetailScreen } from "./screens/Market";
import FuturesScreen from "./screens/Futures";
import MeScreen from "./screens/Me";
import {
  AddFundScreen,
  HoldingEditorScreen,
  StockScreen,
  TableScreen
} from "./screens/Tools";
import {
  AboutScreen,
  AppearanceScreen,
  CommunityScreen,
  DataScreen,
  DisclaimerScreen,
  GuideScreen,
  ImportScreen,
  SupportScreen,
  WidgetScreen
} from "./screens/DataPages";
import { RedIndexScreen, TemperatureScreen } from "./screens/RedTemperature";
import "./mobile.css";

const EMPTY_INDICES: IndexRefresh = {
  quotes: [],
  checkedAt: null,
  failed: false,
  incomplete: false
};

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
      <p>本地持仓 · 公开行情 · 不连接交易账户</p>
      <Spinner label={text} />
    </div>
  );
}

export default function MobileApp() {
  const [board, setBoard] = useState<BoardView | null>(null);
  const [indices, setIndices] = useState<IndexRefresh>(EMPTY_INDICES);
  const [loading, setLoading] = useState(true);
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
  const toastTimer = useRef<number | undefined>(undefined);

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
    const next: Route[] = [{ kind: "tab", tab }];
    setRoutes(next);
    localStorage.setItem("funddesk.mobile.tab", tab);
    window.history.replaceState({ funddeskDepth: 1 }, "");
  }, []);

  const refresh = useCallback(async () => {
    if (refreshBusy.current) return;
    refreshBusy.current = true;
    setRefreshing(true);
    try {
      await api.refreshBoard();
      const latest = await api.bootstrap();
      setBoard(latest.board);
      setError("");
      await api.indices(false);
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      refreshBusy.current = false;
      setRefreshing(false);
    }
  }, []);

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
      void refresh();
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
    if (!board) return;
    const interval = Math.max(5, board.settings.refreshInterval) * 1000;
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, interval);
    const onVisible = () => {
      if (document.visibilityState === "visible") void refresh();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [board, refresh]);

  useEffect(() => {
    if (!board) return;
    void api.refreshAndroidWidget().catch(() => {});
  }, [board, indices.checkedAt]);

  useEffect(() => () => window.clearTimeout(toastTimer.current), []);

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
      case "widget":
        return <WidgetScreen />;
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
          {routeContent}
        </main>
        {tab && <TabBar active={tab} onChange={selectTab} refreshing={refreshing} />}
        {toastText && <div className="m-toast" role="status">{toastText}</div>}
      </div>
    </MobileContext.Provider>
  );
}
