import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode
} from "react";
import { ApiError, formatError, sipApi } from "../api";
import { useOptionalAuth } from "./auth";
import {
  clearSipCache,
  readSipCache,
  writeSipCache,
  type SipCacheData,
  type SipCacheSnapshot
} from "./sipCache";

export type SipOverviewState = {
  userId: number | null;
  snapshot: SipCacheSnapshot | null;
  loading: boolean;
  refreshing: boolean;
  error: string;
  reauthRequired: boolean;
  offline: boolean;
  capabilityFresh: boolean;
  refresh: (options?: { force?: boolean }) => Promise<void>;
};

const SipOverviewContext = createContext<SipOverviewState | null>(null);

export function useSipOverview(): SipOverviewState | null {
  return useContext(SipOverviewContext);
}

async function fetchSipData(): Promise<SipCacheData> {
  const capability = await sipApi.capability();
  if (!capability.entryEnabled && !capability.existingAccess) {
    return { capability, asOfDate: "", plans: [] };
  }
  const list = await sipApi.plans();
  const details = await Promise.all(
    list.plans.map((summary) => sipApi.plan(summary.planId))
  );
  const plans = list.plans.map((summary, index) => {
    const detail = details[index];
    if (!detail || detail.plan.planId !== summary.planId) {
      throw new Error("定投计划详情与列表不一致，请稍后重试。");
    }
    return { summary, detail };
  });
  return { capability, asOfDate: list.asOfDate, plans };
}

function isNetworkIssue(reason: unknown): boolean {
  if (typeof navigator !== "undefined" && navigator.onLine === false) return true;
  if (reason instanceof ApiError) return reason.status === 0;
  if (reason instanceof TypeError) return true;
  if (reason instanceof Error) {
    return /network|fetch|timeout|网络|超时/i.test(reason.message);
  }
  return false;
}

export function SipProvider({ children }: { children: ReactNode }) {
  const auth = useOptionalAuth();
  const userId = auth?.user.id ?? null;
  const [snapshot, setSnapshot] = useState<SipCacheSnapshot | null>(() => readSipCache(userId));
  const [loading, setLoading] = useState(() => Boolean(userId) && !readSipCache(userId));
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const [reauthRequired, setReauthRequired] = useState(false);
  const [capabilityFresh, setCapabilityFresh] = useState(false);
  const [networkOffline, setNetworkOffline] = useState(false);
  const [browserOffline, setBrowserOffline] = useState(() =>
    typeof navigator !== "undefined" && navigator.onLine === false
  );
  const currentUserId = useRef<number | null>(userId);
  const previousUserId = useRef<number | null>(userId);
  const requestSeq = useRef(0);
  const inFlight = useRef<{ userId: number; promise: Promise<void> } | null>(null);

  const load = useCallback(async (
    targetUserId: number,
    background: boolean,
    force = false
  ) => {
    if (currentUserId.current !== targetUserId) return;
    if (!force && inFlight.current?.userId === targetUserId) {
      return inFlight.current.promise;
    }
    const seq = ++requestSeq.current;
    setRefreshing(true);
    if (!background) setLoading(true);
    const promise = (async () => {
      try {
        const data = await fetchSipData();
        if (currentUserId.current !== targetUserId || requestSeq.current !== seq) return;
        writeSipCache(targetUserId, data);
        setSnapshot({ ...data, savedAt: Date.now() });
        setError("");
        setReauthRequired(false);
        setCapabilityFresh(true);
        setNetworkOffline(false);
      } catch (reason) {
        if (currentUserId.current !== targetUserId || requestSeq.current !== seq) return;
        const status = reason instanceof ApiError ? reason.status : 0;
        if (status === 401) {
          setReauthRequired(true);
          setError("登录状态已失效，请重新登录。");
        } else {
          setError(formatError(reason));
        }
        if (isNetworkIssue(reason)) setNetworkOffline(true);
      } finally {
        if (inFlight.current?.userId === targetUserId && requestSeq.current === seq) {
          inFlight.current = null;
        }
        if (currentUserId.current === targetUserId && requestSeq.current === seq) {
          setRefreshing(false);
          setLoading(false);
        }
      }
    })();
    inFlight.current = { userId: targetUserId, promise };
    return promise;
  }, []);

  useEffect(() => {
    currentUserId.current = userId;
    requestSeq.current += 1;
    inFlight.current = null;
    const previous = previousUserId.current;
    if (previous && previous !== userId) clearSipCache(previous);
    previousUserId.current = userId;
    if (!userId) {
      setSnapshot(null);
      setLoading(false);
      setRefreshing(false);
      setError("");
      setReauthRequired(false);
      setCapabilityFresh(false);
      setNetworkOffline(false);
      return;
    }
    const cached = readSipCache(userId);
    setSnapshot(cached);
    setLoading(!cached);
    setError("");
    setReauthRequired(false);
    setCapabilityFresh(false);
    setNetworkOffline(false);
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
      setBrowserOffline(true);
      setRefreshing(false);
      return;
    }
    void load(userId, Boolean(cached));
  }, [load, userId]);

  useEffect(() => {
    const handleOffline = () => setBrowserOffline(true);
    const handleOnline = () => {
      setBrowserOffline(false);
      const target = currentUserId.current;
      if (target) void load(target, true);
    };
    window.addEventListener("offline", handleOffline);
    window.addEventListener("online", handleOnline);
    return () => {
      window.removeEventListener("offline", handleOffline);
      window.removeEventListener("online", handleOnline);
    };
  }, [load]);

  useEffect(() => {
    if (!userId) return;
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible" && navigator.onLine !== false) {
        void load(userId, true);
      }
    }, 60_000);
    const onVisible = () => {
      if (document.visibilityState === "visible" && navigator.onLine !== false) {
        void load(userId, true);
      }
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [load, userId]);

  const refresh = useCallback(async (options?: { force?: boolean }) => {
    const target = currentUserId.current;
    if (!target) return;
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
      setBrowserOffline(true);
      return;
    }
    await load(target, true, Boolean(options?.force));
  }, [load]);

  const value = useMemo<SipOverviewState>(() => ({
    userId,
    snapshot,
    loading,
    refreshing,
    error,
    reauthRequired,
    offline: browserOffline || networkOffline,
    capabilityFresh,
    refresh
  }), [
    browserOffline,
    capabilityFresh,
    error,
    loading,
    networkOffline,
    reauthRequired,
    refresh,
    refreshing,
    snapshot,
    userId
  ]);

  return (
    <SipOverviewContext.Provider value={value}>
      {children}
    </SipOverviewContext.Provider>
  );
}
