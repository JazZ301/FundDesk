import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatError, isNative } from "../api";

type HotswapCheckResult = {
  available: boolean;
  version: string | null;
  sequence: number | null;
  notes: string | null;
  mandatory: boolean | null;
  bundle_size: number | null;
};

type DownloadProgress = {
  downloaded: number;
  total: number | null;
};

export type NativeUpdatePhase =
  | "idle"
  | "checking"
  | "current"
  | "available"
  | "downloading"
  | "ready"
  | "activating"
  | "error";

export type NativeUpdateState = {
  phase: NativeUpdatePhase;
  version: string | null;
  notes: string | null;
  bundleSize: number | null;
  downloaded: number;
  total: number | null;
  error: string;
  checkedAt: number | null;
};

export type NativeUpdateController = NativeUpdateState & {
  hasUpdate: boolean;
  checkNow: () => Promise<void>;
  prepareUpdate: () => Promise<void>;
  restartToUpdate: () => Promise<void>;
};

const INITIAL_STATE: NativeUpdateState = {
  phase: "idle",
  version: null,
  notes: null,
  bundleSize: null,
  downloaded: 0,
  total: null,
  error: "",
  checkedAt: null
};

const CHECK_INTERVAL = 30 * 60 * 1000;

export const isAndroidNative =
  isNative && typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

function errorText(reason: unknown): string {
  const text = formatError(reason);
  if (/network|error sending request|timed? out|timeout/i.test(text)) {
    return "更新服务暂时不可用，请稍后重试。";
  }
  return text || "更新失败，请稍后重试。";
}

function activateAndRestart(): void {
  const bridge = (window as Window & {
    FundDeskNative?: { restartApp?: () => void };
  }).FundDeskNative;
  if (bridge?.restartApp) {
    bridge.restartApp();
    return;
  }
  window.location.reload();
}

export function useNativeUpdate(
  ready: boolean,
  enabled = isAndroidNative
): NativeUpdateController | undefined {
  const [state, setState] = useState<NativeUpdateState>(INITIAL_STATE);
  const checking = useRef(false);
  const downloading = useRef(false);
  const restarting = useRef(false);
  const lastCheckAt = useRef(0);
  const stateRef = useRef(state);

  useEffect(() => {
    stateRef.current = state;
  }, [state]);

  const remember = useCallback((next: HotswapCheckResult, checkedAt: number) => {
    setState({
      phase: "available",
      version: next.version,
      notes: next.notes,
      bundleSize: next.bundle_size,
      downloaded: 0,
      total: next.bundle_size,
      error: "",
      checkedAt
    });
  }, []);

  const prepareUpdate = useCallback(async () => {
    if (!enabled || downloading.current || restarting.current) return;
    downloading.current = true;
    setState((current) => ({
      ...current,
      phase: "downloading",
      downloaded: 0,
      error: ""
    }));
    try {
      const version = await invoke<string>("plugin:hotswap|hotswap_download");
      setState((current) => ({
        ...current,
        phase: "ready",
        version,
        downloaded: current.total ?? current.downloaded,
        error: ""
      }));
    } catch (reason) {
      setState((current) => ({
        ...current,
        phase: "error",
        error: errorText(reason)
      }));
    } finally {
      downloading.current = false;
    }
  }, [enabled]);

  const checkNow = useCallback(async () => {
    if (!enabled || checking.current || downloading.current) return;
    if (stateRef.current.phase === "ready") return;
    checking.current = true;
    const checkedAt = Date.now();
    lastCheckAt.current = checkedAt;
    setState((current) => ({
      ...current,
      phase: "checking",
      error: ""
    }));
    try {
      const result = await invoke<HotswapCheckResult>("plugin:hotswap|hotswap_check");
      if (result.available) {
        remember(result, checkedAt);
        checking.current = false;
        await prepareUpdate();
        return;
      }
      setState((current) => ({
        ...current,
        phase: "current",
        version: null,
        notes: null,
        bundleSize: null,
        downloaded: 0,
        total: null,
        error: "",
        checkedAt
      }));
    } catch (reason) {
      setState((current) => ({
        ...current,
        phase: "error",
        error: errorText(reason),
        checkedAt
      }));
    } finally {
      checking.current = false;
    }
  }, [enabled, prepareUpdate, remember]);

  const restartToUpdate = useCallback(async () => {
    if (
      !enabled
      || restarting.current
      || stateRef.current.phase !== "ready"
      || !stateRef.current.version
    ) {
      return;
    }
    restarting.current = true;
    setState((current) => ({
      ...current,
      phase: "activating",
      error: ""
    }));
    try {
      await invoke<string>("plugin:hotswap|hotswap_activate");
      activateAndRestart();
    } catch (reason) {
      restarting.current = false;
      setState((current) => ({
        ...current,
        phase: "error",
        error: errorText(reason)
      }));
    }
  }, [enabled]);

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: UnlistenFn | undefined;
    void listen<DownloadProgress>("hotswap://download-progress", (event) => {
      const { downloaded, total } = event.payload;
      setState((current) => ({
        ...current,
        downloaded,
        total: total ?? current.total
      }));
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    }).catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, [enabled]);

  useEffect(() => {
    if (!enabled || !ready) return;
    let active = true;
    void (async () => {
      try {
        await invoke<void>("plugin:hotswap|hotswap_notify_ready");
      } catch {
        // An older shell without the plugin still runs on embedded assets.
      }
      if (active) await checkNow();
    })();
    const onVisible = () => {
      if (
        document.visibilityState === "visible"
        && Date.now() - lastCheckAt.current >= CHECK_INTERVAL
      ) {
        void checkNow();
      }
    };
    const timer = window.setInterval(onVisible, CHECK_INTERVAL);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      active = false;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [checkNow, enabled, ready]);

  const controller = useMemo(() => {
    const hasUpdate = state.version != null
      && ["available", "downloading", "ready", "activating", "error"].includes(state.phase);
    return {
      ...state,
      hasUpdate,
      checkNow,
      prepareUpdate,
      restartToUpdate
    };
  }, [checkNow, prepareUpdate, restartToUpdate, state]);

  return enabled ? controller : undefined;
}
