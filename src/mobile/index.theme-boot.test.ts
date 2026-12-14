import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import indexHtml from "../../index.html?raw";
import { MOBILE_THEME_STORAGE_KEY } from "./theme";

const bootScript = indexHtml.match(/<script>([\s\S]*?)<\/script>/)?.[1] ?? "";
const originalUserAgent = Object.getOwnPropertyDescriptor(window.navigator, "userAgent");

function setUserAgent(value: string) {
  Object.defineProperty(window.navigator, "userAgent", {
    configurable: true,
    get: () => value
  });
}

function setSystemDark(dark: boolean) {
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: vi.fn((query: string) => ({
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

function addThemeColorMetas() {
  const manifest = document.createElement("link");
  manifest.id = "app-manifest";
  manifest.rel = "manifest";
  manifest.href = "/manifest.webmanifest";
  document.head.appendChild(manifest);
  const appleStatusBar = document.createElement("meta");
  appleStatusBar.name = "apple-mobile-web-app-status-bar-style";
  appleStatusBar.content = "default";
  document.head.appendChild(appleStatusBar);
  for (const media of ["(prefers-color-scheme: light)", "(prefers-color-scheme: dark)"]) {
    const meta = document.createElement("meta");
    meta.name = "theme-color";
    meta.content = media.includes("dark") ? "#12161c" : "#f6f7f9";
    meta.setAttribute("media", media);
    document.head.appendChild(meta);
  }
}

function runBootScript() {
  expect(bootScript).toContain("funddesk.mobile.theme.v1");
  window.eval(bootScript);
}

describe("index.html mobile theme boot", () => {
  beforeEach(() => {
    document.head.innerHTML = "";
    document.documentElement.removeAttribute("data-theme");
    document.documentElement.style.colorScheme = "";
    localStorage.clear();
    window.history.replaceState({}, "", "/");
    setUserAgent("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)");
    setSystemDark(false);
    addThemeColorMetas();
  });

  afterEach(() => {
    if (originalUserAgent) {
      Object.defineProperty(window.navigator, "userAgent", originalUserAgent);
    } else {
      delete (window.navigator as unknown as { userAgent?: string }).userAgent;
    }
  });

  it("applies a stored white theme before React even when the phone is dark", () => {
    setUserAgent("Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 Mobile");
    setSystemDark(true);
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "light");

    runBootScript();

    expect(document.documentElement.dataset.theme).toBe("light");
    expect(document.documentElement.style.colorScheme).toBe("only light");
    expect(document.querySelector('meta[name="color-scheme"]')?.getAttribute("content"))
      .toBe("only light");
    expect([...document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')]
      .map((meta) => meta.content)).toEqual(["#f3f5fb", "#f3f5fb"]);
    expect(document.documentElement.style.backgroundColor).toBe("rgb(243, 245, 251)");
    expect(document.getElementById("app-manifest")?.getAttribute("href"))
      .toBe("/manifest-light.webmanifest");
    expect(document.querySelector<HTMLMetaElement>(
      'meta[name="apple-mobile-web-app-status-bar-style"]'
    )?.content).toBe("default");
  });

  it("applies a stored black theme before React even when the phone is light", () => {
    setUserAgent("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Mobile");
    setSystemDark(false);
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "dark");

    runBootScript();

    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(document.documentElement.style.colorScheme).toBe("only dark");
    expect([...document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')]
      .map((meta) => meta.content)).toEqual(["#071725", "#071725"]);
    expect(document.documentElement.style.backgroundColor).toBe("rgb(7, 23, 37)");
    expect(document.getElementById("app-manifest")?.getAttribute("href"))
      .toBe("/manifest.webmanifest");
    expect(document.querySelector<HTMLMetaElement>(
      'meta[name="apple-mobile-web-app-status-bar-style"]'
    )?.content).toBe("black-translucent");
  });

  it("follows the system only when the stored setting is system or missing on mobile", () => {
    setUserAgent("Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 Mobile");
    setSystemDark(true);

    runBootScript();
    expect(document.documentElement.dataset.theme).toBe("dark");

    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "system");
    setSystemDark(false);
    document.documentElement.removeAttribute("data-theme");
    runBootScript();
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("does not claim the desktop shell when there is no mobile setting", () => {
    setSystemDark(true);
    runBootScript();
    expect(document.documentElement.hasAttribute("data-theme")).toBe(false);
  });

  it("uses the mobile query flag for desktop-sized web previews", () => {
    window.history.replaceState({}, "", "/?mobile=1");
    setSystemDark(true);
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "light");

    runBootScript();

    expect(document.documentElement.dataset.theme).toBe("light");
  });
});
