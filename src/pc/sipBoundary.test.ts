/// <reference types="vite/client" />

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const sources = import.meta.glob("./**/*.{ts,tsx}", {
  query: "?raw",
  import: "default",
  eager: true
}) as Record<string, string>;

const production = Object.entries(sources)
  .filter(([file]) => !file.includes(".test."))
  .map(([file, source]) => ({ file, source }));

describe("PC SIP execution boundary", () => {
  it("keeps direct SIP write calls inside the PC adapter and forbids local execution", () => {
    const violations = production
      .filter(({ source }) =>
        /sip_worker|new Worker\s*\(|localStorage\.setItem\([^)]*schedule/i.test(source)
      )
      .map(({ file }) => file);
    expect(violations).toEqual([]);

    const directWrites = production
      .filter(({ file }) => !file.endsWith("planApi.ts"))
      .filter(({ source }) =>
        /from ["'][^"']*mobile\/|sipApi\.(?:preview|createPlan|revisePlan|pausePlan|resumePlan|stopPlan|notDebited)\b/.test(source)
      )
      .map(({ file }) => file);
    expect(directWrites).toEqual([]);
  });

  it("does not add a local SIP executor to the desktop host", () => {
    const cloud = readFileSync("src-tauri/src/cloud.rs", "utf8");
    const host = readFileSync("src-tauri/src/lib.rs", "utf8");
    expect(cloud).not.toMatch(/sip_worker|run_sip_worker|SipWorker/i);
    expect(host).not.toMatch(/sip_worker|run_sip_worker|SipWorker/i);
  });

  it("keeps PC SIP bridge calls on the frozen read/write/preview endpoints", () => {
    const planApi = readFileSync("src/pc/planApi.ts", "utf8");
    expect(planApi).toMatch(/sipApi\.plans\(\)/);
    expect(planApi).toMatch(/sipApi\.plan\(planId\)/);
    expect(planApi).toMatch(/sipApi\.batch\(planId, effectiveDate\)/);
    expect(planApi).toMatch(/sipApi\.preview\(payload\)/);
    expect(planApi).toMatch(/sipApi\.createPlan\(payload, idempotencyKey\)/);
    expect(planApi).toMatch(/sipApi\.revisePlan\(planId, payload\)/);
    expect(planApi).toMatch(/sipApi\.pausePlan\(planId, payload\)/);
    expect(planApi).toMatch(/sipApi\.resumePlan\(planId, payload\)/);
    expect(planApi).toMatch(/sipApi\.stopPlan\(planId, payload\)/);
    expect(planApi).toMatch(/sipApi\.notDebited\(planId, effectiveDate\)/);

    const cloud = readFileSync("src-tauri/src/cloud.rs", "utf8");
    expect(cloud).toMatch(/\/api\/sip\/plans"/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}\/batches\/\{date\}/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/preview/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}\/versions/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}\/pause/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}\/resume/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}\/stop/);
    expect(cloud).toMatch(/\/api\/sip\/plans\/\{plan_id\}\/batches\/\{date\}\/not-debited/);
    expect(cloud).toMatch(/Idempotency-Key/);
    expect(cloud).not.toMatch(/\/api\/sip\/holdings/);
    expect(cloud).not.toMatch(/\/internal\/admin\/sip-rollout/);
  });
});
