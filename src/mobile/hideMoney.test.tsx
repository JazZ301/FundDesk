import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  MOBILE_HIDE_MONEY_KEY,
  useMobileHideMoney
} from "./hideMoney";

function VisibilityProbe({ label }: { label: string }) {
  const [hidden, toggle] = useMobileHideMoney();
  return (
    <button type="button" onClick={() => toggle()}>
      {label}:{hidden ? "hidden" : "shown"}
    </button>
  );
}

describe("global mobile money visibility", () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it("synchronises every mounted screen and persists the preference", () => {
    render(
      <>
        <VisibilityProbe label="dashboard" />
        <VisibilityProbe label="sip" />
      </>
    );

    fireEvent.click(screen.getByRole("button", { name: "dashboard:shown" }));

    expect(screen.getByRole("button", { name: "dashboard:hidden" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "sip:hidden" })).toBeInTheDocument();
    expect(localStorage.getItem(MOBILE_HIDE_MONEY_KEY)).toBe("1");
  });
});
