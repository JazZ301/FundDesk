import type { RedIndexBoard, RedIndexValuation } from "./api";

export const POSTER_WIDTH = 1080;
export const POSTER_HEIGHT = 1920;
export const SANS = '"PingFang SC", "Microsoft YaHei", sans-serif';
export const SERIF = '"Songti SC", "STSong", "SimSun", serif';
export const MONO = '"SF Mono", "SFMono-Regular", Menlo, Consolas, monospace';

export const PAPER = "#fffdf8";
export const INK = "#25282d";
export const MUTED = "#77766f";
export const LINE = "#e2d8c6";
export const BRAND = "#b8872f";

export type Palette = { strong: string; soft: string; deep: string };

export function palette(value?: number | null): Palette {
  if (value == null) {
    return { strong: "#7b838d", soft: "#ecebe7", deep: "#4d545c" };
  }
  if (value <= 20) return { strong: "#3d9270", soft: "#e4f2eb", deep: "#226b4f" };
  if (value <= 40) return { strong: "#5877bc", soft: "#e7edf9", deep: "#39578f" };
  if (value <= 60) return { strong: "#767d86", soft: "#eeefef", deep: "#555b63" };
  if (value <= 80) return { strong: "#c28c25", soft: "#fbf0d8", deep: "#936713" };
  return { strong: "#c94e48", soft: "#f9e4e1", deep: "#9b322d" };
}

export function day(value?: string): string {
  if (!value) return "—";
  return value.length === 8
    ? `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`
    : value;
}

export function percent(value?: number | null, signed = false): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const prefix = signed && value > 0 ? "+" : value < 0 ? "−" : "";
  return `${prefix}${Math.abs(value).toFixed(2)}%`;
}

export function percentile(value?: number | null): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(1)}%`;
}

export function number(value?: number | null, digits = 2): string {
  return value == null || !Number.isFinite(value) ? "—" : value.toFixed(digits);
}

export function temperatureText(value?: number | null): string {
  return value == null || !Number.isFinite(value) ? "—" : value.toFixed(1);
}

export function signed(value?: number | null, digits = 1, suffix = "°"): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const prefix = value > 0 ? "+" : value < 0 ? "−" : "";
  return `${prefix}${Math.abs(value).toFixed(digits)}${suffix}`;
}

export function hashSeed(seed: string): number {
  let hash = 2166136261;
  for (let index = 0; index < seed.length; index += 1) {
    hash ^= seed.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

export function pickBySeed<T>(items: readonly T[], seed: string): T {
  return items[hashSeed(seed) % items.length];
}

export function rounded(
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

export function fillRounded(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
  fill: string | CanvasGradient
) {
  rounded(ctx, x, y, width, height, radius);
  ctx.fillStyle = fill;
  ctx.fill();
}

export function card(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  options?: {
    radius?: number;
    fill?: string;
    stroke?: string;
    lineWidth?: number;
  }
) {
  rounded(ctx, x, y, width, height, options?.radius ?? 18);
  ctx.fillStyle = options?.fill ?? PAPER;
  ctx.fill();
  ctx.strokeStyle = options?.stroke ?? LINE;
  ctx.lineWidth = options?.lineWidth ?? 1.5;
  ctx.stroke();
}

export function rule(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  color = LINE,
  dashed = false
) {
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = 1.5;
  if (dashed) ctx.setLineDash([8, 8]);
  ctx.beginPath();
  ctx.moveTo(x, y);
  ctx.lineTo(x + width, y);
  ctx.stroke();
  ctx.restore();
}

export function text(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  size: number,
  color = INK,
  weight = 500,
  align: CanvasTextAlign = "left",
  maxWidth?: number,
  family = SANS
) {
  ctx.font = `${weight} ${size}px ${family}`;
  ctx.fillStyle = color;
  ctx.textAlign = align;
  ctx.textBaseline = "alphabetic";
  ctx.fillText(value, x, y, maxWidth);
}

export function fittedText(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  size: number,
  maxWidth: number,
  color = INK,
  weight = 500,
  align: CanvasTextAlign = "left",
  minSize = 16,
  family = SANS
) {
  let current = size;
  while (current > minSize) {
    ctx.font = `${weight} ${current}px ${family}`;
    if (ctx.measureText(value).width <= maxWidth) break;
    current -= 2;
  }
  text(ctx, value, x, y, current, color, weight, align, maxWidth, family);
}

export function wrapText(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  size: number,
  maxWidth: number,
  lineHeight: number,
  color = INK,
  weight = 500,
  family = SANS,
  maxLines = 4
): number {
  const characters = Array.from(value);
  const lines: string[] = [];
  let current = "";
  ctx.font = `${weight} ${size}px ${family}`;
  for (const character of characters) {
    const candidate = current + character;
    if (ctx.measureText(candidate).width > maxWidth && current) {
      lines.push(current);
      current = character;
      if (lines.length === maxLines) break;
    } else {
      current = candidate;
    }
  }
  if (current && lines.length < maxLines) lines.push(current);
  lines.forEach((line, index) => {
    text(ctx, line, x, y + index * lineHeight, size, color, weight, "left", maxWidth, family);
  });
  return lines.length;
}

export function verticalText(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  size: number,
  gap: number,
  color = INK,
  weight = 600,
  family = SERIF
) {
  Array.from(value).forEach((character, index) => {
    text(ctx, character, x, y + index * gap, size, color, weight, "center", size + 8, family);
  });
}

export function chip(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  size: number,
  color: string,
  background: string,
  paddingX = 24
) {
  ctx.font = `600 ${size}px ${SANS}`;
  const width = ctx.measureText(value).width + paddingX * 2;
  fillRounded(ctx, x, y - size - 10, width, size + 20, (size + 20) / 2, background);
  text(ctx, value, x + paddingX, y, size, color, 650);
  return width;
}

export function miniIndexStrip(
  ctx: CanvasRenderingContext2D,
  board: RedIndexBoard,
  x: number,
  y: number,
  width: number,
  activeCode: string,
  options?: { dark?: boolean; height?: number }
) {
  const dark = options?.dark ?? false;
  const height = options?.height ?? 92;
  const gap = 12;
  const itemWidth = (width - gap * (board.indices.length - 1)) / Math.max(1, board.indices.length);
  board.indices.forEach((item, index) => {
    const itemX = x + index * (itemWidth + gap);
    const tone = palette(item.temperature);
    const active = item.code === activeCode;
    fillRounded(
      ctx,
      itemX,
      y,
      itemWidth,
      height,
      12,
      dark
        ? active
          ? "rgba(255,255,255,0.14)"
          : "rgba(255,255,255,0.05)"
        : active
          ? tone.soft
          : PAPER
    );
    ctx.strokeStyle = dark
      ? active
        ? "rgba(255,255,255,0.65)"
        : "rgba(255,255,255,0.14)"
      : active
        ? tone.strong
        : LINE;
    ctx.lineWidth = active ? 2.5 : 1.2;
    rounded(ctx, itemX, y, itemWidth, height, 12);
    ctx.stroke();
    text(ctx, item.name, itemX + 14, y + 32, 17, dark ? "#e8edf4" : INK, 650, "left", itemWidth - 28);
    text(
      ctx,
      item.temperature == null ? "—" : item.temperature.toFixed(1),
      itemX + 14,
      y + height - 16,
      28,
      dark ? "#ffffff" : tone.strong,
      750
    );
  });
}

export function footer(
  ctx: CanvasRenderingContext2D,
  board: RedIndexBoard,
  options?: {
    color?: string;
    lineColor?: string;
    note?: string;
    margin?: number;
    width?: number;
    y?: number;
  }
) {
  const margin = options?.margin ?? 112;
  const width = options?.width ?? POSTER_WIDTH - margin * 2;
  const y = options?.y ?? 1848;
  const color = options?.color ?? MUTED;
  rule(ctx, margin, y, width, options?.lineColor ?? LINE);
  text(ctx, `数据来源：${board.source}`, margin, y + 26, 16, color, 500, "left", width * 0.62);
  text(ctx, "仅作个人数据记录与研究，不构成投资建议。", margin + width, y + 26, 16, color, 500, "right", width * 0.38);
  if (options?.note) {
    text(ctx, options.note, margin, y + 50, 15, color, 500, "left", width);
  }
}

export function drawSparkline(
  ctx: CanvasRenderingContext2D,
  values: number[],
  x: number,
  y: number,
  width: number,
  height: number,
  color: string,
  fill?: string
) {
  if (values.length < 2) return;
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = Math.max(0.01, max - min);
  const points = values.map((value, index) => ({
    x: x + width * index / (values.length - 1),
    y: y + height - (value - min) / span * height
  }));
  if (fill) {
    ctx.beginPath();
    ctx.moveTo(points[0].x, y + height);
    points.forEach((point) => ctx.lineTo(point.x, point.y));
    ctx.lineTo(points[points.length - 1].x, y + height);
    ctx.closePath();
    ctx.fillStyle = fill;
    ctx.fill();
  }
  ctx.beginPath();
  points.forEach((point, index) => {
    if (index === 0) ctx.moveTo(point.x, point.y);
    else ctx.lineTo(point.x, point.y);
  });
  ctx.strokeStyle = color;
  ctx.lineWidth = 3;
  ctx.lineJoin = "round";
  ctx.stroke();
  const last = points[points.length - 1];
  ctx.beginPath();
  ctx.arc(last.x, last.y, 5, 0, Math.PI * 2);
  ctx.fillStyle = color;
  ctx.fill();
}

export function drawRangeBar(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  position: number,
  options?: { height?: number; markerColor?: string }
) {
  const height = options?.height ?? 16;
  const gradient = ctx.createLinearGradient(x, 0, x + width, 0);
  gradient.addColorStop(0, "#5ba983");
  gradient.addColorStop(0.5, "#c9a354");
  gradient.addColorStop(1, "#c75a55");
  fillRounded(ctx, x, y, width, height, height / 2, gradient);
  const markerX = x + width * Math.min(100, Math.max(0, position)) / 100;
  fillRounded(ctx, markerX - 9, y - 8, 18, height + 16, 5, options?.markerColor ?? INK);
}

export function drawSemiGauge(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  radius: number,
  value: number,
  thickness: number
) {
  ctx.save();
  const start = Math.PI;
  const end = Math.PI * 2;
  const segments = [
    "#4b9b76",
    "#5f7fbd",
    "#899099",
    "#d2a039",
    "#d25b54"
  ];
  segments.forEach((color, index) => {
    const segmentStart = start + (end - start) * index / segments.length;
    const segmentEnd = start + (end - start) * (index + 1) / segments.length;
    ctx.beginPath();
    ctx.arc(cx, cy, radius, segmentStart, segmentEnd);
    ctx.strokeStyle = color;
    ctx.lineWidth = thickness;
    ctx.lineCap = "butt";
    ctx.stroke();
  });
  const angle = start + (end - start) * Math.min(100, Math.max(0, value)) / 100;
  const needleX = cx + Math.cos(angle) * (radius - thickness - 8);
  const needleY = cy + Math.sin(angle) * (radius - thickness - 8);
  ctx.beginPath();
  ctx.moveTo(cx, cy);
  ctx.lineTo(needleX, needleY);
  ctx.strokeStyle = "#f5f7fb";
  ctx.lineWidth = 5;
  ctx.lineCap = "round";
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(cx, cy, 12, 0, Math.PI * 2);
  ctx.fillStyle = "#f5f7fb";
  ctx.fill();
  ctx.restore();
}

export function drawPercentileRow(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  label: string,
  values: [string, number | undefined][],
  inverse: boolean,
  options?: { labelColor?: string; track?: string; valueColor?: string }
) {
  text(ctx, label, x, y + 7, 21, options?.labelColor ?? INK, 650);
  values.forEach(([caption, value], position) => {
    const left = x + 164 + position * 208;
    const width = 176;
    const tone = palette(inverse ? 100 - (value ?? 50) : value);
    text(ctx, caption, left, y - 5, 17, options?.labelColor ?? MUTED, 500);
    text(ctx, percentile(value), left + width, y - 5, 20, options?.valueColor ?? INK, 700, "right");
    fillRounded(ctx, left, y + 13, width, 10, 5, options?.track ?? "#ece8df");
    fillRounded(ctx, left, y + 13, width * Math.min(100, Math.max(0, value ?? 0)) / 100, 10, 5, tone.strong);
  });
}

export function historySpread(index: RedIndexValuation): number[] {
  return index.history
    .filter((point) => point.spread != null)
    .map((point) => point.spread as number);
}

export function historyClose(index: RedIndexValuation): number[] {
  return index.history.map((point) => point.close);
}
