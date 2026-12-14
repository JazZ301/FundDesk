import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/mobile/mobile.css", "utf8");
const main = readFileSync("src/main.tsx", "utf8");
const index = readFileSync("index.html", "utf8");

describe("desktop browser portrait mode", () => {
  it("only applies when the desktop query parameter is present", () => {
    expect(main).toContain('new URLSearchParams(window.location.search).get("desktop") === "1"');
    expect(main).toContain("document.documentElement.dataset.desktopPortrait = \"1\"");
    expect(index).toContain('new URLSearchParams(location.search).get("desktop") === "1"');
  });

  it("centers the mobile app and login page at a portrait phone width", () => {
    expect(css).toContain('@media (min-width: 700px)');
    expect(css).toContain('html[data-desktop-portrait="1"] .m-app');
    expect(css).toContain('html[data-desktop-portrait="1"] .m-auth-page');
    expect(css).toContain("max-width: 430px");
    expect(css).toContain("margin: 0 auto");
  });
});
