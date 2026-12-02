import type { RedIndexBoard, RedIndexValuation } from "./api";

const WIDTH = 1080;
const HEIGHT = 1920;
const FONT = '"PingFang SC", "Microsoft YaHei", sans-serif';
const PAPER = "#fffdf8";
const INK = "#25282d";
const MUTED = "#77766f";
const LINE = "#ded4c2";
const BRAND = "#b8872f";

type Palette = { strong: string; soft: string };

function palette(value?: number): Palette {
  if (value == null) return { strong: "#7b838d", soft: "#ecebe7" };
  if (value <= 20) return { strong: "#3d9270", soft: "#e4f2eb" };
  if (value <= 40) return { strong: "#5877bc", soft: "#e7edf9" };
  if (value <= 60) return { strong: "#767d86", soft: "#eeefef" };
  if (value <= 80) return { strong: "#c28c25", soft: "#fbf0d8" };
  return { strong: "#c94e48", soft: "#f9e4e1" };
}

function day(value: string): string {
  return value.length === 8
    ? `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`
    : value;
}

function percent(value?: number, signed = false): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const prefix = signed && value > 0 ? "+" : value < 0 ? "−" : "";
  return `${prefix}${Math.abs(value).toFixed(2)}%`;
}

function percentile(value?: number): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(1)}%`;
}

function number(value?: number, digits = 2): string {
  return value == null || !Number.isFinite(value)
    ? "—"
    : value.toLocaleString("zh-CN", {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits
    });
}

function rounded(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number
) {
  const r = Math.min(radius, width / 2, height / 2);
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + width - r, y);
  ctx.quadraticCurveTo(x + width, y, x + width, y + r);
  ctx.lineTo(x + width, y + height - r);
  ctx.quadraticCurveTo(x + width, y + height, x + width - r, y + height);
  ctx.lineTo(x + r, y + height);
  ctx.quadraticCurveTo(x, y + height, x, y + height - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function card(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius = 18
) {
  rounded(ctx, x, y, width, height, radius);
  ctx.fillStyle = PAPER;
  ctx.fill();
  ctx.strokeStyle = LINE;
  ctx.lineWidth = 2;
  ctx.stroke();
}

function text(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  size: number,
  color = INK,
  weight = 500,
  align: CanvasTextAlign = "left",
  maxWidth?: number
) {
  ctx.font = `${weight} ${size}px ${FONT}`;
  ctx.fillStyle = color;
  ctx.textAlign = align;
  ctx.textBaseline = "alphabetic";
  ctx.fillText(value, x, y, maxWidth);
}

function paint(ctx: CanvasRenderingContext2D, index: RedIndexValuation, board: RedIndexBoard) {
  const tone = palette(index.temperature);
  const background = ctx.createLinearGradient(0, 0, 0, HEIGHT);
  background.addColorStop(0, "#f8f1e4");
  background.addColorStop(1, "#efe7da");
  ctx.fillStyle = background;
  ctx.fillRect(0, 0, WIDTH, HEIGHT);

  rounded(ctx, 72, 62, 224, 42, 21);
  ctx.fillStyle = "#eadfcb";
  ctx.fill();
  text(ctx, "红利族 · 指数估值", 184, 91, 22, BRAND, 650, "center");

  text(ctx, "红利指数估值", 72, 178, 76, INK, 750);
  text(ctx, "红利族 · 温度观察", 1008, 104, 24, MUTED, 500, "right");
  text(ctx, `截至 ${day(index.asOf)}`, 1008, 138, 24, MUTED, 500, "right");

  text(ctx, index.name, 72, 254, 54, INK, 700);
  text(ctx, index.code, 72 + ctx.measureText(index.name).width + 32, 251, 26, MUTED, 500);
  text(ctx, `10Y 国债 ${board.bondYield == null ? "—" : `${board.bondYield.toFixed(2)}%`}`, 1008, 251, 24, MUTED, 500, "right");
  ctx.strokeStyle = LINE;
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.moveTo(72, 286);
  ctx.lineTo(1008, 286);
  ctx.stroke();

  card(ctx, 64, 316, 952, 304);
  text(ctx, "综合温度", 104, 366, 24, MUTED, 600);
  const temp = index.temperature == null ? "—" : index.temperature.toFixed(1);
  text(ctx, temp, 100, 505, 154, tone.strong, 780, "left", 380);
  text(ctx, index.temperatureLabel, 104, 552, 42, tone.strong, 700);
  text(ctx, `温度覆盖 ${Math.round(index.temperatureCoverage * 100)}%`, 1008, 366, 22, MUTED, 500, "right");
  text(ctx, "股债利差 35% · PE 20% · PB 15%", 1008, 402, 21, MUTED, 500, "right");
  text(ctx, "年线偏离 15% · 价格位置 15%", 1008, 434, 21, MUTED, 500, "right");

  const barX = 104;
  const barY = 578;
  const barW = 872;
  const segments = [
    { width: 0.2, color: "#4b9b76" },
    { width: 0.2, color: "#627fc0" },
    { width: 0.2, color: "#899099" },
    { width: 0.2, color: "#d2a039" },
    { width: 0.2, color: "#d25b54" }
  ];
  let segmentX = barX;
  segments.forEach((segment) => {
    ctx.fillStyle = segment.color;
    ctx.fillRect(segmentX, barY, barW * segment.width, 22);
    segmentX += barW * segment.width;
  });
  const markerX = barX + barW * Math.min(100, Math.max(0, index.temperature ?? 0)) / 100;
  rounded(ctx, markerX - 10, barY - 6, 20, 34, 6);
  ctx.fillStyle = INK;
  ctx.fill();
  text(ctx, "0", barX, 626, 20, MUTED, 500, "center");
  text(ctx, "50", barX + barW / 2, 626, 20, MUTED, 500, "center");
  text(ctx, "100", barX + barW, 626, 20, MUTED, 500, "center");

  const metrics = [
    { label: "指数点位", value: number(index.close), note: percent(index.changePct, true) },
    { label: "PE TTM", value: number(index.pe), note: `10年 ${percentile(index.pePercentiles.tenYear)}` },
    {
      label: "PB",
      value: number(index.pb),
      note: index.pb == null ? "来源未披露" : `历史 ${percentile(index.pbPercentile)}`
    },
    { label: "股息率", value: percent(index.dividendYield), note: "中证官方估值表" },
    {
      label: "股债利差",
      value: index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`,
      note: "100/PE−10Y国债"
    }
  ];
  const gap = 12;
  const metricWidth = (952 - gap * 4) / 5;
  metrics.forEach((metric, position) => {
    const x = 64 + position * (metricWidth + gap);
    card(ctx, x, 656, metricWidth, 158, 14);
    text(ctx, metric.label, x + 14, 690, 19, MUTED, 600);
    text(ctx, metric.value, x + 14, 748, metric.value.length > 8 ? 26 : 32, INK, 700, "left", metricWidth - 28);
    text(ctx, metric.note, x + 14, 787, 16, MUTED, 500, "left", metricWidth - 28);
  });

  card(ctx, 64, 848, 952, 294);
  text(ctx, "PE 与股债利差分位", 92, 892, 26, INK, 700);
  text(ctx, "红色表示更贵，绿色表示更便宜", 988, 891, 17, MUTED, 500, "right");

  drawPercentileRow(ctx, 92, 950, "PE 分位", [
    ["1年", index.pePercentiles.oneYear],
    ["5年", index.pePercentiles.fiveYear],
    ["10年", index.pePercentiles.tenYear]
  ], false);
  drawPercentileRow(ctx, 92, 1052, "股债利差分位", [
    ["1年", index.spreadPercentiles.oneYear],
    ["5年", index.spreadPercentiles.fiveYear],
    ["10年", index.spreadPercentiles.tenYear]
  ], true);
  const historyNote = index.tenYearComplete
    ? "10 年分位按完整十年区间计算"
    : `10 年分位按 ${day(index.historyStart)} 起全部可用历史计算`;
  text(ctx, historyNote, 92, 1114, 17, MUTED, 500);

  card(ctx, 64, 1170, 952, 226);
  text(ctx, "52 周位置", 92, 1214, 26, INK, 700);
  text(ctx, index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`, 988, 1218, 34, INK, 750, "right");
  const rangeX = 92;
  const rangeY = 1248;
  const rangeW = 896;
  const gradient = ctx.createLinearGradient(rangeX, 0, rangeX + rangeW, 0);
  gradient.addColorStop(0, "#5ba983");
  gradient.addColorStop(0.5, "#c9a354");
  gradient.addColorStop(1, "#c75a55");
  rounded(ctx, rangeX, rangeY, rangeW, 16, 8);
  ctx.fillStyle = gradient;
  ctx.fill();
  const rangeMarker = rangeX + rangeW * Math.min(100, Math.max(0, index.pricePosition ?? 0)) / 100;
  rounded(ctx, rangeMarker - 9, rangeY - 8, 18, 32, 5);
  ctx.fillStyle = INK;
  ctx.fill();
  text(ctx, `低 ${number(index.low52w)}`, rangeX, 1301, 17, MUTED, 500);
  text(ctx, `高 ${number(index.high52w)}`, rangeX + rangeW, 1301, 17, MUTED, 500, "right");
  const priceStats = [
    ["52 周涨幅", percent(index.return52w, true)],
    ["距 52 周高点", percent(index.drawdown52w)],
    ["年线偏离", percent(index.ma250Deviation, true)]
  ];
  priceStats.forEach(([label, value], position) => {
    const x = 92 + position * 304;
    text(ctx, label, x, 1349, 19, MUTED, 600);
    text(ctx, value, x, 1380, 26, INK, 700);
  });

  drawTrend(ctx, index, 64, 1426, 952, 250);

  text(ctx, "四指数温度", 92, 1713, 24, INK, 700);
  const miniGap = 12;
  const miniWidth = (952 - miniGap * 3) / 4;
  board.indices.forEach((item, position) => {
    const x = 64 + position * (miniWidth + miniGap);
    const itemTone = palette(item.temperature);
    rounded(ctx, x, 1735, miniWidth, 92, 12);
    ctx.fillStyle = item.code === index.code ? itemTone.soft : PAPER;
    ctx.fill();
    ctx.strokeStyle = item.code === index.code ? itemTone.strong : LINE;
    ctx.lineWidth = item.code === index.code ? 3 : 2;
    ctx.stroke();
    text(ctx, item.name, x + 12, 1768, 18, INK, 650, "left", miniWidth - 24);
    text(ctx, item.temperature == null ? "—" : item.temperature.toFixed(1), x + 12, 1810, 30, itemTone.strong, 750);
    text(ctx, item.temperatureLabel, x + miniWidth - 12, 1810, 16, itemTone.strong, 600, "right");
  });

  ctx.strokeStyle = LINE;
  ctx.beginPath();
  ctx.moveTo(64, 1850);
  ctx.lineTo(1016, 1850);
  ctx.stroke();
  text(ctx, `数据来源：${board.source}`, 64, 1882, 16, MUTED, 500);
  text(ctx, "仅作个人数据记录与研究，不构成投资建议。", 1016, 1882, 16, MUTED, 500, "right");
  if (index.pb == null) {
    text(ctx, "该指数 PB 暂无公开来源，温度按其余维度重新加权。", 64, 1908, 15, MUTED, 500, "left", 950);
  }
}

function drawPercentileRow(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  label: string,
  values: [string, number | undefined][],
  inverse: boolean
) {
  text(ctx, label, x, y + 6, 21, INK, 650);
  values.forEach(([caption, value], position) => {
    const left = x + 142 + position * 252;
    const width = 210;
    const tone = palette(inverse ? 100 - (value ?? 50) : value);
    text(ctx, caption, left, y - 4, 17, MUTED, 500);
    text(ctx, percentile(value), left + width, y - 4, 20, INK, 700, "right");
    rounded(ctx, left, y + 12, width, 9, 5);
    ctx.fillStyle = "#ece8df";
    ctx.fill();
    rounded(ctx, left, y + 12, width * Math.min(100, Math.max(0, value ?? 0)) / 100, 9, 5);
    ctx.fillStyle = tone.strong;
    ctx.fill();
  });
}

function drawTrend(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  x: number,
  y: number,
  width: number,
  height: number
) {
  card(ctx, x, y, width, height);
  text(ctx, "股债利差走势", x + 28, y + 44, 24, INK, 700);
  const values = index.history
    .filter((point) => point.spread != null)
    .map((point) => point.spread as number);
  if (values.length < 2) {
    text(ctx, "历史数据暂未取得", x + 28, y + 112, 22, MUTED, 500);
    return;
  }
  const current = values[values.length - 1];
  text(ctx, `${current.toFixed(2)}pp`, x + width - 28, y + 48, 26, INK, 750, "right");
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = Math.max(0.01, max - min);
  const chartX = x + 28;
  const chartY = y + 72;
  const chartW = width - 56;
  const chartH = height - 106;
  ctx.beginPath();
  values.forEach((value, position) => {
    const px = chartX + chartW * position / (values.length - 1);
    const py = chartY + chartH - (value - min) / span * chartH;
    if (position === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  });
  ctx.strokeStyle = "#b77f25";
  ctx.lineWidth = 3;
  ctx.lineJoin = "round";
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(chartX + chartW, chartY + chartH - (current - min) / span * chartH, 5, 0, Math.PI * 2);
  ctx.fillStyle = "#b77f25";
  ctx.fill();
  text(ctx, day(index.history[0]?.day ?? ""), chartX, y + height - 14, 15, MUTED, 500);
  text(ctx, day(index.asOf), chartX + chartW, y + height - 14, 15, MUTED, 500, "right");
  text(ctx, max.toFixed(2), chartX, chartY + 4, 14, MUTED, 500);
  text(ctx, min.toFixed(2), chartX, chartY + chartH - 3, 14, MUTED, 500);
}

export function redIndexPosterImageData(index: RedIndexValuation, board: RedIndexBoard): string {
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) throw new Error("无法绘制红利指数海报");
  paint(ctx, index, board);
  return canvas.toDataURL("image/png").split(",", 2)[1];
}
