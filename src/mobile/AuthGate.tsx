import { useCallback, useEffect, useState } from "react";
import { ApiError, authApi, type AuthPayload, type SyncStatus } from "../api";
import { AuthContext } from "./auth";
import { readCachedUser, writeCachedUser } from "./cache";
import MobileApp from "./MobileApp";
import AuthScreen from "./screens/AuthScreen";
import ChangePasswordScreen from "./screens/ChangePasswordScreen";
import { Icon, Page, Spinner } from "./ui";

const EMPTY_SYNC: SyncStatus = {
  version: 0,
  syncedAt: null,
  syncedAtUnix: null,
  dirty: false,
  funds: 0,
  bytes: 0,
  snapshotCount: 0
};

export default function AuthGate() {
  const [payload, setPayload] = useState<AuthPayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [offline, setOffline] = useState(false);
  const [error, setError] = useState("");

  const accept = useCallback((next: AuthPayload) => {
    setPayload(next);
    setOffline(false);
    setError("");
    writeCachedUser(next.user);
  }, []);

  const load = useCallback(async () => {
    try {
      const next = await authApi.me();
      accept(next);
    } catch (reason) {
      const status = reason instanceof ApiError ? reason.status : 0;
      const message = reason instanceof Error ? reason.message : "账号状态读取失败。";
      if (status === 401 || status === 403) {
        setPayload(null);
        setOffline(false);
        writeCachedUser(null);
        setError(status === 403 ? message : "");
      } else if (status === 0 || status >= 500) {
        const cached = readCachedUser();
        if (cached) {
          setPayload({
            user: cached,
            sync: EMPTY_SYNC,
            mustChangePassword: false
          });
          setOffline(true);
          setError("");
        } else {
          setError(message);
        }
      } else {
        setError(message);
      }
    } finally {
      setLoading(false);
    }
  }, [accept]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const unauthorized = (event: Event) => {
      const message = (event as CustomEvent<{ message?: string }>).detail?.message;
      setPayload(null);
      setOffline(false);
      writeCachedUser(null);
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
  }, [load]);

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
    try {
      await authApi.logout();
    } catch {
      // 会话可能已过期，仍然回到登录页。
    }
    setPayload(null);
    setOffline(false);
    writeCachedUser(null);
  }, []);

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
        payload,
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
