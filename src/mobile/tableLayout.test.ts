import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/mobile/mobile.css", "utf8");

function block(selector: string): string {
  const start = css.indexOf(selector);
  expect(start).toBeGreaterThanOrEqual(0);
  return css.slice(start, css.indexOf("}", start));
}

describe("mobile fund table density", () => {
  it("keeps the name column and drag gutter compact", () => {
    const column = block(".m-fund-table .sticky-column {");
    expect(column).toMatch(/width:\s*164px/);
    expect(column).toMatch(/min-width:\s*164px/);
    expect(block(".m-fund-grip {")).toMatch(/width:\s*30px/);
  });

  it("uses compact name text and row height", () => {
    expect(block(".m-table-name b {")).toMatch(/font-size:\s*11\.5px/);
    expect(block(".m-fund-table td {")).toMatch(/height:\s*56px/);
  });
});
