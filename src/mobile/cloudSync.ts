import { authApi } from "../api";
import type { AuthContextValue } from "./auth";
import { clearDraft } from "./cache";

let syncInFlight = false;
let cloudRestoreInFlight = false;

export function formatCloudTime(value: string | null | undefined): string {
  if (!value) return "尚未同步";
  return value.replace("T", " ").slice(0, 16);
}

export function formatCloudBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "—";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export async function syncToCloud(auth: AuthContextValue, force = false) {
  if (syncInFlight || auth.syncBusy) throw new Error("正在同步，请稍后再试。");
  syncInFlight = true;
  auth.setSyncBusy(true);
  try {
    const result = await authApi.syncUpload(
      auth.sync.version,
      "",
      force
    );
    auth.setSync(result.sync);
    window.dispatchEvent(new CustomEvent("funddesk:synced", { detail: { version: result.sync.version } }));
    clearDraft(auth.user.id);
    return result;
  } finally {
    syncInFlight = false;
    auth.setSyncBusy(false);
  }
}

export async function restoreCloudLatest(auth: AuthContextValue) {
  if (cloudRestoreInFlight || auth.syncBusy) throw new Error("正在同步，请稍后再试。");
  cloudRestoreInFlight = true;
  auth.setSyncBusy(true);
  try {
    const result = await authApi.syncDownload();
    auth.setSync(result.sync);
    clearDraft(auth.user.id);
    return result;
  } finally {
    cloudRestoreInFlight = false;
    auth.setSyncBusy(false);
  }
}

export async function restoreCloudBackup(auth: AuthContextValue, version: number) {
  if (cloudRestoreInFlight || auth.syncBusy) throw new Error("正在同步，请稍后再试。");
  cloudRestoreInFlight = true;
  auth.setSyncBusy(true);
  try {
    const result = await authApi.syncSnapshotRestore(version, auth.sync.version);
    auth.setSync(result.sync);
    clearDraft(auth.user.id);
    return result;
  } finally {
    cloudRestoreInFlight = false;
    auth.setSyncBusy(false);
  }
}
