import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  formatError,
  formatMoney,
  formatPercent,
  formatSigned,
  type RedIndexBoard,
  type RedValuation
} from "../api";
import { indexForFund } from "../redIndexMatch";
import { loadRedIndex } from "./redIndexCache";
import { Banner, BottomSheet, Button, Card, Icon, SectionTitle, Spinner } from "./ui";

type Tone = "exp" | "warm" | "neutral" | "cool" | "cheap";
type RedView = "overview" | "anchors" | "index";
type Segment = { tone: Tone; flex?: number };
type BarLabel = { text: string; flex?: number; active?: boolean };

const PERCENTILE_SEGMENTS: Segment[] = [
  { tone: "cheap" },
  { tone: "cool" },
  { tone: "neutral" },
  { tone: "warm" },
  { tone: "exp" }
];

const INVERSE_SEGMENTS: Segment[] = [
  { tone: "exp" },
  { tone: "warm" },
  { tone: "neutral" },
  { tone: "cool" },
  { tone: "cheap" }
];

const SCORE_SEGMENTS: Segment[] = [
  { tone: "exp", flex: 3 },
  { tone: "warm", flex: 3 },
  { tone: "neutral", flex: 3 },
  { tone: "cool", flex: 3 },
  { tone: "cheap", flex: 4 }
];

const SCORE_LABELS: BarLabel[] = [
  { text: "减仓区", flex: 3 },
  { text: "观察区", flex: 3 },
  { text: "持有区", flex: 3 },
  { text: "定投区", flex: 3 },
  { text: "加仓区", flex: 4 }
];

const PERCENTILE_LABELS: BarLabel[] = [
  { text: "低位" },
  { text: "偏低" },
  { text: "中性" },
  { text: "偏高" },
  { text: "高位" }
];

const RELATIVE_SEGMENTS: Segment[] = [
  { tone: "cheap" },
  { tone: "cool" },
  { tone: "neutral" },
  { tone: "warm" },
  { tone: "exp" }
];

const RELATIVE_LABELS: BarLabel[] = [
  { text: "跑输 20pp", flex: 2 },
  { text: "−10", flex: 1 },
  { text: "持平", flex: 2 },
  { text: "+10", flex: 1 },
  { text: "跑赢 20pp", flex: 2 }
];

const DRAWDOWN_SEGMENTS: Segment[] = [
  { tone: "cheap", flex: 2 },
  { tone: "cool", flex: 2 },
  { tone: "neutral", flex: 1 },
  { tone: "warm", flex: 1 },
  { tone: "exp", flex: 1 }
];

const DRAWDOWN_LABELS: BarLabel[] = [
  { text: "−20% 深度回撤", flex: 4 },
  { text: "−10%", flex: 2 },
  { text: "−3%", flex: 1 },
  { text: "0% 高点", flex: 1 }
];

const RSI_SEGMENTS: Segment[] = [
  { tone: "cheap", flex: 30 },
  { tone: "neutral", flex: 40 },
  { tone: "exp", flex: 30 }
];

const TEMP_SEGMENTS: Segment[] = [
  { tone: "cheap" },
  { tone: "cheap" },
  { tone: "neutral" },
  { tone: "warm" },
  { tone: "exp" }
];

const ANCHOR_RANGE_HINT: Record<string, string> = {
  one_year: "近 1 年 · 约 250 个交易日",
  drawdown: "距近 1 年最高净值",
  relative: "近 40 个交易日 · 对比沪深300",
  long: "最多 600 个交易日"
};

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

function parseNumber(value?: string): number | undefined {
  if (!value) return undefined;
  const parsed = Number.parseFloat(value.replaceAll(",", "").replace(/[^\d+.-]/g, ""));
  return Number.isFinite(parsed) ? parsed : undefined;
}

function displayNumber(value?: number, digits = 2): string {
  return value == null || !Number.isFinite(value) ? "—" : value.toFixed(digits);
}

function displayValue(value?: string): string {
  return value?.replace(/^-/, "−") ?? "—";
}

function scoreTone(score: number): Tone {
  if (score <= -2) return "exp";
  if (score < 0) return "warm";
  if (score === 0) return "neutral";
  return score === 1 ? "cool" : "cheap";
}

function levelTone(level: string): Tone {
  if (level.includes("减仓")) return "exp";
  if (level.includes("观察")) return "warm";
  if (level.includes("持有")) return "neutral";
  if (level.includes("定投")) return "cool";
  if (level.includes("加仓")) return "cheap";
  return "neutral";
}

function percentileTone(value?: number): Tone {
  if (value == null) return "neutral";
  if (value >= 80) return "exp";
  if (value >= 60) return "warm";
  if (value >= 40) return "neutral";
  if (value >= 20) return "cool";
  return "cheap";
}

function percentileLabel(value?: number): string {
  if (value == null) return "暂无";
  if (value >= 80) return "高位";
  if (value >= 60) return "偏高";
  if (value >= 40) return "中性";
  if (value >= 20) return "偏低";
  return "低位";
}

function positionLabel(value?: number): string {
  if (value == null) return "暂无";
  if (value >= 80) return "高位";
  if (value >= 60) return "中上部";
  if (value >= 40) return "中部";
  if (value >= 20) return "中下部";
  return "低位";
}

function relativeTone(value?: number): Tone {
  if (value == null) return "neutral";
  if (value > 10) return "exp";
  if (value > 3) return "warm";
  if (value > -1) return "neutral";
  if (value > -10) return "cool";
  return "cheap";
}

function relativeLabel(value?: number): string {
  if (value == null) return "基准不足";
  if (value > 10) return "跑赢过多";
  if (value > 3) return "略强于大盘";
  if (value > -1) return "与大盘同步";
  if (value > -10) return "略弱于大盘";
  return "明显弱于大盘";
}

function drawdownTone(value?: number): Tone {
  if (value == null) return "neutral";
  if (value > -3) return "exp";
  if (value > -10) return "warm";
  if (value > -20) return "cool";
  return "cheap";
}

function drawdownLabel(value?: number): string {
  if (value == null) return "暂无";
  if (value > -3) return "接近高点";
  if (value > -10) return "回撤较浅";
  if (value > -20) return "已有回撤";
  return "深度回撤";
}

function temperatureTone(value?: number | null): Tone {
  if (value == null) return "neutral";
  if (value <= 20) return "cheap";
  if (value <= 40) return "cheap";
  if (value <= 60) return "neutral";
  if (value <= 80) return "warm";
  return "exp";
}

function temperatureLabel(value?: number | null): string {
  if (value == null) return "暂无";
  if (value <= 20) return "低估";
  if (value <= 40) return "偏低";
  if (value <= 60) return "中性";
  if (value <= 80) return "偏高";
  return "高估";
}

function temperatureCopy(value?: number | null): string {
  if (value == null) return "指数温度暂不可用。";
  if (value <= 20) return "历史低位，整体偏冷；可关注分批布局机会。";
  if (value <= 40) return "历史中低位，整体偏冷；估值仍有相对吸引力。";
  if (value <= 60) return "历史中位，估值中性；以持有观察为主。";
  if (value <= 80) return "历史中高位，整体偏热；新增仓位需谨慎。";
  return "历史高位，注意回撤风险；可逐步止盈。";
}

function formatAsOf(value?: string): string {
  if (!value) return "—";
  return value.length === 8
    ? `${value.slice(0, 4)}-${value.slice(4, 6)}-${value.slice(6)}`
    : value;
}

function anchorSummary(valuation: RedValuation): string {
  const expensive = valuation.anchors.filter((anchor) => anchor.score < 0).length;
  const neutral = valuation.anchors.filter((anchor) => anchor.score === 0).length;
  const cheap = valuation.anchors.filter((anchor) => anchor.score > 0).length;
  const parts: string[] = [];
  if (expensive) parts.push(`${expensive} 个偏贵`);
  if (neutral) parts.push(`${neutral} 个中性`);
  if (cheap) parts.push(`${cheap} 个偏便宜`);
  return parts.length ? parts.join("、") : "四个锚暂时没有明显偏向";
}

function anchorNote(key: string, value?: number): string {
  if (value == null) return "暂未取得足够数据。";
  if (key === "one_year" || key === "long") {
    if (value >= 60) return `价格位于区间的中上部，比 ${value.toFixed(0)}% 的时间更贵。`;
    if (value <= 40) return `价格位于区间的中下部，比 ${value.toFixed(0)}% 的时间更便宜。`;
    return "价格位于区间中部，估值没有明显偏向。";
  }
  if (key === "drawdown") {
    return value > -3
      ? `离一年高点只差 ${Math.abs(value).toFixed(1)}%，回撤还没出现。`
      : `已从一年高点回撤 ${Math.abs(value).toFixed(1)}%。`;
  }
  if (key === "relative") {
    if (value > 0) return `近 40 个交易日比沪深300 多涨 ${value.toFixed(1)} 个百分点。`;
    if (value < 0) return `近 40 个交易日比沪深300 少涨 ${Math.abs(value).toFixed(1)} 个百分点。`;
    return "近 40 个交易日与沪深300 基本同步。";
  }
  return "用于判断当前估值位置。";
}

function anchorRule(key: string, value?: number): string {
  if (value == null) return "等待数据";
  if (key === "drawdown") {
    if (value <= -20) return "计分：≤−20% → +2";
    if (value <= -10) return "计分：≤−10% → +1";
    if (value <= -3) return "计分：≤−3% → 0";
    return "计分：>−3% → −1";
  }
  if (key === "relative") {
    if (value <= -10) return "计分：≤−10pp → +2";
    if (value < -3) return "计分：−10 ~ −3pp → +1";
    if (value <= 3) return "计分：−3 ~ +3pp → 0";
    if (value < 10) return "计分：+3 ~ +10pp → −1";
    return "计分：≥+10pp → −2";
  }
  if (value <= 20) return "计分：≤20% → +2";
  if (value <= 40) return "计分：20–40% → +1";
  if (value <= 60) return "计分：40–60% → 0";
  if (value <= 80) return "计分：60–80% → −1";
  return "计分：>80% → −2";
}

function anchorSegments(key: string): Segment[] {
  if (key === "drawdown") return DRAWDOWN_SEGMENTS;
  if (key === "relative") return RELATIVE_SEGMENTS;
  return PERCENTILE_SEGMENTS;
}

function anchorLabels(key: string, value?: number): BarLabel[] {
  if (key === "drawdown") {
    const active = value == null
      ? ""
      : value > -3
        ? "0% 高点"
        : value > -10
          ? "−3%"
          : value > -20
            ? "−10%"
            : "−20% 深度回撤";
    return DRAWDOWN_LABELS.map((item) => ({
      ...item,
      active: item.text === active
    }));
  }
  if (key === "relative") {
    const active = value == null
      ? ""
      : value > 10
        ? "跑赢 20pp"
        : value > 3
          ? "+10"
          : value > -1
            ? "持平"
            : value > -10
              ? "−10"
              : "跑输 20pp";
    return RELATIVE_LABELS.map((item) => ({
      ...item,
      active: item.text === active
    }));
  }
  const label = percentileLabel(value);
  return PERCENTILE_LABELS.map((item) => ({ ...item, active: item.text === label }));
}

function anchorRange(key: string): [number, number] {
  if (key === "drawdown") return [-20, 0];
  if (key === "relative") return [-20, 20];
  return [0, 100];
}

function PositionBar({
  value,
  min,
  max,
  segments,
  labels,
  markers,
  compact = false,
  showLabels = true,
  label
}: {
  value?: number;
  min: number;
  max: number;
  segments: Segment[];
  labels?: BarLabel[];
  markers?: number[];
  compact?: boolean;
  showLabels?: boolean;
  label?: string;
}) {
  const position = value == null ? null : clamp((value - min) / (max - min) * 100, 0, 100);
  const markerPosition = (point: number) => clamp((point - min) / (max - min) * 100, 0, 100);
  return (
    <div
      className={`m-red-v2-scale${compact ? " compact" : ""}`}
      role="img"
      aria-label={label ?? (value == null ? "暂无可显示的位置" : `当前位置 ${value}`)}
    >
      <div className="m-red-v2-track" aria-hidden="true">
        {segments.map((segment, index) => (
          <i
            key={`${segment.tone}-${index}`}
            className={`is-${segment.tone}`}
            style={{ flex: segment.flex ?? 1 }}
          />
        ))}
      </div>
      {markers?.map((marker) => (
        <span
          className="m-red-v2-marker"
          key={marker}
          style={{ left: `${markerPosition(marker)}%` }}
          aria-hidden="true"
        />
      ))}
      {position != null && (
        <span className="m-red-v2-pointer" style={{ left: `${position}%` }} aria-hidden="true" />
      )}
      {showLabels && labels && (
        <div className="m-red-v2-labels" aria-hidden="true">
          {labels.map((item) => (
            <span
              key={item.text}
              className={item.active ? "active" : ""}
              style={{ flex: item.flex ?? 1 }}
            >
              {item.text}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

function Badge({ tone, children }: { tone: Tone; children: ReactNode }) {
  return <em className={`m-red-v2-badge is-${tone}`}>{children}</em>;
}

function GlanceRow({
  title,
  value,
  badge,
  tone,
  bar,
  footLeft,
  footCenter,
  footRight
}: {
  title: string;
  value: string;
  badge: string;
  tone: Tone;
  bar: ReactNode;
  footLeft: string;
  footCenter: string;
  footRight: string;
}) {
  return (
    <div className="m-red-v2-glance-row">
      <div className="m-red-v2-glance-top">
        <span>{title}</span>
        <strong>{value}</strong>
        <Badge tone={tone}>{badge}</Badge>
      </div>
      {bar}
      <div className="m-red-v2-mini-foot">
        <span>{footLeft}</span>
        <span>{footCenter}</span>
        <span>{footRight}</span>
      </div>
    </div>
  );
}

function Overview({
  valuation,
  source,
  updatedDay,
  onOpenAnchors,
  onOpenIndex
}: {
  valuation: RedValuation;
  source: string;
  updatedDay: string;
  onOpenAnchors: () => void;
  onOpenIndex: () => void;
}) {
  const scoreColorTone = scoreTone(valuation.total);
  const zoneTone = levelTone(valuation.level);
  const percentile = valuation.oneYearPercentile;
  const relative = valuation.relativeDifference;
  const fromHigh = valuation.fromHigh;
  const percentileValue = percentile == null ? undefined : percentile;
  return (
    <>
      <Card className="m-red-v2-hero">
        <div className="m-red-v2-head">
          <span>红利估值锚</span>
          <em>截至 {updatedDay || "—"} · 非实时</em>
        </div>
        <div className="m-red-v2-score-row">
          <div className={`m-red-v2-score is-${scoreColorTone}`}>
            {formatSigned(valuation.total, 0)}<small>分</small>
          </div>
          <div className="m-red-v2-verdict">
            <Badge tone={zoneTone}>{valuation.level}</Badge>
            <b>{valuation.levelDescription ?? "当前估值位置"}</b>
          </div>
        </div>
        <p className="m-red-v2-copy">
          <b>{anchorSummary(valuation)}。</b>{valuation.advice}
        </p>
        <PositionBar
          value={valuation.total}
          min={-valuation.maximum}
          max={valuation.maximum}
          segments={SCORE_SEGMENTS}
          labels={SCORE_LABELS}
          label={`综合得分 ${formatSigned(valuation.total, 0)} 分，位于${valuation.level}`}
        />
        <div className="m-red-v2-ends">
          <span>−{valuation.maximum} · 偏贵/偏热</span>
          <span>+{valuation.maximum} · 偏便宜/偏冷</span>
        </div>
        <div className="m-red-v2-foot">
          <span>当前位置 <b>{valuation.level}</b></span>
          <span>近一年 <b>{formatPercent(valuation.oneYearReturn, 1)}</b></span>
          <span>距高点 <b>{formatPercent(fromHigh, 1)}</b></span>
        </div>
      </Card>

      <SectionTitle title="一眼看懂" hint="每个数字都标出位置" />
      <Card className="m-red-v2-glance">
        <GlanceRow
          title="贵不贵"
          value={percentile == null ? "—" : `${percentile.toFixed(1)}%`}
          badge={percentileLabel(percentile)}
          tone={percentileTone(percentile)}
          bar={
            <PositionBar
              value={percentileValue}
              min={0}
              max={100}
              segments={PERCENTILE_SEGMENTS}
              showLabels={false}
              label={percentile == null ? "一年分位暂无数据" : `近一年分位 ${percentile.toFixed(1)}%`}
            />
          }
          footLeft="一年低点 0"
          footCenter={percentile == null ? "暂无分位" : `现价位于 ${percentile.toFixed(0)}%`}
          footRight="一年高点 100"
        />
        <GlanceRow
          title="热不热"
          value={relative == null ? "—" : `${formatSigned(relative, 1)}pp`}
          badge={relativeLabel(relative)}
          tone={relativeTone(relative)}
          bar={
            <PositionBar
              value={relative}
              min={-20}
              max={20}
              segments={RELATIVE_SEGMENTS}
              markers={[0]}
              showLabels={false}
              label={relative == null ? "相对强弱暂无数据" : `相对沪深300 ${formatSigned(relative, 1)} 个百分点`}
            />
          }
          footLeft="跑输 20pp"
          footCenter="沪深300 持平"
          footRight="跑赢 20pp"
        />
        <GlanceRow
          title="离高点"
          value={fromHigh == null ? "—" : `${formatSigned(fromHigh, 1)}%`}
          badge={drawdownLabel(fromHigh)}
          tone={drawdownTone(fromHigh)}
          bar={
            <PositionBar
              value={fromHigh}
              min={-20}
              max={0}
              segments={DRAWDOWN_SEGMENTS}
              showLabels={false}
              label={fromHigh == null ? "回撤暂无数据" : `距一年高点 ${formatSigned(fromHigh, 1)}%`}
            />
          }
          footLeft="回撤 20%"
          footCenter={fromHigh == null ? "暂无回撤" : `当前 ${formatSigned(fromHigh, 1)}%`}
          footRight="一年高点 0"
        />
      </Card>

      <SectionTitle
        title="四锚摘要"
        hint="四个角度各 −2 ~ +2 分"
        action={<button type="button" className="m-text-link" onClick={onOpenAnchors}>查看定位</button>}
      />
      <Card className="m-red-v2-anchor-grid">
        {valuation.anchors.map((anchor) => (
          <div className={`m-red-v2-mini-anchor is-${scoreTone(anchor.score)}`} key={anchor.key}>
            <span>{anchor.name}</span>
            <b>{displayValue(anchor.value)}</b>
            <em>{anchor.label} · {formatSigned(anchor.score, 0)} 分</em>
          </div>
        ))}
      </Card>

      <button type="button" className="m-red-v2-index-link" onClick={onOpenIndex}>
        查看对应的红利指数估值与历史分位
        <span>→</span>
      </button>
      <div className="m-red-v2-note">
        <i>i</i>
        <span>{source} · 数据截至 {updatedDay || "—"}。估值分只描述当前价格在历史区间里的位置，不预测涨跌，也不构成买卖建议。</span>
      </div>
    </>
  );
}

function AnchorCard({ anchor, index }: { anchor: RedValuation["anchors"][number]; index: number }) {
  const value = parseNumber(anchor.value);
  const [min, max] = anchorRange(anchor.key);
  const tone = scoreTone(anchor.score);
  return (
    <Card className={`m-red-v2-anchor is-${tone}`}>
      <div className="m-red-v2-anchor-head">
        <span className="m-red-v2-anchor-index">{String(index + 1).padStart(2, "0")}</span>
        <b>{anchor.name}</b>
        <em className={`is-${tone}`}>{anchor.label} · {formatSigned(anchor.score, 0)} 分</em>
      </div>
      <div className="m-red-v2-anchor-value">
        <strong>{displayValue(anchor.value)}</strong>
        <span className={`is-${tone}`}>{anchor.label}</span>
        <small>{ANCHOR_RANGE_HINT[anchor.key] ?? "观察区间"}</small>
      </div>
      <PositionBar
        value={value}
        min={min}
        max={max}
        segments={anchorSegments(anchor.key)}
        labels={anchorLabels(anchor.key, value)}
        markers={anchor.key === "relative" ? [0] : undefined}
        label={`${anchor.name} ${displayValue(anchor.value)}，${anchor.label}`}
      />
      <div className="m-red-v2-anchor-note">
        <span>{anchorNote(anchor.key, value)}</span>
        <em>{anchorRule(anchor.key, value)}</em>
      </div>
    </Card>
  );
}

function Anchors({ valuation }: { valuation: RedValuation }) {
  return (
    <>
      <SectionTitle title="四锚逐个看" hint="同一个数字，同时给出位置、区间和计分理由" />
      <div className="m-red-v2-anchor-list">
        {valuation.anchors.map((anchor, index) => (
          <AnchorCard anchor={anchor} index={index} key={anchor.key} />
        ))}
      </div>
      <Card className={`m-red-v2-total is-${levelTone(valuation.level)}`}>
        <div>
          <span>四锚合计</span>
          <b>{formatSigned(valuation.total, 0)}<small>分</small></b>
        </div>
        <p>{anchorSummary(valuation)}，当前落在{valuation.level}。</p>
        <Badge tone={levelTone(valuation.level)}>{valuation.level}</Badge>
      </Card>
      <div className="m-red-v2-note">
        <i>i</i>
        <span>数据截至 {valuation.anchors.length ? "最新净值" : "—"}，按日频历史净值计算，非实时行情。</span>
      </div>
    </>
  );
}

function MetricCard({
  title,
  value,
  unit,
  badge,
  tone,
  bar,
  footLeft,
  footCenter,
  footRight
}: {
  title: string;
  value: string;
  unit?: string;
  badge: string;
  tone: Tone;
  bar: ReactNode;
  footLeft: string;
  footCenter: string;
  footRight: string;
}) {
  return (
    <div className="m-red-v2-metric">
      <div className="m-red-v2-metric-head">
        <span>{title}</span>
        <Badge tone={tone}>{badge}</Badge>
      </div>
      <div className="m-red-v2-metric-value">{value}{value !== "—" && unit && <small>{unit}</small>}</div>
      {bar}
      <div className="m-red-v2-metric-foot">
        <span>{footLeft}</span>
        <b>{footCenter}</b>
        <span>{footRight}</span>
      </div>
    </div>
  );
}

function dividendTone(position: number): Tone {
  if (position >= 70) return "cheap";
  if (position >= 55) return "cool";
  if (position >= 45) return "neutral";
  if (position >= 30) return "warm";
  return "exp";
}

function dividendLabel(position: number): string {
  if (position >= 70) return "股息较高";
  if (position >= 55) return "中性偏高";
  if (position >= 45) return "中性";
  if (position >= 30) return "中性偏低";
  return "股息较低";
}

function IndexView({
  board,
  selected,
  onSelect,
  loading,
  refreshing,
  error,
  onRefresh,
  preferredCode
}: {
  board: RedIndexBoard | null;
  selected: string;
  onSelect: (code: string) => void;
  loading: boolean;
  refreshing: boolean;
  error: string;
  onRefresh: () => void;
  preferredCode?: string;
}) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const current = board?.indices.find((index) => index.code === selected) ?? board?.indices[0];
  if (loading && !board) {
    return <Card><Spinner label="正在读取红利指数估值…" /></Card>;
  }
  if (error && !board) {
    return (
      <Card className="m-red-v2-index-error">
        <Banner tone="warn">{error}</Banner>
        <Button variant="default" block onClick={onRefresh} disabled={refreshing}>重试</Button>
      </Card>
    );
  }
  if (!board || !current) {
    return <Card><Banner tone="warn">红利指数估值暂不可用。</Banner></Card>;
  }

  const temperature = current.temperature;
  const tempTone = temperatureTone(temperature);
  const pePercentile = current.pePercentiles.tenYear;
  const spreadPercentile = current.spreadPercentiles.tenYear;
  const pbTone = percentileTone(current.pbPercentile);
  const peTone = percentileTone(pePercentile);
  const spreadTone = percentileTone(spreadPercentile);
  const rsiTone: Tone = current.rsiZone === "layout" ? "cheap" : current.rsiZone === "takeProfit" ? "exp" : "neutral";
  const pricePosition = current.pricePosition;
  const positionTone = percentileTone(pricePosition);
  const dividendPosition = current.dividendYield == null
    ? undefined
    : clamp((current.dividendYield - 1) / 5 * 100, 0, 100);
  const matching = Boolean(preferredCode && current.code === preferredCode);
  const temperatureActive = temperature == null
    ? ""
    : temperature <= 20
      ? "低估"
      : temperature <= 40
        ? "偏低"
        : temperature <= 60
          ? "中性"
          : temperature <= 80
            ? "偏高"
            : "高估";

  return (
    <>
      <Card className="m-red-v2-index-switch">
        <span className={`m-red-v2-index-mark is-${tempTone}`}>{current.name.replace("红利", "").slice(0, 2) || "红利"}</span>
        <div>
          <b>{current.name}</b>
          <small>{current.code} · {matching ? "已匹配本基金跟踪指数" : "可切换查看其它红利指数"}</small>
        </div>
        <button
          type="button"
          className="m-red-v2-select"
          aria-label="切换红利指数"
          aria-haspopup="dialog"
          onClick={() => setPickerOpen(true)}
        >
          <span>{current.name}</span>
          <i className="m-red-v2-select-chevron" />
        </button>
      </Card>

      <Card className="m-red-v2-temp">
        <div className="m-red-v2-temp-head">
          <div>
            <div className={`m-red-v2-temp-score is-${tempTone}`}>
              <strong>{temperature == null ? "—" : temperature.toFixed(1)}</strong>
              <span>°</span>
            </div>
            <p>{temperatureCopy(temperature)}</p>
          </div>
          <Badge tone={tempTone}>{current.temperatureLabel || temperatureLabel(temperature)}</Badge>
        </div>
        <PositionBar
          value={temperature ?? undefined}
          min={0}
          max={100}
          segments={TEMP_SEGMENTS}
          labels={[
            { text: "低估", active: temperatureActive === "低估" },
            { text: "偏低", active: temperatureActive === "偏低" },
            { text: "中性", active: temperatureActive === "中性" },
            { text: "偏高", active: temperatureActive === "偏高" },
            { text: "高估", active: temperatureActive === "高估" }
          ]}
          label={temperature == null ? "指数温度暂无数据" : `指数温度 ${temperature.toFixed(1)} 度`}
        />
        <div className="m-red-v2-temp-foot">
          <span>温度覆盖 {Math.round(current.temperatureCoverage * 100)}%</span>
          <span>10Y 国债 {current.bondYield == null ? "—" : `${current.bondYield.toFixed(2)}%`}</span>
          <span>更新至 {formatAsOf(current.asOf)}</span>
        </div>
      </Card>

      <SectionTitle title="关键指标" hint="每个数字都带历史分位和当前位置" />
      <div className="m-red-v2-metric-grid">
        <MetricCard
          title="PE TTM"
          value={displayNumber(current.pe)}
          badge={percentileLabel(pePercentile)}
          tone={peTone}
          bar={<PositionBar value={pePercentile} min={0} max={100} segments={PERCENTILE_SEGMENTS} compact showLabels={false} label={`PE 十年分位 ${pePercentile?.toFixed(1) ?? "暂无"}%`} />}
          footLeft="低"
          footCenter={pePercentile == null ? "分位暂缺" : `10年 ${pePercentile.toFixed(0)}% 分位`}
          footRight="高"
        />
        <MetricCard
          title="PB"
          value={displayNumber(current.pb)}
          badge={percentileLabel(current.pbPercentile)}
          tone={pbTone}
          bar={<PositionBar value={current.pbPercentile} min={0} max={100} segments={PERCENTILE_SEGMENTS} compact showLabels={false} label={`PB 历史分位 ${current.pbPercentile?.toFixed(1) ?? "暂无"}%`} />}
          footLeft="低"
          footCenter={current.pbPercentile == null ? "分位暂缺" : `历史 ${current.pbPercentile.toFixed(0)}% 分位`}
          footRight="高"
        />
        <MetricCard
          title="股息率"
          value={current.dividendYield == null ? "—" : current.dividendYield.toFixed(2)}
          unit="%"
          badge={dividendPosition == null ? "暂无" : dividendLabel(dividendPosition)}
          tone={dividendPosition == null ? "neutral" : dividendTone(dividendPosition)}
          bar={<PositionBar value={dividendPosition} min={0} max={100} segments={INVERSE_SEGMENTS} compact showLabels={false} label={`股息率 ${current.dividendYield?.toFixed(2) ?? "暂无"}%，参考区间 1–6%`} />}
          footLeft="低息"
          footCenter={dividendPosition == null ? "参考 1–6%" : `参考 ${dividendPosition.toFixed(0)}% 位置`}
          footRight="高息"
        />
        <MetricCard
          title="股债利差"
          value={current.spread == null ? "—" : current.spread.toFixed(2)}
          unit="pp"
          badge={percentileLabel(spreadPercentile)}
          tone={spreadTone}
          bar={<PositionBar value={spreadPercentile} min={0} max={100} segments={INVERSE_SEGMENTS} compact showLabels={false} label={`股债利差十年分位 ${spreadPercentile?.toFixed(1) ?? "暂无"}%`} />}
          footLeft="窄"
          footCenter={spreadPercentile == null ? "分位暂缺" : `10年 ${spreadPercentile.toFixed(0)}% 分位`}
          footRight="宽"
        />
        <MetricCard
          title="RSI(14)"
          value={current.rsi == null ? "—" : current.rsi.toFixed(0)}
          badge={current.rsiZone === "layout" ? "布局区" : current.rsiZone === "takeProfit" ? "止盈区" : "中性区"}
          tone={rsiTone}
          bar={<PositionBar value={current.rsi} min={0} max={100} segments={RSI_SEGMENTS} markers={[30, 70]} compact showLabels={false} label={`RSI ${current.rsi?.toFixed(0) ?? "暂无"}`} />}
          footLeft="0 超卖"
          footCenter="30 · 中性 · 70"
          footRight="100 超买"
        />
        <MetricCard
          title="52 周位置"
          value={pricePosition == null ? "—" : pricePosition.toFixed(0)}
          unit="%"
          badge={positionLabel(pricePosition)}
          tone={positionTone}
          bar={<PositionBar value={pricePosition} min={0} max={100} segments={PERCENTILE_SEGMENTS} compact showLabels={false} label={`52 周位置 ${pricePosition?.toFixed(1) ?? "暂无"}%`} />}
          footLeft={`低 ${formatMoney(current.low52w, 0)}`}
          footCenter={pricePosition == null ? "位置暂缺" : "当前位置"}
          footRight={`高 ${formatMoney(current.high52w, 0)}`}
        />
      </div>

      <div className="m-red-v2-extra">
        <div>
          <span>52 周涨幅</span>
          <b className={current.return52w == null ? "" : current.return52w > 0 ? "up" : current.return52w < 0 ? "down" : ""}>
            {formatPercent(current.return52w, 1)}
          </b>
          <em>近一年</em>
        </div>
        <div>
          <span>距一年高点</span>
          <b>{formatPercent(current.drawdown52w, 1)}</b>
          <em>回撤</em>
        </div>
        <div>
          <span>年线偏离</span>
          <b>{formatPercent(current.ma250Deviation, 1)}</b>
          <em>250 日均线</em>
        </div>
      </div>

      {board.warnings.length > 0 && <Banner tone="warn">{board.warnings[0]}</Banner>}
      {error && <Banner tone="warn">刷新失败，显示上次结果：{error}</Banner>}
      <div className="m-red-v2-note">
        <i>i</i>
        <span>股息率刻度为 1–6% 参考区间，不是历史分位；PE、PB、股债利差和 52 周位置使用历史分位或区间。数据来自公开接口，仅供个人记录与研究。</span>
      </div>
      {refreshing && <div className="m-red-v2-refreshing">正在刷新指数估值…</div>}
      <Button variant="default" block onClick={onRefresh} disabled={refreshing || loading}>刷新指数估值</Button>

      <BottomSheet
        open={pickerOpen}
        onClose={() => setPickerOpen(false)}
        title="切换红利指数"
        subtitle="选择要查看的指数；已匹配本基金的指数会优先显示"
      >
        <div className="m-red-v2-picker">
          {board.indices.map((index) => {
            const tone = temperatureTone(index.temperature);
            const active = index.code === current.code;
            return (
              <button
                type="button"
                key={index.code}
                className={`m-red-v2-picker-row${active ? " active" : ""}`}
                onClick={() => {
                  onSelect(index.code);
                  setPickerOpen(false);
                }}
              >
                <span className={`m-red-v2-picker-mark is-${tone}`}>
                  {index.name.replace("红利", "").slice(0, 2) || "红利"}
                </span>
                <span className="m-red-v2-picker-copy">
                  <b>{index.name}</b>
                  <small>
                    {index.code} · {index.temperature == null
                      ? "温度暂无"
                      : `${index.temperature.toFixed(1)}° ${index.temperatureLabel}`}
                  </small>
                </span>
                {active
                  ? <Icon name="check" size={17} className="m-red-v2-picker-check" />
                  : <Icon name="next" size={16} className="m-red-v2-picker-next" />}
              </button>
            );
          })}
        </div>
      </BottomSheet>
    </>
  );
}

export function MobileRedDetail({
  valuation,
  source,
  updatedDay,
  fundName,
  initialView = "overview"
}: {
  valuation?: RedValuation;
  source: string;
  updatedDay: string;
  fundName: string;
  initialView?: RedView;
}) {
  const [view, setView] = useState<RedView>(initialView);
  const [board, setBoard] = useState<RedIndexBoard | null>(null);
  const [selected, setSelected] = useState("");
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const requested = useRef(false);
  const preferredCode = useMemo(() => indexForFund(fundName), [fundName]);

  const loadIndex = useCallback(async (force = false) => {
    requested.current = true;
    if (force) setRefreshing(true);
    else setLoading(true);
    try {
      const value = await loadRedIndex(force);
      setBoard(value);
      setError("");
      setSelected((current) => {
        if (current && value.indices.some((index) => index.code === current)) return current;
        return value.indices.find((index) => index.code === preferredCode)?.code
          ?? value.indices.find((index) => index.code === "H30269")?.code
          ?? value.indices[0]?.code
          ?? "";
      });
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, [preferredCode]);

  useEffect(() => {
    if (view !== "index" || board || requested.current) return;
    void loadIndex();
  }, [view, board, loadIndex]);

  return (
    <div className="m-red-v2">
      <div className="m-red-v2-subnav" role="tablist" aria-label="红利观察子页签">
        {([
          ["overview", "估值总览"],
          ["anchors", "四锚明细"],
          ["index", "指数估值"]
        ] as const).map(([id, label]) => (
          <button
            type="button"
            role="tab"
            aria-selected={view === id}
            className={view === id ? "active" : ""}
            key={id}
            onClick={() => setView(id)}
          >
            {label}
          </button>
        ))}
      </div>

      {view === "overview" && valuation && (
        <Overview
          valuation={valuation}
          source={source}
          updatedDay={updatedDay}
          onOpenAnchors={() => setView("anchors")}
          onOpenIndex={() => setView("index")}
        />
      )}
      {view === "overview" && !valuation && (
        <Card>
          <Banner tone="warn">红利估值锚暂不可用，需要先补齐历史净值。你仍可以先查看对应的红利指数估值。</Banner>
          <Button variant="primary" block onClick={() => setView("index")}>查看指数估值</Button>
        </Card>
      )}
      {view === "anchors" && valuation && <Anchors valuation={valuation} />}
      {view === "anchors" && !valuation && (
        <Card><Banner tone="warn">暂未取得红利估值锚，无法展开四锚明细。</Banner></Card>
      )}
      {view === "index" && (
        <IndexView
          board={board}
          selected={selected}
          onSelect={setSelected}
          loading={loading}
          refreshing={refreshing}
          error={error}
          onRefresh={() => void loadIndex(true)}
          preferredCode={preferredCode}
        />
      )}
    </div>
  );
}
