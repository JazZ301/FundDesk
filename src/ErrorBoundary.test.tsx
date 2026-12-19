import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import ErrorBoundary from "./ErrorBoundary";
import { api } from "./api";

vi.mock("./api", () => ({
  api: { logFrontend: vi.fn().mockResolvedValue(undefined) }
}));

function Broken(): JSX.Element {
  throw new Error("详情页数据异常");
}

describe("ErrorBoundary", () => {
  beforeEach(() => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    vi.mocked(api.logFrontend).mockClear();
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("shows a recoverable fallback instead of an empty dark page", async () => {
    render(
      <ErrorBoundary>
        <Broken />
      </ErrorBoundary>
    );
    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(screen.getByText("页面遇到错误")).toBeInTheDocument();
    expect(screen.getByText("详情页数据异常")).toBeInTheDocument();
    expect(screen.getByText(/我的 → 帮助与关于 → 查看错误日志/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重新加载" })).toBeInTheDocument();
    await waitFor(() => {
      expect(api.logFrontend).toHaveBeenCalled();
      const entries = vi.mocked(api.logFrontend).mock.calls[0][0];
      expect(entries[0].source).toBe("react.render");
      expect(entries[0].message).toBe("详情页数据异常");
    });
  });
});
