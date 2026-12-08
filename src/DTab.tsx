import { useCallback, useEffect, useMemo, useState } from "react";
import {
  api,
  formatMoney,
  type AveragingRow,
  type FundRow,
  type TPlan,
  type TView,
  type TTrade
} from "./api";

type Props = {
  code: string;
  row?: FundRow;
};

const todayText = () => new Date().toLocaleDateString("sv-SE");

const num = (value: string) => {
  const parsed = Number(value.replace(/,/g, "").trim());
  return Number.isFinite(parsed) ? parsed : 0;
};

const nav4 = (value?: number | null) => (value == null || !Number.isFinite(value) ? "—" : value.toFixed(4));

const pct = (value?: number | null, digits = 1) =>
  value == null || !Number.isFinite(value) ? "—" : `${(value * 100).toFixed(digits)}%`;

const signedPct = (value?: number | null, digits = 1) => {
  if (value == null || !Number.isFinite(value)) return "—";
  return `${value >= 0 ? "+" : "−"}${Math.abs(value * 100).toFixed(digits)}%`;
};

const yuan = (value?: number | null, digits = 0) =>
  value == null || !Number.isFinite(value) ? "—" : `¥${formatMoney(value, digits)}`;

const verdictClass = (verdict: string) =>
  verdict === "适合" ? "good" : verdict === "不适合" ? "bad" : "warn";

const actionLabel: Record<string, string> = {
  sell: "卖出",
  buy: "买入",
  buyback: "回补",
  hold: "观望",
  pause: "暂停",
  setup: "设置"
};

type PlanDraft = {
  shares: string;
  cost: string;
  cash: string;
  low: string;
  high: string;
  source: string;
  grid: string;
  unit: string;
  maxPosition: string;
  freeRatio: string;
  minSpread: string;
};

type TradeDraft = {
  date: string;
  direction: "buy" | "sell";
  intent: "t_leg" | "add_on";
  shares: string;
  nav: string;
  amount: string;
  fee: string;
  note: string;
};

const emptyTrade = (nav: number): TradeDraft => ({
  date: todayText(),
  direction: "sell",
  intent: "t_leg",
  shares: "",
  nav: nav > 0 ? nav.toFixed(4) : "",
  amount: "",
  fee: "0",
  note: ""
});

function Chart({ view }: { view: TView }) {
  const data = view.history;
  const geometry = useMemo(() => {
    if (data.length < 2) return null;
    const width = 660;
    const height = 252;
    const left = 48;
    const right = 14;
    const top = 14;
    const bottom = 26;
    const values = data.map((point) => point.value);
    const rawMin = Math.min(...values);
    const rawMax = Math.max(...values);
    const padding = (rawMax - rawMin) * 0.06 || Math.max(rawMax * 0.01, 0.001);
    const min = rawMin - padding;
    const max = rawMax + padding;
    const x = (index: number) => left + (index / (data.length - 1)) * (width - left - right);
    const y = (value: number) => top + ((max - value) / (max - min)) * (height - top - bottom);
    const points = data.map((point, index) => `${x(index).toFixed(1)},${y(point.value).toFixed(1)}`).join(" ");
    return { width, height, left, right, top, bottom, min, max, x, y, points };
  }, [data]);

  if (!geometry) return <div className="t-chart-empty">暂无净值历史，请先刷新看板。</div>;
  const { width, height, left, right, top, min, max, x, y, points } = geometry;
  const range = view.range;
  const grid = view.grid;
  const last = data[data.length - 1];
  const yMid = (min + max) / 2;
  const showBand = Boolean(range?.valid && range);
  const yLow = range ? y(range.low) : 0;
  const yHigh = range ? y(range.high) : 0;

  return (
    <svg className="t-chart" viewBox={`0 0 ${width} ${height}`} role="img" aria-label="净值走势与网格">
      {[min, yMid, max].map((value, index) => {
        const lineY = y(value);
        return (
          <g key={`grid-${index}`}>
            <line x1={left} y1={lineY} x2={width - right} y2={lineY} stroke="var(--line-soft)" strokeWidth="0.5" />
            <text x={left - 8} y={lineY + 3} fontSize="9.5" fill="var(--muted)" textAnchor="end">
              {value.toFixed(value >= 1 ? 2 : 3)}
            </text>
          </g>
        );
      })}
      {showBand && range && (
        <>
          <rect x={left} y={yHigh} width={width - left - right} height={Math.max(0, yLow - yHigh)} fill="var(--brand-soft)" opacity="0.6" />
          <line x1={left} y1={yHigh} x2={width - right} y2={yHigh} stroke="var(--brand)" strokeWidth="0.8" strokeDasharray="4 4" opacity="0.55" />
          <line x1={left} y1={yLow} x2={width - right} y2={yLow} stroke="var(--brand)" strokeWidth="0.8" strokeDasharray="4 4" opacity="0.55" />
          <text x={width - right - 4} y={yHigh - 5} fontSize="9.5" fill="var(--muted)" textAnchor="end">{nav4(range.high)}</text>
          <text x={width - right - 4} y={yLow + 12} fontSize="9.5" fill="var(--muted)" textAnchor="end">{nav4(range.low)}</text>
        </>
      )}
      {showBand && grid?.levels.map((level, index) => (
        <line key={`level-${index}`} x1={left} y1={y(level)} x2={width - right} y2={y(level)} stroke="var(--line)" strokeWidth="0.5" strokeDasharray="2 4" />
      ))}
      <polyline points={points} fill="none" stroke="var(--brand)" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" />
      {view.holding.cost >= max && (
        <text x={width - right - 4} y={top + 8} fontSize="9" fill="var(--muted)" textAnchor="end">成本 {nav4(view.holding.cost)}（高于区间）</text>
      )}
      {view.holding.cost > min && view.holding.cost < max && (
        <>
          <line x1={left} y1={y(view.holding.cost)} x2={width - right} y2={y(view.holding.cost)} stroke="var(--muted)" strokeWidth="0.8" strokeDasharray="4 4" opacity="0.6" />
          <text x={width - right - 4} y={y(view.holding.cost) - 5} fontSize="9" fill="var(--muted)" textAnchor="end">成本 {nav4(view.holding.cost)}</text>
        </>
      )}
      <circle cx={x(data.length - 1)} cy={y(last.value)} r="3.2" fill="var(--brand)" />
      <circle cx={x(data.length - 1)} cy={y(last.value)} r="6" fill="none" stroke="var(--brand)" opacity="0.25" />
      <text x={x(data.length - 1) - 8} y={y(last.value) - 8} fontSize="10" fill="var(--brand)" textAnchor="end" fontWeight="500">{nav4(last.value)}</text>
      <text x={left} y={height - 6} fontSize="9" fill="var(--muted)">{data[0].day}</text>
      <text x={width - right} y={height - 6} fontSize="9" fill="var(--muted)" textAnchor="end">{last.day}</text>
      {!range?.valid && (
        <text x={left + 8} y={top + 16} fontSize="9.5" fill="var(--warn)">
          {range ? "未形成有效横盘区间，仅展示净值与成本" : "暂无区间数据"}
        </text>
      )}
    </svg>
  );
}

/** 持有 vs 现金：这只基金本身跑不跑得赢货币基金。 */
function DriftCard({ view }: { view: TView }) {
  const drift = view.drift;
  if (!drift) {
    return (
      <section className="t-card">
        <div className="t-card-head"><div><h3>持有 vs 现金</h3><p>净值历史不足 250 个交易日（约一年），不做年化</p></div></div>
      </section>
    );
  }
  const tone = drift.excess > 0.02 ? "good" : drift.excess > 0 ? "watch" : drift.excess > -0.02 ? "warn" : "bad";
  return (
    <section className="t-card">
      <div className="t-card-head">
        <div>
          <h3>持有 vs 现金</h3>
          <p>近 {drift.days} 个交易日（约 {drift.years.toFixed(1)} 年）实测</p>
        </div>
        <span className={`t-badge ${tone}`}>{drift.beatCash ? "持有占优" : "不如现金"}</span>
      </div>
      <div className="t-kv">
        <div><span>标的年化</span><b className={drift.cagr >= 0 ? "up" : "down"}>{signedPct(drift.cagr, 2)}</b></div>
        <div><span>现金基准</span><b>{signedPct(drift.cash, 2)}</b></div>
        <div><span>超额</span><b className={drift.excess >= 0 ? "up" : "down"}>{signedPct(drift.excess, 2)}</b></div>
        <div><span>回本所需涨幅</span><b className="down">{signedPct(view.holding.payback)}</b></div>
      </div>
      <p className="t-risk">
        {drift.beatCash
          ? "该基金长期跑赢现金。回测显示：正漂移资产上做T 会放弃趋势收益，实测年化反而更差。"
          : "该基金长期跑输现金。做T 只能小幅降低成本，无法改变净值方向；是否继续持有是比做T 更重要的问题。"}
      </p>
    </section>
  );
}

/** 加仓摊薄测算器：投入多少新钱，能把回本涨幅压到多少。 */
function AveragingPanel({ code, view }: { code: string; view: TView }) {
  const [input, setInput] = useState("100000");
  const [custom, setCustom] = useState<AveragingRow | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");

  const base = view.averaging[0];
  const run = useCallback(async (amount: number) => {
    if (!Number.isFinite(amount) || amount < 0) {
      setErr("请输入非负金额");
      return;
    }
    setBusy(true);
    setErr("");
    try {
      setCustom(await api.tAveraging(code, amount));
    } catch (reason) {
      setErr(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }, [code]);

  useEffect(() => {
    setCustom(null);
    setErr("");
  }, [code]);

  const shown = custom ?? view.averaging.find((row) => row.amount === 100000) ?? base;

  return (
    <section className="t-card t-averaging">
      <div className="t-card-head">
        <div>
          <h3>加仓摊薄测算</h3>
          <p>当前 {formatMoney(view.holding.shares)} 份 · 成本 {nav4(view.holding.cost)} · 净值 {nav4(view.nav)}</p>
        </div>
        <span className="t-badge warn">主工具</span>
      </div>

      <div className="t-avg-input">
        <label>
          <span>加仓金额（元）</span>
          <input
            value={input}
            inputMode="decimal"
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter") void run(num(input)); }}
          />
        </label>
        <button className="primary small" disabled={busy} onClick={() => void run(num(input))}>
          {busy ? "计算中…" : "测算"}
        </button>
        {[10000, 50000, 100000, 200000].map((amount) => (
          <button
            key={amount}
            className="ghost small"
            onClick={() => { setInput(String(amount)); void run(amount); }}
          >
            {amount >= 10000 ? `${amount / 10000} 万` : amount}
          </button>
        ))}
      </div>
      {err && <p className="t-error">{err}</p>}

      {shown && (
        <div className="t-avg-result">
          <div><span>新增份额</span><b>{formatMoney(shown.newShares)}</b></div>
          <div><span>摊薄后成本</span><b>{nav4(shown.cost)}</b></div>
          <div><span>回本需涨</span><b className="down">{signedPct(shown.payback)}</b></div>
          <div><span>门槛降幅</span><b className="up">{signedPct(shown.paybackDrop)}</b></div>
        </div>
      )}

      <div className="t-table-wrap">
        <table className="t-table">
          <thead>
            <tr><th>加仓额</th><th>新增份额</th><th>总份额</th><th>摊薄后成本</th><th>回本需涨</th><th>门槛降幅</th></tr>
          </thead>
          <tbody>
            {view.averaging.map((row) => (
              <tr key={row.amount} className={shown && row.amount === shown.amount ? "active" : ""}>
                <td>{yuan(row.amount)}</td>
                <td>{formatMoney(row.newShares)}</td>
                <td>{formatMoney(row.totalShares)}</td>
                <td>{nav4(row.cost)}</td>
                <td className="down">{signedPct(row.payback)}</td>
                <td className={row.paybackDrop < 0 ? "up" : "muted"}>{signedPct(row.paybackDrop)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="t-foot-note">
        摊薄只降低回本门槛，不改变净值方向；净值继续下跌时，加仓会放大亏损。这是唯一量级足以改变解套条件的工具，做T 不是。
      </p>
    </section>
  );
}

function ScoreBars({ score }: { score: TView["score"] }) {
  const rows: [string, number][] = [
    ["日均波动", score.b1],
    ["价差覆盖", score.b2],
    ["漂移方向", score.b3],
    ["费用与资源", score.b4]
  ];
  return (
    <div className="t-bars">
      {rows.map(([label, value]) => (
        <div className="t-bar" key={label}>
          <span>{label}</span>
          <div className="t-track"><i className={value < 40 ? "low" : ""} style={{ width: `${Math.max(value, 1)}%` }} /></div>
          <b>{Math.round(value)}</b>
        </div>
      ))}
    </div>
  );
}

export default function DTab({ code, row }: Props) {
  const [view, setView] = useState<TView | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [editing, setEditing] = useState(false);
  const [planDraft, setPlanDraft] = useState<PlanDraft | null>(null);
  const [tradeDraft, setTradeDraft] = useState<TradeDraft | null>(null);
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const next = await api.tView(code);
      setView(next);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setLoading(false);
    }
  }, [code]);

  useEffect(() => {
    setView(null);
    setEditing(false);
    setTradeDraft(null);
    void load();
  }, [code, load]);

  useEffect(() => {
    if (!view) return;
    const plan = view.plan;
    setPlanDraft({
      shares: String(plan?.baseShares ?? row?.shares ?? ""),
      cost: String(plan?.baseCost ?? row?.cost ?? ""),
      cash: String(plan?.cashInitial ?? ""),
      low: plan?.rangeLow != null ? String(plan.rangeLow) : view.range?.valid ? String(view.range.low) : "",
      high: plan?.rangeHigh != null ? String(plan.rangeHigh) : view.range?.valid ? String(view.range.high) : "",
      source: plan?.rangeSource ?? "auto",
      grid: String(plan?.gridCount ?? 4),
      unit: String(Math.round((plan?.unitRatio ?? 0.1) * 100)),
      maxPosition: String(Math.round((plan?.maxPositionRatio ?? 0.3) * 100)),
      freeRatio: String(Math.round((plan?.freeSellableRatio ?? 1) * 100)),
      minSpread: String(((plan?.minSpread ?? 0.015) * 100).toFixed(2))
    });
  }, [view, row?.shares, row?.cost]);

  const savePlan = async () => {
    if (!planDraft) return;
    setSaving(true);
    setError("");
    try {
      const plan: TPlan = {
        fundCode: code,
        enabled: true,
        baseShares: num(planDraft.shares),
        baseCost: num(planDraft.cost),
        baseNav: view?.plan?.baseNav ?? 0,
        cashInitial: num(planDraft.cash),
        cashEntries: view?.plan?.cashEntries ?? [],
        rangeLow: planDraft.source === "manual" && planDraft.low ? num(planDraft.low) : null,
        rangeHigh: planDraft.source === "manual" && planDraft.high ? num(planDraft.high) : null,
        rangeSource: planDraft.source,
        gridCount: Number(planDraft.grid),
        unitRatio: num(planDraft.unit) / 100,
        maxPositionRatio: num(planDraft.maxPosition) / 100,
        minSpread: num(planDraft.minSpread) / 100,
        freeSellableRatio: num(planDraft.freeRatio) / 100,
        updatedAt: ""
      };
      const next = await api.tSavePlan(code, plan);
      setView(next);
      setEditing(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setSaving(false);
    }
  };

  const submitTrade = async () => {
    if (!tradeDraft) return;
    const shares = num(tradeDraft.shares);
    const nav = num(tradeDraft.nav);
    const amount = num(tradeDraft.amount) || shares * nav;
    if (shares <= 0 || amount <= 0) {
      setError("份额与金额必须大于 0");
      return;
    }
    setSaving(true);
    setError("");
    try {
      const trade: TTrade = {
        id: "",
        fundCode: code,
        direction: tradeDraft.direction,
        intent: tradeDraft.intent,
        tradeDate: tradeDraft.date || todayText(),
        navDate: tradeDraft.date || todayText(),
        shares,
        amount,
        nav,
        fee: num(tradeDraft.fee),
        pairId: "",
        legRole: "",
        status: "confirmed",
        note: tradeDraft.note,
        createdAt: ""
      };
      const next = await api.tAddTrade(trade);
      setView(next);
      setTradeDraft(null);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setSaving(false);
    }
  };

  const removeTrade = async (id: string) => {
    if (!window.confirm("删除这条记录？成本与统计会同步重算。")) return;
    try {
      setView(await api.tDeleteTrade(id));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  };

  const openAdviceTrade = () => {
    if (!view) return;
    const action = view.advice.action;
    const direction: "buy" | "sell" = action === "sell" ? "sell" : "buy";
    setTradeDraft({
      date: todayText(),
      direction,
      intent: "t_leg",
      shares: view.advice.shares > 0 ? view.advice.shares.toFixed(2) : "",
      nav: view.advice.triggerNav > 0 ? view.advice.triggerNav.toFixed(4) : nav4(view.nav),
      amount: view.advice.amount > 0 ? view.advice.amount.toFixed(2) : "",
      fee: "0",
      note: view.advice.title
    });
  };

  if (loading && !view) return <section className="t-page"><div className="t-loading">正在计算成本与持仓状态…</div></section>;
  if (!view) return <section className="t-page"><div className="t-error">{error || "无法加载数据"}</div></section>;

  const plan = view.plan;
  const range = view.range;
  const verdict = view.score.verdict;
  const adviceAction = view.advice.action;
  const maxRatio = plan?.maxPositionRatio ?? 0.3;
  const effectiveMax = verdict === "适合" ? maxRatio : verdict === "谨慎" ? Math.min(maxRatio, 0.15) : 0;
  const sideLabel = adviceAction === "sell" ? "卖出" : adviceAction === "buy" ? "买入" : adviceAction === "buyback" ? "回补" : "下一笔";

  return (
    <section className="t-page">
      {error && <p className="t-error">{error}</p>}

      {editing && planDraft && (
        <section className="t-card t-setup">
          <div className="t-card-head">
            <div>
              <h3>{plan ? "调整做T参数" : "建立做T计划"}</h3>
              <p>额度可追加；追加只提高可用余额，不自动提高 T 仓上限</p>
            </div>
            <button className="ghost small" onClick={() => setEditing(false)}>取消</button>
          </div>
          <div className="t-form-grid">
            <label><span>持有份额</span><input value={planDraft.shares} onChange={(e) => setPlanDraft({ ...planDraft, shares: e.target.value })} /></label>
            <label><span>每份成本</span><input value={planDraft.cost} onChange={(e) => setPlanDraft({ ...planDraft, cost: e.target.value })} /></label>
            <label><span>初始额度（元）</span><input value={planDraft.cash} onChange={(e) => setPlanDraft({ ...planDraft, cash: e.target.value })} /></label>
            <label><span>区间下沿</span><input value={planDraft.low} onChange={(e) => setPlanDraft({ ...planDraft, low: e.target.value, source: "manual" })} /></label>
            <label><span>区间上沿</span><input value={planDraft.high} onChange={(e) => setPlanDraft({ ...planDraft, high: e.target.value, source: "manual" })} /></label>
            <label><span>网格档数</span>
              <select value={planDraft.grid} onChange={(e) => setPlanDraft({ ...planDraft, grid: e.target.value })}>
                {[3, 4, 5, 6].map((value) => <option key={value} value={value}>{value} 档</option>)}
              </select>
            </label>
            <label><span>单次比例（%）</span><input value={planDraft.unit} onChange={(e) => setPlanDraft({ ...planDraft, unit: e.target.value })} /></label>
            <label><span>T 仓上限（%）</span><input value={planDraft.maxPosition} onChange={(e) => setPlanDraft({ ...planDraft, maxPosition: e.target.value })} /></label>
            <label><span>满 30 天比例（%）</span><input value={planDraft.freeRatio} onChange={(e) => setPlanDraft({ ...planDraft, freeRatio: e.target.value })} /></label>
            <label><span>最小价差（%）</span><input value={planDraft.minSpread} onChange={(e) => setPlanDraft({ ...planDraft, minSpread: e.target.value })} /></label>
          </div>
          <div className="t-setup-foot">
            <div className="t-hint">
              {range
                ? <>自动识别：{nav4(range.low)} – {nav4(range.high)}，振幅 {pct(range.amplitude)}，斜率 {range.slopePct.toFixed(3)}%/日{range.valid ? "" : "（未通过）"}</>
                : "暂无区间数据，可手动填写上下沿"}
            </div>
            <div className="t-actions">
              {range?.valid && (
                <button className="ghost small" onClick={() => setPlanDraft({ ...planDraft, low: String(range.low), high: String(range.high), source: "manual" })}>
                  使用自动识别
                </button>
              )}
              <button className="primary small" disabled={saving} onClick={() => void savePlan()}>{saving ? "保存中…" : "保存计划"}</button>
            </div>
          </div>
        </section>
      )}

      {!editing && (
        <>
          <div className="t-grid-top">
            <DriftCard view={view} />
            <AveragingPanel code={code} view={view} />
          </div>

          <section className="t-summary">
            <div>
              <div className="t-verdict">
                <span className={`t-badge ${verdictClass(verdict)}`}>{verdict}</span>
                <strong className="t-score">{Math.round(view.score.total)}</strong>
                <span className="t-score-unit">/100</span>
              </div>
              <p className="t-verdict-line">
                做T 辅助：{verdict === "适合" ? "波动与漂移条件均满足" : verdict === "谨慎" ? "可做，但只用小仓位" : verdict === "观察" ? "仅观察，不建议投入真金" : "当前不满足做T条件"}
              </p>
              <div className="t-mini">
                <div><span>日均波动</span><b>{pct(view.score.atr, 2)}</b></div>
                <div><span>价差覆盖</span><b>{view.score.coverage.toFixed(2)} 倍</b></div>
                <div><span>T 仓上限</span><b>{pct(effectiveMax, 0)}</b></div>
                <div><span>可用余额</span><b>{yuan(view.cash.balance)}</b></div>
              </div>
            </div>
            <ScoreBars score={view.score} />
            <div className="t-veto">
              {view.score.veto.length ? (
                <>
                  <span>否决项</span>
                  {view.score.veto.slice(0, 3).map((item) => <span className="t-chip risk" key={item}>{item}</span>)}
                </>
              ) : (
                <>
                  <span>通过</span>
                  <span className="t-chip">日均波动 {pct(view.score.atr, 2)}</span>
                  <span className="t-chip">覆盖 {view.score.coverage.toFixed(2)} 倍</span>
                  <span className="t-chip">无否决项</span>
                </>
              )}
              <button className="ghost small t-edit" onClick={() => setEditing(true)}>调整参数</button>
            </div>
          </section>

          <div className="t-grid-main">
            <section className="t-card">
              <div className="t-card-head">
                <div><h3>净值走势与网格</h3><p>{view.history.length} 个交易日 · 最新 {view.navDay}</p></div>
                <div className="t-legend"><span><i className="nav" />净值</span>{range?.valid && <span><i className="range" />区间</span>}</div>
              </div>
              <Chart view={view} />
            </section>

            <section className="t-card">
              <div className="t-card-head">
                <div><h3>今日做T建议</h3><p>{view.advice.date} 14:30 · 有效期至 15:00</p></div>
                <span className={`t-badge ${adviceAction === "sell" ? "bad" : adviceAction === "buy" || adviceAction === "buyback" ? "good" : "warn"}`}>
                  {actionLabel[adviceAction] ?? adviceAction}
                </span>
              </div>
              <div className="t-action">{view.advice.title}</div>
              <p className="t-sub">{view.advice.sub}</p>
              {["pause", "setup"].includes(adviceAction) ? (
                <div className="t-kv">
                  <div><span>参考净值</span><b>{nav4(view.nav)}</b></div>
                  <div><span>区间</span><b>{range?.valid ? `${nav4(range.low)}–${nav4(range.high)}` : "未识别"}</b></div>
                  <div><span>结论</span><b>{verdict}</b></div>
                  <div><span>回本所需涨幅</span><b className="down">{signedPct(view.holding.payback)}</b></div>
                </div>
              ) : (
                <div className="t-kv">
                  <div><span>参考净值</span><b>{nav4(view.nav)}</b></div>
                  <div><span>触发价</span><b>{nav4(view.advice.triggerNav)}</b></div>
                  <div><span>{sideLabel}份额</span><b>{view.advice.shares > 0 ? formatMoney(view.advice.shares) : "—"}</b></div>
                  <div><span>{sideLabel}金额</span><b>{yuan(view.advice.amount)}</b></div>
                  <div><span>{adviceAction === "buy" ? "反弹目标" : adviceAction === "sell" ? "回补目标" : "目标价"}</span><b>{nav4(view.advice.targetNav)} · {yuan(view.advice.targetAmount)}</b></div>
                  <div><span>预计价差收益</span><b className="up">{view.advice.expectedProfit > 0 ? "+" : ""}{yuan(view.advice.expectedProfit)}</b></div>
                </div>
              )}
              <ul className="t-reasons">
                {view.advice.reasons.map((reason) => <li key={reason}>{reason}</li>)}
              </ul>
              {view.advice.basis.length > 0 && (
                <div className="t-explain">
                  <b>计算依据</b>
                  <ul>{view.advice.basis.map((item) => <li key={item}>{item}</li>)}</ul>
                </div>
              )}
              {view.advice.conditions.length > 0 && (
                <div className="t-explain">
                  <b>适用条件</b>
                  <ul>{view.advice.conditions.map((item) => <li key={item}>{item}</li>)}</ul>
                </div>
              )}
              <p className="t-risk">{view.advice.risk}</p>
              <div className="t-actions">
                <button className="primary small" onClick={openAdviceTrade} disabled={!["sell", "buy", "buyback"].includes(adviceAction)}>按建议记录</button>
                <button className="ghost small" onClick={() => { setTradeDraft(emptyTrade(view.nav)); }}>手动记一笔</button>
              </div>
            </section>
          </div>

          {view.levels.length > 0 && (
            <section className="t-card">
              <div className="t-card-head">
                <div><h3>档位计划</h3><p>按当前持仓与单次比例测算；价格为触发值，成交以当日确认净值为准</p></div>
                <div className="t-legend"><span>共 {view.levels.length} 档 · 高亮为贴近现价</span></div>
              </div>
              <div className="t-table-wrap">
                <table className="t-table t-levels">
                  <thead><tr><th>方向</th><th>触发净值</th><th>距现价</th><th>份额</th><th>金额</th><th>目标价</th><th>预计价差收益</th></tr></thead>
                  <tbody>
                    {view.levels.map((level) => (
                      <tr key={`${level.side}-${level.index}`} className={level.active ? "active" : ""}>
                        <td><span className={`t-tag ${level.side}`}>{level.side === "sell" ? "卖出" : "买入"}</span></td>
                        <td>{nav4(level.nav)}</td>
                        <td className={level.distance >= 0 ? "up" : "down"}>{signedPct(level.distance)}</td>
                        <td>{formatMoney(level.shares)}</td>
                        <td>{yuan(level.amount)}</td>
                        <td>{nav4(level.targetNav)}</td>
                        <td className="up">{level.profit > 0 ? "+" : ""}{yuan(level.profit)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>
          )}

          <div className="t-grid-bottom">
            <section className="t-card">
              <div className="t-card-head">
                <div><h3>交易记录</h3><p>{view.stats.rounds} 轮完成 · {view.stats.openLegs} 条待回补</p></div>
                <button className="ghost small" onClick={() => setTradeDraft(emptyTrade(view.nav))}>+ 记录</button>
              </div>
              {tradeDraft && (
                <div className="t-trade-form">
                  <div className="t-form-grid">
                    <label><span>日期</span><input type="date" value={tradeDraft.date} onChange={(e) => setTradeDraft({ ...tradeDraft, date: e.target.value })} /></label>
                    <label><span>方向</span>
                      <select value={tradeDraft.direction} onChange={(e) => setTradeDraft({ ...tradeDraft, direction: e.target.value as "buy" | "sell" })}>
                        <option value="sell">卖出</option><option value="buy">买入</option>
                      </select>
                    </label>
                    <label><span>用途</span>
                      <select value={tradeDraft.intent} onChange={(e) => setTradeDraft({ ...tradeDraft, intent: e.target.value as "t_leg" | "add_on" })}>
                        <option value="t_leg">做T（计划回补）</option><option value="add_on">加仓（不参与做T收益）</option>
                      </select>
                    </label>
                    <label><span>份额</span><input value={tradeDraft.shares} onChange={(e) => setTradeDraft({ ...tradeDraft, shares: e.target.value })} /></label>
                    <label><span>成交净值</span><input value={tradeDraft.nav} onChange={(e) => setTradeDraft({ ...tradeDraft, nav: e.target.value })} /></label>
                    <label><span>金额（元）</span><input value={tradeDraft.amount} placeholder="留空按份额×净值" onChange={(e) => setTradeDraft({ ...tradeDraft, amount: e.target.value })} /></label>
                    <label><span>费用（元）</span><input value={tradeDraft.fee} onChange={(e) => setTradeDraft({ ...tradeDraft, fee: e.target.value })} /></label>
                    <label><span>备注</span><input value={tradeDraft.note} onChange={(e) => setTradeDraft({ ...tradeDraft, note: e.target.value })} /></label>
                  </div>
                  <div className="t-actions">
                    <button className="primary small" disabled={saving} onClick={() => void submitTrade()}>{saving ? "保存中…" : "保存记录"}</button>
                    <button className="ghost small" onClick={() => setTradeDraft(null)}>取消</button>
                  </div>
                </div>
              )}
              {view.trades.length === 0 ? (
                <div className="t-empty">还没有记录。加仓请选「加仓」用途，摊薄效果会体现在上方测算里。</div>
              ) : (
                <div className="t-table-wrap">
                  <table className="t-table">
                    <thead><tr><th>日期</th><th>方向</th><th>份额</th><th>净值</th><th>金额</th><th>费用</th><th>配对</th><th>备注</th><th /></tr></thead>
                    <tbody>
                      {view.trades.slice().reverse().map((trade) => (
                        <tr key={trade.id}>
                          <td>{trade.tradeDate}</td>
                          <td><span className={`t-tag ${trade.direction}`}>{trade.direction === "sell" ? "卖出" : "买入"}</span></td>
                          <td>{formatMoney(trade.shares)}</td>
                          <td>{nav4(trade.nav)}</td>
                          <td>{formatMoney(trade.amount)}</td>
                          <td>{formatMoney(trade.fee)}</td>
                          <td>{trade.pairId || "—"}{trade.legRole === "close" ? " 平" : trade.legRole === "open" ? " 开" : ""}</td>
                          <td className={trade.intent === "add_on" ? "muted" : ""}>{trade.intent === "add_on" ? "加仓" : trade.note || "—"}</td>
                          <td><button className="t-del" onClick={() => void removeTrade(trade.id)}>删</button></td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </section>

            <section className="t-card">
              <div className="t-card-head"><div><h3>成本与做T统计</h3><p>做T 收益与加仓摊薄分开计</p></div></div>
              <div className="t-stats">
                <div className="t-stat"><span>当前浮亏</span><b className="down">−{yuan(view.stats.lossAmount)}</b></div>
                <div className="t-stat"><span>累计做T净收益</span><b className={view.stats.net >= 0 ? "up" : "down"}>{view.stats.net >= 0 ? "+" : "−"}{yuan(Math.abs(view.stats.net), 2)}</b></div>
                <div className="t-stat"><span>完成轮次</span><b>{view.stats.rounds}<em>待回补 {view.stats.openLegs}</em></b></div>
                <div className="t-stat"><span>持仓成本</span><b>{nav4(view.stats.cost)}{Math.abs(view.stats.cost - view.stats.costBefore) > 0.00005 && <em>原 {nav4(view.stats.costBefore)}</em>}</b></div>
                <div className="t-stat"><span>回本所需涨幅</span><b className="down">{signedPct(view.stats.payback)}{Math.abs(view.stats.payback - view.stats.paybackBefore) > 0.00005 && <em>原 {signedPct(view.stats.paybackBefore)}</em>}</b></div>
                <div className="t-stat"><span>累计费用</span><b>{yuan(view.stats.fees, 2)}</b></div>
                <div className="t-stat"><span>累计买入</span><b>{yuan(view.cash.used)}</b></div>
                <div className="t-stat"><span>单轮均价差收益</span><b>{view.stats.avgRoundProfit > 0 ? yuan(view.stats.avgRoundProfit, 2) : "—"}</b></div>
              </div>
              <p className="t-foot-note">
                回测结论（16 只持仓、3.5–14 年全历史）：场外基金做T 的择时贡献在 ±0.2pp 以内，接近零和；它主要降低波动与仓位，不提高收益。做T 不能解套。
              </p>
            </section>
          </div>

          <p className="t-disclaimer">本工具只做记录、计算与规则提示，不构成投资建议，不代下单。赎回费：&lt;7 天 1.5%，7–30 天 0.1%，≥30 天 0。</p>
        </>
      )}
    </section>
  );
}
