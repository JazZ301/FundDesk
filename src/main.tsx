import React from "react";
import ReactDOM from "react-dom/client";
import { bootstrapMobileTheme } from "./mobile/theme";

const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);
const mobileTarget =
  import.meta.env.VITE_APP_TARGET === "mobile"
  || new URLSearchParams(window.location.search).get("mobile") === "1";
const desktopPortrait =
  new URLSearchParams(window.location.search).get("desktop") === "1";

async function start() {
  if (mobileTarget) {
    if (desktopPortrait) {
      document.documentElement.dataset.desktopPortrait = "1";
    }
    bootstrapMobileTheme();
    const { default: MobileRoot } = await import("./mobile/MobileRoot");
    root.render(
      <React.StrictMode>
        <MobileRoot />
      </React.StrictMode>
    );
    void warmShellCache();
    return;
  }
  await import("./styles.css");
  const { default: App } = await import("./App");
  root.render(
    <React.StrictMode>
      <App />
    </React.StrictMode>
  );
}

async function warmShellCache() {
  if (!("serviceWorker" in navigator)) return;
  try {
    await navigator.serviceWorker.register("/sw.js");
    await navigator.serviceWorker.ready;
    const cache = await caches.open("funddesk-shell-v9");
    const assets = new Set<string>([
      "/",
      "/icons/icon-180.png",
      "/icons/icon-192.png",
      "/icons/icon-512.png"
    ]);
    for (const entry of performance.getEntriesByType("resource")) {
      const url = entry.name;
      if (
        url.startsWith(window.location.origin) &&
        /\.(js|css|png|jpe?g|svg|woff2?)$/.test(url)
      ) {
        assets.add(url);
      }
    }
    await Promise.allSettled([...assets].map((url) => cache.add(url)));
  } catch {
    // 离线能力不影响正常使用。
  }
}

void start();
