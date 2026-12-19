import { useCallback, useEffect, useMemo, useState } from "react";
import {
  api,
  formatError,
  formatDataTime,
  formatMoney,
  formatPercent,
  formatSigned,
  formatSwiftTime,
  futuresKind,
  futuresTitle,
  swiftDate,
  type FuturesDetail,
  type FuturesQuote,
  type FuturesSuggestion
} from "../../api";
import { CandleChart, FuturesIntradayChart, LineChart, MacdChart } from "../../chart";
import { futuresSession } from "../../futuresSession";
import { MOBILE_REFRESH_SECONDS } from "../config";
import { useMobile } from "../context";
import { readCached } from "../readCache";
import {
  ActionRow,
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  EmptyState,
  Icon,
  IconButton,
  Page,
  SectionTitle,
  Spinner
} from "../ui";

type DetailTab = "intraday" | "five" | "daily" | "weekly" | "monthly";

const DETAIL_TABS: { value: DetailTab; label: string }[] = [
  { value: "intraday", label: "分时" },
  { value: "five", label: "五日" },
  { value: "daily", label: "日K" },
  { value: "weekly", label: "周K" },
  { value: "monthly", label: "月K" }
];

function tone(value?: number) {
  return value == null || value === 0 ? "flat" : value > 0 ? "up" : "down";
}

function change(quote?: FuturesQuote) {
  return quote?.reference ? quote.price - quote.reference : undefined;
}

function rate(quote?: FuturesQuote) {
  return quote?.reference ? (quote.price - quote.reference) / Math.abs(quote.reference) * 100 : undefined;
}

function amplitude(quote?: FuturesQuote) {
  return quote?.reference && quote.high != null && quote.low != null
    ? (quote.high - quote.low) / Math.abs(quote.reference) * 100
    : undefined;
}

function computeMacd(values: number[]) {
  if (values.length < 2) return { dif: [], dea: [], histogram: [] };
  const ema = (source: number[], period: number) => {
    const multiplier = 2 / (period + 1);
    const output: number[] = [];
    for (const value of source) {
      output.push(output.length ? value * multiplier + output[output.length - 1] * (1 - multiplier) : value);
    }
    return output;
  };
  const fast = ema(values, 12);
  const slow = ema(values, 26);
  const dif = fast.map((value, index) => value - slow[index]);
  const dea = ema(dif, 9);
  return { dif, dea, histogram: dif.map((value, index) => (value - dea[index]) * 2) };
}

function quoteTime(value: number) {
  return formatSwiftTime(value);
}

export default function FuturesScreen() {
  const { push } = useMobile();
  const [quotes, setQuotes] = useState<FuturesQuote[]>([]);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const [addOpen, setAddOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [suggestions, setSuggestions] = useState<FuturesSuggestion[]>([]);
  const [searching, setSearching] = useState(false);
  const [actionQuote, setActionQuote] = useState<FuturesQuote | null>(null);

  const load = useCallback(async (manual = false) => {
    if (manual) setRefreshing(true);
    else setLoading(true);
    try {
      setQuotes(await api.futuresQuotes());
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible" && !refreshing) void load(true);
    }, MOBILE_REFRESH_SECONDS * 1000);
    return () => window.clearInterval(timer);
  }, [load, refreshing]);

  useEffect(() => {
    if (!addOpen) return;
    const text = query.trim();
    if (!text) {
      setSuggestions([]);
      return;
    }
    const timer = window.setTimeout(() => {
      setSearching(true);
      api.searchFutures(text)
        .then(setSuggestions)
        .catch((reason) => setError(formatError(reason)))
        .finally(() => setSearching(false));
    }, 350);
    return () => window.clearTimeout(timer);
  }, [addOpen, query]);

  const addFutures = async (suggestion: FuturesSuggestion) => {
    try {
      setQuotes(await api.addFutures(suggestion.symbol, suggestion.title));
      setAddOpen(false);
      setQuery("");
      setSuggestions([]);
    } catch (reason) {
      setError(formatError(reason));
    }
  };

  const remove = async () => {
    if (!actionQuote) return;
    try {
      setQuotes(await api.removeFutures(actionQuote.instrument));
      setActionQuote(null);
    } catch (reason) {
      setError(formatError(reason));
    }
  };

  const moveQuote = async (direction: -1 | 1) => {
    if (!actionQuote) return;
    const index = quotes.findIndex((quote) => quote.instrument === actionQuote.instrument);
    const target = index + direction;
    if (index < 0 || target < 0 || target >= quotes.length) return;
    const next = [...quotes];
    [next[index], next[target]] = [next[target], next[index]];
    try {
      await api.reorderFutures(next.map((quote) => quote.instrument));
      setQuotes(next);
      setActionQuote(null);
    } catch (reason) {
      setError(formatError(reason));
    }
  };

  const quoteTimes = quotes.map((quote) => quote.time).filter(Number.isFinite);
  const latestQuoteTime = quoteTimes.length ? Math.max(...quoteTimes) : undefined;

  return (
    <Page className="m-futures-page">
      <AppBar
        title="期货"
        subtitle="外盘与指数期货 · 公开报价"
        actions={
          <>
            <IconButton icon="plus" label="添加期货" onClick={() => setAddOpen(true)} primary />
            <IconButton icon="refresh" label="刷新期货" onClick={() => void load(true)} disabled={refreshing} />
          </>
        }
      />
      <div className="m-scroll">
        <div className="m-container">
          {error && <Banner tone="warn">{error}</Banner>}
          {quotes.length > 0 && (
            <div className="m-futures-summary">
              <div><span>自选品种</span><b>{quotes.length}</b></div>
              <div><span>上涨</span><b className="up">{quotes.filter((quote) => (change(quote) ?? 0) > 0).length}</b></div>
              <div><span>下跌</span><b className="down">{quotes.filter((quote) => (change(quote) ?? 0) < 0).length}</b></div>
              <div><span>最近报价</span><b>{latestQuoteTime == null ? "—" : quoteTime(latestQuoteTime)}</b></div>
            </div>
          )}
          {loading && quotes.length === 0 && <Spinner label="正在获取期货报价…" />}
          {!loading && quotes.length === 0 && (
            <EmptyState icon="futures" title="暂无期货报价" body="网络恢复后可重试，或添加自定义外盘期货代码。">
              <Button variant="primary" icon="plus" onClick={() => setAddOpen(true)}>添加期货</Button>
            </EmptyState>
          )}
          {quotes.length > 0 && <Card className="m-futures-list-card">
            <div className="m-futures-head">
              <span>品种</span><span>最新价</span><span>涨跌</span><span />
            </div>
            {quotes.map((quote) => (
              <button
                type="button"
                className="m-futures-row"
                key={quote.instrument}
                onClick={() => push({
                  kind: "futures",
                  symbol: quote.instrument,
                  title: quote.title || futuresTitle(quote.instrument),
                  quote
                })}
              >
                <span className="m-futures-name">
                  <b>{quote.title || futuresTitle(quote.instrument)}</b>
                  <small>{quote.instrument} · {quote.kind || futuresKind(quote.instrument)}{quote.builtin === false ? " · 自选" : ""}</small>
                </span>
                <span className="m-futures-price">
                  <b>{formatMoney(quote.price)}</b>
                  <small>{quoteTime(quote.time)}</small>
                </span>
                <span className={`m-futures-change ${tone(change(quote))}`}>
                  <b>{formatPercent(rate(quote))}</b>
                  <small>{formatSigned(change(quote))}</small>
                </span>
                <span
                  className="m-futures-more"
                  role="button"
                  tabIndex={0}
                  aria-label="期货操作"
                  onClick={(event) => { event.stopPropagation(); setActionQuote(quote); }}
                  onKeyDown={(event) => { if (event.key === "Enter") setActionQuote(quote); }}
                >
                  <Icon name="more" size={18} />
                </span>
              </button>
            ))}
          </Card>}
          <p className="m-chart-note">点击行情行查看分时与 K 线；右侧菜单可调整顺序或移除品种。</p>
          <Card className="m-market-note">
            <Icon name="info" size={18} />
            <div><b>交易时段</b><p>不同期货市场休市时间不同；报价时间和参考价以公开数据源为准。</p></div>
          </Card>
        </div>
      </div>

      <BottomSheet open={addOpen} onClose={() => setAddOpen(false)} title="添加期货" subtitle="输入代码或名称搜索外盘期货">
        <label className="m-search-box">
          <Icon name="search" size={18} />
          <input autoFocus value={query} onChange={(event) => setQuery(event.target.value)} placeholder="例如 CL、黄金、A50" />
        </label>
        {searching && <Spinner label="正在搜索…" />}
        <div className="m-search-list">
          {suggestions.map((item) => {
            const added = quotes.some((quote) => quote.instrument === item.symbol);
            return (
              <button
                type="button"
                className="m-search-row"
                key={item.symbol}
                disabled={added}
                onClick={() => void addFutures(item)}
              >
                <span className="m-search-code">{item.symbol.slice(0, 2)}</span>
                <span className="m-search-copy"><b>{item.title}</b><small>{item.symbol} · {item.kind}</small></span>
                <span className="m-text-link">{added ? "已添加" : "添加"}</span>
              </button>
            );
          })}
          {!searching && query.trim() && suggestions.length === 0 && <div className="m-inline-loading">没有找到匹配品种。</div>}
        </div>
      </BottomSheet>

      <BottomSheet
        open={Boolean(actionQuote)}
        onClose={() => setActionQuote(null)}
        title={actionQuote?.title || futuresTitle(actionQuote?.instrument ?? "")}
        subtitle={actionQuote ? `${actionQuote.instrument} · ${formatMoney(actionQuote.price)}` : undefined}
      >
        {actionQuote && (
          <div className="m-stack">
            <ActionRow
              icon="market"
              title="查看行情详情"
              onClick={() => {
                const selected = actionQuote;
                setActionQuote(null);
                push({
                  kind: "futures",
                  symbol: selected.instrument,
                  title: selected.title || futuresTitle(selected.instrument),
                  quote: selected
                });
              }}
            />
            <ActionRow icon="up" title="上移排序" onClick={() => void moveQuote(-1)} />
            <ActionRow icon="down" title="下移排序" onClick={() => void moveQuote(1)} />
            <ActionRow icon="trash" title="移除品种" danger onClick={() => void remove()} />
          </div>
        )}
      </BottomSheet>

    </Page>
  );
}

export function FuturesDetailScreen({
  symbol,
  title: initialTitle,
  quote: initialQuote
}: {
  symbol: string;
  title?: string;
  quote?: FuturesQuote;
}) {
  const { back } = useMobile();
  const [detail, setDetail] = useState<FuturesDetail | null>(null);
  const [tab, setTab] = useState<DetailTab>("intraday");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [refreshTick, setRefreshTick] = useState(0);

  useEffect(() => {
    let active = true;
    setLoading(true);
    readCached(
      `mobile:futures-detail:${symbol}`,
      30 * 1000,
      () => api.futuresDetail(symbol),
      { force: refreshTick > 0 }
    )
      .then((value) => {
        if (!active) return;
        setDetail(value);
        setError("");
      })
      .catch((reason) => { if (active) setError(formatError(reason)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [symbol, refreshTick]);

  const current = detail?.quote ?? initialQuote;
  const title = detail?.title || initialTitle || current?.title || futuresTitle(symbol);
  const kind = current?.kind || futuresKind(symbol);
  const changeValue = change(current);
  const changeRate = rate(current);
  const amplitudeValue = amplitude(current);
  const session = detail?.intraday ? futuresSession(detail.intraday) : undefined;
  const intradayPoints = session?.points ?? [];
  const barSource = tab === "weekly" ? detail?.weekly : tab === "monthly" ? detail?.monthly : detail?.daily;
  const candles = useMemo(() => (barSource ?? []).slice(-120).map((bar) => ({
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
  })), [barSource]);
  const fivePoints = useMemo(() => detail?.five?.sessions.flatMap((item) =>
    item.prices.map((value) => ({
      label: swiftDate(item.day).toLocaleDateString("zh-CN", { month: "2-digit", day: "2-digit" }),
      value
    }))
  ) ?? [], [detail?.five]);
  const macdValues = tab === "intraday"
    ? intradayPoints.map((point) => point.value)
    : tab === "five"
      ? fivePoints.map((point) => point.value)
      : candles.map((candle) => candle.close);
  const labels = tab === "intraday"
    ? intradayPoints.map((point) => formatDataTime(point.time))
    : tab === "five"
      ? fivePoints.map((point) => point.label)
      : candles.map((candle) => candle.label);
  const macd = computeMacd(macdValues);
  const tabLabel = DETAIL_TABS.find((item) => item.value === tab)?.label ?? "分时";
  const chartHint = tab === "intraday"
    ? intradayPoints.length ? `${intradayPoints.length} 个分钟点` : ""
    : tab === "five"
      ? detail?.five?.isMinuteSeries
        ? "近五个交易日分钟走势"
        : detail?.five ? "近五个交易日日线 · 分钟数据暂不可用" : ""
      : candles.length ? `最近 ${candles.length} 根` : "";

  return (
    <Page className="m-futures-detail-page">
      <AppBar
        title={title}
        subtitle={`${symbol} · ${kind}`}
        onBack={back}
        compact
        actions={
          <IconButton
            icon="refresh"
            label="刷新期货详情"
            onClick={() => setRefreshTick((value) => value + 1)}
            disabled={loading}
            primary
          />
        }
      />
      <div className="m-scroll">
        <div className="m-container m-futures-detail-container">
          {error && <Banner tone="error">{error}</Banner>}
          {current ? (
            <section className={`m-quote-terminal m-futures-terminal ${tone(changeValue)}`}>
              <div className="m-quote-terminal-head">
                <span className="m-quote-pill">{kind}</span>
                <span>{symbol}</span>
                <em>行情快照</em>
              </div>
              <div className="m-quote-main">
                <strong>{formatMoney(current.price)}</strong>
                <div>
                  <b>{formatSigned(changeValue)}</b>
                  <b>{formatPercent(changeRate)}</b>
                </div>
              </div>
              <p className="m-quote-time">
                {`报价 ${quoteTime(current.time)} 北京时间`}
                <span>·</span>
                新浪财经
              </p>
              <dl className="m-quote-metrics m-futures-metrics">
                <div><dt>今开</dt><dd>{formatMoney(current.open)}</dd></div>
                <div><dt>最高</dt><dd className="up">{formatMoney(current.high)}</dd></div>
                <div><dt>最低</dt><dd className="down">{formatMoney(current.low)}</dd></div>
                <div><dt>参考价</dt><dd>{formatMoney(current.reference)}</dd></div>
                <div><dt>振幅</dt><dd>{amplitudeValue == null ? "—" : `${amplitudeValue.toFixed(2)}%`}</dd></div>
                <div><dt>持仓量</dt><dd>{formatMoney(current.openInterest, 0)}</dd></div>
              </dl>
            </section>
          ) : loading && (
            <Spinner label="正在读取期货详情…" />
          )}

          <div className="m-chart-tabs m-futures-chart-tabs" role="tablist" aria-label="期货图表周期">
            {DETAIL_TABS.map((item) => (
              <button
                type="button"
                role="tab"
                key={item.value}
                aria-selected={tab === item.value}
                className={tab === item.value ? "active" : ""}
                onClick={() => setTab(item.value)}
              >
                {item.label}
              </button>
            ))}
          </div>

          <Card className="m-chart-card m-futures-chart-card">
            <SectionTitle
              title={`${tabLabel}走势`}
              hint={chartHint}
              action={current
                ? <span className={tone(changeValue)}>{formatPercent(changeRate)}</span>
                : undefined}
            />
            {loading && !detail && <Spinner label="正在读取期货详情…" />}
            {detail && tab === "intraday" && (
              <>
                <FuturesIntradayChart trend={detail.intraday} session={session} loading={loading} />
                {macd.dif.length > 2 && (
                  <>
                    <div className="m-macd-readout">
                      <span>DIF <b>{macd.dif.at(-1)?.toFixed(3)}</b></span>
                      <span>DEA <b>{macd.dea.at(-1)?.toFixed(3)}</b></span>
                      <span>柱 <b className={tone(macd.histogram.at(-1))}>{macd.histogram.at(-1)?.toFixed(3)}</b></span>
                    </div>
                    <MacdChart labels={labels} {...macd} height={150} session={session} />
                  </>
                )}
              </>
            )}
            {detail && tab === "five" && (
              fivePoints.length > 1
                ? (
                  <>
                    <LineChart points={fivePoints} height={260} baseline={detail.five?.reference} />
                    {macd.dif.length > 2 && (
                      <>
                        <div className="m-macd-readout">
                          <span>DIF <b>{macd.dif.at(-1)?.toFixed(3)}</b></span>
                          <span>DEA <b>{macd.dea.at(-1)?.toFixed(3)}</b></span>
                          <span>柱 <b className={tone(macd.histogram.at(-1))}>{macd.histogram.at(-1)?.toFixed(3)}</b></span>
                        </div>
                        <MacdChart labels={labels} {...macd} height={150} />
                      </>
                    )}
                  </>
                )
                : <div className="m-inline-loading">五日走势暂不可用。</div>
            )}
            {detail && (tab === "daily" || tab === "weekly" || tab === "monthly") && (
              candles.length > 0
                ? (
                  <>
                    <CandleChart candles={candles} height={300} />
                    {macd.dif.length > 2 && (
                      <>
                        <div className="m-macd-readout">
                          <span>DIF <b>{macd.dif.at(-1)?.toFixed(3)}</b></span>
                          <span>DEA <b>{macd.dea.at(-1)?.toFixed(3)}</b></span>
                          <span>柱 <b className={tone(macd.histogram.at(-1))}>{macd.histogram.at(-1)?.toFixed(3)}</b></span>
                        </div>
                        <MacdChart labels={labels} {...macd} height={150} />
                      </>
                    )}
                  </>
                )
                : <div className="m-inline-loading">暂无 K 线数据。</div>
            )}
            {!detail && !loading && !error && <div className="m-inline-loading">期货图表暂不可用。</div>}
          </Card>

          {detail && detail.errors.length > 0 && (
            <Banner tone="warn">{detail.errors.map((message) => formatError(message)).join("；")}</Banner>
          )}

          <Card className="m-market-note">
            <Icon name="info" size={18} />
            <div>
              <b>新浪财经 · 北京时间</b>
              <p>报价可能延迟；分时与 K 线来自公开数据源，缺失时不补造数据。</p>
            </div>
          </Card>
        </div>
      </div>
    </Page>
  );
}
