import { useVisibleRefresh } from "./useVisibleRefresh";
import { ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  api,
  formatDataStamp,
  formatDataTime,
  formatError,
  formatFetchTime,
  formatMoney,
  formatPercent,
  formatSigned,
  indexTitle,
  IndexHistorySeries,
  IndexQuote,
  IndexTrend,
  MarketCenter as MarketCenterData,
  swiftDate
} from "./api";
import { IndexHistoryChart, IndexSessionChart, TrendChart } from "./chart";

type Category = "overview" | "industry" | "style" | "concept" | "region";
type Period = "today" | "five" | "ten";
type FlowKind = "main" | "huge" | "large" | "medium" | "small";

const CATEGORIES: { id: Category; label: string; api: string }[] = [
  { id: "overview", label: "大盘资金", api: "overview" },
  { id: "industry", label: "行业板块", api: "industry" },
  { id: "style", label: "风格板块", api: "style" },
  { id: "concept", label: "概念板块", api: "concept" },
  { id: "region", label: "地域板块", api: "region" }
];

const PERIODS: { id: Period; label: string }[] = [
  { id: "today", label: "今日" },
  { id: "five", label: "近 5 日" },
  { id: "ten", label: "近 10 日" }
];

const FLOWS: { id: FlowKind; label: string }[] = [
  { id: "main", label: "主力" },
  { id: "huge", label: "超大单" },
  { id: "large", label: "大单" },
  { id: "medium", label: "中单" },
  { id: "small", label: "小单" }
];

const INDEX_PERIODS = [
  { months: 0, label: "分时" },
  { months: 1, label: "近1月" },
  { months: 3, label: "近3月" },
  { months: 6, label: "近半年" },
  { months: 12, label: "近1年" },
  { months: 36, label: "近3年" },
  { months: 60, label: "近5年" }
];

function indexCodeLabel(code: string) {
  if (code.startsWith("sh")) return `SH${code.slice(2)}`;
  if (code.startsWith("sz")) return `SZ${code.slice(2)}`;
  if (code.startsWith("hk")) return `HK${code.slice(2)}`;
  if (code === "usINX") return "US.SPX";
  if (code === "usIXIC") return "US.IXIC";
  if (code === "jpN225") return "JP.N225";
  if (code === "krKS11") return "KR.KOSPI";
  return code.toUpperCase();
}

function indexMarketLabel(code: string) {
  if (code.startsWith("sh") || code.startsWith("sz")) return "沪深市场";
  if (code.startsWith("hk")) return "港股市场";
  if (code.startsWith("us")) return "美股市场";
  if (code.startsWith("jp")) return "日股市场";
  if (code.startsWith("kr")) return "韩股市场";
  return "公开市场";
}

function indexQuoteSource(code: string) {
  return code.startsWith("jp") || code.startsWith("kr")
    ? "Naver Finance"
    : "腾讯行情";
}

function compactMarketNumber(value?: number, suffix = "") {
  if (value == null || !Number.isFinite(value)) return "—";
  const absolute = Math.abs(value);
  if (absolute >= 100_000_000) return `${(value / 100_000_000).toFixed(2)} 亿${suffix}`;
  if (absolute >= 10_000) return `${(value / 10_000).toFixed(2)} 万${suffix}`;
  return `${formatMoney(value, 0)}${suffix}`;
}

function IndexDetail({
  code,
  quote,
  months,
  onMonthsChange,
  refreshTick,
  refreshSeconds,
  onRefreshQuote,
  refreshingQuote
}: {
  code: string;
  quote?: IndexQuote;
  months: number;
  onMonthsChange: (months: number) => void;
  refreshTick: number;
  refreshSeconds: number;
  onRefreshQuote: () => Promise<void>;
  refreshingQuote: boolean;
}) {
  const [result, setResult] = useState<{
    months: number;
    data: IndexTrend | IndexHistorySeries;
    checkedAt: string;
  }>();
  const [error, setError] = useState<{ months: number; message: string }>();
  const [attempt, setAttempt] = useState(0);
  const [loading, setLoading] = useState(true);
  const lastRefresh = useRef({ refreshTick, attempt });
  const scrollAnchor = useRef<{
    element: HTMLElement;
    scrollTop: number;
    atBottom: boolean;
  } | null>(null);
  useVisibleRefresh(refreshSeconds, () => {
    if (months === 0 && !loading) setAttempt((value) => value + 1);
  });

  useEffect(() => {
    let current = true;
    const force = lastRefresh.current.refreshTick !== refreshTick || lastRefresh.current.attempt !== attempt;
    lastRefresh.current = { refreshTick, attempt };
    setLoading(true);
    setError(undefined);
    const request = months === 0 ? api.indexTrend(code) : api.indexBars(code, months, force);
    request.then((data) => {
      if (current) setResult({ months, data, checkedAt: formatFetchTime() });
    }).catch((reason) => {
      if (current) setError({ months, message: formatError(reason) });
    }).finally(() => {
      if (current) setLoading(false);
    });
    return () => { current = false; };
  }, [code, months, refreshTick, attempt]);

  const active = result?.months === months ? result : undefined;
  const shown = result;
  const shownMonths = shown?.months ?? months;
  const pending = loading;
  const trend = shown && "session" in shown.data ? shown.data : undefined;
  const history = shown && "bars" in shown.data ? shown.data : undefined;
  const latest = trend?.points.at(-1);
  const session = trend?.session;
  const bars = history?.bars ?? [];
  const firstBar = bars[0];
  const lastBar = bars.at(-1);
  const intradayValues = trend?.points.map((point) => point.value) ?? [];
  const quoteValue = quote?.value ?? latest?.value;
  const previousClose = quote?.previousClose ?? trend?.previousClose ?? bars[0]?.close;
  const quoteChange = quote?.change ?? (quoteValue != null && previousClose != null ? quoteValue - previousClose : undefined);
  const quoteRate = quote?.rate ?? (quoteChange != null && previousClose
    ? quoteChange / previousClose * 100
    : undefined);
  const open = quote?.open ?? trend?.points[0]?.value ?? lastBar?.open;
  const high = quote?.high ?? (intradayValues.length ? Math.max(...intradayValues) : undefined) ?? lastBar?.high;
  const low = quote?.low ?? (intradayValues.length ? Math.min(...intradayValues) : undefined) ?? lastBar?.low;
  const volume = quote?.volume
    ?? (trend?.volumes?.length
      ? trend.volumes.reduce((sum, point) => sum + point.value, 0)
      : lastBar?.volume);
  const amount = quote?.amount ?? history?.bars.at(-1)?.amount;
  const amplitude = high != null && low != null && previousClose
    ? (high - low) / Math.abs(previousClose) * 100
    : undefined;
  const quoteTimestamp = quote?.timestamp
    ? formatDataStamp(quote.timestamp)
    : latest
      ? new Intl.DateTimeFormat("sv-SE", {
          timeZone: session?.time_zone,
          dateStyle: "short",
          timeStyle: "short"
        }).format(swiftDate(latest.time))
      : "等待行情";
  const interval = shownMonths <= 3 ? "日线" : shownMonths <= 12 ? "周线" : "月线";
  const rangeChange = firstBar && lastBar && firstBar.close !== 0
    ? (lastBar.close - firstBar.close) / firstBar.close * 100
    : undefined;
  const quoteTone = quoteChange == null || quoteChange === 0 ? "flat" : quoteChange > 0 ? "up" : "down";
  const rangeHigh = bars.length ? Math.max(...bars.map((bar) => bar.high)) : undefined;
  const rangeLow = bars.length ? Math.min(...bars.map((bar) => bar.low)) : undefined;
  const refresh = () => {
    setLoading(true);
    setAttempt((value) => value + 1);
    void onRefreshQuote();
  };
  const selectMonths = (nextMonths: number, trigger: HTMLElement) => {
    if (nextMonths === months) return;
    const element = trigger.closest<HTMLElement>(".main");
    scrollAnchor.current = element
      ? {
          element,
          scrollTop: element.scrollTop,
          atBottom: element.scrollHeight - element.clientHeight - element.scrollTop <= 2
        }
      : null;
    setLoading(true);
    onMonthsChange(nextMonths);
  };
  useLayoutEffect(() => {
    if (!active) return;
    const anchor = scrollAnchor.current;
    if (!anchor) return;
    scrollAnchor.current = null;
    const { element, scrollTop, atBottom } = anchor;
    if (!atBottom || !element.isConnected || Math.abs(element.scrollTop - scrollTop) > 2) return;
    element.scrollTop = Math.max(0, element.scrollHeight - element.clientHeight);
  }, [active]);
  return (
    <>
      <section className={`panel index-quote-panel ${quoteTone}`}>
        <div className="index-quote-head">
          <div className="index-quote-identity">
            <span className="index-code-pill">{indexCodeLabel(code)}</span>
            <div>
              <h2>{indexTitle(code)}</h2>
              <p>{indexMarketLabel(code)} · 指数行情</p>
            </div>
          </div>
          <button className="ghost small index-quote-refresh" onClick={refresh}
            disabled={pending || refreshingQuote}>
            {pending || refreshingQuote ? "刷新中…" : "⟳ 刷新行情"}
          </button>
        </div>
        <div className="index-quote-body">
          <div className="index-quote-primary">
            <div className="index-quote-price">
              <strong>{quoteValue != null ? formatMoney(quoteValue) : "—"}</strong>
              <span>
                <b>{quoteChange != null ? formatSigned(quoteChange) : "—"}</b>
                <b>{quoteRate != null ? formatPercent(quoteRate) : "—"}</b>
              </span>
            </div>
            <p className="index-quote-time">
              {quoteTimestamp}
              <span>·</span>
              {quote ? "行情快照" : "最近可用行情"}
              <span>·</span>
              {quote?.timestamp ? indexQuoteSource(code) : history?.source ?? trend?.source ?? "公开行情"}
            </p>
          </div>
          <dl className="index-quote-stats">
            <div><dt>今开</dt><dd>{open != null ? formatMoney(open) : "—"}</dd></div>
            <div><dt>最高</dt><dd className="up">{high != null ? formatMoney(high) : "—"}</dd></div>
            <div><dt>最低</dt><dd className="down">{low != null ? formatMoney(low) : "—"}</dd></div>
            <div><dt>昨收</dt><dd>{previousClose != null ? formatMoney(previousClose) : "—"}</dd></div>
            <div><dt>成交量</dt><dd>{compactMarketNumber(volume)}</dd></div>
            <div><dt>成交额</dt><dd>{compactMarketNumber(amount, "元")}</dd></div>
            <div><dt>振幅</dt><dd>{amplitude != null ? formatPercent(amplitude) : "—"}</dd></div>
            <div><dt>涨跌点</dt><dd className={quoteTone}>{quoteChange != null ? formatSigned(quoteChange) : "—"}</dd></div>
          </dl>
        </div>
      </section>
      <section className="panel market-panel index-chart-panel">
        <div className="section-head">
          <div>
            <h3>{indexTitle(code)}{shownMonths === 0 ? "分时走势" : "行情走势"}</h3>
            <p className="hint">
              {shownMonths === 0
                ? latest && session
                  ? `${session.time_zone_label} · ${trend?.source ?? "公开行情"} · 指数点位与分钟成交量`
                  : "盘中点位与量能"
                : bars.length
                  ? `${firstBar?.day} 至 ${lastBar?.day} · ${history?.source ?? "公开行情"} · ${interval} OHLC`
                  : "历史开盘、最高、最低、收盘与量能"}
            </p>
          </div>
          <div className="section-actions">
            {shown && <span className="hint">{active ? "获取于" : "上次获取于"} {shown.checkedAt}</span>}
            <button className="ghost small" onClick={refresh} disabled={pending || refreshingQuote}>
              {pending ? "获取中…" : "⟳ 刷新"}
            </button>
          </div>
        </div>
        <div className="index-chart-toolbar">
          <div className="segmented" role="group" aria-label="指数走势周期">
            {INDEX_PERIODS.map((item) => (
              <button key={item.months} className={months === item.months ? "active" : ""}
                aria-pressed={months === item.months}
                onClick={(event) => selectMonths(item.months, event.currentTarget)}>
                {item.label}
              </button>
            ))}
          </div>
          {bars.length > 0 && (
            <div className={`index-range-summary${pending && shown ? " is-loading" : ""}`}>
              <span>区间 <b className={rangeChange != null && rangeChange >= 0 ? "up" : "down"}>
                {rangeChange != null ? formatPercent(rangeChange) : "—"}
              </b></span>
              <span>最高 <b>{rangeHigh != null ? formatMoney(rangeHigh) : "—"}</b></span>
              <span>最低 <b>{rangeLow != null ? formatMoney(rangeLow) : "—"}</b></span>
              <span>K线 <b>{interval}</b></span>
            </div>
          )}
        </div>
        {error?.months === months && !shown && <p className="error">{error.message}</p>}
        <div
          className={`index-chart-stage${pending && shown ? " is-loading" : ""}`}
          aria-busy={pending}
        >
          {trend && <IndexSessionChart trend={trend} />}
          {history && bars.length > 1 && <IndexHistoryChart bars={bars} height={420} />}
          {history && bars.length <= 1 && (
            <div className="empty">当前区间没有足够的历史 K 线。</div>
          )}
          {!shown && pending && (
            <div className="empty">{months === 0 ? "正在获取分时…" : "正在获取历史 K 线…"}</div>
          )}
          {pending && shown && <span className="index-chart-loading" role="status">正在获取…</span>}
          {error?.months === months && shown && (
            <p className="index-chart-error" role="alert">{error.message}</p>
          )}
        </div>
      </section>
    </>
  );
}

export default function MarketCenter({
  indexStrip, quotes, selectedIndex, onSelect, onBack, backLabel, onRefreshIndices,
  indicesRefreshing, refreshSeconds
}: {
  indexStrip: ReactNode;
  quotes: IndexQuote[];
  onBack: () => void;
  backLabel: string;
  onRefreshIndices: () => Promise<void>;
  indicesRefreshing: boolean;
  selectedIndex: string | null;
  onSelect: (code: string | null) => void;
  refreshSeconds: number;
}) {
  const [category, setCategory] = useState<Category>("overview");
  const [period, setPeriod] = useState<Period>("today");
  const [indexMonths, setIndexMonths] = useState(0);
  const [flow, setFlow] = useState<FlowKind>("main");
  const [order, setOrder] = useState<"inflow" | "outflow">("inflow");
  const focusIndex = selectedIndex;
  const query = category === "overview" ? category : `${category}:${period}`;
  const [results, setResults] = useState<Record<string, {
    data: MarketCenterData;
    receivedAt: Partial<Record<"breadth" | "flows" | "sectors", string>>;
  }>>({});
  const { data, receivedAt } = results[query] ?? {};
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [refreshTick, setRefreshTick] = useState(0);
  useVisibleRefresh(refreshSeconds, () => {
    if (!focusIndex && !loading) setRefreshTick((value) => value + 1);
  });

  useEffect(() => {
    const item = CATEGORIES.find((entry) => entry.id === category);
    if (!item || focusIndex) {
      setLoading(false);
      return;
    }
    let cancelled = false;
    setError("");
    setLoading(true);
    api
      .marketCenter(item.api, period)
      .then((value) => {
        if (!cancelled) {
          const time = formatFetchTime();
          setResults((previous) => {
            const last = previous[query];
            return {
              ...previous,
              [query]: {
                data: {
                  breadth: value.breadth ?? last?.data.breadth,
                  flows: value.flows ?? last?.data.flows,
                  sectors: value.sectors ?? last?.data.sectors,
                  errors: value.errors,
                },
                receivedAt: {
                  breadth: value.breadth ? time : last?.receivedAt.breadth,
                  flows: value.flows ? time : last?.receivedAt.flows,
                  sectors: value.sectors ? time : last?.receivedAt.sectors,
                },
              },
            };
          });
        }
      })
      .catch((reason) => {
        if (!cancelled) setError(formatError(reason));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [category, period, query, refreshTick, focusIndex]);

  const latestFlow = data?.flows?.points.at(-1);
  const backupFlow = data?.flows?.source?.includes("备用") ?? false;
  useEffect(() => {
    if (backupFlow && flow !== "main") setFlow("main");
  }, [backupFlow, flow]);
  const orderedSectors = useMemo(() => {
    const rows = data?.sectors ?? [];
    return order === "inflow" ? rows : [...rows].reverse();
  }, [data, order]);
  const maxSector = useMemo(
    () => Math.max(...(data?.sectors ?? []).map((row) => Math.abs(row.amount)), 1),
    [data]
  );
  const flowLabels = (data?.flows?.points ?? []).map((point) =>
    data?.flows?.intraday
      ? swiftDate(point.time).toLocaleTimeString("zh-CN", {
          timeZone: "Asia/Shanghai",
          hour: "2-digit",
          minute: "2-digit",
          hour12: false
        })
      : swiftDate(point.time).toLocaleDateString("zh-CN", {
          timeZone: "Asia/Shanghai",
          month: "2-digit",
          day: "2-digit"
        })
  );
  const flowValues = (data?.flows?.points ?? []).map((point) => point[flow] / 100_000_000);
  const breadth = data?.breadth;
  const currentLabel = CATEGORIES.find((item) => item.id === category)?.label ?? "行情中心";
  const selectedQuote = focusIndex
    ? quotes.find((quote) => quote.index === focusIndex)
    : undefined;
  const visibleErrors = (data?.errors ?? []).filter((message) => {
    if (focusIndex) return false;
    if (category === "overview") return !message.startsWith("板块");
    return !message.startsWith("资金流") && !message.startsWith("两市统计");
  });

  return (
    <div className="market-center">
      <header className="topbar">
        <div className={focusIndex ? "page-heading page-heading-back" : "page-heading"}>
          {focusIndex && (
            <button className="detail-back" onClick={onBack}>
              ‹ {backLabel}
            </button>
          )}
          <h1>{focusIndex ? indexTitle(focusIndex) : "行情中心"}</h1>
          {!focusIndex && (
            <p className="subtitle">
              {new Date().toLocaleDateString("sv-SE", { timeZone: "Asia/Shanghai" })} · 北京时间
            </p>
          )}
        </div>
        <div className="topbar-actions">
          <button className="ghost" onClick={() => {
            setRefreshTick((value) => value + 1);
            void onRefreshIndices();
          }} disabled={loading || indicesRefreshing}>
            {loading || indicesRefreshing ? "刷新中…" : "刷新本页"}
          </button>
        </div>
      </header>
      {indexStrip}
      <div className="tabs page-tabs" aria-label="行情分类">
        {CATEGORIES.map((item) => (
          <button key={item.id} className={category === item.id ? "active" : ""}
            aria-pressed={category === item.id} onClick={() => {
              setCategory(item.id);
              onSelect(null);
            }}>{item.label}</button>
        ))}
      </div>

      {error && <div className="banner error">{error}</div>}
      {!focusIndex &&
        visibleErrors.map((message) => (
          <div className="banner soft-warning" key={message} title={formatError(message)}>
            {formatError(message)}
          </div>
        ))}

      {focusIndex ? (
        <IndexDetail
          key={focusIndex}
          code={focusIndex}
          quote={selectedQuote}
          months={indexMonths}
          onMonthsChange={setIndexMonths}
          refreshTick={refreshTick}
          refreshSeconds={refreshSeconds}
          onRefreshQuote={onRefreshIndices}
          refreshingQuote={indicesRefreshing}
        />
      ) : (
        <>
          {category === "overview" ? (
            <>
              <section className="panel market-panel">
                <div className="section-head">
                  <h3>沪深两市</h3>
                  <div className="section-actions">
                    {receivedAt?.breadth && <span className="hint">
                      {(error || visibleErrors.some((message) => message.startsWith("两市统计")))
                        ? "刷新失败 · 显示上次数据，获取于"
                        : "获取于"} {receivedAt.breadth}
                    </span>}
                    <button className="ghost small" disabled={loading} onClick={() => setRefreshTick((value) => value + 1)}>
                      {loading ? "刷新中…" : "⟳ 刷新"}
                    </button>
                  </div>
                </div>
                <div className="market-stats">
                  <div className="market-stat">
                    <span>成交额</span>
                    <strong>{breadth ? `${formatMoney(breadth.turnover / 100_000_000)} 亿元` : "—"}</strong>
                  </div>
                  <div className="market-stat">
                    <span>上涨</span>
                    <strong className="up">{formatMoney(breadth?.advancing, 0)}</strong>
                  </div>
                  <div className="market-stat">
                    <span>平盘</span>
                    <strong>{formatMoney(breadth?.flat, 0)}</strong>
                  </div>
                  <div className="market-stat">
                    <span>下跌</span>
                    <strong className="down">{formatMoney(breadth?.declining, 0)}</strong>
                  </div>
                </div>
                {breadth && (
                  <div className="market-meta-row">
                    <span>
                      成交额 · {breadth.asOf ? formatDataTime(breadth.asOf) : "行情时间未提供"} · {breadth.source}
                    </span>
                    <span>
                      涨跌家数 · {breadth.asOf ? formatDataTime(breadth.asOf) : "行情时间未提供"}
                    </span>
                  </div>
                )}
                {breadth?.advancing == null && !loading && (
                  <p className="note">涨跌家数暂缺；成交额由可用来源补充。</p>
                )}
              </section>

              <section className="panel market-panel">
                <div className="section-head">
                  <h3>两市资金流向</h3>
                  <div className="section-actions">
                    {receivedAt?.flows && <span className="hint">
                      {(error || visibleErrors.some((message) => message.startsWith("资金流")))
                        ? "刷新失败 · 显示上次数据，获取于"
                        : "获取于"} {receivedAt.flows}
                    </span>}
                    <button className="ghost small" disabled={loading} onClick={() => setRefreshTick((value) => value + 1)}>
                      {loading ? "刷新中…" : "⟳ 刷新"}
                    </button>
                  </div>
                </div>
                <div className="flow-switch">
                  {FLOWS.map((item) => {
                    const amount = latestFlow?.[item.id];
                    const unavailable = backupFlow && item.id !== "main";
                    return (
                      <button
                        key={item.id}
                        className={flow === item.id ? "active" : ""}
                        onClick={() => setFlow(item.id)}
                        disabled={unavailable}
                        title={unavailable ? "备用源仅提供主力口径" : undefined}
                      >
                        <span>{item.label}</span>
                        <b className={unavailable ? "flat" : (amount ?? 0) >= 0 ? "up" : "down"}>
                          {unavailable
                            ? "—"
                            : amount != null
                              ? `${formatSigned(amount / 100_000_000)} 亿`
                              : "—"}
                        </b>
                      </button>
                    );
                  })}
                </div>
                {latestFlow && (
                  <p className="hint market-flow-caption">
                    行情 {formatDataTime(latestFlow.time)} · {data?.flows?.intraday ? "分时" : "日线"} ·{" "}
                    {data?.flows?.source ?? "东方财富"} · {FLOWS.find((item) => item.id === flow)?.label}净流入
                  </p>
                )}
                <TrendChart
                  labels={flowLabels}
                  values={flowValues}
                  height={260}
                  digits={2}
                  area={false}
                  emptyText={loading ? "正在获取资金流…" : "暂无资金流数据"}
                />
                {backupFlow && <p className="hint">新浪行业汇总备用口径</p>}
              </section>
            </>
          ) : (
            <div className="sector-page">
              <div className="sector-controls">
                <div className="segmented small">
                  {PERIODS.map((item) => (
                    <button
                      key={item.id}
                      className={period === item.id ? "active" : ""}
                      onClick={() => setPeriod(item.id)}
                    >
                      {item.label}
                    </button>
                  ))}
                </div>
                <select
                  className="select"
                  value={order}
                  onChange={(event) => setOrder(event.target.value as "inflow" | "outflow")}
                >
                  <option value="inflow">净流入优先</option>
                  <option value="outflow">净流出优先</option>
                </select>
              </div>
              <section className="panel market-panel">
                <div className="section-head">
                  <div>
                    <h3>{currentLabel}资金排行</h3>
                    <p className="hint">
                      {data?.sectors?.length ?? 0} 个板块 · 东方财富 · 主力净流入（亿元） · 行情时间由数据源提供
                    </p>
                  </div>
                  <div className="section-actions">
                    {receivedAt?.sectors && <span className="hint">
                      {(error || visibleErrors.some((message) => message.startsWith("板块")))
                        ? "刷新失败 · 显示上次数据，获取于"
                        : "获取于"} {receivedAt.sectors}
                    </span>}
                    <button className="ghost small" disabled={loading} onClick={() => setRefreshTick((value) => value + 1)}>
                      {loading ? "刷新中…" : "⟳ 刷新"}
                    </button>
                  </div>
                </div>
                <div className="sector-list">
                  {orderedSectors.map((row, index) => (
                    <div className="sector-row" key={row.code}>
                      <span className="sector-rank">{index + 1}</span>
                      <span className="sector-name">{row.name}</span>
                      <span className="sector-track">
                        <i
                          className={row.amount >= 0 ? "up-bg" : "down-bg"}
                          style={{ width: `${Math.min(100, (Math.abs(row.amount) / maxSector) * 100)}%` }}
                        />
                      </span>
                      <strong className={row.amount >= 0 ? "up" : "down"}>
                        {formatSigned(row.amount / 100_000_000)}
                      </strong>
                    </div>
                  ))}
                  {orderedSectors.length === 0 && (
                    <div className="empty">{loading ? "板块数据加载中…" : "暂无板块数据"}</div>
                  )}
                </div>
              </section>
            </div>
          )}
        </>
      )}
    </div>
  );
}
