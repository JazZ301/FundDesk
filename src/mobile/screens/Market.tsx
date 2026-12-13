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
  type IndexTrend,
  type MarketCenter,
  type Nav
} from "../../api";
import { IndexSessionChart, LineChart } from "../../chart";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { readCached } from "../readCache";
import {
  AppBar,
  Banner,
  Card,
  Chip,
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

export default function MarketScreen() {
  const { indices, asianIndices, push, refresh, refreshing } = useMobile();
  const auth = useOptionalAuth();
  const [category, setCategory] = useState<Category>("overview");
  const [period, setPeriod] = useState<Period>("today");
  const [center, setCenter] = useState<MarketCenter | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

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

  return (
    <Page className="m-market-page">
      <AppBar
        title="行情中心"
        subtitle={indices.checkedAt ? `指数更新 ${formatDataStamp(indices.checkedAt)}` : "公开市场行情"}
        actions={
          <>
            <IconButton icon="search" label="搜索基金" onClick={() => push({ kind: "add-fund" })} />
            <IconButton icon="refresh" label="刷新行情" onClick={() => void refresh()} disabled={refreshing} primary />
          </>
        }
      />
      <div className="m-scroll">
        <div className="m-container">
          <section>
            <SectionTitle title="九大指数" hint="点击查看分时与历史" />
            <div className="m-market-grid">
              {allIndices.map((quote) => (
                <button type="button" className="m-market-tile" key={quote.index} onClick={() => push({ kind: "index", code: quote.index })}>
                  <div><span>{indexTitle(quote.index)}</span><small>{quote.index}</small></div>
                  <strong>{formatMoney(quote.value)}</strong>
                  <div className={tone(quote.rate)}>
                    <b>{formatPercent(quote.rate)}</b>
                    <em>{formatSigned(quote.change)}</em>
                  </div>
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
            <div className="m-flow-row">
              <div><span>主力</span><b className={tone(latestFlow?.main)}>{flowValue(latestFlow?.main)}</b></div>
              <div><span>超大单</span><b className={tone(latestFlow?.huge)}>{flowValue(latestFlow?.huge)}</b></div>
              <div><span>大单</span><b className={tone(latestFlow?.large)}>{flowValue(latestFlow?.large)}</b></div>
              <div><span>中单</span><b className={tone(latestFlow?.medium)}>{flowValue(latestFlow?.medium)}</b></div>
              <div><span>小单</span><b className={tone(latestFlow?.small)}>{flowValue(latestFlow?.small)}</b></div>
            </div>
            {center?.flows?.source && <p className="m-chart-note">{center.flows.source} · 非交易时段显示最近数据</p>}
          </Card>

          <div className="m-category-scroll">
            {CATEGORIES.map((item) => (
              <Chip key={item.value} active={category === item.value} onClick={() => setCategory(item.value)}>
                {item.label}
              </Chip>
            ))}
          </div>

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

type Range = 1 | 3 | 12 | 60;

export function IndexDetailScreen({ code }: { code: string }) {
  const { back } = useMobile();
  const [trend, setTrend] = useState<IndexTrend | null>(null);
  const [history, setHistory] = useState<Nav[]>([]);
  const [mode, setMode] = useState<"intraday" | "history">("intraday");
  const [months, setMonths] = useState<Range>(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    setLoading(true);
    readCached(
      `mobile:index-trend:${code}`,
      60 * 1000,
      () => api.indexTrend(code)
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
      () => api.indexHistory(code, months, false)
    )
      .then((value) => {
        if (!active) return;
        setHistory(value);
        setError("");
      })
      .catch((reason) => { if (active) setError(formatError(reason)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [code, mode, months]);

  const points = trend?.points ?? [];
  const latest = points.at(-1);
  const first = points[0];
  const reference = trend?.previousClose;
  const rate = latest && reference
    ? (latest.value - reference) / Math.abs(reference) * 100
    : undefined;

  return (
    <Page>
      <AppBar title={indexTitle(code)} subtitle={code} onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-index-hero">
            <div>
              <span>最新点位</span>
              <strong>{latest ? formatMoney(latest.value) : "—"}</strong>
              <b className={tone(rate)}>{formatPercent(rate)}</b>
            </div>
            <small>{latest ? formatChinaDateTime(latest.time) : "等待行情"} · {trend?.session.time_zone_label ?? "北京时间"}</small>
          </Card>
          <Segmented
            value={mode}
            options={[{ value: "intraday", label: "分时" }, { value: "history", label: "历史" }]}
            onChange={setMode}
          />
          {mode === "intraday" && (
            <Card className="m-chart-card">
              <SectionTitle
                title="分时走势"
                hint={first && latest ? `${points.length} 个点` : ""}
                action={<span className={tone(rate)}>{formatPercent(rate)}</span>}
              />
              {loading && !trend && <Spinner />}
              {trend && !loading && <IndexSessionChart trend={trend} />}
              {error && <Banner tone="warn">{error}</Banner>}
            </Card>
          )}
          {mode === "history" && (
            <Card className="m-chart-card">
              <SectionTitle title="历史点位" hint={`${history.length} 个披露日`} />
              <div className="m-chip-row">
                {([
                  [1, "近1月"],
                  [3, "近3月"],
                  [12, "近1年"],
                  [60, "近5年"]
                ] as [Range, string][]).map(([value, label]) => (
                  <Chip key={value} active={months === value} onClick={() => setMonths(value)}>{label}</Chip>
                ))}
              </div>
              {loading && <Spinner />}
              {!loading && history.length > 1 && (
                <LineChart
                  points={history.map((nav) => ({ label: nav.day.slice(5), value: nav.value }))}
                  height={270}
                  digits={2}
                />
              )}
              {!loading && history.length <= 1 && <div className="m-inline-loading">当前区间没有足够历史数据。</div>}
              {error && <Banner tone="warn">{error}</Banner>}
            </Card>
          )}
          {(trend?.source || trend?.session) && (
            <Card className="m-market-note">
              <Icon name="info" size={18} />
              <div>
                <b>{trend?.source ?? "公开行情"}</b>
                <p>{trend?.session.time_zone_label ?? "北京时间"} · 交易时段可能延迟。</p>
              </div>
            </Card>
          )}
        </div>
      </div>
    </Page>
  );
}
