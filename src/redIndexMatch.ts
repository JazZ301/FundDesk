export function indexForFund(name: string): string | undefined {
  if (name.includes("红利低波100")) return "930955";
  if (name.includes("东证") && name.includes("红利")) return "931446";
  if (name.includes("红利低波")) return "H30269";
  if (name.includes("红利")) return "000922";
  return undefined;
}
