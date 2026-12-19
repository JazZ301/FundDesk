import React from "react";
import ReactDOM from "react-dom/client";
import loadMobileRoot from "@mobile-root";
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
    installPreloadRecovery();
    bootstrapMobileTheme();
    const { default: MobileRoot } = await loadMobileRoot();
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
    // 入口、样式与图标由 sw.js 安装时预缓存，其余分包在首次打开时按需缓存，
    // 这里只注册 Service Worker，不再每次启动重复拉取并写入全部资源。
    await navigator.serviceWorker.register("/sw.js");
  } catch {
    // 离线能力不影响正常使用。
  }
}

// 新版本发布后，缓存的旧页面壳可能引用已被替换的分包；动态分包加载失败时让 SW
// 强制刷新一次页面壳并自动重载，避免用户停留在报错页。
function installPreloadRecovery() {
  window.addEventListener("vite:preloadError", (event) => {
    event.preventDefault();
    const key = "funddesk.preload-reload.v1";
    try {
      if (sessionStorage.getItem(key)) return;
      sessionStorage.setItem(key, "1");
    } catch {
      return;
    }
    const reload = () => window.location.reload();
    const controller = "serviceWorker" in navigator ? navigator.serviceWorker.controller : null;
    if (!controller) {
      reload();
      return;
    }
    const channel = new MessageChannel();
    channel.port1.onmessage = reload;
    controller.postMessage({ type: "refresh-shell" }, [channel.port2]);
    window.setTimeout(reload, 1200);
  });
  window.setTimeout(() => {
    try {
      sessionStorage.removeItem("funddesk.preload-reload.v1");
    } catch {
      // 忽略存储不可用。
    }
  }, 5000);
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
