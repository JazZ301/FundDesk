import { useEffect, useMemo, useRef, useState } from "react";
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

function indexForFund(name: string): string | undefined {
  if (name.includes("红利低波100")) return "930955";
  if (name.includes("东证") && name.includes("红利")) return "931446";
  if (name.includes("红利低波")) return "H30269";
  if (name.includes("红利")) return "000922";
  return undefined;
}

export function RedIndexPanel({
  compact = false,
  initialCode,
  fundName
}: {
  compact?: boolean;
  initialCode?: string;
  fundName?: string;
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
    if (selected || !board?.indices.length) return;
    const fallback = fundName ? indexForFund(fundName) : undefined;
    setSelected(
      board.indices.find((index) => index.code === fallback)?.code ??
        board.indices.find((index) => index.code === "H30269")?.code ??
        board.indices[0].code
    );
  }, [board, fundName, selected]);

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

  const current = board?.indices.find((index) => index.code === selected) ?? board?.indices[0];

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
      <section className="red-index-panel" aria-label="红利指数估值">
        <div className="red-index-loading">正在读取官方指数估值…</div>
      </section>
    );
  }

  if (!board || !current) {
    return (
      <section className="red-index-panel" aria-label="红利指数估值">
        <div className="red-index-loading">
          官方指数估值暂不可用{error ? `：${error}` : "。"}
        </div>
      </section>
    );
  }

  return (
    <section className="red-index-panel" aria-label="红利指数估值">
      <div className="red-index-head">
        <div>
          <h2>红利指数估值</h2>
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
        <div className="red-index-ranking">
          {[...board.indices]
            .sort((left, right) => (left.temperature ?? 101) - (right.temperature ?? 101))
            .map((index, position) => (
              <button
                key={index.code}
                className={`red-index-rank${index.code === current.code ? " current" : ""}`}
                onClick={() => setSelected(index.code)}
              >
                <span className="red-index-ordinal">{position + 1}</span>
                <span className="red-index-rank-name">
                  <strong>{index.name}</strong>
                  <em>{index.code}</em>
                </span>
                <span className="red-index-temp-track" aria-hidden="true">
                  <i
                    className={`tone-${temperatureTone(index.temperature)}`}
                    style={{ width: `${index.temperature ?? 0}%` }}
                  />
                </span>
                <b className={`tone-${temperatureTone(index.temperature)}`}>
                  {index.temperature == null ? "—" : index.temperature.toFixed(1)}
                </b>
                <span className="red-index-label">{index.temperatureLabel}</span>
              </button>
            ))}
        </div>
      )}

      {!compact && (
        <div className="red-index-matrix-wrap">
          <table className="red-index-matrix">
            <thead>
              <tr>
                <th>指数</th>
                <th>温度</th>
                <th title="周线 RSI(14)，* 为本周未完成">RSI</th>
                <th>PE</th>
                <th>PE 10年</th>
                <th>PB</th>
                <th>股息率</th>
                <th>股债利差</th>
                <th>52周涨幅</th>
              </tr>
            </thead>
            <tbody>
              {board.indices.map((index) => (
                <tr
                  key={index.code}
                  className={index.code === current.code ? "current" : ""}
                  onClick={() => setSelected(index.code)}
                >
                  <td><strong>{index.name}</strong><em>{index.code}</em></td>
                  <td><b className={`tone-${temperatureTone(index.temperature)}`}>{index.temperature == null ? "—" : index.temperature.toFixed(1)}</b></td>
                  <td>
                    <b
                      className={`tone-${rsiTone(index.rsiZone)}`}
                      title={`周线 RSI(14) · ${rsiZoneLabel(index.rsiZone)} · ${formatDay(index.rsiAsOf ?? "")}${index.rsiProvisional ? "（本周未完成）" : ""}`}
                    >
                      {index.rsi == null
                        ? "—"
                        : `${index.rsi.toFixed(0)}${index.rsiProvisional ? "*" : ""}`}
                    </b>
                  </td>
                  <td>{index.pe == null ? "—" : index.pe.toFixed(2)}</td>
                  <td>{percent(index.pePercentiles.tenYear)}</td>
                  <td>{index.pb == null ? "—" : index.pb.toFixed(2)}</td>
                  <td>{index.dividendYield == null ? "—" : `${index.dividendYield.toFixed(2)}%`}</td>
                  <td>{index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`}</td>
                  <td className={index.return52w != null && index.return52w > 0 ? "up" : index.return52w != null && index.return52w < 0 ? "down" : ""}>
                    {formatPercent(index.return52w)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {compact && (
        <div className="red-index-switch" aria-label="切换红利指数">
          {board.indices.map((index) => (
            <button
              key={index.code}
              className={index.code === current.code ? "active" : ""}
              onClick={() => setSelected(index.code)}
            >
              {index.name}
            </button>
          ))}
        </div>
      )}

      <RedIndexDetail index={current} compact={compact} />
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

      <p className="red-index-source">
        PE、点位和分位来自中证指数官方日线；股息率来自官方估值表；10Y 国债来自中债。
        股债利差按 100/PE − 10Y 国债计算，不是股息率减国债。
        {!index.tenYearComplete && ` 10 年分位按 ${formatDay(index.historyStart)} 起全部可用历史计算。`}
        {missingPb
          ? "该指数 PB 暂无公开来源，温度按其余维度重新加权。"
          : "PB 及 PB 分位来自蛋卷基金。"}
        {" "}周线 RSI(14) 按中证指数日线收盘本地计算，40/70 仅为观察阈值，带 * 为本周未完成。
      </p>
    </div>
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
  inverse = false
}: {
  label: string;
  values: RedPercentiles;
  inverse?: boolean;
}) {
  return (
    <div className="red-index-percentile-row">
      <span>{label}</span>
      {[
        ["1年", values.oneYear],
        ["5年", values.fiveYear],
        ["10年", values.tenYear]
      ].map(([caption, value]) => (
        <div key={caption as string}>
          <em>{caption}</em>
          <strong>{percent(value as number | undefined)}</strong>
          <i aria-hidden="true">
            <b
              className={`tone-${inverse ? temperatureTone(100 - Number(value ?? 50)) : temperatureTone(Number(value ?? 50))}`}
              style={{ width: `${Math.min(100, Math.max(0, Number(value ?? 0)))}%` }}
            />
          </i>
        </div>
      ))}
    </div>
  );
}

function RsiTrend({ index }: { index: RedIndexValuation }) {
  const points = index.rsiHistory ?? [];
  const { ref: chartRef, width } = useChartWidth();
  if (points.length < 2) {
    return <div className="red-index-chart-empty">周线 RSI 历史暂未取得</div>;
  }
  const left = 4;
  const right = width - 4;
  const top = 10;
  const bottom = 112;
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

  return (
    <div className="red-index-chart-wrap red-index-rsi">
      <div className="red-index-chart-head">
        <span>周线 RSI(14)</span>
        <strong>
          {index.rsi == null ? "—" : index.rsi.toFixed(1)}
          <em className={`tone-${rsiTone(index.rsiZone)}`}>{rsiZoneLabel(index.rsiZone)}</em>
        </strong>
      </div>
      <div className="red-index-chart-frame" ref={chartRef}>
        <svg
          className="red-index-chart red-index-rsi-chart"
          viewBox={`0 0 ${width} 150`}
          role="img"
          aria-label={`周线 RSI(14) 走势，当前 ${index.rsi?.toFixed(1) ?? "未知"}，${rsiZoneLabel(index.rsiZone)}`}
        >
        <rect
          x={left}
          y={y(40)}
          width={right - left}
          height={bottom - y(40)}
          className="red-index-rsi-band layout"
        />
        <rect
          x={left}
          y={top}
          width={right - left}
          height={y(70) - top}
          className="red-index-rsi-band take"
        />
        <line x1={left} y1={y(40)} x2={right} y2={y(40)} className="red-index-rsi-guide layout" />
        <line x1={left} y1={y(70)} x2={right} y2={y(70)} className="red-index-rsi-guide take" />
        <text x={left + 3} y={y(40) - 4} className="red-index-chart-label">40 布局</text>
        <text x={left + 3} y={y(70) - 4} className="red-index-chart-label">70 止盈</text>
        {ticks.map((tick) => {
          const tickX = x(tick.index);
          return (
            <g key={tick.year}>
              {tick.index > 0 && (
                <line
                  x1={tickX}
                  y1={top}
                  x2={tickX}
                  y2={bottom}
                  className="red-index-chart-grid"
                />
              )}
              <line
                x1={tickX}
                y1={bottom}
                x2={tickX}
                y2={bottom + 4}
                className="red-index-chart-tick"
              />
              <text
                x={tickX}
                y={bottom + 18}
                textAnchor={tick.index === 0 ? "start" : "middle"}
                className="red-index-chart-label"
              >
                {tick.year}
              </text>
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
        <circle
          cx={x(points.length - 1)}
          cy={y(current.rsi)}
          r="4"
          className="red-index-chart-dot"
        />
        <text x={left} y={146} className="red-index-chart-label">
          {formatDay(points[0].day)}
        </text>
        <text x={right} y={146} textAnchor="end" className="red-index-chart-label">
          {formatDay(current.day)}
        </text>
        </svg>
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

function SpreadTrend({ index }: { index: RedIndexValuation }) {
  const values = useMemo(
    () => index.history.filter((point) => point.spread != null).map((point) => point.spread as number),
    [index.history]
  );
  const { ref: chartRef, width } = useChartWidth();
  if (values.length < 2) {
    return <div className="red-index-chart-empty">股债利差历史暂未取得</div>;
  }
  const left = 4;
  const right = width - 4;
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = Math.max(0.01, max - min);
  const points = values
    .map((value, position) => {
      const x = left + (position / (values.length - 1)) * (right - left);
      const y = 112 - ((value - min) / span) * 94;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const current = values[values.length - 1];
  const ticks = yearTicks(index.history);

  return (
    <div className="red-index-chart-wrap">
      <div className="red-index-chart-head">
        <span>股债利差走势</span>
        <strong>{current.toFixed(2)}pp</strong>
      </div>
      <div className="red-index-chart-frame" ref={chartRef}>
        <svg className="red-index-chart red-index-spread-chart" viewBox={`0 0 ${width} 150`} role="img"
          aria-label={`股债利差近十年走势，当前 ${current.toFixed(2)} 个百分点`}>
          <line x1={left} y1="112" x2={right} y2="112" className="red-index-chart-axis" />
          {ticks.map((tick) => {
            const tickX = left + (tick.index / (index.history.length - 1)) * (right - left);
            return (
              <g key={tick.year}>
                {tick.index > 0 && (
                  <line
                    x1={tickX}
                    y1="8"
                    x2={tickX}
                    y2="112"
                    className="red-index-chart-grid"
                  />
                )}
                <line
                  x1={tickX}
                  y1="112"
                  x2={tickX}
                  y2="116"
                  className="red-index-chart-tick"
                />
                <text
                  x={tickX}
                  y="130"
                  textAnchor={tick.index === 0 ? "start" : "middle"}
                  className="red-index-chart-label"
                >
                  {tick.year}
                </text>
              </g>
            );
          })}
          <polyline points={points} className="red-index-chart-line" />
          <circle cx={right} cy={112 - ((current - min) / span) * 94} r="4" className="red-index-chart-dot" />
          <text x={left} y="146" className="red-index-chart-label">{formatDay(index.history[0]?.day ?? "")}</text>
          <text x={right} y="146" textAnchor="end" className="red-index-chart-label">{formatDay(index.asOf)}</text>
          <text x={left} y={Math.max(12, 112 - ((max - min) / span) * 94 - 4)} className="red-index-chart-label">{max.toFixed(2)}</text>
          <text x={left} y="108" className="red-index-chart-label">{min.toFixed(2)}</text>
        </svg>
      </div>
    </div>
  );
}

function percent(value?: number): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(1)}%`;
}

function formatDay(value: string): string {
  if (!value) return "—";
  if (value.length === 8) return `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`;
  return value;
}

export { indexForFund };
