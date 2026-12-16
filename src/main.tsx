import React from "react";
import ReactDOM from "react-dom/client";
import ErrorBoundary from "./ErrorBoundary";
import { describeError, installGlobalErrorLogging, reportFrontendError } from "./errorLog";
import { bootstrapMobileTheme } from "./mobile/theme";

installGlobalErrorLogging();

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
        <ErrorBoundary>
          <MobileRoot />
        </ErrorBoundary>
      </React.StrictMode>
    );
    void warmShellCache();
    return;
  }
  await import("./styles.css");
  const { default: App } = await import("./App");
  root.render(
    <React.StrictMode>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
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

void start().catch((error) => {
  // 入口脚本或按需加载资源失败时，React 还没接管页面，也要给出可见提示并记录日志。
  reportFrontendError("bootstrap", error);
  const { message } = describeError(error);
  root.render(
    <div
      role="alert"
      style={{
        minHeight: "100vh",
        display: "grid",
        placeItems: "center",
        padding: "24px",
        textAlign: "center",
        fontFamily: '"PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
      }}
    >
      <div>
        <h1 style={{ fontSize: "18px", margin: "0 0 12px" }}>页面加载失败</h1>
        <p style={{ fontSize: "13px", opacity: 0.7, margin: "0 0 16px" }}>{message}</p>
        <button type="button" onClick={() => window.location.reload()}>重新加载</button>
      </div>
    </div>
  );
});
