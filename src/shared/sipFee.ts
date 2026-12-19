import { useEffect, useRef, useState } from "react";
import { api, type FundFeeRate } from "../api";

export const SIP_FEE_FUND_CODE_PATTERN = /^\d{6}$/;
export const SIP_FEE_LOOKUP_DEBOUNCE_MS = 250;

export type SipFeeLookupState =
  | { status: "idle" }
  | { status: "loading"; code: string }
  | { status: "ready"; code: string; fee: FundFeeRate }
  | { status: "error"; code: string };

export type SipFeeHintTone = "loading" | "filled" | "unavailable";

export type SipFeeHint = {
  tone: SipFeeHintTone;
  text: string;
};

export function lookupSipFeeFundCode(raw: string): string | null {
  const code = raw.trim();
  return SIP_FEE_FUND_CODE_PATTERN.test(code) ? code : null;
}

/**
 * 按基金代码读取公开申购费率，供新建定投表单默认预填「预计费率」。
 *
 * - 仅查询 6 位数字基金代码（与自动执行口径一致），输入过程防抖；
 * - 基金代码变化时先回到 loading，由调用方决定是否清空旧的自动预填值；
 * - 读取失败不提示错误状态给提交逻辑，只作为非阻塞提示。
 */
export function useSipFundFeeLookup(
  fundCode: string,
  onState: (state: SipFeeLookupState) => void,
  enabled = true
): SipFeeLookupState {
  const [state, setState] = useState<SipFeeLookupState>({ status: "idle" });
  const onStateRef = useRef(onState);
  onStateRef.current = onState;
  const offline = typeof navigator !== "undefined" && navigator.onLine === false;
  const code = enabled && !offline ? lookupSipFeeFundCode(fundCode) : null;

  useEffect(() => {
    if (!code) {
      const next: SipFeeLookupState = { status: "idle" };
      setState(next);
      onStateRef.current(next);
      return;
    }
    let cancelled = false;
    const loading: SipFeeLookupState = { status: "loading", code };
    setState(loading);
    onStateRef.current(loading);
    const timer = window.setTimeout(() => {
      void api.fundFeeRate(code).then((fee) => {
        if (cancelled) return;
        const next: SipFeeLookupState = { status: "ready", code, fee };
        setState(next);
        onStateRef.current(next);
      }).catch(() => {
        if (cancelled) return;
        const next: SipFeeLookupState = { status: "error", code };
        setState(next);
        onStateRef.current(next);
      });
    }, SIP_FEE_LOOKUP_DEBOUNCE_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [code]);

  return state;
}

/**
 * 生成「预计费率」下方的公开费率说明：已预填时说明来源与口径，手动改过或读不到时给出参考值。
 */
export function describeSipFeeLookup(
  lookup: SipFeeLookupState,
  currentFeeRate: string
): SipFeeHint | null {
  if (lookup.status === "idle") return null;
  if (lookup.status === "loading") {
    return { tone: "loading", text: "正在读取公开申购费率…" };
  }
  if (lookup.status === "error") {
    return {
      tone: "unavailable",
      text: "公开申购费率读取失败，可手动填写或留空按 0。"
    };
  }
  const { fee } = lookup;
  if (!fee.feeRate) {
    return {
      tone: "unavailable",
      text: "暂未取得公开申购费率，可手动填写或留空按 0。"
    };
  }
  const rate = fee.feeRate;
  const purchase = fee.purchaseFee;
  const original = fee.originalFee;
  const useOriginal = fee.feeSource === "original" || !purchase;
  const originalNote = original && original !== purchase ? `，原费率 ${original}` : "";
  if (currentFeeRate.trim() === rate) {
    if (useOriginal) {
      return {
        tone: "filled",
        text: `已按基金公司原申购费率预填 ${rate}（${original ?? "公开费率"}），可按实际平台修改。`
      };
    }
    return {
      tone: "filled",
      text: `已按公开优惠申购费率预填 ${rate}（${purchase}${originalNote}），可按实际平台修改。`
    };
  }
  const reference = useOriginal
    ? `基金公司原申购费率 ${original ?? rate} 对应 ${rate}`
    : `公开优惠申购费率 ${purchase} 对应 ${rate}${originalNote}`;
  return {
    tone: "unavailable",
    text: `未使用公开费率：${reference}，可按需改回。`
  };
}