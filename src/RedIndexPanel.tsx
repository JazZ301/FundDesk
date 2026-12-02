import { useEffect, useMemo, useState } from "react";
import {
  api,
  formatError,
  formatPercent,
  RedIndexBoard,
  RedIndexValuation,
  RedPercentiles
} from "./api";
import { redIndexPosterImageData } from "./redIndexPoster";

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
  const [board, setBoard] = useState<RedIndexBoard | null>(null);
  const [selected, setSelected] = useState(initialCode ?? "");
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState("");
  const [exportStatus, setExportStatus] = useState("");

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
      const assets = board.indices.map((index) => ({
        name: index.name,
        code: index.code,
        day: formatDay(index.asOf),
        cover: redIndexPosterImageData(index, board)
      }));
      const output = await api.writeRedIndexPosters(folder, assets);
      setExportStatus(`已导出 ${output.files.length} 张海报至 ${output.folder}`);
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
          <button className="ghost small" onClick={() => void exportPoster()} disabled={exporting || refreshing}>
            {exporting ? "生成中…" : "导出全部海报"}
          </button>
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

      <RedIndexDetail index={current} />
      {board.warnings.length > 0 && (
        <p className="red-index-warning">{board.warnings.join(" · ")}</p>
      )}
      {error && <p className="red-index-warning">{error}</p>}
      {exportStatus && <p className="red-index-export-status" role="status">{exportStatus}</p>}
    </section>
  );
}

function RedIndexDetail({ index }: { index: RedIndexValuation }) {
  const tone = temperatureTone(index.temperature);
  const missingPb = index.pb == null;
  const spreadText = index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`;
  const yieldText = index.dividendYield == null ? "—" : `${index.dividendYield.toFixed(2)}%`;
  const peText = index.pe == null ? "—" : index.pe.toFixed(2);
  const pbText = index.pb == null ? "—" : index.pb.toFixed(2);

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

      <SpreadTrend index={index} />

      <p className="red-index-source">
        PE、点位和分位来自中证指数官方日线；股息率来自官方估值表；10Y 国债来自中债。
        股债利差按 100/PE − 10Y 国债计算，不是股息率减国债。
        {!index.tenYearComplete && ` 10 年分位按 ${formatDay(index.historyStart)} 起全部可用历史计算。`}
        {missingPb
          ? "该指数 PB 暂无公开来源，温度按其余维度重新加权。"
          : "PB 及 PB 分位来自蛋卷基金。"}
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

function SpreadTrend({ index }: { index: RedIndexValuation }) {
  const values = useMemo(
    () => index.history.filter((point) => point.spread != null).map((point) => point.spread as number),
    [index.history]
  );
  if (values.length < 2) {
    return <div className="red-index-chart-empty">股债利差历史暂未取得</div>;
  }
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = Math.max(0.01, max - min);
  const points = values
    .map((value, position) => {
      const x = 8 + (position / (values.length - 1)) * 704;
      const y = 112 - ((value - min) / span) * 94;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const current = values[values.length - 1];

  return (
    <div className="red-index-chart-wrap">
      <div className="red-index-chart-head">
        <span>股债利差走势</span>
        <strong>{current.toFixed(2)}pp</strong>
      </div>
      <svg className="red-index-chart" viewBox="0 0 720 130" role="img"
        aria-label={`股债利差近十年走势，当前 ${current.toFixed(2)} 个百分点`}>
        <line x1="8" y1="112" x2="712" y2="112" className="red-index-chart-axis" />
        <polyline points={points} className="red-index-chart-line" />
        <circle cx="712" cy={112 - ((current - min) / span) * 94} r="4" className="red-index-chart-dot" />
        <text x="8" y="124" className="red-index-chart-label">{formatDay(index.history[0]?.day ?? "")}</text>
        <text x="712" y="124" textAnchor="end" className="red-index-chart-label">{formatDay(index.asOf)}</text>
        <text x="8" y={Math.max(12, 112 - ((max - min) / span) * 94 - 4)} className="red-index-chart-label">{max.toFixed(2)}</text>
        <text x="8" y="108" className="red-index-chart-label">{min.toFixed(2)}</text>
      </svg>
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
