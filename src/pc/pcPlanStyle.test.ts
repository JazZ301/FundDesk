import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/pc/pc-sip.css", "utf8");
const appCss = readFileSync("src/styles.css", "utf8");

function themeVariables(selector: string): Record<string, string> {
  const start = appCss.indexOf(selector);
  expect(start).toBeGreaterThanOrEqual(0);
  const block = appCss.slice(start, appCss.indexOf("}", start));
  return Object.fromEntries(
    Array.from(block.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})/gi), ([, name, value]) => [
      name,
      value.toLowerCase()
    ])
  );
}

function contrast(foreground: string, background: string): number {
  const luminance = (hex: string) => {
    const channels = [1, 3, 5].map((index) => {
      const value = parseInt(hex.slice(index, index + 2), 16) / 255;
      return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    });
    return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
  };
  const [light, dark] = [luminance(foreground), luminance(background)]
    .sort((left, right) => right - left);
  return (light + 0.05) / (dark + 0.05);
}

describe("PC SIP-20 responsive layout and readability", () => {
  it("keeps the plan table and drawer side by side at 1366px and above", () => {
    const wide = css.slice(css.indexOf("@media (min-width: 1366px)"));
    expect(wide).toContain("@media (min-width: 1366px)");
    expect(wide).toMatch(
      /\.pc-plan-layout\.open\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)\s+360px;/
    );
    expect(wide).toMatch(/\.pc-plan-table\s*\{\s*min-width:\s*660px;/);
  });

  it("fixes column widths, ellipsizes long fund names and aligns numeric columns", () => {
    expect(css).toMatch(/\.pc-plan-table\s*\{[^}]*table-layout:\s*fixed;/);
    expect(css).toMatch(/\.pc-plan-fund strong\s*\{[^}]*text-overflow:\s*ellipsis;/);
    expect(css).toMatch(/\.pc-plan-fund strong\s*\{[^}]*white-space:\s*nowrap;/);
    expect(css).toMatch(/\.pc-plan-table td\.num,\s*\n\.pc-plan-amount\s*\{[^}]*font-variant-numeric:\s*tabular-nums;/);
    expect(css).toMatch(
      /\.pc-plan-table th:nth-child\(2\),\s*\n\.pc-plan-table td:nth-child\(2\)\s*\{\s*text-align:\s*right;/
    );
    expect(css).toMatch(/\.pc-plan-status-cell\s*\{[^}]*white-space:\s*nowrap;/);
  });

  it("uses theme variables for light and dark pills and the drawer surface", () => {
    expect(css).toMatch(/\.pc-plan-drawer\s*\{[^}]*background:\s*var\(--panel-raised\);/);
    expect(css).toMatch(/\.pc-sip-pill\.active\s*\{[^}]*var\(--down\)/);
    expect(css).toMatch(/\.pc-sip-pill\.paused,\s*\n\.pc-sip-pill\.pending\s*\{[^}]*var\(--warning\)/);
    expect(css).toMatch(/\.pc-sip-pill\.applied\s*\{[^}]*var\(--brand-soft\)/);
    expect(css).toMatch(/\.pc-sip-pill\.stopped,\s*\n\.pc-sip-pill\.skipped\s*\{[^}]*var\(--panel-raised\)/);
  });

  it.each([
    ["light", ":root {"],
    ["dark", ':root[data-theme="dark"] {']
  ])("keeps %s theme text pairs above WCAG AA", (_, selector) => {
    const theme = themeVariables(selector);
    expect(contrast(theme.ink, theme.panel)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(theme.muted, theme.panel)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(theme["brand-strong"], theme["brand-soft"])).toBeGreaterThanOrEqual(4.5);
  });
});
