import type { RedIndexBoard, RedIndexValuation, TemperatureReading } from "./api";
import type { RedPosterTemplateId } from "./redIndexPoster";
import { temperatureBand, type TemperatureTemplateId } from "./temperatureCardPoster";

export type ReleaseSlot = {
  index: number;
  label: string;
  file: string;
  caption: string;
  durationMs: number;
  template: string;
};

export type ReleaseManifest = {
  schemaVersion: 1;
  packageId: string;
  createdAt: string;
  date: string;
  campaign: string;
  variant: string;
  source: string;
  disclaimer: string;
  slots: ReleaseSlot[];
};

const DISCLAIMER = "仅作个人数据记录与研究，不构成投资建议。";

function isoDay(value: string): string {
  return value.length === 8
    ? `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`
    : value;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function clip(value: string, max = 60): string {
  return Array.from(value.replace(/\s+/g, " ").trim()).slice(0, max).join("");
}

function percent(value?: number | null): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(2)}%`;
}

function percentile(value?: number | null): string {
  return value == null || !Number.isFinite(value) ? "—" : `${value.toFixed(1)}%`;
}

export function posterCaption(index: RedIndexValuation): string {
  const temperature = index.temperature == null ? "—" : index.temperature.toFixed(1);
  return clip(
    `${index.name}：温度 ${temperature}°，${index.temperatureLabel}。PE十年分位 ${percentile(index.pePercentiles.tenYear)}，股息率 ${percent(index.dividendYield)}。`
  );
}

export function temperatureCaption(
  fund: { name: string },
  reading: TemperatureReading
): string {
  return clip(
    `${fund.name}：定投温度 ${reading.temperature}°，${temperatureBand(reading.temperature).label}。净值日 ${reading.navDay}，当日 ${percent(reading.rate)}。`
  );
}

export function buildPosterManifest({
  board,
  indices,
  files,
  templates,
  variant = "A"
}: {
  board: RedIndexBoard;
  indices: RedIndexValuation[];
  files: string[];
  templates: Record<string, RedPosterTemplateId>;
  variant?: string;
}): ReleaseManifest {
  const date = isoDay(board.asOf);
  return {
    schemaVersion: 1,
    packageId: `${date.replaceAll("-", "")}-red-poster-${variant}`,
    createdAt: new Date().toISOString(),
    date,
    campaign: "红利指数估值",
    variant,
    source: board.source,
    disclaimer: DISCLAIMER,
    slots: indices.map((index, position) => ({
      index: position + 1,
      label: index.name,
      file: baseName(files[position] ?? ""),
      caption: posterCaption(index),
      durationMs: 5000,
      template: templates[index.code] ?? "magazine"
    }))
  };
}

export function buildTemperatureManifest({
  fund,
  reading,
  files,
  template,
  caption,
  variant = "A"
}: {
  fund: { code: string; name: string };
  reading: TemperatureReading;
  files: string[];
  template: TemperatureTemplateId;
  caption: string;
  variant?: string;
}): ReleaseManifest {
  return buildTemperatureBatchManifest({
    items: [{ fund, reading, files, template, caption }],
    variant
  });
}

export function buildTemperatureBatchManifest({
  items,
  variant = "A"
}: {
  items: {
    fund: { code: string; name: string };
    reading: TemperatureReading;
    files: string[];
    template: TemperatureTemplateId;
    caption: string;
  }[];
  variant?: string;
}): ReleaseManifest {
  const first = items[0];
  if (!first) throw new Error("发布包没有可写入的温度卡");
  const latestDay = [...items.map((item) => item.reading.navDay)].sort().at(-1) ?? first.reading.navDay;
  return {
    schemaVersion: 1,
    packageId: `${latestDay.replaceAll("-", "")}-temp-${items.length === 1 ? first.fund.code : "batch"}-${variant}`,
    createdAt: new Date().toISOString(),
    date: latestDay,
    campaign: "红利低波定投温度",
    variant,
    source: first.reading.source,
    disclaimer: DISCLAIMER,
    slots: items.map((item, position) => ({
      index: position + 1,
      label: item.fund.name,
      file: baseName(item.files[0] ?? ""),
      caption: clip(item.caption),
      durationMs: 5000,
      template: item.template
    }))
  };
}
