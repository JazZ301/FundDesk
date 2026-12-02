import { useEffect, useRef, useState } from "react";
import Modal from "./Modal";
import { api, formatError, type FundRow, type TemperatureCard, type TemperatureReading } from "./api";

type FundIdentity = Pick<FundRow, "code" | "name">;
type CardEntry = TemperatureCard | { error: string };
type ExportMode = "video" | "batch";

const WIDTH = 1080;
const HEIGHT = 1920;
const bands = [
  { start: 0, color: "#60e89a", label: "按计划定投" },
  { start: 30, color: "#ffd16d", label: "常规观察" },
  { start: 70, color: "#ff8178", label: "减少定投" },
  { start: 90, color: "#ff4c55", label: "暂停定投" }
];

function bandFor(value: number) {
  return bands.reduce((current, band) => band.start <= value ? band : current);
}

function percent(value: number) {
  const rounded = Math.round(value * 100) / 100;
  return `${rounded > 0 ? "+" : rounded < 0 ? "−" : ""}${Math.abs(rounded).toFixed(2)}%`;
}

function script(fund: FundIdentity, reading: TemperatureReading) {
  const { temperature, navDay, rate, fromHigh } = reading;
  const action = bandFor(temperature).label;
  const movement = rate === 0 ? "持平" : `${rate > 0 ? "上涨" : "下跌"} ${Math.abs(rate).toFixed(2)}%`;
  const high = fromHigh === 0 ? "位于近一年区间高点" : `距区间高点还有 ${Math.abs(fromHigh).toFixed(2)}%`;
  return [
    `${fund.name}（${fund.code}），净值日 ${navDay}。`,
    `本期定投温度 ${temperature} 度。按我的栏目规则，当前是「${action}」。`,
    `当日净值${movement}，${high}。`,
    `温度取近 250 个交易日复权净值区间的位置。数据来源：${reading.source}。仅作个人定投观察记录。`
  ].join("\n");
}

function paint(canvas: HTMLCanvasElement, fund: FundIdentity, reading: TemperatureReading) {
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const ctx = canvas.getContext("2d", { alpha: false });
  if (!ctx) throw new Error("无法绘制温度卡");
  const { temperature, navDay, rate, fromHigh, source } = reading;
  const band = bandFor(temperature);
  const x = 96;
  const right = 930;
  const chartWidth = right - x;
  const white = "#fff5df";
  const secondary = "#b7c5dc";
  const bg = ctx.createRadialGradient(500, 624, 0, 500, 624, 1300);
  bg.addColorStop(0, "#142747");
  bg.addColorStop(1, "#050c1d");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, WIDTH, HEIGHT);

  const text = (value: string, left: number, baseline: number, size: number, weight = 500, color = white, maxWidth = chartWidth) => {
    ctx.font = `${weight} ${size}px "PingFang SC", "Microsoft YaHei", sans-serif`;
    ctx.textBaseline = "alphabetic";
    ctx.fillStyle = color;
    ctx.fillText(value, left, baseline, maxWidth);
  };

  text(`净值日  ${navDay}`, x, 214, 40, 600, secondary);
  text("红利低波", x, 375, 122, 800);
  text("定投温度", x, 512, 122, 800);
  const characters = Array.from(fund.name);
  const split = characters.length > 22 ? Math.ceil(characters.length / 2) : characters.length;
  text(characters.slice(0, split).join(""), x, 609, 52, 700);
  const wrapped = split < characters.length;
  if (wrapped) text(characters.slice(split).join(""), x, 666, 52, 700);
  text(fund.code, x, wrapped ? 717 : 671, 36, 600, secondary);
  text(`${temperature}°`, x, 947, 206, 800, band.color, 485);
  text(band.label, 580, 919, 68, 750, band.color, 350);

  const marker = x + chartWidth * temperature / 100;
  ctx.beginPath();
  ctx.moveTo(marker - 17, 978);
  ctx.lineTo(marker + 17, 978);
  ctx.lineTo(marker, 1006);
  ctx.closePath();
  ctx.fillStyle = white;
  ctx.fill();

  bands.forEach(({ start, color }, index) => {
    const end = bands[index + 1]?.start ?? 100;
    ctx.fillStyle = color;
    ctx.fillRect(x + chartWidth * start / 100, 1015, chartWidth * (end - start) / 100, 32);
  });
  text("0°", x, 1095, 31, 600, secondary);
  text("100°", right - 68, 1095, 31, 600, secondary, 68);
  text("按计划投", x, 1150, 38, 700, bands[0].color, 200);
  text("观察", 470, 1150, 38, 700, bands[1].color, 160);
  text("减投或暂停", 719, 1150, 38, 700, bands[2].color, 211);

  text("净值涨跌", x, 1256, 41, 600, secondary, 360);
  text("距近一年区间高点", 501, 1256, 41, 600, secondary, 429);
  text(percent(rate), x, 1353, 83, 750, white, 388);
  text(percent(fromHigh), 501, 1353, 83, 750, white, 429);

  text("近 250 个交易日复权净值区间 · 个人策略记录", x, 1455, 33, 500, secondary);
  text(`数据来源  ${source}`, x, 1503, 33, 500, secondary);

}

function imageData(fund: FundIdentity, reading: TemperatureReading) {
  const canvas = document.createElement("canvas");
  paint(canvas, fund, reading);
  return canvas.toDataURL("image/png").split(",", 2)[1];
}

export default function TemperatureCardDialog({
  funds,
  initialCode,
  onClose
}: {
  funds: FundIdentity[];
  initialCode: string;
  onClose: () => void;
}) {
  const batch = !initialCode;
  const [selected, setSelected] = useState(initialCode || funds[0]?.code || "");
  const [entries, setEntries] = useState<Record<string, CardEntry>>({});
  const [loading, setLoading] = useState(true);
  const [revision, setRevision] = useState(0);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const exporting = useRef(false);
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    let active = true;
    const targets = batch ? funds : funds.filter((fund) => fund.code === initialCode);
    setLoading(true);
    setEntries({});
    void (async () => {
      for (let i = 0; active && i < targets.length; i += 4) {
        await Promise.all(targets.slice(i, i + 4).map(async ({ code }) => {
          const entry = await api.fundTemperature(code, revision > 0)
            .catch((error): CardEntry => ({ error: formatError(error) }));
          if (active) setEntries((previous) => ({ ...previous, [code]: entry }));
        }));
      }
      if (active) setLoading(false);
    })();
    return () => { active = false; };
  }, [batch, funds, initialCode, revision]);

  const fund = funds.find(({ code }) => code === selected);
  const entry = entries[selected];
  const reading = entry && "reading" in entry ? entry.reading : null;
  const earlier = Boolean(entry && "expectedDay" in entry && reading && reading.navDay < entry.expectedDay);
  const copy = fund && reading ? script(fund, reading) : "";
  const ready = funds.flatMap((item) => {
    const card = entries[item.code];
    return card && "reading" in card && card.reading && card.reading.navDay >= card.expectedDay
      ? [{ fund: item, reading: card.reading }] : [];
  });

  useEffect(() => {
    if (canvas.current && fund && reading) paint(canvas.current, fund, reading);
  }, [fund, reading]);

  const exportAssets = async (mode: ExportMode) => {
    if (exporting.current) return;
    const targets = mode === "batch" ? ready : fund && reading ? [{ fund, reading }] : [];
    if (!targets.length) return;
    exporting.current = true;
    setBusy(true);
    setStatus("");
    try {
      const folder = await api.chooseTemperatureFolder();
      if (!folder) return;
      const failures: string[] = [];
      let succeeded = 0;
      for (const target of targets) {
        const { fund, reading } = target;
        if (mode !== "video") setStatus(`正在保存 ${fund.name}…`);
        else setStatus("正在生成 15 秒视频…");
        try {
          await api.writeTemperatureAssets(folder, {
            code: fund.code,
            day: reading.navDay,
            cover: imageData(fund, reading),
            video: mode === "video"
          });
          succeeded += 1;
        } catch (error) {
          failures.push(`${fund.name}：${formatError(error)}`);
        }
      }
      setStatus([
        succeeded
          ? `已导出 ${succeeded} 只基金的${mode === "batch" ? "封面" : "视频"}至 ${folder}`
          : "导出失败",
        ...failures
      ].join("\n"));
    } catch (error) {
      setStatus(formatError(error));
    } finally {
      exporting.current = false;
      setBusy(false);
    }
  };

  return (
    <Modal title="红利低波定投温度卡" className="temperature-modal" onClose={() => {
      if (!exporting.current) onClose();
    }}>
      <div className="temperature-body">
        <div className="temperature-preview">
          {reading ? (
            <canvas ref={canvas} role="img" aria-label={`${fund?.name} ${reading.navDay}，${reading.temperature} 度，${bandFor(reading.temperature).label}`} />
          ) : (
            <div className="temperature-placeholder">
              {entry && "error" in entry ? entry.error
                : entry && "message" in entry ? entry.message
                : "正在获取历史净值…"}
            </div>
          )}
        </div>
        <div className="temperature-controls">
          {batch && (
            <label className="temperature-field">
              选择基金
              <select className="select" value={selected} disabled={busy} onChange={(event) => setSelected(event.target.value)}>
                {funds.map(({ code, name }) => <option key={code} value={code}>{name} · {code}</option>)}
              </select>
            </label>
          )}
          <div className="temperature-actions">
            <button className="ghost" disabled={loading || busy} onClick={() => {
              setStatus("");
              setRevision(revision + 1);
            }}>刷新净值</button>
            {batch && (
              <button className="primary" disabled={loading || busy || ready.length === 0}
                onClick={() => void exportAssets("batch")}>批量导出封面（{ready.length}/{funds.length}）</button>
            )}
          </div>
          {batch && !loading && ready.length < funds.length && <p className="temperature-meta">批量导出涵盖最新净值已到齐且温度可计算的基金。</p>}
          {reading && (
            <>
              <p className="temperature-meta">
                净值日 {reading.navDay} · 区间自 {reading.windowStart} · {reading.source}
              </p>
              {earlier && entry && "expectedDay" in entry && (
                <p className="temperature-warning">等待 {entry.expectedDay} 净值 · 当前预览为 {reading.navDay}</p>
              )}
              {entry && "message" in entry && entry.message && <p className="temperature-warning">{entry.message}</p>}
              <label className="temperature-field">
                说明
                <textarea key={`${selected}-${reading.navDay}`} readOnly value={copy} rows={5} />
              </label>
              <div className="temperature-actions">
                <button className="primary" disabled={busy} onClick={() => void exportAssets("video")}>导出</button>
              </div>
            </>
          )}
          <details className="temperature-meta">
            <summary>温度与策略口径</summary>
            <p>按每日净值涨跌复利重建复权序列。对每只基金取最近 250 个有效净值日，区间最低点为 0°，最高点为 100°，四舍五入显示。</p>
            <p>0–29° 按计划定投，30–69° 常规观察，70–89° 减少定投，90–100° 暂停定投。分档用于个人定投记录。</p>
          </details>
          <div role="status" className="temperature-meta temperature-status">{status}</div>
        </div>
      </div>
    </Modal>
  );
}
