import { useEffect, useRef, useState } from "react";
import Modal from "./Modal";
import {
  api,
  formatError,
  type FundRow,
  type TemperatureCard,
  type TemperatureReading,
  type TemperatureVideoCard
} from "./api";

type FundIdentity = Pick<FundRow, "code" | "name">;
type CardEntry = TemperatureCard | { error: string };
type ExportMode = "cover" | "video";

const WIDTH = 1080;
const HEIGHT = 1920;
const DEFAULT_PAGE_SECONDS = 5;
const MIN_PAGE_SECONDS = 1;
const MAX_PAGE_SECONDS = 60;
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
    `${fund.name}，净值日 ${navDay}。`,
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

function entryStatus(entry?: CardEntry) {
  if (!entry) return "读取中…";
  if ("error" in entry) return "暂不可用";
  if (!entry.reading) return entry.message ?? "暂无温度";
  if (entry.reading.navDay < entry.expectedDay) {
    return `${entry.reading.temperature}° · ${entry.reading.navDay}（待 ${entry.expectedDay.slice(5)}）`;
  }
  return `${entry.reading.temperature}° · ${entry.reading.navDay}`;
}

function dayRange(days: string[]) {
  const unique = Array.from(new Set(days)).sort();
  return unique.length === 0
    ? ""
    : unique.length === 1
      ? unique[0]
      : `${unique[0]} 至 ${unique[unique.length - 1]}`;
}

function normalizePageSeconds(value: string) {
  const parsed = Number.parseInt(value, 10);
  return Number.isFinite(parsed)
    ? Math.min(MAX_PAGE_SECONDS, Math.max(MIN_PAGE_SECONDS, parsed))
    : DEFAULT_PAGE_SECONDS;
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
  const [pageSecondsInput, setPageSecondsInput] = useState(String(DEFAULT_PAGE_SECONDS));
  const [checkedCodes, setCheckedCodes] = useState<Set<string>>(
    () => new Set(batch ? funds.map(({ code }) => code) : initialCode ? [initialCode] : [])
  );
  const [entries, setEntries] = useState<Record<string, CardEntry>>({});
  const [loading, setLoading] = useState(true);
  const [revision, setRevision] = useState(0);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [exportedFolder, setExportedFolder] = useState("");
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
  const exportable = funds.flatMap((item) => {
    const card = entries[item.code];
    return card && "reading" in card && card.reading
      ? [{ fund: item, reading: card.reading }] : [];
  });
  const exportTargets = exportable.filter(({ fund }) => checkedCodes.has(fund.code));
  const daySummary = dayRange(exportTargets.map(({ reading }) => reading.navDay));
  const pageSeconds = normalizePageSeconds(pageSecondsInput);

  useEffect(() => {
    if (canvas.current && fund && reading) paint(canvas.current, fund, reading);
  }, [fund, reading]);

  const exportAssets = async (mode: ExportMode) => {
    if (exporting.current) return;
    const targets = batch
      ? exportTargets
      : fund && reading
        ? [{ fund, reading }]
        : [];
    if (!targets.length) return;
    exporting.current = true;
    setBusy(true);
    setStatus("");
    setExportedFolder("");
    try {
      const parent = await api.chooseTemperatureFolder();
      if (!parent) return;
      const folder = await api.createTemperatureExportFolder(parent);
      const failures: string[] = [];
      if (mode === "video" && batch) {
        const cards: TemperatureVideoCard[] = [];
        for (const [index, target] of targets.entries()) {
          const { fund, reading } = target;
          const cover = imageData(fund, reading);
          setStatus(`正在保存封面 ${index + 1}/${targets.length}：${fund.name}…`);
          try {
            await api.writeTemperatureAssets(folder, {
              code: fund.code,
              name: fund.name,
              day: reading.navDay,
              cover,
              video: false,
              secondsPerScene: pageSeconds
            });
            cards.push({ code: fund.code, name: fund.name, day: reading.navDay, cover });
          } catch (error) {
            failures.push(`${fund.name}：${formatError(error)}`);
          }
        }
        if (!cards.length) {
          setStatus(["导出失败", ...failures].join("\n"));
          return;
        }
        setExportedFolder(folder);
        setStatus(`正在合成 1 个视频（${cards.length} 只基金，共 ${cards.length * pageSeconds} 秒）…`);
        try {
          await api.writeTemperatureVideo(folder, cards, pageSeconds);
          setStatus([
            `已导出 ${cards.length} 张封面（净值日 ${dayRange(cards.map(({ day }) => day))}），并合成 1 个 ${cards.length * pageSeconds} 秒视频至 ${folder}`,
            ...failures
          ].join("\n"));
        } catch (error) {
          setStatus([
            `已导出 ${cards.length} 张封面，但视频合成失败：${formatError(error)}`,
            ...failures
          ].join("\n"));
        }
        return;
      }

      let succeeded = 0;
      const succeededDays: string[] = [];
      for (const [index, target] of targets.entries()) {
        const { fund, reading } = target;
        setStatus(mode === "cover"
          ? `正在保存封面 ${index + 1}/${targets.length}：${fund.name}…`
          : `正在生成视频 ${index + 1}/${targets.length}：${fund.name}…`);
        try {
          await api.writeTemperatureAssets(folder, {
            code: fund.code,
            name: fund.name,
            day: reading.navDay,
            cover: imageData(fund, reading),
            video: mode === "video",
            secondsPerScene: pageSeconds
          });
          succeeded += 1;
          succeededDays.push(reading.navDay);
        } catch (error) {
          failures.push(`${fund.name}：${formatError(error)}`);
        }
      }
      if (succeeded) setExportedFolder(folder);
      const result = mode === "cover"
        ? `已导出 ${succeeded} 只基金的封面（净值日 ${dayRange(succeededDays)}）`
        : `已导出 ${succeeded} 只基金的视频（净值日 ${dayRange(succeededDays)}，每页 ${pageSeconds} 秒）`;
      setStatus([
        succeeded
          ? `${result}至 ${folder}`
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

  const openExportedFolder = async () => {
    if (!exportedFolder) return;
    try {
      await api.openTemperatureFolder(exportedFolder);
    } catch (error) {
      setStatus((current) => [current, formatError(error)].filter(Boolean).join("\n"));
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
            <>
              <label className="temperature-field">
                预览基金
                <select className="select" value={selected} disabled={busy} onChange={(event) => setSelected(event.target.value)}>
                  {funds.map(({ code, name }) => <option key={code} value={code}>{name} · {code}</option>)}
                </select>
              </label>
              <div className="temperature-selection">
                <div className="temperature-selection-head">
                  <strong>导出基金</strong>
                  <span>已选 {exportTargets.length} 只{daySummary ? ` · 净值日 ${daySummary}` : ""}</span>
                </div>
                <div className="temperature-fund-list">
                  {funds.map(({ code, name }) => {
                    const item = entries[code];
                    const available = Boolean(item && "reading" in item && item.reading);
                    return (
                      <div key={code} className={`temperature-fund${code === selected ? " current" : ""}`}>
                        <input
                          id={`temperature-fund-${code}`}
                          type="checkbox"
                          checked={available && checkedCodes.has(code)}
                          disabled={loading || busy || !available}
                          onChange={(event) => {
                            const checked = event.target.checked;
                            setCheckedCodes((current) => {
                              const next = new Set(current);
                              if (checked) next.add(code);
                              else next.delete(code);
                              return next;
                            });
                          }}
                        />
                        <label htmlFor={`temperature-fund-${code}`}>
                          <strong>{name}</strong>
                          <span>{code}</span>
                          <em>{entryStatus(item)}</em>
                        </label>
                      </div>
                    );
                  })}
                </div>
                <div className="temperature-selection-actions">
                  <button type="button" className="link" disabled={loading || busy || !exportable.length}
                    onClick={() => setCheckedCodes(new Set(exportable.map(({ fund }) => fund.code)))}>全选</button>
                  <button type="button" className="link" disabled={loading || busy || !checkedCodes.size}
                    onClick={() => setCheckedCodes(new Set())}>清空</button>
                </div>
              </div>
            </>
          )}
          <div className="temperature-actions">
            <button className="ghost" disabled={loading || busy} onClick={() => {
              setStatus("");
              setRevision(revision + 1);
            }}>刷新净值</button>
            {batch && (
              <button className="primary" disabled={loading || busy || exportTargets.length === 0}
                onClick={() => void exportAssets("cover")}>批量导出封面（{exportTargets.length} 只）</button>
            )}
          </div>
          {batch && !loading && (
            <p className="temperature-meta">
              封面按各基金最新可得净值生成，本批净值日 {daySummary || "—"}，当天净值未发布时直接使用最近净值；
              下方「导出」会把勾选基金按列表顺序合成为一个视频，每只 {pageSeconds} 秒。
            </p>
          )}
          {reading && (
            <>
              <p className="temperature-meta">
                净值日 {reading.navDay} · 区间自 {reading.windowStart} · {reading.source}
              </p>
              {earlier && entry && "expectedDay" in entry && (
                <p className="temperature-warning">
                  当前按 {reading.navDay} 净值估值 · {entry.expectedDay} 净值尚未更新
                </p>
              )}
              {entry && "message" in entry && entry.message && <p className="temperature-warning">{entry.message}</p>}
              <label className="temperature-field">
                说明
                <textarea key={`${selected}-${reading.navDay}`} readOnly value={copy} rows={5} />
              </label>
            </>
          )}
          {(batch || reading) && (
            <>
              <div className="temperature-video-options">
                <label>
                  <span>每页显示</span>
                  <input
                    type="number"
                    min={MIN_PAGE_SECONDS}
                    max={MAX_PAGE_SECONDS}
                    step={1}
                    inputMode="numeric"
                    aria-label="每页显示时长（秒）"
                    value={pageSecondsInput}
                    disabled={busy}
                    onChange={(event) => {
                      const value = event.target.value;
                      if (/^\d{0,2}$/.test(value)) setPageSecondsInput(value);
                    }}
                    onBlur={() => setPageSecondsInput(String(pageSeconds))}
                  />
                  <span>秒</span>
                </label>
                <span className="temperature-meta">
                  {batch
                    ? `${exportTargets.length} 页，共 ${exportTargets.length * pageSeconds} 秒`
                    : `1 页，共 ${pageSeconds} 秒`}
                </span>
              </div>
              <div className="temperature-actions">
                <button className="primary"
                  disabled={loading || busy || (batch ? exportTargets.length === 0 : !reading)}
                  onClick={() => void exportAssets("video")}>导出</button>
                {batch && exportTargets.length > 0 && (
                  <span className="temperature-meta">
                    {exportTargets.length} 张封面 + 1 个 {exportTargets.length * pageSeconds} 秒合并视频
                  </span>
                )}
              </div>
            </>
          )}
          <details className="temperature-meta">
            <summary>温度与策略口径</summary>
            <p>按每日净值涨跌复利重建复权序列。对每只基金取最近 250 个有效净值日，区间最低点为 0°，最高点为 100°，四舍五入显示。</p>
            <p>0–29° 按计划定投，30–69° 常规观察，70–89° 减少定投，90–100° 暂停定投。分档用于个人定投记录。</p>
          </details>
          <div role="status" className="temperature-meta temperature-status">{status}</div>
          {exportedFolder && (
            <div className="temperature-actions">
              <button className="ghost" disabled={busy} onClick={() => void openExportedFolder()}>打开文件夹</button>
            </div>
          )}
        </div>
      </div>
    </Modal>
  );
}
