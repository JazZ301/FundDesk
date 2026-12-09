import React from "react";
import ReactDOM from "react-dom/client";

const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);
const mobileTarget =
  import.meta.env.VITE_APP_TARGET === "mobile"
  || new URLSearchParams(window.location.search).get("mobile") === "1";

async function start() {
  if (mobileTarget) {
    const { default: MobileApp } = await import("./mobile/MobileApp");
    root.render(
      <React.StrictMode>
        <MobileApp />
      </React.StrictMode>
    );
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

void start();
