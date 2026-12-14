import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";

const css = readFileSync("src/mobile/mobile.css", "utf8");

function variables(selector: string): Record<string, string> {
  const start = css.indexOf(selector);
  expect(start).toBeGreaterThanOrEqual(0);
  const body = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries(
    Array.from(body.matchAll(/--([\w-]+):\s*([^;]+);/g), ([, name, value]) => [name, value.trim()])
  );
}

function rgb(value: string): number[] {
  const match = value.match(/^#([\da-f]{2})([\da-f]{2})([\da-f]{2})$/i);
  expect(match, `expected a six-digit hex color, got ${value}`).toBeTruthy();
  return match!.slice(1).map((part) => parseInt(part, 16) / 255);
}

function luminance(value: string): number {
  const [r, g, b] = rgb(value).map((channel) =>
    channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4
  );
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(foreground: string, background: string): number {
  const [light, dark] = [luminance(foreground), luminance(background)].sort((a, b) => b - a);
  return (light + 0.05) / (dark + 0.05);
}

function mixed(foreground: string, background: string, amount: number): string {
  const [front, back] = [rgb(foreground), rgb(background)];
  return `#${front
    .map((channel, index) => Math.round((channel * amount + back[index] * (1 - amount)) * 255))
    .map((channel) => channel.toString(16).padStart(2, "0"))
    .join("")}`;
}

describe.each([
  ["light", ":root {"],
  ["dark", ':root[data-theme="dark"] {']
])("mobile %s theme contrast", (_, selector) => {
  const theme = variables(selector);

  it("keeps selected controls readable on brand-soft", () => {
    expect(contrast(theme.brand, theme["brand-soft"])).toBeGreaterThanOrEqual(4.5);
  });

  it("keeps cool tone text readable on cards and tinted badges", () => {
    expect(contrast(theme.cool, theme.card)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(theme.cool, mixed(theme.cool, theme.card, 0.12))).toBeGreaterThanOrEqual(4.5);
  });

  it("keeps filter count badges readable on their tinted background", () => {
    expect(contrast(theme.brand, mixed(theme.brand, theme.card, 0.1))).toBeGreaterThanOrEqual(4.5);
  });
});

describe("mobile hero gain and loss plates", () => {
  const theme = variables(":root {");

  it("keeps gain text readable on its plate", () => {
    expect(contrast(theme["on-brand-up"], theme["on-brand-up-bg"])).toBeGreaterThanOrEqual(4.5);
  });

  it("keeps loss text readable on its plate", () => {
    expect(contrast(theme["on-brand-down"], theme["on-brand-down-bg"])).toBeGreaterThanOrEqual(4.5);
  });
});
