import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, StockHistory, StockHistoryRange } from "./api";
import { LineChart } from "./chart";

const periods = [
  [1, "近1月"], [3, "近3月"], [6, "近6月"], [12, "近1年"],
  [36, "近3年"], [60, "近5年"], [null, "全部"]
] as const;

type HistoryState = StockHistory | "loading" | "failed";

function firstDay(lastDay: string, months: number): string {
  const date = new Date(`${lastDay}T00:00:00Z`);
  const day = date.getUTCDate();
  date.setUTCMonth(date.getUTCMonth() - months, 1);
  const monthEnd = new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 0));
  date.setUTCDate(Math.min(day, monthEnd.getUTCDate()));
  return date.toISOString().slice(0, 10);
}

export default function StockDetail({
  name,
  code,
  symbol,
  onClose
}: {
  name: string;
  code: string;
  symbol?: string;
  onClose: () => void;
}) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [months, setMonths] = useState<number | null>(3);
  const [histories, setHistories] = useState<Partial<Record<StockHistoryRange, HistoryState>>>({});
  const pending = useRef(new Set<StockHistoryRange>());
  const range = months === null ? "all" : months > 12 ? "fiveYears" : "recent";
  const result = typeof histories.all === "object" ? histories.all : histories[range];
  const history = typeof result === "object" ? result : undefined;
  const nativeDialog = typeof HTMLDialogElement !== "undefined"
    && typeof HTMLDialogElement.prototype.showModal === "function";

  useLayoutEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const opener = document.activeElement;
    if (nativeDialog) dialog.showModal();
    dialog.querySelector("button")?.focus();
    return () => {
      if (nativeDialog) dialog.close();
      if (opener instanceof HTMLElement) opener.focus({ preventScroll: true });
    };
  }, [nativeDialog]);

  useEffect(() => {
    if (!symbol || result || pending.current.has(range)) return;
    pending.current.add(range);
    setHistories((current) => ({ ...current, [range]: "loading" }));
    api.stockHistory(symbol, range)
      .then((data) => {
        setHistories((current) => ({ ...current, [range]: data }));
      })
      .catch(() => {
        setHistories((current) => ({ ...current, [range]: "failed" }));
      })
      .finally(() => pending.current.delete(range));
  }, [symbol, range, result]);

  const latest = history?.prices.at(-1);
  const cutoff = latest && months !== null ? firstDay(latest.day, months) : undefined;
  const points = history?.prices
    .filter(({ day }) => !cutoff || day >= cutoff)
    .map(({ day, value }) => ({ label: day, value })) ?? [];
  const currency = symbol?.startsWith("hk") ? "港元" : symbol?.startsWith("us") ? "美元" : "元";
  const digits = currency === "元" ? 2 : 3;

  const content = (
    <dialog ref={dialogRef} open={!nativeDialog} className="modal stock-detail"
      aria-labelledby="stock-detail-title" aria-modal="true"
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onKeyDown={(event) => {
        if (nativeDialog) return;
        if (event.key === "Escape") onClose();
        if (event.key === "Tab") {
          const buttons = event.currentTarget.querySelectorAll<HTMLButtonElement>("button");
          const first = buttons[0];
          const last = buttons[buttons.length - 1];
          if (event.shiftKey ? document.activeElement === first : document.activeElement === last) {
            event.preventDefault();
            (event.shiftKey ? last : first).focus();
          }
        }
      }}>
      <header className="sheet-head">
        <div>
          <h2 id="stock-detail-title">{name}</h2>
          <p className="hint">{symbol ? `${symbol.slice(0, 2).toUpperCase()} ` : ""}{code} · 股价走势</p>
        </div>
        <button type="button" className="sheet-done" onClick={onClose}>完成</button>
      </header>
      {symbol && (
        <div className="stock-detail-summary">
          <div>
            {history && latest && (
              <>
                <strong>{latest.value.toFixed(digits)} {currency}</strong>
                <p className="hint">{latest.day} · {history.adjusted ? "前复权日线" : "日线价格"}</p>
              </>
            )}
          </div>
          <div className="segmented" role="group" aria-label="走势周期">
            {periods.map(([value, label]) => (
              <button type="button" key={label} aria-pressed={months === value}
                className={months === value ? "active" : ""} onClick={() => setMonths(value)}>{label}</button>
            ))}
          </div>
        </div>
      )}
      {latest ? (
        <>
          <LineChart points={points} height={260} digits={digits} />
          <p className="hint">{latest.source} · 日线 · {points[0]?.label} 至 {latest.day}</p>
        </>
      ) : (
        <div className="stock-detail-status" aria-live="polite">
          <p>{!symbol ? "披露数据缺少可识别的股票市场，暂无法获取日线。" :
            result === "failed" ? "暂时无法获取该股票的日线走势。" : "正在加载股价走势…"}</p>
          {result === "failed" && <button type="button" className="ghost small"
            onClick={() => setHistories((current) => ({ ...current, [range]: undefined }))}>重试</button>}
        </div>
      )}
    </dialog>
  );

  return nativeDialog ? content : <div className="modal-backdrop">{content}</div>;
}
