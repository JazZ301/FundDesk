import { cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type BoardView } from "../api";
import MobileApp from "./MobileApp";
import { MOBILE_THEME_STORAGE_KEY } from "./theme";

function boardView(theme: string): BoardView {
  return {
    rows: [],
    summary: {
      holdingCount: 0,
      coveredCount: 0,
      costCount: 0,
      profitCount: 0,
      estimatedCount: 0,
      publishedCount: 0,
      missingCount: 0,
      exclusions: [],
      estimateHealth: {
        marketClosure: null,
        afterClose: false,
        trading: true,
        navFailedCount: 0,
        freshCount: 0,
        staleCount: 0,
        failedCount: 0,
        missingCount: 0
      }
    },
    counts: { all: 0, holding: 0, macd: 0, red: 0, snapshots: 0 },
    settings: {
      theme,
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["code", "name", "value"],
    visibleColumns: ["code", "name", "value"],
    detailTabs: ["estimate"],
    dataDir: "",
    updatedAt: "2026-12-17 10:00:00"
  };
}

describe("MobileApp local appearance", () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    document.documentElement.style.colorScheme = "";
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("keeps the locally stored theme when bootstrap and refresh return another board theme", async () => {
    localStorage.setItem(MOBILE_THEME_STORAGE_KEY, "dark");
    const serverBoard = boardView("light");
    vi.spyOn(api, "bootstrap").mockResolvedValue({
      board: serverBoard,
      platform: "web",
      trayMode: ""
    });
    vi.spyOn(api, "refreshBoard").mockResolvedValue(serverBoard);
    vi.spyOn(api, "indices").mockResolvedValue({
      quotes: [],
      checkedAt: null,
      failed: false,
      incomplete: false
    });
    vi.spyOn(api, "asianIndices").mockResolvedValue([]);

    render(<MobileApp />);

    await waitFor(() => expect(api.refreshBoard).toHaveBeenCalled());
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(localStorage.getItem(MOBILE_THEME_STORAGE_KEY)).toBe("dark");
  });
});
