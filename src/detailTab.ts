const OBSERVATION_GROUPS = new Set(["macd", "red"]);

export function defaultDetailTab(groups: string[] | undefined, tabs: string[]): string {
  const preferred = groups?.some((group) => OBSERVATION_GROUPS.has(group))
    ? "observation"
    : "holdings";
  if (tabs.includes(preferred)) return preferred;
  return tabs.includes("holdings") ? "holdings" : tabs[0] ?? "holdings";
}
