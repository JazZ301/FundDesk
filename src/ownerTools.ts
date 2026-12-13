import { useSyncExternalStore } from "react";

export const OWNER_TOOLS_STORAGE_KEY = "funddesk.desktop.ownerTools.v1";
export const OWNER_TOOLS_REQUIRED_TAPS = 6;
const TAP_WINDOW_MS = 2000;

const listeners = new Set<() => void>();
let enabled = readStored();
let tapCount = 0;
let tapTimer: ReturnType<typeof setTimeout> | null = null;

function readStored(): boolean {
  try {
    return window.localStorage.getItem(OWNER_TOOLS_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function clearTapTimer() {
  if (tapTimer) {
    clearTimeout(tapTimer);
    tapTimer = null;
  }
}

function emit() {
  listeners.forEach((listener) => listener());
}

export function ownerToolsEnabled(): boolean {
  return enabled;
}

export function setOwnerToolsEnabled(next: boolean) {
  enabled = next;
  try {
    window.localStorage.setItem(OWNER_TOOLS_STORAGE_KEY, next ? "1" : "0");
  } catch {
    // The in-memory switch still works when storage is unavailable.
  }
  emit();
}

/**
 * Counts one tap on the hidden trigger. Returns the new state when the sixth
 * tap completes a toggle, otherwise null.
 */
export function tapOwnerToolsTrigger(): boolean | null {
  tapCount += 1;
  clearTapTimer();
  if (tapCount < OWNER_TOOLS_REQUIRED_TAPS) {
    tapTimer = setTimeout(() => {
      tapCount = 0;
      tapTimer = null;
    }, TAP_WINDOW_MS);
    return null;
  }
  tapCount = 0;
  const next = !enabled;
  setOwnerToolsEnabled(next);
  return next;
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useOwnerTools(): boolean {
  return useSyncExternalStore(subscribe, ownerToolsEnabled, ownerToolsEnabled);
}

export function resetOwnerToolsForTest() {
  clearTapTimer();
  tapCount = 0;
  enabled = readStored();
  emit();
}
