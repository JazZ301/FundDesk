import { createContext, useContext } from "react";
import type { AuthPayload, AuthUser, SyncStatus } from "../api";

export type AuthContextValue = {
  user: AuthUser;
  sync: SyncStatus;
  offline: boolean;
  syncBusy: boolean;
  payload: AuthPayload;
  setSyncBusy: (busy: boolean) => void;
  refresh: () => Promise<void>;
  setSync: (sync: SyncStatus) => void;
  markDirty: () => void;
  signOut: () => Promise<void>;
};

export const AuthContext = createContext<AuthContextValue | null>(null);

export function useAuth(): AuthContextValue {
  const value = useContext(AuthContext);
  if (!value) throw new Error("AuthContext 尚未初始化");
  return value;
}

export function useOptionalAuth(): AuthContextValue | null {
  return useContext(AuthContext);
}
