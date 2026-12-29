import { createContext, useContext } from "react";
import type { BoardView, FuturesQuote, IndexQuote, IndexRefresh } from "../api";
import type { NativeUpdateController } from "./nativeUpdate";

export type TabId = "dashboard" | "market" | "futures" | "me";

export type Route =
  | { kind: "tab"; tab: TabId }
  | { kind: "fund"; code: string }
  | { kind: "stock"; symbol: string; title: string }
  | { kind: "index"; code: string }
  | { kind: "treemap" }
  | { kind: "futures"; symbol: string; title?: string; quote?: FuturesQuote }
  | { kind: "red-index"; selected?: string }
  | { kind: "table" }
  | { kind: "add-fund"; group?: "macd" | "red" }
  | { kind: "holding"; code: string }
  | { kind: "data" }
  | { kind: "account" }
  | { kind: "help" }
  | { kind: "social" }
  | { kind: "appearance" }
  | { kind: "about" }
  | { kind: "version-notes" }
  | { kind: "disclaimer" }
  | { kind: "community" }
  | { kind: "share" }
  | { kind: "support" }
  | { kind: "guide" }
  | { kind: "sip-plans" }
  | { kind: "sip-plan-new"; fundCode?: string }
  | { kind: "sip-plan-detail"; planId: string }
  | { kind: "sip-batch-detail"; planId: string; effectiveDate: string };

export type MobileContextValue = {
  board: BoardView;
  indices: IndexRefresh;
  asianIndices: IndexQuote[];
  loading: boolean;
  refreshing: boolean;
  error: string;
  updateBoard: (board: BoardView) => void;
  refresh: () => Promise<void>;
  push: (route: Route) => void;
  back: () => void;
  selectTab: (tab: TabId) => void;
  toast: (message: string) => void;
  syncNoticeVersion: number;
  syncReminderDismissed: boolean;
  dismissSyncReminder: () => void;
  showSyncReminder: () => void;
  draftRecoveryPending: boolean;
  openDraftRecovery: () => void;
  nativeUpdate?: NativeUpdateController;
};

export const MobileContext = createContext<MobileContextValue | null>(null);

export function useMobile(): MobileContextValue {
  const value = useContext(MobileContext);
  if (!value) throw new Error("MobileContext 尚未初始化");
  return value;
}
