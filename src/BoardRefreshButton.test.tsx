import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BoardRefreshButton } from "./App";
import { api } from "./api";

describe("BoardRefreshButton", () => {
  afterEach(() => {
    cleanup();
  });

  it("shows the countdown inside the refresh button and refreshes on click", async () => {
    vi.spyOn(api, "boardRefreshRemaining").mockResolvedValue(14);
    const onRefresh = vi.fn(async () => {});

    render(<BoardRefreshButton interval={10} refreshing={false} onRefresh={onRefresh} />);

    const button = screen.getByRole("button", { name: /刷新/ });
    await waitFor(() => expect(button).toHaveTextContent("14 秒"));
    expect(button).toHaveTextContent("刷新");

    fireEvent.click(button);
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });

  it("shows the busy state and disables the button while a refresh is running", async () => {
    vi.spyOn(api, "boardRefreshRemaining").mockResolvedValue(null);

    render(<BoardRefreshButton interval={10} refreshing={false} onRefresh={vi.fn(async () => {})} />);

    const button = await screen.findByRole("button", { name: /刷新中/ });
    expect(button).toBeDisabled();
    expect(button).toHaveTextContent("刷新中…");
  });

  it("keeps the plain refresh button when the countdown is unavailable", async () => {
    vi.spyOn(api, "boardRefreshRemaining").mockRejectedValue(new Error("unavailable"));
    const onRefresh = vi.fn(async () => {});

    render(<BoardRefreshButton interval={10} refreshing={false} onRefresh={onRefresh} />);

    const button = screen.getByRole("button", { name: "刷新" });
    await waitFor(() => expect(api.boardRefreshRemaining).toHaveBeenCalled());
    expect(button).toBeEnabled();
    expect(button).toHaveTextContent(/^刷新$/);
    expect(button).not.toHaveTextContent("秒");
  });
});
