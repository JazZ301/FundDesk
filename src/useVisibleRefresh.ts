import { useEffect, useRef } from "react";

export function useVisibleRefresh(minutes: number, refresh: () => void) {
  const callback = useRef(refresh);
  useEffect(() => { callback.current = refresh; }, [refresh]);

  useEffect(() => {
    const refreshIfVisible = () => {
      if (document.visibilityState === "visible") callback.current();
    };
    const interval = Math.max(5_000, minutes * 60_000);
    let lastAttempt = Date.now();
    const refreshWhenDue = () => {
      if (document.visibilityState !== "visible" || Date.now() - lastAttempt < interval) return;
      lastAttempt = Date.now();
      refreshIfVisible();
    };
    const timer = window.setInterval(refreshWhenDue, interval);
    document.addEventListener("visibilitychange", refreshWhenDue);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", refreshWhenDue);
    };
  }, [minutes]);
}
