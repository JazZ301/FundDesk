const SHELL_CACHE = "funddesk-shell-v13";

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
        await Promise.allSettled(
          ["/icons/icon-180.png", "/icons/icon-192.png", "/icons/icon-512.png"].map((url) =>
            cache.add(url)
          )
        );
        const manifest = await fetch("/manifest.webmanifest", { cache: "reload" });
        if (manifest.ok) {
          await cache.put("/manifest.webmanifest", manifest);
        }
        const assetList = await fetch("/sw-assets.json", { cache: "no-store" });
        if (assetList.ok) {
          const list = await assetList.json();
          if (Array.isArray(list)) {
            await cache.put(
              "/sw-assets.json",
              new Response(JSON.stringify(list), {
                headers: { "content-type": "application/json" }
              })
            );
          }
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
      // 新版本激活时清理当前缓存里不再被页面壳引用的旧带哈希资源。
      try {
        const cache = await caches.open(SHELL_CACHE);
        const shell = await cache.match("/", { ignoreVary: true });
        const assetList = await cache.match("/sw-assets.json", { ignoreVary: true });
        // 只有拿到当前构建的完整资源清单时才清理，避免误删当前版本的按需分包。
        if (shell && assetList) {
          const html = await shell.text();
          const keep = new Set(
            [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map((match) => match[1])
          );
          const list = await assetList.json();
          if (Array.isArray(list)) {
            for (const path of list) keep.add(path);
          }
          const requests = await cache.keys();
          await Promise.all(
            requests
              .filter((request) => {
                const path = new URL(request.url).pathname;
                return path.startsWith("/assets/") && !keep.has(path);
              })
              .map((request) => cache.delete(request))
          );
        }
      } catch {
        // 清理旧资源失败不影响缓存使用。
      }
      await self.clients.claim();
    })()
  );
});

self.addEventListener("message", (event) => {
  if (!event.data || event.data.type !== "refresh-shell") return;
  event.waitUntil(
    (async () => {
      try {
        const response = await fetch("/", { cache: "no-store" });
        if (response.ok) {
          const cache = await caches.open(SHELL_CACHE);
          await cache.put("/", response.clone());
        }
      } catch {
        // 网络不可用时保留现有缓存。
      } finally {
        if (event.ports && event.ports[0]) event.ports[0].postMessage("done");
      }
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

  // 页面导航先返回缓存的壳，网络请求在后台更新缓存，下一次启动生效。
  // 弱网或断网时不必等网络超时，也能立刻打开上次的页面壳。
  if (request.mode === "navigate") {
    const network = fetch(request).then(async (response) => {
      if (!response.ok && response.status >= 500) throw new Error("upstream");
      const cache = await caches.open(SHELL_CACHE);
      await cache.put("/", response.clone());
      return response;
    });
    event.waitUntil(network.catch(() => undefined));
    event.respondWith(
      (async () => {
        const cache = await caches.open(SHELL_CACHE);
        const cached = await cache.match("/", { ignoreVary: true });
        if (cached) return cached;
        try {
          return await network;
        } catch {
          return Response.error();
        }
      })()
    );
    return;
  }

  event.respondWith(
    (async () => {
      const cached = await caches.match(request, { ignoreVary: true });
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
