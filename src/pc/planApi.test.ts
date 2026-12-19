import { afterEach, describe, expect, it, vi } from "vitest";
import {
  sipApi,
  type SipBatchActionResponse,
  type SipPlanDetailResponse,
  type SipPlanPreviewResponse
} from "../api";
import { pcPlanApi } from "./planApi";

describe("PC SIP API adapter", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("routes web PC reads and frozen writes through the existing sipApi contracts", async () => {
    const detail = {} as unknown as SipPlanDetailResponse;
    const preview = {} as unknown as SipPlanPreviewResponse;
    const action = {} as unknown as SipBatchActionResponse;
    const plans = vi.spyOn(sipApi, "plans").mockResolvedValue({ asOfDate: "2026-12-18", plans: [] });
    const plan = vi.spyOn(sipApi, "plan").mockResolvedValue(detail);
    const batch = vi.spyOn(sipApi, "batch").mockResolvedValue({} as never);
    const previewSpy = vi.spyOn(sipApi, "preview").mockResolvedValue(preview);
    const create = vi.spyOn(sipApi, "createPlan").mockResolvedValue(detail);
    const revise = vi.spyOn(sipApi, "revisePlan").mockResolvedValue(detail);
    const pause = vi.spyOn(sipApi, "pausePlan").mockResolvedValue(detail);
    const resume = vi.spyOn(sipApi, "resumePlan").mockResolvedValue(detail);
    const stop = vi.spyOn(sipApi, "stopPlan").mockResolvedValue(detail);
    const notDebited = vi.spyOn(sipApi, "notDebited").mockResolvedValue(action);

    const createPayload = {
      fundCode: "900001",
      amount: "100",
      feeRate: "0.0015",
      schedule: {
        frequency: "daily" as const,
        weekday: null,
        day: null,
        startDate: "2026-12-18",
        endDate: null
      }
    };
    const revisePayload = {
      expectedRevision: 2,
      effectiveFrom: "2026-12-21",
      amount: "200",
      schedule: {
        frequency: "monthly" as const,
        weekday: null,
        day: 18,
        startDate: null,
        endDate: null
      }
    };

    await pcPlanApi.plans();
    await pcPlanApi.plan("sp_a/b");
    await pcPlanApi.batch("sp_a/b", "2026-12-18");
    await pcPlanApi.preview(createPayload);
    await pcPlanApi.createPlan(createPayload, "create-key-0001");
    await pcPlanApi.revisePlan("sp_a/b", revisePayload);
    await pcPlanApi.pausePlan("sp_a/b", { expectedRevision: 3 });
    await pcPlanApi.resumePlan("sp_a/b", {
      expectedRevision: 4,
      effectiveFrom: "2026-12-20"
    });
    await pcPlanApi.stopPlan("sp_a/b", { expectedRevision: 5 });
    await pcPlanApi.notDebited("sp_a/b", "2026-12-18");

    expect(plans).toHaveBeenCalledWith();
    expect(plan).toHaveBeenCalledWith("sp_a/b");
    expect(batch).toHaveBeenCalledWith("sp_a/b", "2026-12-18");
    expect(previewSpy).toHaveBeenCalledWith(createPayload);
    expect(create).toHaveBeenCalledWith(createPayload, "create-key-0001");
    expect(revise).toHaveBeenCalledWith("sp_a/b", revisePayload);
    expect(pause).toHaveBeenCalledWith("sp_a/b", { expectedRevision: 3 });
    expect(resume).toHaveBeenCalledWith("sp_a/b", {
      expectedRevision: 4,
      effectiveFrom: "2026-12-20"
    });
    expect(stop).toHaveBeenCalledWith("sp_a/b", { expectedRevision: 5 });
    expect(notDebited).toHaveBeenCalledWith("sp_a/b", "2026-12-18");
  });
});
