import { useCallback, useEffect, useRef, useState } from "react";
import { ApiError, authApi, type AuthPayload, type SyncStatus } from "../api";
import { AuthContext } from "./auth";
import { clearAllMobileCaches, readStoredSession, writeStoredSession } from "./cache";
import { clearSipCache } from "./sipCache";
import MobileApp from "./MobileApp";
import AuthScreen from "./screens/AuthScreen";
import ChangePasswordScreen from "./screens/ChangePasswordScreen";
import { Icon, Page, Spinner } from "./ui";

export default function AuthGate() {
  const [initialSession] = useState<AuthPayload | null>(() => readStoredSession());
  const [payload, setPayload] = useState<AuthPayload | null>(initialSession);
  const [loading, setLoading] = useState(!initialSession);
  const [error, setError] = useState("");
  const [syncBusy, setSyncBusy] = useState(false);
  const [offline, setOffline] = useState(() =>
    typeof navigator !== "undefined" ? !navigator.onLine : false
  );
  const previousUserId = useRef<number | null>(initialSession?.user.id ?? null);

  const accept = useCallback((next: AuthPayload) => {
    setPayload(next);
    setError("");
  }, []);

  useEffect(() => {
    const currentUserId = payload?.user.id ?? null;
    if (previousUserId.current && previousUserId.current !== currentUserId) {
      clearSipCache(previousUserId.current);
    }
    previousUserId.current = currentUserId;
  }, [payload?.user.id]);

  useEffect(() => {
    if (payload) writeStoredSession(payload);
  }, [payload]);

  const clearLocalAccountData = useCallback(() => {
    clearAllMobileCaches();
  }, []);

  const load = useCallback(async () => {
    try {
      const next = await authApi.me();
      accept(next);
    } catch (reason) {
      const status = reason instanceof ApiError ? reason.status : 0;
      const message = reason instanceof Error ? reason.message : "账号状态读取失败。";
      if (status === 401 || status === 403) {
        clearLocalAccountData();
        setPayload(null);
        setError(status === 403 ? message : "");
      } else {
        setError(message);
      }
    } finally {
      setLoading(false);
    }
  }, [accept, clearLocalAccountData]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const unauthorized = (event: Event) => {
      const message = (event as CustomEvent<{ message?: string }>).detail?.message;
      clearLocalAccountData();
      setPayload(null);
      setError(message ?? "");
    };
    const passwordChange = () => {
      void load();
    };
    window.addEventListener("funddesk:unauthorized", unauthorized);
    window.addEventListener("funddesk:password-change", passwordChange);
    return () => {
      window.removeEventListener("funddesk:unauthorized", unauthorized);
      window.removeEventListener("funddesk:password-change", passwordChange);
    };
  }, [clearLocalAccountData, load]);

  useEffect(() => {
    const online = () => {
      setOffline(false);
      if (!payload) void load();
    };
    const handleOffline = () => setOffline(true);
    window.addEventListener("online", online);
    window.addEventListener("offline", handleOffline);
    return () => {
      window.removeEventListener("online", online);
      window.removeEventListener("offline", handleOffline);
    };
  }, [load, payload]);

  const refresh = useCallback(async () => {
    if (!payload) return;
    const next = await authApi.me();
    accept(next);
  }, [accept, payload]);

  const setSync = useCallback((sync: SyncStatus) => {
    setPayload((current) => current ? { ...current, sync } : current);
  }, []);

  const markDirty = useCallback(() => {
    setPayload((current) => current
      ? { ...current, sync: { ...current.sync, dirty: true } }
      : current);
  }, []);

  const signOut = useCallback(async () => {
    clearLocalAccountData();
    try {
      await authApi.logout();
    } catch {
      // 会话可能已过期，仍然回到登录页。
    }
    setPayload(null);
  }, [clearLocalAccountData]);

  if (loading) {
    return (
      <Page className="m-auth-loading">
        <div className="m-splash-mark"><Icon name="lock" size={30} /></div>
        <h1>基金看板</h1>
        <Spinner label="正在检查登录状态…" />
      </Page>
    );
  }

  if (!payload) {
    return (
      <>
        {error && <div className="m-auth-error-float">{error}</div>}
        <AuthScreen onAuthenticated={accept} />
      </>
    );
  }

  if (payload.mustChangePassword || payload.user.mustChangePassword) {
    return (
      <ChangePasswordScreen
        forced
        onDone={async () => {
          await load();
        }}
      />
    );
  }

  return (
    <AuthContext.Provider
      value={{
        user: payload.user,
        sync: payload.sync,
        offline,
        syncBusy,
        payload,
        setSyncBusy,
        refresh,
        setSync,
        markDirty,
        signOut
      }}
    >
      <MobileApp />
    </AuthContext.Provider>
  );
}
