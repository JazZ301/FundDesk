import {
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useMemo,
  useRef,
  useState
} from "react";
import {
  api,
  formatError,
  formatPercent,
  RedIndexBoard,
  RedIndexValuation,
  RedPercentiles
} from "./api";
import Modal from "./Modal";
import {
  RED_POSTER_TEMPLATES,
  pickRedPosterTemplate,
  redIndexPosterImageData,
  redPosterTemplateName,
  paintRedIndexPoster,
  type RedPosterTemplateId
} from "./redIndexPoster";
import { buildPosterManifest } from "./releaseManifest";
import { useOwnerTools } from "./ownerTools";
import { indexForFund } from "./redIndexMatch";

const TONES = ["low", "cool", "neutral", "warm", "high"] as const;
type Tone = typeof TONES[number];

function temperatureTone(value?: number | null): Tone {
  if (value == null) return "neutral";
  if (value <= 20) return "low";
  if (value <= 40) return "cool";
  if (value <= 60) return "neutral";
  if (value <= 80) return "warm";
  return "high";
}

function rsiTone(zone?: string): Tone {
  if (zone === "layout") return "cool";
  if (zone === "takeProfit") return "warm";
  return "neutral";
}

function rsiZoneLabel(zone?: string): string {
  if (zone === "layout") return "布局参考区";
  if (zone === "takeProfit") return "止盈参考区";
  if (zone === "neutral") return "中性区";
  return "—";
}

const PINNED_TAB_CODE = "000922";
const PINNED_TAB_INDEX = 2;

// 标签排序：默认按温度升序，但「中证红利」固定在第 3 位（其余保持温度升序）。
export function orderRedIndices(indices: RedIndexValuation[]): RedIndexValuation[] {
  const sorted = [...indices].sort(
    (left, right) => (left.temperature ?? 101) - (right.temperature ?? 101)
  );
  const pinned = sorted.find((index) => index.code === PINNED_TAB_CODE);
  if (!pinned) return sorted;
  const rest = sorted.filter((index) => index.code !== PINNED_TAB_CODE);
  rest.splice(Math.min(PINNED_TAB_INDEX, rest.length), 0, pinned);
  return rest;
}

function useChartWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(720);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const update = () => setWidth(Math.max(280, element.clientWidth));
    update();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return { ref, width };
}

function yearTicks(points: { day: string }[]): { index: number; year: string }[] {
  const ticks: { index: number; year: string }[] = [];
  let previous = "";
  points.forEach((point, index) => {
    const year = point.day.slice(0, 4);
    if (year !== previous) {
      ticks.push({ index, year });
      previous = year;
    }
  });
  return ticks;
}

/** 窄图里年份标签会相互挤压：按可用宽度每 N 年显示一个标签（网格线仍逐年保留）。 */
function yearLabelStep(count: number, left: number, right: number): number {
  if (count < 2) return 1;
  const gap = (right - left) / (count - 1);
  return Math.max(1, Math.ceil(30 / Math.max(1, gap)));
}

export function RedIndexPanel({
  compact = false,
  initialCode,
  fundName,
  selectedCode,
  onSelectCode
}: {
  compact?: boolean;
  initialCode?: string;
  fundName?: string;
  selectedCode?: string | null;
  onSelectCode?: (code: string | null) => void;
}) {
  const ownerTools = useOwnerTools();
  const [board, setBoard] = useState<RedIndexBoard | null>(null);
  const [selected, setSelected] = useState(initialCode ?? "");
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState("");
  const [exportStatus, setExportStatus] = useState("");
  const [posterTemplate, setPosterTemplate] = useState<"auto" | RedPosterTemplateId>("auto");
  const [previewOpen, setPreviewOpen] = useState(false);
  const [initialized, setInitialized] = useState(false);
  const tabListRef = useRef<HTMLDivElement>(null);
  const controlledOpen = selectedCode !== undefined;
  const activeSelected = compact || !controlledOpen ? selected : selectedCode ?? undefined;
  const ordered = useMemo(() => orderRedIndices(board?.indices ?? []), [board]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    api
      .redIndexValuation()
      .then((value) => {
        if (!active) return;
        setBoard(value);
        setError("");
      })
      .catch((reason) => {
        if (active) setError(formatError(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!board?.indices.length) return;
    if (controlledOpen) {
      setInitialized(true);
      return;
    }
    if (compact && (initialCode || selected)) return;
    if (!compact && initialized) return;
    const fallback = initialCode ?? (fundName ? indexForFund(fundName) : undefined);
    const next =
      board.indices.find((index) => index.code === fallback)?.code ??
        board.indices.find((index) => index.code === "H30269")?.code ??
        board.indices[0].code;
    setSelected(next);
    setInitialized(true);
    onSelectCode?.(next);
  }, [board, compact, controlledOpen, fundName, initialCode, initialized, onSelectCode, selected]);

  const selectIndex = (code: string) => {
    setInitialized(true);
    if (compact) {
      setSelected(code);
      onSelectCode?.(code);
      return;
    }
    if (controlledOpen) {
      if (selectedCode === code) return;
      setSelected(code);
      onSelectCode?.(code);
      return;
    }
    if (selected === code) return;
    setSelected(code);
  };

  const handleTabKeyDown = (event: ReactKeyboardEvent<HTMLButtonElement>, position: number) => {
    let next: number | null = null;
    if (event.key === "ArrowRight") next = (position + 1) % ordered.length;
    else if (event.key === "ArrowLeft") next = (position - 1 + ordered.length) % ordered.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = ordered.length - 1;
    if (next == null) return;
    event.preventDefault();
    selectIndex(ordered[next].code);
    tabListRef.current?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[next]?.focus();
  };

  const refresh = async () => {
    if (refreshing) return;
    setRefreshing(true);
    try {
      const value = await api.redIndexValuation(true);
      setBoard(value);
      setError("");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setRefreshing(false);
    }
  };

  const current =
    ordered.find((index) => index.code === activeSelected) ??
    ordered.find((index) => index.code === "H30269") ??
    ordered[0];

  const exportPoster = async () => {
    if (!board || !board.indices.length || exporting) return;
    setExporting(true);
    setExportStatus("");
    try {
      const folder = await api.chooseRedIndexPosterFolder();
      if (!folder) return;
      const templates: Record<string, RedPosterTemplateId> = {};
      const assets = board.indices.map((index, position) => {
        const template = posterTemplate === "auto"
          ? pickRedPosterTemplate(`${index.code}-${index.asOf}-${position}`)
          : posterTemplate;
        templates[index.code] = template;
        return {
          name: index.name,
          code: index.code,
          day: formatDay(index.asOf),
          cover: redIndexPosterImageData(index, board, template),
          template
        };
      });
      const output = await api.writeRedIndexPosters(folder, assets);
      const manifest = buildPosterManifest({
        board,
        indices: board.indices,
        files: output.files,
        templates
      });
      try {
        await api.writePublishManifest(output.folder, JSON.stringify(manifest));
        setExportStatus(`已导出 ${output.files.length} 张海报和发布包清单至 ${output.folder}，可直接拖入视频工坊`);
      } catch (reason) {
        setExportStatus(`已导出 ${output.files.length} 张海报至 ${output.folder}，但发布包清单写入失败：${formatError(reason)}`);
      }
    } catch (reason) {
      setExportStatus(formatError(reason));
    } finally {
      setExporting(false);
    }
  };

  if (loading && !board) {
    return (
      <section
        id={compact ? undefined : "red-index-workspace"}
        className={`red-index-panel${compact ? "" : " red-index-workspace-panel red-index-state-panel"}`}
        aria-label="红利指数估值"
      >
        <div className="red-index-loading">正在读取官方指数估值…</div>
      </section>
    );
  }

  if (!board || !current) {
    return (
      <section
        id={compact ? undefined : "red-index-workspace"}
        className={`red-index-panel${compact ? "" : " red-index-workspace-panel red-index-state-panel"}`}
        aria-label="红利指数估值"
      >
        <div className="red-index-loading">
          官方指数估值暂不可用{error ? `：${error}` : "。"}
        </div>
      </section>
    );
  }

  return (
    <section
      id={compact ? undefined : "red-index-workspace"}
      className={`red-index-panel${compact ? "" : " red-index-workspace-panel"}`}
      aria-label="红利指数估值"
    >
      <div className="red-index-head">
        <div>
          <h2>{compact ? "红利指数估值" : "红利指数温度"}</h2>
          <p>
            截至 {formatDay(board.asOf)} · 10Y 国债 {board.bondYield == null ? "—" : `${board.bondYield.toFixed(2)}%`} · {board.source}
          </p>
        </div>
        <div className="red-index-actions">
          {ownerTools && (
            <>
              <select
                className="select small"
                aria-label="海报版式模板"
                value={posterTemplate}
                disabled={exporting}
                onChange={(event) => setPosterTemplate(event.target.value as "auto" | RedPosterTemplateId)}
              >
                <option value="auto">模板：自动轮换</option>
                {RED_POSTER_TEMPLATES.map((template) => (
                  <option key={template.id} value={template.id}>{template.name}</option>
                ))}
              </select>
              <button className="ghost small" onClick={() => setPreviewOpen(true)} disabled={exporting || refreshing}>
                预览版式
              </button>
              <button className="ghost small" onClick={() => void exportPoster()} disabled={exporting || refreshing}>
                {exporting ? "生成中…" : "导出全部海报"}
              </button>
            </>
          )}
          <button className="ghost small" onClick={() => void refresh()} disabled={refreshing || exporting}>
            {refreshing ? "刷新中…" : "刷新估值"}
          </button>
        </div>
      </div>

      {!compact && (
        <>
          <div
            className="red-index-tabs"
            role="tablist"
            aria-label="红利指数温度"
            ref={tabListRef}
          >
            {ordered.map((index, position) => {
              const active = index.code === current.code;
              const width = Math.min(100, Math.max(0, index.temperature ?? 0));
              return (
                <button
                  key={index.code}
                  type="button"
                  role="tab"
                  id={`red-index-tab-${index.code}`}
                  className={`red-index-tab tone-${temperatureTone(index.temperature)}`}
                  aria-selected={active}
                  aria-controls="red-index-tabpanel"
                  tabIndex={active ? 0 : -1}
                  onClick={() => selectIndex(index.code)}
                  onKeyDown={(event) => handleTabKeyDown(event, position)}
                >
                  <span className="red-index-tab-ordinal">{String(position + 1).padStart(2, "0")}</span>
                  <span className="red-index-tab-name">{index.name}</span>
                  <em className="red-index-tab-code">{index.code}</em>
                  <strong className="red-index-tab-temp">
                    {index.temperature == null ? "—" : index.temperature.toFixed(1)}
                    {index.temperature != null && <small>°</small>}
                  </strong>
                  <i className="red-index-tab-bar" aria-hidden="true">
                    <b style={{ width: `${width}%` }} />
                  </i>
                </button>
              );
            })}
          </div>
          <div className="red-index-tabpanels">
            <RedIndexTabDetail key={current.code} index={current} />
          </div>
        </>
      )}

      {compact && (
        <div className="red-index-switch" aria-label="切换红利指数">
          {board.indices.map((index) => (
            <button
              key={index.code}
              className={index.code === current.code ? "active" : ""}
              onClick={() => selectIndex(index.code)}
            >
              {index.name}
            </button>
          ))}
        </div>
      )}

      {compact && <RedIndexDetail index={current} compact />}
      {board.warnings.length > 0 && (
        <p className="red-index-warning">{board.warnings.join(" · ")}</p>
      )}
      {error && <p className="red-index-warning">{error}</p>}
      {ownerTools && exportStatus && <p className="red-index-export-status" role="status">{exportStatus}</p>}
      {previewOpen && (
        <PosterPreviewDialog
          index={current}
          board={board}
          value={posterTemplate}
          onChange={setPosterTemplate}
          onClose={() => setPreviewOpen(false)}
        />
      )}
    </section>
  );
}

function RedIndexTabDetail({ index }: { index: RedIndexValuation }) {
  const [trend, setTrend] = useState<"spread" | "rsi">("spread");
  const [detailsOpen, setDetailsOpen] = useState(false);
  const peTen = index.pePercentiles.tenYear;
  const spreadTen = index.spreadPercentiles.tenYear;
  const pricePosition = pricePositionWidth(index.pricePosition);
  const rsiPosition = pricePositionWidth(index.rsi);
  const pbText = index.pb == null ? "—" : index.pb.toFixed(2);
  const temperaturePosition = pricePositionWidth(index.temperature);
  const tone = temperatureTone(index.temperature);

  return (
    <div
      className={`red-index-tabpanel tone-${tone}`}
      role="tabpanel"
      id="red-index-tabpanel"
      aria-labelledby={`red-index-tab-${index.code}`}
    >
      <div className="red-index-summary">
        <div className="red-index-summary-main">
          <div className="red-index-summary-title">
            <strong>{index.name}</strong>
            <span className="code">{index.code}</span>
            <em>
              截至 {formatDay(index.asOf)} · 温度覆盖 {Math.round(index.temperatureCoverage * 100)}%
            </em>
          </div>
          <div className="red-index-gauge" aria-hidden="true">
            <div className="red-index-gauge-track">
              <span className="seg low" />
              <span className="seg cool" />
              <span className="seg neutral" />
              <span className="seg warm" />
              <span className="seg high" />
              <i style={{ left: `${temperaturePosition}%` }} />
            </div>
            <div className="red-index-gauge-labels">
              <span style={{ left: "10%" }}>低估 0–20</span>
              <span style={{ left: "30%" }}>偏低 20–40</span>
              <span style={{ left: "50%" }}>中性 40–60</span>
              <span style={{ left: "70%" }}>偏高 60–80</span>
              <span style={{ left: "90%" }}>高估 80–100</span>
            </div>
          </div>
        </div>
        <div className="red-index-summary-temp">
          <strong>
            {index.temperature == null ? "—" : index.temperature.toFixed(1)}
            {index.temperature != null && <small>°</small>}
          </strong>
          <span className="label">{index.temperatureLabel}</span>
        </div>
      </div>

      <div className="red-index-evidence-grid">
        <div className={`red-index-evidence tone-${temperatureTone(peTen)}`}>
          <div className="red-index-evidence-label">
            <span>PE TTM</span>
            <em>10年分位 {percent(peTen)}</em>
          </div>
          <div className="red-index-evidence-value">
            <strong>{index.pe == null ? "—" : index.pe.toFixed(2)}</strong>
            <span>PB {pbText}</span>
          </div>
          <div className="red-index-evidence-track" aria-hidden="true">
            <i style={{ width: `${pricePositionWidth(peTen)}%` }} />
          </div>
          <p className="red-index-evidence-help">分位越低越便宜，越高代表历史估值压力越大。</p>
        </div>

        <div className="red-index-evidence tone-cool">
          <div className="red-index-evidence-label">
            <span>股息率</span>
          </div>
          <div className="red-index-evidence-value">
            <strong>
              {index.dividendYield == null ? "—" : `${index.dividendYield.toFixed(2)}%`}
            </strong>
            <span>{index.dividendSource ?? "官方估值表"}</span>
          </div>
          <p className="red-index-evidence-help">股息率越高，现金回报越厚；仍需结合分红持续性。</p>
        </div>

        <div className={`red-index-evidence tone-${spreadTen == null ? "neutral" : temperatureTone(100 - spreadTen)}`}>
          <div className="red-index-evidence-label">
            <span>股债利差</span>
            <em>10年分位 {percent(spreadTen)}</em>
          </div>
          <div className="red-index-evidence-value">
            <strong>{index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`}</strong>
            <span>相对 10Y 国债</span>
          </div>
          <div className="red-index-evidence-track" aria-hidden="true">
            <i style={{ width: `${pricePositionWidth(spreadTen)}%` }} />
          </div>
          <p className="red-index-evidence-help">按 100/PE − 10Y 国债计算；越高，相对债券越有性价比。</p>
        </div>

        <div className={`red-index-evidence tone-${rsiTone(index.rsiZone)}`}>
          <div className="red-index-evidence-label">
            <span>周线 RSI(14)</span>
            <em>{rsiZoneLabel(index.rsiZone)}</em>
          </div>
          <div className="red-index-evidence-value">
            <strong>
              {index.rsi == null ? "—" : index.rsi.toFixed(1)}
              {index.rsiProvisional && index.rsi != null ? "*" : ""}
            </strong>
            <span>
              {index.rsiProvisional
                ? "本周未完成"
                : index.rsiAsOf ? `截至 ${formatDay(index.rsiAsOf)}` : "数据不足"}
            </span>
          </div>
          <div className="red-index-rsi-scale" aria-hidden="true">
            <span style={{ left: `${rsiPosition}%` }} />
          </div>
          <p className="red-index-evidence-help">40 附近偏冷、70 附近偏热，仅作节奏参考。</p>
        </div>
      </div>

      <div className="red-index-detail-columns">
        <div className="red-index-price-band">
          <div className="red-index-band-head">
            <span>
              52 周位置
              {index.close != null && (
                <>
                  {" · "}点位 <b>{index.close.toFixed(2)}</b>
                  <em className={
                    index.changePct != null && index.changePct > 0 ? "up"
                      : index.changePct != null && index.changePct < 0 ? "down" : ""
                  }>{formatPercent(index.changePct)}</em>
                </>
              )}
            </span>
            <strong>{index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`}</strong>
          </div>
          <div className="red-index-band-track" aria-hidden="true">
            <span className={`tone-${temperatureTone(index.temperature)}`} style={{ left: `${pricePosition}%` }} />
          </div>
          <div className="red-index-band-labels">
            <span>低 {index.low52w == null ? "—" : index.low52w.toFixed(2)}</span>
            <span>高 {index.high52w == null ? "—" : index.high52w.toFixed(2)}</span>
          </div>
          <div className="red-index-band-stats">
            <span>
              52 周涨幅
              <b className={
                index.return52w != null && index.return52w > 0 ? "up"
                  : index.return52w != null && index.return52w < 0 ? "down" : ""
              }>{formatPercent(index.return52w)}</b>
            </span>
            <span>距 52 周高点 <b>{formatPercent(index.drawdown52w)}</b></span>
            <span>年线偏离 <b>{formatPercent(index.ma250Deviation)}</b></span>
          </div>
          <p className="red-index-band-help">位置越高越接近一年高位；涨幅、回撤与年线偏离辅助判断趋势。</p>
        </div>

        <div className="red-index-trend-card">
          <div className="red-index-trend-head">
            <div className="red-index-trend-tabs" role="tablist" aria-label="红利指数走势">
              <button
                type="button"
                role="tab"
                aria-selected={trend === "spread"}
                className={trend === "spread" ? "active" : ""}
                onClick={() => setTrend("spread")}
              >股债利差</button>
              <button
                type="button"
                role="tab"
                aria-selected={trend === "rsi"}
                className={trend === "rsi" ? "active" : ""}
                onClick={() => setTrend("rsi")}
              >周线 RSI</button>
            </div>
            <span className="red-index-trend-hint">移动鼠标查看任意时点数值</span>
          </div>
          <div role="tabpanel" className="red-index-trend-panel">
            {trend === "spread" ? <SpreadTrend index={index} embedded /> : <RsiTrend index={index} embedded />}
          </div>
        </div>
      </div>

      <details
        className="red-index-detail-more"
        open={detailsOpen}
        onToggle={(event) => setDetailsOpen(event.currentTarget.open)}
      >
        <summary>
          <span>回测、1 / 5 年分位与数据口径</span>
          <em>
            <span className="closed-label">展开</span>
            <span className="open-label">收起</span>
          </em>
        </summary>
        <div className="red-index-detail-more-body">
          <p className="red-index-more-meta">
            温度覆盖 {Math.round(index.temperatureCoverage * 100)}%
            {" · "}数据截至 {formatDay(index.asOf)}
            {!index.tenYearComplete && ` · 10 年分位自 ${formatDay(index.historyStart)} 起算`}
          </p>
          <div className="red-index-percentiles">
            <PercentileRow
              label="PE 分位"
              values={index.pePercentiles}
              periods={["oneYear", "fiveYear"]}
            />
            <PercentileRow
              label="股债利差分位"
              values={index.spreadPercentiles}
              inverse
              periods={["oneYear", "fiveYear"]}
            />
          </div>
          <RsiBacktest index={index} />
          <RedIndexSourceNote index={index} />
        </div>
      </details>
    </div>
  );
}

function PosterPreviewDialog({
  index,
  board,
  value,
  onChange,
  onClose
}: {
  index: RedIndexValuation;
  board: RedIndexBoard;
  value: "auto" | RedPosterTemplateId;
  onChange: (value: "auto" | RedPosterTemplateId) => void;
  onClose: () => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const resolved = value === "auto" ? pickRedPosterTemplate(`${index.code}-${index.asOf}`) : value;
  const selected = RED_POSTER_TEMPLATES.find((template) => template.id === resolved);

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    element.width = 1080;
    element.height = 1920;
    const ctx = element.getContext("2d", { alpha: false });
    if (!ctx) return;
    paintRedIndexPoster(ctx, index, board, resolved);
  }, [board, index, resolved]);

  return (
    <Modal title="海报版式预览" className="poster-preview-modal" onClose={onClose}>
      <div className="poster-preview-body">
        <div className="poster-preview-canvas">
          <canvas ref={canvas} role="img" aria-label={`${index.name} 海报版式预览`} />
        </div>
        <div className="poster-preview-controls">
          <label className="temperature-field">
            版式模板
            <select
              className="select"
              value={value}
              onChange={(event) => onChange(event.target.value as "auto" | RedPosterTemplateId)}
            >
              <option value="auto">自动轮换（推荐）</option>
              {RED_POSTER_TEMPLATES.map((template) => (
                <option key={template.id} value={template.id}>{template.name}</option>
              ))}
            </select>
          </label>
          <p className="temperature-meta">
            当前：{redPosterTemplateName(resolved)}
            {value === "auto" ? "。批量导出时四只指数会轮换不同版式。" : `。${selected?.hint ?? ""}`}
          </p>
          <p className="temperature-meta">
            1080 × 1920，适合抖音图文或视频首帧；导出后可直接拖入「红利低波视频工坊」。
          </p>
        </div>
      </div>
    </Modal>
  );
}

function RedIndexDetail({ index, compact = false }: { index: RedIndexValuation; compact?: boolean }) {
  const tone = temperatureTone(index.temperature);
  const missingPb = index.pb == null;
  const spreadText = index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`;
  const yieldText = index.dividendYield == null ? "—" : `${index.dividendYield.toFixed(2)}%`;
  const peText = index.pe == null ? "—" : index.pe.toFixed(2);
  const pbText = index.pb == null ? "—" : index.pb.toFixed(2);
  const rsiText = index.rsi == null ? "—" : index.rsi.toFixed(1);
  const rsiNote = index.rsi == null
    ? "数据不足"
    : `${rsiZoneLabel(index.rsiZone)}${index.rsiProvisional ? " · 本周未完成" : ""}`;

  return (
    <div className="red-index-detail">
      <div className="red-index-detail-head">
        <div>
          <strong>{index.name}</strong>
          <span>{index.code} · {formatDay(index.asOf)}</span>
        </div>
        <span className={`red-index-big-temp tone-${tone}`}>
          {index.temperature == null ? "—" : index.temperature.toFixed(1)}
          <small>{index.temperatureLabel}</small>
        </span>
      </div>

      <div className="red-index-kpis">
        <Kpi label="指数点位" value={index.close == null ? "—" : index.close.toFixed(2)} note={formatPercent(index.changePct)} noteTone={index.changePct} />
        <Kpi label="PE TTM" value={peText} note={`10年 ${percent(index.pePercentiles.tenYear)}`} />
        <Kpi label="PB" value={pbText} note={missingPb ? "来源未披露" : `历史 ${percent(index.pbPercentile)}`} />
        <Kpi label="股息率" value={yieldText} note={index.dividendSource ?? "—"} />
        <Kpi label="股债利差" value={spreadText} note={`10年 ${percent(index.spreadPercentiles.tenYear)}`} />
        <Kpi label="周线 RSI(14)" value={rsiText} note={rsiNote} />
      </div>

      <div className="red-index-percentiles">
        <PercentileRow label="PE 分位" values={index.pePercentiles} />
        <PercentileRow label="股债利差分位" values={index.spreadPercentiles} inverse />
      </div>

      <div className="red-index-price">
        <div className="red-index-range-head">
          <span>52 周位置</span>
          <strong>{index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`}</strong>
        </div>
        <div className="red-index-range" aria-hidden="true">
          <span className="red-index-range-line" />
          <span
            className={`red-index-range-marker tone-${tone}`}
            style={{ left: `${Math.min(100, Math.max(0, index.pricePosition ?? 0))}%` }}
          />
        </div>
        <div className="red-index-range-labels">
          <span>低 {index.low52w == null ? "—" : index.low52w.toFixed(2)}</span>
          <span>高 {index.high52w == null ? "—" : index.high52w.toFixed(2)}</span>
        </div>
        <div className="red-index-price-stats">
          <span>52 周涨幅 <b className={index.return52w != null && index.return52w > 0 ? "up" : index.return52w != null && index.return52w < 0 ? "down" : ""}>{formatPercent(index.return52w)}</b></span>
          <span>距 52 周高点 <b>{formatPercent(index.drawdown52w)}</b></span>
          <span>年线偏离 <b>{formatPercent(index.ma250Deviation)}</b></span>
          <span>温度覆盖 <b>{Math.round(index.temperatureCoverage * 100)}%</b></span>
        </div>
      </div>

      <RsiTrend index={index} />
      {!compact && <RsiBacktest index={index} />}
      <SpreadTrend index={index} />

      <RedIndexSourceNote index={index} />
    </div>
  );
}

function RedIndexSourceNote({ index }: { index: RedIndexValuation }) {
  return (
    <p className="red-index-source">
      PE、点位和分位来自中证指数官方日线；股息率来自官方估值表；10Y 国债来自中债。
      股债利差按 100/PE − 10Y 国债计算，不是股息率减国债。
      {!index.tenYearComplete && ` 10 年分位按 ${formatDay(index.historyStart)} 起全部可用历史计算。`}
      {index.pb == null
        ? "该指数 PB 暂无公开来源，温度按其余维度重新加权。"
        : "PB 及 PB 分位来自蛋卷基金。"}
      {" "}周线 RSI(14) 按中证指数日线收盘本地计算，40/70 仅为观察阈值，带 * 为本周未完成。
    </p>
  );
}

function Kpi({
  label,
  value,
  note,
  noteTone
}: {
  label: string;
  value: string;
  note: string;
  noteTone?: number;
}) {
  return (
    <div className="red-index-kpi">
      <span>{label}</span>
      <strong>{value}</strong>
      <em className={noteTone == null ? "" : noteTone > 0 ? "up" : noteTone < 0 ? "down" : ""}>{note}</em>
    </div>
  );
}

function PercentileRow({
  label,
  values,
  inverse = false,
  periods = ["oneYear", "fiveYear", "tenYear"]
}: {
  label: string;
  values: RedPercentiles;
  inverse?: boolean;
  periods?: Array<"oneYear" | "fiveYear" | "tenYear">;
}) {
  const entries = ([
    ["oneYear", "1年"],
    ["fiveYear", "5年"],
    ["tenYear", "10年"]
  ] as const).filter(([key]) => periods.includes(key));
  return (
    <div className={`red-index-percentile-row${entries.length === 2 ? " two-up" : ""}`}>
      <span>{label}</span>
      {entries.map(([key, caption]) => (
        <div key={key}>
          <em>{caption}</em>
          <strong>{percent(values[key])}</strong>
          <i aria-hidden="true">
            <b
              className={`tone-${inverse ? temperatureTone(100 - Number(values[key] ?? 50)) : temperatureTone(Number(values[key] ?? 50))}`}
              style={{ width: `${Math.min(100, Math.max(0, Number(values[key] ?? 0)))}%` }}
            />
          </i>
        </div>
      ))}
    </div>
  );
}

function rsiValueZone(value: number): "layout" | "neutral" | "takeProfit" {
  if (value <= 40) return "layout";
  if (value >= 70) return "takeProfit";
  return "neutral";
}

function chartIndexAt(
  event: ReactPointerEvent<HTMLDivElement>,
  left: number,
  right: number,
  count: number
): number {
  const rect = event.currentTarget.getBoundingClientRect();
  const cursor = Math.min(right, Math.max(left, event.clientX - rect.left));
  return Math.round(((cursor - left) / Math.max(1, right - left)) * (count - 1));
}

function ChartTooltip({
  left,
  top,
  width,
  date,
  value,
  note,
  tone
}: {
  left: number;
  top: number;
  width: number;
  date: string;
  value: string;
  note: string;
  tone: Tone;
}) {
  const align = left < width * 0.3 ? "start" : left > width * 0.7 ? "end" : "center";
  return (
    <div
      className={`red-index-chart-tooltip align-${align}`}
      style={{ left: `${left}px`, top: `${top}px` }}
      aria-hidden="true"
    >
      <span>{date}</span>
      <strong className={`tone-${tone}`}>{value}</strong>
      <em>{note}</em>
    </div>
  );
}

function RsiTrend({
  index,
  embedded = false
}: {
  index: RedIndexValuation;
  embedded?: boolean;
}) {
  const points = index.rsiHistory ?? [];
  const { ref: chartRef, width } = useChartWidth();
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  if (points.length < 2) {
    return <div className="red-index-chart-empty">周线 RSI 历史暂未取得</div>;
  }
  const height = embedded ? 132 : 164;
  const left = 32;
  const right = width - 8;
  const top = 10;
  const bottom = height - 32;
  const x = (position: number) =>
    left + (position / (points.length - 1)) * (right - left);
  const y = (value: number) =>
    bottom - (Math.min(100, Math.max(0, value)) / 100) * (bottom - top);
  const line = points
    .map((point, position) => `${x(position).toFixed(1)},${y(point.rsi).toFixed(1)}`)
    .join(" ");
  const current = points[points.length - 1];
  const pointByDay = new Map(points.map((point, position) => [point.day, position]));
  const signals = index.rsiSignals ?? [];
  const ticks = yearTicks(points);
  const labelStep = yearLabelStep(ticks.length, left, right);
  const hoverPoint = hoverIndex == null ? null : points[hoverIndex];
  const handlePointer = (event: ReactPointerEvent<HTMLDivElement>) => {
    setHoverIndex(chartIndexAt(event, left, right, points.length));
  };
  const tooltipTop = hoverPoint
    ? Math.min(height - 52, Math.max(3, y(hoverPoint.rsi) < height / 2
      ? y(hoverPoint.rsi) + 12
      : y(hoverPoint.rsi) - 50))
    : 0;

  return (
    <div className={`red-index-chart-wrap red-index-rsi${embedded ? " embedded" : ""}`}>
      {!embedded && (
        <div className="red-index-chart-head">
          <span>周线 RSI(14)</span>
          <strong>
            {index.rsi == null ? "—" : index.rsi.toFixed(1)}
            <em className={`tone-${rsiTone(index.rsiZone)}`}>{rsiZoneLabel(index.rsiZone)}</em>
          </strong>
        </div>
      )}
      <div
        className="red-index-chart-frame"
        ref={chartRef}
        onPointerMove={handlePointer}
        onPointerDown={handlePointer}
        onPointerLeave={() => setHoverIndex(null)}
      >
        <svg
          className="red-index-chart red-index-rsi-chart"
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={`周线 RSI(14) 走势，当前 ${index.rsi?.toFixed(1) ?? "未知"}，${rsiZoneLabel(index.rsiZone)}`}
        >
          <rect x={left} y={y(40)} width={right - left} height={bottom - y(40)} className="red-index-rsi-band layout" />
          <rect x={left} y={top} width={right - left} height={y(70) - top} className="red-index-rsi-band take" />
          {[0, 40, 70, 100].map((tick) => (
            <g key={tick}>
              <line
                x1={left}
                y1={y(tick)}
                x2={right}
                y2={y(tick)}
                className={tick === 40 ? "red-index-rsi-guide layout" : tick === 70 ? "red-index-rsi-guide take" : "red-index-chart-grid"}
              />
              <text x={left - 6} y={y(tick) + 3} textAnchor="end" className="red-index-chart-y-label">
                {tick}
              </text>
            </g>
          ))}
          {ticks.map((tick, tickPosition) => {
            const tickX = x(tick.index);
            return (
              <g key={tick.year}>
                {tick.index > 0 && (
                  <line x1={tickX} y1={top} x2={tickX} y2={bottom} className="red-index-chart-grid" />
                )}
                <line x1={tickX} y1={bottom} x2={tickX} y2={bottom + 4} className="red-index-chart-tick" />
                {tickPosition % labelStep === 0 && (
                  <text
                    x={tickX}
                    y={bottom + 18}
                    textAnchor={tick.index === 0 ? "start" : "middle"}
                    className="red-index-chart-label"
                  >
                    {tick.year}
                  </text>
                )}
              </g>
            );
          })}
          <polyline points={line} className="red-index-rsi-line" />
          {signals.map((signal, position) => {
            const pointPosition = pointByDay.get(signal.day);
            if (pointPosition == null) return null;
            return (
              <circle
                key={`${signal.day}-${position}`}
                cx={x(pointPosition)}
                cy={y(signal.rsi)}
                r="3.2"
                className={`red-index-rsi-marker ${signal.action}`}
              />
            );
          })}
          <circle cx={x(points.length - 1)} cy={y(current.rsi)} r="4" className="red-index-chart-dot" />
          {hoverIndex != null && hoverPoint && (
            <>
              <line
                x1={x(hoverIndex)}
                y1={top}
                x2={x(hoverIndex)}
                y2={bottom}
                className="red-index-chart-cursor"
              />
              <circle
                cx={x(hoverIndex)}
                cy={y(hoverPoint.rsi)}
                r="4.5"
                className="red-index-chart-hover-dot"
              />
            </>
          )}
        </svg>
        {hoverIndex != null && hoverPoint && (
          <ChartTooltip
            left={x(hoverIndex)}
            top={tooltipTop}
            width={width}
            date={formatDay(hoverPoint.day)}
            value={`RSI ${hoverPoint.rsi.toFixed(1)}`}
            note={`${rsiZoneLabel(rsiValueZone(hoverPoint.rsi))}${hoverPoint.provisional ? " · 本周未完成" : ""}`}
            tone={rsiTone(rsiValueZone(hoverPoint.rsi))}
          />
        )}
      </div>
      <div className="red-index-rsi-legend">
        <span><i className="layout" />40 附近布局参考</span>
        <span><i className="take" />70 附近止盈参考</span>
        <span>
          {index.rsiProvisional
            ? "本周未完成，仅参考"
            : `截至 ${formatDay(index.rsiAsOf ?? "")}`}
        </span>
      </div>
    </div>
  );
}

function RsiBacktest({ index }: { index: RedIndexValuation }) {
  const backtest = index.rsiBacktest;
  if (!backtest) {
    return <div className="red-index-chart-empty">周线 RSI 回测暂未取得</div>;
  }
  const positionText = backtest.openPosition
    ? `当前持有${backtest.openReturn == null ? "" : ` · ${backtest.openReturn.toFixed(1)}%`}`
    : "当前空仓";
  return (
    <div className="red-index-rsi-backtest">
      <div className="red-index-rsi-backtest-head">
        <span>周线 RSI 40/70 回测</span>
        <strong>{formatDay(backtest.start)} 至 {formatDay(backtest.end)} · {positionText}</strong>
      </div>
      <div className="red-index-rsi-backtest-grid">
        <div>
          <span>策略年化</span>
          <strong className={backtest.annualized >= 0 ? "up" : "down"}>
            {backtest.annualized.toFixed(1)}%
          </strong>
          <em>躺平 {backtest.buyHoldAnnualized.toFixed(1)}%</em>
        </div>
        <div>
          <span>最大回撤</span>
          <strong>{backtest.maxDrawdown.toFixed(1)}%</strong>
          <em>躺平 {backtest.buyHoldMaxDrawdown.toFixed(1)}%</em>
        </div>
        <div>
          <span>已平仓</span>
          <strong>{backtest.rounds} 轮</strong>
          <em>胜率 {backtest.winRate.toFixed(0)}% · 持仓 {backtest.timeInMarket.toFixed(0)}%</em>
        </div>
      </div>
      <p>价格指数口径，不含分红、费用和税费；40/70 仅为观察阈值，不构成买卖建议。</p>
    </div>
  );
}

function SpreadTrend({
  index,
  embedded = false
}: {
  index: RedIndexValuation;
  embedded?: boolean;
}) {
  const data = useMemo(
    () => index.history.flatMap((point) =>
      point.spread == null ? [] : [{ day: point.day, spread: point.spread }]
    ),
    [index.history]
  );
  const { ref: chartRef, width } = useChartWidth();
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  if (data.length < 2) {
    return <div className="red-index-chart-empty">股债利差历史暂未取得</div>;
  }
  const height = embedded ? 132 : 164;
  const left = 40;
  const right = width - 8;
  const top = 10;
  const bottom = height - 32;
  const min = Math.min(...data.map((point) => point.spread));
  const max = Math.max(...data.map((point) => point.spread));
  const span = Math.max(0.01, max - min);
  const x = (position: number) => left + (position / (data.length - 1)) * (right - left);
  const y = (value: number) => bottom - ((value - min) / span) * (bottom - top);
  const line = data
    .map((point, position) => `${x(position).toFixed(1)},${y(point.spread).toFixed(1)}`)
    .join(" ");
  const current = data[data.length - 1];
  const ticks = yearTicks(data);
  const labelStep = yearLabelStep(ticks.length, left, right);
  const yTicks = [max, (max + min) / 2, min];
  const hoverPoint = hoverIndex == null ? null : data[hoverIndex];
  const handlePointer = (event: ReactPointerEvent<HTMLDivElement>) => {
    setHoverIndex(chartIndexAt(event, left, right, data.length));
  };
  const tooltipTop = hoverPoint
    ? Math.min(height - 52, Math.max(3, y(hoverPoint.spread) < height / 2
      ? y(hoverPoint.spread) + 12
      : y(hoverPoint.spread) - 50))
    : 0;

  return (
    <div className={`red-index-chart-wrap${embedded ? " embedded" : ""}`}>
      {!embedded && (
        <div className="red-index-chart-head">
          <span>股债利差走势</span>
          <strong>{current.spread.toFixed(2)}pp</strong>
        </div>
      )}
      <div
        className="red-index-chart-frame"
        ref={chartRef}
        onPointerMove={handlePointer}
        onPointerDown={handlePointer}
        onPointerLeave={() => setHoverIndex(null)}
      >
        <svg
          className="red-index-chart red-index-spread-chart"
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={`股债利差近十年走势，当前 ${current.spread.toFixed(2)} 个百分点`}
        >
          {yTicks.map((tick, position) => (
            <g key={`${tick}-${position}`}>
              <line x1={left} y1={y(tick)} x2={right} y2={y(tick)} className="red-index-chart-grid" />
              <text x={left - 6} y={y(tick) + 3} textAnchor="end" className="red-index-chart-y-label">
                {tick.toFixed(2)}
              </text>
            </g>
          ))}
          {ticks.map((tick, tickPosition) => {
            const tickX = x(tick.index);
            return (
              <g key={tick.year}>
                {tick.index > 0 && (
                  <line x1={tickX} y1={top} x2={tickX} y2={bottom} className="red-index-chart-grid" />
                )}
                <line x1={tickX} y1={bottom} x2={tickX} y2={bottom + 4} className="red-index-chart-tick" />
                {tickPosition % labelStep === 0 && (
                  <text
                    x={tickX}
                    y={bottom + 18}
                    textAnchor={tick.index === 0 ? "start" : "middle"}
                    className="red-index-chart-label"
                  >
                    {tick.year}
                  </text>
                )}
              </g>
            );
          })}
          <line x1={left} y1={bottom} x2={right} y2={bottom} className="red-index-chart-axis" />
          <polyline points={line} className="red-index-chart-line" />
          <circle cx={x(data.length - 1)} cy={y(current.spread)} r="4" className="red-index-chart-dot" />
          {hoverIndex != null && hoverPoint && (
            <>
              <line
                x1={x(hoverIndex)}
                y1={top}
                x2={x(hoverIndex)}
                y2={bottom}
                className="red-index-chart-cursor"
              />
              <circle
                cx={x(hoverIndex)}
                cy={y(hoverPoint.spread)}
                r="4.5"
                className="red-index-chart-hover-dot"
              />
            </>
          )}
        </svg>
        {hoverIndex != null && hoverPoint && (
          <ChartTooltip
            left={x(hoverIndex)}
            top={tooltipTop}
            width={width}
            date={formatDay(hoverPoint.day)}
            value={`${hoverPoint.spread.toFixed(2)}pp`}
            note="股债利差 · 相对 10Y 国债"
            tone="warm"
          />
        )}
      </div>
    </div>
  );
}

function percent(value?: number): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(1)}%`;
}

function pricePositionWidth(value?: number | null): number {
  if (value == null || !Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, value));
}

function formatDay(value: string): string {
  if (!value) return "—";
  if (value.length === 8) return `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`;
  return value;
}

export { indexForFund };
