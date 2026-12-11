const SHELL_CACHE = "funddesk-shell-v3";
const API_CACHE = "funddesk-api-v3";
const CACHED_COMMANDS = new Set(["bootstrap", "refresh_board", "indices"]);

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      try {
        const cache = await caches.open(SHELL_CACHE);
        const html = await (await fetch("/", { cache: "no-store" })).text();
        const assets = [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map(
          (match) => match[1]
        );
        await cache.addAll(["/", "/manifest.webmanifest", ...assets]);
      } catch {
        // 预缓存失败不阻塞安装，运行时仍会按需缓存。
      }
      await self.skipWaiting();
    })()
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      const keys = await caches.keys();
      await Promise.all(
        keys
          .filter((key) => key !== SHELL_CACHE && key !== API_CACHE)
          .map((key) => caches.delete(key))
      );
      await self.clients.claim();
    })()
  );
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;

  if (request.method === "POST" && url.pathname === "/api/invoke") {
    event.respondWith(handleApi(request));
    return;
  }
  if (request.method !== "GET") return;
  if (url.pathname.startsWith("/api/")) return;

  if (request.mode === "navigate") {
    event.respondWith(
      (async () => {
        try {
          const response = await fetch(request);
          if (!response.ok && response.status >= 500) throw new Error("upstream");
          const cache = await caches.open(SHELL_CACHE);
          cache.put("/", response.clone());
          return response;
        } catch {
          return (await caches.match("/")) || Response.error();
        }
      })()
    );
    return;
  }

  event.respondWith(
    (async () => {
      const cached = await caches.match(request);
      if (cached) return cached;
      const response = await fetch(request);
      if (response.ok) {
        const cache = await caches.open(SHELL_CACHE);
        cache.put(request, response.clone());
      }
      return response;
    })()
  );
});

async function handleApi(request) {
  let cmd = "";
  const token = request.headers.get("x-funddesk-token") || "";
  try {
    cmd = (await request.clone().json()).cmd || "";
  } catch {
    cmd = "";
  }
  const cacheKey = new Request(`/__api-cache/${token}/${cmd}`, { method: "GET" });
  try {
    const response = await fetch(request);
    if (!response.ok && response.status >= 500) throw new Error("upstream");
    if (response.ok && CACHED_COMMANDS.has(cmd)) {
      const body = await response.clone().text();
      const cache = await caches.open(API_CACHE);
      await cache.put(
        cacheKey,
        new Response(body, { headers: { "content-type": "application/json" } })
      );
    }
    return response;
  } catch {
    const cached = await caches.match(cacheKey);
    if (cached) {
      const headers = new Headers(cached.headers);
      headers.set("x-funddesk-offline", "1");
      return new Response(await cached.text(), { status: 200, headers });
    }
    return new Response("离线状态，暂无缓存数据。", {
      status: 503,
      headers: { "content-type": "text/plain; charset=utf-8" }
    });
  }
}
