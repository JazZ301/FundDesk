import type { TemperatureReading } from "./api";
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
  fillRounded,
  percent,
  pickBySeed,
  rounded,
  rule,
  text,
  wrapText
} from "./canvasPosterKit";

export type TemperatureTemplateId =
  | "gauge"
  | "thermometer"
  | "weather"
  | "journal"
  | "minimal"
  | "stair";

export type TemperatureTemplate = {
  id: TemperatureTemplateId;
  name: string;
  hint: string;
};

export const TEMPERATURE_TEMPLATES: TemperatureTemplate[] = [
  { id: "gauge", name: "深蓝仪表", hint: "品牌主视觉，深色底与四档刻度" },
  { id: "thermometer", name: "竖版温度计", hint: "真实温度计柱、刻度与大数字" },
  { id: "weather", name: "天气隐喻", hint: "晴、多云、降温、寒潮对应四档" },
  { id: "journal", name: "手账便签", hint: "浅色纸纹、胶带与手写感标题" },
  { id: "minimal", name: "极简大字", hint: "90% 留白，只留温度、档位和净值日" },
  { id: "stair", name: "阶梯进度", hint: "四档台阶与当前位置，强调定投路径" }
];

const TEMPLATE_IDS = TEMPERATURE_TEMPLATES.map((template) => template.id);

export type TemperatureBand = {
  start: number;
  color: string;
  label: string;
  weather: string;
  weatherLabel: string;
};

export const TEMPERATURE_BANDS: TemperatureBand[] = [
  { start: 0, color: "#60e89a", label: "按计划定投", weather: "晴", weatherLabel: "适合按计划" },
  { start: 30, color: "#ffd16d", label: "常规观察", weather: "多云", weatherLabel: "保持观察" },
  { start: 70, color: "#ff8178", label: "减少定投", weather: "降温", weatherLabel: "放慢节奏" },
  { start: 90, color: "#ff4c55", label: "暂停定投", weather: "寒潮", weatherLabel: "暂停定投" }
];

export function temperatureBand(value: number): TemperatureBand {
  return TEMPERATURE_BANDS.reduce(
    (current, band) => band.start <= value ? band : current
  );
}

export function pickTemperatureTemplate(seed: string): TemperatureTemplateId {
  return pickBySeed(TEMPLATE_IDS, seed);
}

export function temperatureTemplateName(id: TemperatureTemplateId): string {
  return TEMPERATURE_TEMPLATES.find((template) => template.id === id)?.name ?? id;
}

function background(ctx: CanvasRenderingContext2D, top: string, bottom: string) {
  const gradient = ctx.createLinearGradient(0, 0, 0, POSTER_HEIGHT);
  gradient.addColorStop(0, top);
  gradient.addColorStop(1, bottom);
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);
}

function paper(ctx: CanvasRenderingContext2D, base: string) {
  ctx.fillStyle = base;
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);
  ctx.save();
  ctx.globalAlpha = 0.05;
  ctx.strokeStyle = "#8b7453";
  for (let x = 0; x < POSTER_WIDTH; x += 28) {
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, POSTER_HEIGHT);
    ctx.stroke();
  }
  for (let y = 0; y < POSTER_HEIGHT; y += 28) {
    ctx.beginPath();
    ctx.moveTo(0, y);
    ctx.lineTo(POSTER_WIDTH, y);
    ctx.stroke();
  }
  ctx.restore();
}

function header(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading,
  options?: { dark?: boolean; label?: string }
) {
  const dark = options?.dark ?? false;
  chip(
    ctx,
    options?.label ?? "红利低波 · 定投温度",
    96,
    120,
    22,
    dark ? "#dce9ff" : BRAND,
    dark ? "rgba(255,255,255,0.10)" : "#eadfcb",
    22
  );
  text(ctx, `净值日 ${reading.navDay}`, 984, 120, 21, dark ? "#9fb0c8" : MUTED, 500, "right");
  text(ctx, fund.name, 96, 206, 40, dark ? "#eef4ff" : INK, 700, "left", 720);
  text(ctx, fund.code, 984, 206, 19, dark ? "#8092ad" : MUTED, 500, "right", 180, MONO);
}

function metricPair(
  ctx: CanvasRenderingContext2D,
  reading: TemperatureReading,
  x: number,
  y: number,
  width: number,
  options?: { dark?: boolean; gap?: number }
) {
  const dark = options?.dark ?? false;
  const gap = options?.gap ?? 20;
  const itemWidth = (width - gap) / 2;
  const items = [
    { label: "净值涨跌", value: percent(reading.rate) },
    { label: "距近一年高点", value: percent(reading.fromHigh) }
  ];
  items.forEach((item, index) => {
    const itemX = x + index * (itemWidth + gap);
    card(ctx, itemX, y, itemWidth, 150, {
      radius: 18,
      fill: dark ? "rgba(255,255,255,0.06)" : "rgba(255,255,255,0.72)",
      stroke: dark ? "rgba(255,255,255,0.13)" : "#e5ddcf"
    });
    text(ctx, item.label, itemX + 22, y + 40, 19, dark ? "#9fb0c8" : MUTED, 600);
    text(ctx, item.value, itemX + 22, y + 104, 42, dark ? "#ffffff" : INK, 750, "left", itemWidth - 44);
  });
}

function sourceLine(
  ctx: CanvasRenderingContext2D,
  reading: TemperatureReading,
  options?: { dark?: boolean; y?: number }
) {
  const dark = options?.dark ?? false;
  const y = options?.y ?? 1770;
  text(
    ctx,
    `近 250 个交易日复权净值区间 · 数据来源 ${reading.source}`,
    96,
    y,
    18,
    dark ? "#7185a5" : "#8a8174",
    500,
    "left",
    850
  );
  text(
    ctx,
    "仅作个人定投观察记录，不构成投资建议。",
    984,
    y,
    18,
    dark ? "#7185a5" : "#8a8174",
    500,
    "right",
    520
  );
}

function paintGauge(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) {
  const { temperature, rate, fromHigh } = reading;
  const band = temperatureBand(temperature);
  const x = 96;
  const right = 930;
  const chartWidth = right - x;
  const white = "#fff5df";
  const secondary = "#b7c5dc";
  const bg = ctx.createRadialGradient(500, 624, 0, 500, 624, 1300);
  bg.addColorStop(0, "#142747");
  bg.addColorStop(1, "#050c1d");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);

  text(ctx, `净值日  ${reading.navDay}`, x, 214, 40, secondary, 600);
  text(ctx, "红利低波", x, 375, 122, white, 800);
  text(ctx, "定投温度", x, 512, 122, white, 800);
  const characters = Array.from(fund.name);
  const split = characters.length > 22 ? Math.ceil(characters.length / 2) : characters.length;
  text(ctx, characters.slice(0, split).join(""), x, 609, 52, white, 700);
  const wrapped = split < characters.length;
  if (wrapped) text(ctx, characters.slice(split).join(""), x, 666, 52, white, 700);
  text(ctx, `${temperature}°`, x, 947, 206, band.color, 800, "left", 485);
  text(ctx, band.label, 580, 919, 68, band.color, 750, "left", 350);

  const marker = x + chartWidth * temperature / 100;
  ctx.beginPath();
  ctx.moveTo(marker - 17, 978);
  ctx.lineTo(marker + 17, 978);
  ctx.lineTo(marker, 1006);
  ctx.closePath();
  ctx.fillStyle = white;
  ctx.fill();

  TEMPERATURE_BANDS.forEach(({ start, color }, index) => {
    const end = TEMPERATURE_BANDS[index + 1]?.start ?? 100;
    ctx.fillStyle = color;
    ctx.fillRect(x + chartWidth * start / 100, 1015, chartWidth * (end - start) / 100, 32);
  });
  text(ctx, "0°", x, 1095, 31, secondary, 600);
  text(ctx, "100°", right - 68, 1095, 31, secondary, 600, "left", 68);
  text(ctx, "按计划投", x, 1150, 38, TEMPERATURE_BANDS[0].color, 700, "left", 200);
  text(ctx, "观察", 470, 1150, 38, TEMPERATURE_BANDS[1].color, 700, "left", 160);
  text(ctx, "减投或暂停", 719, 1150, 38, TEMPERATURE_BANDS[2].color, 700, "left", 211);

  text(ctx, "净值涨跌", x, 1256, 41, secondary, 600, "left", 360);
  text(ctx, "距近一年区间高点", 501, 1256, 41, secondary, 600, "left", 429);
  text(ctx, percent(rate), x, 1353, 83, white, 750, "left", 388);
  text(ctx, percent(fromHigh), 501, 1353, 83, white, 750, "left", 429);

  text(ctx, "近 250 个交易日复权净值区间 · 个人策略记录", x, 1455, 33, secondary, 500);
  text(ctx, `数据来源  ${reading.source}`, x, 1503, 33, secondary, 500);
}

function paintThermometer(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) {
  paper(ctx, "#fbf7ef");
  const band = temperatureBand(reading.temperature);
  header(ctx, fund, reading);

  const tubeX = 176;
  const tubeY = 330;
  const tubeW = 116;
  const tubeH = 1120;
  const bulbX = tubeX + tubeW / 2;
  const bulbY = tubeY + tubeH + 62;
  const bulbR = 112;

  ctx.save();
  rounded(ctx, tubeX, tubeY, tubeW, tubeH, tubeW / 2);
  ctx.fillStyle = "#fffdf9";
  ctx.fill();
  ctx.strokeStyle = "#d9cdb8";
  ctx.lineWidth = 3;
  ctx.stroke();

  rounded(ctx, tubeX + 12, tubeY + 12, tubeW - 24, tubeH - 12, (tubeW - 24) / 2);
  ctx.clip();
  const level = tubeY + tubeH - tubeH * Math.min(100, Math.max(0, reading.temperature)) / 100;
  const fill = ctx.createLinearGradient(0, tubeY + tubeH, 0, tubeY);
  fill.addColorStop(0, "#4b9b76");
  fill.addColorStop(0.45, "#d2a039");
  fill.addColorStop(1, "#d25b54");
  ctx.fillStyle = fill;
  ctx.fillRect(tubeX + 12, level, tubeW - 24, tubeY + tubeH - level);
  ctx.restore();

  ctx.beginPath();
  ctx.arc(bulbX, bulbY, bulbR, 0, Math.PI * 2);
  ctx.fillStyle = band.color;
  ctx.fill();
  ctx.strokeStyle = "#e5dbc8";
  ctx.lineWidth = 4;
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(bulbX, bulbY, bulbR - 22, 0, Math.PI * 2);
  ctx.fillStyle = "rgba(255,255,255,0.24)";
  ctx.fill();

  for (let value = 0; value <= 100; value += 10) {
    const y = tubeY + tubeH - tubeH * value / 100;
    const major = value % 25 === 0;
    ctx.strokeStyle = major ? "#7c7365" : "#c7bcaa";
    ctx.lineWidth = major ? 2 : 1;
    ctx.beginPath();
    ctx.moveTo(tubeX - (major ? 26 : 14), y);
    ctx.lineTo(tubeX - 4, y);
    ctx.stroke();
    if (major) {
      text(ctx, `${value}°`, tubeX - 34, y + 7, 19, "#7c7365", 600, "right", 70, MONO);
    }
  }

  text(ctx, "定投温度", 430, 360, 36, MUTED, 600);
  text(ctx, `${reading.temperature}`, 424, 660, 216, band.color, 800, "left", 420);
  text(ctx, "°", 730, 660, 96, band.color, 700, "left", 80);
  text(ctx, band.label, 430, 748, 62, band.color, 750, "left", 520);
  text(ctx, `档位 · ${band.label}`, 432, 810, 24, MUTED, 500);
  text(ctx, "区间位置", 432, 892, 22, MUTED, 600);
  fillRounded(ctx, 432, 914, 470, 18, 9, "#eadfcd");
  fillRounded(ctx, 432, 914, 470 * reading.temperature / 100, 18, 9, band.color);
  text(ctx, "0°", 432, 972, 17, MUTED, 500);
  text(ctx, "100°", 902, 972, 17, MUTED, 500, "right");

  text(ctx, "净值涨跌", 432, 1060, 20, MUTED, 600);
  text(ctx, percent(reading.rate), 432, 1122, 58, INK, 750, "left", 240);
  text(ctx, "距近一年区间高点", 700, 1060, 20, MUTED, 600);
  text(ctx, percent(reading.fromHigh), 700, 1122, 58, INK, 750, "left", 240);

  rule(ctx, 432, 1180, 480, "#ddd2bf");
  text(ctx, `区间自 ${reading.windowStart}`, 432, 1230, 19, MUTED, 500, "left", 300, MONO);
  text(ctx, `净值日 ${reading.navDay}`, 912, 1230, 19, MUTED, 500, "right", 300, MONO);
  text(ctx, "温度越高，定投节奏越慢。", 432, 1300, 24, INK, 650, "left", 480);
  text(ctx, "这是个人记录，不是买卖建议。", 432, 1342, 19, MUTED, 500, "left", 480);

  sourceLine(ctx, reading, { y: 1780 });
}

function weatherIcon(
  ctx: CanvasRenderingContext2D,
  kind: TemperatureBand["weather"],
  cx: number,
  cy: number,
  size: number,
  color: string
) {
  ctx.save();
  if (kind === "晴") {
    ctx.strokeStyle = color;
    ctx.lineWidth = size * 0.035;
    for (let index = 0; index < 12; index += 1) {
      const angle = index * Math.PI / 6;
      ctx.beginPath();
      ctx.moveTo(cx + Math.cos(angle) * size * 0.34, cy + Math.sin(angle) * size * 0.34);
      ctx.lineTo(cx + Math.cos(angle) * size * 0.48, cy + Math.sin(angle) * size * 0.48);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.arc(cx, cy, size * 0.24, 0, Math.PI * 2);
    ctx.fillStyle = color;
    ctx.fill();
  } else {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.arc(cx - size * 0.16, cy - size * 0.04, size * 0.19, Math.PI, Math.PI * 2);
    ctx.arc(cx + size * 0.12, cy - size * 0.09, size * 0.24, Math.PI, Math.PI * 2);
    ctx.arc(cx + size * 0.30, cy + size * 0.02, size * 0.16, Math.PI, Math.PI * 2);
    ctx.rect(cx - size * 0.16, cy - size * 0.04, size * 0.46, size * 0.18);
    ctx.fill();
    ctx.fillStyle = "rgba(255,255,255,0.55)";
    ctx.beginPath();
    ctx.arc(cx + size * 0.02, cy + size * 0.02, size * 0.06, 0, Math.PI * 2);
    ctx.fill();
    if (kind === "降温" || kind === "寒潮") {
      ctx.strokeStyle = kind === "寒潮" ? "#cf4d55" : "#4f7fbd";
      ctx.lineWidth = size * 0.028;
      for (let index = -2; index <= 2; index += 1) {
        const dropX = cx + index * size * 0.11;
        ctx.beginPath();
        ctx.moveTo(dropX, cy + size * 0.20);
        ctx.lineTo(dropX - size * 0.05, cy + size * 0.34);
        ctx.stroke();
      }
    }
  }
  if (kind === "寒潮") {
    ctx.strokeStyle = "#e8f4ff";
    ctx.lineWidth = size * 0.018;
    for (let index = 0; index < 6; index += 1) {
      const angle = index * Math.PI / 3;
      const sx = cx + Math.cos(angle) * size * 0.33;
      const sy = cy + Math.sin(angle) * size * 0.33;
      ctx.beginPath();
      ctx.arc(sx, sy, size * 0.035, 0, Math.PI * 2);
      ctx.stroke();
    }
  }
  ctx.restore();
}

function paintWeather(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) {
  const band = temperatureBand(reading.temperature);
  const light = reading.temperature < 90;
  background(ctx, light ? "#eaf5ff" : "#2a2730", light ? "#fbfdff" : "#101018");
  header(ctx, fund, reading, { dark: !light, label: "红利低波 · 天气温度计" });

  const iconColor = light ? band.color : "#ffd9a8";
  weatherIcon(ctx, band.weather, 760, 520, 300, iconColor);
  text(ctx, band.weather, 700, 760, 60, light ? band.color : "#ffd9a8", 750, "center");
  text(ctx, band.weatherLabel, 700, 820, 26, light ? "#6c7c91" : "#b9aec8", 500, "center");

  text(ctx, `${reading.temperature}`, 96, 700, 230, band.color, 800, "left", 380);
  text(ctx, "°", 430, 700, 92, band.color, 700, "left", 90);
  text(ctx, "定投温度", 100, 770, 32, light ? "#6c7c91" : "#b9aec8", 600);
  text(ctx, band.label, 100, 850, 54, light ? INK : "#f5f0ff", 750, "left", 520);
  text(ctx, "天气只做档位比喻，不预测涨跌。", 100, 906, 19, light ? "#7d8b9d" : "#9d93ae", 500, "left", 520);

  text(ctx, "今天的数字", 96, 1010, 24, light ? "#6c7c91" : "#b9aec8", 600);
  text(ctx, `净值涨跌 ${percent(reading.rate)}`, 96, 1080, 38, light ? INK : "#f6f2ff", 700, "left", 500);
  text(ctx, `距一年高点 ${percent(reading.fromHigh)}`, 96, 1140, 38, light ? INK : "#f6f2ff", 700, "left", 500);

  metricPair(ctx, reading, 96, 1220, 888, { dark: !light });
  text(ctx, `区间自 ${reading.windowStart} · 净值日 ${reading.navDay}`, 96, 1430, 18, light ? "#7d8b9d" : "#9d93ae", 500, "left", 720, MONO);

  card(ctx, 96, 1500, 888, 220, {
    radius: 22,
    fill: light ? "rgba(255,255,255,0.62)" : "rgba(255,255,255,0.06)",
    stroke: light ? "rgba(84,109,140,0.18)" : "rgba(255,255,255,0.12)"
  });
  text(ctx, "个人规则", 128, 1550, 23, light ? "#4e6075" : "#d8d0e4", 700);
  const rules = [
    "0–29° 按计划定投，30–69° 常规观察；",
    "70–89° 减少定投，90–100° 暂停定投。"
  ];
  rules.forEach((line, position) => {
    text(ctx, "·", 128, 1604 + position * 44, 20, band.color, 700);
    text(ctx, line, 148, 1604 + position * 44, 20, light ? "#5f6f82" : "#b9aec8", 500, "left", 780);
  });
  text(ctx, "仅作个人定投观察记录，不构成投资建议。", 128, 1690, 16, light ? "#7d8b9d" : "#9d93ae", 500);
  sourceLine(ctx, reading, { dark: !light, y: 1780 });
}

function paintJournal(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) {
  paper(ctx, "#f8f0df");
  const band = temperatureBand(reading.temperature);
  ctx.save();
  ctx.translate(150, 100);
  ctx.rotate(-4 * Math.PI / 180);
  ctx.fillStyle = "rgba(211,164,98,0.48)";
  ctx.fillRect(-70, -20, 300, 66);
  ctx.restore();
  ctx.save();
  ctx.translate(840, 122);
  ctx.rotate(5 * Math.PI / 180);
  ctx.fillStyle = "rgba(137,161,181,0.38)";
  ctx.fillRect(-90, -18, 270, 58);
  ctx.restore();

  text(ctx, "定投温度手记", 96, 238, 62, "#3d352a", 700, "left", 620, SERIF);
  text(ctx, reading.navDay, 984, 238, 20, "#7e705c", 500, "right", 240, MONO);
  text(ctx, fund.name, 100, 320, 40, "#4b4133", 650, "left", 700);
  text(ctx, fund.code, 984, 320, 18, "#8e806b", 500, "right", 200, MONO);

  ctx.strokeStyle = "#b7a486";
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.arc(300, 760, 196, 0, Math.PI * 2);
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(300, 760, 184, 0, Math.PI * 2);
  ctx.stroke();
  text(ctx, `${reading.temperature}`, 300, 820, 156, band.color, 800, "center", 300, SERIF);
  text(ctx, "°", 448, 820, 72, band.color, 700, "left", 60, SERIF);
  text(ctx, "定投温度", 300, 900, 28, "#6f604c", 600, "center", 260, SERIF);
  text(ctx, band.label, 560, 700, 56, band.color, 750, "left", 420, SERIF);
  text(ctx, "今天记录一笔。", 562, 762, 25, "#6f604c", 500, "left", 380);
  text(ctx, `净值涨跌 ${percent(reading.rate)}`, 562, 842, 28, "#4b4133", 650, "left", 380);
  text(ctx, `距高点 ${percent(reading.fromHigh)}`, 562, 892, 28, "#4b4133", 650, "left", 380);

  rule(ctx, 100, 1050, 884, "#c9b899", true);
  text(ctx, "今天想说的话", 100, 1110, 24, "#6f604c", 650, "left", 400, SERIF);
  wrapText(
    ctx,
    "温度只是把“贵不贵”翻译成一个数字。数字高的时候，少投一点；数字低的时候，按计划来。真正难的是不追、不慌。",
    100,
    1168,
    27,
    820,
    46,
    "#4b4133",
    500,
    SERIF,
    4
  );
  rule(ctx, 100, 1390, 884, "#c9b899", true);
  text(ctx, `区间自 ${reading.windowStart}`, 100, 1450, 18, "#8e806b", 500, "left", 420, MONO);
  text(ctx, `净值日 ${reading.navDay}`, 984, 1450, 18, "#8e806b", 500, "right", 300, MONO);

  text(ctx, "记录人：", 100, 1540, 20, "#8e806b", 500, "left", 160, SERIF);
  rule(ctx, 190, 1544, 220, "#b7a486");
  text(ctx, "复核：", 560, 1540, 20, "#8e806b", 500, "left", 120, SERIF);
  rule(ctx, 630, 1544, 260, "#b7a486");
  sourceLine(ctx, reading, { y: 1770 });
}

function paintMinimal(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) {
  ctx.fillStyle = "#faf9f5";
  ctx.fillRect(0, 0, POSTER_WIDTH, POSTER_HEIGHT);
  const band = temperatureBand(reading.temperature);
  text(ctx, "红利低波 · 定投温度", 96, 150, 22, MUTED, 600);
  text(ctx, reading.navDay, 984, 150, 20, MUTED, 500, "right", 240, MONO);
  text(ctx, `${reading.temperature}`, 540, 980, 360, band.color, 800, "center", 900);
  text(ctx, "°", 760, 980, 140, band.color, 700, "left", 120);
  rule(ctx, 250, 1060, 580, "#ddd6c8");
  text(ctx, band.label, 540, 1160, 72, band.color, 750, "center", 700);
  text(ctx, "定投温度", 540, 1220, 24, MUTED, 500, "center");
  text(ctx, fund.name, 540, 1330, 40, INK, 650, "center", 800);
  text(ctx, `${fund.code} · ${reading.navDay}`, 540, 1380, 19, MUTED, 500, "center", 600, MONO);
  text(ctx, `净值涨跌 ${percent(reading.rate)}`, 300, 1510, 21, "#5f5c55", 600, "center", 240);
  text(ctx, `距高点 ${percent(reading.fromHigh)}`, 780, 1510, 21, "#5f5c55", 600, "center", 240);
  text(ctx, "仅作个人定投观察记录", 540, 1780, 18, "#9a9388", 500, "center");
  text(ctx, `数据来源 ${reading.source}`, 540, 1812, 16, "#aaa396", 500, "center", 760);
}

function paintStair(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) {
  background(ctx, "#f2f6f8", "#e7eef2");
  const band = temperatureBand(reading.temperature);
  header(ctx, fund, reading, { label: "红利低波 · 定投阶梯" });

  text(ctx, "定投温度", 96, 330, 32, MUTED, 600);
  text(ctx, `${reading.temperature}`, 92, 520, 190, band.color, 800, "left", 360);
  text(ctx, "°", 356, 520, 80, band.color, 700, "left", 70);
  text(ctx, band.label, 96, 610, 56, band.color, 750, "left", 520);
  text(ctx, `净值日 ${reading.navDay}`, 96, 670, 20, MUTED, 500, "left", 320, MONO);
  text(ctx, "四个档位，一条路径。", 96, 722, 21, "#6d7a82", 500, "left", 360);

  const steps = TEMPERATURE_BANDS.map((item, index) => ({
    ...item,
    x: 110 + index * 216,
    top: 1280 - index * 140,
    width: 206,
    bottom: 1560
  }));
  steps.forEach((step, index) => {
    const height = step.bottom - step.top;
    fillRounded(ctx, step.x, step.top, step.width, height, 16, step.color);
    text(ctx, `${step.start}–${TEMPERATURE_BANDS[index + 1]?.start ?? 100}°`, step.x + 18, step.top + 42, 20, "#26323a", 700, "left", step.width - 36, MONO);
    text(ctx, step.label, step.x + 18, step.top + 88, 24, "#26323a", 750, "left", step.width - 36);
    text(ctx, step.weather, step.x + 18, step.top + 126, 18, "rgba(38,50,58,0.72)", 600, "left", step.width - 36);
  });

  const currentStep = Math.max(
    0,
    steps.findIndex((step, index) =>
      reading.temperature >= step.start &&
      reading.temperature <= (TEMPERATURE_BANDS[index + 1]?.start ?? 100)
    )
  );
  const step = steps[currentStep];
  const bandStart = step.start;
  const bandEnd = TEMPERATURE_BANDS[currentStep + 1]?.start ?? 100;
  const ratio = Math.min(1, Math.max(0, (reading.temperature - bandStart) / Math.max(1, bandEnd - bandStart)));
  const markerX = step.x + step.width * ratio;
  const markerTop = step.top;
  ctx.strokeStyle = "#26323a";
  ctx.lineWidth = 2;
  ctx.setLineDash([7, 7]);
  ctx.beginPath();
  ctx.moveTo(markerX, 1180);
  ctx.lineTo(markerX, markerTop + 10);
  ctx.stroke();
  ctx.setLineDash([]);
  fillRounded(ctx, markerX - 58, 1130, 116, 56, 28, "#26323a");
  text(ctx, `${reading.temperature}°`, markerX, 1168, 25, "#ffffff", 750, "center", 100, MONO);

  card(ctx, 96, 1620, 888, 160, {
    radius: 22,
    fill: "rgba(255,255,255,0.78)",
    stroke: "rgba(61,82,92,0.15)"
  });
  text(ctx, "净值涨跌", 126, 1664, 19, MUTED, 600);
  text(ctx, percent(reading.rate), 126, 1728, 40, INK, 750, "left", 260);
  text(ctx, "距近一年高点", 560, 1664, 19, MUTED, 600);
  text(ctx, percent(reading.fromHigh), 560, 1728, 40, INK, 750, "left", 260);
  text(ctx, "仅作个人定投观察记录，不构成投资建议。", 96, 1808, 16, "#7d8b93", 500, "left", 700);
}

const PAINTERS: Record<TemperatureTemplateId, (
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading
) => void> = {
  gauge: paintGauge,
  thermometer: paintThermometer,
  weather: paintWeather,
  journal: paintJournal,
  minimal: paintMinimal,
  stair: paintStair
};

export function paintTemperatureCard(
  ctx: CanvasRenderingContext2D,
  fund: { name: string; code: string },
  reading: TemperatureReading,
  template: TemperatureTemplateId = "gauge"
) {
  PAINTERS[template](ctx, fund, reading);
}

export function temperatureCardImageData(
  fund: { name: string; code: string },
  reading: TemperatureReading,
  template: TemperatureTemplateId = "gauge"
): string {
  const canvas = document.createElement("canvas");
  canvas.width = POSTER_WIDTH;
  canvas.height = POSTER_HEIGHT;
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) throw new Error("无法绘制温度卡");
  paintTemperatureCard(ctx, fund, reading, template);
  return canvas.toDataURL("image/png").split(",", 2)[1];
}
