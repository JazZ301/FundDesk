import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent
} from "react";
import {
  api,
  COLUMN_TITLES,
  formatError,
  formatInputDecimal,
  formatMoney,
  formatPercent,
  formatSigned,
  isNative,
  type FundRow,
  type StockHistory,
  type StockHistoryRange
} from "../../api";
import { LineChart } from "../../chart";
import { MOBILE_REFRESH_SECONDS } from "../config";
import { useMobile } from "../context";
import { readCached } from "../readCache";
import {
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
  SectionTitle,
  Segmented,
  Spinner
} from "../ui";
import {
  RECOMMENDED_COLUMN_ORDER,
  RECOMMENDED_VISIBLE_COLUMNS,
  SORTS,
  configurableColumns,
  displayedColumns,
  nextSort,
  persistTableLayout,
  reorderColumnDraft,
  sortFundRows,
  type SortKey,
  type TableSort
} from "../tableModel";

function tone(value?: number) {
  return value == null || value === 0 ? "flat" : value > 0 ? "up" : "down";
}

function columnText(row: FundRow, column: string): string {
  switch (column) {
    case "name": return row.name;
    case "code": return row.code;
    case "estimateRate": return formatPercent(row.estimateRate);
    case "dayProfit": return formatSigned(row.dayProfit);
    case "value": return formatMoney(row.value);
    case "profit": return formatSigned(row.profit);
    case "profitRate": return formatPercent(row.profitRate);
    case "estimateTime": return row.estimateTime?.slice(0, 5) ?? "—";
    case "nav": return row.nav == null ? "—" : row.nav.toFixed(4);
    case "navDate": return row.navDay ?? "—";
    case "navRate": return formatPercent(row.navRate);
    case "estimate": return row.estimateValue == null ? "—" : row.estimateValue.toFixed(4);
    default: return String(row[column as keyof FundRow] ?? "—");
  }
}

function RatePill({ value }: { value?: number }) {
  return <span className={`m-rate-pill ${tone(value)}`}>{formatPercent(value)}</span>;
}

type ColumnDrag = { column: string; startY: number; active: boolean };
type FundDrag = {
  code: string;
  startY: number;
  active: boolean;
  target?: string;
  after: boolean;
};

export function TableScreen() {
  const { board, back, push, updateBoard, refresh, refreshing, toast } = useMobile();
  const [sort, setSort] = useState<TableSort>(null);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [optionsMode, setOptionsMode] = useState<"columns" | "sort">("columns");
  const [visibleDraft, setVisibleDraft] = useState(board.visibleColumns);
  const [columnDraft, setColumnDraft] = useState(board.columns);
  const [busy, setBusy] = useState(false);
  const [draggingColumn, setDraggingColumn] = useState<string | null>(null);
  const [dragOverColumn, setDragOverColumn] = useState<string | null>(null);
  const columnDrag = useRef<ColumnDrag | null>(null);
  const [draggingFund, setDraggingFund] = useState<string | null>(null);
  const [fundDrop, setFundDrop] = useState<{ code: string; after: boolean } | null>(null);
  const fundDrag = useRef<FundDrag | null>(null);
  const suppressFundClick = useRef(false);
  const suppressFundClickTimer = useRef<number | null>(null);

  useEffect(() => {
    if (optionsOpen) return;
    setVisibleDraft(board.visibleColumns);
    setColumnDraft(board.columns);
  }, [board.visibleColumns, board.columns, optionsOpen]);

  useEffect(() => () => {
    if (suppressFundClickTimer.current != null) {
      window.clearTimeout(suppressFundClickTimer.current);
    }
  }, []);

  const rows = useMemo(() => sortFundRows(board.rows, sort), [board.rows, sort]);
  const visible = displayedColumns(columnDraft, visibleDraft);
  const otherColumns = visible.filter((column) => column !== "name");
  const settingsColumns = configurableColumns(columnDraft);
  const sortLabel = sort
    ? `${SORTS.find((item) => item.key === sort.key)?.label ?? sort.key} ${sort.direction < 0 ? "↓" : "↑"}`
    : "排序";

  const toggleColumn = (column: string) => {
    setVisibleDraft((current) => {
      if (current.includes(column)) {
        if (current.length <= 1) return current;
        return current.filter((item) => item !== column);
      }
      return [...current, column];
    });
  };

  const openOptions = (mode: "columns" | "sort") => {
    setVisibleDraft(board.visibleColumns);
    setColumnDraft(board.columns);
    setOptionsMode(mode);
    setOptionsOpen(true);
  };

  const saveOptions = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const next = await persistTableLayout(api, columnDraft, visibleDraft);
      updateBoard(next);
      toast("列设置已保存");
      setOptionsOpen(false);
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const restoreRecommendedColumns = () => {
    const available = new Set(board.columns);
    const recommended = RECOMMENDED_COLUMN_ORDER.filter((column) => available.has(column));
    setColumnDraft([
      ...recommended,
      ...board.columns.filter((column) => !recommended.includes(column))
    ]);
    setVisibleDraft(RECOMMENDED_VISIBLE_COLUMNS.filter((column) => available.has(column)));
  };

  const startColumnDrag = (event: ReactPointerEvent<HTMLButtonElement>, column: string) => {
    if (busy) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture?.(event.pointerId);
    columnDrag.current = { column, startY: event.clientY, active: false };
    setDraggingColumn(column);
    setDragOverColumn(null);
  };

  const columnDropAt = (source: string, clientX: number, clientY: number) => {
    const row = (document.elementFromPoint?.(clientX, clientY) as HTMLElement | null)
      ?.closest<HTMLElement>("[data-column-row]");
    const target = row?.dataset.columnRow;
    if (!row || !target || target === source) return null;
    const rect = row.getBoundingClientRect();
    return {
      target,
      after: clientY > rect.top + rect.height / 2
    };
  };

  const moveColumnDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const drag = columnDrag.current;
    if (!drag) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 6) return;
      drag.active = true;
    }
    const sheet = document.querySelector<HTMLElement>(".m-sheet");
    if (sheet && typeof sheet.scrollBy === "function") {
      const rect = sheet.getBoundingClientRect();
      if (event.clientY < rect.top + 54) sheet.scrollBy({ top: -14 });
      else if (event.clientY > rect.bottom - 54) sheet.scrollBy({ top: 14 });
    }
    const drop = columnDropAt(drag.column, event.clientX, event.clientY);
    if (!drop) {
      setDragOverColumn(null);
      return;
    }
    setColumnDraft((current) => reorderColumnDraft(current, drag.column, drop.target, drop.after));
    setDragOverColumn(drop.target);
  };

  const cancelColumnDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    columnDrag.current = null;
    setDraggingColumn(null);
    setDragOverColumn(null);
  };

  const finishColumnDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const drag = columnDrag.current;
    if (
      drag
      && (drag.active || Math.abs(event.clientY - drag.startY) >= 6)
    ) {
      const drop = columnDropAt(drag.column, event.clientX, event.clientY);
      if (drop) {
        setColumnDraft((current) => reorderColumnDraft(current, drag.column, drop.target, drop.after));
      }
    }
    cancelColumnDrag(event);
  };

  const startFundDrag = (event: ReactPointerEvent<HTMLButtonElement>, code: string) => {
    if (busy || sort) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture?.(event.pointerId);
    fundDrag.current = { code, startY: event.clientY, active: false, after: false };
    setDraggingFund(code);
    setFundDrop(null);
  };

  const fundDropAt = (source: string, clientX: number, clientY: number) => {
    const row = (document.elementFromPoint?.(clientX, clientY) as HTMLElement | null)
      ?.closest<HTMLElement>("[data-fund-code]");
    const target = row?.dataset.fundCode;
    if (!row || !target || target === source) return null;
    const rect = row.getBoundingClientRect();
    return {
      target,
      after: clientY >= rect.top + rect.height / 2
    };
  };

  const moveFundDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const drag = fundDrag.current;
    if (!drag) return;
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 6) return;
      drag.active = true;
    }
    const scroller = document.querySelector<HTMLElement>(".m-table-page .m-scroll");
    if (scroller && typeof scroller.scrollBy === "function") {
      const rect = scroller.getBoundingClientRect();
      if (event.clientY < rect.top + 54) scroller.scrollBy({ top: -14 });
      else if (event.clientY > rect.bottom - 54) scroller.scrollBy({ top: 14 });
    }
    const drop = fundDropAt(drag.code, event.clientX, event.clientY);
    if (!drop) {
      drag.target = undefined;
      setFundDrop(null);
      return;
    }
    drag.target = drop.target;
    drag.after = drop.after;
    setFundDrop({ code: drop.target, after: drop.after });
  };

  const cancelFundDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    fundDrag.current = null;
    setDraggingFund(null);
    setFundDrop(null);
  };

  const finishFundDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const drag = fundDrag.current;
    if (
      drag
      && (drag.active || Math.abs(event.clientY - drag.startY) >= 6)
      && !drag.target
    ) {
      const drop = fundDropAt(drag.code, event.clientX, event.clientY);
      if (drop) {
        drag.active = true;
        drag.target = drop.target;
        drag.after = drop.after;
      }
    }
    cancelFundDrag(event);
    if (!drag?.active || !drag.target) return;
    suppressFundClick.current = true;
    if (suppressFundClickTimer.current != null) {
      window.clearTimeout(suppressFundClickTimer.current);
    }
    suppressFundClickTimer.current = window.setTimeout(() => {
      suppressFundClick.current = false;
    }, 400);
    setBusy(true);
    void api.moveFund(
      drag.code,
      drag.target,
      drag.after,
      board.rows.map((row) => row.code)
    ).then((next) => {
      updateBoard(next);
      toast("基金顺序已更新");
    }).catch((reason) => {
      toast(formatError(reason));
    }).finally(() => {
      setBusy(false);
    });
  };

  const chooseSort = (key: SortKey | null) => {
    const next = key ? nextSort(sort, key) : null;
    setSort(next);
    setOptionsOpen(false);
    if (!next) {
      toast("已切换为添加顺序");
      return;
    }
    const label = SORTS.find((item) => item.key === next.key)?.label ?? next.key;
    toast(`已按${label}${next.direction < 0 ? "从高到低" : "从低到高"}排序`);
  };

  return (
    <Page className="m-table-page">
      <AppBar
        title="完整表格"
        subtitle={refreshing
          ? "正在刷新行情…"
          : `${rows.length} 只 · ${board.updatedAt.slice(11, 16)} 更新${sort ? ` · ${sortLabel}` : ""}`}
        onBack={back}
        actions={
          <IconButton
            icon="refresh"
            label="刷新行情"
            onClick={() => void refresh()}
            disabled={refreshing}
            primary
          />
        }
        compact
      />
      <div className="m-scroll">
        <div className="m-container wide">
          <div className="m-table-toolbar">
            <span>{rows.length} 只基金</span>
            <div>
              <button type="button" className="m-table-tool" onClick={() => openOptions("columns")}>
                <Icon name="sliders" size={14} />列设置
              </button>
              <button type="button" className={`m-table-tool${sort ? " active" : ""}`} onClick={() => openOptions("sort")}>
                <Icon name="sort" size={14} />{sortLabel}
              </button>
              <button type="button" className="m-table-tool" onClick={back}>
                <Icon name="cards" size={14} />卡片
              </button>
            </div>
          </div>
          <div className="m-table-wrap">
            <table className="m-fund-table">
              <thead>
                <tr>
                  <th className="sticky-column">{COLUMN_TITLES.name}</th>
                  {otherColumns.map((column) => (
                    <th key={column}>
                      <button
                        type="button"
                        onClick={() => {
                          const key = SORTS.find((sort) => sort.key === column)?.key;
                          if (!key) return;
                          setSort(nextSort(sort, key));
                        }}
                      >
                        {COLUMN_TITLES[column] ?? column}
                        {sort?.key === column && <Icon name={sort.direction > 0 ? "up" : "down"} size={11} />}
                      </button>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => (
                  <tr
                    key={row.code}
                    data-fund-code={row.code}
                    className={[
                      draggingFund === row.code ? "dragging" : "",
                      fundDrop?.code === row.code ? (fundDrop.after ? "drop-after" : "drop-before") : ""
                    ].join(" ")}
                    onClick={() => {
                      if (suppressFundClick.current) {
                        suppressFundClick.current = false;
                        return;
                      }
                      push({ kind: "fund", code: row.code });
                    }}
                  >
                    <td className="sticky-column">
                      <div className="m-table-name-wrap">
                        {!sort && (
                          <button
                            type="button"
                            className="m-fund-grip"
                            aria-label={`拖动${row.name}调整顺序`}
                            onPointerDown={(event) => startFundDrag(event, row.code)}
                            onPointerMove={moveFundDrag}
                            onPointerUp={finishFundDrag}
                            onPointerCancel={cancelFundDrag}
                            onClick={(event) => event.stopPropagation()}
                          >
                            <Icon name="grip" size={15} />
                          </button>
                        )}
                        <div className="m-table-name">
                          <b>{row.name}</b>
                          <small>{row.code}</small>
                        </div>
                      </div>
                    </td>
                    {otherColumns.map((column) => (
                      <td key={column} className={
                        ["estimateRate", "navRate"].includes(column)
                          ? "m-rate-cell"
                          : ["dayProfit", "profit", "profitRate"].includes(column)
                            ? tone(row[column as keyof FundRow] as number)
                            : ""
                      }>
                        {["estimateRate", "navRate"].includes(column)
                          ? <RatePill value={row[column as keyof FundRow] as number | undefined} />
                          : columnText(row, column)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
            {rows.length === 0 && <div className="m-table-empty">看板中没有基金。</div>}
          </div>
          <p className="m-chart-note">
            {sort
              ? `前台每 ${MOBILE_REFRESH_SECONDS} 秒自动刷新；点表头或排序按钮可切换字段和方向，切换为添加顺序后可拖动基金行。`
              : `前台每 ${MOBILE_REFRESH_SECONDS} 秒自动刷新；拖动基金行左侧手柄调整顺序，横向滑动查看其余字段。`}
          </p>
        </div>
      </div>

      <BottomSheet
        open={optionsOpen}
        onClose={() => setOptionsOpen(false)}
        title="列与排序"
        subtitle={optionsMode === "columns"
          ? "拖动左侧手柄调整列顺序，选择需要显示的字段"
          : "选择排序字段；再次选择同一字段可切换方向"}
        footer={optionsMode === "columns"
          ? <Button variant="primary" block disabled={busy} onClick={() => void saveOptions()}>{busy ? "正在保存…" : "保存设置"}</Button>
          : undefined}
      >
        <Segmented
          value={optionsMode}
          options={[
            { value: "columns", label: "显示列" },
            { value: "sort", label: "排序" }
          ]}
          onChange={setOptionsMode}
        />
        {optionsMode === "columns" && (
          <>
            <div className="m-column-hint">
              <span>推荐顺序：涨跌、金额在前</span>
              <button type="button" onClick={restoreRecommendedColumns}>恢复推荐顺序</button>
            </div>
            <div className="m-column-list">
              {settingsColumns.map((column, index) => (
                <div
                  className={[
                    "m-column-row",
                    draggingColumn === column ? "dragging" : "",
                    dragOverColumn === column ? "drag-over" : ""
                  ].join(" ")}
                  data-column-row={column}
                  key={column}
                >
                  <button
                    type="button"
                    className="m-drag-grip"
                    aria-label={`拖动${COLUMN_TITLES[column] ?? column}调整顺序`}
                    onPointerDown={(event) => startColumnDrag(event, column)}
                    onPointerMove={moveColumnDrag}
                    onPointerUp={finishColumnDrag}
                    onPointerCancel={cancelColumnDrag}
                    onKeyDown={(event) => {
                      if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
                      event.preventDefault();
                      const direction = event.key === "ArrowUp" ? -1 : 1;
                      const target = settingsColumns[index + direction];
                      if (!target) return;
                      setColumnDraft((current) =>
                        reorderColumnDraft(current, column, target, direction > 0)
                      );
                    }}
                  >
                    <Icon name="grip" size={16} />
                  </button>
                  <label>
                    <input
                      type="checkbox"
                      checked={column === "name" || visibleDraft.includes(column)}
                      disabled={column === "name"}
                      onChange={() => toggleColumn(column)}
                    />
                    <span>{COLUMN_TITLES[column] ?? column}</span>
                  </label>
                </div>
              ))}
            </div>
          </>
        )}
        {optionsMode === "sort" && (
          <div className="m-sort-list">
            <button
              type="button"
              className={!sort ? "active" : ""}
              onClick={() => chooseSort(null)}
            >
              <span>添加顺序</span>
              <b>{!sort ? "当前 · 拖动基金行调整" : "手动顺序"}</b>
            </button>
            {SORTS.map((item) => (
              <button
                type="button"
                key={item.key}
                className={sort?.key === item.key ? "active" : ""}
                onClick={() => chooseSort(item.key)}
              >
                <span>{item.label}</span>
                <b>{sort?.key === item.key
                  ? `${sort.direction < 0 ? "从高到低" : "从低到高"} · 再点切换`
                  : "从高到低"}</b>
              </button>
            ))}
          </div>
        )}
      </BottomSheet>
    </Page>
  );
}

export function AddFundScreen({ group }: { group?: "macd" | "red" }) {
  const { board, back, updateBoard, toast } = useMobile();
  const [query, setQuery] = useState("");
  const [groupChoice, setGroupChoice] = useState<"none" | "macd" | "red">(group ?? "none");
  const [results, setResults] = useState<{ code: string; name: string; kind: string }[]>([]);
  const [searching, setSearching] = useState(false);
  const [adding, setAdding] = useState("");
  const [error, setError] = useState("");
  const existing = new Set(board.rows.map((row) => row.code));

  useEffect(() => {
    const keyword = query.trim();
    if (!keyword) {
      setResults([]);
      return;
    }
    const timer = window.setTimeout(() => {
      setSearching(true);
      api.searchFunds(keyword)
        .then((value) => {
          setResults(value);
          setError("");
        })
        .catch((reason) => setError(formatError(reason)))
        .finally(() => setSearching(false));
    }, 320);
    return () => window.clearTimeout(timer);
  }, [query]);

  const add = async (code: string) => {
    if (adding) return;
    setAdding(code);
    try {
      const next = await api.addFund(code, groupChoice === "none" ? null : groupChoice);
      updateBoard(next);
      toast(groupChoice === "none"
        ? (isNative ? "基金已加入看板" : "基金已加入工作区，尚未同步到云端")
        : "基金已加入工作区，观察数据会在后台计算，尚未同步到云端");
      back();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setAdding("");
    }
  };

  return (
    <Page>
      <AppBar title="添加基金" subtitle="代码或名称搜索公开基金目录" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <label className="m-search-box large">
            <Icon name="search" size={20} />
            <input autoFocus value={query} onChange={(event) => setQuery(event.target.value)} placeholder="例如 005693、红利低波" />
            {query && <button type="button" aria-label="清空" onClick={() => setQuery("")}><Icon name="close" size={17} /></button>}
          </label>
          <div className="m-chip-row">
            <Chip active={groupChoice === "none"} onClick={() => setGroupChoice("none")}>只加自选</Chip>
            <Chip active={groupChoice === "macd"} onClick={() => setGroupChoice("macd")}>加入 MACD 观察</Chip>
            <Chip active={groupChoice === "red"} onClick={() => setGroupChoice("red")}>加入红利观察</Chip>
          </div>
          {groupChoice !== "none" && (
            <Banner icon="info">加入观察组后，净值上升趋势、MACD 或红利估值会在后台计算；返回看板后自动出现。</Banner>
          )}
          {error && <Banner tone="error">{error}</Banner>}
          {searching && <Spinner label="正在搜索基金目录…" />}
          {!searching && !query.trim() && (
            <Card className="m-add-guide">
              <Icon name="search" size={24} />
              <div>
                <b>搜索全市场基金</b>
                <p>可以输入六位基金代码、名称或拼音首字母。添加后可编辑份额与每份成本。</p>
                <small>基金目录来自公开数据源，搜索不到时请检查代码或换一个名称。</small>
              </div>
            </Card>
          )}
          <div className="m-search-list">
            {results.map((result) => {
              const added = existing.has(result.code);
              return (
                <button
                  type="button"
                  className="m-search-row"
                  key={result.code}
                  disabled={added || Boolean(adding)}
                  onClick={() => void add(result.code)}
                >
                  <span className="m-search-code">{result.code.slice(0, 2)}</span>
                  <span className="m-search-copy"><b>{result.name}</b><small>{result.code} · {result.kind}</small></span>
                  <span className={`m-search-add ${added ? "added" : ""}`}>
                    {added ? "已在看板" : adding === result.code ? "添加中…" : "添加"}
                  </span>
                </button>
              );
            })}
            {!searching && query.trim() && results.length === 0 && !error && (
              <EmptyState icon="search" title="没有找到基金" body="请确认六位代码是否正确，或换一个名称再试。" />
            )}
          </div>
        </div>
      </div>
    </Page>
  );
}

export function HoldingEditorScreen({ code }: { code: string }) {
  const { board, back, updateBoard, toast } = useMobile();
  const row = board.rows.find((item) => item.code === code);
  const initialShares = formatInputDecimal(row?.shares, 2);
  const initialCost = formatInputDecimal(row?.cost, 4);
  const [shares, setShares] = useState(initialShares);
  const [cost, setCost] = useState(initialCost);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const nav = row?.estimateValue ?? row?.nav;

  if (!row) {
    return (
      <Page>
        <AppBar title="编辑持仓" onBack={back} compact />
        <EmptyState icon="warning" title="基金不在看板中" body="它可能已被移除，请返回后刷新。" />
      </Page>
    );
  }

  const sharesNumber = Number(shares);
  const costNumber = Number(cost);
  const sharesTouched = shares !== initialShares;
  const costTouched = cost !== initialCost;
  const validShares = shares === "" || (Number.isFinite(sharesNumber) && sharesNumber >= 0);
  const validCost = cost === "" || (Number.isFinite(costNumber) && costNumber > 0);
  const effectiveShares = sharesTouched ? (shares === "" ? null : sharesNumber) : (row.shares ?? null);
  const effectiveCost = costTouched ? (cost === "" ? null : costNumber) : (row.cost ?? null);
  const estimate = validShares && effectiveShares != null && nav != null ? effectiveShares * nav : undefined;
  const profit = estimate != null && effectiveCost != null && effectiveShares != null
    ? estimate - effectiveShares * effectiveCost
    : undefined;

  const save = async (clear = false) => {
    if (busy) return;
    if (!clear && (!validShares || !validCost)) {
      setError("份额须为非负数字，每份成本须大于 0。留空表示未填写。");
      return;
    }
    const nextShares = clear ? null : shares === "" ? null : sharesTouched ? sharesNumber : (row.shares ?? null);
    const nextCost = clear ? null : cost === "" ? null : costTouched ? costNumber : (row.cost ?? null);
    if (nextShares === (row.shares ?? null) && nextCost === (row.cost ?? null)) {
      back();
      return;
    }
    setBusy(true);
    setError("");
    try {
      const next = await api.setHolding(code, nextShares, nextCost);
      updateBoard(next);
      toast(clear
        ? (isNative ? "持仓已清空" : "持仓已清空，尚未同步到云端")
        : (isNative ? "持仓已保存" : "持仓已保存到工作区，尚未同步到云端"));
      back();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page>
      <AppBar title="编辑持仓" subtitle={`${row.name} · ${row.code}`} onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-holding-card">
            <div className="m-holding-nav">
              <span>最新净值 / 估算</span>
              <strong>{nav?.toFixed(4) ?? "—"}</strong>
              <em>{row.navDay ?? row.estimateMarketDay ?? "等待行情"}</em>
            </div>
            <label className="m-form-row">
              <span>持有份额 <small>份</small></span>
              <input
                inputMode="decimal"
                value={shares}
                onChange={(event) => { setShares(event.target.value); setError(""); }}
                placeholder="未填写"
              />
            </label>
            <label className="m-form-row">
              <span>每份成本 <small>元</small></span>
              <input
                inputMode="decimal"
                value={cost}
                onChange={(event) => { setCost(event.target.value); setError(""); }}
                placeholder="未填写"
              />
            </label>
            <div className="m-holding-estimate">
              <div><span>估算金额</span><b>{estimate == null ? "—" : `¥${formatMoney(estimate)}`}</b></div>
              <div><span>估算收益</span><b className={tone(profit)}>{profit == null ? "—" : `¥${formatSigned(profit)}`}</b></div>
            </div>
            {error && <Banner tone="error">{error}</Banner>}
            <p className="m-chart-note">留空份额或成本表示未填写。份额为 0 仍可保留自选。清空持仓只删除份额与成本，不删除基金。</p>
          </Card>
          <Button variant="primary" block disabled={busy} onClick={() => void save()}>
            {busy ? "正在保存…" : "保存持仓"}
          </Button>
          <Button variant="danger" block disabled={busy} onClick={() => {
            if (window.confirm("清空该基金的份额和成本？基金仍会保留在看板。")) void save(true);
          }}>清空持仓</Button>
        </div>
      </div>
    </Page>
  );
}

export function StockScreen({ symbol, title }: { symbol: string; title: string }) {
  const { back } = useMobile();
  const [range, setRange] = useState<StockHistoryRange>("recent");
  const [history, setHistory] = useState<StockHistory | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    setLoading(true);
    readCached(
      `mobile:stock-history:${symbol}:${range}`,
      range === "recent" ? 5 * 60 * 1000 : 6 * 60 * 60 * 1000,
      () => api.stockHistory(symbol, range)
    )
      .then((value) => {
        if (!active) return;
        setHistory(value);
        setError("");
      })
      .catch((reason) => { if (active) setError(formatError(reason)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [symbol, range]);

  const latest = history?.prices.at(-1);
  const first = history?.prices[0];
  return (
    <Page>
      <AppBar title={title} subtitle={symbol.toUpperCase()} onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-stock-hero">
            <span>最近收盘</span>
            <strong>{latest?.value.toFixed(2) ?? "—"}</strong>
            <b className={tone(latest?.rate)}>{formatPercent(latest?.rate)}</b>
            <small>{latest?.day ?? "等待历史行情"}</small>
          </Card>
          <Segmented
            value={range}
            options={[
              { value: "recent", label: "近期" },
              { value: "fiveYears", label: "近5年" },
              { value: "all", label: "全部" }
            ]}
            onChange={setRange}
          />
          <Card className="m-chart-card">
            <SectionTitle title="股价走势" hint={history?.adjusted ? "前复权" : "不复权"} />
            {loading && <Spinner />}
            {history && history.prices.length > 1 && (
              <LineChart
                points={history.prices.map((nav) => ({ label: nav.day.slice(5), value: nav.value }))}
                height={270}
              />
            )}
            {!loading && (!history || history.prices.length <= 1) && <div className="m-inline-loading">暂无历史价格。</div>}
            {error && <Banner tone="warn">{error}</Banner>}
            {first && latest && <p className="m-chart-note">{first.day} 至 {latest.day} · {history?.prices.length} 个交易日</p>}
          </Card>
        </div>
      </div>
    </Page>
  );
}
