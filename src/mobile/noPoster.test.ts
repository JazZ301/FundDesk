/// <reference types="vite/client" />

import { describe, expect, it } from "vitest";

const sources = import.meta.glob("./**/*.{ts,tsx}", {
  query: "?raw",
  import: "default",
  eager: true
}) as Record<string, string>;

describe("mobile poster removal", () => {
  it("does not contain poster code or poster copy in mobile sources", () => {
    const violations = Object.entries(sources)
      .filter(([file]) => !file.endsWith("/releaseNotes.ts") && !file.endsWith("/noPoster.test.ts"))
      .filter(([, source]) => /(poster|海报)/i.test(source))
      .map(([file]) => file);

    expect(violations).toEqual([]);
  });
});
