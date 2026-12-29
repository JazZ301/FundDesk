import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useMobile } from "../context";
import { AppBar, Icon, IconButton, Page } from "../ui";

const TREEMAP_URL = "https://52etf.site/";
// 52etf.site 宽版顶部要 ≥1200 CSS px 才不重叠：竖屏按 1200 逻辑宽缩略，横屏约 0.70 可读。
const TREEMAP_DESKTOP_WIDTH = 1200;
const TREEMAP_SLOW_MS = 12_000;
const TREEMAP_FAIL_MS = 25_000;

function openExternal() {
  window.open(TREEMAP_URL, "_blank", "noopener,noreferrer");
}

export default function TreemapScreen() {
  const { back } = useMobile();
  const [reloadKey, setReloadKey] = useState(0);
  const [loading, setLoading] = useState(true);
  const [slow, setSlow] = useState(false);
  const [failed, setFailed] = useState(false);
  const [forcedLandscape, setForcedLandscape] = useState(false);
  const [wrapWidth, setWrapWidth] = useState(0);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setLoading(true);
    setSlow(false);
    setFailed(false);
    const slowTimer = window.setTimeout(() => setSlow(true), TREEMAP_SLOW_MS);
    const failTimer = window.setTimeout(() => setFailed(true), TREEMAP_FAIL_MS);
    return () => {
      window.clearTimeout(slowTimer);
      window.clearTimeout(failTimer);
    };
  }, [reloadKey]);

  useEffect(() => {
    const markOffline = () => setFailed(true);
    window.addEventListener("offline", markOffline);
    return () => window.removeEventListener("offline", markOffline);
  }, []);

  useLayoutEffect(() => {
    const node = wrapRef.current;
    if (!node) return;
    const measure = () => setWrapWidth(node.clientWidth);
    measure();
    if (typeof ResizeObserver === "undefined") {
      window.addEventListener("resize", measure);
      return () => window.removeEventListener("resize", measure);
    }
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  const scale = wrapWidth > 0 && wrapWidth < TREEMAP_DESKTOP_WIDTH
    ? wrapWidth / TREEMAP_DESKTOP_WIDTH
    : 1;

  const reload = () => setReloadKey((value) => value + 1);

  const leave = () => {
    if (forcedLandscape) {
      setForcedLandscape(false);
      return;
    }
    back();
  };

  useEffect(() => {
    if (!forcedLandscape) return;
    const exitWhenDeviceRotated = () => {
      if (window.innerWidth > window.innerHeight) setForcedLandscape(false);
    };
    window.addEventListener("resize", exitWhenDeviceRotated);
    window.addEventListener("orientationchange", exitWhenDeviceRotated);
    return () => {
      window.removeEventListener("resize", exitWhenDeviceRotated);
      window.removeEventListener("orientationchange", exitWhenDeviceRotated);
    };
  }, [forcedLandscape]);

  return (
    <Page className={`m-treemap-page${forcedLandscape ? " m-treemap-forced" : ""}`}>
      <AppBar
        compact
        title="大盘云图"
        subtitle={forcedLandscape ? "横屏模式 · 点返回退出横屏" : "52etf.site · 延迟行情 · 非 Level-2"}
        onBack={leave}
        actions={
          <>
            <IconButton icon="external" label="在浏览器打开大盘云图" onClick={openExternal} />
            <IconButton icon="refresh" label="重新加载大盘云图" onClick={reload} primary />
          </>
        }
      />
      <div className="m-treemap-body">
        <div className="m-treemap-hint">
          <span>竖屏为<b>全景缩略</b>，看细节请横屏</span>
          <span>{failed ? "没加载出来" : loading ? "加载中…" : "已加载"}</span>
        </div>
        <div className="m-treemap-stage" ref={wrapRef}>
          <iframe
            key={reloadKey}
            className="m-treemap-frame"
            src={TREEMAP_URL}
            title="大盘云图 · 52etf.site"
            allow="fullscreen"
            allowFullScreen
            referrerPolicy="origin"
            style={scale < 1 ? {
              width: `${100 / scale}%`,
              height: `${100 / scale}%`,
              transform: `scale(${scale})`,
              transformOrigin: "0 0"
            } : undefined}
            onLoad={() => {
              setLoading(false);
              setSlow(false);
              setFailed(false);
            }}
          />
          {loading && !failed && (
            <div className="m-treemap-loading" role="status">
              <span className="m-spinner" />
              <b>正在加载大盘云图…</b>
              <span>52etf.site · 需联网访问</span>
            </div>
          )}
          {loading && !failed && slow && (
            <div className="m-treemap-slow" role="status">
              <span>加载较慢，可去浏览器打开</span>
              <button type="button" onClick={openExternal}>去浏览器 ↗</button>
            </div>
          )}
          {failed && (
            <div className="m-treemap-failed" role="alert">
              <div className="m-treemap-failed-icon"><Icon name="cloud" size={30} /></div>
              <b>云图暂时打不开</b>
              <p>52etf.site 可能暂时不可用，或当前网络无法访问。可以在浏览器打开，或稍后重试。</p>
              <div className="m-treemap-failed-actions">
                <button type="button" className="primary" onClick={reload}>重试</button>
                <button type="button" className="ghost" onClick={openExternal}>在浏览器打开 ↗</button>
              </div>
            </div>
          )}
          {!failed && !loading && (
            <div className="m-treemap-rotate">
              <div className="m-treemap-rotate-copy">
                <b>横屏查看，文字与个股更清楚</b>
                <span>1200 逻辑宽 → 0.70 缩放</span>
              </div>
              <button type="button" onClick={() => setForcedLandscape(true)}>
                <Icon name="rotate" size={15} />
                横屏查看
              </button>
            </div>
          )}
        </div>
        <p className="m-treemap-src">
          数据来自 52etf.site（爱盯盘）· 页面内约 8 秒自动刷新 · 延迟行情
        </p>
      </div>
    </Page>
  );
}
