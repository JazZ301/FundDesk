import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AutoSyncUiState } from "./cloudAutoSync";

const mocks = vi.hoisted(() => ({
  resolve: vi.fn(() => Promise.resolve(null)),
  run: vi.fn(() => Promise.resolve(null)),
  state: null as AutoSyncUiState | null
}));

vi.mock("./cloudAutoSync", async () => {
  const actual = await vi.importActual<typeof import("./cloudAutoSync")>("./cloudAutoSync");
  return {
    ...actual,
    useAutoSyncState: () => mocks.state,
    runAutoSync: mocks.run,
    resolveAutoSyncConflict: mocks.resolve
  };
});

import CloudAutoSyncPanel from "./CloudAutoSyncPanel";
import { defaultAutoSyncState } from "./cloudAutoSync";

describe("CloudAutoSyncPanel", () => {
  afterEach(cleanup);

  beforeEach(() => {
    mocks.state = defaultAutoSyncState();
    mocks.resolve.mockClear();
    mocks.run.mockClear();
  });

  it("shows the latest sync status and manual check action", () => {
    mocks.state = {
      ...defaultAutoSyncState(),
      status: "pulled",
      syncedAt: "2026-12-19T22:18:00",
      lastAutoDate: "2026-12-19"
    };
    render(<CloudAutoSyncPanel />);
    expect(screen.getByText(/已从云端更新本地持仓/)).toBeInTheDocument();
    expect(screen.getByText(/上次同步 2026-12-19 22:18/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "立即检查" }));
    expect(mocks.run).toHaveBeenCalledWith("manual");
  });

  it("shows conflict choices and lets the user keep cloud or local", () => {
    mocks.state = {
      ...defaultAutoSyncState(),
      status: "conflict",
      conflict: {
        code: "both_changed",
        message: "本地与云端都有修改",
        localOnly: ["000001"],
        cloudOnly: ["000002"],
        changed: ["000003"],
        cloudVersion: 4,
        sipRevision: 2
      }
    };
    render(<CloudAutoSyncPanel />);
    expect(screen.getByText("本地与云端都有修改")).toBeInTheDocument();
    expect(screen.getByText(/仅本机 1 只（000001）/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "以云端为准（覆盖本机）" }));
    expect(mocks.resolve).toHaveBeenCalledWith("cloud");
    fireEvent.click(screen.getByRole("button", { name: "以本机为准（上传云端）" }));
    expect(mocks.resolve).toHaveBeenCalledWith("local");
  });

  it("blocks local override when the server gives no SIP conflict reason", () => {
    mocks.state = {
      ...defaultAutoSyncState(),
      status: "conflict",
      conflict: {
        code: "sip_snapshot_conflict",
        message: "基金 007339 已启用自动定投",
        localOnly: [],
        cloudOnly: [],
        changed: ["007339"],
        cloudVersion: 3,
        sipRevision: 5,
        fundCode: "007339"
      }
    };
    render(<CloudAutoSyncPanel />);
    expect(screen.getByRole("button", { name: "以本机为准（上传云端）" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "以云端为准（覆盖本机）" })).toBeEnabled();
  });

  it("allows local override for holding_changed SIP conflicts and explains the baseline", () => {
    mocks.state = {
      ...defaultAutoSyncState(),
      status: "conflict",
      conflict: {
        code: "sip_snapshot_conflict",
        message: "基金 007339 已启用自动定投",
        localOnly: [],
        cloudOnly: [],
        changed: ["007339"],
        cloudVersion: 3,
        sipRevision: 5,
        fundCode: "007339",
        reason: "holding_changed"
      }
    };
    render(<CloudAutoSyncPanel />);
    const localButton = screen.getByRole("button", { name: "以本机为准（上传云端）" });
    expect(localButton).toBeEnabled();
    expect(screen.getByText(/登记为云端定投底稿/)).toBeInTheDocument();
    fireEvent.click(localButton);
    expect(mocks.resolve).toHaveBeenCalledWith("local");
  });

  it("blocks local override when the local board removed a SIP-managed fund", () => {
    mocks.state = {
      ...defaultAutoSyncState(),
      status: "conflict",
      conflict: {
        code: "sip_snapshot_conflict",
        message: "基金 007339 已启用自动定投",
        localOnly: [],
        cloudOnly: ["007339"],
        changed: [],
        cloudVersion: 3,
        sipRevision: 5,
        fundCode: "007339",
        reason: "fund_removed"
      }
    };
    render(<CloudAutoSyncPanel />);
    expect(screen.getByRole("button", { name: "以本机为准（上传云端）" })).toBeDisabled();
    expect(screen.getByText(/删除无法用定投底稿表达/)).toBeInTheDocument();
  });
});
