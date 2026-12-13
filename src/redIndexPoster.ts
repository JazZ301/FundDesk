import type { RedIndexBoard, RedIndexValuation } from "./api";
import {
  BRAND,
  INK,
  MUTED,
  MONO,
  POSTER_HEIGHT,
  POSTER_WIDTH,
  SERIF,
  card,
  chip,
  day,
  drawPercentileRow,
  drawRangeBar,
  drawSemiGauge,
  drawSparkline,
  fillRounded,
  fittedText,
  footer,
  historyClose,
  historySpread,
  miniIndexStrip,
  number,
  palette,
  percent,
  percentile,
  pickBySeed,
  rule,
  signed,
  temperatureText,
  text,
  verticalText
} from "./canvasPosterKit";

export type RedPosterTemplateId =
  | "magazine"
  | "dashboard"
  | "broadside"
  | "compare"
  | "receipt"
  | "weekly";

export const RED_POSTER_TEMPLATES: {
  id: RedPosterTemplateId;
  name: string;
  hint: string;
}[] = [
  { id: "magazine", name: "杂志封面", hint: "大标题、主温度、三条关键指标，留白舒展" },
  { id: "dashboard", name: "仪表盘", hint: "深色底、环形温度表、2×3 指标网格" },
  { id: "broadside", name: "竖排大字报", hint: "竖排标题、超大温度、纸张质感，首帧辨识度高" },
  { id: "compare", name: "对比双栏", hint: "便宜信号与贵信号左右对照" },
  { id: "receipt", name: "估值小票", hint: "白底等宽数字、虚线分隔、盖章式温度" },
  { id: "weekly", name: "周报时间轴", hint: "较上周变化、趋势线与四指数排名" }
];

const TEMPLATE_IDS = RED_POSTER_TEMPLATES.map((template) => template.id);

function background(
  ctx: CanvasRenderingContext2D,
  top: string,
  bottom: string
) {
  const gradient = ctx.createLinearGradient(0, 0, 0, POSTER_HEIGHT);
  gradient.addColorStop(0, top);
  gradient.addColorStop(1, bottom);
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);
}

function paperTexture(ctx: CanvasRenderingContext2D, base: string) {
  ctx.fillStyle = base;
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);
  ctx.save();
  ctx.globalAlpha = 0.035;
  ctx.strokeStyle = "#6b5a3e";
  for (let y = 24; y < POSTER_HEIGHT; y += 9) {
    ctx.beginPath();
    ctx.moveTo(0, y + Math.sin(y * 0.07) * 2);
    ctx.lineTo(POSTER_WIDTH, y + Math.cos(y * 0.05) * 2);
    ctx.stroke();
  }
  ctx.restore();
}

function headerBrand(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  options?: { dark?: boolean; label?: string }
) {
  const dark = options?.dark ?? false;
  chip(
    ctx,
    options?.label ?? "红利族 · 指数估值",
    112,
    120,
    22,
    dark ? "#e9d8b2" : BRAND,
    dark ? "rgba(255,255,255,0.10)" : "#eadfcb",
    22
  );
  text(ctx, `截至 ${day(index.asOf)}`, 968, 120, 22, dark ? "#aeb9c9" : MUTED, 500, "right");
}

function metricValue(value?: number | null, digits = 2): string {
  return number(value, digits);
}

function paintMagazine(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) {
  background(ctx, "#f8f1e4", "#efe7da");
  const tone = palette(index.temperature);
  headerBrand(ctx, index);
  text(ctx, "红利指数估值", 112, 232, 72, INK, 760, "left", 560);
  fittedText(ctx, index.name, 112, 302, 50, 520, INK, 700);
  text(
    ctx,
    `10Y 国债 ${board.bondYield == null ? "—" : `${board.bondYield.toFixed(2)}%`}`,
    968,
    300,
    23,
    MUTED,
    500,
    "right"
  );
  rule(ctx, 112, 338, 856);

  card(ctx, 112, 368, 856, 304, { radius: 22 });
  text(ctx, "综合温度", 148, 412, 24, MUTED, 600);
  text(ctx, temperatureText(index.temperature), 144, 548, 144, tone.strong, 780, "left", 380);
  text(ctx, index.temperatureLabel, 148, 600, 42, tone.strong, 700);
  text(ctx, `温度覆盖 ${Math.round(index.temperatureCoverage * 100)}%`, 932, 412, 21, MUTED, 500, "right");
  text(ctx, "温度越高 · 估值越贵", 932, 600, 21, MUTED, 500, "right");

  const barX = 148;
  const barY = 622;
  const barW = 784;
  const segments = ["#4b9b76", "#627fc0", "#899099", "#d2a039", "#d25b54"];
  segments.forEach((color, position) => {
    ctx.fillStyle = color;
    ctx.fillRect(barX + barW * position / segments.length, barY, barW / segments.length + 1, 18);
  });
  const markerX = barX + barW * Math.min(100, Math.max(0, index.temperature ?? 0)) / 100;
  fillRounded(ctx, markerX - 9, barY - 5, 18, 30, 5, INK);
  text(ctx, "0", barX, 660, 19, MUTED, 500, "center");
  text(ctx, "50", barX + barW / 2, 660, 19, MUTED, 500, "center");
  text(ctx, "100", barX + barW, 660, 19, MUTED, 500, "center");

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
  card(ctx, 112, 700, 856, 170, { radius: 18 });
  metrics.forEach((metric, position) => {
    const columnX = 112 + position * (856 / 5);
    if (position > 0) {
      ctx.strokeStyle = "#e9e1d2";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(columnX, 722);
      ctx.lineTo(columnX, 848);
      ctx.stroke();
    }
    text(ctx, metric.label, columnX + 16, 740, 19, MUTED, 600);
    text(ctx, metric.value, columnX + 16, 796, metric.value.length > 7 ? 26 : 32, INK, 700, "left", 139);
    text(ctx, metric.note, columnX + 16, 834, 17, MUTED, 500, "left", 140);
  });

  card(ctx, 112, 902, 856, 280, { radius: 22 });
  text(ctx, "PE 与股债利差分位", 148, 948, 27, INK, 700);
  text(ctx, "红色更贵 · 绿色更便宜", 932, 946, 18, MUTED, 500, "right");
  drawPercentileRow(ctx, 148, 1008, "PE 分位", [
    ["1年", index.pePercentiles.oneYear],
    ["5年", index.pePercentiles.fiveYear],
    ["10年", index.pePercentiles.tenYear]
  ], false);
  drawPercentileRow(ctx, 148, 1102, "股债利差分位", [
    ["1年", index.spreadPercentiles.oneYear],
    ["5年", index.spreadPercentiles.fiveYear],
    ["10年", index.spreadPercentiles.tenYear]
  ], true);
  text(
    ctx,
    index.tenYearComplete
      ? "10 年分位按完整十年区间计算"
      : `10 年分位按 ${day(index.historyStart)} 起全部可用历史计算`,
    148,
    1158,
    18,
    MUTED,
    500
  );

  card(ctx, 112, 1214, 856, 210, { radius: 22 });
  text(ctx, "52 周位置", 148, 1260, 27, INK, 700);
  text(ctx, index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`, 932, 1264, 38, INK, 750, "right");
  drawRangeBar(ctx, 148, 1296, 784, index.pricePosition ?? 0);
  text(ctx, `低 ${number(index.low52w)}`, 148, 1342, 19, MUTED, 500);
  text(ctx, `高 ${number(index.high52w)}`, 932, 1342, 19, MUTED, 500, "right");
  [
    ["52 周涨幅", percent(index.return52w, true)],
    ["距 52 周高点", percent(index.drawdown52w)],
    ["年线偏离", percent(index.ma250Deviation, true)]
  ].forEach(([label, value], position) => {
    const x = 148 + position * 272;
    text(ctx, label, x, 1378, 19, MUTED, 600);
    text(ctx, value, x, 1408, 28, INK, 700);
  });

  const trend = historySpread(index);
  card(ctx, 112, 1456, 856, 228, { radius: 18 });
  text(ctx, "股债利差走势", 148, 1502, 27, INK, 700);
  if (trend.length >= 2) {
    const current = trend[trend.length - 1];
    text(ctx, `${current.toFixed(2)}pp`, 932, 1506, 27, INK, 750, "right");
    drawSparkline(ctx, trend, 204, 1532, 692, 102, "#b77f25", "rgba(183,127,37,0.08)");
    text(ctx, day(index.history[0]?.day ?? ""), 204, 1666, 16, MUTED, 500);
    text(ctx, day(index.asOf), 896, 1666, 16, MUTED, 500, "right");
  } else {
    text(ctx, "历史数据暂未取得", 148, 1560, 22, MUTED, 500);
  }

  text(ctx, "四指数温度", 148, 1724, 24, INK, 700);
  miniIndexStrip(ctx, board, 112, 1742, 856, index.code);
  footer(ctx, board, {
    y: 1848,
    note: index.pb == null ? "该指数 PB 暂无公开来源，温度按其余维度重新加权。" : undefined
  });
}

function paintDashboard(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) {
  background(ctx, "#0d1a2d", "#05090f");
  const tone = palette(index.temperature);
  headerBrand(ctx, index, { dark: true });
  text(ctx, "红利指数估值", 112, 226, 56, "#f3f6fb", 760);
  text(ctx, index.name, 112, 292, 40, "#c7d2e2", 650);
  text(ctx, `${index.code} · ${day(index.asOf)}`, 968, 292, 20, "#8492a8", 500, "right");

  card(ctx, 112, 368, 440, 660, {
    radius: 26,
    fill: "rgba(255,255,255,0.045)",
    stroke: "rgba(255,255,255,0.13)"
  });
  drawSemiGauge(ctx, 332, 742, 202, index.temperature ?? 0, 30);
  text(ctx, temperatureText(index.temperature), 332, 884, 128, "#ffffff", 800, "center", 400);
  text(ctx, index.temperatureLabel, 332, 946, 38, tone.strong, 750, "center");
  text(ctx, "综合温度 · 越高越贵", 332, 992, 18, "#8896ab", 500, "center");
  text(ctx, `温度覆盖 ${Math.round(index.temperatureCoverage * 100)}%`, 332, 1018, 17, "#8492a8", 500, "center");

  const metrics = [
    ["PE TTM", metricValue(index.pe), `10年 ${percentile(index.pePercentiles.tenYear)}`],
    ["PB", metricValue(index.pb), index.pb == null ? "来源未披露" : `历史 ${percentile(index.pbPercentile)}`],
    ["股息率", percent(index.dividendYield), "中证官方估值表"],
    ["股债利差", index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`, `10年 ${percentile(index.spreadPercentiles.tenYear)}`],
    ["52 周位置", index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`, "区间低点到高点"],
    ["52 周涨幅", percent(index.return52w, true), `距高点 ${percent(index.drawdown52w)}`]
  ];
  metrics.forEach(([label, value, note], position) => {
    const column = position % 2;
    const row = Math.floor(position / 2);
    const x = 580 + column * 194;
    const y = 368 + row * 214;
    card(ctx, x, y, 182, 198, {
      radius: 18,
      fill: column === 0 ? "rgba(255,255,255,0.055)" : "rgba(255,255,255,0.035)",
      stroke: "rgba(255,255,255,0.11)"
    });
    text(ctx, label, x + 16, y + 36, 17, "#8f9db2", 600);
    fittedText(ctx, value, x + 16, y + 96, 30, 150, "#f4f7fb", 750);
    text(ctx, note, x + 16, y + 136, 15, "#77859a", 500, "left", 150);
  });

  card(ctx, 112, 1060, 856, 320, {
    radius: 22,
    fill: "rgba(255,255,255,0.04)",
    stroke: "rgba(255,255,255,0.11)"
  });
  text(ctx, "股债利差走势", 148, 1106, 26, "#eef3fa", 700);
  const spread = historySpread(index);
  if (spread.length >= 2) {
    text(ctx, `${spread[spread.length - 1].toFixed(2)}pp`, 932, 1110, 26, "#eef3fa", 750, "right");
    drawSparkline(ctx, spread, 188, 1140, 704, 168, "#d6a84a", "rgba(214,168,74,0.10)");
    text(ctx, day(index.history[0]?.day ?? ""), 188, 1340, 15, "#7d8ba0", 500);
    text(ctx, day(index.asOf), 892, 1340, 15, "#7d8ba0", 500, "right");
  } else {
    text(ctx, "历史数据暂未取得", 148, 1180, 20, "#7d8ba0", 500);
  }

  text(ctx, "四指数温度", 112, 1436, 22, "#c7d2e2", 650);
  miniIndexStrip(ctx, board, 112, 1456, 856, index.code, { dark: true, height: 102 });
  card(ctx, 112, 1590, 856, 208, {
    radius: 22,
    fill: "rgba(255,255,255,0.04)",
    stroke: "rgba(255,255,255,0.10)"
  });
  text(ctx, "本期观察", 148, 1636, 24, "#eef3fa", 700);
  const observation = [
    `综合温度 ${temperatureText(index.temperature)}°，处于「${index.temperatureLabel}」区间。`,
    `PE 10 年分位 ${percentile(index.pePercentiles.tenYear)}，股债利差 ${index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`}。`,
    `52 周位置 ${index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`}，距高点 ${percent(index.drawdown52w)}。`
  ];
  observation.forEach((line, position) => {
    text(ctx, "·", 148, 1680 + position * 38, 20, BRAND, 700);
    text(ctx, line, 168, 1680 + position * 38, 19, "#aeb9c9", 500, "left", 760);
  });
  footer(ctx, board, { color: "#6f7d91", lineColor: "rgba(255,255,255,0.12)", y: 1848 });
}

function paintBroadside(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) {
  paperTexture(ctx, "#f3ead8");
  ctx.fillStyle = "rgba(160,55,42,0.10)";
  ctx.fillRect(92, 0, 8, POSTER_HEIGHT);
  ctx.fillStyle = "rgba(160,55,42,0.06)";
  ctx.fillRect(108, 0, 2, POSTER_HEIGHT);

  chip(ctx, "红利族 · 指数估值", 150, 122, 22, "#8d2f26", "#eadbc2", 22);
  text(ctx, `${index.code} · ${day(index.asOf)}`, 968, 122, 21, "#6e6252", 500, "right");

  verticalText(ctx, "红利指数估值", 196, 300, 92, 108, "#201d19", 700, SERIF);
  text(ctx, index.name, 356, 330, 52, "#2b2620", 700, "left", 560);
  text(ctx, "DIVIDEND VALUATION", 358, 382, 18, "#8a7a63", 600, "left", 560, MONO);

  text(ctx, temperatureText(index.temperature), 356, 1010, 280, "#9b322d", 780, "left", 560, SERIF);
  text(ctx, "°", 838, 1010, 118, "#9b322d", 700, "left", 130, SERIF);
  text(ctx, `估值温度 · ${index.temperatureLabel}`, 360, 1092, 48, "#3a332a", 650, "left", 560);

  ctx.save();
  ctx.translate(840, 560);
  ctx.rotate(-8 * Math.PI / 180);
  fillRounded(ctx, -78, -78, 156, 156, 14, "rgba(155,50,45,0.92)");
  text(ctx, "估值", 0, -12, 40, "#fff4e2", 750, "center", 140, SERIF);
  text(ctx, "温度", 0, 40, 40, "#fff4e2", 750, "center", 140, SERIF);
  ctx.restore();

  rule(ctx, 356, 1180, 420, "#c9b89d");
  const stats = [
    ["PE TTM", number(index.pe)],
    ["PE 10年", percentile(index.pePercentiles.tenYear)],
    ["股息率", percent(index.dividendYield)],
    ["股债利差", index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`]
  ];
  stats.forEach(([label, value], position) => {
    const x = 356 + position * 154;
    text(ctx, label, x, 1226, 18, "#7a6b57", 600);
    text(ctx, value, x, 1274, 28, "#2b2620", 700, "left", 148, MONO);
  });

  rule(ctx, 356, 1320, 590, "#d3c3aa");
  text(ctx, "52 周位置", 356, 1372, 20, "#7a6b57", 600);
  text(ctx, index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`, 946, 1372, 26, "#2b2620", 750, "right", 180, MONO);
  drawRangeBar(ctx, 356, 1398, 590, index.pricePosition ?? 0, { markerColor: "#2b2620" });
  text(ctx, `低 ${number(index.low52w)}`, 356, 1448, 18, "#7a6b57", 500);
  text(ctx, `高 ${number(index.high52w)}`, 946, 1448, 18, "#7a6b57", 500, "right");

  text(ctx, "四指数温度", 150, 1540, 22, "#5d5242", 650);
  miniIndexStrip(ctx, board, 150, 1560, 780, index.code, { height: 96 });
  text(ctx, "红利指数估值 · 日更海报", 150, 1712, 18, "#8a7a63", 600, "left", 420, MONO);
  text(ctx, `截至 ${day(index.asOf)}`, 930, 1712, 18, "#8a7a63", 500, "right");
  footer(ctx, board, { margin: 150, width: 780, y: 1762, lineColor: "#d3c3aa", color: "#8a7a63" });
}

function paintCompare(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) {
  const left = ctx.createLinearGradient(0, 0, 540, 0);
  left.addColorStop(0, "#edf6ef");
  left.addColorStop(1, "#f5faf6");
  ctx.fillStyle = left;
  ctx.fillRect(0, 0, 540, POSTER_HEIGHT);
  const right = ctx.createLinearGradient(540, 0, 1080, 0);
  right.addColorStop(0, "#fdf4f2");
  right.addColorStop(1, "#fbefed");
  ctx.fillStyle = right;
  ctx.fillRect(540, 0, 540, POSTER_HEIGHT);
  ctx.strokeStyle = "rgba(60,60,60,0.18)";
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.moveTo(540, 280);
  ctx.lineTo(540, 1700);
  ctx.stroke();

  chip(ctx, "红利族 · 指数估值", 112, 116, 22, BRAND, "#eadfcb", 22);
  text(ctx, `截至 ${day(index.asOf)}`, 968, 116, 21, MUTED, 500, "right");
  text(ctx, "便宜信号", 112, 206, 64, "#226b4f", 780);
  text(ctx, "贵信号", 968, 206, 64, "#9b322d", 780, "right");
  text(ctx, index.name, 112, 262, 36, INK, 650);
  text(ctx, `${index.code} · 综合温度 ${temperatureText(index.temperature)}° · ${index.temperatureLabel}`, 540, 262, 21, MUTED, 500, "center");

  text(ctx, temperatureText(index.temperature), 112, 440, 132, palette(index.temperature).strong, 800, "left", 300);
  text(ctx, "°", 360, 440, 70, palette(index.temperature).strong, 700, "left", 60);
  text(ctx, "综合温度", 430, 400, 24, MUTED, 600);
  text(ctx, "温度越高，估值越贵", 430, 436, 20, MUTED, 500);

  const barX = 112;
  const barY = 500;
  const barW = 856;
  ["#4b9b76", "#5f7fbd", "#899099", "#d2a039", "#d25b54"].forEach((color, position, list) => {
    ctx.fillStyle = color;
    ctx.fillRect(barX + barW * position / list.length, barY, barW / list.length + 1, 16);
  });
  const marker = barX + barW * Math.min(100, Math.max(0, index.temperature ?? 0)) / 100;
  fillRounded(ctx, marker - 9, barY - 8, 18, 32, 5, INK);
  text(ctx, "0°", barX, barY + 56, 18, MUTED, 500);
  text(ctx, "100°", barX + barW, barY + 56, 18, MUTED, 500, "right");

  const leftRows: [string, string, string][] = [
    ["股息率", percent(index.dividendYield), index.dividendSource ?? "中证官方估值表"],
    ["股债利差 10 年分位", percentile(index.spreadPercentiles.tenYear), index.spread == null ? "利差暂缺" : `${index.spread.toFixed(2)}pp · 越高越便宜`],
    ["52 周位置", index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`, `低 ${number(index.low52w)} / 高 ${number(index.high52w)}`]
  ];
  const rightRows: [string, string, string][] = [
    ["PE 10 年分位", percentile(index.pePercentiles.tenYear), `PE ${number(index.pe)}`],
    ["PB 历史分位", percentile(index.pbPercentile), index.pb == null ? "来源未披露" : `PB ${number(index.pb)}`],
    ["距 52 周高点", percent(index.drawdown52w), `52 周涨幅 ${percent(index.return52w, true)}`]
  ];

  text(ctx, "更便宜的证据", 112, 630, 22, "#226b4f", 700);
  leftRows.forEach(([label, value, note], position) => {
    const y = 670 + position * 260;
    card(ctx, 112, y, 404, 224, {
      radius: 22,
      fill: "rgba(255,255,255,0.72)",
      stroke: "rgba(34,107,79,0.22)"
    });
    text(ctx, label, 140, y + 48, 20, "#3f6d59", 600, "left", 348);
    fittedText(ctx, value, 140, y + 126, 58, 330, "#1f5a43", 780);
    text(ctx, note, 140, y + 178, 17, "#648575", 500, "left", 348);
  });

  text(ctx, "更贵的证据", 564, 630, 22, "#9b322d", 700);
  rightRows.forEach(([label, value, note], position) => {
    const y = 670 + position * 260;
    card(ctx, 564, y, 404, 224, {
      radius: 22,
      fill: "rgba(255,255,255,0.72)",
      stroke: "rgba(155,50,45,0.20)"
    });
    text(ctx, label, 592, y + 48, 20, "#8a4a45", 600, "left", 348);
    fittedText(ctx, value, 592, y + 126, 58, 330, "#8f2f29", 780);
    text(ctx, note, 592, y + 178, 17, "#9b706b", 500, "left", 348);
  });

  card(ctx, 112, 1500, 856, 260, {
    radius: 24,
    fill: "rgba(255,255,255,0.70)",
    stroke: "rgba(37,40,45,0.12)"
  });
  text(ctx, "综合判断", 148, 1546, 24, INK, 700);
  const lines = [
    `温度 ${temperatureText(index.temperature)}°，处于「${index.temperatureLabel}」区间；`,
    `便宜侧看股息率 ${percent(index.dividendYield)}、利差 ${index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`}；`,
    `贵侧看 PE 10 年分位 ${percentile(index.pePercentiles.tenYear)}、52 周位置 ${index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`}。`
  ];
  lines.forEach((line, position) => {
    text(ctx, "·", 148, 1594 + position * 44, 20, BRAND, 700);
    text(ctx, line, 168, 1594 + position * 44, 19, "#5f5c55", 500, "left", 760);
  });
  text(ctx, "便宜与贵同时存在时，以综合温度和个人规则为准。", 148, 1726, 17, MUTED, 500, "left", 780);
  footer(ctx, board, { y: 1826 });
}

function paintReceipt(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) {
  ctx.fillStyle = "#efede6";
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);
  ctx.save();
  ctx.globalAlpha = 0.10;
  ctx.fillStyle = "#9c9587";
  for (let y = 20; y < POSTER_HEIGHT; y += 28) {
    for (let x = 20 + (y % 56); x < POSTER_WIDTH; x += 56) {
      ctx.beginPath();
      ctx.arc(x, y, 1.2, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  ctx.restore();

  const left = 140;
  const top = 110;
  const width = 800;
  const bottom = 1820;
  ctx.fillStyle = "#fffefb";
  ctx.fillRect(left, top, width, bottom - top);
  ctx.save();
  ctx.strokeStyle = "#d9d3c7";
  ctx.lineWidth = 1.5;
  ctx.strokeRect(left, top, width, bottom - top);
  ctx.restore();
  for (let x = left; x < left + width; x += 24) {
    ctx.fillStyle = "#efede6";
    ctx.beginPath();
    ctx.moveTo(x, top);
    ctx.lineTo(x + 12, top - 12);
    ctx.lineTo(x + 24, top);
    ctx.closePath();
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(x, bottom);
    ctx.lineTo(x + 12, bottom + 12);
    ctx.lineTo(x + 24, bottom);
    ctx.closePath();
    ctx.fill();
  }

  text(ctx, "红利估值小票", left + 48, top + 86, 54, "#1f1f1f", 750, "left", 520, MONO);
  text(ctx, "DIVIDEND VALUATION RECEIPT", left + 50, top + 122, 16, "#857f74", 600, "left", 560, MONO);
  text(ctx, day(index.asOf), left + width - 48, top + 88, 22, "#4d4a44", 600, "right", 260, MONO);
  text(ctx, index.code, left + width - 48, top + 122, 18, "#857f74", 500, "right", 260, MONO);
  rule(ctx, left + 48, top + 158, width - 96, "#bdb5a7", true);

  const rows: [string, string][] = [
    ["指数名称", index.name],
    ["指数点位", number(index.close)],
    ["当日涨跌", percent(index.changePct, true)],
    ["PE TTM", number(index.pe)],
    ["PE 10年分位", percentile(index.pePercentiles.tenYear)],
    ["PB", number(index.pb)],
    ["股息率", percent(index.dividendYield)],
    ["股债利差", index.spread == null ? "—" : `${index.spread.toFixed(2)}pp`],
    ["52周位置", index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`],
    ["52周涨幅", percent(index.return52w, true)]
  ];
  rows.forEach(([label, value], position) => {
    const y = top + 220 + position * 62;
    text(ctx, label, left + 48, y, 21, "#5d5a53", 500, "left", 330, MONO);
    text(ctx, value, left + width - 48, y, 24, "#1f1f1f", 650, "right", 380, MONO);
    if (position < rows.length - 1) {
      rule(ctx, left + 48, y + 20, width - 96, "#e5e0d6", true);
    }
  });

  rule(ctx, left + 48, top + 878, width - 96, "#bdb5a7", true);
  fillRounded(ctx, left + 48, top + 920, width - 96, 230, 12, "#f7f4ec");
  text(ctx, "综合温度", left + 78, top + 970, 22, "#6b675f", 600, "left", 220, MONO);
  text(ctx, temperatureText(index.temperature), left + 76, top + 1092, 96, palette(index.temperature).strong, 800, "left", 330, MONO);
  text(ctx, "°", left + 340, top + 1092, 54, palette(index.temperature).strong, 700, "left", 60, MONO);
  text(ctx, index.temperatureLabel, left + width - 78, top + 1000, 32, palette(index.temperature).strong, 700, "right", 230);
  text(ctx, `温度覆盖 ${Math.round(index.temperatureCoverage * 100)}%`, left + width - 78, top + 1042, 16, "#7e7a72", 500, "right", 230, MONO);
  text(ctx, "温度越高 · 估值越贵", left + width - 78, top + 1104, 16, "#7e7a72", 500, "right", 230, MONO);

  ctx.save();
  ctx.translate(left + width - 115, top + 1200);
  ctx.rotate(-10 * Math.PI / 180);
  ctx.strokeStyle = "rgba(165,55,46,0.72)";
  ctx.lineWidth = 4;
  ctx.beginPath();
  ctx.arc(0, 0, 76, 0, Math.PI * 2);
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(0, 0, 64, 0, Math.PI * 2);
  ctx.stroke();
  text(ctx, "估值", 0, -8, 28, "rgba(165,55,46,0.82)", 750, "center", 120, SERIF);
  text(ctx, "温度", 0, 32, 28, "rgba(165,55,46,0.82)", 750, "center", 120, SERIF);
  ctx.restore();

  rule(ctx, left + 48, top + 1360, width - 96, "#bdb5a7", true);
  text(ctx, "注：本小票为个人估值记录，不构成投资建议。", left + 48, top + 1404, 17, "#6d6961", 500, "left", width - 96, MONO);
  text(ctx, `数据来源：${board.source}`, left + 48, top + 1440, 16, "#8a857b", 500, "left", width - 96, MONO);
  text(ctx, `NO. ${index.code}-${index.asOf}`, left + 48, top + 1500, 18, "#4d4a44", 600, "left", 420, MONO);
  text(ctx, "THANK YOU", left + width - 48, top + 1500, 18, "#8a857b", 600, "right", 260, MONO);
  ctx.save();
  ctx.fillStyle = "#1f1f1f";
  let x = left + 48;
  for (let position = 0; position < 42; position += 1) {
    const barWidth = [2, 4, 2, 6, 3][position % 5];
    ctx.fillRect(x, top + 1536, barWidth, 54);
    x += barWidth + 4;
  }
  ctx.restore();
  text(ctx, `生成于 ${day(index.asOf)} · 红利指数估值`, left + 48, top + 1636, 16, "#8a857b", 500, "left", width - 96, MONO);
}

function percentileRank(values: number[], current: number): number | null {
  const finite = values.filter((value) => Number.isFinite(value));
  if (!finite.length) return null;
  return finite.filter((value) => value <= current).length / finite.length * 100;
}

function rollingValues(values: number[], window: number): (number | null)[] {
  return values.map((_, index) => {
    if (index + 1 < window) return null;
    const slice = values.slice(index + 1 - window, index + 1);
    return slice.reduce((sum, value) => sum + value, 0) / slice.length;
  });
}

function temperatureEstimate(index: RedIndexValuation): { delta: number | null; note: string } {
  const points = index.history.filter(
    (point) => point.pe != null && point.spread != null && Number.isFinite(point.close)
  );
  if (points.length < 60) return { delta: null, note: "周变化数据不足" };
  const closes = points.map((point) => point.close);
  const ma = rollingValues(closes, 50);
  const position = closes.map((_, index) => {
    const start = Math.max(0, index - 51);
    const window = closes.slice(start, index + 1);
    const low = Math.min(...window);
    const high = Math.max(...window);
    return high === low ? 50 : (closes[index] - low) / (high - low) * 100;
  });
  const temperatures: (number | null)[] = [];
  const peHistory: number[] = [];
  const spreadHistory: number[] = [];
  const maDeviationHistory: number[] = [];
  const positionHistory: number[] = [];
  points.forEach((point, pointIndex) => {
    peHistory.push(point.pe as number);
    spreadHistory.push(point.spread as number);
    const maValue = ma[pointIndex];
    const maDeviation = maValue == null ? null : (point.close / maValue - 1) * 100;
    if (maDeviation != null) maDeviationHistory.push(maDeviation);
    positionHistory.push(position[pointIndex]);
    const components: [number | null, number][] = [
      [spreadHistory.length ? 100 - (percentileRank(spreadHistory, point.spread as number) ?? 50) : null, 35],
      [percentileRank(peHistory, point.pe as number), 20],
      [index.pbPercentile ?? null, 15],
      [maDeviation == null ? null : percentileRank(maDeviationHistory, maDeviation), 15],
      [percentileRank(positionHistory, position[pointIndex]), 15]
    ];
    let weighted = 0;
    let weight = 0;
    components.forEach(([value, itemWeight]) => {
      if (value == null || !Number.isFinite(value)) return;
      weighted += Math.min(100, Math.max(0, value)) * itemWeight;
      weight += itemWeight;
    });
    temperatures.push(weight ? weighted / weight : null);
  });
  const last = points[points.length - 1].day;
  const cutoff = new Date(`${day(last)}T00:00:00`);
  cutoff.setDate(cutoff.getDate() - 7);
  const cutoffText = cutoff.toISOString().slice(0, 10).replaceAll("-", "");
  let weekIndex = -1;
  for (let index = points.length - 1; index >= 0; index -= 1) {
    if (points[index].day <= cutoffText) {
      weekIndex = index;
      break;
    }
  }
  const now = temperatures[temperatures.length - 1];
  const weekAgo = weekIndex >= 0 ? temperatures[weekIndex] : null;
  if (now == null || weekAgo == null) return { delta: null, note: "周变化数据不足" };
  return { delta: now - weekAgo, note: "周变化按采样历史模型估算" };
}

function paintWeekly(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) {
  background(ctx, "#f8f5ee", "#f1ece1");
  const tone = palette(index.temperature);
  chip(ctx, "红利低波 · 周报", 112, 120, 22, BRAND, "#eadfcb", 22);
  text(ctx, `截至 ${day(index.asOf)}`, 968, 120, 21, MUTED, 500, "right");
  text(ctx, "本周估值温度", 112, 224, 54, INK, 760);
  text(ctx, index.name, 112, 282, 36, "#5d5a53", 650);

  const estimate = temperatureEstimate(index);
  text(ctx, temperatureText(index.temperature), 112, 450, 150, tone.strong, 800, "left", 360);
  text(ctx, "°", 400, 450, 76, tone.strong, 700, "left", 70);
  text(ctx, index.temperatureLabel, 500, 400, 46, tone.strong, 750);
  text(ctx, "综合温度", 500, 448, 22, MUTED, 600);
  if (estimate.delta == null) {
    text(ctx, "较上周 —", 112, 520, 24, MUTED, 600);
  } else {
    const deltaColor = estimate.delta > 0 ? "#b04741" : estimate.delta < 0 ? "#2f7d5e" : "#6d6a63";
    fillRounded(ctx, 112, 486, 260, 52, 26, "rgba(255,255,255,0.72)");
    text(ctx, `较上周 ${signed(estimate.delta)}`, 242, 522, 24, deltaColor, 700, "center", 236);
  }
  text(ctx, estimate.note, 500, 492, 17, MUTED, 500, "left", 380);

  card(ctx, 112, 566, 856, 370, { radius: 24 });
  text(ctx, "近一年指数走势", 148, 612, 25, INK, 700);
  const closes = historyClose(index);
  const recent = closes.slice(-60);
  if (recent.length >= 2) {
    const change = recent[recent.length - 1] / recent[0] - 1;
    text(ctx, percent(change * 100, true), 932, 616, 24, change >= 0 ? "#b04741" : "#2f7d5e", 750, "right");
    drawSparkline(ctx, recent, 168, 646, 744, 210, "#8b6f3e", "rgba(139,111,62,0.09)");
    text(ctx, day(index.history[Math.max(0, index.history.length - 60)]?.day ?? ""), 168, 896, 15, MUTED, 500);
    text(ctx, day(index.asOf), 912, 896, 15, MUTED, 500, "right");
  } else {
    text(ctx, "历史数据暂未取得", 148, 700, 20, MUTED, 500);
  }

  text(ctx, "四指数温度排名", 112, 998, 24, INK, 700);
  text(ctx, "从低到高", 968, 998, 17, MUTED, 500, "right");
  const ranked = [...board.indices].sort(
    (left, right) => (left.temperature ?? 101) - (right.temperature ?? 101)
  );
  ranked.forEach((item, position) => {
    const y = 1026 + position * 96;
    const itemTone = palette(item.temperature);
    if (item.code === index.code) {
      fillRounded(ctx, 112, y, 856, 80, 14, itemTone.soft);
    }
    text(ctx, String(position + 1).padStart(2, "0"), 138, y + 50, 24, "#9a9388", 700, "left", 50, MONO);
    text(ctx, item.name, 200, y + 38, 22, INK, 650, "left", 300);
    text(ctx, item.code, 200, y + 65, 16, MUTED, 500, "left", 180, MONO);
    fillRounded(ctx, 500, y + 34, 270, 12, 6, "#e7e1d5");
    fillRounded(ctx, 500, y + 34, 270 * Math.min(100, Math.max(0, item.temperature ?? 0)) / 100, 12, 6, itemTone.strong);
    text(ctx, item.temperature == null ? "—" : item.temperature.toFixed(1), 806, y + 48, 28, itemTone.strong, 750, "right", 80);
    text(ctx, item.temperatureLabel, 934, y + 46, 17, itemTone.strong, 600, "right", 80);
  });

  card(ctx, 112, 1444, 856, 270, { radius: 24 });
  text(ctx, "本周观察", 148, 1490, 25, INK, 700);
  const observation = [
    `温度 ${temperatureText(index.temperature)}°，处于「${index.temperatureLabel}」；`,
    `PE 10 年分位 ${percentile(index.pePercentiles.tenYear)}，股息率 ${percent(index.dividendYield)}；`,
    `52 周位置 ${index.pricePosition == null ? "—" : `${index.pricePosition.toFixed(0)}%`}，距高点 ${percent(index.drawdown52w)}。`
  ];
  observation.forEach((line, position) => {
    text(ctx, "·", 148, 1540 + position * 44, 20, BRAND, 700);
    text(ctx, line, 168, 1540 + position * 44, 19, "#5f5c55", 500, "left", 760);
  });
  text(ctx, "周报仅记录个人观察，不构成投资建议。", 148, 1680, 16, MUTED, 500);
  footer(ctx, board, { y: 1828 });
}

const PAINTERS: Record<RedPosterTemplateId, (
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard
) => void> = {
  magazine: paintMagazine,
  dashboard: paintDashboard,
  broadside: paintBroadside,
  compare: paintCompare,
  receipt: paintReceipt,
  weekly: paintWeekly
};

export function pickRedPosterTemplate(seed: string): RedPosterTemplateId {
  return pickBySeed(TEMPLATE_IDS, seed);
}

export function redPosterTemplateName(id: RedPosterTemplateId): string {
  return RED_POSTER_TEMPLATES.find((template) => template.id === id)?.name ?? id;
}

export function paintRedIndexPoster(
  ctx: CanvasRenderingContext2D,
  index: RedIndexValuation,
  board: RedIndexBoard,
  template: RedPosterTemplateId = "magazine"
) {
  PAINTERS[template](ctx, index, board);
}

export function redIndexPosterImageData(
  index: RedIndexValuation,
  board: RedIndexBoard,
  template: RedPosterTemplateId = "magazine"
): string {
  const canvas = document.createElement("canvas");
  canvas.width = POSTER_WIDTH;
  canvas.height = POSTER_HEIGHT;
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) throw new Error("无法绘制红利指数海报");
  paintRedIndexPoster(ctx, index, board, template);
  return canvas.toDataURL("image/png").split(",", 2)[1];
}
