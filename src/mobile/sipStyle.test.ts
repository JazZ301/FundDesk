import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/mobile/mobile.css", "utf8");

function rule(selector: string): string {
  const start = css.indexOf(`${selector} {`);
  expect(start, `missing ${selector}`).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

function themeColor(theme: "light" | "dark", name: string): string {
  const header = theme === "dark" ? ':root[data-theme="dark"] {' : ":root {";
  const start = css.indexOf(header);
  expect(start).toBeGreaterThanOrEqual(0);
  const block = css.slice(start, css.indexOf("}", start));
  const matched = block.match(new RegExp(`${name}:\\s*(#[0-9a-fA-F]{6})`));
  expect(matched, `${theme} ${name}`).not.toBeNull();
  return matched![1];
}

function luminance(hex: string): number {
  const channels = [1, 3, 5].map((index) => {
    const value = parseInt(hex.slice(index, index + 2), 16) / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
}

function contrast(foreground: string, background: string): number {
  const first = luminance(foreground);
  const second = luminance(background);
  return (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05);
}

describe("mobile SIP overview styles", () => {
  it("keeps skeleton cards at the plan card height and non-interactive", () => {
    expect(rule(".m-sip-skeleton")).toContain("pointer-events: none");
    expect(rule(".m-sip-skeleton-card")).toContain("min-height: 196px");
    expect(rule(".m-sip-plan-card")).toContain("min-height: 196px");
  });

  it("uses theme variables for SIP status pills", () => {
    expect(rule(".m-sip-pill.active")).toContain("background: var(--brand-soft)");
    expect(rule(".m-sip-pill.active")).toContain("color: var(--brand)");
    expect(rule(".m-sip-pill.paused,\n.m-sip-pill.offline")).toContain("var(--warn-soft)");
  });

  it("keeps the dashboard entry comfortably tappable", () => {
    expect(rule(".m-sip-entry")).toContain("min-height: 76px");
    expect(rule(".m-sip-entry")).toContain("width: 100%");
  });
});

describe("mobile SIP completion acceptance styles", () => {
  it("keeps top and bottom safe areas clear of content and buttons", () => {
    expect(rule(".m-app")).toContain("padding-top: env(safe-area-inset-top)");
    expect(rule(".m-scroll")).toContain("env(safe-area-inset-bottom)");
    expect(rule(".m-sheet")).toContain("env(safe-area-inset-bottom)");
    expect(rule(".m-sheet-footer")).toContain("env(safe-area-inset-bottom)");
  });

  it("keeps management targets at least 44px", () => {
    expect(rule("button:not(.m-switch)")).toContain("min-height: 44px");
    expect(rule(".m-sip-manage-pick")).toContain("min-height: 60px");
    expect(rule(".m-sip-manage-actions > .m-button,\n.m-sip-manage-actions > button"))
      .toContain("min-height: 44px");
    expect(rule(".m-sip-batch-row")).toContain("min-height: 58px");
    expect(rule(".m-sip-plan-open")).toContain("min-height: 44px");
    expect(rule(".m-icon-button")).toContain("height: 44px");
  });

  it("uses tabular numbers and wrapping for long amounts and shares", () => {
    for (const selector of [
      ".m-sip-plan-amount strong",
      ".m-sip-clause-grid b",
      ".m-sip-kv-grid dd",
      ".m-sip-change-table",
      ".m-sip-manage-compare b",
      ".m-sip-batch-copy"
    ]) {
      expect(rule(selector), selector).toContain("font-variant-numeric: tabular-nums");
    }
    expect(rule(".m-sip-plan-amount strong")).toContain("overflow-wrap: anywhere");
    expect(rule(".m-sip-manage-compare b")).toContain("overflow-wrap: anywhere");
    expect(rule(".m-sip-manage-pick-copy")).toContain("overflow-wrap: anywhere");
  });

  it("keeps dark theme status and amount contrast above WCAG AA", () => {
    const pairs: Array<[string, string]> = [
      ["--ink", "--card"],
      ["--muted", "--card"],
      ["--muted", "--card-2"],
      ["--brand", "--brand-soft"],
      ["--warn", "--warn-soft"]
    ];
    for (const [foreground, background] of pairs) {
      const ratio = contrast(
        themeColor("dark", foreground),
        themeColor("dark", background)
      );
      expect(ratio, `${foreground} on ${background}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("keeps management styles on theme variables rather than fixed light colors", () => {
    const start = css.indexOf("/* SIP low-frequency management and exceptions */");
    expect(start).toBeGreaterThanOrEqual(0);
    const block = css.slice(start, css.indexOf("@media (max-width: 360px)", start));
    expect(block).not.toMatch(/#[0-9a-fA-F]{3,6}/);
    expect(block).toContain("var(--card-2)");
    expect(block).toContain("var(--muted)");
    expect(block).toContain("var(--brand)");
  });
});
