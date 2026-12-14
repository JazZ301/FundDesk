import { useState, type ReactNode } from "react";
import Modal from "./Modal";

type Platform = "ios" | "android";

const FUND_ROWS = [
  ["易方达沪深300ETF联接A", "+10.37%"],
  ["华安黄金ETF联接A", "+13.71%"],
  ["大成中证红利指数A", "−2.76%"]
];

const HOME_APPS = [
  "相机",
  "照片",
  "天气",
  "日历",
  "地图",
  "基金看板",
  "设置",
  "浏览器"
];

function PhoneShell({ children, home = false }: { children: ReactNode; home?: boolean }) {
  return (
    <div className={`home-demo-phone${home ? " home" : ""}`}>
      <span className="home-demo-notch" aria-hidden="true" />
      <div className="home-demo-screen">{children}</div>
    </div>
  );
}

function BrowserBar({ platform = "ios" }: { platform?: Platform }) {
  return (
    <div className="home-demo-browser">
      <span className="home-demo-lock" aria-hidden="true" />
      <span>fund.52310.cn</span>
      <span className={platform === "android" ? "home-demo-menu-trigger" : "home-demo-dots"}>
        {platform === "android" ? "⋮" : "•••"}
      </span>
    </div>
  );
}

function MiniApp() {
  return (
    <div className="home-demo-mini">
      <div className="home-demo-mini-hero">
        <small>今日持仓</small>
        <b>¥181,752.80</b>
        <span>+¥123.93 · +0.07%</span>
      </div>
      <div className="home-demo-mini-head"><b>我的基金</b><span>8 只</span></div>
      {FUND_ROWS.map(([name, rate]) => (
        <div className="home-demo-mini-row" key={name}>
          <i aria-hidden="true" />
          <b>{name}</b>
          <em className={rate.startsWith("−") ? "down" : ""}>{rate}</em>
        </div>
      ))}
    </div>
  );
}

function Toolbar({ share = false, android = false }: { share?: boolean; android?: boolean }) {
  return (
    <div className="home-demo-toolbar">
      <span>‹</span>
      <span>›</span>
      {android
        ? <span>⌂</span>
        : <span className={`home-demo-share${share ? " hl" : ""}`}>↑</span>}
      <span>▢</span>
    </div>
  );
}

function StepOnePhone() {
  return (
    <PhoneShell>
      <div className="home-demo-status"><span>9:41</span><span>●●●</span></div>
      <BrowserBar />
      <MiniApp />
      <Toolbar />
    </PhoneShell>
  );
}

function StepTwoPhone({ platform }: { platform: Platform }) {
  if (platform === "android") {
    return (
      <PhoneShell>
        <div className="home-demo-status"><span>9:41</span><span>●●●</span></div>
        <BrowserBar platform="android" />
        <div className="home-demo-android-menu">
          <span>新建标签页</span>
          <span>书签</span>
          <span>下载</span>
          <span className="hl"><b>▣</b>添加到主屏幕</span>
          <span>设置</span>
        </div>
        <MiniApp />
        <Toolbar android />
      </PhoneShell>
    );
  }
  return (
    <PhoneShell>
      <div className="home-demo-status"><span>9:41</span><span>●●●</span></div>
      <BrowserBar />
      <MiniApp />
      <Toolbar share />
      <div className="home-demo-share-sheet">
        <span className="home-demo-sheet-handle" aria-hidden="true" />
        <strong>分享</strong>
        <span>A 拷贝</span>
        <span>＋ 添加到书签</span>
        <span className="hl">▣ 添加到主屏幕</span>
      </div>
    </PhoneShell>
  );
}

function StepThreePhone() {
  return (
    <PhoneShell home>
      <div className="home-demo-home">
        <span className="home-demo-home-time">9:41</span>
        <div className="home-demo-app-grid">
          {HOME_APPS.map((name) => (
            <div className={`home-demo-app${name === "基金看板" ? " fund" : ""}`} key={name}>
              <i aria-hidden="true">{name === "基金看板" ? "▥" : ""}</i>
              <span>{name}</span>
            </div>
          ))}
        </div>
        <span className="home-demo-toast">已添加到桌面</span>
        <span className="home-demo-corner-note">点图标<br />直接打开</span>
      </div>
    </PhoneShell>
  );
}

export default function MobileHomeScreenDemo({
  onClose,
  onOpenSite
}: {
  onClose: () => void;
  onOpenSite: () => void;
}) {
  const [platform, setPlatform] = useState<Platform>("ios");

  return (
    <Modal title="添加到手机桌面" className="mobile-home-demo-modal" onClose={onClose}>
      <p className="home-demo-subtitle">把基金看板放到手机桌面，之后像 App 一样全屏打开</p>
      <div className="home-demo-toolbar-row">
        <div className="home-demo-platform" role="tablist" aria-label="手机平台">
          <button
            type="button"
            role="tab"
            aria-selected={platform === "ios"}
            className={platform === "ios" ? "active" : ""}
            onClick={() => setPlatform("ios")}
          >
            iPhone / iPad
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={platform === "android"}
            className={platform === "android" ? "active" : ""}
            onClick={() => setPlatform("android")}
          >
            Android
          </button>
        </div>
        <span className="home-demo-badge">3 步完成</span>
      </div>

      <div className="home-demo-warning" role="note">
        <span className="home-demo-warning-icon" aria-hidden="true">!</span>
        <div>
          <strong>必须使用手机浏览器打开</strong>
          <span>
            请用 Safari、Chrome、Edge 等浏览器；不要使用微信、QQ 或其他 App 的内置浏览器，
            否则可能无法添加到桌面，登录状态也可能丢失。
          </span>
        </div>
      </div>

      <div className="home-demo-steps">
        <section className="home-demo-step" aria-labelledby="home-demo-step-1">
          <div className="home-demo-step-head"><b>1</b><strong id="home-demo-step-1">打开网页版</strong></div>
          <div className="home-demo-phone-wrap"><StepOnePhone /></div>
          <p>用手机浏览器打开 <strong>fund.52310.cn</strong>，先登录并同步重要数据。</p>
          <small>也可以扫描关于页的二维码直接打开</small>
        </section>
        <section className="home-demo-step" aria-labelledby="home-demo-step-2">
          <div className="home-demo-step-head"><b>2</b><strong id="home-demo-step-2">添加到主屏幕</strong></div>
          <div className="home-demo-phone-wrap"><StepTwoPhone platform={platform} /></div>
          <p>
            {platform === "ios"
              ? "点 Safari 底部的分享按钮，向上滑动，再点「添加到主屏幕」。"
              : "点 Chrome 右上角的 ⋮，选择「添加到主屏幕」或「安装应用」。"}
          </p>
          <small>
            {platform === "ios"
              ? "Safari 底部的方框向上箭头就是分享"
              : "不同 Android 浏览器可能叫「添加到主屏幕」或「安装应用」"}
          </small>
        </section>
        <section className="home-demo-step" aria-labelledby="home-demo-step-3">
          <div className="home-demo-step-head"><b>3</b><strong id="home-demo-step-3">从桌面打开</strong></div>
          <div className="home-demo-phone-wrap"><StepThreePhone /></div>
          <p>名称保持「基金看板」，点右上角「添加」。之后从桌面图标直接全屏打开。</p>
          <small>图标只是快捷方式，不会复制或自动上传数据</small>
        </section>
      </div>

      <div className="home-demo-note">
        <strong>说明</strong>
        <span>添加前请先用手机号登录并同步；换浏览器或清理站点数据前，也请先同步或导出备份。</span>
      </div>
      <div className="home-demo-foot">
        <span>演示仅展示操作位置，不影响当前数据</span>
        <div className="section-actions">
          <button type="button" className="ghost" onClick={onOpenSite}>打开网页版</button>
          <button type="button" className="primary" onClick={onClose}>知道了</button>
        </div>
      </div>
    </Modal>
  );
}
