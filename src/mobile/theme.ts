export type MobileTheme = "light" | "dark";
export type MobileThemeSetting = MobileTheme | "system";

export const MOBILE_THEME_STORAGE_KEY = "funddesk.mobile.theme.v1";
export const MOBILE_THEME_CHANGE_EVENT = "funddesk:mobile-theme-change";

export function normalizeMobileTheme(value: string | null | undefined): MobileThemeSetting {
  return value === "light" || value === "dark" ? value : "system";
}

export function systemPrefersDark(): boolean {
  return typeof window !== "undefined"
    && typeof window.matchMedia === "function"
    && window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function resolveMobileTheme(
  setting: string | null | undefined,
  systemDark = systemPrefersDark()
): MobileTheme {
  const normalized = normalizeMobileTheme(setting);
  return normalized === "dark" || (normalized === "system" && systemDark)
    ? "dark"
    : "light";
}

export function readStoredMobileTheme(): MobileThemeSetting {
  try {
    return normalizeMobileTheme(window.localStorage.getItem(MOBILE_THEME_STORAGE_KEY));
  } catch {
    return "system";
  }
}

export function storeMobileTheme(setting: string | null | undefined) {
  const normalized = normalizeMobileTheme(setting);
  try {
    window.localStorage.setItem(MOBILE_THEME_STORAGE_KEY, normalized);
  } catch {
    // 隐私模式禁用本地存储时，主题仍由当前会话状态驱动。
  }
  if (typeof window !== "undefined" && typeof window.dispatchEvent === "function") {
    window.dispatchEvent(new CustomEvent(MOBILE_THEME_CHANGE_EVENT, { detail: normalized }));
  }
}

export function applyMobileTheme(theme: MobileTheme) {
  const root = document.documentElement;
  const scheme = theme === "dark" ? "only dark" : "only light";
  root.dataset.theme = theme;
  root.style.colorScheme = scheme;

  const schemeMetas = document.querySelectorAll<HTMLMetaElement>('meta[name="color-scheme"]');
  let schemeMeta = schemeMetas[0];
  if (!schemeMeta) {
    schemeMeta = document.createElement("meta");
    schemeMeta.name = "color-scheme";
    document.head.appendChild(schemeMeta);
  }
  schemeMeta.content = scheme;
  schemeMetas.forEach((meta, index) => {
    if (index > 0) meta.remove();
  });

  const themeColor = theme === "dark" ? "#071725" : "#f3f5fb";
  root.style.backgroundColor = themeColor;
  document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]').forEach((meta) => {
    meta.removeAttribute("media");
    meta.setAttribute("content", themeColor);
  });
  document.querySelector<HTMLMetaElement>(
    'meta[name="apple-mobile-web-app-status-bar-style"]'
  )?.setAttribute("content", theme === "dark" ? "black-translucent" : "default");
  document.getElementById("app-manifest")?.setAttribute(
    "href",
    theme === "dark" ? "/manifest.webmanifest" : "/manifest-light.webmanifest"
  );
  document.body?.classList.add("funddesk-mobile");

  const nativeBridge = (window as Window & {
    FundDeskNative?: { setTheme?: (value: string) => void };
  }).FundDeskNative;
  try {
    nativeBridge?.setTheme?.(theme);
  } catch {
    // 网页版和未注入原生桥的旧安装包没有系统栏同步能力。
  }
}

export function bootstrapMobileTheme() {
  applyMobileTheme(resolveMobileTheme(readStoredMobileTheme()));
}
