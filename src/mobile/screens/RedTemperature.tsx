import { useEffect, useMemo, useState } from "react";
import {
  api,
  formatError,
  formatPercent,
  type FundRow,
  type RedIndexBoard,
  type TemperatureCard
} from "../../api";
import { redIndexPosterImageData } from "../../redIndexPoster";
import { LineChart } from "../../chart";
import { useMobile } from "../context";
import {
  AppBar,
  Banner,
  Button,
  Card,
  EmptyState,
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
  const [error, setError] = useState("");

  const load = async (force = false) => {
    if (force) setRefreshing(true);
    else setLoading(true);
    try {
      const value = await api.redIndexValuation(force);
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

  const exportPoster = async () => {
    if (!board || !current || exporting) return;
    setExporting(true);
    try {
      const data = redIndexPosterImageData(current, board);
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
                      <div><span>52周涨幅</span><b className={current.return52w && current.return52w > 0 ? "up" : "down"}>{formatPercent(current.return52w)}</b></div>
                      <div><span>距高点</span><b>{formatPercent(current.drawdown52w)}</b></div>
                      <div><span>年线偏离</span><b>{formatPercent(current.ma250Deviation)}</b></div>
                      <div><span>PB 来源</span><b>{current.pbSource ?? "—"}</b></div>
                    </div>
                  </Card>

                  {current.rsiBacktest && (
                    <Card>
                      <SectionTitle title="RSI 40 / 70 回测" hint={`${current.rsiBacktest.start} 至 ${current.rsiBacktest.end}`} />
                      <div className="m-red-cross-grid">
                        <div><span>策略年化</span><b className="up">{formatPercent(current.rsiBacktest.annualized)}</b></div>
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

function drawPoster(row: FundRow, card: TemperatureCard): string | null {
  const canvas = document.createElement("canvas");
  canvas.width = 1080;
  canvas.height = 1920;
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) return null;
  const background = ctx.createLinearGradient(0, 0, 0, 1920);
  background.addColorStop(0, "#30220f");
  background.addColorStop(0.55, "#18150f");
  background.addColorStop(1, "#0c0e0e");
  ctx.fillStyle = background;
  ctx.fillRect(0, 0, 1080, 1920);
  ctx.fillStyle = "rgba(242,179,95,.12)";
  ctx.beginPath();
  ctx.arc(900, 180, 300, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "rgba(255,255,255,.48)";
  ctx.font = '500 25px "PingFang SC", sans-serif';
  ctx.fillText("基金看板 · 净值温度卡", 72, 100);
  ctx.fillStyle = "#f6efe4";
  ctx.font = '700 64px "PingFang SC", sans-serif';
  ctx.fillText(row.name, 72, 210, 900);
  ctx.fillStyle = "rgba(255,255,255,.52)";
  ctx.font = '500 27px "PingFang SC", sans-serif';
  ctx.fillText(`${row.code} · ${row.kind}`, 72, 260);
  const reading = card.reading;
  if (reading) {
    const centerX = 540;
    const centerY = 690;
    ctx.strokeStyle = "rgba(255,255,255,.13)";
    ctx.lineWidth = 34;
    ctx.beginPath();
    ctx.arc(centerX, centerY, 230, -Math.PI / 2, Math.PI * 1.5);
    ctx.stroke();
    ctx.strokeStyle = "#f2b35f";
    ctx.beginPath();
    ctx.arc(centerX, centerY, 230, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * Math.min(1, reading.temperature / 100));
    ctx.stroke();
    ctx.fillStyle = "#fff7e8";
    ctx.textAlign = "center";
    ctx.font = '760 174px "PingFang SC", sans-serif';
    ctx.fillText(reading.temperature.toFixed(0), centerX, centerY + 45);
    ctx.font = '600 34px "PingFang SC", sans-serif';
    ctx.fillStyle = "#f2c37a";
    ctx.fillText("净值温度", centerX, centerY + 105);
    ctx.textAlign = "left";
    const items = [
      ["净值日", reading.navDay],
      ["区间起点", reading.windowStart],
      ["区间涨跌", formatPercent(reading.rate)],
      ["距区间高点", formatPercent(reading.fromHigh)]
    ];
    items.forEach(([label, value], index) => {
      const x = 100 + (index % 2) * 470;
      const y = 1060 + Math.floor(index / 2) * 185;
      ctx.fillStyle = "rgba(255,255,255,.46)";
      ctx.font = '500 25px "PingFang SC", sans-serif';
      ctx.fillText(label, x, y);
      ctx.fillStyle = "#f4c37a";
      ctx.font = '700 48px "PingFang SC", sans-serif';
      ctx.fillText(value, x, y + 58);
    });
    ctx.fillStyle = "rgba(255,255,255,.58)";
    ctx.font = '500 25px "PingFang SC", sans-serif';
    ctx.fillText(`${reading.source} · 仅供个人研究，不构成投资建议`, 72, 1760);
  } else {
    ctx.fillStyle = "#f4c37a";
    ctx.font = '600 42px "PingFang SC", sans-serif';
    ctx.fillText(card.message ?? "暂时无法计算净值温度", 72, 600);
  }
  ctx.fillStyle = "rgba(255,255,255,.38)";
  ctx.font = '500 22px "PingFang SC", sans-serif';
  ctx.fillText(card.expectedDay ? `预期净值日 ${card.expectedDay}` : "", 72, 1815);
  return canvas.toDataURL("image/png").split(",", 2)[1];
}

export function TemperatureScreen({ code }: { code: string }) {
  const { board, back, toast } = useMobile();
  const row = board.rows.find((item) => item.code === code);
  const [card, setCard] = useState<TemperatureCard | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    api.fundTemperature(code)
      .then((value) => { if (active) setCard(value); })
      .catch((reason) => { if (active) setError(formatError(reason)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [code]);

  if (!row) {
    return <Page><AppBar title="温度卡" onBack={back} /><EmptyState icon="warning" title="基金不在看板中" /></Page>;
  }

  const save = async () => {
    if (!card || !card.reading || saving) {
      if (card?.message) toast(card.message);
      return;
    }
    setSaving(true);
    try {
      const data = drawPoster(row, card);
      if (!data) throw new Error("无法绘制温度卡");
      const saved = await api.saveMobileImage(`温度卡-${row.code}-${card.reading.navDay}.png`, data);
      if (saved) toast("温度卡已保存");
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Page>
      <AppBar title="温度卡" subtitle={`${row.name} · ${row.code}`} onBack={back} compact />
      <div className="m-scroll with-detail-cta">
        <div className="m-container">
          {loading && <Spinner label="正在计算净值温度…" />}
          {error && <Banner tone="error">{error}</Banner>}
          {card && (
            <>
              <div className="m-temperature-poster">
                <div className="m-temp-poster-top"><span>基金看板 · 净值温度</span><span>{card.expectedDay}</span></div>
                <h2>{row.name}</h2>
                <p>{row.code} · {row.kind}</p>
                {card.reading ? (
                  <>
                    <div className="m-temp-ring" style={{ background: `conic-gradient(#f2b35f 0 ${card.reading.temperature}%, rgba(255,255,255,.1) ${card.reading.temperature}% 100%)` }}>
                      <div><b>{card.reading.temperature.toFixed(0)}</b><span>净值温度</span></div>
                    </div>
                    <div className="m-temp-poster-grid">
                      <div><span>净值日</span><b>{card.reading.navDay}</b></div>
                      <div><span>区间起点</span><b>{card.reading.windowStart}</b></div>
                      <div><span>区间涨跌</span><b>{formatPercent(card.reading.rate)}</b></div>
                      <div><span>距区间高点</span><b>{formatPercent(card.reading.fromHigh)}</b></div>
                    </div>
                  </>
                ) : (
                  <div className="m-temp-message">{card.message ?? "暂时无法计算净值温度"}</div>
                )}
                <div className="m-temp-poster-foot"><span>{card.reading?.source ?? "公开净值历史"}</span><span>仅供个人研究</span></div>
              </div>
              {card.message && <Banner tone="warn">{card.message}</Banner>}
              <Card>
                <SectionTitle title="导出说明" />
                <p className="m-chart-note">Android 首版保存 1080×1920 PNG，可通过系统文件选择器保存后再分享。桌面端的逐页视频合并暂不在手机端生成，避免在低端设备上进行长时间 H.264 编码。</p>
              </Card>
            </>
          )}
        </div>
      </div>
      <div className="m-detail-cta">
        <Button onClick={back}>返回</Button>
        <Button variant="primary" icon="download" disabled={!card?.reading || saving} onClick={() => void save()}>
          {saving ? "正在生成…" : "保存 PNG 温度卡"}
        </Button>
      </div>
    </Page>
  );
}
