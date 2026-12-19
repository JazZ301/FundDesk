import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  chinaTodayText,
  DETAIL_TITLES,
  formatChinaDateTime,
  formatDataStamp,
  formatError,
  formatMoney,
  formatPercent,
  formatSigned,
  SWIFT_EPOCH,
  type FundDetail,
  type Nav,
  type ThemeNews
} from "../../api";
import { EstimateIntradayChart, LineChart, MacdChart } from "../../chart";
import { defaultDetailTab } from "../../detailTab";
import { useMobile } from "../context";
import { clearReadCache, readCached } from "../readCache";
import { MobileRedDetail } from "../redDetail";
import { useSipOverview } from "../sipContext";
import {
  ActionRow,
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  Icon,
  Page,
  SectionTitle,
  Spinner
} from "../ui";

const PERIODS = ["近1月", "近3月", "近6月", "近1年", "近3年", "近5年", "成立以来"];
const PERIOD_LABELS: Record<string, string> = {
  近1月: "1月",
  近3月: "3月",
  近6月: "6月",
  近1年: "1年",
  近3年: "3年",
  近5年: "5年",
  成立以来: "全部"
};
const MONTHS: Record<string, number | null> = {
  近1月: 1,
  近3月: 3,
  近6月: 6,
  近1年: 12,
  近3年: 36,
  近5年: 60,
  成立以来: null
};

const RED_METRIC_KEYS = new Set([
  "level",
  "advice",
  "stats_1y",
  "from_high",
  "long_pct",
  "relative",
  "relative_diff"
]);

function tone(value?: number) {
  return value == null || value === 0 ? "flat" : value > 0 ? "up" : "down";
}

function yuan(value?: number, signed = false) {
  if (value == null || !Number.isFinite(value)) return "—";
  return `¥${signed ? formatSigned(value) : formatMoney(value)}`;
}

function cutoffDay(navs: Nav[], period: string): string | null {
  const months = MONTHS[period];
  if (months == null || navs.length === 0) return null;
  const last = navs[navs.length - 1].day;
  const date = new Date(`${last}T00:00:00+08:00`);
  date.setMonth(date.getMonth() - months);
  return date.toISOString().slice(0, 10);
}

function stockQuoteSymbol(holding: { code: string; stockMarket?: string }): string | undefined {
  const prefix =
    holding.stockMarket === "shanghai" ? "sh" :
    holding.stockMarket === "shenzhen" ? "sz" :
    holding.stockMarket === "beijing" ? "bj" :
    holding.stockMarket === "hongkong" || holding.stockMarket === "hongKong" ? "hk" :
    holding.stockMarket === "unitedstates" || holding.stockMarket === "unitedStates" ? "us" : undefined;
  if (!prefix) return undefined;
  const code = holding.stockMarket === "unitedstates" || holding.stockMarket === "unitedStates"
    ? holding.code.toUpperCase().replaceAll("-", ".")
    : holding.code;
  return `${prefix}${code}`;
}

function computeMacd(values: number[]) {
  if (values.length < 35) return null;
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
  const histogram = dif.map((value, index) => (value - dea[index]) * 2);
  return { dif, dea, histogram };
}

export default function FundDetailScreen({ code }: { code: string }) {
  const { board, push, back, toast, updateBoard } = useMobile();
  const sip = useSipOverview();
  const canCreateSip = Boolean(
    sip?.snapshot?.capability.entryEnabled
    && sip.capabilityFresh
    && !sip.offline
    && !sip.error
    && !sip.reauthRequired
  );
  const row = board.rows.find((item) => item.code === code);
  const [detail, setDetail] = useState<FundDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const [tab, setTab] = useState(() => defaultDetailTab(row?.groups, board.detailTabs));
  const [period, setPeriod] = useState("近1年");
  const [historyMode, setHistoryMode] = useState<"unit" | "accumulated">("unit");
  const [news, setNews] = useState<ThemeNews | null>(null);
  const [newsLoading, setNewsLoading] = useState(false);
  const [actionsOpen, setActionsOpen] = useState(false);
  const [groupDraft, setGroupDraft] = useState<string[]>(row?.groups ?? []);
  const [busy, setBusy] = useState(false);
  const defaultTabCode = useRef<string | null>(null);

  const load = useCallback(async (force = false) => {
    if (force) setRefreshing(true);
    else setLoading(true);
    try {
      const value = await readCached(
        `mobile:fund-detail:${code}`,
        60 * 1000,
        () => api.fundDetail(code, force),
        { force }
      );
      setDetail(value);
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, [code]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (tab !== "news" || !detail?.theme || news) return;
    setNewsLoading(true);
    readCached(
      `mobile:fund-news:${code}`,
      10 * 60 * 1000,
      () => api.fundThemeNews(code)
    )
      .then(setNews)
      .catch((reason) => toast(formatError(reason)))
      .finally(() => setNewsLoading(false));
  }, [tab, detail?.theme, news, code, toast]);

  useEffect(() => {
    if (row) setGroupDraft(row.groups);
  }, [row]);

  const tabs = useMemo(() => {
    const base = board.detailTabs.filter((item) => DETAIL_TITLES[item]);
    const ordered = base.length ? base : ["estimate", "history", "returns", "holdings", "profile", "observation", "news"];
    return ordered.filter((item) =>
      (item !== "observation" || Boolean(row?.groups.length))
      && (item !== "news" || Boolean(detail?.theme))
    );
  }, [board.detailTabs, detail?.theme, row?.groups.length]);

  useEffect(() => {
    if (!tabs.length) return;
    if (row && defaultTabCode.current !== code) {
      setTab(defaultDetailTab(row.groups, tabs));
      defaultTabCode.current = code;
      return;
    }
    if (!tabs.includes(tab)) setTab(tabs.includes("holdings") ? "holdings" : tabs[0]);
  }, [code, row, tab, tabs]);

  const navs = detail?.history?.navs ?? [];
  const filteredNavs = useMemo(() => {
    const cutoff = cutoffDay(navs, period);
    return cutoff ? navs.filter((nav) => nav.day >= cutoff) : navs;
  }, [navs, period]);

  const accumulatedPoints = useMemo(() => {
    const points = detail?.history?.accumulated ?? [];
    const cutoff = cutoffDay(navs, period);
    if (!cutoff) return points;
    const cutoffTime = new Date(`${cutoff}T00:00:00+08:00`).getTime() / 1000 - SWIFT_EPOCH;
    return points.filter((point) => point.time >= cutoffTime);
  }, [detail?.history?.accumulated, navs, period]);

  const returnPoints = detail?.returns?.[period] ?? [];
  const estimateSeries = detail?.estimateSeries ?? [];
  const periodShowYear = period === "成立以来" || (MONTHS[period] ?? 0) >= 12;
  const periodAxisLabel = (value: string) => (periodShowYear ? value.slice(0, 7) : value.slice(5));
  const latestEstimate = estimateSeries.at(-1);
  const latestNav = navs.at(-1);
  const latestQuote = row?.estimateValue != null
    ? { value: row.estimateValue, rate: row.estimateRate, source: row.estimateSource ?? "盘中估算", time: row.estimateTime, day: row.estimateMarketDay }
    : latestEstimate
      ? { value: latestEstimate.value, rate: latestEstimate.percent, source: detail?.estimateSource ?? "盘中估算", time: undefined, day: latestEstimate.marketDay }
      : undefined;
  const estimateVisible = estimateSeries
    .filter((point) => point.marketDay === (latestEstimate?.marketDay ?? ""))
    .map((point) => ({ time: point.timestamp, value: point.value }));
  if (row?.estimateTimestamp != null && row.estimateValue != null && row.estimateMarketDay === latestEstimate?.marketDay) {
    estimateVisible.push({ time: row.estimateTimestamp, value: row.estimateValue });
  }

  const observation = detail?.observation;
  const macdSeries = observation?.series ?? [];
  const macd = useMemo(() => computeMacd(macdSeries.map((point) => point.value)), [macdSeries]);
  const macdRange = macdSeries.slice(Math.max(0, macdSeries.length - 60));

  const saveGroups = async () => {
    if (busy) return;
    setBusy(true);
    try {
      updateBoard(await api.setGroups(code, groupDraft));
      clearReadCache(`mobile:fund-detail:${code}`);
      toast("观察分组已更新");
      setActionsOpen(false);
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const removeFund = async () => {
    if (!row || busy) return;
    if (!window.confirm(`从看板移除「${row.name}」？持仓和观察记录也会删除。`)) return;
    setBusy(true);
    try {
      updateBoard(await api.removeFund(code));
      toast("基金已移除");
      back();
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const moveTabOrder = async (source: string, direction: -1 | 1) => {
    if (busy) return;
    const ordered = board.detailTabs.filter((item) => DETAIL_TITLES[item]);
    const index = ordered.indexOf(source);
    const target = ordered[index + direction];
    if (index < 0 || !target) return;
    setBusy(true);
    try {
      updateBoard(await api.moveDetailTab(source, target));
      toast("详情标签顺序已更新");
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page className="m-detail-page">
      <AppBar
        title={row?.name ?? detail?.name ?? "基金详情"}
        subtitle={row?.code ?? detail?.code ?? code}
        onBack={back}
        actions={<Button icon="refresh" variant="ghost" onClick={() => void load(true)} disabled={refreshing}>刷新</Button>}
        compact
      />
      <div className="m-scroll with-detail-cta">
        <div className="m-container">
          {loading && !detail && <Spinner label="正在读取基金详情…" />}
          {error && <Banner tone="error">{error}</Banner>}
          {detail && (
            <>
              <div className="m-detail-badges">
                <span>{detail.kind}</span>
                {row?.groups.includes("macd") && <span className="blue">MACD 观察</span>}
                {row?.groups.includes("red") && <span className="gold">红利观察</span>}
              </div>

              <div className="m-quote-grid">
                <Card className="m-quote-card">
                  <div className="m-quote-label">
                    <span>盘中估算</span>
                    {latestQuote?.source && <em>{latestQuote.source}</em>}
                  </div>
                  <strong>{latestQuote?.value.toFixed(4) ?? "—"}</strong>
                  <div className={tone(latestQuote?.rate)}>{formatPercent(latestQuote?.rate)}</div>
                  <small>{latestQuote?.day ? `${latestQuote.day} ${latestQuote.time?.slice(0, 5) ?? ""}` : detail.estimateFailed ? "估值暂不可用" : "非交易时段"}</small>
                </Card>
                <Card className="m-quote-card">
                  <div className="m-quote-label"><span>最新净值</span><em>{latestNav?.source ?? detail.snapshot.history.at(-1)?.source ?? "—"}</em></div>
                  <strong>{latestNav?.value.toFixed(4) ?? "—"}</strong>
                  <div className={tone(latestNav?.rate)}>{formatPercent(latestNav?.rate)}</div>
                  <small>{latestNav?.day ?? "等待净值"}</small>
                </Card>
              </div>

              {canCreateSip && (
                <Card
                  className="m-sip-entry active m-sip-fund-entry"
                  onClick={() => push({ kind: "sip-plan-new", fundCode: code })}
                >
                  <span className="m-sip-entry-icon"><Icon name="timer" size={20} /></span>
                  <span className="m-sip-entry-copy">
                    <b>开启全自动定投</b>
                    <span>预填本基金，创建一次后由云端自动运行</span>
                  </span>
                  <Icon name="next" size={16} className="m-sip-entry-next" />
                </Card>
              )}

              <Card className="m-position-card">
                <div className="m-position-head">
                  <div>
                    <SectionTitle title="我的持仓" hint={row?.shares ? `${formatMoney(row.shares, 2)} 份` : "未填写份额"} />
                  </div>
                  <button type="button" className="m-text-link" onClick={() => push({ kind: "holding", code })}>编辑</button>
                </div>
                <div className="m-position-stats">
                  <div><span>持有金额</span><b>{yuan(row?.value)}</b><em>最新净值</em></div>
                  <div><span>持有收益</span><b className={tone(row?.profit)}>{yuan(row?.profit, true)}</b><em>{formatPercent(row?.profitRate)}</em></div>
                  <div><span>日收益</span><b className={tone(row?.dayProfit)}>{yuan(row?.dayProfit, true)}</b><em>{row?.dayProfitDay ?? "—"}</em></div>
                </div>
              </Card>

              <div className="m-detail-tabs" role="tablist" aria-label="基金详情标签">
                {tabs.map((item) => (
                  <button
                    type="button"
                    role="tab"
                    aria-selected={item === tab}
                    key={item}
                    className={item === tab ? "active" : ""}
                    onClick={() => setTab(item)}
                  >
                    {DETAIL_TITLES[item] ?? item}
                  </button>
                ))}
              </div>

              {tab === "holdings" && (
                <div className="m-stack">
                  <Card>
                    <SectionTitle
                      title="披露重仓"
                      hint={detail.disclosure?.reportDay ? `报告期 ${detail.disclosure.reportDay}` : "最近披露"}
                    />
                    {detail.disclosure?.targetCode && (
                      <Banner icon="info">
                        目标 ETF：{detail.disclosure.targetName ?? detail.disclosure.targetCode}（{detail.disclosure.targetCode}）
                      </Banner>
                    )}
                    {!detail.disclosure?.holdings.length && <div className="m-inline-loading">该基金暂未提供重仓明细。</div>}
                    <div className="m-disclosure-head">
                      <span>股票 / 债券</span><span>权重</span><span>涨跌</span>
                    </div>
                    {detail.disclosure?.holdings.map((holding) => {
                      const symbol = stockQuoteSymbol(holding);
                      const quote = symbol ? detail.stockQuotes[symbol] : undefined;
                      return (
                        <button
                          type="button"
                          className="m-disclosure-row"
                          key={`${holding.code}-${holding.name}`}
                          onClick={() => {
                            if (symbol) push({ kind: "stock", symbol, title: holding.name });
                          }}
                        >
                          <span><b>{holding.name || holding.code}</b><small>{holding.code} · {holding.type}</small></span>
                          <span>{holding.weight.toFixed(2)}%</span>
                          <span className={tone(quote?.rate)}>{formatPercent(quote?.rate)}</span>
                        </button>
                      );
                    })}
                    {detail.stockQuoteFailed && detail.disclosure?.holdings.length ? (
                      <Banner tone="warn">个股实时行情刷新失败，权重仍为最近披露数据。</Banner>
                    ) : null}
                  </Card>
                  <Card>
                    <SectionTitle title="基金经理" hint={detail.managers?.current.map((manager) => manager.name).join("、")} />
                    {detail.managers?.current.map((manager) => (
                      <div className="m-manager-row" key={manager.id}>
                        <span className="m-avatar">{manager.name.slice(0, 1)}</span>
                        <div><b>{manager.name}</b><small>{manager.since ? `任职自 ${manager.since}` : "任职时间未披露"}</small></div>
                      </div>
                    ))}
                    {!detail.managers?.current.length && <div className="m-inline-loading">基金经理信息暂不可用。</div>}
                  </Card>
                </div>
              )}

              {tab === "estimate" && (
                <Card className="m-chart-card">
                  <SectionTitle
                    title="盘中估算"
                    hint={latestEstimate?.marketDay ?? row?.estimateMarketDay ?? ""}
                    action={<span className={tone(latestQuote?.rate)}>{formatPercent(latestQuote?.rate)}</span>}
                  />
                  {estimateVisible.length > 1
                    ? <EstimateIntradayChart points={estimateVisible} height={250} />
                    : <div className="m-inline-loading">该基金当前没有可用的估算分时。</div>}
                  <p className="m-chart-note">
                    {detail.estimateSource ?? "新浪财经"} · {detail.estimateFailed ? "刷新失败时显示上次结果" : "估算值不是官方净值"}
                  </p>
                </Card>
              )}

              {(tab === "history" || tab === "returns") && (
                <Card className="m-chart-card">
                  <SectionTitle
                    title={tab === "history" ? "净值走势" : "区间累计收益"}
                    hint={tab === "history" ? `${filteredNavs.length} 个披露日` : period}
                  />
                  <div className="m-fund-period-tabs" role="tablist" aria-label="净值走势周期">
                    {PERIODS.map((item) => (
                      <button
                        type="button"
                        role="tab"
                        key={item}
                        aria-selected={period === item}
                        className={period === item ? "active" : ""}
                        onClick={() => setPeriod(item)}
                      >
                        {PERIOD_LABELS[item] ?? item}
                      </button>
                    ))}
                  </div>
                  {tab === "history" && (
                    <div className="m-segmented small">
                      <button type="button" className={historyMode === "unit" ? "active" : ""} onClick={() => setHistoryMode("unit")}>单位净值</button>
                      <button type="button" className={historyMode === "accumulated" ? "active" : ""} onClick={() => setHistoryMode("accumulated")}>累计净值</button>
                    </div>
                  )}
                  {tab === "history" && historyMode === "unit" && filteredNavs.length > 1 && (
                    <LineChart
                      points={filteredNavs.map((nav) => ({ label: nav.day, value: nav.value }))}
                      height={250}
                      digits={4}
                      axisLabel={periodAxisLabel}
                      maxTicks={periodShowYear ? 4 : 6}
                    />
                  )}
                  {tab === "history" && historyMode === "accumulated" && accumulatedPoints.length > 1 && (
                    <LineChart
                      points={accumulatedPoints.map((point) => ({ label: formatChinaDateTime(point.time).slice(0, 10), value: point.value }))}
                      height={250}
                      digits={4}
                      axisLabel={periodAxisLabel}
                      maxTicks={periodShowYear ? 4 : 6}
                    />
                  )}
                  {tab === "returns" && returnPoints.length > 1 && (
                    <LineChart
                      points={returnPoints.map((point) => ({ label: formatChinaDateTime(point.time).slice(0, 10), value: point.value }))}
                      height={250}
                      digits={2}
                      axisLabel={periodAxisLabel}
                      maxTicks={periodShowYear ? 4 : 6}
                    />
                  )}
                  {((tab === "history" && filteredNavs.length <= 1 && accumulatedPoints.length <= 1)
                    || (tab === "returns" && returnPoints.length <= 1)) && (
                    <div className="m-inline-loading">当前区间没有足够的历史数据。</div>
                  )}
                  <div className="m-history-tail">
                    <div>
                      <span>最新</span>
                      <b>{tab === "history"
                        ? (historyMode === "unit" ? filteredNavs.at(-1)?.value : accumulatedPoints.at(-1)?.value)?.toFixed(4) ?? "—"
                        : returnPoints.at(-1)?.value.toFixed(2) ?? "—"}</b>
                    </div>
                    <div>
                      <span>区间起点</span>
                      <b>{tab === "history"
                        ? filteredNavs[0]?.day ?? "—"
                        : returnPoints[0] ? formatChinaDateTime(returnPoints[0].time).slice(0, 10) : "—"}</b>
                    </div>
                    {detail.history?.degraded && <em>{detail.history.degradationNote ?? "历史数据降级显示"}</em>}
                  </div>
                </Card>
              )}

              {tab === "profile" && (
                <Card>
                  <SectionTitle title="基金概况" hint={detail.profile?.category} />
                  <div className="m-profile-grid">
                    <div><span>基金公司</span><b>{detail.profile?.company ?? "—"}</b></div>
                    <div><span>基金经理</span><b>{detail.profile?.managerNames ?? "—"}</b></div>
                    <div><span>基金规模</span><b>{detail.profile?.size != null ? `${formatMoney(detail.profile.size / 100_000_000)} 亿元` : "—"}</b></div>
                    <div><span>累计净值</span><b>{detail.profile?.cumulativeNav?.toFixed(4) ?? "—"}</b></div>
                    <div><span>申购状态</span><b>{detail.profile?.subscription ?? "—"}</b></div>
                    <div><span>赎回状态</span><b>{detail.profile?.redemption ?? "—"}</b></div>
                    <div><span>申购费率</span><b>{detail.profile?.purchaseFee ?? detail.profile?.originalFee ?? "—"}</b></div>
                    <div><span>原费率</span><b>{detail.profile?.originalFee ?? "—"}</b></div>
                  </div>
                  {Boolean(detail.profile?.recent.length) && (
                    <>
                      <SectionTitle title="阶段收益" />
                      <div className="m-period-grid">
                        {detail.profile?.recent.map((item) => (
                          <div key={item.period}>
                            <span>{item.period}</span>
                            <b className={tone(item.rate)}>{formatPercent(item.rate)}</b>
                            <em>{item.rank ?? ""}</em>
                          </div>
                        ))}
                      </div>
                    </>
                  )}
                </Card>
              )}

              {tab === "observation" && (
                <div className="m-stack">
                  {!observation && !row?.groups.includes("red") && <div className="m-inline-loading">观察数据暂不可用。</div>}
                  {row?.groups.includes("red") && (
                    <MobileRedDetail
                      valuation={observation?.valuation}
                      source={observation?.source ?? "历史净值"}
                      updatedDay={observation?.updatedDay ?? ""}
                      fundName={row.name}
                    />
                  )}
                  {observation && (
                    <>
                      {row?.groups.includes("macd") && (
                        <Card className="m-observation-card">
                          <SectionTitle
                            title="MACD 战法适配"
                            hint={`${observation.source} · ${observation.updatedDay}`}
                            action={observation.macd && (
                              <span className={`m-grade-pill ${observation.macd.grade === "不推荐" ? "warn" : ""}`}>
                                {observation.macd.grade}
                              </span>
                            )}
                          />
                          {observation.macd && (
                            <div className="m-observation-score-hero">
                              <div><span>适配度</span><strong>{observation.macd.score?.toFixed(1) ?? "—"}</strong><em>/ 100</em></div>
                              <p>{observation.macd.recommendation}</p>
                            </div>
                          )}
                          {macd && macdSeries.length > 1 && (
                            <>
                              <LineChart
                                points={macdRange.map((point) => ({ label: point.day.slice(5), value: point.value }))}
                                height={180}
                                digits={4}
                              />
                              <MacdChart
                                labels={macdRange.map((point) => point.day.slice(5))}
                                histogram={macd.histogram.slice(-macdRange.length)}
                                dif={macd.dif.slice(-macdRange.length)}
                                dea={macd.dea.slice(-macdRange.length)}
                                height={160}
                              />
                              <div className="m-macd-readout">
                                <span>DIF <b>{macd.dif.at(-1)?.toFixed(4)}</b></span>
                                <span>DEA <b>{macd.dea.at(-1)?.toFixed(4)}</b></span>
                                <span>柱 <b className={tone(macd.histogram.at(-1))}>{macd.histogram.at(-1)?.toFixed(4)}</b></span>
                              </div>
                            </>
                          )}
                          {observation.macd?.scoreParts && (
                            <div className="m-score-parts">
                              {observation.macd.scoreParts.map((part) => (
                                <div key={part.label}>
                                  <span>{part.label}</span>
                                  <i><em style={{ width: `${Math.min(100, part.points / Math.max(1, part.maximum) * 100)}%` }} /></i>
                                  <b>{part.points.toFixed(1)} / {part.maximum}</b>
                                </div>
                              ))}
                            </div>
                          )}
                          {observation.macd?.reasons.length ? (
                            <ul className="m-reason-list">
                              {observation.macd.reasons.map((reason) => <li key={reason}>{reason}</li>)}
                            </ul>
                          ) : null}
                        </Card>
                      )}
                      {Boolean(observation.metrics.filter((metric) =>
                        !row?.groups.includes("red") || !RED_METRIC_KEYS.has(metric.key)
                      ).length) && (
                        <Card>
                          <SectionTitle title="其它观察指标" hint={observation.updatedDay} />
                          <div className="m-metric-list">
                            {observation.metrics.filter((metric) =>
                              !row?.groups.includes("red") || !RED_METRIC_KEYS.has(metric.key)
                            ).map((metric) => (
                              <div key={metric.key}>
                                <span>{metric.label}</span>
                                <b>{metric.value}</b>
                                {metric.note && <em>{metric.note}</em>}
                              </div>
                            ))}
                          </div>
                        </Card>
                      )}
                    </>
                  )}
                </div>
              )}

              {tab === "news" && detail.theme && (
                <Card>
                  <SectionTitle title="主题新闻" hint={news ? `${news.theme} · ${news.items.length} 条` : detail.theme} />
                  {newsLoading && <Spinner label="正在读取主题新闻…" />}
                  {news?.refreshFailed && <Banner tone="warn">刷新失败，显示上次主题新闻。</Banner>}
                  {!newsLoading && !news?.items.length && <div className="m-inline-loading">暂未取得与「{detail.theme}」相关的新闻。</div>}
                  {news?.items.map((item) => (
                    <article className="m-news-item" key={item.url || item.title}>
                      <h3>{item.title}</h3>
                      {item.summary && <p>{item.summary}</p>}
                      <div><span>{item.source}</span><span>{formatDataStamp(item.publishedAt)}</span>{item.tag && <i>{item.tag}</i>}</div>
                    </article>
                  ))}
                </Card>
              )}

              {detail.errors.length > 0 && (
                <Banner tone="warn">
                  {detail.errors.slice(0, 2).join("；")}
                  {detail.errors.length > 2 ? `；另有 ${detail.errors.length - 2} 项暂不可用` : ""}
                </Banner>
              )}
              <div className="m-detail-foot">
                <span>{chinaTodayText()} · 仅供个人记录与研究</span>
                <span>数据来自公开接口</span>
              </div>
            </>
          )}
        </div>
      </div>

      {detail && (
        <div className="m-detail-cta">
          <Button icon="edit" onClick={() => push({ kind: "holding", code })}>编辑持仓</Button>
          <Button variant="primary" icon="group" onClick={() => setActionsOpen(true)}>分组与操作</Button>
        </div>
      )}

      <BottomSheet
        open={actionsOpen}
        onClose={() => setActionsOpen(false)}
        title={detail?.name ?? "基金操作"}
        subtitle="观察分组与快捷操作"
      >
        <div className="m-stack">
          <div className="m-action-list">
            <ActionRow icon="edit" title="编辑持仓" onClick={() => {
              setActionsOpen(false);
              push({ kind: "holding", code });
            }} />
            <ActionRow icon="table" title="表格视图与排序" onClick={() => {
              setActionsOpen(false);
              push({ kind: "table" });
            }} />
            <ActionRow icon="trash" title="从看板移除" danger onClick={() => void removeFund()} />
          </div>
          <Card>
            <SectionTitle title="观察分组" hint="修改后会重新计算对应观察数据" />
            <label className="m-check-row">
              <input
                type="checkbox"
                checked={groupDraft.includes("macd")}
                onChange={(event) => setGroupDraft((current) =>
                  event.target.checked ? [...current, "macd"] : current.filter((item) => item !== "macd")
                )}
              />
              <span><b>MACD 观察</b><small>净值趋势、金叉死叉与策略回测</small></span>
            </label>
            <label className="m-check-row">
              <input
                type="checkbox"
                checked={groupDraft.includes("red")}
                onChange={(event) => setGroupDraft((current) =>
                  event.target.checked ? [...current, "red"] : current.filter((item) => item !== "red")
                )}
              />
              <span><b>红利观察</b><small>估值锚、股息率与指数温度</small></span>
            </label>
            <Button variant="primary" block disabled={busy} onClick={() => void saveGroups()}>
              {busy ? "正在保存…" : "保存观察分组"}
            </Button>
          </Card>
          <Card>
            <SectionTitle title="详情标签顺序" hint="应用于全部基金" />
            <div className="m-column-list">
              {board.detailTabs.filter((item) => DETAIL_TITLES[item]).map((item, index, tabs) => (
                <div className="m-column-row" key={item}>
                  <span className="m-order-name"><b>{DETAIL_TITLES[item]}</b><small>{item}</small></span>
                  <div>
                    <button type="button" disabled={busy || index === 0} aria-label={`${DETAIL_TITLES[item]}上移`} onClick={() => void moveTabOrder(item, -1)}>
                      <Icon name="up" size={15} />
                    </button>
                    <button type="button" disabled={busy || index === tabs.length - 1} aria-label={`${DETAIL_TITLES[item]}下移`} onClick={() => void moveTabOrder(item, 1)}>
                      <Icon name="down" size={15} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </Card>
        </div>
      </BottomSheet>
    </Page>
  );
}
