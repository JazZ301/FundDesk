import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  applyMobileTheme,
  bootstrapMobileTheme,
  MOBILE_THEME_CHANGE_EVENT,
  MOBILE_THEME_STORAGE_KEY,
  normalizeMobileTheme,
  readStoredMobileTheme,
  resolveMobileTheme,
  storeMobileTheme
} from "./theme";

type MediaMock = {
  matches: boolean;
  media: string;
  onchange: null;
  addListener: () => void;
  removeListener: () => void;
  addEventListener: () => void;
  removeEventListener: () => void;
  dispatchEvent: () => boolean;
};

function setSystemDark(dark: boolean) {
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: vi.fn((query: string): MediaMock => ({
      matches: dark,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      dispatchEvent: () => false
    }))
  });
}

describe("mobile theme", () => {
  beforeEach(() => {
    document.head.innerHTML = "";
    document.documentElement.removeAttribute("data-theme");
    document.documentElement.style.colorScheme = "";
    document.body.className = "";
    localStorage.clear();
    setSystemDark(false);
  });

  afterEach(() => {
    delete (window as Window & { FundDeskNative?: unknown }).FundDeskNative;
  });

  it.each([
    ["system", true, "dark"],
    ["system", false, "light"],
    ["light", true, "light"],
    ["light", false, "light"],
    ["dark", true, "dark"],
    ["dark", false, "dark"],
    ["unexpected", true, "dark"],
    ["unexpected", false, "light"]
  ] as const)("resolves %s with systemDark=%s to %s", (setting, systemDark, expected) => {
    expect(resolveMobileTheme(setting, systemDark)).toBe(expected);
  });

  it("applies the theme and opts out of browser auto darkening", () => {
    const firstColor = document.createElement("meta");
    firstColor.name = "theme-color";
    firstColor.content = "#12161c";
    firstColor.setAttribute("media", "(prefers-color-scheme: dark)");
    document.head.appendChild(firstColor);
    const appleStatusBar = document.createElement("meta");
    appleStatusBar.name = "apple-mobile-web-app-status-bar-style";
    appleStatusBar.content = "black-translucent";
    document.head.appendChild(appleStatusBar);
    const manifest = document.createElement("link");
    manifest.id = "app-manifest";
    manifest.rel = "manifest";
    manifest.href = "/manifest-light.webmanifest";
    document.head.appendChild(manifest);

    applyMobileTheme("light");

    expect(document.documentElement.dataset.theme).toBe("light");
    expect(document.documentElement.style.colorScheme).toBe("only light");
    expect(document.documentElement.style.backgroundColor).toBe("rgb(243, 245, 251)");
    expect(document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]')?.content)
      .toBe("only light");
    expect(firstColor.getAttribute("media")).toBeNull();
    expect(firstColor.content).toBe("#f3f5fb");
    expect(appleStatusBar.content).toBe("default");
    expect(manifest.getAttribute("href")).toBe("/manifest-light.webmanifest");
    expect(document.body).toHaveClass("funddesk-mobile");

    applyMobileTheme("dark");

    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(document.documentElement.style.colorScheme).toBe("only dark");
    expect(document.documentElement.style.backgroundColor).toBe("rgb(7, 23, 37)");
    expect(document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]')?.content)
      .toBe("only dark");
    expect(firstColor.content).toBe("#071725");
    expect(appleStatusBar.content).toBe("black-translucent");
    expect(manifest.getAttribute("href")).toBe("/manifest.webmanifest");
  });

  it("removes duplicate color-scheme tags and keeps a single current value", () => {
    for (const content of ["light", "dark"]) {
      const meta = document.createElement("meta");
      meta.name = "color-scheme";
      meta.content = content;
      document.head.appendChild(meta);
    }

    applyMobileTheme("light");

    const metas = document.querySelectorAll('meta[name="color-scheme"]');
    expect(metas).toHaveLength(1);
    expect((metas[0] as HTMLMetaElement).content).toBe("only light");
  });

  it("forwards the effective theme to the Android shell", () => {
    const setTheme = vi.fn();
    (window as Window & { FundDeskNative?: { setTheme: (value: string) => void } })
      .FundDeskNative = { setTheme };

    applyMobileTheme("dark");

    expect(setTheme).toHaveBeenCalledWith("dark");
  });

  it("boots from the stored setting before the board finishes loading", () => {
    storeMobileTheme("light");
    setSystemDark(true);

    bootstrapMobileTheme();

    expect(document.documentElement.dataset.theme).toBe("light");
    expect(document.documentElement.style.colorScheme).toBe("only light");
  });

  it("persists the selected setting instead of the resolved color", () => {
    storeMobileTheme("light");
    expect(localStorage.getItem(MOBILE_THEME_STORAGE_KEY)).toBe("light");
    expect(readStoredMobileTheme()).toBe("light");
    storeMobileTheme("unknown");
    expect(readStoredMobileTheme()).toBe("system");
  });

  it("notifies listeners after storing a theme setting", () => {
    const listener = vi.fn();
    window.addEventListener(MOBILE_THEME_CHANGE_EVENT, listener);
    storeMobileTheme("dark");
    expect(listener).toHaveBeenCalledOnce();
    window.removeEventListener(MOBILE_THEME_CHANGE_EVENT, listener);
  });

  it("normalizes legacy and missing settings to system", () => {
    expect(normalizeMobileTheme(null)).toBe("system");
    expect(normalizeMobileTheme(undefined)).toBe("system");
    expect(normalizeMobileTheme("")).toBe("system");
    expect(normalizeMobileTheme("LIGHT")).toBe("system");
  });
});
