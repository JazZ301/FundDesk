import { formatPercent, formatSigned, RedValuation } from "./api";

type Tone = "high" | "warm" | "neutral" | "cool" | "low";
type Band = { end: number; tone: Tone; label?: string; range?: string };
type Tick = { value: number; label: string };

const SCORE_ZONES: { label: string; end?: number; tone: Tone }[] = [
  { label: "减仓区", end: -4.5, tone: "high" },
  { label: "观察区", end: -1.5, tone: "warm" },
  { label: "持有区", end: 1.5, tone: "neutral" },
  { label: "定投区", end: 4.5, tone: "cool" },
  { label: "加仓区", tone: "low" }
];

const RELATIVE_BANDS: Band[] = [
  { end: -10, tone: "low", label: "明显弱于大盘" },
  { end: -1, tone: "cool", label: "略弱于大盘" },
  { end: 3, tone: "neutral", label: "持平" },
  { end: 10, tone: "warm", label: "略强于大盘" },
  { end: 20, tone: "high", label: "跑赢过多" }
];

const RELATIVE_TICKS = [
  { value: -20, label: "跑输 ≤−20" },
  { value: -10, label: "−10" },
  { value: -1, label: "−1" },
  { value: 3, label: "+3" },
  { value: 10, label: "+10" },
  { value: 20, label: "≥+20 跑赢" }
];

const PERCENTILE_BANDS: Band[] = [
  { end: 20, tone: "low" },
  { end: 40, tone: "cool" },
  { end: 60, tone: "neutral" },
  { end: 80, tone: "warm" },
  { end: 100, tone: "high" }
];

const ANCHOR_SCORES = [-2, -1, 0, 1, 2];
const SCORE_TONES: Tone[] = ["high", "warm", "neutral", "cool", "low"];

const ANCHOR_HINTS: Record<string, string> = {
  one_year: "现在的价格，比近一年多少交易日更贵。",
  drawdown: "离近一年最高点还差多少，跌得越深分数越高。",
  relative: "近 40 个交易日，比沪深300 多赚还是少赚。",
  long: "把比较区间拉长到最多 600 个交易日，看现在贵不贵。"
};

const ANCHOR_RULES: Record<string, string> = {
  one_year: "≤20% +2 · 20–40% +1 · 40–60% 0 · 60–80% −1 · >80% −2",
  drawdown: "≤−20% +2 · ≤−10% +1 · ≤−3% 0 · >−3% −1",
  relative: "≤−10pp +2 · −10～−3pp +1 · −3～+3pp 0 · +3～+10pp −1 · ≥+10pp −2",
  long: "≤20% +2 · 20–40% +1 · 40–60% 0 · 60–80% −1 · >80% −2"
};

const ANCHOR_SHORT: Record<string, string> = {
  one_year: "一年",
  drawdown: "回撤",
  relative: "强弱",
  long: "长期"
};

const ANCHOR_LEGEND: { score: number; label: string; tone: Tone }[] = [
  { score: -2, label: "很贵/很热", tone: "high" },
  { score: -1, label: "偏贵", tone: "warm" },
  { score: 0, label: "中性", tone: "neutral" },
  { score: 1, label: "偏便宜", tone: "cool" },
  { score: 2, label: "很便宜", tone: "low" }
];

type Reading = { lead: string; text: string };

function describePercentile(value?: number): Reading {
  if (value == null) return { lead: "暂无数据：", text: "暂未取得足够的近一年净值。" };
  if (value >= 80) {
    return {
      lead: "越高越贵：",
      text: "80% 以上属于高位，说明价格已接近一年最高，回撤风险相对更大。"
    };
  }
  if (value >= 60) {
    return { lead: "偏高：", text: "价格位于近一年区间上部，新增仓位需要更谨慎。" };
  }
  if (value >= 40) {
    return { lead: "中性：", text: "价格位于近一年区间中部，估值没有明显偏向。" };
  }
  if (value >= 20) {
    return { lead: "偏低：", text: "价格位于近一年区间下部，可关注分批机会。" };
  }
  return {
    lead: "越低越便宜：",
    text: "价格接近一年最低，属于相对低位，但仍需确认趋势。"
  };
}

function describeRelative(value?: number): Reading {
  if (value == null) {
    return { lead: "基准不足：", text: "等待沪深300 历史数据后自动更新。" };
  }
  if (value > 10) {
    return {
      lead: "正数＝跑赢大盘：",
      text: `${formatSigned(value, 1)}pp 已属明显跑赢，短期偏热，留意阶段回踩。`
    };
  }
  if (value > 3) {
    return {
      lead: "正数＝跑赢大盘：",
      text: `${formatSigned(value, 1)}pp 属短期偏强；超过 +10pp 通常偏热。`
    };
  }
  if (value > -1) {
    return { lead: "接近基准：", text: "与沪深300 基本同步。" };
  }
  if (value > -10) {
    return {
      lead: "负数＝跑输大盘：",
      text: `${formatSigned(value, 1)}pp，阶段偏弱，可等待估值修复。`
    };
  }
  return {
    lead: "负数＝跑输大盘：",
    text: `${formatSigned(value, 1)}pp，明显偏弱，可关注低位配置机会。`
  };
}

function percentileState(value?: number): string {
  if (value == null) return "暂无数据";
  if (value >= 80) return "接近一年最高";
  if (value >= 60) return "偏高";
  if (value >= 40) return "居中";
  if (value >= 20) return "偏低";
  return "接近一年最低";
}

function buildReason(valuation: RedValuation): string {
  const reasons: string[] = [];
  const percentile = valuation.oneYearPercentile;
  if (percentile != null) {
    if (percentile >= 80) {
      reasons.push(`近一年分位 ${percentile.toFixed(1)}%，接近一年最高`);
    } else if (percentile <= 20) {
      reasons.push(`近一年分位 ${percentile.toFixed(1)}%，处于一年低位`);
    } else {
      const position = percentile >= 60 ? "偏高" : percentile >= 40 ? "中性" : "偏低";
      reasons.push(`近一年分位 ${percentile.toFixed(1)}%，处于${position}位置`);
    }
  }
  const longValue = valuation.anchors.find((anchor) => anchor.key === "long")?.value;
  if (longValue) {
    const longNumber = Number.parseFloat(longValue);
    if (Number.isFinite(longNumber)) {
      if (longNumber >= 80) reasons.push(`长期分位 ${longValue}，接近长期区间最高`);
      else if (longNumber <= 20) reasons.push(`长期分位 ${longValue}，处于长期低位`);
      else reasons.push(`长期分位 ${longValue}`);
    }
  }
  if (valuation.fromHigh != null) {
    if (valuation.fromHigh > -3) {
      reasons.push(`离一年高点只差 ${Math.abs(valuation.fromHigh).toFixed(1)}%，回撤还没出现`);
    } else if (valuation.fromHigh <= -10) {
      reasons.push(`已从一年高点回撤 ${Math.abs(valuation.fromHigh).toFixed(1)}%`);
    }
  }
  if (valuation.relativeDifference != null) {
    if (valuation.relativeDifference > 3) {
      reasons.push(`短期又比沪深300 多涨 ${valuation.relativeDifference.toFixed(1)} 个百分点`);
    } else if (valuation.relativeDifference < -3) {
      reasons.push(`短期比沪深300 少涨 ${Math.abs(valuation.relativeDifference).toFixed(1)} 个百分点`);
    }
  }
  return reasons.length ? `${reasons.join("；")}。` : valuation.advice;
}

function ObservationScale({
  min, bands, value, activeTone, activeLabel, ticks, zeroLine = false, description
}: {
  min: number;
  bands: Band[];
  value?: number;
  activeTone?: Tone;
  activeLabel?: string;
  ticks?: Tick[];
  zeroLine?: boolean;
  description: string;
}) {
  const max = bands[bands.length - 1].end;
  const position = (point: number) => (Math.min(max, Math.max(min, point)) - min) / (max - min) * 100;

  return (
    <div className="red-scale" role="img" aria-label={description}>
      {zeroLine && <div className="red-scale-zero-label" aria-hidden="true">0</div>}
      <div className="red-scale-track" aria-hidden="true">
        {bands.map((band, index) => (
          <span
            key={band.end}
            className={`red-scale-band tone-${band.tone}${index === bands.length - 1 ? " last" : ""}`}
            style={{ width: `${position(band.end) - position(bands[index - 1]?.end ?? min)}%` }}
          />
        ))}
        {zeroLine && <span className="red-scale-zero-line" />}
        {value != null && (
          <span
            className={"red-scale-marker tone-" + (activeTone ?? "neutral")}
            style={{ left: `${position(value)}%` }}
          />
        )}
      </div>
      {ticks && (
        <div className="red-scale-ticks" aria-hidden="true">
          {ticks.map((tick) => (
            <span key={tick.value} style={{ left: `${position(tick.value)}%` }}>{tick.label}</span>
          ))}
        </div>
      )}
      {bands[0].range && (
        <div className="red-scale-zones" aria-hidden="true">
          {bands.map((band, index) => (
            <div
              key={band.end}
              className={"tone-" + band.tone + (band.label === activeLabel ? " current" : "")}
              style={{ width: `${position(band.end) - position(bands[index - 1]?.end ?? min)}%` }}
            >
              <strong>{band.label}</strong>
              <span>{band.range}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function RedObservation({
  valuation, source, updatedDay
}: {
  valuation: RedValuation;
  source: string;
  updatedDay: string;
}) {
  const bands: Band[] = SCORE_ZONES.map((zone, index) => {
    const firstScore = index === 0 ? -valuation.maximum : Math.ceil(SCORE_ZONES[index - 1].end ?? 0);
    const end = zone.end ?? valuation.maximum + 0.5;
    return {
      ...zone,
      end,
      range: `${formatSigned(firstScore, 0)} 至 ${formatSigned(Math.floor(end), 0)}`
    };
  });
  const scoreTone = bands.find((band) => band.label === valuation.level)?.tone ?? "neutral";
  const relative = valuation.relativeDifference;
  const relativeLabel = valuation.relativeLabel?.split(" · ").pop();
  const relativeTone = RELATIVE_BANDS.find((band) => band.label === relativeLabel)?.tone ?? "neutral";
  const relativeValue = relative == null ? "—" : `${formatSigned(relative)} pp`;
  const percentile = valuation.oneYearPercentile;
  const percentileTone = PERCENTILE_BANDS.find((band) => percentile != null && percentile <= band.end)?.tone ?? "neutral";
  const percentileCopy = describePercentile(percentile);
  const relativeCopy = describeRelative(relative);
  const reason = buildReason(valuation);
  const anchorSummary = valuation.anchors.map((anchor) => {
    const missing = anchor.key === "relative" && relative == null;
    return `${ANCHOR_SHORT[anchor.key] ?? anchor.name} ${missing ? "—" : formatSigned(anchor.score, 0)}`;
  }).join(" · ");
  const yearRange = valuation.oneYearLow != null && valuation.oneYearHigh != null
    ? `${valuation.oneYearLow.toFixed(4)} ～ ${valuation.oneYearHigh.toFixed(4)}`
    : "区间暂未提供";

  return (
    <>
      <div className="observation-head">
        <div>
          <h3>红利估值锚</h3>
          <p>{source} · 评分范围 {formatSigned(-valuation.maximum, 0)} ～ {formatSigned(valuation.maximum, 0)} 分</p>
        </div>
        <span
          className="red-data-stamp"
          role="note"
          aria-label={`数据截至 ${updatedDay}，按最新净值计算，非实时行情`}
        >
          <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <circle cx="8" cy="8" r="5.6" />
            <path d="M8 4.8V8l2.2 1.4" />
          </svg>
          <b>数据截至 {updatedDay}</b>
          <span>最新净值</span>
          <em>非实时</em>
        </span>
      </div>
      <section className="red-guide" aria-label="怎么看红利观察">
        <div className="red-guide-head">
          <span className="red-guide-icon" aria-hidden="true">i</span>
          <b>先看这里：这页用四个锚判断红利“贵不贵、热不热”，再合成一个参考分</b>
          <span>不需要先懂术语</span>
        </div>
        <div className="red-guide-steps">
          <div className="red-guide-step">
            <i>1</i>
            <div><b>贵不贵</b><p>看一年分位和长期分位。分位越高，价格越接近历史高位。</p></div>
          </div>
          <div className="red-guide-step">
            <i>2</i>
            <div><b>热不热</b><p>看回撤和 40 日相对强弱。离高点越近、短期跑赢越多，通常越热。</p></div>
          </div>
          <div className="red-guide-step">
            <i>3</i>
            <div><b>怎么做</b><p>四个锚各 −2～+2 分，合计负分偏减仓，正分偏加仓。</p></div>
          </div>
        </div>
      </section>
      <div className="red-hero">
        <div className="red-hero-line">
          <b>综合得分 {formatSigned(valuation.total, 0)} <small>分</small></b>
          <strong className={`red-zone-badge tone-${scoreTone}`}>{valuation.level}</strong>
          <span className={valuation.oneYearReturn == null ? "muted" : valuation.oneYearReturn > 0 ? "up" : valuation.oneYearReturn < 0 ? "down" : "flat"}>
            近一年 {formatPercent(valuation.oneYearReturn)}
          </span>
          <span className="red-hero-anchor-summary">四锚：{anchorSummary}</span>
        </div>
        <ObservationScale
          min={-valuation.maximum - 0.5}
          bands={bands}
          value={valuation.total}
          activeTone={scoreTone}
          activeLabel={valuation.level}
          description={`综合得分 ${formatSigned(valuation.total, 0)} 分，位于${valuation.level}。从左到右：${bands.map((band) => `${band.label} ${band.range} 分`).join("，")}。`}
        />
        <div className="red-scale-ends">
          <span>← 偏贵 / 偏热 · 考虑止盈</span>
          <span>偏便宜 / 偏冷 · 考虑分批 →</span>
        </div>
        <div className="red-hero-explain">
          <div className="red-explain-box">
            <b>为什么是这个分数</b>
            <p>{reason}</p>
          </div>
          <div className="red-explain-box action">
            <b>可以怎么用</b>
            <p>{valuation.advice}</p>
          </div>
        </div>
        <div className="red-hero-foot">
          <span>数据截至 {updatedDay} · 非实时</span>
          <span>评分只作仓位参考，不构成买卖建议</span>
        </div>
      </div>
      <div className="red-two-cards">
        <div className="red-mini-card">
          <div className="red-mini-kicker">
            <span className="red-mini-tag tone-high">贵不贵</span>
            <span>近一年 · 约 250 个交易日</span>
          </div>
          <h3>近一年累计净值区间位置</h3>
          <p className="red-plain">把过去一年最低到最高拉成 0–100%，看现在的价格排在哪。</p>
          <div className="red-mini-value">
            <strong>{percentile == null ? "—" : `${percentile.toFixed(1)}%`}</strong>
            <span className={`tone-${percentileTone}`}>{percentileState(percentile)}</span>
          </div>
          <ObservationScale
            min={0}
            bands={PERCENTILE_BANDS}
            value={percentile}
            activeTone={percentileTone}
            ticks={[
              { value: 0, label: "0% · 低点" },
              { value: 50, label: "50%" },
              { value: 100, label: "100% · 高点" }
            ]}
            description={percentile == null ? "区间位置暂无数据" : `当前净值位于近一年高低点区间的 ${percentile.toFixed(1)}%`}
          />
          <div className={`red-readbox tone-${percentileTone}`}>
            <b>当前解读</b>
            <p><strong>{percentileCopy.lead}</strong>{percentileCopy.text}</p>
          </div>
          <div className="red-mini-foot">
            <span>近一年区间 {yearRange}</span>
            <em>截至 {updatedDay}</em>
          </div>
        </div>
        <div className="red-mini-card">
          <div className="red-mini-kicker">
            <span className="red-mini-tag tone-warm">热不热</span>
            <span>近 40 个交易日 · 对比沪深300</span>
          </div>
          <h3>40 日相对强弱</h3>
          <p className="red-plain">最近约 40 个交易日，红利比沪深300 多涨还是少涨。</p>
          <div className="red-mini-value">
            <strong>{relativeValue}</strong>
            <span className={`tone-${relativeTone}`}>{relativeLabel ?? "基准数据不足"}</span>
          </div>
          <ObservationScale
            min={-20}
            bands={RELATIVE_BANDS}
            value={relative}
            activeTone={relativeTone}
            ticks={RELATIVE_TICKS}
            zeroLine
            description={relative == null ? "基准数据不足，无当前位置" : `相对沪深300 ${relative > 0 ? "跑赢" : relative < 0 ? "跑输" : "差值"} ${Math.abs(relative).toFixed(2)} 个百分点，${relativeLabel ?? ""}。左侧跑输，右侧跑赢，零为基准。`}
          />
          <div className={`red-readbox tone-${relativeTone}`}>
            <b>当前解读</b>
            <p><strong>{relativeCopy.lead}</strong>{relativeCopy.text}</p>
          </div>
          <div className="red-mini-foot">
            <span>{valuation.relativeAdvice ?? "等待沪深300 历史数据后自动更新。"}</span>
            <em>截至 {updatedDay}</em>
          </div>
        </div>
      </div>
      <div className="red-anchor-card">
        <div className="red-anchor-head-row">
          <div>
            <h3>四锚评分</h3>
            <p>数据截至 {updatedDay} · 四个角度各打 −2～+2 分，合计就是上面的综合得分。</p>
          </div>
          <div className="red-anchor-legend" aria-label="分值含义">
            {ANCHOR_LEGEND.map((item) => (
              <span key={item.score}>
                <i className={`tone-${item.tone}`} />
                {formatSigned(item.score, 0)} {item.label}
              </span>
            ))}
          </div>
        </div>
        <div className="red-anchor-grid">
          {valuation.anchors.map((anchor) => {
            const missing = anchor.key === "relative" && relative == null;
            const tone = missing ? "neutral" : SCORE_TONES[anchor.score + 2] ?? "neutral";
            const rule = ANCHOR_RULES[anchor.key] ?? anchor.rule ?? "—";
            return (
              <div className="red-anchor" key={anchor.key} title={rule}>
                <div className="red-anchor-head">
                  <span>{anchor.name}</span>
                  <b className={`tone-${tone}`}>
                    {missing ? "—" : `${formatSigned(anchor.score, 0)} 分`}
                  </b>
                </div>
                <p className="red-anchor-plain">{ANCHOR_HINTS[anchor.key] ?? "这个角度用于判断当前估值位置。"}</p>
                <div className="red-anchor-value">
                  <strong>{anchor.value}</strong>
                  <em className={`tone-${tone}`}>{anchor.label}</em>
                </div>
                <div className="red-anchor-scale" aria-hidden="true">
                  {ANCHOR_SCORES.map((score, index) => (
                    <span
                      key={score}
                      className={`tone-${SCORE_TONES[index]}${!missing && anchor.score === score ? " current" : ""}`}
                    >
                      {formatSigned(score, 0)}
                    </span>
                  ))}
                </div>
                <p className="red-anchor-rule"><b>计分：</b>{rule}</p>
              </div>
            );
          })}
        </div>
      </div>
      <details className="red-glossary" open>
        <summary>指标速查：分位、pp、锚分别是什么意思？</summary>
        <div className="red-glossary-grid">
          <div className="red-glossary-item">
            <b>分位（%）</b>
            <p>把一段时间的价格从低到高排队，看现价超过多少交易日。90% ＝ 比过去 90% 的交易日都贵。</p>
          </div>
          <div className="red-glossary-item">
            <b>pp（百分点）</b>
            <p>两个收益率直接相减。基金涨 12%、沪深300 涨 3%，超额收益就是 +9pp。</p>
          </div>
          <div className="red-glossary-item">
            <b>锚</b>
            <p>一个观察角度。四个锚各打 −2～+2 分，合计 −8～+8 分。</p>
          </div>
          <div className="red-glossary-item">
            <b>综合得分</b>
            <p>负分偏贵、偏热，可考虑止盈；正分偏便宜、偏冷，可分批次布局；0 附近以持有为主。</p>
          </div>
        </div>
      </details>
      <p className="red-disclaimer">
        数据采用日频历史净值，截至 {updatedDay}；非实时行情。只描述当前估值与强弱位置，不预测未来涨跌，也不构成投资建议。
      </p>
    </>
  );
}
