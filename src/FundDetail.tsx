import { useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  BoardView,
  chinaTodayText,
  DETAIL_TITLES,
  formatChinaDateTime,
  formatChinaTime,
  formatDataTime,
  formatError,
  formatFetchTime,
  formatInputDecimal,
  formatMoney,
  formatPercent,
  formatSigned,
  FundDetail as FundDetailData,
  FundDisclosure,
  DisclosureHolding,
  FundRow,
  Nav,
  swiftDate
} from "./api";
import { MacdObservation } from "./MacdObservation";
import { RedObservation } from "./RedObservation";
import { RedIndexPanel } from "./RedIndexPanel";
import { indexForFund } from "./redIndexMatch";
import StockDetail from "./StockDetail";
import { ThemeNewsPanel } from "./ThemeNews";
import { EstimateIntradayChart, LineChart } from "./chart";
import { defaultDetailTab } from "./detailTab";

const PERIODS = ["近1月", "近3月", "近6月", "近1年", "近3年", "近5年", "成立以来"];
const BASE_TABS = ["estimate", "history", "returns", "holdings", "profile", "observation", "news"];
const MONTHS: Record<string, number | null> = {
  近1月: 1,
  近3月: 3,
  近6月: 6,
  近1年: 12,
  近3年: 36,
  近5年: 60,
  成立以来: null
};
const HISTORY_STYLES = [
  ["unit", "单位净值"],
  ["accumulated", "累计净值"]
] as const;

function chinaDay(value: number): string {
  return new Intl.DateTimeFormat("sv-SE", {
    timeZone: "Asia/Shanghai",
    year: "numeric",
    month: "2-digit",
    day: "2-digit"
  }).format(swiftDate(value));
}

function chinaMinuteOfDay(): number {
  const [hour, minute] = new Intl.DateTimeFormat("sv-SE", {
    timeZone: "Asia/Shanghai",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).format(new Date()).split(":").map(Number);
  return hour * 60 + minute;
}

function cutoffDay(navs: Nav[], period: string): string | null {
  const months = MONTHS[period];
  if (months == null || navs.length === 0) return null;
  const last = navs[navs.length - 1].day;
  const date = new Date(`${last}T00:00:00+08:00`);
  date.setMonth(date.getMonth() - months);
  return date.toISOString().slice(0, 10);
}

function filterNavs(navs: Nav[], period: string): Nav[] {
  const cutoff = cutoffDay(navs, period);
  return cutoff ? navs.filter((nav) => nav.day >= cutoff) : navs;
}

function changeTone(value?: number) {
  if (value == null || value === 0) return "flat";
  return value > 0 ? "up" : "down";
}

function signedMoney(value?: number): string {
  const signed = formatSigned(value);
  if (signed === "—") return signed;
  return signed.startsWith("+") || signed.startsWith("−")
    ? `${signed[0]}¥${signed.slice(1)}`
    : `¥${signed}`;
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

function RefreshableTitle({
  title,
  detail,
  loadedAt,
  refreshing,
  onRefresh
}: {
  title: string;
  detail?: string;
  loadedAt: string;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  return (
    <div className="card-title-row">
      <div>
        <h3>{title}</h3>
        {detail && <p className="hint">{detail}</p>}
      </div>
      <div className="card-side">
        {loadedAt && <span>获取于 {loadedAt}</span>}
        <button className="ghost small" disabled={refreshing} onClick={onRefresh}>⟳ 刷新</button>
      </div>
    </div>
  );
}

function PositionStat({
  label,
  value,
  suffix,
  color
}: {
  label: string;
  value: string;
  suffix?: string;
  color?: string;
}) {
  return (
    <div className="position-stat">
      <span>{label}</span>
      <strong className={color}>{value}{suffix && <em>{suffix}</em>}</strong>
    </div>
  );
}

export default function FundDetail({
  code,
  row,
  tabs,
  marketClosure,
  onTabsChanged,
  onSetGroups,
  onClose,
  onChanged
}: {
  code: string;
  row?: FundRow;
  tabs: string[];
  marketClosure?: "weekend" | "holiday" | null;
  onTabsChanged: (view: BoardView) => void;
  onSetGroups: (groups: string[]) => Promise<void>;
  onClose: () => void;
  onChanged: (view: BoardView) => void;
}) {
  const [detail, setDetail] = useState<FundDetailData | null>(null);
  const [detailLoading, setDetailLoading] = useState(true);
  const [tab, setTab] = useState(() => defaultDetailTab(row?.groups, tabs));
  const [historyPeriod, setHistoryPeriod] = useState("近1年");
  const [returnsPeriod, setReturnsPeriod] = useState("近1年");
  const [historyStyle, setHistoryStyle] = useState<"unit" | "accumulated">("unit");
  const [error, setError] = useState("");
  const [loadedAt, setLoadedAt] = useState("");
  const [editing, setEditing] = useState(false);
  const [showPositionHelp, setShowPositionHelp] = useState(false);
  const [shares, setShares] = useState("");
  const [cost, setCost] = useState("");
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [savingGroups, setSavingGroups] = useState(false);
  const groupRequest = useRef(false);
  const [groupError, setGroupError] = useState("");

  async function changeGroup(group: string) {
    if (!row || groupRequest.current) return;
    groupRequest.current = true;
    setSavingGroups(true);
    setGroupError("");
    try {
      await onSetGroups(row.groups.includes(group)
        ? row.groups.filter((item) => item !== group)
        : [...row.groups, group]);
    } catch (reason) {
      setGroupError(formatError(reason));
    } finally {
      groupRequest.current = false;
      setSavingGroups(false);
    }
  }
  const [dragTab, setDragTab] = useState<string | null>(null);
  const [dragOverTab, setDragOverTab] = useState<string | null>(null);
  const [showTarget, setShowTarget] = useState(false);
  const [targetDetail, setTargetDetail] = useState<FundDisclosure | null>(null);
  const [targetLoading, setTargetLoading] = useState(false);
  const [refreshingDisclosure, setRefreshingDisclosure] = useState(false);
  const refreshRequest = useRef<AbortController | null>(null);
  const defaultTabCode = useRef<string | null>(null);
  const [selectedStock, setSelectedStock] = useState<DisclosureHolding | null>(null);
  const dragState = useRef<{
    item: string;
    pointerId: number;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const suppressTabClick = useRef(false);

  useEffect(() => {
    let cancelled = false;
    setDetail(null);
    setDetailLoading(true);
    setLoadedAt("");
    setRefreshingDisclosure(false);
    setError("");
    setShowTarget(false);
    setSelectedStock(null);
    setTargetDetail(null);
    api
      .fundDetail(code)
      .then((value) => {
        if (!cancelled) {
          setDetail(value);
          setLoadedAt(formatFetchTime());
        }
      })
      .catch((reason) => {
        if (!cancelled) setError(formatError(reason));
      })
      .finally(() => {
        if (!cancelled) setDetailLoading(false);
      });
    return () => {
      cancelled = true;
      refreshRequest.current?.abort();
      refreshRequest.current = null;
    };
  }, [code]);

  const [sharesSeed, setSharesSeed] = useState(formatInputDecimal(row?.shares, 2));
  const [costSeed, setCostSeed] = useState(formatInputDecimal(row?.cost, 4));

  useEffect(() => {
    if (!row) return;
    const nextShares = formatInputDecimal(row.shares, 2);
    const nextCost = formatInputDecimal(row.cost, 4);
    setShares(nextShares);
    setCost(nextCost);
    setSharesSeed(nextShares);
    setCostSeed(nextCost);
    setEditing(false);
    setShowPositionHelp(false);
    setSaved(false);
  }, [row?.code]);

  const availableTabs = useMemo(
    () =>
      [...tabs.filter((item) => item === "holdings"), ...tabs.filter((item) => item !== "holdings")].filter(
        (item) =>
          BASE_TABS.includes(item) &&
          (item !== "observation" || Boolean(row?.groups.length)) &&
          // 主题新闻只服务主题基金，非主题基金不展示该模块。
          (item !== "news" || Boolean(detail?.theme))
      ),
    [tabs, row, detail?.theme]
  );

  useEffect(() => {
    if (!availableTabs.length) return;
    if (row && defaultTabCode.current !== code) {
      setTab(defaultDetailTab(row.groups, availableTabs));
      defaultTabCode.current = code;
      return;
    }
    if (!availableTabs.includes(tab)) setTab(availableTabs[0]);
  }, [availableTabs, code, row, tab]);

  const navs = detail?.history?.navs ?? [];
  const platformName = navigator.userAgent.includes("Mac") ? "Mac" : "Windows 电脑";
  const snapshotNav = detail?.snapshot?.history?.at(-1);
  const detailNav = snapshotNav ?? navs.at(-1);
  const isMoney = (detail?.kind ?? row?.kind ?? "").includes("货币");
  // 看板会定时刷新，详情页顶部优先使用看板行数据，打开期间也能跟着盘中估算更新。
  const quoteValue = row?.nav ?? detailNav?.value;
  const quoteRate = row?.nav != null
    ? (isMoney ? row.navAnnualizedRate ?? detailNav?.annualizedRate : row.navRate ?? detailNav?.rate)
    : (isMoney ? detailNav?.annualizedRate : detailNav?.rate);
  const quoteDay = (row?.nav != null ? row.navDay : undefined) ?? detailNav?.day;
  const quoteSource = detailNav?.source ?? "最新净值";
  const detailEstimate = [detail?.snapshot?.estimate, detail?.estimateSeries.at(-1)]
    .find((candidate) => candidate && (
      !candidate.baseDay || !detailNav?.day || candidate.baseDay === detailNav.day
    ));
  const estimateValue = row?.estimateValue ?? detailEstimate?.value;
  const estimatePercent = row?.estimateValue != null
    ? row.estimateRate ?? detailEstimate?.percent
    : detailEstimate?.percent;
  const estimateMarketDay = (row?.estimateValue != null ? row.estimateMarketDay : undefined)
    ?? detailEstimate?.marketDay;
  const estimateTimeText = row?.estimateValue != null
    ? [row.estimateMarketDay, row.estimateTime?.slice(0, 5)].filter(Boolean).join(" ") || "—"
    : detailEstimate
      ? formatDataTime(detailEstimate.timestamp)
      : "";
  const estimateSource = (row?.estimateValue != null ? row.estimateSource : undefined)
    ?? detail?.estimateSource
    ?? detail?.snapshot?.estimateSource
    ?? "新浪财经";
  const [clock, setClock] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => setClock(Date.now()), 30_000);
    return () => window.clearInterval(id);
  }, []);
  const estimateStatus = useMemo(() => {
    if (marketClosure === "weekend") {
      return { label: "周末休市", hint: "A 股周末休市，显示最近一次估值" };
    }
    if (marketClosure === "holiday") {
      return { label: "节假日休市", hint: "A 股节假日休市，显示最近一次估值" };
    }
    if (estimateValue == null) return null;
    if (!estimateMarketDay || estimateMarketDay !== chinaTodayText()) {
      return { label: "非实时", hint: estimateMarketDay ? `估值归属 ${estimateMarketDay}` : "估值日期未知" };
    }
    if (quoteDay && quoteDay >= estimateMarketDay) {
      return { label: "已公布净值", hint: "最新净值已公布，估值为历史参考" };
    }
    const minute = chinaMinuteOfDay();
    if (minute < 570) {
      return { label: "未开盘", hint: "A 股尚未开盘，显示最近一次估值" };
    }
    if (minute >= 690 && minute < 780) {
      return { label: "午间休市", hint: "A 股午间休市，显示上午估值" };
    }
    if (minute >= 900) {
      return { label: "已收盘", hint: "A 股已收盘，显示收盘估值" };
    }
    if (row?.estimateValue == null || !row.estimateFresh) {
      return { label: "已过期", hint: "估值时间超出有效范围，显示最近一次估值" };
    }
    return null;
  }, [clock, marketClosure, estimateValue, estimateMarketDay, quoteDay, row?.estimateValue, row?.estimateFresh]);
  const period = tab === "returns" ? returnsPeriod : historyPeriod;
  const setPeriod = tab === "returns" ? setReturnsPeriod : setHistoryPeriod;

  const detailTabAt = (x: number, y: number) => {
    const element = document.elementFromPoint(x, y);
    const tab = element?.closest<HTMLElement>("[data-detail-tab]");
    const item = tab?.dataset.detailTab;
    return item && item !== "holdings" ? item : null;
  };

  const beginTabDrag = (event: React.PointerEvent<HTMLButtonElement>, item: string) => {
    if (event.button !== 0) return;
    dragState.current = {
      item,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      active: false
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const updateTabDrag = (event: React.PointerEvent<HTMLButtonElement>) => {
    const drag = dragState.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    if (!drag.active) {
      if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < 4) return;
      drag.active = true;
      setDragTab(drag.item);
    }
    event.preventDefault();
    const target = detailTabAt(event.clientX, event.clientY);
    setDragOverTab(target && target !== drag.item ? target : null);
  };

  const finishTabDrag = (event: React.PointerEvent<HTMLButtonElement>) => {
    const drag = dragState.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    dragState.current = null;
    if (drag.active) {
      suppressTabClick.current = true;
      window.setTimeout(() => {
        suppressTabClick.current = false;
      }, 0);
      const target = detailTabAt(event.clientX, event.clientY);
      if (target && target !== drag.item) {
        api
          .moveDetailTab(drag.item, target)
          .then(onTabsChanged)
          .catch((reason) => setError(formatError(reason)));
      }
    }
    setDragTab(null);
    setDragOverTab(null);
  };

  const cancelTabDrag = () => {
    dragState.current = null;
    setDragTab(null);
    setDragOverTab(null);
  };

  const visibleNavs = useMemo(() => filterNavs(navs, historyPeriod), [navs, historyPeriod]);
  const navPoints = useMemo(
    () => visibleNavs.map((item) => ({ label: item.day, value: item.value })),
    [visibleNavs]
  );
  const accumulatedPoints = useMemo(() => {
    const points = detail?.history?.accumulated ?? [];
    const cutoff = cutoffDay(navs, historyPeriod);
    return (cutoff ? points.filter((point) => chinaDay(point.time) >= cutoff) : points)
      .map((point) => ({ label: chinaDay(point.time), value: point.value }));
  }, [detail, historyPeriod, navs]);
  const returnPoints = useMemo(() => {
    const points = detail?.returns?.[returnsPeriod] ?? [];
    return points.map((point) => ({ label: chinaDay(point.time), value: point.value }));
  }, [detail, returnsPeriod]);
  const seriesDay = detail?.estimateSeries.at(-1)?.marketDay ?? "";
  const estimateDay = estimateMarketDay && estimateMarketDay > seriesDay ? estimateMarketDay : seriesDay;
  const estimateIntraday = useMemo(() => {
    const points = (detail?.estimateSeries ?? [])
      .filter((point) => point.marketDay === estimateDay)
      .map((point) => ({ time: point.timestamp, value: point.value }));
    if (row?.estimateValue != null && row.estimateTimestamp != null && row.estimateMarketDay === estimateDay) {
      const latest = { time: row.estimateTimestamp, value: row.estimateValue };
      if (latest.time >= (points.at(-1)?.time ?? -Infinity)) {
        return [...points.filter((point) => point.time < latest.time), latest];
      }
    }
    return points;
  }, [detail, estimateDay, row?.estimateValue, row?.estimateTimestamp, row?.estimateMarketDay]);
  const estimatePoints = estimateIntraday.map(({ time, value }) => ({ label: formatChinaTime(time), value }));
  const observation = detail?.observation;
  const disclosureSymbols = useMemo(
    () => new Set((detail?.disclosure?.holdings ?? []).map(stockQuoteSymbol).filter(Boolean) as string[]),
    [detail]
  );
  const disclosureQuotes = detail?.stockQuotes ?? {};
  const latestQuoteTime = useMemo(() => {
    const times = [...disclosureSymbols]
      .map((symbol) => disclosureQuotes[symbol]?.time)
      .filter((value): value is number => value != null);
    return times.length ? Math.max(...times) : null;
  }, [disclosureQuotes, disclosureSymbols]);
  const stockQuoteStatus = (() => {
    if (!disclosureSymbols.size) return "个股行情暂不可用";
    const quotes = [...disclosureSymbols].map((symbol) => disclosureQuotes[symbol]).filter(Boolean);
    if (detail?.stockQuoteFailed) {
      return latestQuoteTime == null
        ? "腾讯行情 · 刷新失败"
        : `腾讯行情 · 刷新失败，显示上次报价 ${formatDataTime(latestQuoteTime)}`;
    }
    if (!latestQuoteTime) return "正在获取个股行情…";
    const coverage = quotes.length < disclosureSymbols.size ? " · 部分报价缺失" : "";
    return `腾讯行情 · 最新 ${formatDataTime(latestQuoteTime)}${coverage}`;
  })();

  const positionDecimal = (input: string): number | null => {
    const normalized = input.replaceAll(",", "").replaceAll("，", "").replaceAll("¥", "").trim();
    if (!normalized) return null;
    const value = Number(normalized);
    return Number.isFinite(value) ? value : null;
  };
  const quantity = positionDecimal(shares);
  const costPerShare = positionDecimal(cost);
  const sharesEmpty = shares.trim() === "";
  const costEmpty = cost.trim() === "";
  const positionValidation =
    !sharesEmpty && quantity == null ? "持有份额请输入数字" :
    quantity != null && quantity < 0 ? "持有份额不能小于 0" :
    !isMoney && !costEmpty && costPerShare == null ? "单位成本请输入数字" :
    !isMoney && costPerShare != null && costPerShare <= 0 ? "单位成本必须大于 0" : null;
  const sharesTouched = shares !== sharesSeed;
  const costTouched = cost !== costSeed;
  const effectiveShares = sharesTouched ? quantity : (row?.shares ?? null);
  const effectiveCost = isMoney ? null : costTouched ? costPerShare : (row?.cost ?? null);
  const previewValue =
    effectiveShares != null && quoteValue != null && effectiveShares > 0
      ? effectiveShares * quoteValue
      : undefined;
  const previewProfit =
    previewValue != null && effectiveCost != null && effectiveShares != null
      ? previewValue - effectiveShares * effectiveCost
      : undefined;
  const canSave =
    !positionValidation &&
    (sharesEmpty || (quantity != null && quantity >= 0)) &&
    (isMoney || costEmpty || (costPerShare != null && costPerShare > 0));

  const saveHolding = async () => {
    if (!canSave) return;
    setBusy(true);
    try {
      const nextShares = sharesEmpty ? null : sharesTouched ? quantity : (row?.shares ?? null);
      const nextCost = isMoney
        ? null
        : costEmpty
          ? null
          : costTouched
            ? costPerShare
            : (row?.cost ?? null);
      const view = await api.setHolding(code, nextShares, nextCost);
      onChanged(view);
      setEditing(false);
      setSaved(true);
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const openTarget = async () => {
    const target = detail?.disclosure?.targetCode;
    if (!target) return;
    if (showTarget) {
      setShowTarget(false);
      return;
    }
    setShowTarget(true);
    if (!targetDetail) {
      setTargetLoading(true);
      try {
        setTargetDetail(await api.fundDisclosure(target));
      } catch (reason) {
        setError(formatError(reason));
      } finally {
        setTargetLoading(false);
      }
    }
  };

  const refreshDetail = async () => {
    if (detailLoading || refreshRequest.current) return;
    const request = new AbortController();
    refreshRequest.current = request;
    setRefreshingDisclosure(true);
    try {
      const value = await api.fundDetail(code, true);
      if (request.signal.aborted) return;
      setDetail(value);
      setLoadedAt(formatFetchTime());
      if (showTarget && value.disclosure?.targetCode) {
        const target = await api.fundDisclosure(value.disclosure.targetCode);
        if (request.signal.aborted) return;
        setTargetDetail(target);
      }
      setError("");
    } catch (reason) {
      if (!request.signal.aborted) setError(formatError(reason));
    } finally {
      if (refreshRequest.current === request) {
        refreshRequest.current = null;
        setRefreshingDisclosure(false);
      }
    }
  };

  const disclosureTable = (
    report: FundDisclosure | undefined,
    quotes: Record<string, { rate: number; time: number }>,
    withQuotes = true
  ) => {
    const holdings = report?.holdings ?? [];
    if (!holdings.length) return <p className="hint">该报告暂未提供重仓明细。</p>;
    const showsQuotes = withQuotes && holdings.some((holding) => holding.type === "股票");
    return (
      <div className="disclosure-table">
        <div className={`disclosure-row header${showsQuotes ? "" : " no-quote"}`}>
          <span>名称</span>
          <span>代码</span>
          <span>类别</span>
          {showsQuotes && <span>当日涨跌幅</span>}
          <span>占净值</span>
          <span>较上期</span>
        </div>
        {holdings.map((holding) => {
          const symbol = stockQuoteSymbol(holding);
          const quote = symbol ? quotes[symbol] : undefined;
          return (
            <div className={`disclosure-row${showsQuotes ? "" : " no-quote"}`} key={`${holding.type}-${holding.stockMarket ?? ""}-${holding.code}`}>
              {holding.type === "股票" ? (
                <button type="button" className="disclosure-stock" aria-haspopup="dialog"
                  title={`查看${holding.name}走势`} onClick={() => setSelectedStock(holding)}>
                  {holding.name}
                </button>
              ) : <span>{holding.name}</span>}
              <span>{holding.code}</span>
              <span>{holding.type}</span>
              {showsQuotes && (
                <span className={changeTone(quote?.rate)} title={quote ? `腾讯行情 · ${formatChinaDateTime(quote.time)} 北京时间` : "当日涨跌幅"}>
                  {formatPercent(quote?.rate)}
                </span>
              )}
              <span>{holding.weight.toFixed(2)}%</span>
              <span>{holding.change ?? "—"}</span>
            </div>
          );
        })}
      </div>
    );
  };

  return (
    <div className="detail-page">
        <header className="detail-head">
          <button className="detail-back" onClick={onClose}>‹ 返回</button>
          <div className="detail-identity">
            <h2>{detail?.name ?? row?.name ?? code}</h2>
            <p className="detail-subtitle">{code}{detail?.kind || row?.kind ? `  ·  ${detail?.kind ?? row?.kind}` : ""}</p>
            {(row?.groups.length ?? 0) > 0 && (
              <p className="group-caption">
                {row?.groups.map((group) => group === "macd" ? "MACD 观察" : "红利观察").join("  ·  ")}
              </p>
            )}
          </div>
          {row && (
            <details className="detail-group-menu">
              <summary>分组</summary>
              <div>
                {[["macd", "MACD 观察"], ["red", "红利观察"]].map(([group, label]) => (
                  <label key={group}>
                    <input type="checkbox" checked={row.groups.includes(group)} disabled={savingGroups}
                      onChange={() => void changeGroup(group)} /> {label}
                  </label>
                ))}
              </div>
            </details>
          )}
        </header>
        {groupError && <p className="error" role="alert">{groupError}</p>}

        <div className="detail-quote-cards">
          <section className="quote-card">
            <span className="quote-label">{isMoney ? "每万份收益" : "最新净值"}</span>
            <div className="quote-line">
              <strong>{quoteValue != null ? quoteValue.toFixed(4) : "—"}</strong>
              <em className={isMoney ? "flat" : changeTone(quoteRate)}>
                {formatPercent(quoteRate)}
              </em>
            </div>
            <p>{quoteDay ? `${quoteDay}  ·  ${quoteSource}${isMoney ? "  ·  七日年化" : ""}` : "等待可用最新净值"}</p>
          </section>
          <section className="quote-card">
            <span className="quote-label">
              盘中估算
              {estimateStatus && (
                <em className="quote-badge" title={estimateStatus.hint}>{estimateStatus.label}</em>
              )}
            </span>
            <div className="quote-line">
              <strong>{estimateValue != null ? estimateValue.toFixed(4) : "—"}</strong>
              <em className={changeTone(estimatePercent)}>{formatPercent(estimatePercent)}</em>
            </div>
            <p>
              {isMoney
                ? "此类基金按万份收益展示"
                : estimateValue != null
                  ? `${estimateTimeText}  ·  ${estimateSource}`
                  : "数据源暂未提供估算"}
            </p>
          </section>
        </div>

        <section className="position-panel">
          {editing && (
            <header className="position-head">
              <div>
                <h3>本地持仓</h3>
                <p className="hint">只保存在这台 {platformName}，可随时修改份额和单位成本</p>
              </div>
            </header>
          )}
          {editing ? (
            <>
              <div className="position-editor">
                <label className="position-field">
                  <span>持有份额</span>
                  <div><input autoFocus value={shares} onChange={(event) => setShares(event.target.value)} placeholder="例如 10,000.00" /><em>份</em></div>
                  <small>{sharesEmpty ? "留空保存会清除持仓" : "当前份额"}</small>
                </label>
                {!isMoney && (
                  <label className="position-field">
                    <span>单位成本</span>
                    <div><input value={cost} onChange={(event) => setCost(event.target.value)} placeholder="例如 1.0144" /><em>元</em></div>
                    <small>{costEmpty ? "用于计算持有收益" : "当前单位成本"}</small>
                  </label>
                )}
                <div className="position-nav">
                  <span>当前最新净值</span>
                  <strong>{quoteValue != null ? quoteValue.toFixed(4) : "—"}</strong>
                  <small>{quoteDay ?? "等待净值"}</small>
                </div>
              </div>
              <div className="position-editor-foot">
                <div>
                  {positionValidation ? (
                    <span className="down">⚠ {positionValidation}</span>
                  ) : previewValue != null ? (
                    <>
                      <span className="muted">＝ 持仓金额约 ¥{formatMoney(previewValue)}</span>
                      {previewProfit != null && <span className={changeTone(previewProfit)}>持有收益约 {signedMoney(previewProfit)}</span>}
                    </>
                  ) : (
                    <span className="muted">ⓘ {isMoney ? "按持有份额计算金额" : "填写份额后可预览持仓金额和收益"}</span>
                  )}
                </div>
                <div className="position-actions">
                  <button className="ghost small" onClick={() => { setEditing(false); setShares(sharesSeed); setCost(costSeed); }}>取消</button>
                  <button className="primary small" disabled={busy || !canSave} onClick={() => void saveHolding()}>保存持仓</button>
                </div>
              </div>
            </>
          ) : (
            <div className="position-summary">
              <h3 title={`只保存在这台 ${platformName}`}>本地持仓</h3>
              <div className="position-stats" tabIndex={0} role="region" aria-label="本地持仓指标">
                {row?.shares != null && row.shares > 0 ? (
                  <>
                    <PositionStat label="持有份额" value={formatMoney(row.shares, 2)} suffix="份" />
                    {!isMoney && <PositionStat label="单位成本" value={row.cost != null ? row.cost.toFixed(4) : "—"} suffix="元" />}
                    <PositionStat label="持有金额" value={row.value != null ? `¥${formatMoney(row.value)}` : "—"} />
                    <PositionStat label="持有收益" value={signedMoney(row.profit)} color={changeTone(row.profit)} />
                    {row.dayProfit != null && (
                      <PositionStat label="当日收益" value={signedMoney(row.dayProfit)} color={changeTone(row.dayProfit)} />
                    )}
                  </>
                ) : <span className="hint">尚未填写持有份额</span>}
                <span className="position-latest">最近净值 {quoteDay ?? "—"}</span>
              </div>
              <div className="position-actions">
                {saved && <span className="saved-note" role="status">已保存</span>}
                {!isMoney && (row?.shares ?? 0) > 0 && (
                  <button
                    type="button"
                    className="position-help"
                    aria-expanded={showPositionHelp}
                    aria-controls="position-help-note"
                    onClick={() => setShowPositionHelp(!showPositionHelp)}
                  >
                    <span aria-hidden="true">{showPositionHelp ? "▾" : "▸"}</span> 收益说明
                  </button>
                )}
                <button className="primary small" onClick={() => {
                  const nextShares = formatInputDecimal(row?.shares, 2);
                  const nextCost = formatInputDecimal(row?.cost, 4);
                  setShares(nextShares);
                  setCost(nextCost);
                  setSharesSeed(nextShares);
                  setCostSeed(nextCost);
                  setShowPositionHelp(false);
                  setEditing(true);
                  setSaved(false);
                }}>✎ 编辑持仓</button>
              </div>
            </div>
          )}
          {!isMoney && (editing || (row?.shares ?? 0) > 0) && (
            <p id="position-help-note" className="position-precision-note" hidden={!editing && !showPositionHelp}>
              <strong>持有收益差异提示</strong>
              <span>单位成本只显示 4 位小数。即使两边显示的成本价相同，实际计算时保留的小数位数不同，持有收益也可能有差异。</span>
            </p>
          )}
        </section>

        <div className="detail-tabs swift-tabs" aria-label="基金详情">
          {availableTabs.map((item) => (
            <button
              key={item}
              data-detail-tab={item}
              className={[
                tab === item ? "active" : "",
                dragTab === item ? "dragging" : "",
                dragOverTab === item ? "drop-target" : ""
              ].filter(Boolean).join(" ")}
              onClick={() => {
                if (suppressTabClick.current) {
                  suppressTabClick.current = false;
                  return;
                }
                setTab(item);
              }}
              onPointerDown={(event) => { if (item !== "holdings") beginTabDrag(event, item); }}
              onPointerMove={updateTabDrag}
              onPointerUp={finishTabDrag}
              onPointerCancel={cancelTabDrag}
              onLostPointerCapture={cancelTabDrag}
            >
              {DETAIL_TITLES[item] ?? item}
            </button>
          ))}
        </div>

        {error && <p className="error detail-error">{error}</p>}

        <div className={tab === "observation" && row?.groups.includes("macd") ? "detail-body macd-detail-body" : "detail-body"}>
          {tab === "holdings" && (
            <section className="swift-card">
              <div className="card-title-row">
                <div>
                  <h3>公开披露的持仓</h3>
                  <p className="hint">
                    披露期 {detail?.disclosure?.reportDay ?? "未提供"} · 天天基金
                  </p>
                  <p className="quote-status">{stockQuoteStatus}</p>
                </div>
                <div className="card-side disclosure-side">
                  <div className="card-side-line">
                    <button className="ghost small" disabled={detailLoading || refreshingDisclosure} onClick={() => void refreshDetail()}>
                      ⟳ 刷新
                    </button>
                  </div>
                  {detail?.disclosure?.targetCode && (
                    <span className="target-caption">
                      目标 ETF  {detail.disclosure.targetName ?? ""} {detail.disclosure.targetCode}
                    </span>
                  )}
                </div>
              </div>
              {disclosureTable(detail?.disclosure, disclosureQuotes)}
              {detail?.disclosure?.targetCode && detail.disclosure.targetCode !== code && (
                <div className="target-block">
                  <button className="ghost small" onClick={() => void openTarget()}>
                    {showTarget ? "收起目标 ETF 持仓" : "查看目标 ETF 持仓"}
                  </button>
                  {showTarget && (
                    <div className="target-disclosure">
                      <div className="card-title-row">
                        <h3>{detail.disclosure.targetName ?? detail.disclosure.targetCode}</h3>
                        <span className="hint">
                          披露期 {targetDetail?.reportDay ?? "未提供"} · 天天基金
                        </span>
                      </div>
                      {targetLoading && <p className="hint">正在读取目标 ETF 持仓…</p>}
                      {targetDetail && disclosureTable(targetDetail, {}, false)}
                    </div>
                  )}
                </div>
              )}
            </section>
          )}

          {tab === "estimate" && (
            <section className="swift-card">
              {isMoney ? (
                <p className="hint">货币基金按披露的万份收益和七日年化查看。</p>
              ) : (
                <>
                  <RefreshableTitle
                    title="估算分时"
                    detail={estimateDay ? `${estimateDay} · ${estimateSource} · 估算净值` : "等待估算数据"}
                    loadedAt=""
                    refreshing={detailLoading || refreshingDisclosure}
                    onRefresh={() => void refreshDetail()}
                  />
                  {detail?.estimateFailed && (
                    <p className="note">{estimatePoints.length ? "刷新失败，显示上次估算数据。" : "估算数据刷新失败。"}</p>
                  )}
                  {estimatePoints.length > 0 ? (
                    <>
                      <p className="chart-readout">
                        {estimatePoints.at(-1)?.label}   {estimatePoints.at(-1)?.value.toFixed(4)}
                      </p>
                      {/(QDII|海外|全球|美国|香港|纳斯达克|标普)/.test(`${detail?.name ?? ""} ${detail?.kind ?? ""}`) ? (
                        <LineChart
                          points={estimatePoints}
                          digits={4}
                          height={211}
                          area={false}
                          primary
                          emptyText="数据源未提供该基金的估算分时。"
                        />
                      ) : (
                        <EstimateIntradayChart points={estimateIntraday} height={211} />
                      )}
                    </>
                  ) : (
                    <p className="hint">数据源未提供该基金的估算分时。</p>
                  )}
                </>
              )}
            </section>
          )}

          {(tab === "history" || tab === "returns") && (
            <section className="swift-card">
              <RefreshableTitle
                title={tab === "history" ? "净值走势" : "区间累计收益"}
                loadedAt={loadedAt}
                refreshing={detailLoading || refreshingDisclosure}
                onRefresh={() => void refreshDetail()}
              />
              <div className="history-toolbar">
                <div className="segmented swift-segmented">
                  {PERIODS.map((item) => (
                    <button key={item} className={period === item ? "active" : ""} onClick={() => setPeriod(item)}>
                      {item}
                    </button>
                  ))}
                </div>
                {tab === "history" && !isMoney && Boolean(detail?.history?.accumulated?.length) && (
                  <select value={historyStyle} onChange={(event) => setHistoryStyle(event.target.value as "unit" | "accumulated")}>
                    {HISTORY_STYLES.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                  </select>
                )}
              </div>
              {detail?.history?.degraded && (
                <p className="note">⚠ {detail.history.degradationNote ?? "历史净值接口暂时不可用，当前显示最近披露数据。"}</p>
              )}
              {tab === "returns" ? (
                <>
                  <p className="hint">
                    {isMoney ? "按披露的万份收益复利计算 · 天天基金" : "按披露的日涨跌复利计算 · 天天基金"}
                  </p>
                  {returnPoints.length > 0 && (
                    <p className="chart-readout">
                      {returnPoints.at(-1)?.label}   {formatPercent(returnPoints.at(-1)?.value)}
                    </p>
                  )}
                  <LineChart points={returnPoints} baseline={0} digits={2} height={195} symmetric primary area={false} emptyText="暂无收益数据" />
                </>
              ) : (
                <>
                  <p className="hint">
                    {(isMoney ? "万份收益" : historyStyle === "accumulated" ? "累计净值" : "单位净值")}
                    {" · "}{(historyStyle === "accumulated" ? accumulatedPoints : navPoints).length} 个披露日 · 天天基金
                  </p>
                  {(isMoney || historyStyle === "unit" ? navPoints : accumulatedPoints).at(-1) && (
                    <p className="chart-readout">
                      {(isMoney || historyStyle === "unit" ? navPoints : accumulatedPoints).at(-1)?.label}
                      {"   "}
                      {(isMoney || historyStyle === "unit" ? navPoints : accumulatedPoints).at(-1)?.value.toFixed(4)}
                    </p>
                  )}
                  <LineChart
                    points={isMoney || historyStyle === "unit" ? navPoints : accumulatedPoints}
                    digits={4}
                    height={175}
                    primary
                    area={false}
                    emptyText="暂无净值数据"
                  />
                  <h4 className="recent-title">最近披露</h4>
                  <div className="recent-nav-grid">
                    <div className="recent-nav-row header">
                      <span>净值日期</span>
                      <span>{isMoney ? "万份收益" : "单位净值"}</span>
                      <span>{isMoney ? "七日年化" : "日涨跌"}</span>
                    </div>
                    {visibleNavs.slice(-8).reverse().map((item) => (
                      <div className="recent-nav-row" key={item.day}>
                        <span>{item.day}</span>
                        <span>{item.value.toFixed(4)}</span>
                        <span className={changeTone(isMoney ? item.annualizedRate : item.rate)}>
                          {formatPercent(isMoney ? item.annualizedRate : item.rate)}
                        </span>
                      </div>
                    ))}
                  </div>
                </>
              )}
            </section>
          )}

          {tab === "profile" && (
            <div className="profile-cards">
              <section className="swift-card">
                <RefreshableTitle
                  title="基金档案"
                  loadedAt={loadedAt}
                  refreshing={detailLoading || refreshingDisclosure}
                  onRefresh={() => void refreshDetail()}
                />
                <div className="profile-grid">
                  <div><span>基金类型</span><strong>{detail?.profile?.category ?? "—"}</strong></div>
                  <div><span>基金公司</span><strong>{detail?.profile?.company ?? "—"}</strong></div>
                  <div><span>基金经理</span><strong>{detail?.profile?.managerNames ?? "—"}</strong></div>
                  <div><span>基金规模</span><strong>{detail?.profile?.size != null ? `${formatMoney(detail.profile.size / 100_000_000)} 亿元` : "—"}</strong></div>
                  <div><span>申购状态</span><strong>{detail?.profile?.subscription ?? "—"}</strong></div>
                  <div><span>赎回状态</span><strong>{detail?.profile?.redemption ?? "—"}</strong></div>
                  <div><span>累计净值</span><strong>{detail?.profile?.cumulativeNav?.toFixed(4) ?? "—"}</strong></div>
                  <div><span>申购费率</span><strong>{detail?.profile?.purchaseFee ?? detail?.profile?.originalFee ?? "—"}</strong></div>
                  <div><span>原费率</span><strong>{detail?.profile?.originalFee ?? "—"}</strong></div>
                </div>
                {Boolean(detail?.profile?.recent.length) && (
                  <div className="profile-periods">
                    {detail?.profile?.recent.map((item) => (
                      <div key={item.period}>
                        <span>{item.period}</span>
                        <strong className={changeTone(item.rate)}>{formatPercent(item.rate)}</strong>
                        <em>{item.rank ? `排名 ${item.rank}${item.sample ? `/${item.sample}` : ""}` : "—"}</em>
                      </div>
                    ))}
                  </div>
                )}
              </section>
              <section className="swift-card">
                <RefreshableTitle
                  title="基金经理"
                  loadedAt={loadedAt}
                  refreshing={detailLoading || refreshingDisclosure}
                  onRefresh={() => void refreshDetail()}
                />
                {!detail?.managers?.current.length && !detail?.managers?.tenures.length && (
                  <p className="hint">数据源暂未提供经理档案。</p>
                )}
                <div className="manager-disclosures">
                  {detail?.managers?.current.map((manager) => (
                    <details key={manager.id}>
                      <summary>{manager.name}{manager.since ? ` · ${manager.since} 起` : ""}</summary>
                      {manager.education && <p className="hint">{manager.education}</p>}
                      <p>{manager.resume ?? "简介暂未披露。"}</p>
                    </details>
                  ))}
                </div>
                {Boolean(detail?.managers?.tenures.length) && (
                  <>
                    <h4 className="recent-title">历任区间</h4>
                    <div className="tenure-table">
                      {detail?.managers?.tenures.map((tenure) => (
                        <div key={`${tenure.name}-${tenure.since}`}>
                          <span>{tenure.name}</span>
                          <span>{tenure.since ?? "—"} 至 {tenure.end ?? "现在"}</span>
                          <span className={changeTone(tenure.rate)}>{formatPercent(tenure.rate)}</span>
                        </div>
                      ))}
                    </div>
                  </>
                )}
              </section>
            </div>
          )}

          {tab === "news" && detail?.theme && (
            <ThemeNewsPanel
              code={code}
              theme={detail.theme}
              quoteRate={quoteRate}
              quoteDay={quoteDay}
              estimatePercent={estimatePercent}
              estimateTime={estimateTimeText}
            />
          )}

          {tab === "observation" && (
            <section className="observation-tab">
              {!observation && (
                <div className="empty observation-empty">
                  暂未取得历史净值。观察数据会自动从公开净值生成，请检查数据源或在后台刷新后重试，无需导入。
                </div>
              )}
              {row?.groups.includes("macd") && observation && (
                <MacdObservation key={code} observation={observation} />
              )}
              {row?.groups.includes("red") && observation?.valuation && (
                <RedObservation
                  valuation={observation.valuation}
                  source={observation.source}
                  updatedDay={observation.updatedDay}
                />
              )}
              {row?.groups.includes("red") && (
                <RedIndexPanel compact fundName={row.name} initialCode={indexForFund(row.name)} />
              )}
              {Boolean(observation?.metrics.length) && (
                <div className="observation-metrics">
                  <div className="metric-grid">
                    {observation?.metrics.map((metric) => (
                      <div className="metric-card" key={metric.key}>
                        <span>{metric.label}</span>
                        <strong>{metric.value}</strong>
                        {metric.note && <em>{metric.note}</em>}
                      </div>
                    ))}
                  </div>
                </div>
              )}
              <p className="hint observation-foot">
                {observation
                  ? `观察数据由历史净值自动计算，更新至 ${observation.updatedDay}；后台刷新会继续补齐。`
                  : "观察数据由历史净值自动计算，无需外部导入。"}
              </p>
            </section>
          )}
        </div>



      {selectedStock && <StockDetail name={selectedStock.name} code={selectedStock.code}
        symbol={stockQuoteSymbol(selectedStock)} onClose={() => setSelectedStock(null)} />}
    </div>
  );
}
