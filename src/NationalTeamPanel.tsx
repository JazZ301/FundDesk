import { useEffect, useRef, useState } from "react";
import { api, formatError, formatFetchTime, formatSigned, NationalTeam } from "./api";
import { SignedBarChart } from "./chart";

function formatYi(value?: number | null, digits = 2): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return formatSigned(value / 100_000_000, digits);
}

function formatSharesWan(value?: number | null): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return (value / 10_000).toFixed(2);
}

function formatSignedWan(value?: number | null): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return formatSigned(value / 10_000, 2);
}

function tone(value?: number | null): string {
  if (value == null || !Number.isFinite(value) || value === 0) return "flat";
  return value > 0 ? "up" : "down";
}

/**
 * 行情中心「国家队」页签：用公开的 ETF 每日份额 × 单位净值估算汇金重仓宽基 ETF 净申购，
 * 展示最新交易日与近 60 个交易日趋势、23 只样本明细。
 */
export default function NationalTeamPanel({ refreshKey }: { refreshKey: number }) {
  const [data, setData] = useState<NationalTeam | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");
  const [receivedAt, setReceivedAt] = useState("");
  const requestId = useRef(0);

  const load = (force: boolean) => {
    const id = ++requestId.current;
    if (force) setRefreshing(true);
    else setLoading(true);
    setError("");
    api
      .nationalTeam(force)
      .then((value) => {
        if (id !== requestId.current) return;
        setData(value);
        setReceivedAt(formatFetchTime());
      })
      .catch((reason) => {
        if (id === requestId.current) setError(formatError(reason));
      })
      .finally(() => {
        if (id !== requestId.current) return;
        setLoading(false);
        setRefreshing(false);
      });
  };

  useEffect(() => {
    load(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refreshKey]);

  const trend = data?.trend ?? [];
  const latest = data?.latest ?? null;
  const sampleCount = data?.sampleCount ?? 0;
  const labels = trend.map((item) => item.day.slice(5));
  const values = trend.map((item) => item.netInflow / 100_000_000);
  const tips = trend.map(
    (item) => `样本 ${item.fundCount}/${sampleCount}${item.complete ? "" : " · 未满样本"}`
  );
  const busy = loading || refreshing;

  return (
    <section className="panel market-overview-panel national-team-panel" aria-label="国家队 ETF 净申购估算">
      <div className="national-team-head">
        <h3 className="market-strip-title">国家队 ETF</h3>
        <span className="national-team-badge" title="按公开份额与净值估算，不代表国家队实际买卖金额">
          估算值
        </span>
        <div className="national-team-totals">
          <span className="national-team-total">
            <i>最新交易日{latest ? ` ${latest.day.slice(5)}` : ""}</i>
            <strong className={tone(latest?.netInflow)}>{formatYi(latest?.netInflow)}</strong>
            <em>亿元</em>
          </span>
          <span className="national-team-total small">
            <i>近5日</i>
            <b className={tone(data?.fiveDay)}>{formatYi(data?.fiveDay)}</b>
          </span>
          <span className="national-team-total small">
            <i>近20日</i>
            <b className={tone(data?.twentyDay)}>{formatYi(data?.twentyDay)}</b>
          </span>
          <span className="national-team-total small">
            <i>近60日</i>
            <b className={tone(data?.sixtyDay)}>{formatYi(data?.sixtyDay)}</b>
          </span>
        </div>
        <div className="market-strip-meta">
          {data && (
            <span>
              {error ? "刷新失败 · 显示上次数据，获取于" : "获取于"} {receivedAt}
              {data.asOf ? ` · 数据日 ${data.asOf}` : ""}
              {` · 样本 ${data.coveredCount}/${data.sampleCount}`}
            </span>
          )}
          <button className="ghost small" disabled={busy} onClick={() => load(true)}>
            {refreshing ? "刷新中…" : "⟳ 刷新"}
          </button>
        </div>
      </div>

      {error && <div className="banner error">{error}</div>}
      {data?.errors.map((message) => (
        <div className="banner soft-warning" key={message} title={formatError(message)}>
          {formatError(message)}
        </div>
      ))}
      {data?.pending && (
        <p className="national-team-hint">
          最新交易日的份额或净值尚未发布，暂时展示 {data.asOf ?? "上一交易日"} 的估算。
        </p>
      )}
      {data && latest && !data.complete && (
        <p className="national-team-hint">
          当日参与汇总 {data.coveredCount}/{data.sampleCount} 只样本：深市 8 只 ETF 自接入日起逐日留存份额，此前历史仅含沪市样本。
        </p>
      )}

      {loading && !data ? (
        <div className="national-team-loading">
          正在加载汇金重仓宽基 ETF 的份额与净值…首次加载需要回溯 60 个交易日（约 10 秒）。
        </div>
      ) : !data || !latest ? (
        <div className="empty">
          {busy ? "正在获取国家队 ETF 数据…" : "暂无国家队 ETF 份额数据，请稍后重试。"}
        </div>
      ) : (
        <>
          <div className="national-team-caption">
            <span>
              每日净申购估算（亿元）· 近 {trend.length} 个交易日 · 正值为净申购、负值为净赎回
            </span>
            <span>{data.sources.join(" · ")}</span>
          </div>
          <SignedBarChart
            labels={labels}
            values={values}
            tips={tips}
            height={260}
            valueLabel="净申购估算(亿)"
            emptyText="暂无历史趋势"
          />
          <div className="national-team-table-wrap">
            <table className="national-team-table">
              <thead>
                <tr>
                  <th>样本 ETF</th>
                  <th>市场</th>
                  <th className="num">最新份额(亿份)</th>
                  <th className="num">较前日(亿份)</th>
                  <th className="num">单位净值</th>
                  <th className="num">当日估算(亿)</th>
                  <th className="num">近5日(亿)</th>
                  <th className="num">近20日(亿)</th>
                </tr>
              </thead>
              <tbody>
                {data.funds.map((fund) => (
                  <tr key={fund.code}>
                    <td>
                      <b>{fund.name}</b>
                      <small>{fund.code} · {fund.index}</small>
                    </td>
                    <td>{fund.exchange === "sz" ? "深市" : "沪市"}</td>
                    <td className="num">{formatSharesWan(fund.shares)}</td>
                    <td className={`num ${tone(fund.shareDelta)}`}>{formatSignedWan(fund.shareDelta)}</td>
                    <td className="num">{fund.nav != null ? fund.nav.toFixed(4) : "—"}</td>
                    <td className={`num ${tone(fund.netInflow)}`}>{formatYi(fund.netInflow)}</td>
                    <td className={`num ${tone(fund.fiveDay)}`}>{formatYi(fund.fiveDay)}</td>
                    <td className={`num ${tone(fund.twentyDay)}`}>{formatYi(fund.twentyDay)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <div className="national-team-note">
            {data.notes.map((note) => (
              <p key={note}>{note}</p>
            ))}
          </div>
        </>
      )}
    </section>
  );
}