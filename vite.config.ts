import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const mobileBuild = process.env.VITE_APP_TARGET === "mobile";

/** 生成当前构建包含的全部 assets 清单，供 Service Worker 更新时清理旧哈希资源。 */
function swAssetsManifest() {
  return {
    name: "sw-assets-manifest",
    apply: "build",
    generateBundle(_options, bundle) {
      const assets = Object.keys(bundle)
        .filter((name) => name.startsWith("assets/"))
        .map((name) => `/${name}`)
        .sort();
      this.emitFile({
        type: "asset",
        fileName: "sw-assets.json",
        source: JSON.stringify(assets)
      });
    }
  };
}

export default defineConfig({
  plugins: [react(), ...(mobileBuild ? [swAssetsManifest()] : [])],
  resolve: {
    alias: {
      // 移动端网页构建直接静态引入 MobileRoot：和入口打进同一个包、CSS 直接写进
      // index.html，避免入口 JS 执行后才去请求 MobileRoot 的串行瀑布。
      // 桌面端构建仍按需加载，只在 ?mobile=1 时拉取。
      "@mobile-root": fileURLToPath(
        new URL(
          mobileBuild ? "./src/mobile/rootStatic.ts" : "./src/mobile/rootLazy.ts",
          import.meta.url
        )
      )
    }
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    proxy: {
      "/api": "http://127.0.0.1:8788"
    }
  },
  build: {
    target: "safari15",
    sourcemap: false
  }
});