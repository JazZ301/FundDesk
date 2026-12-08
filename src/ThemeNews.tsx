import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  api,
  formatError,
  formatFetchTime,
  formatPercent,
  ThemeNews as ThemeNewsData,
  ThemeNewsItem
} from "./api";

/** 单条资讯的发布时间，显示月日与时分；完整时间放在 title。 */
function newsTime(value: string): string {
  const [date, clock] = value.trim().split(" ");
  if (!date || !clock) return value;
  return `${date.slice(5)} ${clock.slice(0, 5)}`;
}

function MoveReading({
  label,
  percent,
  hint
}: {
  label: string;
  percent?: number;
  hint: string;
}) {
  const tone = percent == null || percent === 0 ? "flat" : percent > 0 ? "up" : "down";
  return (
    <div className="theme-news-reading">
      <span>{label}</span>
      <strong className={tone}>{formatPercent(percent)}</strong>
      {hint && <em>{hint}</em>}
    </div>
  );
}

export function ThemeNewsPanel({
  code,
  theme,
  quoteRate,
  quoteDay,
  estimatePercent,
  estimateTime
}: {
  code: string;
  theme: string;
  quoteRate?: number;
  quoteDay?: string;
  estimatePercent?: number;
  estimateTime?: string;
}) {
  const [data, setData] = useState<ThemeNewsData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [openError, setOpenError] = useState("");
  const [loadedAt, setLoadedAt] = useState("");
  const requestId = useRef(0);

  const load = useCallback(
    async (force: boolean) => {
      const id = requestId.current + 1;
      requestId.current = id;
      setLoading(true);
      setError("");
      setOpenError("");
      try {
        const value = await api.fundThemeNews(code, force);
        if (requestId.current !== id) return;
        setData(value);
        setLoadedAt(formatFetchTime());
      } catch (reason) {
        if (requestId.current !== id) return;
        setError(formatError(reason));
      } finally {
        if (requestId.current === id) setLoading(false);
      }
    },
    [code]
  );

  useEffect(() => {
    void load(false);
    return () => {
      requestId.current += 1;
    };
  }, [load]);

  // 后端已按时间倒序，这里再排一次，避免缓存或接口顺序变化影响展示。
  const items = useMemo(
    () => [...(data?.items ?? [])].sort((left, right) => right.publishedAt.localeCompare(left.publishedAt)),
    [data]
  );

  const movePercent = estimatePercent ?? quoteRate;
  const moveLabel = estimatePercent != null ? "盘中估算" : "最新净值";
  const moveHint = estimatePercent != null ? estimateTime ?? "" : quoteDay ?? "";
  const bigMove = movePercent != null && Math.abs(movePercent) >= 1;
  // 政策、价格、业绩最容易解释短期净值异动，资金和机构观点只作辅助。
  const explainable = items.filter(
    (item) => item.tag === "政策" || item.tag === "价格" || item.tag === "业绩"
  ).length;

  const open = async (url: string) => {
    try {
      await openUrl(url);
      setOpenError("");
    } catch {
      setOpenError("未能打开浏览器，请稍后重试。");
    }
  };

  const renderItem = (item: ThemeNewsItem) => (
    <article className="theme-news-item" key={item.url}>
      <a
        className="theme-news-title"
        href={item.url}
        title={item.url}
        onClick={(event) => {
          event.preventDefault();
          void open(item.url);
        }}
      >
        {item.title}
      </a>
      {item.summary && <p className="theme-news-summary">{item.summary}</p>}
      <div className="theme-news-meta">
        <span>{item.source || "东方财富"}</span>
        <time dateTime={item.publishedAt} title={item.publishedAt}>{newsTime(item.publishedAt)}</time>
        {item.tag && <em className="theme-news-tag">{item.tag}</em>}
        <a
          className="theme-news-open"
          href={item.url}
          onClick={(event) => {
            event.preventDefault();
            void open(item.url);
          }}
        >
          原文 ↗
        </a>
      </div>
    </article>
  );

  return (
    <section className="swift-card theme-news-card">
      <div className="card-title-row">
        <div>
          <h3>主题新闻</h3>
          <p className="hint">
            {theme}主题 · {data ? `${items.length} 条` : "—"} · 按发布时间倒序 · 东方财富资讯
          </p>
        </div>
        <div className="card-side">
          {loadedAt && <span>获取于 {loadedAt}</span>}
          <button
            className="ghost small"
            disabled={loading}
            onClick={() => void load(true)}
          >
            ⟳ 刷新
          </button>
        </div>
      </div>

      {movePercent != null && (
        <div className={bigMove ? "theme-news-move alert" : "theme-news-move"}>
          <MoveReading label={moveLabel} percent={movePercent} hint={moveHint} />
          <p>
            {items.length === 0
              ? "暂无可关联的资讯，可稍后刷新查看消息面变化。"
              : bigMove
                ? explainable > 0
                  ? `波动偏大：${explainable}/${items.length} 条资讯属于政策、价格或业绩面，更可能解释本次涨跌。`
                  : "波动偏大，但近期资讯以资金面和机构观点为主，暂无明显消息面解释。"
                : "下列资讯与基金主题直接相关，可结合标签判断消息面对净值的影响。"}
          </p>
        </div>
      )}

      {data && !loading && (data.refreshFailed || error) && (
        <p className="note">刷新失败，显示上次获取的资讯。</p>
      )}
      {openError && <p className="note">{openError}</p>}

      {loading && !data && (
        <p className="theme-news-state">正在获取「{theme}」相关资讯…</p>
      )}
      {!loading && error && !data && (
        <div className="theme-news-state is-error" role="alert">
          <span>主题资讯加载失败：{error}</span>
          <button className="ghost small" onClick={() => void load(true)}>重试</button>
        </div>
      )}
      {!loading && !error && items.length === 0 && (
        <p className="theme-news-state">暂未检索到与该主题直接相关的资讯，可稍后刷新。</p>
      )}
      {items.length > 0 && <div className="theme-news-list">{items.map(renderItem)}</div>}
      {loading && data && <p className="hint">正在刷新资讯…</p>}
    </section>
  );
}
