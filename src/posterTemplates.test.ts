import { describe, expect, it } from "vitest";
import type { RedIndexBoard, RedIndexValuation, TemperatureReading } from "./api";
import {
  RED_POSTER_TEMPLATES,
  pickRedPosterTemplate,
  redPosterTemplateName
} from "./redIndexPoster";
import {
  TEMPERATURE_TEMPLATES,
  pickTemperatureTemplate,
  temperatureBand,
  temperatureTemplateName
} from "./temperatureCardPoster";
import {
  buildPosterManifest,
  buildTemperatureBatchManifest,
  posterCaption,
  temperatureCaption
} from "./releaseManifest";

const index: RedIndexValuation = {
  code: "H30269",
  name: "红利低波",
  asOf: "20261213",
  historyStart: "20160101",
  tenYearComplete: true,
  close: 4321.5,
  changePct: 0.42,
  pe: 8.12,
  pb: 0.82,
  pbPercentile: 31.2,
  dividendYield: 5.12,
  spread: 4.36,
  pePercentiles: { oneYear: 44, fiveYear: 38, tenYear: 32 },
  spreadPercentiles: { oneYear: 62, fiveYear: 71, tenYear: 78 },
  temperature: 62.3,
  temperatureLabel: "偏高",
  temperatureCoverage: 1,
  pricePosition: 68,
  return52w: 12.4,
  drawdown52w: -4.2,
  low52w: 3600,
  high52w: 4580,
  history: [
    { day: "20261206", close: 4200, pe: 7.9, spread: 4.8 },
    { day: "20261213", close: 4321.5, pe: 8.12, spread: 4.36 }
  ]
};

const board: RedIndexBoard = {
  asOf: "20261213",
  updatedAt: "2026-12-13T10:00:00+08:00",
  bondYield: 1.72,
  source: "中证指数",
  indices: [index],
  warnings: []
};

const reading: TemperatureReading = {
  temperature: 62,
  navDay: "2026-12-12",
  windowStart: "2025-12-01",
  rate: 0.42,
  fromHigh: -3.1,
  source: "基金净值"
};

describe("海报与温度卡模板", () => {
  it("提供六套海报和六套温度卡版式", () => {
    expect(RED_POSTER_TEMPLATES).toHaveLength(6);
    expect(new Set(RED_POSTER_TEMPLATES.map((item) => item.id)).size).toBe(6);
    expect(TEMPERATURE_TEMPLATES).toHaveLength(6);
    expect(new Set(TEMPERATURE_TEMPLATES.map((item) => item.id)).size).toBe(6);
  });

  it("同一日期和基金得到稳定版式，名称可读", () => {
    expect(pickRedPosterTemplate("H30269-20261213")).toBe(
      pickRedPosterTemplate("H30269-20261213")
    );
    expect(pickTemperatureTemplate("H30269-2026-12-12")).toBe(
      pickTemperatureTemplate("H30269-2026-12-12")
    );
    expect(redPosterTemplateName("receipt")).toBe("估值小票");
    expect(temperatureTemplateName("stair")).toBe("阶梯进度");
  });

  it("温度分档边界稳定", () => {
    expect(temperatureBand(0).label).toBe("按计划定投");
    expect(temperatureBand(29.9).label).toBe("按计划定投");
    expect(temperatureBand(30).label).toBe("常规观察");
    expect(temperatureBand(70).label).toBe("减少定投");
    expect(temperatureBand(90).label).toBe("暂停定投");
  });
});

describe("发布包清单", () => {
  it("海报清单包含顺序、字幕、时长和模板", () => {
    const manifest = buildPosterManifest({
      board,
      indices: [index],
      files: ["/tmp/红利指数估值_红利低波_2026-12-13.png"],
      templates: { H30269: "compare" }
    });
    expect(manifest.schemaVersion).toBe(1);
    expect(manifest.date).toBe("2026-12-13");
    expect(manifest.slots[0]).toMatchObject({
      index: 1,
      label: "红利低波",
      file: "红利指数估值_红利低波_2026-12-13.png",
      durationMs: 5000,
      template: "compare"
    });
    expect(manifest.slots[0].caption).toBe(posterCaption(index));
    expect(Array.from(manifest.slots[0].caption).length).toBeLessThanOrEqual(60);
  });

  it("温度卡批量清单按基金顺序写入", () => {
    const manifest = buildTemperatureBatchManifest({
      items: [
        {
          fund: { code: "H30269", name: "红利低波" },
          reading,
          files: ["/tmp/红利定投温度_红利低波_2026-12-12.png"],
          template: "thermometer",
          caption: "红利低波：定投温度 62°，常规观察。"
        },
        {
          fund: { code: "930955", name: "红利低波100" },
          reading,
          files: ["/tmp/红利定投温度_红利低波100_2026-12-12.png"],
          template: "minimal",
          caption: "红利低波100：定投温度 62°，常规观察。"
        }
      ]
    });
    expect(manifest.campaign).toBe("红利低波定投温度");
    expect(manifest.slots).toHaveLength(2);
    expect(manifest.slots.map((slot) => slot.template)).toEqual(["thermometer", "minimal"]);
  });

  it("温度卡字幕为单行短句", () => {
    const caption = temperatureCaption(
      { name: "华泰柏瑞中证红利低波ETF联接Y" },
      reading
    );
    expect(caption).toContain("定投温度 62°");
    expect(caption).not.toContain("\n");
    expect(Array.from(caption).length).toBeLessThanOrEqual(60);
  });
});
