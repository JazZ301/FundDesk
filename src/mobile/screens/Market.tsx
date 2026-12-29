import { useEffect, useState } from "react";
import {
  api,
  formatChinaDateTime,
  formatDataStamp,
  formatError,
  formatMoney,
  formatPercent,
  formatSigned,
  indexTitle,
  type IndexHistorySeries,
  type IndexQuote,
  type IndexTrend,
  type MarketCenter,
  type NationalTeam
} from "../../api";
import { IndexHistoryChart, IndexSessionChart, SignedBarChart } from "../../chart";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { readCached } from "../readCache";
import {
  AppBar,
  Banner,
  Card,
  EmptyState,
  Icon,
  IconButton,
  Page,
  SectionTitle,
  Segmented,
  Spinner
} from "../ui";

type Category = "overview" | "industry" | "style" | "concept" | "region";
type Period = "today" | "five" | "ten";

const CATEGORIES: { value: Category; label: string }[] = [
  { value: "overview", label: "概览" },
  { value: "industry", label: "行业" },
  { value: "style", label: "风格" },
  { value: "concept", label: "概念" },
  { value: "region", label: "地域" }
];

const PERIODS: { value: Period; label: string }[] = [
  { value: "today", label: "今日" },
  { value: "five", label: "5日" },
  { value: "ten", label: "10日" }
];

function tone(value?: number) {
  return value == null || value === 0 ? "flat" : value > 0 ? "up" : "down";
}

function money(value?: number): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const abs = Math.abs(value);
  if (abs >= 100_000_000) return `${(value / 100_000_000).toFixed(2)} 亿`;
  if (abs >= 10_000) return `${(value / 10_000).toFixed(2)} 万`;
  return formatMoney(value);
}

function flowValue(value?: number) {
  if (value == null || !Number.isFinite(value)) return "—";
  const amount = value / 100_000_000;
  return `${amount > 0 ? "+" : amount < 0 ? "−" : ""}${Math.abs(amount).toFixed(2)} 亿`;
}

function sectorAmount(value?: number) {
  if (value == null) return "—";
  return `${(value / 100_000_000).toFixed(2)} 亿`;
}

function yiSigned(value?: number | null) {
  if (value == null || !Number.isFinite(value)) return "—";
  const amount = value / 100_000_000;
  return `${amount > 0 ? "+" : amount < 0 ? "−" : ""}${Math.abs(amount).toFixed(2)} 亿`;
}

export default function MarketScreen() {
  const { indices, asianIndices, push, refresh, refreshing } = useMobile();
  const auth = useOptionalAuth();
  const [category, setCategory] = useState<Category>("overview");
  const [period, setPeriod] = useState<Period>("today");
  const [center, setCenter] = useState<MarketCenter | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [team, setTeam] = useState<NationalTeam | null>(null);
  const [teamError, setTeamError] = useState("");
  const [teamTick, setTeamTick] = useState(0);

  useEffect(() => {
    let active = true;
    readCached("mobile:national-team:v1", 5 * 60 * 1000, () => api.nationalTeam(false), {
      force: teamTick > 0
    })
      .then((value) => {
        if (!active) return;
        setTeam(value);
        setTeamError("");
      })
      .catch((reason) => {
        if (active) setTeamError(formatError(reason));
      });
    return () => { active = false; };
  }, [teamTick]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    readCached(
      `mobile:market-center:${category}:${category === "overview" ? "today" : period}`,
      30 * 1000,
      () => api.marketCenter(category, category === "overview" ? "today" : period)
    )
      .then((value) => {
        if (!active) return;
        setCenter(value);
        setError(value.errors.join("；"));
      })
      .catch((reason) => {
        if (active) setError(formatError(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => { active = false; };
  }, [category, period]);

  const latestFlow = center?.flows?.points.at(-1);
  const maxSector = Math.max(...(center?.sectors ?? []).map((sector) => sector.amount), 1);
  const errorText = [...(center?.errors ?? []), error].filter(Boolean).join("；");
  const allIndices = [
    ...indices.quotes,
    ...asianIndices.filter((quote) => !indices.quotes.some((item) => item.index === quote.index))
  ];
  const breadthTotal = Math.max(
    1,
    (center?.breadth?.advancing ?? 0) + (center?.breadth?.flat ?? 0) + (center?.breadth?.declining ?? 0)
  );

  return (
    <Page className="m-market-page">
      <AppBar
        title="行情中心"
        subtitle={indices.checkedAt ? `指数更新 ${formatDataStamp(indices.checkedAt)}` : "公开市场行情"}
        actions={
          <>
            <IconButton icon="search" label="搜索基金" onClick={() => push({ kind: "add-fund" })} />
            <IconButton icon="refresh" label="刷新行情" onClick={() => { setTeamTick((value) => value + 1); void refresh(); }} disabled={refreshing} primary />
          </>
        }
      />
      <div className="m-scroll">
        <div className="m-container">
          <section>
            <SectionTitle title="九大指数" hint="点击查看分时与历史" />
            <div className="m-market-grid">
              {allIndices.map((quote) => (
                <button type="button" className={`m-market-tile ${tone(quote.rate)}`} key={quote.index}
                  onClick={() => push({ kind: "index", code: quote.index })}>
                  <div><span>{indexTitle(quote.index)}</span><small>{quote.index}</small></div>
                  <strong>{formatMoney(quote.value)}</strong>
                  <div className={tone(quote.rate)}>
                    <b>{formatPercent(quote.rate)}</b>
                    <em>{formatSigned(quote.change)}</em>
                  </div>
                  {(quote.high != null || quote.low != null) && (
                    <div className="m-market-tile-range">
                      <span>高 {quote.high != null ? formatMoney(quote.high) : "—"}</span>
                      <span>低 {quote.low != null ? formatMoney(quote.low) : "—"}</span>
                    </div>
                  )}
                  <small>{formatDataStamp(quote.timestamp)}</small>
                </button>
              ))}
              {allIndices.length === 0 && (
                <div className="m-market-grid-placeholder">
                  {indices.failed ? "指数行情暂不可用" : "正在获取指数行情…"}
                </div>
              )}
            </div>
          </section>

          <Card className="m-market-summary">
            <div className="m-market-summary-head">
              <div>
                <span>两市成交</span>
                <b>{money(center?.breadth?.turnover)}</b>
              </div>
              <div className="m-market-breadth">
                <span className="up">上涨 {center?.breadth?.advancing ?? "—"}</span>
                <span>平盘 {center?.breadth?.flat ?? "—"}</span>
                <span className="down">下跌 {center?.breadth?.declining ?? "—"}</span>
              </div>
            </div>
            {center?.breadth?.advancing != null && (
              <div className="m-market-breadth-bar" aria-label="上涨、平盘、下跌家数占比">
                <i
                  className="up-bg"
                  style={{ width: `${(center.breadth.advancing ?? 0) / breadthTotal * 100}%` }}
                />
                <i
                  className="flat-bg"
                  style={{ width: `${(center.breadth.flat ?? 0) / breadthTotal * 100}%` }}
                />
                <i
                  className="down-bg"
                  style={{ width: `${(center.breadth.declining ?? 0) / breadthTotal * 100}%` }}
                />
              </div>
            )}
            <div className="m-flow-row">
              <div><span>主力</span><b className={tone(latestFlow?.main)}>{flowValue(latestFlow?.main)}</b></div>
              <div><span>超大单</span><b className={tone(latestFlow?.huge)}>{flowValue(latestFlow?.huge)}</b></div>
              <div><span>大单</span><b className={tone(latestFlow?.large)}>{flowValue(latestFlow?.large)}</b></div>
              <div><span>中单</span><b className={tone(latestFlow?.medium)}>{flowValue(latestFlow?.medium)}</b></div>
              <div><span>小单</span><b className={tone(latestFlow?.small)}>{flowValue(latestFlow?.small)}</b></div>
            </div>
            {center?.flows?.source && <p className="m-chart-note">{center.flows.source} · 非交易时段显示最近数据</p>}
          </Card>

          <Card className="m-national-team-card">
            <SectionTitle
              title="国家队 ETF"
              hint={team?.asOf ? `数据日 ${team.asOf.slice(5)} · 样本 ${team.coveredCount}/${team.sampleCount}` : "汇金重仓宽基 ETF 净申购估算"}
              action={<span className="m-team-badge">估算值</span>}
            />
            {!team && !teamError && <Spinner label="正在读取国家队 ETF 份额…" />}
            {teamError && !team && <Banner tone="warn">{teamError}</Banner>}
            {team?.latest ? (
              <>
                <div className="m-team-headline">
                  <div>
                    <span>最新交易日净申购估算</span>
                    <strong className={tone(team.latest.netInflow)}>{yiSigned(team.latest.netInflow)}</strong>
                  </div>
                  <div className="m-team-windows">
                    <span>近5日 <b className={tone(team.fiveDay ?? undefined)}>{yiSigned(team.fiveDay)}</b></span>
                    <span>近20日 <b className={tone(team.twentyDay ?? undefined)}>{yiSigned(team.twentyDay)}</b></span>
                  </div>
                </div>
                <div className="m-team-trend">
                  <SignedBarChart
                    labels={team.trend.map((item) => item.day.slice(5))}
                    values={team.trend.map((item) => item.netInflow / 100_000_000)}
                    tips={team.trend.map(
                      (item) => `样本 ${item.fundCount}/${team.sampleCount}${item.complete ? "" : " · 未满样本"}`
                    )}
                    height={170}
                    valueLabel="净申购估算(亿)"
                    emptyText="暂无历史趋势"
                  />
                </div>
                <p className="m-chart-note">
                  近 {team.trend.length} 个交易日每日净申购估算（正值为净申购、负值为净赎回）
                  {team.complete ? "" : "；深市 8 只 ETF 自接入日起留存份额，此前历史仅含沪市样本"}
                </p>
                <div className="m-team-movers">
                  {team.funds
                    .filter((fund) => fund.netInflow != null)
                    .slice(0, 4)
                    .map((fund) => (
                      <div className="m-team-mover" key={fund.code}>
                        <span>{fund.name}</span>
                        <b className={tone(fund.netInflow ?? undefined)}>{yiSigned(fund.netInflow)}</b>
                      </div>
                    ))}
                </div>
                {team.pending && (
                  <p className="m-chart-note">最新交易日的份额或净值尚未发布，展示 {team.asOf} 数据。</p>
                )}
                <p className="m-chart-note">
                  按样本 ETF 份额变动 × 单位净值估算，仅供参考，不代表国家队实际买卖金额。
                </p>
              </>
            ) : (
              team && <EmptyState icon="market" title="暂无国家队 ETF 份额数据" body="可以稍后刷新重试。" />
            )}
          </Card>

          <button type="button" className="m-treemap-entry" onClick={() => push({ kind: "treemap" })}>
            <span className="m-treemap-entry-mosaic" aria-hidden="true">
              <i className="r" />
              <i className="r2" />
              <i className="g" />
              <i className="gr" />
              <i className="gy" />
            </span>
            <span className="m-treemap-entry-copy">
              <b>大盘云图</b>
              <span>A 股热力图 · 52etf.site</span>
              <em>面积=流通市值 · 红涨绿跌 · 延迟行情</em>
            </span>
            <Icon name="next" size={18} />
          </button>

          <Segmented value={category} options={CATEGORIES} onChange={setCategory} />

          {category !== "overview" && (
            <Segmented value={period} options={PERIODS} onChange={setPeriod} />
          )}

          {loading && <Spinner label="正在读取板块与资金流…" />}
          {errorText && <Banner tone="warn">{errorText}</Banner>}

          {category !== "overview" && center?.sectors && (
            <Card>
              <SectionTitle
                title={`${CATEGORIES.find((item) => item.value === category)?.label}板块`}
                hint={`${center.sectors.length} 个 · 按主力净流入排序`}
              />
              <div className="m-sector-list">
                {center.sectors.map((sector, index) => (
                  <div className="m-sector-row" key={sector.code}>
                    <span>{index + 1}</span>
                    <b>{sector.name}</b>
                    <i><em style={{ width: `${Math.max(2, Math.abs(sector.amount) / maxSector * 100)}%` }} /></i>
                    <strong className={tone(sector.amount)}>{sectorAmount(sector.amount)}</strong>
                  </div>
                ))}
              </div>
            </Card>
          )}

          {category !== "overview" && !loading && !center?.sectors?.length && !errorText && (
            <EmptyState icon="market" title="板块行情暂不可用" body="可以切换分类或稍后刷新。" />
          )}

          <Card className="m-market-note">
            <Icon name="info" size={18} />
            <div>
              <b>行情延迟与来源</b>
              <p>
                指数、板块和资金流来自公开接口，可能延时、缺失或临时不可用。
                {auth
                  ? "编辑会进入手机号账号的云端工作区，点击「同步到云端」后生成可恢复的云端备份。"
                  : "持仓数据始终保存在本机。"}
              </p>
            </div>
          </Card>
        </div>
      </div>
    </Page>
  );
}

type Range = 1 | 3 | 6 | 12 | 36 | 60;

export function IndexDetailScreen({ code }: { code: string }) {
  const { back, indices, asianIndices, refresh, refreshing } = useMobile();
  const quote: IndexQuote | undefined = [
    ...indices.quotes,
    ...asianIndices
  ].find((item) => item.index === code);
  const [trend, setTrend] = useState<IndexTrend | null>(null);
  const [history, setHistory] = useState<IndexHistorySeries | null>(null);
  const [mode, setMode] = useState<"intraday" | "history">("intraday");
  const [months, setMonths] = useState<Range>(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [refreshTick, setRefreshTick] = useState(0);

  useEffect(() => {
    let active = true;
    setLoading(true);
    readCached(
      `mobile:index-trend:${code}`,
      60 * 1000,
      () => api.indexTrend(code),
      { force: refreshTick > 0 }
    )
      .then((value) => { if (active) setTrend(value); })
      .catch((reason) => { if (active) setError(formatError(reason)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [code]);

  useEffect(() => {
    if (mode !== "history") return;
    let active = true;
    setLoading(true);
    readCached(
      `mobile:index-history:${code}:${months}`,
      5 * 60 * 1000,
      () => api.indexBars(code, months, refreshTick > 0),
      { force: refreshTick > 0 }
    )
      .then((value) => {
        if (!active) return;
        setHistory(value);
        setError("");
      })
      .catch((reason) => { if (active) setError(formatError(reason)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [code, mode, months, refreshTick]);

  const points = trend?.points ?? [];
  const latest = points.at(-1);
  const bars = history?.bars ?? [];
  const firstBar = bars[0];
  const lastBar = bars.at(-1);
  const reference = quote?.previousClose ?? trend?.previousClose ?? firstBar?.close;
  const value = quote?.value ?? latest?.value ?? lastBar?.close;
  const change = quote?.change ?? (value != null && reference != null ? value - reference : undefined);
  const rate = quote?.rate ?? (change != null && reference
    ? change / Math.abs(reference) * 100
    : undefined);
  const open = quote?.open ?? points[0]?.value ?? lastBar?.open;
  const high = quote?.high ?? (points.length ? Math.max(...points.map((point) => point.value)) : undefined) ?? lastBar?.high;
  const low = quote?.low ?? (points.length ? Math.min(...points.map((point) => point.value)) : undefined) ?? lastBar?.low;
  const volume = quote?.volume
    ?? (trend?.volumes?.length
      ? trend.volumes.reduce((sum, point) => sum + point.value, 0)
      : lastBar?.volume);
  const amount = quote?.amount ?? lastBar?.amount;
  const amplitude = high != null && low != null && reference
    ? (high - low) / Math.abs(reference) * 100
    : undefined;
  const rangeChange = firstBar && lastBar && firstBar.close !== 0
    ? (lastBar.close - firstBar.close) / firstBar.close * 100
    : undefined;
  const market = code.startsWith("sh") || code.startsWith("sz")
    ? "沪深市场"
    : code.startsWith("hk") ? "港股市场"
      : code.startsWith("us") ? "美股市场"
        : code.startsWith("jp") ? "日股市场" : "韩股市场";
  const codeLabel = code.startsWith("sh") || code.startsWith("sz")
    ? code.toUpperCase()
    : code === "usINX" ? "US.SPX"
      : code === "usIXIC" ? "US.IXIC"
        : code === "jpN225" ? "JP.N225"
          : code === "krKS11" ? "KR.KOSPI"
            : code.toUpperCase();
  const quoteTime = quote?.timestamp
    ? formatDataStamp(quote.timestamp)
    : latest
      ? formatChinaDateTime(latest.time)
      : "等待行情";
  const source = quote
    ? (code.startsWith("jp") || code.startsWith("kr") ? "Naver Finance" : "腾讯行情")
    : history?.source ?? trend?.source ?? "公开行情";
  const refreshAll = () => {
    setRefreshTick((value) => value + 1);
    void refresh();
  };
  const historyRanges: [Range, string][] = [
    [1, "1月"],
    [3, "3月"],
    [6, "半年"],
    [12, "1年"],
    [36, "3年"],
    [60, "5年"]
  ];

  return (
    <Page className="m-index-detail-page">
      <AppBar
        title={indexTitle(code)}
        subtitle={codeLabel}
        onBack={back}
        compact
        actions={<IconButton icon="refresh" label="刷新行情" onClick={refreshAll} disabled={refreshing || (mode === "intraday" ? loading : false)} primary />}
      />
      <div className="m-scroll">
        <div className="m-container m-index-detail-container">
          <section className={`m-quote-terminal ${tone(change)}`}>
            <div className="m-quote-terminal-head">
              <span className="m-quote-pill">{market}</span>
              <span>{codeLabel}</span>
              <em>行情快照</em>
            </div>
            <div className="m-quote-main">
              <strong>{value != null ? formatMoney(value) : "—"}</strong>
              <div>
                <b>{change != null ? formatSigned(change) : "—"}</b>
                <b>{formatPercent(rate)}</b>
              </div>
            </div>
            <p className="m-quote-time">
              {quoteTime}
              <span>·</span>
              {source}
            </p>
            <dl className="m-quote-metrics">
              <div><dt>今开</dt><dd>{open != null ? formatMoney(open) : "—"}</dd></div>
              <div><dt>最高</dt><dd className="up">{high != null ? formatMoney(high) : "—"}</dd></div>
              <div><dt>最低</dt><dd className="down">{low != null ? formatMoney(low) : "—"}</dd></div>
              <div><dt>昨收</dt><dd>{reference != null ? formatMoney(reference) : "—"}</dd></div>
              <div><dt>成交量</dt><dd>{money(volume)}</dd></div>
              <div><dt>成交额</dt><dd>{money(amount)}</dd></div>
              <div><dt>振幅</dt><dd>{formatPercent(amplitude)}</dd></div>
              <div><dt>涨跌点</dt><dd className={tone(change)}>{change != null ? formatSigned(change) : "—"}</dd></div>
            </dl>
          </section>
          <div className="m-chart-tabs" role="tablist" aria-label="指数走势类型">
            <button type="button" role="tab" aria-selected={mode === "intraday"}
              className={mode === "intraday" ? "active" : ""} onClick={() => setMode("intraday")}>
              分时
            </button>
            <button type="button" role="tab" aria-selected={mode === "history"}
              className={mode === "history" ? "active" : ""} onClick={() => setMode("history")}>
              K线
            </button>
          </div>
          {mode === "intraday" && (
            <Card className="m-chart-card">
              <SectionTitle
                title="分时走势"
                hint={points.length ? `${points.length} 个分钟点 · 量能` : ""}
                action={<span className={tone(change)}>{formatPercent(rate)}</span>}
              />
              {loading && !trend && <Spinner />}
              {trend && !loading && <IndexSessionChart trend={trend} />}
              {error && <Banner tone="warn">{error}</Banner>}
            </Card>
          )}
          {mode === "history" && (
            <Card className="m-chart-card">
              <SectionTitle
                title="历史 K 线"
                hint={bars.length ? `${bars.length} 根 · ${history?.interval === "week" ? "周线" : history?.interval === "month" ? "月线" : "日线"}` : ""}
                action={rangeChange != null ? <span className={tone(rangeChange)}>{formatPercent(rangeChange)}</span> : undefined}
              />
              <div className="m-index-range-tabs" role="tablist" aria-label="K 线周期">
                {historyRanges.map(([value, label]) => (
                  <button
                    type="button"
                    role="tab"
                    key={value}
                    aria-selected={months === value}
                    className={months === value ? "active" : ""}
                    onClick={() => setMonths(value)}
                  >
                    {label}
                  </button>
                ))}
              </div>
              {bars.length > 0 && (
                <div className="m-index-range-line">
                  <span>最高 <b>{formatMoney(Math.max(...bars.map((bar) => bar.high)))}</b></span>
                  <span>最低 <b>{formatMoney(Math.min(...bars.map((bar) => bar.low)))}</b></span>
                  <span className="m-index-range-days">{firstBar?.day} 至 {lastBar?.day}</span>
                </div>
              )}
              {loading && !history && <Spinner />}
              {bars.length > 1 && <IndexHistoryChart bars={bars} height={340} />}
              {!loading && bars.length <= 1 && <div className="m-inline-loading">当前区间没有足够历史 K 线。</div>}
              {error && <Banner tone="warn">{error}</Banner>}
            </Card>
          )}
          {(source || trend?.session) && (
            <Card className="m-market-note">
              <Icon name="info" size={18} />
              <div>
                <b>{source}</b>
                <p>
                  {trend?.session.time_zone_label ?? (code.startsWith("us") ? "美东" : code.startsWith("jp") ? "日本" : code.startsWith("kr") ? "韩国" : "北京时间")}
                  {" · "}行情可能延迟；K 线由公开接口提供，缺失时不补造数据。
                </p>
              </div>
            </Card>
          )}
        </div>
      </div>
    </Page>
  );
}
