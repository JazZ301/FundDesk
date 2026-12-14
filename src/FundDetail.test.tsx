import { cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type FundDetail as FundDetailData, type FundRow } from "./api";
import FundDetail from "./FundDetail";

const TABS = ["estimate", "history", "returns", "holdings", "profile", "observation", "news"];

function row(groups: string[]): FundRow {
  return {
    code: "000001",
    name: "测试基金",
    kind: "指数型",
    groups,
    value: 1000,
    estimateFresh: true,
    hasObservation: groups.length > 0
  };
}

function detail(code: string): FundDetailData {
  return {
    code,
    name: "测试基金",
    kind: "指数型",
    snapshot: { history: [], estimate: undefined },
    history: { navs: [], accumulated: [] },
    returns: {},
    estimateSeries: [],
    estimateFailed: false,
    stockQuotes: {},
    stockQuoteFailed: false,
    observation: {
      updatedDay: "2026-12-12",
      source: "测试数据",
      metrics: []
    },
    errors: []
  } as FundDetailData;
}

function renderDetail(groups: string[]) {
  const fund = row(groups);
  render(
    <FundDetail
      code={fund.code}
      row={fund}
      tabs={TABS}
      onTabsChanged={vi.fn()}
      onSetGroups={vi.fn(async () => {})}
      onClose={vi.fn()}
      onChanged={vi.fn()}
    />
  );
}

describe("desktop FundDetail default tab", () => {
  beforeEach(() => {
    vi.spyOn(api, "fundDetail").mockImplementation(async (code) => detail(code));
  });

  afterEach(() => {
    cleanup();
  });

  it("opens observation data for MACD observation funds", async () => {
    renderDetail(["macd"]);

    await waitFor(() =>
      expect(document.querySelector('[data-detail-tab="observation"]')).toHaveClass("active")
    );
  });

  it("keeps holdings as the default outside observation groups", async () => {
    renderDetail([]);

    await waitFor(() =>
      expect(document.querySelector('[data-detail-tab="holdings"]')).toHaveClass("active")
    );
  });
});
