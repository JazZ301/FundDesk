import { useCallback, useEffect, useRef, useState } from "react";
import {
  isPcAccountDisabled,
  isPcNetworkError,
  parsePcError,
  pcAccountApi,
  type PcAccount,
  type PcCloudWorkspace,
  type PcLoginPayload,
  type PcRegisterPayload,
  type PcSessionState
} from "./account";
import {
  clearLastPcAccount,
  clearPcAccountCaches,
  clearPcLogoutPending,
  markPcLogoutPending,
  pcLogoutPending,
  readLastPcAccount,
  readPcCloudCache,
  writeLastPcAccount,
  writePcCloudCache
} from "./cache";
import type { SipCapability } from "../api";

export type PcAccountPhase =
  | "idle"
  | "checking"
  | "anonymous"
  | "authenticating"
  | "authenticated"
  | "reauth"
  | "disabled"
  | "offline";

function onlineNow(): boolean {
  return typeof navigator === "undefined" || navigator.onLine !== false;
}

export function usePcAccount() {
  const [phase, setPhase] = useState<PcAccountPhase>(() =>
    onlineNow() ? "idle" : "offline"
  );
  const [account, setAccountState] = useState<PcAccount | null>(null);
  const [workspace, setWorkspace] = useState<PcCloudWorkspace | null>(null);
  const [capability, setCapability] = useState<SipCapability | null>(null);
  const [capabilityError, setCapabilityError] = useState("");
  const [readError, setReadError] = useState("");
  const [authError, setAuthError] = useState("");
  const [notice, setNotice] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [offline, setOffline] = useState(!onlineNow());
  const [fetchedAt, setFetchedAt] = useState<number | null>(null);

  const accountRef = useRef<PcAccount | null>(null);
  const phaseRef = useRef<PcAccountPhase>(phase);
  const requestRef = useRef(0);

  const changePhase = useCallback((next: PcAccountPhase) => {
    phaseRef.current = next;
    setPhase(next);
  }, []);

  const changeAccount = useCallback((next: PcAccount | null) => {
    accountRef.current = next;
    setAccountState(next);
  }, []);

  const applyCached = useCallback((nextAccount: PcAccount | null): boolean => {
    if (!nextAccount) {
      setWorkspace(null);
      setFetchedAt(null);
      return false;
    }
    const cached = readPcCloudCache(nextAccount.userId);
    if (!cached) {
      setWorkspace(null);
      setFetchedAt(null);
      return false;
    }
    setWorkspace(cached.workspace);
    setFetchedAt(cached.fetchedAt);
    return true;
  }, []);

  const handleAuthFailure = useCallback((
    reason: unknown,
    nextAccount: PcAccount | null
  ): boolean => {
    const error = parsePcError(reason);
    if (error.status === 401 || error.code === "unauthorized") {
      requestRef.current += 1;
      const cachedAccount = nextAccount ?? readLastPcAccount();
      if (cachedAccount) {
        changeAccount(cachedAccount);
        applyCached(cachedAccount);
      } else {
        setWorkspace(null);
        setFetchedAt(null);
      }
      setCapability(null);
      setCapabilityError("");
      setReadError("");
      setAuthError(error.message || "登录状态已失效，请重新登录。");
      setSyncing(false);
      changePhase("reauth");
      return true;
    }
    if (isPcAccountDisabled(reason)) {
      requestRef.current += 1;
      const cachedAccount = nextAccount ?? readLastPcAccount();
      if (cachedAccount) clearPcAccountCaches(cachedAccount.userId);
      clearLastPcAccount();
      changeAccount(null);
      setWorkspace(null);
      setCapability(null);
      setFetchedAt(null);
      setCapabilityError("");
      setReadError("");
      setAuthError(error.message || "账号已停用，请联系管理员。");
      setSyncing(false);
      changePhase("disabled");
      return true;
    }
    return false;
  }, [applyCached, changeAccount, changePhase]);

  const restoreOffline = useCallback((preferred?: PcAccount | null) => {
    const last = preferred ?? accountRef.current ?? readLastPcAccount();
    if (last) {
      changeAccount(last);
      applyCached(last);
    } else {
      changeAccount(null);
      applyCached(null);
    }
    setCapability(null);
    setOffline(true);
    setSyncing(false);
    changePhase("offline");
  }, [applyCached, changeAccount, changePhase]);

  const loadAccountData = useCallback(async (nextAccount: PcAccount) => {
    const sequence = ++requestRef.current;
    setSyncing(true);
    setCapability(null);
    setCapabilityError("");
    setReadError("");
    setAuthError("");

    const results = await Promise.allSettled([
      pcAccountApi.sipCapability(),
      pcAccountApi.cloudWorkspace()
    ]);
    if (sequence !== requestRef.current) return;

    const capabilityResult = results[0];
    const workspaceResult = results[1];
    const rejected = [capabilityResult, workspaceResult].filter(
      (result): result is PromiseRejectedResult => result.status === "rejected"
    );

    for (const result of rejected) {
      if (handleAuthFailure(result.reason, nextAccount)) return;
    }

    if (
      !onlineNow()
      || rejected.some((result) => isPcNetworkError(result.reason))
    ) {
      applyCached(nextAccount);
      setOffline(true);
      setSyncing(false);
      changePhase("offline");
      return;
    }

    if (
      capabilityResult.status === "fulfilled"
      && workspaceResult.status === "fulfilled"
    ) {
      const now = Date.now();
      const updatedAccount = { ...nextAccount, sync: workspaceResult.value.sync };
      changeAccount(updatedAccount);
      writeLastPcAccount(updatedAccount);
      setWorkspace(workspaceResult.value);
      setCapability(capabilityResult.value);
      setFetchedAt(now);
      writePcCloudCache(updatedAccount, workspaceResult.value, capabilityResult.value, now);
      setOffline(false);
      setSyncing(false);
      changePhase("authenticated");
      return;
    }

    applyCached(nextAccount);
    const capabilityFailure = capabilityResult.status === "rejected"
      ? parsePcError(capabilityResult.reason)
      : null;
    const workspaceFailure = workspaceResult.status === "rejected"
      ? parsePcError(workspaceResult.reason)
      : null;
    if (capabilityFailure) {
      setCapabilityError(
        `定投状态读取失败，本次仅显示只读缓存：${capabilityFailure.message}`
      );
    } else if (workspaceFailure) {
      setReadError(`云端工作区读取失败：${workspaceFailure.message}`);
    }
    setOffline(false);
    setSyncing(false);
    changePhase("authenticated");
  }, [applyCached, changeAccount, changePhase, handleAuthFailure]);

  const reportAuthFailure = useCallback(
    (reason: unknown) => handleAuthFailure(reason, accountRef.current),
    [handleAuthFailure]
  );

  const applySession = useCallback(async (session: PcSessionState) => {
    if (session.state === "disabled") {
      const previous = accountRef.current ?? readLastPcAccount();
      if (previous) clearPcAccountCaches(previous.userId);
      clearLastPcAccount();
      changeAccount(null);
      setWorkspace(null);
      setCapability(null);
      setFetchedAt(null);
      setCapabilityError("");
      setReadError("");
      setAuthError(session.message || "账号已停用，请联系管理员。");
      setSyncing(false);
      setOffline(false);
      changePhase("disabled");
      return;
    }
    if (session.state === "expired") {
      const previous = accountRef.current ?? readLastPcAccount();
      if (previous) {
        changeAccount(previous);
        applyCached(previous);
      } else {
        setWorkspace(null);
        setFetchedAt(null);
      }
      setCapability(null);
      setCapabilityError("");
      setAuthError(session.message || "登录状态已失效，请重新登录。");
      setSyncing(false);
      setOffline(false);
      changePhase("reauth");
      return;
    }
    if (session.state === "anonymous") {
      const previous = accountRef.current ?? readLastPcAccount();
      if (previous) clearPcAccountCaches(previous.userId);
      clearLastPcAccount();
      changeAccount(null);
      setWorkspace(null);
      setCapability(null);
      setFetchedAt(null);
      setCapabilityError("");
      setReadError("");
      setAuthError("");
      setSyncing(false);
      setOffline(false);
      changePhase("anonymous");
      return;
    }

    const next = session.account;
    const previous = accountRef.current ?? readLastPcAccount();
    if (previous && previous.userId !== next.userId) {
      clearPcAccountCaches(previous.userId);
    }
    changeAccount(next);
    writeLastPcAccount(next);
    setOffline(false);
    setAuthError("");
    if (next.mustChangePassword) {
      setWorkspace(null);
      setCapability(null);
      setFetchedAt(null);
      setSyncing(false);
      changePhase("authenticated");
      return;
    }
    if (phaseRef.current !== "offline" && phaseRef.current !== "authenticated") {
      changePhase("checking");
    }
    await loadAccountData(next);
  }, [applyCached, changeAccount, changePhase, loadAccountData]);

  const checkSession = useCallback(async () => {
    if (!onlineNow()) {
      restoreOffline();
      return;
    }
    const sequence = ++requestRef.current;
    if (!accountRef.current) changePhase("checking");
    setSyncing(true);
    setOffline(false);

    if (pcLogoutPending()) {
      try {
        await pcAccountApi.logout();
        clearPcLogoutPending();
      } catch (reason) {
        const error = parsePcError(reason);
        if (error.status === 401 || error.status === 403) {
          clearPcLogoutPending();
        } else if (sequence === requestRef.current) {
          restoreOffline();
          return;
        }
      }
    }
    if (sequence !== requestRef.current) return;

    try {
      const session = await pcAccountApi.session();
      if (sequence !== requestRef.current) return;
      await applySession(session);
    } catch (reason) {
      if (sequence !== requestRef.current) return;
      if (isPcNetworkError(reason)) {
        restoreOffline();
        return;
      }
      if (handleAuthFailure(reason, accountRef.current)) return;
      const error = parsePcError(reason);
      setCapability(null);
      setReadError(`账号状态读取失败：${error.message}`);
      setSyncing(false);
      if (accountRef.current) changePhase("authenticated");
      else changePhase("anonymous");
    }
  }, [applySession, changePhase, handleAuthFailure, restoreOffline]);

  const acceptAuthentication = useCallback(async (next: PcAccount) => {
    const previous = accountRef.current ?? readLastPcAccount();
    if (previous) clearPcAccountCaches(previous.userId);
    clearLastPcAccount();
    clearPcLogoutPending();
    changeAccount(next);
    writeLastPcAccount(next);
    setWorkspace(null);
    setCapability(null);
    setFetchedAt(null);
    setCapabilityError("");
    setReadError("");
    setAuthError("");
    setOffline(!onlineNow());
    changePhase("authenticated");
    if (next.mustChangePassword) return;
    if (!onlineNow()) {
      restoreOffline(next);
      return;
    }
    await loadAccountData(next);
  }, [changeAccount, changePhase, loadAccountData, restoreOffline]);

  const signIn = useCallback(async (payload: PcLoginPayload) => {
    changePhase("authenticating");
    setAuthError("");
    setNotice("");
    try {
      const next = await pcAccountApi.login(payload);
      await acceptAuthentication(next);
      return next;
    } catch (reason) {
      changePhase("anonymous");
      throw reason;
    }
  }, [acceptAuthentication, changePhase]);

  const register = useCallback(async (payload: PcRegisterPayload) => {
    changePhase("authenticating");
    setAuthError("");
    setNotice("");
    try {
      const next = await pcAccountApi.register(payload);
      await acceptAuthentication(next);
      return next;
    } catch (reason) {
      changePhase("anonymous");
      throw reason;
    }
  }, [acceptAuthentication, changePhase]);

  const signOut = useCallback(async (switching = false) => {
    requestRef.current += 1;
    const previous = accountRef.current ?? readLastPcAccount();
    if (previous) clearPcAccountCaches(previous.userId);
    clearLastPcAccount();
    changeAccount(null);
    setWorkspace(null);
    setCapability(null);
    setFetchedAt(null);
    setCapabilityError("");
    setReadError("");
    setAuthError("");
    setSyncing(false);
    setOffline(!onlineNow());
    changePhase("anonymous");
    markPcLogoutPending();
    try {
      await pcAccountApi.logout();
      clearPcLogoutPending();
    } catch (reason) {
      const error = parsePcError(reason);
      if (error.status === 401 || error.status === 403) clearPcLogoutPending();
    }
    setNotice(
      switching
        ? "已退出当前账号，请使用另一个账号登录。"
        : "已退出当前设备。云端定投计划继续运行。"
    );
  }, [changeAccount, changePhase]);

  const refresh = useCallback(async () => {
    if (phaseRef.current === "reauth" || phaseRef.current === "disabled") return;
    if (!onlineNow()) {
      restoreOffline();
      return;
    }
    await checkSession();
  }, [checkSession, restoreOffline]);

  useEffect(() => {
    void checkSession();
    return () => {
      requestRef.current += 1;
    };
  }, [checkSession]);

  useEffect(() => {
    const onOffline = () => {
      setOffline(true);
      if (phaseRef.current === "authenticated" || phaseRef.current === "checking" || phaseRef.current === "offline") {
        if (accountRef.current) applyCached(accountRef.current);
        setCapability(null);
        setSyncing(false);
        changePhase("offline");
      }
    };
    const onOnline = () => {
      setOffline(false);
      if (phaseRef.current === "offline" || phaseRef.current === "authenticated") {
        void checkSession();
      }
    };
    const onAccountChanged = () => {
      if (
        phaseRef.current !== "reauth"
        && phaseRef.current !== "disabled"
        && phaseRef.current !== "authenticating"
      ) {
        void checkSession();
      }
    };
    window.addEventListener("offline", onOffline);
    window.addEventListener("online", onOnline);
    window.addEventListener("funddesk:cloud-account-changed", onAccountChanged);
    return () => {
      window.removeEventListener("offline", onOffline);
      window.removeEventListener("online", onOnline);
      window.removeEventListener("funddesk:cloud-account-changed", onAccountChanged);
    };
  }, [applyCached, changePhase, checkSession]);

  const fresh = phase === "authenticated"
    && !offline
    && !syncing
    && !capabilityError
    && !readError
    && capability !== null;
  const canCreate = fresh && capability.entryEnabled;
  const canReadExisting = fresh && capability.existingAccess;
  const readOnly = !fresh;

  return {
    phase,
    account,
    workspace,
    capability,
    capabilityError,
    readError,
    authError,
    notice,
    syncing,
    offline,
    fetchedAt,
    fresh,
    canCreate,
    canReadExisting,
    readOnly,
    reportAuthFailure,
    signIn,
    register,
    signOut,
    refresh,
    clearNotice: () => setNotice("")
  };
}
