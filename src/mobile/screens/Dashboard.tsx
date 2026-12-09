import { useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  chinaTodayText,
  formatDataStamp,
  formatError,
  formatMoney,
  formatPercent,
  formatSigned,
  indexTitle,
  type FundRow,
  type RedIndexBoard
} from "../../api";
import { useMobile } from "../context";
import {
  ActionRow,
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  Chip,
  EmptyState,
  Icon,
  IconButton,
  Page,
  PullHint,
  SectionTitle,
  Segmented
} from "../ui";

type Filter = "all" | "holding" | "macd" | "red";
type RedView = "funds" | "indices";

const FILTERS: { id: Filter; label: string }[] = [
  { id: "all", label: "全部自选" },
  { id: "holding", label: "我的持仓" },
  { id: "macd", label: "MACD 观察" },
  { id: "red", label: "红利观察" }
];

const MACD_BUCKETS = ["优先适配", "适配", "有条件适配", "不推荐"];
const RED_BUCKETS = ["加仓区", "定投区", "持有区", "观察区", "减仓区"];

function tone(value?: number) {
  return value == null || value === 0 ? "flat" : value > 0 ? "up" : "down";
}

function yuan(value?: number, signed = false) {
  if (value == null || !Number.isFinite(value)) return "—";
  return `¥${signed ? formatSigned(value) : formatMoney(value)}`;
}

function hiddenText(hidden: boolean, text: string) {
  return hidden ? "••••" : text;
}

function summaryTone(value?: number) {
  return value == null || value === 0 ? "" : value > 0 ? "up" : "down";
}

function IndexStrip() {
  const { indices, push, selectTab } = useMobile();
  const cards = indices.quotes.slice(0, 3);
  return (
    <section>
      <SectionTitle
        title="市场指数"
        hint={indices.checkedAt ? `更新于 ${formatDataStamp(indices.checkedAt)}` : "北京时间"}
        action={
          <button type="button" className="m-text-link" onClick={() => selectTab("market")}>
            全部
          </button>
        }
      />
      <div className="m-index-strip">
        {cards.length === 0 && (
          <div className="m-index-placeholder">
            {indices.failed ? "指数行情暂不可用" : "正在获取指数行情…"}
          </div>
        )}
        {cards.map((quote) => (
          <button
            type="button"
            className="m-index-card"
            key={quote.index}
            onClick={() => push({ kind: "index", code: quote.index })}
          >
            <span className="m-index-name">{indexTitle(quote.index)}</span>
            <strong>{formatMoney(quote.value)}</strong>
            <span className={`m-index-change ${tone(quote.rate)}`}>
              <b>{formatPercent(quote.rate)}</b>
              <em>{formatSigned(quote.change)}</em>
            </span>
            <small>{formatDataStamp(quote.timestamp)}</small>
          </button>
        ))}
      </div>
    </section>
  );
}

function GroupSummary({ filter, rows }: { filter: "macd" | "red"; rows: FundRow[] }) {
  const held = rows.filter((row) => (row.shares ?? 0) > 0);
  const totalValue = held.reduce((sum, row) => sum + (row.value ?? 0), 0);
  const buckets = filter === "macd" ? MACD_BUCKETS : RED_BUCKETS;
  const countOf = (bucket: string) => rows.filter((row) =>
    filter === "macd" ? row.macdGrade === bucket : row.redLevel === bucket
  ).length;
  const scores = rows
    .map((row) => filter === "macd" ? row.macdScore : row.redTotal)
    .filter((value): value is number => value != null);
  const average = scores.length ? scores.reduce((sum, value) => sum + value, 0) / scores.length : undefined;
  return (
    <Card className="m-group-summary">
      <div className="m-group-stat primary">
        <span>{filter === "macd" ? "观察池" : "红利池"}</span>
        <strong>{rows.length}<small>只</small></strong>
        <em>{filter === "macd" ? "按 MACD 适配度分层" : "按综合估值温度分层"}</em>
      </div>
      <div className="m-group-stat">
        <span>{filter === "macd" ? "平均适配度" : "平均得分"}</span>
        <strong>{average == null ? "—" : average.toFixed(1)}</strong>
        <em>持仓 {held.length} 只 · {yuan(totalValue)}</em>
      </div>
      <div className="m-bucket-row">
        {buckets.map((bucket) => (
          <span className="m-bucket" key={bucket}>{bucket}<b>{countOf(bucket)}</b></span>
        ))}
      </div>
    </Card>
  );
}

function FundCard({
  row,
  observation,
  hidden,
  onOpen,
  onActions
}: {
  row: FundRow;
  observation: boolean;
  hidden: boolean;
  onOpen: () => void;
  onActions: () => void;
}) {
  const timer = useRef<number | undefined>(undefined);
  const longPressed = useRef(false);
  const start = () => {
    longPressed.current = false;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      longPressed.current = true;
      onActions();
    }, 520);
  };
  const clear = () => window.clearTimeout(timer.current);
  const estimateSuperseded = row.estimateRate != null
    && row.navDay === chinaTodayText()
    && !row.estimateFresh;
  if (observation) {
    const red = row.groups.includes("red");
    const score = red ? row.redTotal : row.macdScore;
    const label = red ? row.redLevel : row.macdGrade;
    const advice = red ? row.redAdvice : row.macdRecommendation;
    return (
      <div
        className="m-fund-card observation"
        role="button"
        tabIndex={0}
        onClick={() => { if (!longPressed.current) onOpen(); }}
        onKeyDown={(event) => { if (event.key === "Enter" || event.key === " ") onOpen(); }}
        onPointerDown={start}
        onPointerUp={clear}
        onPointerCancel={clear}
        onPointerLeave={clear}
        onContextMenu={(event) => { event.preventDefault(); onActions(); }}
      >
        <div className="m-fund-main">
          <strong>{row.name}</strong>
          <span>{row.code} · {row.kind}</span>
          <em>{advice || "等待观察数据"}</em>
        </div>
        <div className="m-observation-score">
          <b className={red ? (score != null && score < 0 ? "down" : "") : ""}>{score == null ? "—" : score.toFixed(1)}</b>
          <span>{red ? "综合得分" : "适配度"}</span>
          {label && <i>{label}</i>}
        </div>
        <button type="button" className="m-card-more" aria-label="更多操作" onClick={(event) => {
          event.stopPropagation();
          onActions();
        }}>
          <Icon name="more" size={18} />
        </button>
      </div>
    );
  }
  return (
    <div
      className="m-fund-card"
      role="button"
      tabIndex={0}
      onClick={() => { if (!longPressed.current) onOpen(); }}
      onKeyDown={(event) => { if (event.key === "Enter" || event.key === " ") onOpen(); }}
      onPointerDown={start}
      onPointerUp={clear}
      onPointerCancel={clear}
      onPointerLeave={clear}
      onContextMenu={(event) => { event.preventDefault(); onActions(); }}
    >
      <div className="m-fund-main">
        <div className="m-fund-name">
          <strong>{row.name}</strong>
          {row.groups.length > 0 && <span className="m-group-dot" title="观察组" />}
        </div>
        <span>{row.code} · {row.kind}</span>
        <div className="m-fund-tags">
          {row.groups.includes("macd") && <i>MACD</i>}
          {row.groups.includes("red") && <i className="red">红利</i>}
          {row.estimateSource && <i>{row.estimateSource}</i>}
          {estimateSuperseded && <i>估算已失效</i>}
          {row.exclusion && <i>{row.exclusion}</i>}
        </div>
      </div>
      <div className="m-fund-value">
        <b>{row.value == null ? "—" : hidden ? "••••" : yuan(row.value)}</b>
        <span className={`${tone(row.estimateRate)}${estimateSuperseded ? " m-stale" : ""}`}>{formatPercent(row.estimateRate)}</span>
        <small className={tone(row.dayProfit)}>{hidden ? "••••" : yuan(row.dayProfit, true)}</small>
      </div>
      <button type="button" className="m-card-more" aria-label="更多操作" onClick={(event) => {
        event.stopPropagation();
        onActions();
      }}>
        <Icon name="more" size={18} />
      </button>
    </div>
  );
}

function RedIndexPreview({ onOpen }: { onOpen: () => void }) {
  const [board, setBoard] = useState<RedIndexBoard | null>(null);
  const [failed, setFailed] = useState("");
  useEffect(() => {
    let active = true;
    api.redIndexValuation()
      .then((value) => { if (active) setBoard(value); })
      .catch((reason) => { if (active) setFailed(formatError(reason)); });
    return () => { active = false; };
  }, []);
  return (
    <Card className="m-red-preview">
      <SectionTitle
        title="红利指数估值"
        hint={board ? `截至 ${board.asOf}` : "正在读取"}
        action={<button type="button" className="m-text-link" onClick={onOpen}>完整指数</button>}
      />
      {failed && <Banner tone="warn">{failed}</Banner>}
      {!board && !failed && <div className="m-inline-loading">正在读取官方估值…</div>}
      {board?.indices.slice(0, 4).map((index) => (
        <button type="button" className="m-red-preview-row" key={index.code} onClick={onOpen}>
          <span>
            <b>{index.name}</b>
            <small>{index.code} · {index.temperatureLabel}</small>
          </span>
          <i style={{ width: `${index.temperature ?? 0}%` }} />
          <strong>{index.temperature == null ? "—" : index.temperature.toFixed(1)}°</strong>
        </button>
      ))}
    </Card>
  );
}

export default function DashboardScreen() {
  const {
    board,
    indices,
    loading,
    refreshing,
    refresh,
    push,
    toast,
    updateBoard
  } = useMobile();
  const [filter, setFilter] = useState<Filter>(() => {
    const value = localStorage.getItem("funddesk.mobile.filter");
    return value === "holding" || value === "macd" || value === "red" ? value : "all";
  });
  const [redView, setRedView] = useState<RedView>("funds");
  const [hidden, setHidden] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [actionFund, setActionFund] = useState<FundRow | null>(null);
  const [groupDraft, setGroupDraft] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const pullStart = useRef<number | null>(null);

  const rows = useMemo(() => {
    if (filter === "holding") return board.rows.filter((row) => (row.shares ?? 0) > 0);
    if (filter === "macd") return board.rows.filter((row) => row.groups.includes("macd"));
    if (filter === "red") return board.rows.filter((row) => row.groups.includes("red"));
    return board.rows;
  }, [board.rows, filter]);

  const searchRows = useMemo(() => {
    const key = query.trim().toUpperCase().replace(/\s+/g, "");
    if (!key) return board.rows.slice(0, 8);
    return board.rows.filter((row) => row.code.includes(key) || row.name.toUpperCase().includes(key));
  }, [board.rows, query]);

  const selectFilter = (next: Filter) => {
    setFilter(next);
    localStorage.setItem("funddesk.mobile.filter", next);
  };

  const openActions = (row: FundRow) => {
    setActionFund(row);
    setGroupDraft(row.groups);
  };

  const saveGroups = async () => {
    if (!actionFund || busy) return;
    setBusy(true);
    try {
      const next = await api.setGroups(actionFund.code, groupDraft);
      updateBoard(next);
      toast("观察分组已更新");
      setActionFund(null);
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const removeFund = async () => {
    if (!actionFund || busy) return;
    if (!window.confirm(`从看板移除「${actionFund.name}」？持仓和观察记录也会删除。`)) return;
    setBusy(true);
    try {
      updateBoard(await api.removeFund(actionFund.code));
      toast("基金已移除");
      setActionFund(null);
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const observation = filter === "macd" || filter === "red";
  const summary = board.summary;
  const closure = summary.estimateHealth.marketClosure;
  const dayLabel = closure ? "最近交易日收益" : "当日收益";

  return (
    <Page className={`m-dashboard ${hidden ? "hide-money" : ""}`}>
      <AppBar
        title="基金看板"
        subtitle={`${board.settings.refreshInterval} 秒前台刷新 · 更新 ${board.updatedAt.slice(11, 16)}`}
        actions={
          <>
            <IconButton icon={hidden ? "eyeOff" : "eye"} label={hidden ? "显示金额" : "隐藏金额"} onClick={() => setHidden((value) => !value)} />
            <IconButton icon="search" label="搜索自选" onClick={() => setSearchOpen(true)} />
            <IconButton icon="refresh" label="刷新行情" onClick={() => void refresh()} disabled={refreshing} primary />
          </>
        }
      />
      <div
        className="m-scroll"
        ref={scrollRef}
        onTouchStart={(event) => {
          pullStart.current = scrollRef.current?.scrollTop === 0 ? event.touches[0]?.clientY ?? null : null;
        }}
        onTouchEnd={(event) => {
          const start = pullStart.current;
          pullStart.current = null;
          if (start == null) return;
          const end = event.changedTouches[0]?.clientY ?? start;
          if (end - start > 72) void refresh();
        }}
      >
        <div className="m-container">
          <section className="m-hero" aria-label="全部持仓汇总">
            <div className="m-hero-head">
              <span><Icon name="wallet" size={15} />持有金额</span>
              <em>{summary.missingCount > 0 ? `${summary.missingCount} 只待更新` : "按最近最新净值"}</em>
            </div>
            <strong className="m-hero-value">{hiddenText(hidden, yuan(summary.value))}</strong>
            <div className="m-hero-meta">
              <span>{dayLabel}<b className={summaryTone(summary.dayProfit)}>{hidden ? "••••" : yuan(summary.dayProfit, true)}</b></span>
              <span>持有收益<b className={summaryTone(summary.profit)}>{hidden ? "••••" : yuan(summary.profit, true)}</b></span>
            </div>
            <div className="m-hero-foot">
              <span>覆盖 {summary.coveredCount}/{summary.holdingCount} 只</span>
              <span>盘中估算 {summary.estimatedCount} 只</span>
              <span>{summary.dayProfitDay ?? "等待行情"}</span>
            </div>
          </section>

          <div className="m-metric-grid">
            <div className="m-metric-card">
              <span>总成本</span>
              <b>{hiddenText(hidden, yuan(summary.totalCost))}</b>
              <em>{summary.costCount}/{summary.holdingCount} 只</em>
            </div>
            <div className="m-metric-card">
              <span>持有收益率</span>
              <b className={summaryTone(summary.profitRate)}>{formatPercent(summary.profitRate)}</b>
              <em>{summary.profitCount}/{summary.holdingCount} 只</em>
            </div>
            <div className="m-metric-card">
              <span>自选数量</span>
              <b>{board.counts.all} 只</b>
              <em>持仓 {board.counts.holding} 只</em>
            </div>
          </div>

          <div className="m-filter-row" role="tablist" aria-label="看板筛选">
            {FILTERS.map((item) => (
              <Chip key={item.id} active={filter === item.id} onClick={() => selectFilter(item.id)}>
                {item.label}
                <b>{item.id === "all" ? board.counts.all : item.id === "holding" ? board.counts.holding : item.id === "macd" ? board.counts.macd : board.counts.red}</b>
              </Chip>
            ))}
          </div>

          {filter === "red" && (
            <Segmented
              value={redView}
              options={[
                { value: "funds", label: "红利基金" },
                { value: "indices", label: "红利指数" }
              ]}
              onChange={(value) => setRedView(value)}
            />
          )}

          <IndexStrip />

          {filter !== "red" || redView === "funds" ? (
            <>
              {observation && <GroupSummary filter={filter as "macd" | "red"} rows={rows} />}
              <SectionTitle
                title={observation ? "观察基金" : filter === "holding" ? "我的持仓" : "我的自选"}
                hint={`${rows.length} 只`}
                action={
                  <div className="m-section-actions">
                    <button type="button" className="m-text-link" onClick={() => push({
                      kind: "add-fund",
                      group: filter === "macd" || filter === "red" ? filter : undefined
                    })}>
                      添加
                    </button>
                    {filter === "red" && (
                      <button type="button" className="m-text-link" onClick={() => push({ kind: "red-index" })}>
                        红利指数
                      </button>
                    )}
                    <button type="button" className="m-text-link" onClick={() => push({ kind: "table" })}>
                      表格视图
                    </button>
                  </div>
                }
              />
              {loading && rows.length === 0 && <div className="m-inline-loading">正在读取看板…</div>}
              {!loading && rows.length === 0 && (
                <EmptyState
                  title={filter === "holding" ? "还没有持仓" : observation ? "观察组还是空的" : "看板还是空的"}
                  body="可以添加基金、编辑持仓，或从电脑端导入完整备份。"
                  icon="dashboard"
                >
                  <Button variant="primary" icon="plus" onClick={() => push({
                    kind: "add-fund",
                    group: filter === "macd" || filter === "red" ? filter : undefined
                  })}>添加基金</Button>
                  <Button icon="download" onClick={() => push({ kind: "data" })}>导入备份</Button>
                </EmptyState>
              )}
              <div className="m-fund-list">
                {rows.map((row) => (
                  <FundCard
                    key={row.code}
                    row={row}
                    observation={observation}
                    hidden={hidden}
                    onOpen={() => push({ kind: "fund", code: row.code })}
                    onActions={() => openActions(row)}
                  />
                ))}
              </div>
              {rows.length > 0 && (
                <button type="button" className="m-view-more" onClick={() => push({ kind: "table" })}>
                  <Icon name="table" size={16} />查看全部 {board.rows.length} 只 · 表格视图
                </button>
              )}
            </>
          ) : (
            <div className="m-stack">
              <RedIndexPreview onOpen={() => push({ kind: "red-index" })} />
              <Card className="m-red-explainer">
                <Icon name="red" size={22} />
                <div>
                  <b>红利指数是独立观察面板</b>
                  <p>四只指数的温度、PE/PB、股息率、股债利差和 RSI 回测可在完整页面查看，并可导出海报。</p>
                </div>
              </Card>
            </div>
          )}

          <PullHint refreshing={refreshing} />
          {indices.failed && <Banner tone="warn">指数刷新失败，当前显示上次行情。</Banner>}
          {indices.incomplete && <Banner tone="warn">部分指数未更新；其他数据仍可正常使用。</Banner>}
        </div>
      </div>

      <BottomSheet
        open={searchOpen}
        onClose={() => { setSearchOpen(false); setQuery(""); }}
        title="搜索自选"
        subtitle={`看板中已有 ${board.rows.length} 只基金`}
      >
        <label className="m-search-box">
          <Icon name="search" size={18} />
          <input
            autoFocus
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="输入基金代码或名称"
          />
          {query && <button type="button" aria-label="清空" onClick={() => setQuery("")}><Icon name="close" size={16} /></button>}
        </label>
        <div className="m-search-list">
          {searchRows.map((row) => (
            <button
              type="button"
              key={row.code}
              className="m-search-row"
              onClick={() => {
                setSearchOpen(false);
                setQuery("");
                push({ kind: "fund", code: row.code });
              }}
            >
              <span className="m-search-code">{row.code.slice(0, 2)}</span>
              <span className="m-search-copy"><b>{row.name}</b><small>{row.code} · {row.kind}</small></span>
              <span className={tone(row.estimateRate)}>{formatPercent(row.estimateRate)}</span>
            </button>
          ))}
          {searchRows.length === 0 && <div className="m-inline-loading">没有匹配的自选基金。</div>}
        </div>
      </BottomSheet>

      <BottomSheet
        open={Boolean(actionFund)}
        onClose={() => setActionFund(null)}
        title={actionFund?.name ?? "基金操作"}
        subtitle={actionFund ? `${actionFund.code} · ${actionFund.kind}` : undefined}
      >
        {actionFund && (
          <div className="m-stack">
            <div className="m-action-list">
              <ActionRow icon="next" title="查看基金详情" onClick={() => {
                const code = actionFund.code;
                setActionFund(null);
                push({ kind: "fund", code });
              }} />
              <ActionRow icon="edit" title="编辑持仓" subtitle="份额与每份成本" onClick={() => {
                const code = actionFund.code;
                setActionFund(null);
                push({ kind: "holding", code });
              }} />
              {actionFund.groups.includes("red") && (
                <ActionRow icon="temperature" title="生成温度卡" onClick={() => {
                  const code = actionFund.code;
                  setActionFund(null);
                  push({ kind: "temperature", code });
                }} />
              )}
              <ActionRow icon="table" title="表格视图与排序" onClick={() => {
                setActionFund(null);
                push({ kind: "table" });
              }} />
              <ActionRow icon="trash" title="移除基金" danger onClick={() => void removeFund()} />
            </div>
            <Card className="m-group-editor">
              <SectionTitle title="观察分组" hint="可同时加入两组" />
              <label className="m-check-row">
                <input
                  type="checkbox"
                  checked={groupDraft.includes("macd")}
                  onChange={(event) => setGroupDraft((current) =>
                    event.target.checked ? [...current, "macd"] : current.filter((item) => item !== "macd")
                  )}
                />
                <span><b>MACD 观察</b><small>计算净值趋势、金叉死叉与策略回测</small></span>
              </label>
              <label className="m-check-row">
                <input
                  type="checkbox"
                  checked={groupDraft.includes("red")}
                  onChange={(event) => setGroupDraft((current) =>
                    event.target.checked ? [...current, "red"] : current.filter((item) => item !== "red")
                  )}
                />
                <span><b>红利观察</b><small>计算估值锚、股息率与指数温度</small></span>
              </label>
              <Button variant="primary" block disabled={busy} onClick={() => void saveGroups()}>
                {busy ? "正在保存…" : "保存观察分组"}
              </Button>
            </Card>
          </div>
        )}
      </BottomSheet>
    </Page>
  );
}
