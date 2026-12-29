import { listen } from "@tauri-apps/api/event";
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState
} from "react";
import {
  ApiError,
  api,
  authApi,
  formatError,
  isNative,
  type BoardView,
  type IndexQuote,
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
import { Banner, BottomSheet, Button, Icon, Page, Spinner } from "./ui";
import DashboardScreen from "./screens/Dashboard";
import MeScreen from "./screens/Me";
import {
  DRAFT_CLEARED_EVENT,
  cacheScope,
  clearDraft,
  readDraft,
  readMobileCache,
  writeDraft,
  writeMobileCache
} from "./cache";
import { MOBILE_MIN_REFRESH_GAP_MS, MOBILE_REFRESH_SECONDS } from "./config";
import { SipProvider } from "./sipContext";
import {
  applyMobileTheme,
  MOBILE_THEME_CHANGE_EVENT,
  readStoredMobileTheme,
  resolveMobileTheme,
  type MobileThemeSetting
} from "./theme";
import { useNativeUpdate } from "./nativeUpdate";
import "./mobile.css";

const FundDetailScreen = lazy(() => import("./screens/FundDetail"));
const MarketScreen = lazy(() => import("./screens/Market"));
const IndexDetailScreen = lazy(() =>
  import("./screens/Market").then((module) => ({ default: module.IndexDetailScreen }))
);
const TreemapScreen = lazy(() => import("./screens/Treemap"));
const FuturesScreen = lazy(() => import("./screens/Futures"));
const FuturesDetailScreen = lazy(() =>
  import("./screens/Futures").then((module) => ({ default: module.FuturesDetailScreen }))
);
const RedIndexScreen = lazy(() =>
  import("./screens/RedTemperature").then((module) => ({ default: module.RedIndexScreen }))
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
// 二级页面按需加载，减少首屏入口包体积；启动后空闲时再预取并交由 SW 缓存。
const AccountScreen = lazy(() => import("./screens/Account"));
const HelpScreen = lazy(() =>
  import("./screens/Hubs").then((module) => ({ default: module.HelpScreen }))
);
const SocialScreen = lazy(() =>
  import("./screens/Hubs").then((module) => ({ default: module.SocialScreen }))
);
const AboutScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.AboutScreen }))
);
const AppearanceScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.AppearanceScreen }))
);
const CommunityScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.CommunityScreen }))
);
const DataScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.DataScreen }))
);
const DisclaimerScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.DisclaimerScreen }))
);
const GuideScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.GuideScreen }))
);
const ShareScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.ShareScreen }))
);
const SupportScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.SupportScreen }))
);
const VersionNotesScreen = lazy(() =>
  import("./screens/DataPages").then((module) => ({ default: module.VersionNotesScreen }))
);
const SipPlansScreen = lazy(() => import("./screens/SipPlans"));
const SipPlanNewScreen = lazy(() => import("./screens/SipPlanNew"));
const SipPlanDetailScreen = lazy(() => import("./screens/SipPlanDetail"));
const SipBatchDetailScreen = lazy(() => import("./screens/SipBatchDetail"));

const EMPTY_INDICES: IndexRefresh = {
  quotes: [],
  checkedAt: null,
  failed: false,
  incomplete: false
};

const ASIAN_INDEX_CODES = ["jpN225", "krKS11"] as const;

function mergeAsianIndices(previous: IndexQuote[], incoming: IndexQuote[]): IndexQuote[] {
  const merged: IndexQuote[] = [];
  for (const code of ASIAN_INDEX_CODES) {
    const quote = incoming.find((item) => item.index === code)
      ?? previous.find((item) => item.index === code);
    if (quote) merged.push(quote);
  }
  return merged;
}

function syncEpoch(sync: SyncStatus | null | undefined): number {
  if (sync?.syncedAtUnix) return sync.syncedAtUnix * 1000;
  if (!sync?.syncedAt) return 0;
  const parsed = Date.parse(sync.syncedAt.replace(" ", "T"));
  return Number.isFinite(parsed) ? parsed : 0;
}

function prefetchSecondaryScreens() {
  const load = () => {
    void Promise.allSettled([
      import("./screens/Account"),
      import("./screens/Hubs"),
      import("./screens/DataPages"),
      import("./screens/SipPlans"),
      import("./screens/SipPlanNew"),
      import("./screens/SipPlanDetail"),
      import("./screens/SipBatchDetail")
    ]);
  };
  if (!("serviceWorker" in navigator)) {
    load();
    return;
  }
  const waitForController = async () => {
    try {
      await navigator.serviceWorker.ready;
      if (!navigator.serviceWorker.controller) {
        await new Promise<void>((resolve) => {
          const timer = window.setTimeout(resolve, 2000);
          navigator.serviceWorker.addEventListener("controllerchange", () => {
            window.clearTimeout(timer);
            resolve();
          }, { once: true });
        });
      }
    } catch {
      // 不支持或注册失败时仍然预取，由浏览器 HTTP 缓存兜底。
    }
  };
  void Promise.race([
    waitForController(),
    new Promise<void>((resolve) => window.setTimeout(resolve, 2500))
  ]).then(load);
}

type DraftRecovery = {
  text: string;
  version: number;
  savedAt: number;
  currentVersion: number;
};

function formatDraftTime(value: number): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "时间未知";
  return date.toLocaleString("zh-CN", { hour12: false });
}

const TABS: { id: TabId; label: string; icon: string }[] = [
  { id: "dashboard", label: "看板", icon: "dashboard" },
  { id: "market", label: "行情", icon: "market" },
  { id: "futures", label: "期货", icon: "futures" },
  { id: "me", label: "我的", icon: "me" }
];

function routeKey(route: Route): string {
  switch (route.kind) {
    case "tab":
      return `tab:${route.tab}`;
    case "fund":
      return `fund:${route.code}`;
    case "stock":
      return `stock:${route.symbol}`;
    case "index":
      return `index:${route.code}`;
    case "futures":
      return `futures:${route.symbol}`;
    case "red-index":
      return `red-index:${route.selected ?? ""}`;
    case "add-fund":
      return `add-fund:${route.group ?? ""}`;
    case "holding":
      return `holding:${route.code}`;
    case "sip-plan-new":
      return `sip-plan-new:${route.fundCode ?? ""}`;
    case "sip-plan-detail":
      return `sip-plan-detail:${route.planId}`;
    case "sip-batch-detail":
      return `sip-batch-detail:${route.planId}:${route.effectiveDate}`;
    default:
      return route.kind;
  }
}

function storedTab(): TabId {
  const value = localStorage.getItem("funddesk.mobile.tab");
  return value === "market" || value === "futures" || value === "me" ? value : "dashboard";
}

function TabBar({
  active,
  onChange,
  refreshing,
  syncAttention
}: {
  active: TabId;
  onChange: (tab: TabId) => void;
  refreshing: boolean;
  syncAttention: boolean;
}) {
  return (
    <nav className="m-tabbar" aria-label="主要导航">
      {TABS.map((tab) => (
        <button
          type="button"
          key={tab.id}
          className={`m-tab ${active === tab.id ? "active" : ""}`}
          aria-current={active === tab.id ? "page" : undefined}
          aria-label={tab.id === "me" && syncAttention ? `${tab.label}，有未同步修改` : undefined}
          onClick={() => onChange(tab.id)}
        >
          <span className="m-tab-icon">
            <Icon name={tab.icon} size={22} />
            {tab.id === "dashboard" && refreshing && <i className="m-tab-pulse" />}
            {tab.id === "me" && syncAttention && <i className="m-tab-dot" />}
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
  const [asianIndices, setAsianIndices] = useState<IndexQuote[]>(cachedSnapshot?.asianIndices ?? []);
  const asianIndicesRef = useRef<IndexQuote[]>(asianIndices);
  const [loading, setLoading] = useState(!cachedSnapshot?.board);
  const [bootstrapped, setBootstrapped] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const [toastText, setToastText] = useState("");
  const [systemDark, setSystemDark] = useState(() =>
    window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false
  );
  const [themeSetting, setThemeSetting] = useState<MobileThemeSetting>(() =>
    readStoredMobileTheme()
  );
  const [routes, setRoutes] = useState<Route[]>([
    { kind: "tab", tab: storedTab() }
  ]);
  const [draftRecovery, setDraftRecovery] = useState<DraftRecovery | null>(null);
  const [draftSheetOpen, setDraftSheetOpen] = useState(false);
  const [recoveringDraft, setRecoveringDraft] = useState(false);
  const [syncNoticeVersion, setSyncNoticeVersion] = useState(0);
  const [syncReminderDismissed, setSyncReminderDismissed] = useState(false);
  const nativeUpdate = useNativeUpdate(Boolean(board) && !loading);
  const routesRef = useRef(routes);
  const refreshBusy = useRef(false);
  const lastAttemptAt = useRef(cachedSnapshot?.syncedAt ?? 0);
  const toastTimer = useRef<number | undefined>(undefined);
  const draftTimer = useRef<number | undefined>(undefined);
  const draftChecked = useRef(false);
  const scrollPositions = useRef<Map<string, number>>(new Map());
  const activeRouteKey = useRef(routeKey(routes[0]));

  useEffect(() => {
    routesRef.current = routes;
  }, [routes]);

  useEffect(() => {
    asianIndicesRef.current = asianIndices;
  }, [asianIndices]);

  const boardRevision = useRef(0);
  const updateBoard = useCallback((next: BoardView) => {
    boardRevision.current += 1;
    setBoard(next);
  }, []);
  const prefetchedSecondary = useRef(false);

  useEffect(() => {
    if (loading || prefetchedSecondary.current) return;
    prefetchedSecondary.current = true;
    const timer = window.setTimeout(prefetchSecondaryScreens, 900);
    return () => window.clearTimeout(timer);
  }, [loading]);

  const toast = useCallback((message: string) => {
    window.clearTimeout(toastTimer.current);
    setToastText(message);
    toastTimer.current = window.setTimeout(() => setToastText(""), 2600);
  }, []);

  useEffect(() => {
    const onSynced = (event: Event) => {
      const version = (event as CustomEvent<{ version?: number }>).detail?.version;
      if (Number.isFinite(version)) setSyncNoticeVersion(Number(version));
    };
    window.addEventListener("funddesk:synced", onSynced);
    return () => window.removeEventListener("funddesk:synced", onSynced);
  }, []);

  const rememberScroll = useCallback(() => {
    const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
    if (scroller) scrollPositions.current.set(activeRouteKey.current, scroller.scrollTop);
  }, []);

  const push = useCallback((route: Route) => {
    rememberScroll();
    const next = [...routesRef.current, route];
    setRoutes(next);
    window.history.pushState({ funddeskDepth: next.length }, "");
  }, [rememberScroll]);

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
      const startRevision = boardRevision.current;
      const refreshed = await api.refreshBoard();
      // 网页端 refresh_board 已返回刷新后的看板；桌面端命令仍返回空值，此时按原逻辑再取一次看板。
      // 若刷新期间本机有其他修改，也再取一次最新看板，避免覆盖本机编辑。
      const latestBoard = refreshed
        && Array.isArray(refreshed.rows)
        && boardRevision.current === startRevision
        ? refreshed
        : (await api.bootstrap()).board;
      setBoard(latestBoard);
      setError("");
      const [latestIndices, asianQuotes] = await Promise.all([
        api.indices(false),
        api.asianIndices().catch(() => null)
      ]);
      if (latestIndices) setIndices(latestIndices);
      const latestAsian = asianQuotes && asianQuotes.length > 0
        ? mergeAsianIndices(asianIndicesRef.current, asianQuotes)
        : null;
      if (latestAsian) {
        asianIndicesRef.current = latestAsian;
        setAsianIndices(latestAsian);
      }
      const syncedAt = syncEpoch(auth?.sync);
      writeMobileCache(
        scope,
        latestBoard,
        latestIndices ?? null,
        Number.isFinite(syncedAt) ? syncedAt : 0,
        auth?.sync.version ?? 0,
        latestAsian ?? undefined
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
      rememberScroll();
      const depth = Number(event.state?.funddeskDepth ?? 1);
      setRoutes((current) => current.slice(0, Math.max(1, Math.min(current.length, depth))));
    };
    window.addEventListener("popstate", onPopState);
    return () => window.removeEventListener("popstate", onPopState);
  }, [rememberScroll]);

  useEffect(() => {
    let active = true;
    const unlisteners: (() => void)[] = [];
    // 已有本地缓存且本次会自动刷新时，直接由 refresh_board 返回最新看板，省掉一次 bootstrap 请求；
    // 冷启动、桌面端或距离上次刷新太近时仍走原有 bootstrap 流程。
    const refreshOnlyBoot = !isNative
      && Boolean(cachedSnapshot?.board)
      && Date.now() - lastAttemptAt.current >= MOBILE_MIN_REFRESH_GAP_MS;
    void (async () => {
      try {
        if (!refreshOnlyBoot) {
          const bootstrap = await api.bootstrap();
          if (!active) return;
          setBoard(bootstrap.board);
        }
        if (active) setError("");
      } catch (reason) {
        if (active) setError(formatError(reason));
      } finally {
        if (active) {
          setLoading(false);
          setBootstrapped(true);
        }
      }
      if (!active) return;
      if (isNative) {
        const boardListener = await listen<BoardView>("board://updated", (event) => {
          if (active) updateBoard(event.payload);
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

  useEffect(() => {
    const syncStoredTheme = () => setThemeSetting(readStoredMobileTheme());
    window.addEventListener(MOBILE_THEME_CHANGE_EVENT, syncStoredTheme);
    window.addEventListener("storage", syncStoredTheme);
    return () => {
      window.removeEventListener(MOBILE_THEME_CHANGE_EVENT, syncStoredTheme);
      window.removeEventListener("storage", syncStoredTheme);
    };
  }, []);

  // 外观只保存在本机浏览器，不跟随账号看板的主题配置，云端同步或恢复也不会覆盖。
  const effectiveTheme = resolveMobileTheme(themeSetting, systemDark);

  useEffect(() => {
    applyMobileTheme(effectiveTheme);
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
      auth?.sync.version ?? 0,
      asianIndices
    );
  }, [auth?.sync.syncedAt, auth?.sync.syncedAtUnix, auth?.sync.version, board, indices, asianIndices, scope]);

  useEffect(() => {
    if (isNative || !auth?.user.id) return;
    const schedule = () => {
      auth.markDirty();
      setSyncReminderDismissed(false);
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

  useEffect(() => {
    const onDraftCleared = () => {
      setDraftRecovery(null);
      setDraftSheetOpen(false);
    };
    window.addEventListener(DRAFT_CLEARED_EVENT, onDraftCleared);
    return () => window.removeEventListener(DRAFT_CLEARED_EVENT, onDraftCleared);
  }, []);

  useEffect(() => {
    if (isNative || draftChecked.current || !bootstrapped || !auth?.user.id || !board) return;
    const draft = readDraft(auth.user.id);
    if (!draft) {
      draftChecked.current = true;
      return;
    }
    draftChecked.current = true;
    let cancelled = false;
    void authApi.syncDraft()
      .then((current) => {
        if (cancelled) return;
        if (current.text === draft.text) {
          clearDraft(auth.user.id);
          return;
        }
        if (current.dirty) {
          // 服务端工作区本身还有未同步修改，说明它比草稿新；草稿只是旧快照，直接丢弃。
          clearDraft(auth.user.id);
          return;
        }
        setDraftRecovery({
          text: draft.text,
          version: draft.version,
          savedAt: draft.savedAt,
          currentVersion: current.version
        });
        setDraftSheetOpen(true);
      })
      .catch(() => {
        if (!cancelled) draftChecked.current = false;
      });
    return () => {
      cancelled = true;
    };
  }, [auth?.user.id, board, bootstrapped]);

  const restoreDraft = useCallback(async () => {
    if (!auth || !draftRecovery || recoveringDraft) return;
    setRecoveringDraft(true);
    try {
      const restore = (force: boolean) => authApi.syncRestore(
        draftRecovery.text,
        draftRecovery.currentVersion,
        force
      );
      let result;
      try {
        result = await restore(false);
      } catch (reason) {
        if (!(reason instanceof ApiError) || reason.status !== 409) throw reason;
        if (!window.confirm("云端已有更新。恢复草稿会覆盖当前工作区，云端备份仍保留。确定继续吗？")) {
          return;
        }
        result = await restore(true);
      }
      updateBoard(result.board);
      auth.setSync(result.sync);
      clearDraft(auth.user.id);
      setDraftRecovery(null);
      setDraftSheetOpen(false);
      setSyncReminderDismissed(false);
      toast("已恢复本机草稿，请同步到云端");
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setRecoveringDraft(false);
    }
  }, [auth, draftRecovery, recoveringDraft, toast, updateBoard]);

  const discardDraft = useCallback(() => {
    if (!auth) return;
    clearDraft(auth.user.id);
    setDraftRecovery(null);
    setDraftSheetOpen(false);
    toast("已放弃本机草稿");
  }, [auth, toast]);

  const dismissSyncReminder = useCallback(() => {
    setSyncReminderDismissed(true);
  }, []);

  const showSyncReminder = useCallback(() => {
    setSyncReminderDismissed(false);
  }, []);

  const openDraftRecovery = useCallback(() => {
    setDraftSheetOpen(true);
  }, []);

  useEffect(() => {
    setSyncReminderDismissed(false);
  }, [auth?.user.id]);

  useEffect(() => () => {
    window.clearTimeout(toastTimer.current);
    window.clearTimeout(draftTimer.current);
  }, []);

  const current = routes[routes.length - 1] ?? { kind: "tab", tab: "dashboard" } as Route;
  const tab = current.kind === "tab" ? current.tab : null;
  const currentRouteKey = routeKey(current);

  useLayoutEffect(() => {
    activeRouteKey.current = currentRouteKey;
    const target = scrollPositions.current.get(currentRouteKey) ?? 0;
    if (target <= 0) return;
    let cancelled = false;
    let frames = 0;
    const apply = () => {
      if (cancelled) return;
      const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
      if (scroller) {
        scroller.scrollTop = target;
        if (Math.abs(scroller.scrollTop - target) <= 1) return;
      }
      frames += 1;
      if (frames < 40) window.requestAnimationFrame(apply);
    };
    window.requestAnimationFrame(apply);
    const timer = window.setTimeout(() => {
      if (cancelled) return;
      const scroller = document.querySelector<HTMLElement>(".m-route .m-scroll");
      if (scroller) scroller.scrollTop = target;
    }, 360);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [currentRouteKey]);

  const context = useMemo<MobileContextValue | null>(() => {
    if (!board) return null;
    return {
      board,
      indices,
      asianIndices,
      loading,
      refreshing,
      error,
      updateBoard,
      refresh,
      push,
      back,
      selectTab,
      toast,
      syncNoticeVersion,
      syncReminderDismissed,
      dismissSyncReminder,
      showSyncReminder,
      draftRecoveryPending: Boolean(draftRecovery),
      openDraftRecovery,
      nativeUpdate
    };
  }, [
    board,
    indices,
    asianIndices,
    loading,
    refreshing,
    error,
    updateBoard,
    refresh,
    push,
    back,
    selectTab,
    toast,
    syncNoticeVersion,
    syncReminderDismissed,
    dismissSyncReminder,
    showSyncReminder,
    draftRecovery,
    openDraftRecovery,
    nativeUpdate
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
          <p>{error || (isNative ? "没有取得本机数据，请稍后重试。" : "没有取得账号数据，请稍后重试。")}</p>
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
      case "treemap":
        return <TreemapScreen />;
      case "futures":
        return <FuturesDetailScreen symbol={current.symbol} title={current.title} quote={current.quote} />;
      case "red-index":
        return <RedIndexScreen selected={current.selected} />;
      case "table":
        return <TableScreen />;
      case "add-fund":
        return <AddFundScreen group={current.group} />;
      case "holding":
        return <HoldingEditorScreen code={current.code} />;
      case "data":
        return <DataScreen />;
      case "account":
        return <AccountScreen />;
      case "help":
        return <HelpScreen />;
      case "social":
        return <SocialScreen />;
      case "appearance":
        return <AppearanceScreen />;
      case "about":
        return <AboutScreen />;
      case "version-notes":
        return <VersionNotesScreen />;
      case "disclaimer":
        return <DisclaimerScreen />;
      case "community":
        return <CommunityScreen />;
      case "share":
        return <ShareScreen />;
      case "support":
        return <SupportScreen />;
      case "guide":
        return <GuideScreen />;
      case "sip-plans":
        return <SipPlansScreen />;
      case "sip-plan-new":
        return <SipPlanNewScreen fundCode={current.fundCode} />;
      case "sip-plan-detail":
        return <SipPlanDetailScreen planId={current.planId} />;
      case "sip-batch-detail":
        return (
          <SipBatchDetailScreen
            planId={current.planId}
            effectiveDate={current.effectiveDate}
          />
        );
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

  const showSyncBanner = Boolean(auth && !isNative && draftRecovery);
  const syncAttention = Boolean(auth && !isNative && (draftRecovery || auth.sync.dirty || auth.sync.version === 0));

  return (
    <MobileContext.Provider value={context}>
      <SipProvider>
        <div className={`m-app ${tab ? "with-tabbar" : ""} ${current.kind === "treemap" ? "m-app-treemap" : ""}`}>
        {(error || showSyncBanner) && (
          <div className="m-global-stack">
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
            {showSyncBanner && (
              <div className="m-global-sync" role="status">
                <Icon name="warning" size={16} />
                <span>本机有未同步草稿待处理</span>
                <button
                  type="button"
                  onClick={openDraftRecovery}
                >
                  处理
                </button>
              </div>
            )}
          </div>
        )}
        <main className="m-route" key={`${current.kind}-${routes.length}`}>
          <Suspense fallback={<div className="m-inline-loading"><Spinner label="正在加载页面…" /></div>}>
            {routeContent}
          </Suspense>
        </main>
        {tab && (
          <TabBar
            active={tab}
            onChange={selectTab}
            refreshing={refreshing}
            syncAttention={syncAttention}
          />
        )}
        {toastText && <div className="m-toast" role="status">{toastText}</div>}
        <BottomSheet
          open={draftSheetOpen && Boolean(draftRecovery)}
          onClose={() => setDraftSheetOpen(false)}
          title="发现本机未同步草稿"
          subtitle={draftRecovery ? `保存于 ${formatDraftTime(draftRecovery.savedAt)}` : undefined}
        >
          {draftRecovery && (
            <>
              <Banner tone="warn">
                {draftRecovery.version < draftRecovery.currentVersion
                  ? `本机草稿基于云端版本 ${draftRecovery.version}，当前云端已到版本 ${draftRecovery.currentVersion}。恢复会用草稿覆盖当前工作区，云端备份仍保留。`
                  : "本机草稿尚未写入云端。恢复后会回到当前工作区，仍需点击「同步到云端」才会生成云端版本。"}
              </Banner>
              <div className="m-button-row">
                <Button onClick={discardDraft}>放弃草稿</Button>
                <Button variant="primary" disabled={recoveringDraft} onClick={() => void restoreDraft()}>
                  {recoveringDraft ? "正在恢复…" : "恢复草稿"}
                </Button>
              </div>
            </>
          )}
        </BottomSheet>
        </div>
      </SipProvider>
    </MobileContext.Provider>
  );
}
