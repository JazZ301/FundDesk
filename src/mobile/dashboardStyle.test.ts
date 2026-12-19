import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";

const css = readFileSync("src/mobile/mobile.css", "utf8");

function rule(selector: string): string {
  const start = css.indexOf(`${selector} {`);
  expect(start, `missing ${selector}`).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

describe("mobile dashboard hero tones", () => {
  it("draws gain and loss values on tinted plates", () => {
    expect(rule(".m-hero-meta .up")).toContain("background: var(--on-brand-up-bg)");
    expect(rule(".m-hero-meta .down")).toContain("background: var(--on-brand-down-bg)");
  });

  it("keeps the plates on one line under the label", () => {
    const value = rule(".m-hero-meta b");
    expect(value).toContain("display: flex");
    expect(value).toContain("width: fit-content");
    expect(value).toContain("border-radius: 8px");
  });
});

describe("mobile filter chips", () => {
  it("renders counts as compact pills instead of square blocks", () => {
    const badge = rule(".m-chip b");
    expect(badge).toContain("display: inline-flex");
    expect(badge).toContain("height: 17px");
    expect(badge).toContain("min-width: 19px");
    expect(badge).toContain("border-radius: 999px");
  });

  it("lets chips size to their content and wraps to two columns on narrow screens", () => {
    expect(rule(".m-filter-row")).toContain("display: flex");
    expect(rule(".m-filter-row .m-chip")).toContain("flex: 1 0 auto");
    expect(css).toMatch(
      /@media \(max-width: 389px\) \{\s*\.m-filter-row \{\s*display: grid;\s*grid-template-columns: repeat\(2, minmax\(0, 1fr\)\);/
    );
  });
});

describe("iOS input zoom guard", () => {
  it("keeps mobile text inputs at 16px on iOS to prevent focus auto-zoom", () => {
    const block = css.match(/@supports \(-webkit-touch-callout: none\) \{[\s\S]*?\n\}/)?.[0] ?? "";
    expect(block).toContain(".m-field input");
    expect(block).toContain(".m-search-box input");
    expect(block).toContain(".m-form-row input");
    expect(block).toContain(".m-import-textarea");
    expect(block).toContain("font-size: 16px");
  });
});

describe("QR support cards on mobile", () => {
  it("keeps bare QR images at thumbnail size so the text column isn't squeezed", () => {
    const image = rule(".m-qr-card > img");
    expect(image).toContain("flex: 0 0 auto");
    expect(image).toContain("width: 108px");
    expect(image).toContain("height: 108px");
    expect(rule(".m-qr-card > div")).toContain("min-width: 0");
  });
});
