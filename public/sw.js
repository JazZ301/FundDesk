const SHELL_CACHE = "funddesk-shell-v7";

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      try {
        const cache = await caches.open(SHELL_CACHE);
        const html = await (await fetch("/", { cache: "no-store" })).text();
        const assets = [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map(
          (match) => match[1]
        );
        await cache.addAll(["/", ...assets]);
        const manifest = await fetch("/manifest.webmanifest", { cache: "reload" });
        if (manifest.ok) {
          await cache.put("/manifest.webmanifest", manifest);
        }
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
          .filter((key) => key !== SHELL_CACHE)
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

  // 账号接口和业务接口一律走网络，避免同一设备切换账号后读到上一个人的数据。
  if (url.pathname.startsWith("/api/")) return;
  if (request.method !== "GET") return;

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
