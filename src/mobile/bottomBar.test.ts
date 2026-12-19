import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/mobile/mobile.css", "utf8");

function block(selector: string): string {
  const start = css.indexOf(selector);
  expect(start).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

describe("mobile bottom bars", () => {
  it("keeps the detail action bar inside its own box", () => {
    const bar = block(".m-detail-cta {");
    expect(bar).toContain("width: 100%");
    expect(bar).toContain("overflow: hidden");
    expect(bar).toContain("isolation: isolate");
    expect(block(".m-detail-cta .m-button {")).toMatch(/min-width:\s*0/);
  });

  it("keeps tab and button rows from forcing horizontal overflow", () => {
    expect(block(".m-tabbar {")).toContain("overflow: hidden");
    expect(block(".m-tab {")).toMatch(/min-width:\s*0/);
    expect(block(".m-button-row > .m-button {")).toMatch(/min-width:\s*0/);
    expect(block(".m-directory-row {")).toMatch(/min-width:\s*0/);
    expect(block(".m-directory-row {")).toContain("width: 100%");
  });
});
