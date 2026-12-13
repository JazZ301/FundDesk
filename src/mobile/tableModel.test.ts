import { describe, expect, it, vi } from "vitest";
import type { FundRow } from "../api";
import {
  RECOMMENDED_COLUMN_ORDER,
  RECOMMENDED_VISIBLE_COLUMNS,
  configurableColumns,
  displayedColumns,
  fundOrderAfterDrop,
  nextSort,
  normalizedVisibleColumns,
  persistTableLayout,
  reorderColumnDraft,
  sortFundRows,
  tableLayoutPlan
} from "./tableModel";

function row(code: string, values: Partial<FundRow> = {}): FundRow {
  return {
    code,
    name: `基金${code}`,
    kind: "指数型",
    groups: [],
    estimateFresh: true,
    hasObservation: false,
    ...values
  };
}

const columns = [
  "name",
  "estimate",
  "value",
  "profit",
  "profitRate",
  "estimateRate",
  "nav",
  "dayProfit",
  "navRate",
  "navDate",
  "estimateTime",
  "code"
];

describe("table sort state", () => {
  it("starts a new field from high to low", () => {
    expect(nextSort(null, "value")).toEqual({ key: "value", direction: -1 });
    expect(nextSort({ key: "profit", direction: 1 }, "value")).toEqual({
      key: "value",
      direction: -1
    });
  });

  it("toggles only when the same field is selected again", () => {
    expect(nextSort({ key: "value", direction: -1 }, "value")).toEqual({
      key: "value",
      direction: 1
    });
    expect(nextSort({ key: "value", direction: 1 }, "value")).toEqual({
      key: "value",
      direction: -1
    });
  });
});

describe("sortFundRows", () => {
  const rows = [
    row("A", { estimateRate: -1, value: 30 }),
    row("B", { estimateRate: 2, value: 10 }),
    row("C", { estimateRate: undefined, value: 20 }),
    row("D", { estimateRate: 0.5, value: 40 })
  ];

  it("preserves board order in manual mode", () => {
    expect(sortFundRows(rows, null)).toBe(rows);
  });

  it("sorts descending", () => {
    expect(sortFundRows(rows, { key: "estimateRate", direction: -1 }).map((item) => item.code))
      .toEqual(["B", "D", "A", "C"]);
  });

  it("sorts ascending", () => {
    expect(sortFundRows(rows, { key: "estimateRate", direction: 1 }).map((item) => item.code))
      .toEqual(["A", "D", "B", "C"]);
  });

  it("keeps missing values last in both directions", () => {
    expect(sortFundRows(rows, { key: "value", direction: -1 }).map((item) => item.code))
      .toEqual(["D", "A", "C", "B"]);
    const withMissing = [...rows, row("E", { value: undefined })];
    expect(sortFundRows(withMissing, { key: "value", direction: 1 }).at(-1)?.code).toBe("E");
    expect(sortFundRows(withMissing, { key: "value", direction: -1 }).at(-1)?.code).toBe("E");
  });

  it("is stable for equal values", () => {
    const tied = [
      row("A", { value: 10 }),
      row("B", { value: 10 }),
      row("C", { value: 10 })
    ];
    expect(sortFundRows(tied, { key: "value", direction: -1 }).map((item) => item.code))
      .toEqual(["A", "B", "C"]);
    expect(sortFundRows(tied, { key: "value", direction: 1 }).map((item) => item.code))
      .toEqual(["A", "B", "C"]);
  });
});

describe("column display and ordering", () => {
  it("merges code into the name column and follows saved column order", () => {
    expect(displayedColumns(columns, ["code", "value", "name", "estimateRate"]))
      .toEqual(["name", "value", "estimateRate"]);
  });

  it("does not expose code as a configurable column", () => {
    expect(configurableColumns(columns)).not.toContain("code");
  });

  it("moves a column after another column", () => {
    expect(reorderColumnDraft(columns, "estimateRate", "name", true).slice(0, 3))
      .toEqual(["name", "estimateRate", "estimate"]);
  });

  it("moves a column before another column", () => {
    expect(reorderColumnDraft(columns, "value", "estimateTime", false).indexOf("value"))
      .toBeLessThan(reorderColumnDraft(columns, "value", "estimateTime", false).indexOf("estimateTime"));
  });

  it("does not move hidden code slots while dragging visible columns", () => {
    const moved = reorderColumnDraft(columns, "value", "name", false);
    expect(moved.indexOf("code")).toBe(columns.indexOf("code"));
    expect(moved.slice(0, 4)).toEqual(["value", "name", "estimate", "profit"]);
  });

  it("keeps name visible and drops the merged code id", () => {
    expect(normalizedVisibleColumns(columns, ["value", "code"])).toEqual(["name", "value"]);
  });

  it("builds an exact visible-only payload for reorder", () => {
    const plan = tableLayoutPlan(columns, ["code", "value", "name", "dayProfit"]);
    expect(plan.visible).toEqual(["name", "value", "dayProfit"]);
    expect(plan.order).toEqual(["name", "value", "dayProfit"]);
  });

  it("matches the recommended default order", () => {
    expect(RECOMMENDED_COLUMN_ORDER).toEqual([
      "name",
      "estimateRate",
      "value",
      "dayProfit",
      "profit",
      "profitRate",
      "navRate",
      "estimateTime",
      "code",
      "nav",
      "navDate",
      "estimate"
    ]);
    expect(RECOMMENDED_VISIBLE_COLUMNS).toEqual([
      "name",
      "estimateRate",
      "value",
      "dayProfit",
      "profit",
      "profitRate",
      "navRate",
      "estimateTime"
    ]);
  });
});

describe("table layout persistence", () => {
  it("saves visibility first and then reorders only currently visible columns", async () => {
    const calls: string[] = [];
    const client = {
      saveVisibleColumns: vi.fn(async (visible: string[]) => {
        calls.push(`visible:${visible.join(",")}`);
        return { step: "visible" };
      }),
      reorderColumns: vi.fn(async (order: string[]) => {
        calls.push(`order:${order.join(",")}`);
        return { step: "order" };
      })
    };

    const result = await persistTableLayout(
      client,
      columns,
      ["code", "value", "name", "dayProfit", "estimateRate"]
    );

    expect(result).toEqual({ step: "order" });
    expect(calls).toEqual([
      "visible:name,value,estimateRate,dayProfit",
      "order:name,value,estimateRate,dayProfit"
    ]);
  });

  it("includes mandatory name even when visibility data is malformed", () => {
    const plan = tableLayoutPlan(columns, ["code", "value"]);
    expect(plan.visible[0]).toBe("name");
    expect(plan.order[0]).toBe("name");
  });
});

describe("fund row drag order", () => {
  const codes = ["A", "B", "C", "D"];

  it("moves forward using before placement", () => {
    expect(fundOrderAfterDrop(codes, "A", "C", false)).toEqual(["B", "A", "C", "D"]);
  });

  it("moves forward using after placement", () => {
    expect(fundOrderAfterDrop(codes, "A", "C", true)).toEqual(["B", "C", "A", "D"]);
  });

  it("moves backward", () => {
    expect(fundOrderAfterDrop(codes, "D", "B", false)).toEqual(["A", "D", "B", "C"]);
  });

  it("does nothing for self, missing source, or missing target drops", () => {
    expect(fundOrderAfterDrop(codes, "B", "B", false)).toEqual(codes);
    expect(fundOrderAfterDrop(codes, "X", "B", false)).toEqual(codes);
    expect(fundOrderAfterDrop(codes, "B", "X", false)).toEqual(codes);
  });
});
