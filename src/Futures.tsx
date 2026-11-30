import { useVisibleRefresh } from "./useVisibleRefresh";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import {
  api,
  formatChinaTime,
  formatDataTime,
  formatError,
  formatFetchTime,
  formatMoney,
  formatPercent,
  formatSigned,
  futuresKind,
  futuresTitle,
  FUTURES_ORDER,
  FuturesDetail as FuturesDetailData,
  FuturesIntraday,
  FuturesQuote,
  FuturesSuggestion,
  swiftDate
} from "./api";
import { CandleChart, CandlePoint, FuturesIntradayChart, MacdChart, TrendChart } from "./chart";
import Modal from "./Modal";
import { futuresSession, type FuturesSession } from "./futuresSession";

const QUOTE_REFRESH_MS = 5_000;
const MINUTE_MS = 60_000;

const quoteTimeFormatter = new Intl.DateTimeFormat("sv-SE", {
  timeZone: "Asia/Shanghai",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false
});

function quoteTime(time: number) {
  return quoteTimeFormatter.format(swiftDate(time));
}

const MAX_INTRADAY_CACHE_ENTRIES = 128;
const intradayCache = new Map<string, { series: FuturesIntraday; fetchedAt: number }>();
const intradayRequests = new Map<string, Promise<FuturesIntraday>>();

function preferIntraday(symbol: string, series: FuturesIntraday) {
  const previous = intradayCache.get(symbol)?.series;
  const latest = series.points.at(-1)?.time ?? -Infinity;
  const previousLatest = previous?.points.at(-1)?.time ?? -Infinity;
  return previous && (
    previousLatest > latest || (previousLatest === latest && previous.sessionEnd != null && series.sessionEnd == null)
  ) ? previous : series;
}

function loadIntraday(symbol: string, refreshAt: number): Promise<FuturesIntraday> {
  const pending = intradayRequests.get(symbol);
  if (pending) return pending;
  const cached = intradayCache.get(symbol);
  if (cached && cached.fetchedAt >= refreshAt && Date.now() - cached.fetchedAt < MINUTE_MS) {
    return Promise.resolve(cached.series);
  }
  const request = api.futuresIntraday(symbol)
    .then((series) => {
      if (intradayRequests.get(symbol) !== request) return series;
      const current = preferIntraday(symbol, series);
      intradayCache.delete(symbol);
      intradayCache.set(symbol, { series: current, fetchedAt: Date.now() });
      if (intradayCache.size > MAX_INTRADAY_CACHE_ENTRIES) {
        const oldest = intradayCache.keys().next();
        if (!oldest.done) intradayCache.delete(oldest.value);
      }
      return current;
    })
    .finally(() => {
      if (intradayRequests.get(symbol) === request) intradayRequests.delete(symbol);
    });
  intradayRequests.set(symbol, request);
  return request;
}
function quoteChange(quote?: FuturesQuote): number | undefined {
  if (!quote?.reference) return undefined;
  return quote.price - quote.reference;
}

function quoteRate(quote?: FuturesQuote): number | undefined {
  if (!quote?.reference) return undefined;
  return ((quote.price - quote.reference) / Math.abs(quote.reference)) * 100;
}

function quoteAmplitude(quote?: FuturesQuote): number | undefined {
  if (!quote?.reference || quote.high == null || quote.low == null) return undefined;
  return ((quote.high - quote.low) / Math.abs(quote.reference)) * 100;
}

function Sparkline({ symbol, refreshAt }: { symbol: string; refreshAt: number }) {
  const [series, setSeries] = useState(() => intradayCache.get(symbol)?.series);
  const [failed, setFailed] = useState(false);
  const gradientId = useId();

  useEffect(() => {
    let active = true;
    setFailed(false);
    loadIntraday(symbol, refreshAt)
      .then((value) => { if (active) setSeries(value); })
      .catch(() => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [symbol, refreshAt]);

  const plot = useMemo(() => {
    const session = futuresSession(series);
    if (!session) return null;
    const { points, first, last, end: sessionEnd, duration, positions } = session;
    const reference = series?.reference;
    const baseline = reference != null && Number.isFinite(reference) && reference !== 0 ? reference : undefined;
    const values = points.map((point) => point.value);
    const low = Math.min(...values, baseline ?? Infinity);
    const high = Math.max(...values, baseline ?? -Infinity);
    const span = high - low;
    const padding = Math.max(span * 0.07, Math.abs(high) * 0.0001, 0.0001);
    const y = (value: number) => 43 - (value - low + padding) / (span + padding * 2) * 42;
    const x = (seconds: number) => duration > 0 ? 1 + seconds / duration * 98 : 1;
    const segments: { x: number; y: number }[][] = [];
    positions.forEach(({ elapsed, breakBefore }, index) => {
      if (index === 0 || breakBefore) segments.push([]);
      segments.at(-1)!.push({ x: x(elapsed), y: y(points[index].value) });
    });
    const paths = segments.map(segment => {
      const start = segment[0];
      const end = segment[segment.length - 1];
      const line = segment.map((point, index) => `${index === 0 ? "M" : "L"}${point.x},${point.y}`).join(" ");
      return { line, area: `${line} L${end.x},44 L${start.x},44 Z` };
    });
    return {
      first, last, sessionEnd, paths,
      baselineY: baseline === undefined ? undefined : y(baseline),
      direction: baseline === undefined || last.value === baseline ? "" : last.value > baseline ? "up" : "down",
      endX: x(positions[positions.length - 1].elapsed),
      endY: y(last.value)
    };
  }, [series]);

  if (!plot) {
    return <span className="sparkline-placeholder">{failed || series ? "分时暂不可用" : "获取分时…"}</span>;
  }
  const { first, last, sessionEnd, paths, baselineY, direction, endX, endY } = plot;
  const range = `${formatDataTime(first.time)} 至 ${formatDataTime(last.time)} 北京时间`;

  return (
    <span className={`futures-sparkline ${direction}`} title={`已绘制 ${range}`}>
      <svg className="sparkline" viewBox="0 0 100 44" preserveAspectRatio="none" role="img" aria-label={`分时走势，${range}`}>
        <defs>
          <linearGradient id={gradientId} x2="0" y2="1">
            <stop offset="0%" stopColor="currentColor" stopOpacity="0.24" />
            <stop offset="100%" stopColor="currentColor" stopOpacity="0" />
          </linearGradient>
        </defs>
        {baselineY !== undefined && <line className="sparkline-zero" x1="0" y1={baselineY} x2="100" y2={baselineY}
          strokeDasharray="3 3" vectorEffect="non-scaling-stroke" />}
        {paths.map(({ line, area }, index) => <g key={index}>
          <path d={area} fill={`url(#${gradientId})`} />
          <path d={line} fill="none" stroke="currentColor" strokeWidth="1.4"
            strokeLinecap="round" vectorEffect="non-scaling-stroke" />
        </g>)}
        <line x1={endX} x2={endX} y1={endY} y2={endY} stroke="currentColor" strokeWidth="2.5"
          strokeLinecap="round" vectorEffect="non-scaling-stroke" />
      </svg>
      <span className="sparkline-times">
        <span>{formatChinaTime(first.time)}</span>
        {sessionEnd !== first.time && <span>{formatChinaTime(sessionEnd)}</span>}
      </span>
    </span>
  );
}

const DETAIL_TABS = [
  { id: "intraday", label: "分时" },
  { id: "five", label: "五日" },
  { id: "daily", label: "日K" },
  { id: "weekly", label: "周K" },
  { id: "monthly", label: "月K" }
] as const;

type DetailTab = (typeof DETAIL_TABS)[number]["id"];

function macd(values: number[]): { dif: number[]; dea: number[]; histogram: number[] } {
  const ema = (source: number[], period: number) => {
    const multiplier = 2 / (period + 1);
    const result: number[] = [];
    for (const value of source) {
      result.push(result.length ? value * multiplier + result[result.length - 1] * (1 - multiplier) : value);
    }
    return result;
  };
  const fast = ema(values, 12);
  const slow = ema(values, 26);
  const dif = fast.map((value, index) => value - slow[index]);
  const dea = ema(dif, 9);
  const histogram = dif.map((value, index) => (value - dea[index]) * 2);
  return { dif, dea, histogram };
}

function FuturesMacd({ labels, values, session }: { labels: string[]; values: number[]; session?: FuturesSession }) {
  const indicators = macd(values);
  const index = indicators.dif.length - 1;
  return (
    <>
      <div className="chart-subhead macd-readout">
        <span>MACD（12, 26, 9）</span>
        <span>DIF <b>{indicators.dif[index]?.toFixed(3) ?? "—"}</b></span>
        <span>DEA <b>{indicators.dea[index]?.toFixed(3) ?? "—"}</b></span>
        <span>柱 <b className={(indicators.histogram[index] ?? 0) >= 0 ? "up" : "down"}>{indicators.histogram[index]?.toFixed(3) ?? "—"}</b></span>
      </div>
      <MacdChart labels={labels} {...indicators} height={170} session={session} />
    </>
  );
}

function CandlePanel({ data, tab }: { data: FuturesDetailData; tab: DetailTab }) {
  const bars = tab === "weekly" ? data.weekly : tab === "monthly" ? data.monthly : data.daily;
  const visible = bars.slice(-120);
  const candles: CandlePoint[] = visible.map((bar) => ({
    label: swiftDate(bar.day).toLocaleDateString("zh-CN", {
      timeZone: "Asia/Shanghai",
      year: "2-digit",
      month: "2-digit",
      day: "2-digit"
    }),
    open: bar.open,
    close: bar.close,
    low: bar.low,
    high: bar.high
  }));
  const indicators = useMemo(
    () => macd(visible.map((bar) => bar.close)),
    [visible]
  );
  const index = indicators.dif.length - 1;
  return (
    <>
      <CandleChart candles={candles} height={380} />
      <div className="chart-subhead macd-readout">
        <span>MACD（12, 26, 9）</span>
        <span>DIF <b>{indicators.dif[index]?.toFixed(3) ?? "—"}</b></span>
        <span>DEA <b>{indicators.dea[index]?.toFixed(3) ?? "—"}</b></span>
        <span>柱 <b className={(indicators.histogram[index] ?? 0) >= 0 ? "up" : "down"}>{indicators.histogram[index]?.toFixed(3) ?? "—"}</b></span>
        <span className="hint">最近 {visible.length} 根</span>
      </div>
      <MacdChart
        labels={candles.map((candle) => candle.label)}
        histogram={indicators.histogram}
        dif={indicators.dif}
        dea={indicators.dea}
        height={170}
      />
    </>
  );
}

function FivePanel({ data }: { data: FuturesDetailData }) {
  const five = data.five;
  const points = useMemo(() => {
    if (!five) return [];
    return five.sessions.flatMap((session) =>
      session.prices.map((value) => ({
        label: swiftDate(session.day).toLocaleDateString("zh-CN", {
          timeZone: "Asia/Shanghai",
          month: "2-digit",
          day: "2-digit"
        }),
        value
      }))
    );
  }, [five]);

  return (
    <>
      <p className="hint">
        {five?.isMinuteSeries ? "近五个交易日分钟走势" : "近五个交易日日线 · 分钟数据暂不可用"}
        {!five?.isMinuteSeries && five?.sessions.length ? " · 末点可能为盘中价" : ""}
      </p>
      <TrendChart
        baselineLabel="参考价"
        labels={points.map((point) => point.label)}
        values={points.map((point) => point.value)}
        baseline={five?.reference}
        height={400}
        emptyText={five ? "暂无五日数据" : "五日数据暂不可用"}
      />
      {points.length >= 35 && <FuturesMacd labels={points.map((point) => point.label)}
        values={points.map((point) => point.value)} />}
    </>
  );
}

function FuturesDetailPanel({
  symbol,
  initialQuote,
  onBack
}: {
  symbol: string;
  initialQuote?: FuturesQuote;
  onBack: () => void;
}) {
  const [data, setData] = useState<FuturesDetailData | null>(null);
  const [tab, setTab] = useState<DetailTab>("intraday");
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [checkedAt, setCheckedAt] = useState("");

  const load = useCallback(() => {
    setLoading(true);
    api
      .futuresDetail(symbol)
      .then((value) => {
        setData(value);
        setCheckedAt(formatFetchTime());
        setError("");
      })
      .catch((reason) => setError(formatError(reason)))
      .finally(() => setLoading(false));
  }, [symbol]);

  useEffect(() => {
    setData(null);
    setTab("intraday");
    load();
  }, [load]);

  const detailQuote = data?.quote;
  const quote = initialQuote && (!detailQuote || initialQuote.time >= detailQuote.time)
    ? initialQuote : detailQuote;
  const change = quoteChange(quote);
  const changeRate = quoteRate(quote);
  const amplitude = quoteAmplitude(quote);
  const intraday = data?.intraday
    ? preferIntraday(symbol, data.intraday)
    : intradayCache.get(symbol)?.series;
  const session = useMemo(() => futuresSession(intraday), [intraday]);
  const intradayPoints = session?.points ?? [];
  const labels = intradayPoints.map((point) => formatDataTime(point.time));

  return (
    <div className="futures-detail">
      <header className="topbar futures-detail-header">
        <div className="page-heading page-heading-back">
          <button className="detail-back" onClick={onBack}>‹ 返回期货列表</button>
          <h1>{data?.title ?? futuresTitle(symbol)}</h1>
          <p className="subtitle">{symbol} · {quote?.kind ?? futuresKind(symbol)}</p>
        </div>
        <p className="subtitle futures-detail-source">新浪财经 · 北京时间</p>
      </header>
      <section className="panel futures-detail-panel">
        <div className="futures-detail-top">
          <h3>最新报价</h3>
          <div>
            {checkedAt && <span>获取于 {checkedAt}</span>}
            <button className="ghost small" onClick={load} disabled={loading}>
              {loading ? "刷新中…" : "⟳ 刷新"}
            </button>
          </div>
        </div>

        <div className="futures-quote-summary">
          <div className="futures-price-row">
            <div className="futures-price">
              <strong className={(change ?? 0) >= 0 ? "up" : "down"}>{formatMoney(quote?.price)}</strong>
              <span className={(change ?? 0) >= 0 ? "up" : "down"}>
                {formatSigned(change)}
              </span>
              <span className={(change ?? 0) >= 0 ? "up" : "down"}>
                {formatPercent(changeRate)}
              </span>
            </div>
            <span className="hint quote-time">
              {quote ? `报价 ${quoteTime(quote.time).slice(5)}` : "暂无报价"}
            </span>
          </div>
          <div className="futures-stats">
            <div><span>今开</span><strong>{formatMoney(quote?.open)}</strong></div>
            <div><span>最高</span><strong>{formatMoney(quote?.high)}</strong></div>
            <div><span>最低</span><strong>{formatMoney(quote?.low)}</strong></div>
            <div><span>参考价</span><strong>{formatMoney(quote?.reference)}</strong></div>
            <div><span>振幅</span><strong>{amplitude != null ? `${amplitude.toFixed(2)}%` : "—"}</strong></div>
            <div><span>持仓量</span><strong>{quote?.openInterest?.toLocaleString("zh-CN") ?? "—"}</strong></div>
          </div>
        </div>

        {error && <p className="error">{error}</p>}
        {data?.errors?.map((message) => <p className="note" key={message}>{formatError(message)}</p>)}

        <div className="tabs page-tabs" aria-label="期货图表周期">
          {DETAIL_TABS.map((item) => (
            <button
              key={item.id}
              className={tab === item.id ? "active" : ""}
              onClick={() => setTab(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>

        <div className="futures-chart-head">
          <h3>
            {tab === "intraday" ? "分时走势" :
              tab === "five" ? "五日走势" :
              tab === "daily" ? "日K走势" :
              tab === "weekly" ? "周K走势" : "月K走势"}
          </h3>
          <span>{checkedAt && `获取于 ${checkedAt}`}</span>
          <button className="ghost small" onClick={load} disabled={loading}>
            {loading ? "刷新中…" : "⟳ 刷新"}
          </button>
        </div>
        <div className="futures-chart-body">
          {tab === "intraday" && (
            <>
              <FuturesIntradayChart trend={intraday} session={session} loading={loading} />
              {intradayPoints.length >= 35 && <FuturesMacd labels={labels} session={session}
                values={intradayPoints.map((point) => point.value)} />}
            </>
          )}
          {tab === "five" && <FivePanel data={data ?? {
            instrument: symbol,
            title: futuresTitle(symbol),
            daily: [],
            weekly: [],
            monthly: [],
            errors: []
          }} />}
          {(tab === "daily" || tab === "weekly" || tab === "monthly") && data && (
            <CandlePanel data={data} tab={tab} />
          )}
          {!data && tab !== "intraday" && <div className="empty">正在获取数据…</div>}
        </div>
      </section>
    </div>
  );
}

function AddFuturesModal({
  existing,
  onClose,
  onAdded
}: {
  existing: Set<string>;
  onClose: () => void;
  onAdded: (quotes: FuturesQuote[]) => void;
}) {
  const [keyword, setKeyword] = useState("");
  const [results, setResults] = useState<FuturesSuggestion[]>([]);
  const [loading, setLoading] = useState(false);
  const [adding, setAdding] = useState<string | null>(null);
  const [error, setError] = useState("");
  const searchId = useRef(0);

  useEffect(() => {
    const request = ++searchId.current;
    const query = keyword.trim();
    if (!query) {
      setResults([]);
      setLoading(false);
      return;
    }
    setLoading(true);
    const handle = window.setTimeout(() => {
      api
        .searchFutures(query)
        .then((items) => {
          if (request === searchId.current) {
            setResults(items);
            setError("");
          }
        })
        .catch((reason) => {
          if (request === searchId.current) {
            setResults([]);
            setError(formatError(reason));
          }
        })
        .finally(() => {
          if (request === searchId.current) setLoading(false);
        });
    }, 250);
    return () => {
      window.clearTimeout(handle);
      if (request === searchId.current) searchId.current += 1;
    };
  }, [keyword]);

  const add = async (suggestion: FuturesSuggestion) => {
    if (adding) return;
    setAdding(suggestion.symbol);
    try {
      const quotes = await api.addFutures(suggestion.symbol, suggestion.title);
      onAdded(quotes);
      onClose();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setAdding(null);
    }
  };

  return (
    <Modal className="add-modal" title="添加期货" initialFocus=".search" onClose={onClose}>
      <p className="hint">内置品种固定展示；可拖动列表左侧 ≡ 或按 Alt+↑/↓ 调整顺序，新增品种会追加在末尾，可单独移除。</p>
      <input
        className="search"
        placeholder="搜索期货名称、代码或拼音"
        value={keyword}
        onChange={(event) => setKeyword(event.target.value)}
      />
      {loading && <p className="hint">搜索中…</p>}
      {error && <p className="error">{error}</p>}
      {!keyword.trim() && (
        <div className="search-suggestions">
          <p className="hint">输入名称、代码或拼音查找外盘期货</p>
          <div>
            <button className="ghost small" onClick={() => setKeyword("原油")}>原油</button>
            <button className="ghost small" onClick={() => setKeyword("黄金")}>黄金</button>
            <button className="ghost small" onClick={() => setKeyword("伦镍")}>伦镍</button>
          </div>
        </div>
      )}
      <div className="search-results">
        {results.map((item) => {
          const added = existing.has(item.symbol);
          return (
            <button
              key={item.symbol}
              className="search-row"
              disabled={added || Boolean(adding)}
              onClick={() => void add(item)}
            >
              <span>
                <strong>{item.title}</strong>
                <em>{item.symbol} · {item.kind}</em>
              </span>
              <b>{added ? "已添加" : adding === item.symbol ? "添加中…" : "添加"}</b>
            </button>
          );
        })}
        {!loading && keyword.trim() && results.length === 0 && !error && (
          <p className="hint">没有匹配结果</p>
        )}
      </div>
    </Modal>
  );
}

export default function FuturesView() {
  const [quotes, setQuotes] = useState<FuturesQuote[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [loadedAt, setLoadedAt] = useState("");
  const [order, setOrder] = useState<"default" | "desc" | "asc">("default");
  const [selected, setSelected] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [refreshAt, setRefreshAt] = useState(0);
  const [dragSymbol, setDragSymbol] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<{ symbol: string; after: boolean } | null>(null);
  const [savedOrder, setSavedOrder] = useState<string[] | null>(null);
  const quoteRequest = useRef(false);
  const quoteVersion = useRef(0);

  const load = useCallback((refresh = false) => {
    if (quoteRequest.current) return;
    quoteRequest.current = true;
    const version = quoteVersion.current;
    if (refresh) setRefreshAt(Date.now());
    setLoading(refresh);
    api
      .futuresQuotes()
      .then((value) => {
        if (version !== quoteVersion.current) return;
        setQuotes(value);
        setLoadedAt(formatFetchTime());
        setError("");
      })
      .catch((reason) => {
        if (version === quoteVersion.current) setError(formatError(reason));
      })
      .finally(() => {
        quoteRequest.current = false;
        setLoading(false);
      });
  }, []);

  useEffect(() => {
    load(true);
  }, [load]);
  useVisibleRefresh(QUOTE_REFRESH_MS / 1_000, () => load());
  useVisibleRefresh(60, () => {
    if (!selected) setRefreshAt(Date.now());
  });

  const bySymbol = useMemo(
    () => new Map(quotes.map((quote) => [quote.instrument, quote])),
    [quotes]
  );
  const ordered = useMemo(() => {
    const present = quotes.map((quote) => quote.instrument);
    const missing = FUTURES_ORDER.filter((symbol) => !present.includes(symbol));
    let listed = present;
    if (savedOrder) {
      const rank = new Map(savedOrder.map((symbol, index) => [symbol, index]));
      listed = [...present].sort(
        (left, right) => (rank.get(left) ?? Number.MAX_SAFE_INTEGER) - (rank.get(right) ?? Number.MAX_SAFE_INTEGER)
      );
    }
    const symbols = [...listed, ...missing];
    if (order === "default") return symbols;
    return [...symbols].sort((left, right) => {
      const a = quoteRate(bySymbol.get(left));
      const b = quoteRate(bySymbol.get(right));
      if (a == null && b == null) return 0;
      if (a == null) return 1;
      if (b == null) return -1;
      return order === "desc" ? b - a : a - b;
    });
  }, [order, quotes, savedOrder, bySymbol]);

  const persistOrder = (next: string[]) => {
    setSavedOrder(next);
    api
      .reorderFutures(next)
      .catch((reason) => {
        setSavedOrder(null);
        setError(formatError(reason));
        load();
      });
  };

  const move = (target: string) => {
    if (order !== "default" || !dragSymbol || !dropTarget || dragSymbol === target) return;
    const source = dragSymbol;
    const after = dropTarget.after;
    setDragSymbol(null);
    setDropTarget(null);
    const next = ordered.filter((symbol) => symbol !== source);
    const index = next.indexOf(target);
    if (index < 0) return;
    next.splice(after ? index + 1 : index, 0, source);
    persistOrder(next);
  };

  const moveBy = (symbol: string, offset: number) => {
    if (order !== "default") return;
    const index = ordered.indexOf(symbol);
    const target = index + offset;
    if (index < 0 || target < 0 || target >= ordered.length) return;
    const next = [...ordered];
    next.splice(index, 1);
    next.splice(target, 0, symbol);
    persistOrder(next);
  };

  if (selected) {
    return (
      <FuturesDetailPanel
        symbol={selected}
        initialQuote={bySymbol.get(selected)}
        onBack={() => setSelected(null)}
      />
    );
  }

  return (
    <div className="futures-view">
      <header className="futures-title-row">
        <h1>期货</h1>
        <p>新浪财经 · 报价可能延迟 · 北京时间</p>
        <div className="futures-title-actions">
          <button className="ghost small" onClick={() => setAddOpen(true)}>＋ 添加品种</button>
          <label htmlFor="futures-order">排序</label>
          <select
            id="futures-order"
            className="select"
            value={order}
            onChange={(event) => setOrder(event.target.value as typeof order)}
          >
            <option value="default">默认顺序</option>
            <option value="desc">涨跌幅从高到低</option>
            <option value="asc">涨跌幅从低到高</option>
          </select>
        </div>
      </header>

      {error && <div className="banner error">{error}</div>}

      <div className="panel futures-table-panel">
        <div className="futures-panel-head">
          <h3>外盘行情</h3>
          {order === "default" && <em className="futures-order-hint">拖动 ≡ 或 Alt+↑/↓ 调整顺序</em>}
          {loadedAt && <span>获取于 {loadedAt}</span>}
          <div className="section-actions">
            <button className="ghost small" onClick={() => load(true)} disabled={loading}>
              {loading ? "刷新中…" : "⟳ 刷新"}
            </button>
          </div>
        </div>
        <div className="futures-header">
          <span aria-hidden />
          <span>品种</span>
          <span title="北京时间，显示数据源已返回的完整分时">分时走势 · 北京时间</span>
          <span className="right">涨跌幅 / 最新价</span>
          <span className="right">报价时间</span>
        </div>
        <div className="futures-list">
          {ordered.map((symbol) => {
            const quote = bySymbol.get(symbol);
            const rate = quoteRate(quote);
            const direction = rate == null || rate === 0 ? "" : rate > 0 ? "up" : "down";
            return (
              <div
                className={[
                  "futures-row",
                  dragSymbol === symbol ? "dragging" : "",
                  dropTarget?.symbol === symbol ? (dropTarget.after ? "drop-after" : "drop-before") : ""
                ].join(" ")}
                role="button"
                tabIndex={0}
                key={symbol}
                draggable={order === "default"}
                onDragStart={(event) => {
                  if (order !== "default") return;
                  setDragSymbol(symbol);
                  event.dataTransfer.effectAllowed = "move";
                }}
                onDragOver={(event) => {
                  if (order !== "default" || !dragSymbol || dragSymbol === symbol) return;
                  event.preventDefault();
                  const rect = event.currentTarget.getBoundingClientRect();
                  setDropTarget({ symbol, after: event.clientY > rect.top + rect.height / 2 });
                }}
                onDrop={(event) => {
                  event.preventDefault();
                  move(symbol);
                }}
                onDragEnd={() => {
                  setDragSymbol(null);
                  setDropTarget(null);
                }}
                onClick={() => setSelected(symbol)}
                onKeyDown={(event) => {
                  if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
                    event.preventDefault();
                    moveBy(symbol, event.key === "ArrowUp" ? -1 : 1);
                    return;
                  }
                  if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
                    event.preventDefault();
                    setSelected(symbol);
                  }
                }}
              >
                <span className="futures-drag-col">
                  {order === "default" && <span className="drag-handle" title="拖动调整顺序" aria-hidden>≡</span>}
                </span>
                <span className="futures-name">
                  <strong>{quote?.title ?? futuresTitle(symbol)}</strong>
                  <em>
                    {symbol} · {quote?.kind ?? futuresKind(symbol)}
                    {quote && !quote.builtin && (
                      <button
                        className="link row-remove"
                        onClick={(event) => {
                          event.stopPropagation();
                          api
                            .removeFutures(symbol)
                            .then((value) => {
                              quoteVersion.current++;
                              setQuotes(value);
                              intradayRequests.delete(symbol);
                              intradayCache.delete(symbol);
                            })
                            .catch((reason) => setError(formatError(reason)));
                        }}
                      >
                        移除
                      </button>
                    )}
                  </em>
                </span>
                <Sparkline symbol={symbol} refreshAt={refreshAt} />
                <span className="futures-row-quote right num" title={`涨跌额 ${formatSigned(quoteChange(quote))}`}>
                  <strong className={`futures-rate ${direction}`}>{formatPercent(rate)}</strong>
                  <span>{formatMoney(quote?.price)}</span>
                </span>
                <span className="futures-row-time right num muted" title={quote ? quoteTime(quote.time) : undefined}>
                  {quote ? quoteTime(quote.time).slice(5) : "—"}
                </span>
              </div>
            );
          })}
        </div>
        {quotes.length < FUTURES_ORDER.length && !loading && (
          <p className="note">部分报价暂不可用</p>
        )}
      </div>
      {addOpen && (
        <AddFuturesModal
          existing={new Set([
            ...FUTURES_ORDER,
            ...quotes.map((quote) => quote.instrument.toUpperCase())
          ])}
          onClose={() => setAddOpen(false)}
          onAdded={(value) => {
            quoteVersion.current++;
            setQuotes(value);
            setError("");
          }}
        />
      )}
    </div>
  );
}
