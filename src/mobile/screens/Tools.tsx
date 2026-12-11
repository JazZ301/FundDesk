import { useEffect, useMemo, useState } from "react";
import {
  api,
  COLUMN_TITLES,
  formatError,
  formatMoney,
  formatPercent,
  formatSigned,
  type FundRow,
  type StockHistory,
  type StockHistoryRange
} from "../../api";
import { LineChart } from "../../chart";
import { useMobile } from "../context";
import {
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  Chip,
  EmptyState,
  Icon,
  Page,
  SectionTitle,
  Segmented,
  Spinner
} from "../ui";

type SortKey = "estimateRate" | "dayProfit" | "value" | "profit" | "profitRate" | "navRate";

const SORTS: { key: SortKey; label: string }[] = [
  { key: "estimateRate", label: "估算涨跌" },
  { key: "dayProfit", label: "日收益" },
  { key: "value", label: "持有金额" },
  { key: "profit", label: "持有收益" },
  { key: "profitRate", label: "持有收益率" },
  { key: "navRate", label: "净值涨跌" }
];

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

function sortValue(row: FundRow, key: SortKey): number {
  const value = row[key];
  return value == null || !Number.isFinite(value) ? Number.NEGATIVE_INFINITY : value;
}

export function TableScreen() {
  const { board, back, push, updateBoard, toast } = useMobile();
  const [sort, setSort] = useState<{ key: SortKey; direction: 1 | -1 }>({
    key: "estimateRate",
    direction: -1
  });
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [optionsMode, setOptionsMode] = useState<"columns" | "sort" | "order">("columns");
  const [visibleDraft, setVisibleDraft] = useState(board.visibleColumns);
  const [columnDraft, setColumnDraft] = useState(board.columns);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setVisibleDraft(board.visibleColumns);
    setColumnDraft(board.columns);
  }, [board.visibleColumns, board.columns]);

  const rows = useMemo(() => {
    return [...board.rows].sort((left, right) => {
      const delta = sortValue(left, sort.key) - sortValue(right, sort.key);
      return delta * sort.direction;
    });
  }, [board.rows, sort]);

  const visible = columnDraft.filter((column) => visibleDraft.includes(column));
  const nameColumn = visible.includes("name") ? "name" : visible[0];
  const otherColumns = visible.filter((column) => column !== nameColumn);

  const toggleColumn = (column: string) => {
    setVisibleDraft((current) => {
      if (current.includes(column)) {
        if (current.length <= 1) return current;
        return current.filter((item) => item !== column);
      }
      return [...current, column];
    });
  };

  const moveColumn = (column: string, direction: -1 | 1) => {
    setColumnDraft((current) => {
      const index = current.indexOf(column);
      const target = index + direction;
      if (index < 0 || target < 0 || target >= current.length) return current;
      const next = [...current];
      [next[index], next[target]] = [next[target], next[index]];
      return next;
    });
  };

  const saveOptions = async () => {
    if (busy) return;
    setBusy(true);
    try {
      let next = await api.reorderColumns(columnDraft);
      next = await api.saveVisibleColumns(visibleDraft);
      updateBoard(next);
      toast("列设置已保存");
      setOptionsOpen(false);
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const moveFundOrder = async (code: string, direction: -1 | 1) => {
    if (busy) return;
    const codes = board.rows.map((row) => row.code);
    const index = codes.indexOf(code);
    const targetIndex = index + direction;
    if (index < 0 || targetIndex < 0 || targetIndex >= codes.length) return;
    setBusy(true);
    try {
      const next = await api.moveFund(code, codes[targetIndex], direction > 0, codes);
      updateBoard(next);
      toast("基金顺序已更新");
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page className="m-table-page">
      <AppBar
        title="完整表格"
        subtitle={`${rows.length} 只 · 名称列冻结，横向滚动其余字段`}
        onBack={back}
        actions={<Button icon="sliders" variant="ghost" onClick={() => { setOptionsMode("columns"); setOptionsOpen(true); }}>列与排序</Button>}
        compact
      />
      <div className="m-scroll">
        <div className="m-container wide">
          <div className="m-table-toolbar">
            <span>{rows.length} 只基金</span>
            <div>
              <button type="button" className="m-table-tool" onClick={() => { setOptionsMode("columns"); setOptionsOpen(true); }}>
                <Icon name="sliders" size={14} />显示列
              </button>
              <button type="button" className="m-table-tool" onClick={() => { setOptionsMode("sort"); setOptionsOpen(true); }}>
                <Icon name="sort" size={14} />排序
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
                  {nameColumn && (
                    <th className="sticky-column">
                      <button
                        type="button"
                        onClick={() => setSort((current) => ({
                          key: "value",
                          direction: current.key === "value" && current.direction === -1 ? 1 : -1
                        }))}
                      >
                        {COLUMN_TITLES[nameColumn] ?? nameColumn}
                      </button>
                    </th>
                  )}
                  {otherColumns.map((column) => (
                    <th key={column}>
                      <button
                        type="button"
                        onClick={() => {
                          const key = SORTS.find((sort) => sort.key === column)?.key;
                          if (!key) return;
                          setSort((current) => ({
                            key,
                            direction: current.key === key && current.direction === -1 ? 1 : -1
                          }));
                        }}
                      >
                        {COLUMN_TITLES[column] ?? column}
                        {sort.key === column && <Icon name={sort.direction > 0 ? "up" : "down"} size={11} />}
                      </button>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => (
                  <tr key={row.code} onClick={() => push({ kind: "fund", code: row.code })}>
                    {nameColumn && (
                      <td className="sticky-column">
                        <div className="m-table-name">
                          <b>{row.name}</b>
                          <small>{row.code} · {row.kind}</small>
                        </div>
                      </td>
                    )}
                    {otherColumns.map((column) => (
                      <td key={column} className={
                        ["estimateRate", "dayProfit", "profit", "profitRate", "navRate"].includes(column)
                          ? tone(row[column as keyof FundRow] as number)
                          : ""
                      }>
                        {columnText(row, column)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
            {rows.length === 0 && <div className="m-table-empty">看板中没有基金。</div>}
          </div>
          <p className="m-chart-note">表格字段与桌面端相同。长按或拖动排序在手机端改为列设置中的上移/下移。</p>
        </div>
      </div>

      <BottomSheet
        open={optionsOpen}
        onClose={() => setOptionsOpen(false)}
        title="列与排序"
        subtitle="选择显示字段、调整顺序和默认排序"
        footer={<Button variant="primary" block disabled={busy} onClick={() => void saveOptions()}>{busy ? "正在保存…" : "保存设置"}</Button>}
      >
        <Segmented
          value={optionsMode}
          options={[
            { value: "columns", label: "显示列" },
            { value: "sort", label: "排序" },
            { value: "order", label: "基金顺序" }
          ]}
          onChange={setOptionsMode}
        />
        {optionsMode === "columns" && (
          <div className="m-column-list">
            {columnDraft.map((column, index) => (
              <div className="m-column-row" key={column}>
                <label>
                  <input
                    type="checkbox"
                    checked={visibleDraft.includes(column)}
                    onChange={() => toggleColumn(column)}
                  />
                  <span>{COLUMN_TITLES[column] ?? column}</span>
                </label>
                <div>
                  <button type="button" disabled={index === 0} aria-label="上移" onClick={() => moveColumn(column, -1)}>
                    <Icon name="up" size={15} />
                  </button>
                  <button type="button" disabled={index === columnDraft.length - 1} aria-label="下移" onClick={() => moveColumn(column, 1)}>
                    <Icon name="down" size={15} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
        {optionsMode === "sort" && (
          <div className="m-sort-list">
            {SORTS.map((item) => (
              <button
                type="button"
                key={item.key}
                className={sort.key === item.key ? "active" : ""}
                onClick={() => setSort((current) => ({
                  key: item.key,
                  direction: current.key === item.key && current.direction === -1 ? 1 : -1
                }))}
              >
                <span>{item.label}</span>
                {sort.key === item.key && <b>{sort.direction < 0 ? "从高到低" : "从低到高"}</b>}
              </button>
            ))}
          </div>
        )}
        {optionsMode === "order" && (
          <div className="m-column-list">
            {board.rows.map((row, index) => (
              <div className="m-column-row" key={row.code}>
                <span className="m-order-name">
                  <b>{row.name}</b>
                  <small>{row.code}</small>
                </span>
                <div>
                  <button type="button" disabled={busy || index === 0} aria-label={`${row.name}上移`} onClick={() => void moveFundOrder(row.code, -1)}>
                    <Icon name="up" size={15} />
                  </button>
                  <button type="button" disabled={busy || index === board.rows.length - 1} aria-label={`${row.name}下移`} onClick={() => void moveFundOrder(row.code, 1)}>
                    <Icon name="down" size={15} />
                  </button>
                </div>
              </div>
            ))}
            <p className="m-chart-note">此顺序用于看板卡片和桌面列表；表格可按任意字段临时排序。</p>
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
      toast(groupChoice === "none" ? "基金已加入看板" : "基金已加入，观察数据会在后台计算");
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
                <small>基金目录来自公开数据源，搜索不到时可以先去电脑端添加。</small>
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
              <EmptyState icon="search" title="没有找到基金" body="请检查代码或换一个名称。也可先在电脑端添加后导入备份。" />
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
  const [shares, setShares] = useState(row?.shares?.toString() ?? "");
  const [cost, setCost] = useState(row?.cost?.toString() ?? "");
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
  const validShares = shares === "" || (Number.isFinite(sharesNumber) && sharesNumber >= 0);
  const validCost = cost === "" || (Number.isFinite(costNumber) && costNumber > 0);
  const estimate = validShares && shares !== "" && nav != null ? sharesNumber * nav : undefined;
  const profit = estimate != null && validCost && cost !== "" ? estimate - sharesNumber * costNumber : undefined;

  const save = async (clear = false) => {
    if (busy) return;
    if (!clear && (!validShares || !validCost)) {
      setError("份额须为非负数字，每份成本须大于 0。留空表示未填写。");
      return;
    }
    const sameShares = clear
      ? row.shares == null
      : shares === "" ? row.shares == null : row.shares === sharesNumber;
    const sameCost = clear
      ? row.cost == null
      : cost === "" ? row.cost == null : row.cost === costNumber;
    if (sameShares && sameCost) {
      back();
      return;
    }
    setBusy(true);
    setError("");
    try {
      const next = await api.setHolding(
        code,
        clear || shares === "" ? null : sharesNumber,
        clear || cost === "" ? null : costNumber
      );
      updateBoard(next);
      toast(clear ? "持仓已清空" : "持仓已保存");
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
    api.stockHistory(symbol, range)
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
