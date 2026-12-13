import { useEffect, useMemo, useState } from "react";
import {
  api,
  formatError,
  formatPercent,
  type RedIndexBoard
} from "../../api";
import {
  RED_POSTER_TEMPLATES,
  pickRedPosterTemplate,
  redIndexPosterImageData,
  redPosterTemplateName,
  type RedPosterTemplateId
} from "../../redIndexPoster";
import { LineChart } from "../../chart";
import { useMobile } from "../context";
import { loadRedIndex } from "../redIndexCache";
import {
  AppBar,
  Banner,
  Button,
  Card,
  Page,
  SectionTitle,
  Spinner
} from "../ui";

function formatDay(value?: string): string {
  if (!value) return "—";
  return value.length === 8
    ? `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`
    : value;
}

function plainPercent(value?: number, digits = 2): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(digits)}%`;
}

function temperatureTone(value?: number | null): string {
  if (value == null) return "neutral";
  if (value <= 20) return "low";
  if (value <= 40) return "cool";
  if (value <= 60) return "neutral";
  if (value <= 80) return "warm";
  return "high";
}

export function RedIndexScreen({ selected }: { selected?: string }) {
  const { back, toast } = useMobile();
  const [board, setBoard] = useState<RedIndexBoard | null>(null);
  const [active, setActive] = useState(selected ?? "");
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [template, setTemplate] = useState<"auto" | RedPosterTemplateId>("auto");
  const [error, setError] = useState("");

  const load = async (force = false) => {
    if (force) setRefreshing(true);
    else setLoading(true);
    try {
      const value = await loadRedIndex(force);
      setBoard(value);
      setError("");
      if (!active) setActive(value.indices[0]?.code ?? "");
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const current = board?.indices.find((index) => index.code === active) ?? board?.indices[0];

  const spreadPoints = useMemo(() => current?.history
    .filter((point) => point.spread != null)
    .map((point) => ({ label: formatDay(point.day).slice(5), value: point.spread as number })) ?? [],
  [current]);
  const resolvedTemplate = template === "auto" && current
    ? pickRedPosterTemplate(`${current.code}-${current.asOf}`)
    : template === "auto"
      ? "magazine"
      : template;

  const exportPoster = async () => {
    if (!board || !current || exporting) return;
    setExporting(true);
    try {
      const data = redIndexPosterImageData(current, board, resolvedTemplate);
      const saved = await api.saveMobileImage(`红利指数-${current.name}-${current.asOf}.png`, data);
      if (saved) toast("红利指数海报已保存到系统选择的位置");
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setExporting(false);
    }
  };

  return (
    <Page>
      <AppBar
        title="红利指数估值"
        subtitle={board ? `截至 ${formatDay(board.asOf)} · ${board.source}` : "四指数温度与估值"}
        onBack={back}
        actions={<Button variant="ghost" disabled={refreshing || !board} onClick={() => void load(true)}>{refreshing ? "刷新中…" : "刷新"}</Button>}
        compact
      />
      <div className="m-scroll with-detail-cta">
        <div className="m-container">
          {loading && !board && <Spinner label="正在读取官方指数估值…" />}
          {error && <Banner tone="warn">{error}</Banner>}
          {board && (
            <>
              <Card>
                <SectionTitle title="四指数温度排名" hint={`10Y 国债 ${board.bondYield == null ? "—" : `${board.bondYield.toFixed(2)}%`}`} />
                <div className="m-red-ranking">
                  {[...board.indices].sort((left, right) => (left.temperature ?? 101) - (right.temperature ?? 101)).map((index, position) => (
                    <button
                      type="button"
                      key={index.code}
                      className={`m-red-rank ${index.code === current?.code ? "active" : ""}`}
                      onClick={() => setActive(index.code)}
                    >
                      <span>{position + 1}</span>
                      <span><b>{index.name}</b><small>{index.code} · {index.temperatureLabel}</small></span>
                      <i><em className={temperatureTone(index.temperature)} style={{ width: `${index.temperature ?? 0}%` }} /></i>
                      <strong className={temperatureTone(index.temperature)}>{index.temperature == null ? "—" : index.temperature.toFixed(1)}°</strong>
                    </button>
                  ))}
                </div>
              </Card>

              {current && (
                <>
                  <Card className="m-red-hero-card">
                    <div className="m-red-hero-head">
                      <div><span>综合温度</span><strong className={temperatureTone(current.temperature)}>{current.temperature == null ? "—" : current.temperature.toFixed(1)}</strong><em>°</em></div>
                      <b className={`m-temp-label ${temperatureTone(current.temperature)}`}>{current.temperatureLabel}</b>
                    </div>
                    <p>温度覆盖 {Math.round(current.temperatureCoverage * 100)}% · 更新至 {current.asOf}</p>
                    <div className="m-temp-band"><i style={{ left: `${Math.min(100, Math.max(0, current.temperature ?? 0))}%` }} /></div>
                    <div className="m-score-label-row"><span>低估</span><span>偏低</span><span>中性</span><span>偏高</span><span>高估</span></div>
                  </Card>

                  <div className="m-red-metrics">
                    <div><span>指数点位</span><b>{current.close?.toFixed(2) ?? "—"}</b><em className={current.changePct && current.changePct > 0 ? "up" : current.changePct && current.changePct < 0 ? "down" : ""}>{formatPercent(current.changePct)}</em></div>
                    <div><span>PE TTM</span><b>{current.pe?.toFixed(2) ?? "—"}</b><em>10年 {plainPercent(current.pePercentiles.tenYear, 1)}</em></div>
                    <div><span>PB</span><b>{current.pb?.toFixed(2) ?? "—"}</b><em>{current.pbPercentile == null ? "来源未披露" : `历史 ${plainPercent(current.pbPercentile, 1)}`}</em></div>
                    <div><span>股息率</span><b>{plainPercent(current.dividendYield)}</b><em>{current.dividendSource ?? "官方估值表"}</em></div>
                    <div><span>股债利差</span><b>{current.spread == null ? "—" : `${current.spread.toFixed(2)}pp`}</b><em>{plainPercent(current.spreadPercentiles.tenYear, 1)} 分位</em></div>
                    <div><span>RSI(14)</span><b>{current.rsi?.toFixed(0) ?? "—"}</b><em>{current.rsiZone === "layout" ? "布局参考区" : current.rsiZone === "takeProfit" ? "止盈参考区" : "中性区"}</em></div>
                  </div>

                  <Card className="m-chart-card">
                    <SectionTitle title="股债利差走势" hint={`${spreadPoints.length} 个点`} />
                    {spreadPoints.length > 1
                      ? <LineChart points={spreadPoints} height={240} digits={2} />
                      : <div className="m-inline-loading">历史利差数据暂不可用。</div>}
                  </Card>

                  <Card>
                    <SectionTitle title="52 周位置与年线" hint={current.asOf} />
                    <div className="m-red-range">
                      <span>{current.pricePosition == null ? "—" : `${current.pricePosition.toFixed(0)}%`}</span>
                      <i><em style={{ left: `${Math.min(100, Math.max(0, current.pricePosition ?? 0))}%` }} /></i>
                      <div><small>低 {current.low52w?.toFixed(2) ?? "—"}</small><small>高 {current.high52w?.toFixed(2) ?? "—"}</small></div>
                    </div>
                    <div className="m-red-cross-grid">
                      <div><span>52周涨幅</span><b className={current.return52w == null || current.return52w === 0 ? "" : current.return52w > 0 ? "up" : "down"}>{formatPercent(current.return52w)}</b></div>
                      <div><span>距高点</span><b>{formatPercent(current.drawdown52w)}</b></div>
                      <div><span>年线偏离</span><b>{formatPercent(current.ma250Deviation)}</b></div>
                      <div><span>PB 来源</span><b>{current.pbSource ?? "—"}</b></div>
                    </div>
                  </Card>

                  <Card>
                    <SectionTitle title="海报版式" hint={redPosterTemplateName(resolvedTemplate)} />
                    <select
                      className="select"
                      aria-label="红利指数海报版式"
                      value={template}
                      onChange={(event) => setTemplate(event.target.value as "auto" | RedPosterTemplateId)}
                    >
                      <option value="auto">自动轮换（推荐）</option>
                      {RED_POSTER_TEMPLATES.map((item) => (
                        <option key={item.id} value={item.id}>{item.name}</option>
                      ))}
                    </select>
                    <p className="m-chart-note">六套版式可轮换使用，降低连续发布时的画面相似度。</p>
                  </Card>

                  {current.rsiBacktest && (
                    <Card>
                      <SectionTitle title="RSI 40 / 70 回测" hint={`${current.rsiBacktest.start} 至 ${current.rsiBacktest.end}`} />
                      <div className="m-red-cross-grid">
                        <div><span>策略年化</span><b className={current.rsiBacktest.annualized === 0 ? "" : current.rsiBacktest.annualized > 0 ? "up" : "down"}>{formatPercent(current.rsiBacktest.annualized)}</b></div>
                        <div><span>买入持有</span><b>{formatPercent(current.rsiBacktest.buyHoldAnnualized)}</b></div>
                        <div><span>策略最大回撤</span><b>{formatPercent(current.rsiBacktest.maxDrawdown)}</b></div>
                        <div><span>持有最大回撤</span><b>{formatPercent(current.rsiBacktest.buyHoldMaxDrawdown)}</b></div>
                        <div><span>已完成回合</span><b>{current.rsiBacktest.rounds}</b></div>
                        <div><span>胜率</span><b>{plainPercent(current.rsiBacktest.winRate)}</b></div>
                        <div><span>在场时间</span><b>{plainPercent(current.rsiBacktest.timeInMarket)}</b></div>
                        <div><span>当前状态</span><b>{current.rsiBacktest.openPosition ? "持仓中" : "空仓"}</b></div>
                      </div>
                      <p className="m-chart-note">价格口径，不复权、不扣费用。历史回测不代表未来表现。</p>
                    </Card>
                  )}

                  <Card>
                    <SectionTitle title="四指数矩阵" />
                    <div className="m-red-matrix-wrap">
                      <table className="m-red-matrix">
                        <thead><tr><th>指数</th><th>温度</th><th>PE</th><th>股息</th><th>利差</th><th>RSI</th></tr></thead>
                        <tbody>
                          {board.indices.map((index) => (
                            <tr key={index.code} className={index.code === current.code ? "active" : ""} onClick={() => setActive(index.code)}>
                              <td><b>{index.name}</b><small>{index.code}</small></td>
                              <td className={temperatureTone(index.temperature)}>{index.temperature?.toFixed(1) ?? "—"}</td>
                              <td>{index.pe?.toFixed(2) ?? "—"}</td>
                              <td>{plainPercent(index.dividendYield)}</td>
                              <td>{index.spread?.toFixed(2) ?? "—"}</td>
                              <td>{index.rsi?.toFixed(0) ?? "—"}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </Card>
                  {board.warnings.map((warning) => <Banner tone="warn" key={warning}>{warning}</Banner>)}
                  <p className="m-chart-note">数据来源：{board.source} · 仅供个人研究，不构成投资建议。</p>
                </>
              )}
            </>
          )}
        </div>
      </div>
      <div className="m-detail-cta">
        <Button onClick={back}>返回基金</Button>
        <Button variant="primary" icon="share" disabled={!current || exporting} onClick={() => void exportPoster()}>
          {exporting ? "正在生成…" : "保存指数海报"}
        </Button>
      </div>
    </Page>
  );
}
