import { getCurrentWindow } from "@tauri-apps/api/window";
import Modal from "./Modal";
import { listen } from "@tauri-apps/api/event";
import { startCloudAutoSyncScheduler } from "./cloudAutoSync";
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  api,
  BoardView,
  chinaTodayText,
  COLUMN_TITLES,
  formatDataStamp,
  formatError,
  formatFetchStamp,
  formatMoney,
  formatPercent,
  formatSigned,
  FundRow,
  IndexQuote,
  IndexRefresh,
  indexTitle,
  MenuBarItem
} from "./api";
import FundDetail from "./FundDetail";
import TemperatureCardDialog from "./TemperatureCard";
import { RedIndexPanel } from "./RedIndexPanel";
import MarketCenter from "./MarketCenter";
import { useVisibleRefresh } from "./useVisibleRefresh";
import FuturesView from "./Futures";
import HoldingsDataImport from "./HoldingsDataImport";
import StorageCleanup from "./StorageCleanup";
import UsageGuide from "./UsageGuide";
import UpdatePanel, { ProjectLinks, useAppUpdater } from "./UpdatePanel";
import { MobileWebCard } from "./mobileWeb";
import PcSipWorkspace, { type PcSipAccountIndicator } from "./pc/PcSipWorkspace";
import ShareAppDialog from "./ShareAppDialog";
import { tapOwnerToolsTrigger, useOwnerTools } from "./ownerTools";
import { indexForFund } from "./redIndexMatch";
import alipayQr from "./assets/support-alipay.jpg";
import wechatQr from "./assets/support-wechat.jpg";
import communityQqQr from "./assets/community-qq.webp";
import communityWechatQr from "./assets/community-wechat.webp";
import { formatCommunityQrExpiry } from "./communityQr";
import { useCommunityQr } from "./useCommunityQr";

type Section = "all" | "holding" | "macd" | "red" | "market" | "futures" | "sip";
type MarketReturnSection = Exclude<Section, "market" | "sip">;
type FundGroup = "macd" | "red";
type SortKey =
  | "estimateRate"
  | "dayProfit"
  | "value"
  | "profit"
  | "profitRate"
  | "navRate";
type FundSort = { key: SortKey; direction: 1 | -1 };

const ICONS = {
  all: "M6 21V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v17l-6-5z",
  holding: "M19 7V4L4 8m15 3V8H4a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h15v-5m2-4h-5a2 2 0 0 0 0 4h5z",
  macd: "M2 12h4l2-8 4 16 3-12 2 4h5",
  red: "M2 5h20v14H2z M5 8h14v8H5z M14 12a2 4 0 1 1-4 0 2 4 0 1 1 4 0",
  market: "M3 21h18M5 17v-6h2v6zm6 0V5h2v12zm6 0V8h2v9z",
  futures: "M2 12h2l2-5 2 10 2-15 2 20 2-16 2 12 2-9 2 3h2",
  sip: "M4 6h16v14H4zM8 3v5M16 3v5M4 10h16M8 14h3v3H8z",
  settings: "M3 6h10m4 0h4M3 12h4m4 0h10M3 18h12m4 0h2M13 4h4v4h-4zM7 10h4v4H7zM15 16h4v4h-4z",
  trend: "M3 3v18h18M5 15l5-5 4 4 7-8m-5 0h5v5",
  refresh: "M20 7a9 9 0 1 0 1 8M20 2v6h-6",
  add: "M12 4v16M4 12h16",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0zm-2 5 6 6",
  columns: "M3 5h18v14H3zM3 10h18M3 14h18M11 5v14",
  transfer: "M12 3v12m-4-4 4 4 4-4M6 8H4v12h16V8h-2",
  money: "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0ZM8 7l4 5 4-5m-4 5v5m-3-5h6m-6 3h6",
  wifi: "M2 8.8a15.5 15.5 0 0 1 20 0M5 12.2a11 11 0 0 1 14 0M8.5 15.6a6 6 0 0 1 7 0M12 19h.01M12 3v5",
  info: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 11v6M12 7h.01",
  guide: "M12 6C9 4 6 4 3 5v14c3-1 6-1 9 1 3-2 6-2 9-1V5c-3-1-6-1-9 1zm0 0v14M6 8l3 1m-3 3 3 1m6-4 3-1m-3 5 3-1",
  theme: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 2v20",
  timer: "M12 22a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 9v5l3 2M9 2h6",
  menuBar: "M3 4h18v16H3zM7 8h4v8H7zM14 8h3M14 12h3M14 16h3",
  shield: "M12 3 4 6v6c0 5 3.5 8 8 9 4.5-1 8-4 8-9V6l-8-3zM12 8v5M12 16h.01",
  chat: "M21 11a8 8 0 0 1-8 8H7l-4 2v-6a8 8 0 0 1 8-12h2a8 8 0 0 1 8 8zM8 11h.01M12 11h.01M16 11h.01",
  heart: "M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.6l-1-1a5.5 5.5 0 0 0-7.8 7.8l1 1L12 21l7.8-7.6 1-1a5.5 5.5 0 0 0 0-7.8z",
  phone: "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zM11 18h2",
  cloud: "M7 18a4 4 0 0 1-.6-7.95A6 6 0 0 1 18 10.5 3.75 3.75 0 0 1 17 18z",
  share: "M12 3v12m0-12 4 4m-4-4-4 4M5 12v8h14v-8",
  storage: "M12 3c4.4 0 8 1.3 8 3s-3.6 3-8 3-8-1.3-8-3 3.6-3 8-3zM4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"
};

function Icon({ name }: { name: keyof typeof ICONS }) {
  return <svg className="ui-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75"
    strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={ICONS[name]} /></svg>;
}

const SECTIONS: { id: Section; label: string }[] = [
  { id: "all", label: "全部自选" },
  { id: "holding", label: "我的持仓" },
  { id: "macd", label: "MACD 观察" },
  { id: "red", label: "红利观察" },
  { id: "market", label: "行情中心" },
  { id: "futures", label: "期货" },
  { id: "sip", label: "定投计划" }
];

const FUND_GROUPS: { id: FundGroup; label: string }[] = [
  { id: "macd", label: "MACD 观察" },
  { id: "red", label: "红利观察" }
];

const SORTABLE: { key: SortKey; label: string }[] = [
  { key: "estimateRate", label: "估算涨跌" },
  { key: "dayProfit", label: "日收益" },
  { key: "value", label: "持有金额" },
  { key: "profit", label: "持有收益" },
  { key: "profitRate", label: "持有收益率" },
  { key: "navRate", label: "净值涨跌" }
];

const RED_INDEX_NAMES: Record<string, string> = {
  "000922": "中证红利",
  H30269: "红利低波",
  "930955": "红利低波100",
  "931446": "东证红利低波"
};

function applyTheme(theme: string) {
  const root = document.documentElement;
  if (theme === "system") {
    delete root.dataset.theme;
  } else {
    root.dataset.theme = theme;
  }
  const windowTheme = theme === "dark" || theme === "light" ? theme : null;
  void Promise.resolve().then(() => getCurrentWindow().setTheme(windowTheme)).catch(() => {});
}

const sortValue = (row: FundRow, key: SortKey): number => {
  const value = row[key];
  return value == null || !Number.isFinite(value) ? Number.NEGATIVE_INFINITY : value;
};

function fundMatches(row: FundRow, query: string) {
  const normalized = query.replace(/\s+/g, "").toUpperCase();
  if (!normalized) return true;
  return row.code.includes(normalized) || row.name.toUpperCase().includes(normalized);
}

function tone(value?: number) {
  if (value == null || value === 0) return "flat";
  return value > 0 ? "up" : "down";
}

function formatYuan(value?: number, signed = false) {
  const amount = signed ? formatSigned(value) : formatMoney(value);
  return amount === "—" ? amount : amount.replace(/^([+−-]?)/, "$1¥");
}

function estimateClock(row: FundRow): string {
  const time = row.estimateTime?.slice(0, 5);
  if (!time) return "—";
  if (row.estimateMarketDay && row.estimateMarketDay !== chinaTodayText()) {
    return `${row.estimateMarketDay.slice(5)} ${time}`;
  }
  return time;
}

function ChangeText({ value, digits = 2 }: { value?: number; digits?: number }) {
  return <span className={`num ${tone(value)}`}>{formatPercent(value, digits)}</span>;
}

const ASIAN_INDEX_CODES = ["jpN225", "krKS11"];
const ASIAN_INDEX_CACHE_KEY = "funddesk.asian-indices.v1";

function readAsianIndexCache(): IndexQuote[] {
  try {
    const cached: unknown = JSON.parse(localStorage.getItem(ASIAN_INDEX_CACHE_KEY) ?? "null");
    if (!Array.isArray(cached)) return [];
    return ASIAN_INDEX_CODES.flatMap((code) => cached.find((quote) =>
      quote?.index === code &&
      Number.isFinite(quote.value) &&
      Number.isFinite(quote.change) &&
      Number.isFinite(quote.rate) &&
      typeof quote.timestamp === "string" && quote.timestamp.length > 0
    ) ?? []);
  } catch {
    return [];
  }
}

const INDEX_TIME_ZONES: Record<string, string> = {
  usINX: " 美东",
  usIXIC: " 美东",
  jpN225: " 日本",
  krKS11: " 韩国"
};

function IndexStrip({
  indexRefresh, refreshing, onRefresh, onSelect, selectedIndex, asianIndices, asianRefreshing, asianIncomplete
}: {
  indexRefresh: IndexRefresh;
  refreshing: boolean;
  onRefresh: () => void;
  onSelect: (code: string) => void;
  selectedIndex?: string | null;
  asianIndices?: IndexQuote[];
  asianRefreshing?: boolean;
  asianIncomplete?: boolean;
}) {
  const { quotes: indices, checkedAt, failed, incomplete } = indexRefresh;
  const cards = indices.map((quote): { code: string; quote?: IndexQuote } => ({ code: quote.index, quote }));
  if (asianIndices) {
    cards.push(...ASIAN_INDEX_CODES.map((code) => ({ code, quote: asianIndices.find((quote) => quote.index === code) })));
  }
  return (
    <section className="panel index-panel">
      <header className="index-heading">
        <h2><Icon name="trend" />市场指数</h2>
        {checkedAt && <time dateTime={checkedAt.replace(" ", "T") + "+08:00"}>获取于 {checkedAt.slice(checkedAt.startsWith(chinaTodayText()) ? 11 : 5)}</time>}
        {failed && <span className="index-refresh-status" role="status">{indices.length ? "刷新失败 · 显示上次行情" : "刷新失败"}</span>}
        {incomplete && <span className="index-refresh-status" role="status">部分指数未更新</span>}
        {asianIncomplete && <span className="index-refresh-status" role="status">日韩行情未全部更新</span>}
        <button className="icon" aria-label="刷新市场指数" title="刷新市场指数" disabled={refreshing} onClick={onRefresh}>
          <Icon name="refresh" />
        </button>
      </header>
      <div className={`index-strip ${asianIndices ? "market-index-grid" : ""} ${cards.length ? "" : "placeholder"}`}>
        {cards.length === 0 && (refreshing || !failed ? "指数行情加载中…" : "暂无指数行情")}
        {cards.map(({ code, quote }) => (
          <button className={`index-card ${quote ? tone(quote.rate) : ""} ${selectedIndex === code ? "active" : ""}`} aria-pressed={selectedIndex === undefined ? undefined : selectedIndex === code} key={code} onClick={() => onSelect(code)}>
            <span className="index-name">{indexTitle(code)}{quote && <> <b aria-hidden="true">{quote.rate > 0 ? "↗" : quote.rate < 0 ? "↘" : "–"}</b></>}</span>
            {quote ? <>
              <strong>{formatMoney(quote.value)}</strong>
              <span className="index-change">
                <b>{formatPercent(quote.rate)}</b><span>{formatSigned(quote.change)}</span>
              </span>
              <time title={quote.timestamp}>{formatDataStamp(quote.timestamp)}{INDEX_TIME_ZONES[code] ?? ""}</time>
            </> : <span className="hint">{asianRefreshing ? "正在获取行情…" : "暂无报价"}</span>}
          </button>
        ))}
      </div>
    </section>
  );
}

function ShanghaiTicker({ indexRefresh, onOpen }: { indexRefresh: IndexRefresh; onOpen: () => void }) {
  const quote = indexRefresh.quotes.find((item) => item.index === "sh000001");
  const direction = quote ? tone(quote.rate) : "flat";
  return (
    <button
      type="button"
      className={`index-ticker ${direction}`}
      onClick={onOpen}
      aria-label={quote
        ? `上证指数 ${formatMoney(quote.value)}，${formatSigned(quote.change)}，${formatPercent(quote.rate)}，查看行情中心详情`
        : "上证指数，查看行情中心详情"}
      title={quote
        ? `上证指数 · 行情时间 ${formatDataStamp(quote.timestamp)} · 点击查看行情中心`
        : indexRefresh.failed ? "上证指数行情暂不可用 · 点击查看行情中心" : "上证指数行情加载中 · 点击查看行情中心"}
    >
      <span className="index-ticker-name">上证指数</span>
      <strong>{quote ? formatMoney(quote.value) : "—"}</strong>
      {quote && (
        <span className="index-ticker-change">
          <span>{formatSigned(quote.change)}</span>
          <span>{formatPercent(quote.rate)}</span>
        </span>
      )}
    </button>
  );
}

function SummaryInfo({ label, detail }: { label: string; detail: string }) {
  const tooltipId = useId();
  return (
    <span className="summary-info">
      <button type="button" aria-label={`${label}说明`} aria-describedby={tooltipId}>ⓘ</button>
      <span id={tooltipId} role="tooltip">{detail}</span>
    </span>
  );
}

function SummaryCards({ board }: { board: BoardView }) {
  const { summary } = board;
  const closure = summary.estimateHealth.marketClosure;
  const mixedDays = Boolean(closure && summary.coveredCount > 1 && !summary.dayProfitDay);
  const dayLabel = closure ? mixedDays ? "各基金最近披露日收益" : "最近交易日收益" : "当日收益";
  const covered = summary.coveredCount;
  const notIncluded = Math.max(0, summary.holdingCount - covered);
  const coverageText = summary.holdingCount > 0 ? `覆盖 ${covered}/${summary.holdingCount} 只` : "";
  const dayDetail = closure
    ? summary.publishedCount > 0
      ? [
          coverageText,
          `使用最新净值 ${summary.publishedCount} 只`,
          summary.dayProfitDay ? summary.dayProfitDay : "含不同披露日期",
          notIncluded > 0 ? `${notIncluded} 只暂无` : ""
        ].filter(Boolean).join(" · ")
      : "休市 · 暂无最近披露"
    : [
        coverageText,
        `最新净值 ${summary.publishedCount} 只`,
        `盘中估算 ${summary.estimatedCount} 只`,
        notIncluded > 0 ? `${notIncluded} 只未计入` : ""
      ].filter(Boolean).join(" · ");
  const profitCoverage = `覆盖 ${summary.profitCount ?? 0}/${summary.holdingCount} 只`;
  const dayExclusions = summary.exclusions.map((item) => `${item.reason} ${item.count} 只`);
  return (
    <section className="portfolio-summary" aria-label="全部持仓汇总">
      <h2 className="summary-heading">全部持仓汇总</h2>
      <div className="summary">
        <div className="summary-card primary">
          <span><Icon name="money" />持有金额
            <SummaryInfo label="持有金额" detail={summary.missingCount > 0 ? `${summary.missingCount} 只待更新` : "按最近最新净值"} />
          </span>
          <strong>{formatYuan(summary.value)}</strong>
        </div>
        <div className="summary-card">
          <span><Icon name="macd" />{dayLabel}
            <SummaryInfo label={dayLabel} detail={[dayDetail, ...dayExclusions].join(" · ")} />
          </span>
          <strong className={tone(summary.dayProfit)}>{formatYuan(summary.dayProfit, true)}</strong>
        </div>
        <div className="summary-card">
          <span><Icon name="trend" />持有收益
            <SummaryInfo label="持有收益" detail={profitCoverage} />
          </span>
          <strong className={tone(summary.profit)}>{formatYuan(summary.profit, true)}</strong>
        </div>
        <div className="summary-card">
          <span><Icon name="money" />总成本
            <SummaryInfo label="总成本" detail={`覆盖 ${summary.costCount ?? 0}/${summary.holdingCount} 只`} />
          </span>
          <strong>{formatYuan(summary.totalCost)}</strong>
        </div>
        <div className="summary-card">
          <span><Icon name="trend" />持有收益率
            <SummaryInfo label="持有收益率" detail={profitCoverage} />
          </span>
          <strong className={tone(summary.profitRate)}>{formatPercent(summary.profitRate)}</strong>
        </div>
      </div>
    </section>
  );
}

const MACD_BUCKETS = ["优先适配", "适配", "有条件适配", "不推荐"] as const;
const RED_BUCKETS = ["加仓区", "定投区", "持有区", "观察区", "减仓区"] as const;

function GroupSummary({ group, rows }: { group: "macd" | "red"; rows: FundRow[] }) {
  const holdingRows = rows.filter((row) => (row.shares ?? 0) > 0);
  const sum = (key: "value" | "profit") => {
    const values = holdingRows
      .map((row) => row[key])
      .filter((value): value is number => value != null && Number.isFinite(value));
    return values.length ? values.reduce((total, value) => total + value, 0) : undefined;
  };
  const observed = rows.filter((row) =>
    group === "macd" ? row.macdScore != null : row.redTotal != null
  );
  const buckets = group === "macd" ? MACD_BUCKETS : RED_BUCKETS;
  const bucketCounts = buckets.map((bucket) => ({
    label: bucket,
    count: rows.filter((row) =>
      group === "macd" ? row.macdRecommendation === bucket : row.redLevel === bucket
    ).length
  }));
  const missing = rows.length - observed.length;
  const title = group === "macd" ? "MACD 观察概览" : "红利观察概览";
  return (
    <section aria-label={title}>
      <h2 className="summary-heading">{title}</h2>
      <div className="summary group-summary">
        <div className="summary-card primary">
          <span><Icon name="money" />组内持有金额</span>
          <strong>{formatYuan(sum("value"))}</strong>
        </div>
        <div className="summary-card">
          <span><Icon name="trend" />组内持有收益</span>
          <strong className={tone(sum("profit"))}>{formatYuan(sum("profit"), true)}</strong>
        </div>
      </div>
      <div className="group-buckets" aria-label={`${title}分布`}>
        {bucketCounts.map((bucket) => (
          <span key={bucket.label} className={bucket.count ? "has-items" : ""}>
            {bucket.label} <b>{bucket.count}</b>
          </span>
        ))}
        {missing > 0 && <span>未计算 <b>{missing}</b></span>}
      </div>
    </section>
  );
}

function AddFundModal({
  existing,
  group,
  onClose,
  onAdded
}: {
  existing: Map<string, string[]>;
  group: "macd" | "red" | null;
  onClose: () => void;
  onAdded: (view: BoardView, fund: { code: string; name: string }) => void;
}) {
  const [keyword, setKeyword] = useState("");
  const [results, setResults] = useState<{ code: string; name: string; kind: string }[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const searchId = useRef(0);

  useEffect(() => {
    const request = ++searchId.current;
    if (!keyword.trim()) {
      setResults([]);
      setLoading(false);
      return;
    }
    setLoading(true);
    const handle = window.setTimeout(() => {
      api
        .searchFunds(keyword.trim())
        .then((funds) => {
          if (request === searchId.current) {
            setResults(funds);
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

  const groupTitle = group === "macd" ? "MACD 观察" : "红利观察";
  const membership = (code: string) => {
    const groups = existing.get(code);
    return groups ? (group ? groups.includes(group) : true) : false;
  };
  const actionLabel = (code: string) => {
    if (!existing.has(code)) return group ? `加入${groupTitle}` : "添加";
    if (membership(code)) return "已添加";
    return group ? `加入${groupTitle}` : "已添加";
  };

  const add = async (code: string) => {
    try {
      const view = await api.addFund(code, group);
      const fund = view.rows.find((row) => row.code === code);
      onAdded(view, { code, name: fund?.name || code });
      onClose();
    } catch (reason) {
      setError(formatError(reason));
    }
  };

  const codeQuery = /^\d{6}$/.test(keyword.trim()) ? keyword.trim() : "";
  const codeAlreadyMember = Boolean(codeQuery) && existing.has(codeQuery) && membership(codeQuery);
  const showCodeFallback =
    Boolean(codeQuery) &&
    !loading &&
    results.length === 0 &&
    !codeAlreadyMember;

  return (
    <Modal className="add-modal" title="添加基金" initialFocus=".search" onClose={onClose}>
      <input
        className="search"
        placeholder="搜索基金代码、名称或拼音"
        value={keyword}
        onChange={(event) => setKeyword(event.target.value)}
      />
      {loading && <p className="hint">搜索中…</p>}
      {error && <p className="error">{error}</p>}
      {!keyword.trim() && (
        <div className="search-suggestions">
          <p className="hint">也可以直接查找这些公开基金</p>
          <div>
            <button className="ghost small" onClick={() => setKeyword("007339")}>沪深 300 联接 C</button>
            <button className="ghost small" onClick={() => setKeyword("008163")}>南方红利低波联接 A</button>
          </div>
        </div>
      )}
      <div className="search-results">
        {results.map((fund) => (
          <button
            key={fund.code}
            className="search-row"
            disabled={membership(fund.code)}
            onClick={() => void add(fund.code)}
          >
            <span>
              <strong>{fund.name}</strong>
              <em>{fund.code}{fund.kind ? ` · ${fund.kind}` : ""}</em>
            </span>
            <b>{actionLabel(fund.code)}</b>
          </button>
        ))}
        {showCodeFallback && (
          <button className="search-row" onClick={() => void add(codeQuery)}>
            <span>
              <strong>直接添加代码 {codeQuery}</strong>
              <em>未在搜索结果中匹配时仍可先加入看板</em>
            </span>
            <b>{group ? `加入${groupTitle}` : "添加"}</b>
          </button>
        )}
        {!loading && codeAlreadyMember && results.length === 0 && (
          <p className="hint">{codeQuery} {group ? `已在${groupTitle}中` : "已在看板中"}</p>
        )}
        {!loading && keyword && results.length === 0 && !showCodeFallback && !codeAlreadyMember && (
          <p className="hint">没有匹配结果</p>
        )}
      </div>
    </Modal>
  );
}

function ColumnPicker({
  board,
  onChange,
  onError
}: {
  board: BoardView;
  onChange: (view: BoardView) => void;
  onError: (message: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const visible = new Set(board.visibleColumns);

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (!wrap.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || document.querySelector("dialog[open]")) return;
      event.preventDefault();
      setOpen(false);
      trigger.current?.focus();
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);

  const save = async (columns: string[]) => {
    setBusy(true);
    try {
      onChange(await api.saveVisibleColumns(columns));
    } catch (reason) {
      onError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="popover-wrap" ref={wrap}>
      <button ref={trigger} aria-expanded={open} className="ghost small" onClick={() => setOpen((value) => !value)}>
        <Icon name="columns" />显示列
      </button>
      {open && (
        <div className="popover">
          <strong>显示列</strong>
          <div className="column-list">
            {board.columns.map((column) => (
              <label key={column} className="check-row">
                <input
                  type="checkbox"
                  checked={column === "name" || visible.has(column)}
                  disabled={column === "name" || busy}
                  onChange={(event) => {
                    const next = new Set(visible);
                    if (event.target.checked) next.add(column);
                    else next.delete(column);
                    void save([...next]);
                  }}
                />
                <span>{COLUMN_TITLES[column] ?? column}</span>
              </label>
            ))}
          </div>
          <button className="link" disabled={busy || visible.size === board.columns.length} onClick={() => void save(board.columns)}>
            显示全部列
          </button>
        </div>
      )}
    </div>
  );
}

function Cell({ row, column }: { row: FundRow; column: string }) {
  switch (column) {
    case "name":
      return (
        <div className="fund-name">
          <strong title={row.name}>{row.name}</strong>
        </div>
      );
    case "code":
      return <span className="code">{row.code}</span>;
    case "estimateRate":
      {
        const superseded = row.estimateRate != null
          && row.navDay === chinaTodayText()
          && !row.estimateFresh;
        return (
          <span
            className={`num ${tone(row.estimateRate)}${superseded ? " estimate-superseded" : ""}`}
            title={superseded ? "今日官方净值已公布，估算已失效，仅作历史参考" : undefined}
          >
            {formatPercent(row.estimateRate)}
            {superseded && <i className="cell-flag" aria-hidden="true">!</i>}
          </span>
        );
      }
    case "dayProfit": {
      const excluded = row.dayProfit == null && Boolean(row.exclusion);
      return (
        <span
          className={`num ${tone(row.dayProfit)}`}
          title={excluded ? `未计入当日收益：${row.exclusion}` : row.dayProfitDay ? `${row.dayProfitDay} 收益` : undefined}
          aria-label={excluded ? `未计入当日收益：${row.exclusion}` : undefined}
        >
          {formatYuan(row.dayProfit, true)}
          {excluded && <i className="cell-flag" aria-hidden="true">?</i>}
        </span>
      );
    }
    case "value":
      return <span className="num">{formatYuan(row.value)}</span>;
    case "profit":
      return <span className={`num ${tone(row.profit)}`}>{formatYuan(row.profit, true)}</span>;
    case "profitRate":
      return <ChangeText value={row.profitRate} />;
    case "estimateTime":
      return (
        <span
          className="muted num"
          title={row.estimateMarketDay && row.estimateTime
            ? `${row.estimateMarketDay} ${row.estimateTime}${row.estimateBaseDay ? ` · 基准净值 ${row.estimateBaseDay}` : ""}`
            : undefined}
        >
          {estimateClock(row)}
        </span>
      );
    case "nav":
      return <span className="num">{row.nav != null ? row.nav.toFixed(4) : "—"}</span>;
    case "navDate":
      return <span className="muted num">{row.navDay?.slice(5) ?? "—"}</span>;
    case "navRate":
      return <ChangeText value={row.navRate} />;
    case "estimate":
      return <span className="num">{row.estimateValue != null ? row.estimateValue.toFixed(4) : "—"}</span>;
  }
}

function ObservationCell({ row, group }: { row: FundRow; group: "macd" | "red" }) {
  const title = row.observationDay
    ? `观察数据更新至 ${row.observationDay}`
    : "观察数据暂未生成";
  if (group === "macd") {
    if (row.macdScore == null) {
      return <span className="observation-missing" title={title}>未计算</span>;
    }
    return (
      <span className="observation-cell" title={title}>
        <strong>{row.macdScore.toFixed(1)}</strong>
        <em>{row.macdGrade ?? "—"} · {row.macdRecommendation ?? "—"}</em>
      </span>
    );
  }
  if (row.redTotal == null) {
    return <span className="observation-missing" title={title}>未计算</span>;
  }
  return (
    <span className="observation-cell" title={title}>
      <strong>{formatSigned(row.redTotal, 0)}</strong>
      <em>{row.redLevel ?? "—"}</em>
    </span>
  );
}

function FundTable({
  board,
  rows,
  query,
  onQuery,
  sort,
  onSort,
  onChooseSort,
  onSelect,
  onChanged,
  onError,
  group,
  emptyState,
  onRemoveFund,
  onSetGroups,
  onTemperature
}: {
  board: BoardView;
  rows: FundRow[];
  query: string;
  onQuery: (query: string) => void;
  sort: FundSort | null;
  onSort: (key: SortKey) => void;
  onChooseSort: (key: SortKey | null) => void;
  onSelect: (code: string) => void;
  onChanged: (view: BoardView) => void;
  onError: (message: string) => void;
  group: "macd" | "red" | null;
  emptyState?: ReactNode;
  onRemoveFund: (row: FundRow) => void;
  onSetGroups: (row: FundRow, groups: FundGroup[]) => void;
  onTemperature?: (code: string) => void;
}) {
  const columns = board.visibleColumns;
  const [dragColumn, setDragColumn] = useState<string | null>(null);
  const [dragCode, setDragCode] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<{ code: string; after: boolean } | null>(null);
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; row: FundRow } | null>(null);
  const contextMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    window.addEventListener("pointerdown", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("blur", close);
    };
  }, [contextMenu]);

  useLayoutEffect(() => {
    if (!contextMenu || !contextMenuRef.current) return;
    const rect = contextMenuRef.current.getBoundingClientRect();
    const x = Math.max(8, Math.min(contextMenu.x, window.innerWidth - rect.width - 8));
    const y = Math.max(8, Math.min(contextMenu.y, window.innerHeight - rect.height - 8));
    if (x !== contextMenu.x || y !== contextMenu.y) {
      setContextMenu({ ...contextMenu, x, y });
    } else {
      contextMenuRef.current.querySelector("button")?.focus();
    }
  }, [contextMenu]);

  const reorder = async (target: string) => {
    if (!dragColumn || dragColumn === target) return;
    const next = columns.filter((column) => column !== dragColumn);
    next.splice(next.indexOf(target), 0, dragColumn);
    setDragColumn(null);
    onChanged(await api.reorderColumns(next));
  };

  const move = async (target: string) => {
    if (!dragCode || !dropTarget || dragCode === target) return;
    const code = dragCode;
    const after = dropTarget.after;
    setDragCode(null);
    setDropTarget(null);
    onChanged(await api.moveFund(code, target, after, rows.map((row) => row.code)));
  };

  const toggleGroup = (row: FundRow, group: FundGroup) => {
    const groups = row.groups.filter((item): item is FundGroup => item === "macd" || item === "red");
    onSetGroups(row, groups.includes(group) ? groups.filter((item) => item !== group) : [...groups, group]);
  };

  return (
    <section className="panel table-panel">
      <div className="table-toolbar">
        <div className="table-title">
          <strong>基金列表</strong>
          <span className="pill">{rows.length}</span>
          <label className="table-search">
            <Icon name="search" />
            <input id="fund-search" type="search" aria-label="查找名称或代码" placeholder="查找名称或代码"
              value={query} onChange={(event) => onQuery(event.target.value)} />
          </label>
        </div>
        <div className="section-actions">
          <ColumnPicker board={board} onChange={onChanged} onError={onError} />
          <select
            aria-label="基金排序"
            className="select small"
            value={sort?.key ?? ""}
            onChange={(event) => onChooseSort((event.target.value || null) as SortKey | null)}
          >
            <option value="">添加顺序</option>
            {SORTABLE.map((item) => (
              <option key={item.key} value={item.key}>{item.label}</option>
            ))}
          </select>
        </div>
      </div>
      <div className="table-scroll">
        <table className={`fund-table ${sort ? "sorted" : ""}`}>
          <thead>
            <tr>
              <th className="drag-col" />
              {columns.map((column) => (
                <th
                  key={column}
                  draggable
                  className={["name", "code"].includes(column) ? "left" : "right"}
                  title={SORTABLE.some((item) => item.key === column) ? "点击排序，再次点击切换方向" : undefined}
                  onDragStart={() => setDragColumn(column)}
                  onDragOver={(event) => event.preventDefault()}
                  onDrop={() => void reorder(column).catch((reason) => onError(formatError(reason)))}
                  onClick={() => {
                    const sortable = SORTABLE.find((item) => item.key === column);
                    if (sortable) onSort(sortable.key);
                  }}
                >
                  {COLUMN_TITLES[column] ?? column}
                  {sort?.key === column && <i>{sort.direction > 0 ? "↑" : "↓"}</i>}
                </th>
              ))}
              {group && (
                <th className="observation-col">
                  {group === "macd" ? "MACD 适配" : "红利估值"}
                </th>
              )}
              <th className="disclosure-col" />
            </tr>
          </thead>
          <tbody>
            {rows.map((row, index) => (
              <tr
                key={row.code}
                className={[
                  index % 2 ? "alternate" : "",
                  dragCode === row.code ? "dragging" : "",
                  dropTarget?.code === row.code ? (dropTarget.after ? "drop-after" : "drop-before") : ""
                ].join(" ")}
                draggable={!sort}
                onDragStart={() => setDragCode(row.code)}
                onDragOver={(event) => {
                  if (!dragCode || sort) return;
                  event.preventDefault();
                  const rect = event.currentTarget.getBoundingClientRect();
                  setDropTarget({ code: row.code, after: event.clientY > rect.top + rect.height / 2 });
                }}
                onDrop={(event) => {
                  event.preventDefault();
                  void move(row.code).catch((reason) => onError(formatError(reason)));
                }}
                onDragEnd={() => {
                  setDragCode(null);
                  setDropTarget(null);
                }}
                onContextMenu={(event) => {
                  event.preventDefault();
                  setContextMenu({ x: event.clientX, y: event.clientY, row });
                }}
                onClick={() => onSelect(row.code)}
              >
                <td className="drag-col">
                  {!sort && <span className="drag-handle" title="拖动调整顺序">≡</span>}
                </td>
                {columns.map((column) => (
                  <td key={column} className={["name", "code"].includes(column) ? "left" : "right"}>
                    <Cell row={row} column={column} />
                  </td>
                ))}
                {group && (
                  <td className="observation-col">
                    <ObservationCell row={row} group={group} />
                  </td>
                )}
                <td className="disclosure-col">
                  <button className="row-action" aria-label={`查看 ${row.name} 详情`} onClick={(event) => {
                    event.stopPropagation();
                    onSelect(row.code);
                  }}>›</button>
                  <button id={`row-actions-${row.code}`} className="row-action" aria-label={`${row.name} 的更多操作`} aria-expanded={contextMenu?.row.code === row.code} onClick={(event) => {
                    event.stopPropagation();
                    if (contextMenu?.row.code === row.code) {
                      setContextMenu(null);
                      return;
                    }
                    const rect = event.currentTarget.getBoundingClientRect();
                    setContextMenu({ x: rect.left, y: rect.bottom, row });
                  }}>⋯</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {rows.length === 0 && (emptyState ?? <div className="empty">没有符合条件的基金</div>)}
      </div>
      {contextMenu && (
        <div
          className="row-context-menu"
          role="menu"
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              setContextMenu(null);
              document.getElementById(`row-actions-${contextMenu.row.code}`)?.focus();
            }
          }}
          ref={contextMenuRef}
          style={{ left: contextMenu.x, top: contextMenu.y }}
          onPointerDown={(event) => event.stopPropagation()}
        >
          <button role="menuitem" onClick={() => {
            onSelect(contextMenu.row.code);
            setContextMenu(null);
          }}>查看基金详情</button>
          {onTemperature && (
            <button role="menuitem" onClick={() => {
              onTemperature(contextMenu.row.code);
              setContextMenu(null);
            }}>生成温度卡</button>
          )}
          <div className="context-menu-separator" role="separator" />
          <p className="context-menu-label">分组</p>
          {FUND_GROUPS.map((item) => {
            const member = contextMenu.row.groups.includes(item.id);
            return (
              <button
                key={item.id}
                role="menuitemcheckbox"
                aria-checked={member}
                className={member ? "checked" : ""}
                title={member ? `点击移出${item.label}` : `点击加入${item.label}`}
                onClick={() => {
                  toggleGroup(contextMenu.row, item.id);
                  setContextMenu(null);
                  document.getElementById(`row-actions-${contextMenu.row.code}`)?.focus();
                }}
              >
                <span>{item.label}</span>
                <span className="context-menu-check">{member ? "✓" : ""}</span>
              </button>
            );
          })}
          <div className="context-menu-separator" role="separator" />
          {group ? (
            <button className="danger-text" onClick={() => {
              toggleGroup(contextMenu.row, group);
              setContextMenu(null);
            }}>
              移出{group === "macd" ? "MACD 观察" : "红利观察"}
            </button>
          ) : (
            <button className="danger-text" onClick={() => {
              onRemoveFund(contextMenu.row);
              setContextMenu(null);
            }}>移除基金</button>
          )}
        </div>
      )}
    </section>
  );
}

type RedZoneFilter = "all" | "missing" | (typeof RED_BUCKETS)[number];

function redZoneTone(level?: string) {
  if (level === "加仓区") return "low";
  if (level === "定投区") return "cool";
  if (level === "持有区") return "neutral";
  if (level === "观察区") return "warm";
  if (level === "减仓区") return "high";
  return "neutral";
}

function redFundFact(row: FundRow, column: string) {
  switch (column) {
    case "value":
      return { label: COLUMN_TITLES[column], value: formatYuan(row.value), trend: "" };
    case "profit":
      return { label: COLUMN_TITLES[column], value: formatYuan(row.profit, true), trend: tone(row.profit) };
    case "estimateRate": {
      const superseded = row.estimateRate != null
        && row.navDay === chinaTodayText()
        && !row.estimateFresh;
      return {
        label: COLUMN_TITLES[column],
        value: `${formatPercent(row.estimateRate)}${superseded ? " !" : ""}`,
        trend: tone(row.estimateRate),
        title: superseded ? "今日官方净值已公布，估算已失效，仅作历史参考" : undefined
      };
    }
    case "dayProfit":
      return {
        label: COLUMN_TITLES[column],
        value: formatYuan(row.dayProfit, true),
        trend: tone(row.dayProfit),
        title: row.dayProfit == null && row.exclusion
          ? `未计入当日收益：${row.exclusion}`
          : row.dayProfitDay ? `${row.dayProfitDay} 收益` : undefined
      };
    case "profitRate":
      return { label: COLUMN_TITLES[column], value: formatPercent(row.profitRate), trend: tone(row.profitRate) };
    case "nav":
      return { label: COLUMN_TITLES[column], value: row.nav == null ? "—" : row.nav.toFixed(4), trend: "" };
    case "navRate":
      return { label: COLUMN_TITLES[column], value: formatPercent(row.navRate), trend: tone(row.navRate) };
    default:
      return null;
  }
}

export function RedFundsPanel({
  board,
  rows,
  query,
  onQuery,
  sort,
  onChooseSort,
  onSelect,
  onChanged,
  onError,
  emptyState,
  onTemperature,
  onRemoveFund,
  onSetGroups,
  onChooseIndex
}: {
  board: BoardView;
  rows: FundRow[];
  query: string;
  onQuery: (query: string) => void;
  sort: FundSort | null;
  onChooseSort: (key: SortKey | null) => void;
  onSelect: (code: string) => void;
  onChanged: (view: BoardView) => void;
  onError: (message: string) => void;
  emptyState?: ReactNode;
  onTemperature?: (code: string) => void;
  onRemoveFund: (row: FundRow) => void;
  onSetGroups: (row: FundRow, groups: FundGroup[]) => void;
  onChooseIndex: (code: string) => void;
}) {
  const [zoneFilter, setZoneFilter] = useState<RedZoneFilter>("all");
  const [dragCode, setDragCode] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<{ code: string; after: boolean } | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    row: FundRow;
    trigger: string;
  } | null>(null);
  const contextMenuRef = useRef<HTMLDivElement>(null);

  const groupRows = useMemo(
    () => board.rows.filter((row) => row.groups.includes("red")),
    [board.rows]
  );
  const holdingRows = groupRows.filter((row) => (row.shares ?? 0) > 0);
  const sum = (key: "value" | "profit") => {
    const values = holdingRows
      .map((row) => row[key])
      .filter((value): value is number => value != null && Number.isFinite(value));
    return values.length ? values.reduce((total, value) => total + value, 0) : undefined;
  };
  const counts = useMemo(() => {
    const result: Record<RedZoneFilter, number> = {
      all: groupRows.length,
      "加仓区": 0,
      "定投区": 0,
      "持有区": 0,
      "观察区": 0,
      "减仓区": 0,
      missing: 0
    };
    groupRows.forEach((row) => {
      if (row.redTotal == null || !row.redLevel) result.missing += 1;
      else if (RED_BUCKETS.includes(row.redLevel as (typeof RED_BUCKETS)[number])) {
        result[row.redLevel as (typeof RED_BUCKETS)[number]] += 1;
      } else result.missing += 1;
    });
    return result;
  }, [groupRows]);
  const filters: { id: RedZoneFilter; label: string }[] = [
    { id: "all", label: "全部" },
    ...RED_BUCKETS.map((label) => ({ id: label as RedZoneFilter, label: label.replace(/区$/, "") })),
    ...(counts.missing > 0 ? [{ id: "missing" as RedZoneFilter, label: "未计算" }] : [])
  ];
  const visibleRows = zoneFilter === "all"
    ? rows
    : rows.filter((row) => zoneFilter === "missing"
      ? row.redTotal == null || !row.redLevel
      : row.redLevel === zoneFilter);

  const preferredColumns = ["value", "profit", "estimateRate", "dayProfit", "profitRate", "navRate", "nav"]
    .filter((column, position, all) => all.indexOf(column) === position)
    .filter((column) => board.visibleColumns.includes(column))
    .slice(0, 4);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    window.addEventListener("pointerdown", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("blur", close);
    };
  }, [contextMenu]);

  useLayoutEffect(() => {
    if (!contextMenu || !contextMenuRef.current) return;
    const rect = contextMenuRef.current.getBoundingClientRect();
    const x = Math.max(8, Math.min(contextMenu.x, window.innerWidth - rect.width - 8));
    const y = Math.max(8, Math.min(contextMenu.y, window.innerHeight - rect.height - 8));
    if (x !== contextMenu.x || y !== contextMenu.y) {
      setContextMenu({ ...contextMenu, x, y });
    } else {
      contextMenuRef.current.querySelector("button")?.focus();
    }
  }, [contextMenu]);

  const move = async (target: string) => {
    if (!dragCode || !dropTarget || dragCode === target) return;
    const code = dragCode;
    const after = dropTarget.after;
    setDragCode(null);
    setDropTarget(null);
    try {
      onChanged(await api.moveFund(code, target, after, rows.map((row) => row.code)));
    } catch (reason) {
      onError(formatError(reason));
    }
  };

  const toggleGroup = (row: FundRow, group: FundGroup) => {
    const groups = row.groups.filter((item): item is FundGroup => item === "macd" || item === "red");
    onSetGroups(
      row,
      groups.includes(group) ? groups.filter((item) => item !== group) : [...groups, group]
    );
  };

  const closeMenu = (row: FundRow) => {
    setContextMenu(null);
    document.getElementById(`red-row-actions-${row.code}`)?.focus();
  };

  return (
    <section className="panel red-funds-panel" aria-label="我的红利基金">
      <header className="red-panel-head">
        <div className="red-panel-heading">
          <h2 className="red-panel-title">
            我的红利基金
            <span className="red-panel-count">{groupRows.length}</span>
          </h2>
          <p>持仓、估值分区与对应指数放在同一行</p>
        </div>
        <div className="red-portfolio-totals" aria-label="组内持有汇总">
          <div><span>持有金额</span><strong>{formatYuan(sum("value"))}</strong></div>
          <div>
            <span>持有收益</span>
            <strong className={tone(sum("profit"))}>{formatYuan(sum("profit"), true)}</strong>
          </div>
        </div>
      </header>

      <div className="red-funds-toolbar">
        <div className="red-zone-filters" aria-label="按红利估值分区筛选">
          {filters.map((filter) => (
            <button
              type="button"
              key={filter.id}
              className={`red-zone-filter${zoneFilter === filter.id ? " active" : ""}`}
              aria-pressed={zoneFilter === filter.id}
              onClick={() => setZoneFilter(filter.id)}
            >
              {filter.label} <b>{counts[filter.id]}</b>
            </button>
          ))}
        </div>
        <div className="red-funds-tools">
          <label className="red-fund-search">
            <Icon name="search" />
            <input
              id="fund-search"
              type="search"
              aria-label="查找红利基金名称或代码"
              placeholder="查找"
              value={query}
              onChange={(event) => onQuery(event.target.value)}
            />
          </label>
          <ColumnPicker board={board} onChange={onChanged} onError={onError} />
          <select
            aria-label="红利基金排序"
            className="select small"
            value={sort?.key ?? ""}
            onChange={(event) => onChooseSort((event.target.value || null) as SortKey | null)}
          >
            <option value="">添加顺序</option>
            {SORTABLE.map((item) => (
              <option key={item.key} value={item.key}>{item.label}</option>
            ))}
          </select>
        </div>
      </div>

      <div className="red-fund-list">
        {visibleRows.map((row) => {
          const indexCode = indexForFund(row.name);
          const indexName = indexCode ? RED_INDEX_NAMES[indexCode] ?? indexCode : "";
          const facts = preferredColumns
            .map((column) => redFundFact(row, column))
            .filter((fact): fact is NonNullable<ReturnType<typeof redFundFact>> => fact != null);
          return (
            <article
              key={row.code}
              className={[
                "red-fund-card",
                `tone-${redZoneTone(row.redLevel)}`,
                dragCode === row.code ? "dragging" : "",
                dropTarget?.code === row.code ? (dropTarget.after ? "drop-after" : "drop-before") : ""
              ].filter(Boolean).join(" ")}
              onClick={() => onSelect(row.code)}
              onDragOver={(event) => {
                if (!dragCode || sort || dragCode === row.code) return;
                event.preventDefault();
                const rect = event.currentTarget.getBoundingClientRect();
                setDropTarget({ code: row.code, after: event.clientY > rect.top + rect.height / 2 });
              }}
              onDrop={(event) => {
                event.preventDefault();
                void move(row.code);
              }}
              onDragEnd={() => {
                setDragCode(null);
                setDropTarget(null);
              }}
              onContextMenu={(event) => {
                event.preventDefault();
                setContextMenu({
                  x: event.clientX,
                  y: event.clientY,
                  row,
                  trigger: `red-row-actions-${row.code}`
                });
              }}
            >
              <div className="red-fund-row-head">
                {!sort && (
                  <span
                    className="red-fund-drag"
                    draggable
                    title="拖动调整顺序"
                    aria-hidden="true"
                    onClick={(event) => event.stopPropagation()}
                    onDragStart={() => setDragCode(row.code)}
                  >⋮⋮</span>
                )}
                <strong className="red-fund-row-name" title={row.name}>{row.name}</strong>
                <span className="red-fund-row-meta">{row.code} · {row.kind}</span>
                <span className={`red-fund-zone tone-${redZoneTone(row.redLevel)}`}>
                  {row.redLevel ?? "未计算"}
                  {row.redTotal != null && <b>{formatSigned(row.redTotal, 0)}</b>}
                </span>
                <div className="red-fund-actions">
                  <button
                    type="button"
                    className="red-fund-view"
                    onClick={(event) => {
                      event.stopPropagation();
                      onSelect(row.code);
                    }}
                  >查看详情</button>
                  <button
                    type="button"
                    id={`red-row-actions-${row.code}`}
                    className="red-fund-more"
                    aria-label={`${row.name} 的更多操作`}
                    aria-expanded={contextMenu?.row.code === row.code}
                    onClick={(event) => {
                      event.stopPropagation();
                      if (contextMenu?.row.code === row.code) {
                        setContextMenu(null);
                        return;
                      }
                      const rect = event.currentTarget.getBoundingClientRect();
                      setContextMenu({
                        x: rect.left,
                        y: rect.bottom,
                        row,
                        trigger: event.currentTarget.id
                      });
                    }}
                  >⋯</button>
                </div>
              </div>

              {(facts.length > 0 || indexCode) && (
                <div className="red-fund-row-body">
                  {facts.length > 0 && (
                    <div className="red-fund-row-facts">
                      {facts.map((fact) => (
                        <div className="red-fund-row-fact" key={fact.label} title={fact.title}>
                          <span>{fact.label}</span>
                          <strong className={fact.trend}>{fact.value}</strong>
                        </div>
                      ))}
                    </div>
                  )}
                  {indexCode && (
                    <button
                      type="button"
                      className="red-fund-index-link"
                      onClick={(event) => {
                        event.stopPropagation();
                        onChooseIndex(indexCode);
                      }}
                    >
                      对应指数 {indexName} <i>→</i>
                    </button>
                  )}
                </div>
              )}
            </article>
          );
        })}
        {visibleRows.length === 0 && rows.length > 0 && (
          <div className="red-fund-filter-empty">
            <span>这个分区暂时没有基金</span>
            <button type="button" className="link" onClick={() => setZoneFilter("all")}>查看全部</button>
          </div>
        )}
        {rows.length === 0 && (emptyState ?? <div className="empty">没有符合条件的基金</div>)}
      </div>

      {contextMenu && (
        <div
          className="row-context-menu"
          role="menu"
          ref={contextMenuRef}
          style={{ left: contextMenu.x, top: contextMenu.y }}
          onPointerDown={(event) => event.stopPropagation()}
          onKeyDown={(event) => {
            if (event.key === "Escape") closeMenu(contextMenu.row);
          }}
        >
          <button role="menuitem" onClick={() => {
            onSelect(contextMenu.row.code);
            setContextMenu(null);
          }}>查看基金详情</button>
          {onTemperature && (
            <button role="menuitem" onClick={() => {
              onTemperature(contextMenu.row.code);
              setContextMenu(null);
            }}>生成温度卡</button>
          )}
          <div className="context-menu-separator" role="separator" />
          <p className="context-menu-label">分组</p>
          {FUND_GROUPS.map((item) => {
            const member = contextMenu.row.groups.includes(item.id);
            return (
              <button
                key={item.id}
                role="menuitemcheckbox"
                aria-checked={member}
                className={member ? "checked" : ""}
                title={member ? `点击移出${item.label}` : `点击加入${item.label}`}
                onClick={() => {
                  toggleGroup(contextMenu.row, item.id);
                  closeMenu(contextMenu.row);
                }}
              >
                <span>{item.label}</span>
                <span className="context-menu-check">{member ? "✓" : ""}</span>
              </button>
            );
          })}
          <div className="context-menu-separator" role="separator" />
          <button className="danger-text" onClick={() => {
            toggleGroup(contextMenu.row, "red");
            closeMenu(contextMenu.row);
          }}>移出红利观察</button>
          {contextMenu.row.groups.filter((item) => item === "macd" || item === "red").length === 0 && (
            <button className="danger-text" onClick={() => {
              onRemoveFund(contextMenu.row);
              setContextMenu(null);
            }}>移除自选</button>
          )}
        </div>
      )}
    </section>
  );
}

const SETTINGS_TABS: {
  id: "appearance" | "refresh" | "menuBar" | "transfer" | "community" | "support" | "update" | "about" | "disclaimer";
  label: string;
  hint: string;
  icon: keyof typeof ICONS;
}[] = [
  { id: "appearance", label: "外观主题", hint: "界面配色", icon: "theme" },
  { id: "refresh", label: "刷新间隔", hint: "自动检查", icon: "timer" },
  { id: "menuBar", label: "菜单栏", hint: "上证与收益", icon: "menuBar" },
  { id: "transfer", label: "导入导出持仓", hint: "导入、备份与云同步", icon: "transfer" },
  { id: "community", label: "加入社群", hint: "微信群与 QQ 群", icon: "chat" },
  { id: "support", label: "支持开发", hint: "赞赏与鼓励", icon: "heart" },
  { id: "about", label: "关于", hint: "移动端与项目链接", icon: "info" },
  { id: "update", label: "版本与存储", hint: "更新与清理", icon: "refresh" },
  { id: "disclaimer", label: "免责声明", hint: "使用风险", icon: "shield" }
];

type SettingsTab = (typeof SETTINGS_TABS)[number]["id"];

const COMMUNITY_CHANNELS = {
  wechat: {
    label: "微信",
    title: "扫码添加好友",
    account: "jzq301",
    accountLabel: "微信号",
    qr: communityWechatQr,
    hint: "通过好友后邀请进群"
  },
  qq: {
    label: "QQ 群",
    title: "扫码加入交流群",
    account: "1136019309",
    accountLabel: "群号",
    qr: communityQqQr,
    hint: "扫码后可直接加入"
  }
};

function CommunitySettings() {
  const remoteQr = useCommunityQr();
  const groupQr = remoteQr.imageUrl;
  const wechat = groupQr
    ? {
        label: "微信群",
        title: "扫码加入微信群",
        account: "jzq301",
        accountLabel: "微信号",
        qr: groupQr,
        hint: `群二维码有效期至 ${formatCommunityQrExpiry(remoteQr.expiresAt)}，过期可加微信号拉群`
      }
    : COMMUNITY_CHANNELS.wechat;
  const channels = { wechat, qq: COMMUNITY_CHANNELS.qq };
  return (
    <section className="settings-card settings-community">
      <h3><span className="settings-icon"><Icon name="chat" /></span>加入社群</h3>
      <p>欢迎交流使用体验、反馈问题和提出功能建议。</p>
      <div className="community-qr-grid">
        {(Object.keys(channels) as (keyof typeof channels)[]).map((id) => (
          <CommunityContact id={id} channel={channels[id]} key={id} />
        ))}
      </div>
      <p className="community-search-note">
        也可以在微信「添加朋友」中搜索微信号，或在 QQ「找群」中搜索群号。
      </p>
    </section>
  );
}

function CommunityContact({
  id,
  channel
}: {
  id: keyof typeof COMMUNITY_CHANNELS;
  channel: (typeof COMMUNITY_CHANNELS)[keyof typeof COMMUNITY_CHANNELS];
}) {
  const [copyMessage, setCopyMessage] = useState("");
  const [copying, setCopying] = useState(false);

  async function copyAccount() {
    setCopying(true);
    setCopyMessage("");
    try {
      await navigator.clipboard.writeText(channel.account);
      setCopyMessage("已复制到剪贴板");
    } catch {
      setCopyMessage(`复制失败，请手动搜索${channel.accountLabel}。`);
    } finally {
      setCopying(false);
    }
  }

  return (
    <figure className={`community-qr-card ${id}`}>
      <figcaption>
        <span className={`community-badge ${id}`}>{channel.label}</span>
        <strong>{channel.title}</strong>
      </figcaption>
      <div className="community-qr-frame">
        <img src={channel.qr} width={164} height={164} alt={`${channel.label}二维码`} />
      </div>
      <div className="community-account">
        <span>
          <small>{channel.accountLabel}</small>
          <strong>{channel.account}</strong>
        </span>
        <button
          className="ghost community-copy-button"
          type="button"
          disabled={copying}
          aria-label={`复制${channel.accountLabel}`}
          onClick={() => void copyAccount()}
        >
          {copying ? "复制中…" : "复制"}
        </button>
      </div>
      <p className={`community-copy-status${copyMessage ? " copied" : ""}`} role="status">
        {copyMessage || channel.hint}
      </p>
    </figure>
  );
}

function SettingsDialog({
  board,
  initialTab,
  updater,
  onChange,
  onClose
}: {
  board: BoardView;
  initialTab: SettingsTab;
  updater: ReturnType<typeof useAppUpdater>;
  onChange: (view: BoardView) => void;
  onClose: () => void;
}) {
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [draggingMenuItem, setDraggingMenuItem] = useState<MenuBarItem | null>(null);
  const importHeadingRef = useRef<HTMLHeadingElement>(null);
  const aboutTabRef = useRef<HTMLButtonElement>(null);
  const updateTabRef = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    if (initialTab === "transfer") importHeadingRef.current?.focus();
    if (initialTab === "about") aboutTabRef.current?.focus();
    if (initialTab === "update") updateTabRef.current?.focus();
  }, [initialTab]);
  const save = async (theme: string, interval: number) => {
    setSaving(true);
    try {
      const view = await api.saveSettings(theme, interval);
      onChange(view);
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setSaving(false);
    }
  };
  const saveMenuBar = async (visible: boolean, items: MenuBarItem[]) => {
    setSaving(true);
    try {
      const view = await api.saveMenuBar(visible, items);
      onChange(view);
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setSaving(false);
    }
  };
  const toggleMenuItem = (item: MenuBarItem) => {
    const current = board.settings.menuBarItems;
    const next = current.includes(item)
      ? current.filter((value) => value !== item)
      : [...current, item];
    void saveMenuBar(board.settings.menuBarVisible, next);
  };
  const moveMenuItem = (item: MenuBarItem, offset: -1 | 1) => {
    const current = [...board.settings.menuBarItems];
    const index = current.indexOf(item);
    const target = index + offset;
    if (index < 0 || target < 0 || target >= current.length) return;
    [current[index], current[target]] = [current[target], current[index]];
    void saveMenuBar(board.settings.menuBarVisible, current);
  };
  const reorderMenuItem = (source: MenuBarItem, target: MenuBarItem) => {
    const current = [...board.settings.menuBarItems];
    const from = current.indexOf(source);
    const to = current.indexOf(target);
    if (from < 0 || to < 0 || from === to) return;
    current.splice(from, 1);
    current.splice(to, 0, source);
    void saveMenuBar(board.settings.menuBarVisible, current);
  };
  return (
    <Modal className="settings-modal" title="设置" onClose={onClose}>
      <div className="settings-split">
        <nav className="settings-nav" aria-label="设置分类">
          {SETTINGS_TABS.map((item) => (
            <button
              key={item.id}
              type="button"
              ref={item.id === "about" ? aboutTabRef : item.id === "update" ? updateTabRef : undefined}
              className={tab === item.id ? "active" : ""}
              aria-current={tab === item.id ? "page" : undefined}
              onClick={() => {
                setTab(item.id);
                setError("");
              }}
            >
              <span className="settings-nav-icon"><Icon name={item.icon} /></span>
              <span className="settings-nav-text">
                <strong>{item.label}</strong>
                <small>{item.hint}</small>
              </span>
            </button>
          ))}
        </nav>
        <div className="settings-pane">
          <div className="settings-pane-body">
            {tab === "appearance" && (
              <section className="settings-card">
                <h3><span className="settings-icon"><Icon name="theme" /></span>外观主题</h3>
                <p>手动切换白色或黑色界面；跟随系统会随 macOS 外观自动变化。</p>
                <div className="segmented settings-segmented">
                  {[
                    ["system", "跟随系统"],
                    ["light", "白色"],
                    ["dark", "黑色"]
                  ].map(([value, label]) => (
                    <button
                      key={value}
                      className={board.settings.theme === value ? "active" : ""}
                      disabled={saving}
                      onClick={() => void save(value, board.settings.refreshInterval)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </section>
            )}
            {tab === "refresh" && (
              <>
                <section className="settings-card">
                  <h3><span className="settings-icon"><Icon name="timer" /></span>自动刷新间隔</h3>
                  <p>
                    按所选间隔自动检查自选基金及市场指数。盘中估算会按此周期请求，最新净值仍沿用原有缓存周期，
                    避免重复下载历史数据。
                  </p>
                  <div className="segmented settings-segmented">
                    {[5, 10, 30, 60].map((interval) => (
                      <button
                        key={interval}
                        className={board.settings.refreshInterval === interval ? "active" : ""}
                        disabled={saving}
                        onClick={() => void save(board.settings.theme, interval)}
                      >
                        {interval} 秒
                      </button>
                    ))}
                  </div>
                  <div className="settings-current">
                    <span><b>✓</b> 当前每 {board.settings.refreshInterval} 秒自动检查</span>
                    <em>默认 10 秒</em>
                  </div>
                </section>
                <section className="settings-rows">
                  <div><strong>盘中估算</strong><span>每 {board.settings.refreshInterval} 秒检查，交易时段内生效</span></div>
                  <div><strong>最新净值</strong><span>继续使用现有缓存周期，手动刷新可立即检查</span></div>
                  <div><strong>请求保护</strong><span>刷新进行中不会重复发起，失败后会自动退避重试</span></div>
                </section>
              </>
            )}
            {tab === "menuBar" && (
              <section className="settings-card">
                <h3><span className="settings-icon"><Icon name="menuBar" /></span>菜单栏信息</h3>
                <p>
                  macOS 菜单栏显示上证行情和当日持仓收益；Windows 显示在托盘提示中。
                  关闭主窗口不会退出应用，可从菜单栏、托盘或 Dock 重新打开；关闭后菜单栏不再显示该入口，应用图标仍保留在 Dock。
                </p>
                <label className="settings-toggle">
                  <span>
                    <strong>显示菜单栏信息</strong>
                    <small>关闭后不再显示上证点数、涨跌点数、涨跌幅和持仓收益</small>
                  </span>
                  <input
                    type="checkbox"
                    checked={board.settings.menuBarVisible}
                    disabled={saving}
                    onChange={(event) =>
                      void saveMenuBar(event.target.checked, board.settings.menuBarItems)}
                  />
                </label>
                <fieldset
                  className="settings-options"
                  disabled={saving || !board.settings.menuBarVisible}
                >
                  <legend>显示内容</legend>
                  <p className="settings-options-hint">勾选后按列表顺序显示；可拖动项目或使用箭头调整顺序。</p>
                  {(() => {
                    const options = [
                      ["points", "上证点数", "当前上证指数点位，如 3555.27"],
                      ["rate", "涨跌幅", "相对昨收的涨跌幅，如 +1.57%"],
                      ["change", "涨跌点数", "相对昨收的涨跌点数，如 +12.34"],
                      ["dayProfit", "当日持仓收益", "全部持仓的当日收益，前面加 ¥，如 ¥+123.45"]
                    ] as [MenuBarItem, string, string][];
                    const selected = board.settings.menuBarItems
                      .map((value) => options.find(([option]) => option === value))
                      .filter((option): option is [MenuBarItem, string, string] => Boolean(option));
                    const unselected = options.filter(
                      ([value]) => !board.settings.menuBarItems.includes(value)
                    );
                    return [...selected, ...unselected].map(([value, label, hint]) => {
                      const checked = board.settings.menuBarItems.includes(value);
                      const index = board.settings.menuBarItems.indexOf(value);
                      return (
                        <div
                          className={`settings-option menu-bar-option${checked ? " selected" : ""}${draggingMenuItem === value ? " dragging" : ""}`}
                          key={value}
                          draggable={checked && !saving}
                          onDragStart={(event) => {
                            if (!checked) {
                              event.preventDefault();
                              return;
                            }
                            setDraggingMenuItem(value);
                            event.dataTransfer.effectAllowed = "move";
                          }}
                          onDragOver={(event) => {
                            if (checked && draggingMenuItem && draggingMenuItem !== value) {
                              event.preventDefault();
                              event.dataTransfer.dropEffect = "move";
                            }
                          }}
                          onDrop={(event) => {
                            event.preventDefault();
                            if (draggingMenuItem && draggingMenuItem !== value) {
                              reorderMenuItem(draggingMenuItem, value);
                            }
                            setDraggingMenuItem(null);
                          }}
                          onDragEnd={() => setDraggingMenuItem(null)}
                        >
                          <span className="menu-bar-drag" title={checked ? "拖动排序" : undefined} aria-hidden="true">
                            {checked ? "≡" : ""}
                          </span>
                          <label className="menu-bar-option-main">
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => toggleMenuItem(value)}
                            />
                            <span>
                              <strong>{label}</strong>
                              <small>{hint}</small>
                            </span>
                          </label>
                          {checked && (
                            <span className="menu-bar-order">
                              <button
                                type="button"
                                className="icon"
                                aria-label={`上移${label}`}
                                title={`上移${label}`}
                                disabled={saving || index === 0}
                                onClick={() => moveMenuItem(value, -1)}
                              >↑</button>
                              <button
                                type="button"
                                className="icon"
                                aria-label={`下移${label}`}
                                title={`下移${label}`}
                                disabled={saving || index === board.settings.menuBarItems.length - 1}
                                onClick={() => moveMenuItem(value, 1)}
                              >↓</button>
                            </span>
                          )}
                        </div>
                      );
                    });
                  })()}
                </fieldset>
              </section>
            )}
            {tab === "community" && <CommunitySettings />}
            {tab === "transfer" && (
              <HoldingsDataImport board={board} onChange={onChange} importHeadingRef={importHeadingRef}
                icon={<Icon name="transfer" />} syncIcon={<Icon name="cloud" />}
                onOpenCommunity={() => setTab("community")} />
            )}
            {tab === "support" && (
              <section className="settings-card settings-support">
                <h3><span className="settings-icon"><Icon name="heart" /></span>支持开发</h3>
                <p>
                  基金看板由个人利用业余时间开发和维护，所有功能免费开放。如果它帮你节省了时间，
                  欢迎扫码请我喝杯咖啡，金额随意。赞赏完全自愿，不解锁任何功能，也不影响后续更新。
                </p>
                <div className="support-qr-grid">
                  <figure className="support-qr-card">
                    <figcaption>
                      <span className="support-pay-badge alipay">支付宝</span>
                      <strong>打开支付宝扫一扫</strong>
                    </figcaption>
                    <img src={alipayQr} alt="支付宝赞赏码" />
                  </figure>
                  <figure className="support-qr-card">
                    <figcaption>
                      <span className="support-pay-badge wechat">微信</span>
                      <strong>打开微信扫一扫</strong>
                    </figcaption>
                    <img src={wechatQr} alt="微信赞赏码" />
                  </figure>
                </div>
                <p className="support-note">
                  二维码仅用于赞赏，不会收集你的支付信息。支付前请确认收款人名称，谨防替换。
                </p>
              </section>
            )}
            {tab === "about" && (
              <>
                <MobileWebCard icon={<Icon name="phone" />} />
                <ProjectLinks />
              </>
            )}
            {tab === "update" && (
              <>
                <UpdatePanel updater={updater} />
                <StorageCleanup icon={<Icon name="storage" />} />
              </>
            )}
            {tab === "disclaimer" && (
              <section className="settings-card settings-disclaimer">
                <h3><span className="settings-icon"><Icon name="shield" /></span>免责声明</h3>
                <p>
                  本软件仅供学习和研究使用，不构成任何投资建议或操作依据。行情、净值、估算等数据均来自第三方公开接口，
                  可能存在延迟、缺失、口径差异或错误。本软件不对数据的准确性、完整性和及时性作出保证，亦不承担因使用
                  这些数据而产生的责任。请以基金公司、交易所等官方披露为准，谨慎参考。
                </p>
                <p>
                  第三方组件与数据来源许可说明见安装目录中的 THIRD_PARTY_NOTICES.md。温度卡视频使用 BSD-2-Clause
                  许可的 OpenH264 在本机编码；H.264 专利许可需按实际分发场景自行评估。
                </p>
              </section>
            )}
            {error && <p className="error">{error}</p>}
          </div>
        </div>
      </div>
    </Modal>
  );
}

export function BoardRefreshButton({ interval, refreshing, onRefresh }: {
  interval: number;
  refreshing: boolean;
  onRefresh: () => Promise<void>;
}) {
  const [remaining, setRemaining] = useState<number | null>();
  useEffect(() => {
    let active = true;
    let timer: number;
    const check = async () => {
      try {
        const seconds = await api.boardRefreshRemaining();
        if (active) setRemaining(seconds);
      } catch {
        if (active) setRemaining(undefined);
      } finally {
        if (active) timer = window.setTimeout(check, 1000);
      }
    };
    void check();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [interval, refreshing]);

  const busy = refreshing || remaining === null;
  const label = busy ? "刷新中…" : remaining === 0 ? "即将刷新" : "刷新";
  const tooltip = busy
    ? "正在刷新行情"
    : remaining === undefined
      ? "刷新行情"
      : remaining === 0
        ? "即将自动刷新，点击可立即刷新"
        : `距下次自动刷新 ${remaining} 秒，点击可立即刷新`;
  return (
    <button
      type="button"
      className="ghost board-refresh"
      disabled={busy}
      title={tooltip}
      aria-label={busy || remaining === undefined || remaining === 0 ? label : `刷新，距下次自动刷新 ${remaining} 秒`}
      onClick={() => void onRefresh()}
    >
      <Icon name="refresh" />
      <span>{label}</span>
      {!busy && remaining !== undefined && remaining > 0 && (
        <span className="board-refresh-countdown" aria-hidden="true">{remaining} 秒</span>
      )}
    </button>
  );
}

export default function App() {
  const updater = useAppUpdater();
  const ownerTools = useOwnerTools();
  useEffect(() => startCloudAutoSyncScheduler(), []);
  const [board, setBoard] = useState<BoardView | null>(null);
  const [booting, setBooting] = useState(true);
  const [bootAttempt, setBootAttempt] = useState(0);
  const [indexRefresh, setIndexRefresh] = useState<IndexRefresh>({ quotes: [], checkedAt: null, failed: false, incomplete: false });
  const [indicesRefreshing, setIndicesRefreshing] = useState(false);
  const [asianIndices, setAsianIndices] = useState(readAsianIndexCache);
  const [asianRefreshing, setAsianRefreshing] = useState(false);
  const [asianIncomplete, setAsianIncomplete] = useState(false);
  const requestingAsian = useRef(false);
  const requestingIndices = useRef(false);
  const [section, setSection] = useState<Section>("all");
  const [returnSection, setReturnSection] = useState<MarketReturnSection>("all");
  const lastLocalSection = useRef<Exclude<Section, "sip">>("all");
  const [sipAccount, setSipAccount] = useState<PcSipAccountIndicator | null>(null);
  const [selectedIndex, setSelectedIndex] = useState<string | null>(null);
  const [indexOpenedFromBoard, setIndexOpenedFromBoard] = useState(false);
  const [detailCode, setDetailCode] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [temperatureDialog, setTemperatureDialog] = useState<{ funds: Pick<FundRow, "code" | "name">[]; initialCode: string } | null>(null);
  const openTemperature = (initialCode = "") => {
    const funds = (board?.rows ?? [])
      .filter((row) => row.groups.includes("red"))
      .map(({ code, name }) => ({ code, name }));
    if (funds.length) setTemperatureDialog((current) => current ?? { funds, initialCode });
  };
  const [settingsTab, setSettingsTab] = useState<SettingsTab | null>(null);
  const [shareOpen, setShareOpen] = useState(false);
  const [guideOpen, setGuideOpen] = useState(false);
  const guideButtonRef = useRef<HTMLButtonElement>(null);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<FundSort | null>(null);
  const [redIndexCode, setRedIndexCode] = useState<string | null | undefined>();
  const [refreshing, setRefreshing] = useState(false);
  const requestingBoard = useRef(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const mainRef = useRef<HTMLElement | null>(null);
  const boardScrollTop = useRef(0);
  const tableScrollTop = useRef(0);
  const tableScrollLeft = useRef(0);
  const indexStripScrollLeft = useRef(0);
  const restoreBoardScroll = useRef(false);

  useEffect(() => {
    if (section !== "sip") lastLocalSection.current = section;
  }, [section]);

  const goLocalWorkspace = useCallback(() => {
    restoreBoardScroll.current = true;
    setDetailCode(null);
    setSection(lastLocalSection.current);
  }, []);

  const rememberBoardScroll = useCallback(() => {
    const main = mainRef.current;
    const table = main?.querySelector<HTMLElement>(".table-scroll");
    boardScrollTop.current = main?.scrollTop ?? 0;
    tableScrollTop.current = table?.scrollTop ?? 0;
    tableScrollLeft.current = table?.scrollLeft ?? 0;
    indexStripScrollLeft.current = main?.querySelector<HTMLElement>(".index-strip")?.scrollLeft ?? 0;
    restoreBoardScroll.current = false;
  }, []);

  const openFundDetail = useCallback((code: string) => {
    rememberBoardScroll();
    setDetailCode(code);
  }, [rememberBoardScroll]);

  const chooseRedIndex = useCallback((code: string) => {
    setRedIndexCode(code);
    if (!window.matchMedia("(max-width: 1180px)").matches) return;
    window.requestAnimationFrame(() => {
      document.getElementById("red-index-workspace")?.scrollIntoView({
        behavior: "smooth",
        block: "start"
      });
    });
  }, []);

  const closeFundDetail = useCallback(() => {
    restoreBoardScroll.current = true;
    setDetailCode(null);
  }, []);

  useLayoutEffect(() => {
    const main = mainRef.current;
    if (!main) return;
    if (detailCode || (section === "market" && indexOpenedFromBoard)) {
      main.scrollTop = 0;
      return;
    }
    if (!restoreBoardScroll.current) return;
    restoreBoardScroll.current = false;
    main.scrollTop = boardScrollTop.current;
    const table = main.querySelector<HTMLElement>(".table-scroll");
    if (table) {
      table.scrollTop = tableScrollTop.current;
      table.scrollLeft = tableScrollLeft.current;
    }
    const strip = main.querySelector<HTMLElement>(".index-strip");
    if (strip) strip.scrollLeft = indexStripScrollLeft.current;
  }, [detailCode, indexOpenedFromBoard, section]);

  const selectMarketIndex = (code: string | null) => {
    setSelectedIndex(code);
    if (code === null) setIndexOpenedFromBoard(false);
  };

  const openShanghaiIndex = useCallback(() => {
    rememberBoardScroll();
    if (section !== "market" && section !== "sip") setReturnSection(section);
    setIndexOpenedFromBoard(true);
    setSelectedIndex("sh000001");
    setSection("market");
  }, [rememberBoardScroll, section]);

  const marketBackTarget = selectedIndex && !indexOpenedFromBoard ? "market" : returnSection;
  const backFromMarket = () => {
    if (marketBackTarget === "market") {
      selectMarketIndex(null);
      return;
    }
    restoreBoardScroll.current = indexOpenedFromBoard;
    selectMarketIndex(null);
    setSection(marketBackTarget);
  };

  const updateBoard = useCallback((view: BoardView) => {
    setBoard(view);
  }, []);

  const theme = board?.settings.theme;
  useLayoutEffect(() => {
    if (theme) applyTheme(theme);
  }, [theme]);

  const fundAdded = useCallback((view: BoardView, fund: { code: string; name: string }) => {
    updateBoard(view);
    const added = view.rows.find((row) => row.code === fund.code);
    const groupLabel = section === "macd" ? "MACD 观察" : section === "red" ? "红利观察" : "";
    const visible =
      section === "all" ||
      (section === "holding" && (added?.shares ?? 0) > 0) ||
      ((section === "macd" || section === "red") && Boolean(added?.groups.includes(section)));
    setNotice(
      groupLabel
        ? `已把 ${fund.name} 加入${groupLabel}`
        : section === "holding"
          ? `已添加 ${fund.name} 到全部自选；填写持仓后会出现在我的持仓`
          : `已添加 ${fund.name}`
    );
    setQuery("");
    if (!visible) setSection("all");
  }, [section, updateBoard]);

  useEffect(() => {
    if (!notice) return;
    const handle = window.setTimeout(() => setNotice(""), 4000);
    return () => window.clearTimeout(handle);
  }, [notice]);

  const refreshIndices = useCallback(async () => {
    if (requestingIndices.current) return;
    requestingIndices.current = true;
    setIndicesRefreshing(true);
    try {
      await api.indices();
    } catch {
      setIndexRefresh((latest) => ({ ...latest, failed: true, incomplete: false }));
    } finally {
      requestingIndices.current = false;
      setIndicesRefreshing(false);
    }
  }, []);

  const refresh = useCallback(async () => {
    if (requestingBoard.current) return;
    requestingBoard.current = true;
    setRefreshing(true);
    try {
      await api.refreshBoard();
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      requestingBoard.current = false;
      setRefreshing(false);
    }
  }, []);

  const refreshAsianIndices = useCallback(async () => {
    if (requestingAsian.current) return;
    requestingAsian.current = true;
    setAsianRefreshing(true);
    try {
      const quotes = await api.asianIndices();
      setAsianIncomplete(quotes.length !== ASIAN_INDEX_CODES.length);
      setAsianIndices((previous) => ASIAN_INDEX_CODES.flatMap((code) =>
        quotes.find((quote) => quote.index === code) ?? previous.find((quote) => quote.index === code) ?? []
      ));
    } catch {
      setAsianIncomplete(true);
    } finally {
      requestingAsian.current = false;
      setAsianRefreshing(false);
    }
  }, []);

  useEffect(() => {
    if (!asianIndices.length) return;
    try {
      localStorage.setItem(ASIAN_INDEX_CACHE_KEY, JSON.stringify(asianIndices));
    } catch {
      // Quotes remain available in memory when local storage is unavailable.
    }
  }, [asianIndices]);

  useVisibleRefresh(board?.settings.refreshInterval ?? 10, refreshAsianIndices);

  const refreshMarketIndices = async () => {
    await Promise.all([refreshIndices(), refreshAsianIndices()]);
  };

  useEffect(() => {
    let active = true;
    setBooting(true);
    setError("");
    api
      .bootstrap()
      .then((value) => {
        if (active) {
          updateBoard(value.board);
          setError("");
        }
      })
      .catch((reason) => {
        if (active) setError(formatError(reason));
      })
      .finally(() => {
        if (active) setBooting(false);
      });
    void refreshAsianIndices();
    return () => {
      active = false;
    };
  }, [updateBoard, refreshAsianIndices, bootAttempt]);

  useEffect(() => {
    let active = true;
    const indexListener = listen<IndexRefresh>("market://indices", (event) => {
      if (active) setIndexRefresh(event.payload);
    });
    void indexListener.then(() => {
      if (active) void api.indices(false);
    }).catch(() => {
      if (active) setIndexRefresh((latest) => ({ ...latest, failed: true, incomplete: false }));
    });
    const pending = [
      listen<BoardView>("board://updated", (event) => updateBoard(event.payload)),
      indexListener
    ];
    return () => {
      active = false;
      pending.forEach((item) => void item.then((off) => off()).catch(() => {}));
    };
  }, [updateBoard]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const modifier = event.metaKey || event.ctrlKey;
      if (!modifier || guideOpen || document.querySelector("dialog[open]")) return;
      if (event.key.toLowerCase() === "n") {
        event.preventDefault();
        setAddOpen(true);
      }
      if (event.key.toLowerCase() === "r") {
        event.preventDefault();
        void refresh();
      }
      if (event.key.toLowerCase() === "f") {
        event.preventDefault();
        document.querySelector<HTMLInputElement>("#fund-search")?.focus();
      }
      if (event.key === ",") {
        event.preventDefault();
        setSettingsTab("appearance");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [guideOpen, refresh]);

  const rows = useMemo(() => {
    if (!board) return [];
    let result = board.rows.filter((row) => fundMatches(row, query));
    if (section === "holding") result = result.filter((row) => (row.shares ?? 0) > 0);
    if (section === "macd") result = result.filter((row) => row.groups.includes("macd"));
    if (section === "red") result = result.filter((row) => row.groups.includes("red"));
    if (!sort) return result;
    return [...result].sort((left, right) => {
      const a = sortValue(left, sort.key);
      const b = sortValue(right, sort.key);
      if (a === Number.NEGATIVE_INFINITY && b !== Number.NEGATIVE_INFINITY) return 1;
      if (b === Number.NEGATIVE_INFINITY && a !== Number.NEGATIVE_INFINITY) return -1;
      return (a - b) * sort.direction;
    });
  }, [board, query, section, sort]);

  const existing = useMemo(
    () => new Map(board?.rows.map((row) => [row.code, row.groups] as const) ?? []),
    [board]
  );
  const counts = board?.counts ?? { all: 0, holding: 0, macd: 0, red: 0 };
  const showBoard = section === "all" || section === "holding" || section === "macd" || section === "red";
  const title = SECTIONS.find((item) => item.id === section)?.label ?? "全部自选";
  const hiddenToolsTitle = section === "red" && ownerTools ? "点击 6 次关闭海报与温度卡工具" : undefined;
  const detailRow = board && detailCode ? board.rows.find((row) => row.code === detailCode) : undefined;
  const estimateHealth = board?.summary.estimateHealth;
  const marketClosure = estimateHealth?.marketClosure;
  const closureMessage = marketClosure === "weekend" ? "A 股周末休市"
    : marketClosure === "holiday" ? "A 股节假日休市" : "";
  const marketStatus = closureMessage || (estimateHealth?.afterClose ? "A 股已收盘" : "");
  const staleCount = estimateHealth?.staleCount ?? 0;
  const navFailedCount = estimateHealth?.navFailedCount ?? 0;
  const estimateWarning = estimateHealth?.trading && staleCount > 0
    ? `${staleCount} 只基金的估算暂未更新`
    : "";
  const latestStaleEstimate = board?.rows.reduce<FundRow | undefined>((latest, row) => {
    if (row.kind.includes("货币") || row.estimateFresh || row.estimateTimestamp == null) return latest;
    return !latest || row.estimateTimestamp > (latest.estimateTimestamp ?? 0) ? row : latest;
  }, undefined);
  const estimateDetails = [
    staleCount > 0 ? `${staleCount} 只基金沿用上次估算` : "",
    latestStaleEstimate?.estimateTime
      ? `这些估算中最近一次为 ${latestStaleEstimate.estimateMarketDay ?? ""} ${latestStaleEstimate.estimateTime}（北京时间）`
      : ""
  ].filter(Boolean).join(" · ");
  const totalFunds = board?.rows.length ?? 0;
  const emptyState = rows.length === 0 ? (
    <div className="table-empty-state">
      <span className="table-empty-icon"><Icon name={section === "holding" ? "holding" : "trend"} /></span>
      <h3>
        {totalFunds === 0
          ? "还没有基金"
          : query.trim()
            ? "没有找到匹配的基金"
            : section === "holding"
              ? "还没有填写持仓"
              : section === "macd" || section === "red"
                ? "这个分组还没有基金"
                : "没有符合条件的基金"}
      </h3>
      <p>
        {totalFunds === 0
          ? "先添加一只自选基金，或从支付宝、天天基金的持仓截图批量导入。"
          : query.trim()
            ? `没有名称或代码包含「${query.trim()}」的基金。`
            : section === "holding"
              ? "在全部自选中打开基金，填写持有份额和单位成本后，这里会显示收益。"
              : section === "macd" || section === "red"
                ? "添加基金时会自动加入当前分组，也可以在基金右键菜单中调整分组。"
                : "换一个筛选条件试试。"}
      </p>
      <div className="table-empty-actions">
        {totalFunds === 0 ? (
          <>
            <button className="primary" onClick={(event) => { event.currentTarget.focus(); setAddOpen(true); }}><Icon name="add" />添加基金</button>
            <button className="ghost" onClick={(event) => { event.currentTarget.focus(); setSettingsTab("transfer"); }}>从持仓截图导入</button>
            <button className="link" onClick={() => setGuideOpen(true)}>查看使用向导</button>
          </>
        ) : query.trim() ? (
          <button className="ghost" onClick={() => setQuery("")}>清除搜索</button>
        ) : section === "holding" ? (
          <>
            <button className="primary" onClick={() => setSection("all")}>去全部自选</button>
            <button className="ghost" onClick={(event) => { event.currentTarget.focus(); setAddOpen(true); }}>添加基金</button>
          </>
        ) : section === "macd" || section === "red" ? (
          <button className="primary" onClick={(event) => { event.currentTarget.focus(); setAddOpen(true); }}><Icon name="add" />添加基金</button>
        ) : null}
      </div>
    </div>
  ) : undefined;

  const openUpdateSettings = (target: HTMLButtonElement) => {
    target.focus();
    setSettingsTab("update");
    if (updater.phase === "idle" && !updater.update) void updater.checkNow();
  };
  const handleFundSort = (key: SortKey) => {
    setSort((current) =>
      current?.key === key
        ? { key, direction: current.direction > 0 ? -1 : 1 }
        : { key, direction: -1 }
    );
  };
  const handleChooseSort = (key: SortKey | null) => {
    setSort(key ? { key, direction: -1 } : null);
  };
  const handleRemoveFund = (row: FundRow) => {
    if (!window.confirm(`将从自选中移除 ${row.name} 及本地持仓。`)) return;
    api.removeFund(row.code).then(updateBoard).catch((reason) => setError(formatError(reason)));
  };
  const handleSetGroups = (row: FundRow, groups: FundGroup[]) => {
    api
      .setGroups(row.code, groups)
      .then(updateBoard)
      .catch((reason) => setError(formatError(reason)));
  };
  if (!board) {
    return (
      <div className="loading-screen">
        <div className="brand-mark"><Icon name="trend" /></div>
        <p>{error || (booting ? "正在读取本机数据…" : "暂无数据")}</p>
        {error && !booting && (
          <button className="primary" onClick={() => setBootAttempt((value) => value + 1)}>重试</button>
        )}
      </div>
    );
  }

  const workspaceTitle = section === "sip" ? "定投查看" : "本地账套";
  const workspaceLines =
    section === "sip"
      ? ["移动端账号", "云端只读查看"]
      : !sipAccount?.phoneMasked
        ? ["仅本机 · 免账号"]
        : sipAccount.phase === "reauth"
          ? ["登录已失效", "本地数据仍免账号"]
          : sipAccount.phase === "disabled"
            ? ["账号已停用", "本地数据仍免账号"]
            : [`已登录 ${sipAccount.phoneMasked}`, "本地数据仍仅本机"];

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark"><Icon name="trend" /></span>
          <strong>基金看板</strong>
        </div>
        <div className="sidebar-workspace" aria-label="当前工作区">
          <span className="sidebar-workspace-dot" aria-hidden="true" />
          <span>
            <strong>{workspaceTitle}</strong>
            <small>
              {workspaceLines.map((line) => (
                <span key={line}>{line}</span>
              ))}
            </small>
          </span>
        </div>
        <nav>
          {SECTIONS.map((item) => {
            const count =
              item.id === "all" ? counts.all :
              item.id === "holding" ? counts.holding :
              item.id === "macd" ? counts.macd :
              item.id === "red" ? counts.red : undefined;
            return (
              <button
                key={item.id}
                className={section === item.id ? "active" : ""}
                aria-current={section === item.id ? "page" : undefined}
                onClick={() => {
                  setDetailCode(null);
                  if (section !== "market" && section !== "sip") setReturnSection(section);
                  setSection(item.id);
                  if (item.id === "market") selectMarketIndex(null);
                }}
              >
                <Icon name={item.id} />
                <span>{item.label}</span>
                {count !== undefined && <b>{count}</b>}
              </button>
            );
          })}
        </nav>
        <div className="sidebar-footer">
          {updater.record.availableVersion && (
            <button
              type="button"
              className="sidebar-update"
              onClick={(event) => openUpdateSettings(event.currentTarget)}
            >
              <Icon name="refresh" />
              <span>有新版本 {updater.record.availableVersion}</span>
            </button>
          )}
          <button
            type="button"
            className={`sidebar-settings${settingsTab ? " active" : ""}`}
            aria-haspopup="dialog"
            onClick={(event) => {
              event.currentTarget.focus();
              setSettingsTab("appearance");
            }}
          >
            <Icon name="settings" />
            <span>设置</span>
          </button>
          <button
            type="button"
            className={`sidebar-settings${shareOpen ? " active" : ""}`}
            aria-haspopup="dialog"
            onClick={(event) => {
              event.currentTarget.focus();
              setShareOpen(true);
            }}
          >
            <Icon name="share" />
            <span>分享应用</span>
          </button>
          <div className="sidebar-divider" aria-hidden="true" />
          <button type="button" className="guide-entry" aria-haspopup="dialog"
            ref={guideButtonRef} onClick={(event) => { event.currentTarget.focus(); setGuideOpen(true); }}>
            <Icon name="guide" />
            <span><strong>使用向导</strong><small>快速导入持仓</small></span>
            <span className="guide-entry-arrow" aria-hidden="true" />
          </button>
        </div>
      </aside>

      <main ref={mainRef} className={`main${showBoard && !detailCode ? " board-main" : ""}${detailCode ? " detail-main" : ""}`}>
        {section === "sip" ? (
          <PcSipWorkspace
            onGoLocal={goLocalWorkspace}
            onAccountStateChange={setSipAccount}
          />
        ) : detailCode ? (
          <FundDetail
            code={detailCode}
            row={detailRow}
            tabs={board.detailTabs}
            marketClosure={marketClosure}
            onSetGroups={(groups) => api.setGroups(detailCode, groups).then(updateBoard)}
            onTabsChanged={updateBoard}
            onClose={closeFundDetail}
            onChanged={updateBoard}
          />
        ) : (
          <>
        {section !== "market" && section !== "futures" && <header className="topbar">
          <div className="page-heading">
            <h1
              className={section === "red" ? "owner-tools-trigger" : undefined}
              title={hiddenToolsTitle}
              onClick={section === "red" ? () => {
                const next = tapOwnerToolsTrigger();
                if (next !== null) setNotice(next ? "已开启海报与温度卡工具" : "已关闭海报与温度卡工具");
              } : undefined}
            >{title}</h1>
            <p className="subtitle">
              {new Date().toLocaleDateString("sv-SE", { timeZone: "Asia/Shanghai" })} · {
                section === "red"
                  ? `${board.rows.filter((row) => row.groups.includes("red")).length} 只基金 · 4 只红利指数`
                  : "北京时间"
              }
            </p>
          </div>
          <div className="topbar-actions">
            {showBoard && <ShanghaiTicker indexRefresh={indexRefresh} onOpen={openShanghaiIndex} />}
            {showBoard && (
              <BoardRefreshButton interval={board.settings.refreshInterval} refreshing={refreshing} onRefresh={refresh} />
            )}
            {showBoard && section === "red" && ownerTools && (
              <button className="ghost" disabled={!board.rows.some((row) => row.groups.includes("red"))}
                onClick={() => openTemperature()}>批量生成温度卡</button>
            )}
            {showBoard && <button className="primary" onClick={(event) => { event.currentTarget.focus(); setAddOpen(true); }}><Icon name="add" />添加基金</button>}
          </div>
        </header>}

        {error && <div className="banner error">{error}</div>}
        {notice && <div className="banner notice" role="status">{notice}</div>}
        {showBoard && (
          <>
            {section === "macd" ? (
              board.rows.some((row) => row.groups.includes(section)) ? (
                <GroupSummary
                  group={section}
                  rows={board.rows.filter((row) => row.groups.includes(section))}
                />
              ) : null
            ) : section !== "red" ? (
              <SummaryCards board={board} />
            ) : null}
            {section === "red" ? (
              <div className="red-observation-workspace">
                <RedFundsPanel
                  board={board}
                  rows={rows}
                  query={query}
                  onQuery={setQuery}
                  sort={sort}
                  onChooseSort={handleChooseSort}
                  onSelect={openFundDetail}
                  onChanged={updateBoard}
                  onError={setError}
                  emptyState={emptyState}
                  onTemperature={ownerTools ? openTemperature : undefined}
                  onRemoveFund={handleRemoveFund}
                  onSetGroups={handleSetGroups}
                  onChooseIndex={chooseRedIndex}
                />
                <RedIndexPanel
                  selectedCode={redIndexCode}
                  onSelectCode={setRedIndexCode}
                />
              </div>
            ) : (
              <FundTable
                board={board}
                rows={rows}
                query={query}
                onQuery={setQuery}
                sort={sort}
                onSort={handleFundSort}
                onChooseSort={handleChooseSort}
                onSelect={openFundDetail}
                onChanged={updateBoard}
                onError={setError}
                group={section === "macd" ? "macd" : null}
                emptyState={emptyState}
                onRemoveFund={handleRemoveFund}
                onSetGroups={handleSetGroups}
              />
            )}
            <footer className="table-foot">
              <span>
                <span
                  className={estimateWarning ? "footer-warning" : ""}
                  title={estimateDetails || undefined}
                >
                  <Icon name={estimateWarning ? "wifi" : "transfer"} />
                  {marketStatus ? `${marketStatus} · 显示最近可用数据`
                    : estimateWarning || `最近检查 ${formatFetchStamp(board.updatedAt)}`}
                </span>
                {navFailedCount > 0 && (
                  <span className="footer-warning" title={`${navFailedCount} 只基金的净值历史刷新失败`}>
                    <Icon name="wifi" />净值刷新失败 · 显示上次可用数据
                  </span>
                )}
              </span>
              <span
                className="footer-disclaimer"
                title="仅供学习和研究使用，不构成投资建议；数据来自第三方公开接口，准确性和完整性不作保证。"
              >
                数据来自公开接口 · 仅供学习参考
              </span>
            </footer>
          </>
        )}

        {section === "market" && (
          <MarketCenter
            refreshSeconds={board.settings.refreshInterval}
            selectedIndex={selectedIndex}
            onSelect={selectMarketIndex}
            onBack={backFromMarket}
            backLabel={marketBackTarget === "market"
              ? "返回行情分类"
              : `返回${marketBackTarget === "all" ? "基金列表" : SECTIONS.find((item) => item.id === marketBackTarget)?.label}`}
            onRefreshIndices={refreshMarketIndices}
            indicesRefreshing={indicesRefreshing || asianRefreshing}
            quotes={[
              ...indexRefresh.quotes,
              ...asianIndices.filter((quote) =>
                !indexRefresh.quotes.some((item) => item.index === quote.index)
              )
            ]}
            indexStrip={
              <IndexStrip indexRefresh={indexRefresh}
                asianIndices={asianIndices} asianRefreshing={asianRefreshing} asianIncomplete={asianIncomplete}
                selectedIndex={selectedIndex} onRefresh={() => void refreshMarketIndices()}
                refreshing={indicesRefreshing || asianRefreshing}
                onSelect={(code) => selectMarketIndex(selectedIndex === code ? null : code)} />
            }
          />
        )}
        {section === "futures" && <FuturesView />}
          </>
        )}
      </main>

      {temperatureDialog && (
        <TemperatureCardDialog {...temperatureDialog} onClose={() => setTemperatureDialog(null)} />
      )}
      {addOpen && (
        <AddFundModal
          existing={existing}
          group={section === "macd" || section === "red" ? section : null}
          onClose={() => setAddOpen(false)}
          onAdded={fundAdded}
        />
      )}
      {guideOpen && (
        <UsageGuide
          onClose={() => {
            setGuideOpen(false);
            guideButtonRef.current?.focus();
          }}
          onImport={board ? () => {
            setGuideOpen(false);
            setSettingsTab("transfer");
          } : undefined}
        />
      )}
      {shareOpen && <ShareAppDialog onClose={() => setShareOpen(false)} />}
      {settingsTab && board && (
        <SettingsDialog
          board={board}
          initialTab={settingsTab}
          updater={updater}
          onChange={updateBoard}
          onClose={() => setSettingsTab(null)}
        />
      )}
    </div>
  );
}
