import { useCallback, useEffect, useState } from "react";

export const MOBILE_HIDE_MONEY_KEY = "funddesk.mobile.hideMoney";
export const MOBILE_HIDE_MONEY_EVENT = "funddesk:mobile-hide-money";

export function readMobileHideMoney(): boolean {
  try {
    return localStorage.getItem(MOBILE_HIDE_MONEY_KEY) === "1";
  } catch {
    return false;
  }
}

export function storeMobileHideMoney(hidden: boolean) {
  try {
    localStorage.setItem(MOBILE_HIDE_MONEY_KEY, hidden ? "1" : "0");
  } catch {
    // 隐私模式或存储已满时，当前会话仍按内存状态隐藏金额。
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(MOBILE_HIDE_MONEY_EVENT, { detail: { hidden } }));
  }
}

export function useMobileHideMoney(): [boolean, (next?: boolean) => void] {
  const [hidden, setHidden] = useState(readMobileHideMoney);

  useEffect(() => {
    const sync = () => setHidden(readMobileHideMoney());
    const onMoneyVisibility = (event: Event) => {
      const detail = (event as CustomEvent<{ hidden?: boolean }>).detail;
      if (typeof detail?.hidden === "boolean") setHidden(detail.hidden);
    };
    window.addEventListener(MOBILE_HIDE_MONEY_EVENT, onMoneyVisibility);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(MOBILE_HIDE_MONEY_EVENT, onMoneyVisibility);
      window.removeEventListener("storage", sync);
    };
  }, []);

  const update = useCallback((next?: boolean) => {
    const value = typeof next === "boolean" ? next : !hidden;
    setHidden(value);
    storeMobileHideMoney(value);
  }, [hidden]);

  return [hidden, update];
}
