import { createContext, useContext } from "react";
import type { BoardView, IndexRefresh } from "../api";

export type TabId = "dashboard" | "market" | "futures" | "me";

export type Route =
  | { kind: "tab"; tab: TabId }
  | { kind: "fund"; code: string }
  | { kind: "stock"; symbol: string; title: string }
  | { kind: "index"; code: string }
  | { kind: "red-index"; selected?: string }
  | { kind: "temperature"; code: string }
  | { kind: "table" }
  | { kind: "add-fund"; group?: "macd" | "red" }
  | { kind: "holding"; code: string }
  | { kind: "data" }
  | { kind: "import" }
  | { kind: "appearance" }
  | { kind: "about" }
  | { kind: "disclaimer" }
  | { kind: "community" }
  | { kind: "support" }
  | { kind: "guide" }
  | { kind: "widget" };

export type MobileContextValue = {
  board: BoardView;
  indices: IndexRefresh;
  loading: boolean;
  refreshing: boolean;
  error: string;
  updateBoard: (board: BoardView) => void;
  refresh: () => Promise<void>;
  push: (route: Route) => void;
  back: () => void;
  selectTab: (tab: TabId) => void;
  toast: (message: string) => void;
};

export const MobileContext = createContext<MobileContextValue | null>(null);

export function useMobile(): MobileContextValue {
  const value = useContext(MobileContext);
  if (!value) throw new Error("MobileContext 尚未初始化");
  return value;
}
