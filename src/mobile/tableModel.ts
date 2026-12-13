import type { FundRow } from "../api";

export type SortKey =
  | "estimateRate"
  | "dayProfit"
  | "value"
  | "profit"
  | "profitRate"
  | "navRate";

export type SortDirection = 1 | -1;
export type TableSort = { key: SortKey; direction: SortDirection } | null;

export const SORTS: { key: SortKey; label: string }[] = [
  { key: "estimateRate", label: "估算涨跌" },
  { key: "dayProfit", label: "日收益" },
  { key: "value", label: "持有金额" },
  { key: "profit", label: "持有收益" },
  { key: "profitRate", label: "持有收益率" },
  { key: "navRate", label: "净值涨跌" }
];

export const RECOMMENDED_COLUMN_ORDER = [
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
];

export const RECOMMENDED_VISIBLE_COLUMNS = [
  "name",
  "estimateRate",
  "value",
  "dayProfit",
  "profit",
  "profitRate",
  "navRate",
  "estimateTime"
];

export function nextSort(current: TableSort, key: SortKey): TableSort {
  if (current?.key !== key) return { key, direction: -1 };
  return { key, direction: current.direction === -1 ? 1 : -1 };
}

export function sortFundRows(rows: FundRow[], sort: TableSort): FundRow[] {
  if (!sort) return rows;
  return rows
    .map((row, index) => ({ row, index }))
    .sort((left, right) => {
      const a = left.row[sort.key];
      const b = right.row[sort.key];
      const aMissing = a == null || !Number.isFinite(a);
      const bMissing = b == null || !Number.isFinite(b);
      if (aMissing || bMissing) {
        if (aMissing && bMissing) return left.index - right.index;
        return aMissing ? 1 : -1;
      }
      const delta = (a - b) * sort.direction;
      return delta || left.index - right.index;
    })
    .map(({ row }) => row);
}

export function displayedColumns(columns: string[], visible: string[]): string[] {
  const visibleSet = new Set(visible);
  return columns.filter((column) => column !== "code" && visibleSet.has(column));
}

export function configurableColumns(columns: string[]): string[] {
  return columns.filter((column) => column !== "code");
}

export function reorderColumnDraft(
  columns: string[],
  source: string,
  target: string,
  after: boolean
): string[] {
  if (source === target || source === "code" || target === "code") return columns;
  const from = columns.indexOf(source);
  if (from < 0 || !columns.includes(target)) return columns;

  const next = columns.filter((column) => column !== source);
  const withoutSourceTarget = next.indexOf(target);
  next.splice(withoutSourceTarget + (after ? 1 : 0), 0, source);
  return next.every((column, index) => column === columns[index]) ? columns : next;
}

export function normalizedVisibleColumns(columns: string[], visible: string[]): string[] {
  const set = new Set(visible);
  set.delete("code");
  set.add("name");
  return columns.filter((column) => set.has(column));
}

export type TableLayoutPlan = {
  visible: string[];
  order: string[];
};

export function tableLayoutPlan(columns: string[], visible: string[]): TableLayoutPlan {
  const nextVisible = normalizedVisibleColumns(columns, visible);
  return {
    visible: nextVisible,
    order: columns.filter((column) => nextVisible.includes(column))
  };
}

export async function persistTableLayout<T>(
  client: {
    saveVisibleColumns: (columns: string[]) => Promise<T>;
    reorderColumns: (columns: string[]) => Promise<T>;
  },
  columns: string[],
  visible: string[]
): Promise<T> {
  const plan = tableLayoutPlan(columns, visible);
  await client.saveVisibleColumns(plan.visible);
  return client.reorderColumns(plan.order);
}

export function fundOrderAfterDrop(
  codes: string[],
  source: string,
  target: string,
  after: boolean
): string[] {
  if (source === target) return codes;
  const from = codes.indexOf(source);
  const targetIndex = codes.indexOf(target);
  if (from < 0 || targetIndex < 0) return codes;

  const next = codes.filter((code) => code !== source);
  const withoutSourceTarget = next.indexOf(target);
  next.splice(withoutSourceTarget + (after ? 1 : 0), 0, source);
  return next;
}
