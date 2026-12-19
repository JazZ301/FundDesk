import { describe, expect, it } from "vitest";
import { ApiError } from "../api";
import {
  isPcAccountDisabled,
  isPcNetworkError,
  parsePcError,
  registrationMode
} from "./account";

describe("PC account error normalization", () => {
  it("understands web ApiError and desktop command error shapes", () => {
    const web = parsePcError(new ApiError("请输入正确的验证码。", 401, "captcha_required", true));
    expect(web).toMatchObject({
      message: "请输入正确的验证码。",
      status: 401,
      code: "captcha_required",
      captchaRequired: true
    });

    const desktop = parsePcError(JSON.stringify({
      message: "账号已停用，请联系管理员。",
      status: 403,
      code: "account_disabled",
      captchaRequired: false
    }));
    expect(desktop.status).toBe(403);
    expect(isPcAccountDisabled(desktop)).toBe(true);
  });

  it("treats desktop and fetch network failures as offline rather than permission errors", () => {
    expect(isPcNetworkError({
      message: "无法连接云端服务，请检查网络后重试：error sending request",
      status: 0,
      code: "network"
    })).toBe(true);
    expect(isPcNetworkError(new TypeError("Failed to fetch"))).toBe(true);
    expect(isPcNetworkError(new ApiError("登录已过期", 401, "unauthorized"))).toBe(false);
  });

  it("normalizes unknown registration modes defensively", () => {
    expect(registrationMode("invite")).toBe("invite");
    expect(registrationMode("closed")).toBe("closed");
    expect(registrationMode(undefined)).toBe("open");
  });
});
