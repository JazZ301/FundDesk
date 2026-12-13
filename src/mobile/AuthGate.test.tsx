import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, authApi } from "../api";
import AuthGate from "./AuthGate";

describe("AuthGate", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("does not open cached account data when the session cannot be verified", async () => {
    localStorage.setItem(
      "funddesk.mobile.user.v1",
      JSON.stringify({ id: 1, phoneMasked: "138****0000", status: 1 })
    );
    vi.spyOn(authApi, "me").mockRejectedValue(new ApiError("网络不可用", 0));

    render(<AuthGate />);

    expect(await screen.findByText(/手机号登录/)).toBeInTheDocument();
    expect(screen.queryByText("我的")).not.toBeInTheDocument();
    await waitFor(() => expect(authApi.me).toHaveBeenCalledOnce());
  });
});
