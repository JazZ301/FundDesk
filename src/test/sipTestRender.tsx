import type { ReactNode } from "react";
import { vi } from "vitest";
import type { AuthPayload, BoardView, SyncStatus } from "../api";
import { AuthContext, type AuthContextValue } from "../mobile/auth";
import { MobileContext, type MobileContextValue } from "../mobile/context";
import { SipProvider } from "../mobile/sipContext";

export function testBoard(): BoardView {
  return {
    rows: [{
      code: "900001",
      name: "示例成长混合A",
      kind: "混合型",
      groups: [],
      shares: 934.03,
      value: 1200,
      estimateRate: 0.5,
      dayProfit: 6,
      estimateFresh: true,
      hasObservation: false
    }],
    summary: {
      holdingCount: 1,
      coveredCount: 1,
      costCount: 1,
      profitCount: 1,
      estimatedCount: 0,
      publishedCount: 1,
      missingCount: 0,
      exclusions: [],
      estimateHealth: {
        marketClosure: null,
        afterClose: false,
        trading: true,
        navFailedCount: 0,
        freshCount: 1,
        staleCount: 0,
        failedCount: 0,
        missingCount: 0
      }
    },
    counts: { all: 1, holding: 1, macd: 0, red: 0, snapshots: 1 },
    settings: {
      theme: "light",
      refreshInterval: 30,
      menuBarVisible: true,
      menuBarItems: ["points", "rate", "dayProfit"]
    },
    columns: ["code", "name", "value"],
    visibleColumns: ["code", "name", "value"],
    detailTabs: ["estimate"],
    dataDir: "",
    updatedAt: "2026-12-18 10:00:00"
  };
}

function testSync(): SyncStatus {
  return {
    version: 4,
    syncedAt: "2026-12-18T10:00:00",
    syncedAtUnix: 1_766_000_400,
    dirty: false,
    funds: 1,
    bytes: 2048,
    snapshotCount: 2
  };
}

export function testAuth(
  userId: number | null = 1,
  overrides: Partial<AuthContextValue> = {}
): AuthContextValue | null {
  if (!userId) return null;
  const user = {
    id: userId,
    phoneMasked: "138****0000",
    mustChangePassword: false,
    status: 1,
    createdAt: "2026-12-01T10:00:00",
    lastLoginAt: "2026-12-18T09:00:00",
    lastSyncAt: "2026-12-18T10:00:00"
  };
  const sync = testSync();
  const payload: AuthPayload = { user, sync, mustChangePassword: false };
  return {
    user,
    sync,
    offline: false,
    syncBusy: false,
    payload,
    setSyncBusy: vi.fn(),
    refresh: vi.fn(async () => {}),
    setSync: vi.fn(),
    markDirty: vi.fn(),
    signOut: vi.fn(async () => {}),
    ...overrides
  };
}

export function testMobileContext(
  overrides: Partial<MobileContextValue> = {}
): MobileContextValue {
  return {
    board: testBoard(),
    indices: { quotes: [], checkedAt: null, failed: false, incomplete: false },
    asianIndices: [],
    loading: false,
    refreshing: false,
    error: "",
    updateBoard: vi.fn(),
    refresh: vi.fn(async () => {}),
    push: vi.fn(),
    back: vi.fn(),
    selectTab: vi.fn(),
    toast: vi.fn(),
    syncNoticeVersion: 0,
    syncReminderDismissed: false,
    dismissSyncReminder: vi.fn(),
    showSyncReminder: vi.fn(),
    draftRecoveryPending: false,
    openDraftRecovery: vi.fn(),
    ...overrides
  };
}

export function SipTestProviders({
  auth,
  mobile,
  children
}: {
  auth: AuthContextValue | null;
  mobile?: MobileContextValue;
  children: ReactNode;
}) {
  const content = (
    <MobileContext.Provider value={mobile ?? testMobileContext()}>
      {children}
    </MobileContext.Provider>
  );
  if (!auth) return content;
  return (
    <AuthContext.Provider value={auth}>
      <SipProvider>{content}</SipProvider>
    </AuthContext.Provider>
  );
}
