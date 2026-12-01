import { useVisibleRefresh } from "./useVisibleRefresh";
import { ReactNode, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  formatDataTime,
  formatError,
  formatFetchTime,
  formatMoney,
  formatSigned,
  indexTitle,
  IndexTrend,
  MarketCenter as MarketCenterData,
  Nav,
  swiftDate
} from "./api";
import { IndexSessionChart, TrendChart } from "./chart";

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

function IndexDetail({ code, months, onMonthsChange, refreshTick, refreshSeconds }: {
  code: string;
  months: number;
  onMonthsChange: (months: number) => void;
  refreshTick: number;
  refreshSeconds: number;
}) {
  const [result, setResult] = useState<{ months: number; data: IndexTrend | Nav[]; checkedAt: string }>();
  const [error, setError] = useState<{ months: number; message: string }>();
  const [attempt, setAttempt] = useState(0);
  const [loading, setLoading] = useState(true);
  const lastRefresh = useRef({ refreshTick, attempt });
  useVisibleRefresh(refreshSeconds, () => {
    if (months === 0 && !loading) setAttempt((value) => value + 1);
  });

  useEffect(() => {
    let current = true;
    const force = lastRefresh.current.refreshTick !== refreshTick || lastRefresh.current.attempt !== attempt;
    lastRefresh.current = { refreshTick, attempt };
    setLoading(true);
    setError(undefined);
    const request = months === 0 ? api.indexTrend(code) : api.indexHistory(code, months, force);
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
  const trend = active && !Array.isArray(active.data) ? active.data : undefined;
  const history = active && Array.isArray(active.data) ? active.data : undefined;
  const latest = trend?.points.at(-1);
  const session = trend?.session;
  const firstClose = history?.[0];
  const lastClose = history?.at(-1);
  const interval = months <= 3 ? "日线" : months <= 12 ? "周线" : "月线";
  return (
    <section className="panel market-panel">
      <div className="section-head">
        <div>
          <h3>{indexTitle(code)}{months === 0 ? "分时" : "历史走势"}</h3>
          {latest && session && <p className="hint">
            {new Intl.DateTimeFormat("sv-SE", { timeZone: session.time_zone, dateStyle: "short", timeStyle: "short" }).format(swiftDate(latest.time))}
            {" · "}{session.time_zone_label} · {trend.source} · 指数点位
          </p>}
          {firstClose && lastClose && <p className="hint">
            {firstClose.day} 至 {lastClose.day} · {lastClose.source} · {interval}收盘点位
          </p>}
        </div>
        <div className="section-actions">
          {trend && active && <span className="hint">获取于 {active.checkedAt}</span>}
          <button className="ghost" onClick={() => setAttempt((value) => value + 1)} disabled={loading}>
            {loading ? "获取中…" : "刷新"}
          </button>
        </div>
      </div>
      <div className="segmented" role="group" aria-label="指数走势周期">
        {INDEX_PERIODS.map((item) => (
          <button key={item.months} className={months === item.months ? "active" : ""}
            aria-pressed={months === item.months} onClick={() => onMonthsChange(item.months)}>
            {item.label}
          </button>
        ))}
      </div>
      {error?.months === months && <p className="error">{error.message}</p>}
      {trend && <IndexSessionChart trend={trend} />}
      {history && <TrendChart
        labels={history.map((row) => row.day)}
        values={history.map((row) => row.value)}
        baseline={firstClose?.value}
        baselineLabel="首个收盘点位"
        emptyText="暂无指数历史走势"
      />}
      {!active && loading && <div className="empty">{months === 0 ? "正在获取分时…" : "正在获取历史走势…"}</div>}
    </section>
  );
}

export default function MarketCenter({
  indexStrip, selectedIndex, onSelect, onBack, backLabel, onRefreshIndices, indicesRefreshing, refreshSeconds
}: {
  indexStrip: ReactNode;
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
        <IndexDetail key={focusIndex} code={focusIndex} months={indexMonths} onMonthsChange={setIndexMonths}
          refreshTick={refreshTick} refreshSeconds={refreshSeconds} />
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
                    <strong className="up">{breadth?.advancing?.toLocaleString("zh-CN") ?? "—"}</strong>
                  </div>
                  <div className="market-stat">
                    <span>平盘</span>
                    <strong>{breadth?.flat?.toLocaleString("zh-CN") ?? "—"}</strong>
                  </div>
                  <div className="market-stat">
                    <span>下跌</span>
                    <strong className="down">{breadth?.declining?.toLocaleString("zh-CN") ?? "—"}</strong>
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
