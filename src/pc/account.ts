import {
  ApiError,
  authApi,
  cloudApi,
  isNative,
  sipApi,
  type AuthConfig,
  type AuthPayload,
  type BoardView,
  type CloudAccountView,
  type CloudCommandError,
  type CloudSessionStateView,
  type CloudSyncView,
  type CloudWorkspaceView,
  type RegistrationMode,
  type SipCapability,
  type SyncStatus
} from "../api";

export const PC_CONSENT_VERSION = "2026-12-11";

export type PcSyncStatus = {
  version: number;
  syncedAt: string | null;
  dirty: boolean;
  funds: number;
  bytes: number;
  snapshotCount: number;
};

export type PcAccount = {
  userId: number;
  phoneMasked: string;
  status: number;
  mustChangePassword: boolean;
  sync: PcSyncStatus;
};

export type PcCloudWorkspace = {
  board: BoardView | null;
  sync: PcSyncStatus;
};

export type PcSessionState =
  | { state: "authenticated"; account: PcAccount }
  | { state: "anonymous" }
  | { state: "expired"; message?: string }
  | { state: "disabled"; message?: string };

export type PcAccountError = {
  message: string;
  status: number;
  code: string;
  captchaRequired: boolean;
};

export type PcLoginPayload = {
  phone: string;
  password: string;
  captchaTicket?: string;
  captcha?: string;
};

export type PcRegisterPayload = {
  phone: string;
  password: string;
  inviteCode: string;
  captchaTicket: string;
  captcha: string;
  consentVersion: string;
};

function normalizeSync(sync: PcSyncStatus | CloudSyncView | SyncStatus): PcSyncStatus {
  return {
    version: sync.version,
    syncedAt: sync.syncedAt ?? null,
    dirty: Boolean(sync.dirty),
    funds: sync.funds,
    bytes: sync.bytes,
    snapshotCount: sync.snapshotCount
  };
}

function fromCloudAccount(view: CloudAccountView): PcAccount {
  return {
    userId: view.userId,
    phoneMasked: view.phoneMasked,
    status: view.status,
    mustChangePassword: Boolean(view.mustChangePassword),
    sync: normalizeSync(view.sync)
  };
}

function fromAuthPayload(payload: AuthPayload): PcAccount {
  return {
    userId: payload.user.id,
    phoneMasked: payload.user.phoneMasked,
    status: payload.user.status,
    mustChangePassword: Boolean(payload.mustChangePassword || payload.user.mustChangePassword),
    sync: normalizeSync(payload.sync)
  };
}

export function parsePcError(reason: unknown): PcAccountError {
  if (reason instanceof ApiError) {
    return {
      message: reason.message,
      status: reason.status,
      code: reason.code,
      captchaRequired: reason.captchaRequired
    };
  }
  if (typeof reason === "string") {
    try {
      const parsed = JSON.parse(reason) as unknown;
      if (parsed && typeof parsed === "object") return parsePcError(parsed);
    } catch {
      // Plain-text command errors are shown as-is.
    }
    const message = reason.trim();
    return {
      message: message || "操作失败，请稍后重试。",
      status: 0,
      code: "",
      captchaRequired: false
    };
  }
  if (reason && typeof reason === "object") {
    const value = reason as CloudCommandError & {
      captcha_required?: boolean;
      error?: unknown;
    };
    const message = typeof value.message === "string" && value.message.trim()
      ? value.message.trim()
      : typeof value.error === "string" && value.error.trim()
        ? value.error.trim()
        : "操作失败，请稍后重试。";
    return {
      message,
      status: typeof value.status === "number" ? value.status : 0,
      code: typeof value.code === "string" ? value.code : "",
      captchaRequired: Boolean(value.captchaRequired ?? value.captcha_required)
    };
  }
  return {
    message: "操作失败，请稍后重试。",
    status: 0,
    code: "",
    captchaRequired: false
  };
}

export function isPcUnauthorized(reason: unknown): boolean {
  const error = parsePcError(reason);
  return error.code === "unauthorized" || (error.status === 401 && error.code !== "captcha_required");
}

export function isPcAccountDisabled(reason: unknown): boolean {
  const error = parsePcError(reason);
  return error.status === 403
    && (
      error.code === "account_disabled"
      || error.code === "device_disabled"
      || /账号已停用|设备已被停用/.test(error.message)
    );
}

export function isPcNetworkError(reason: unknown): boolean {
  const error = parsePcError(reason);
  return error.status === 0
    && (
      error.code === "network"
      || /网络|无法连接|Failed to fetch|Load failed|请求超时|timeout|network|connection/i.test(error.message)
      || (typeof navigator !== "undefined" && navigator.onLine === false)
    );
}

function isNotSynced(reason: unknown): boolean {
  const error = parsePcError(reason);
  return error.status === 404 && error.code === "not_synced";
}

async function nativeSessionState(): Promise<PcSessionState> {
  const result = await cloudApi.sessionState();
  return mapCloudSession(result);
}

function mapCloudSession(result: CloudSessionStateView): PcSessionState {
  if (result.state === "authenticated" && result.account) {
    return { state: "authenticated", account: fromCloudAccount(result.account) };
  }
  if (result.state === "expired") {
    return { state: "expired", message: result.message };
  }
  if (result.state === "disabled") {
    return { state: "disabled", message: result.message };
  }
  return { state: "anonymous" };
}

async function webSessionState(): Promise<PcSessionState> {
  try {
    const payload = await authApi.me();
    return { state: "authenticated", account: fromAuthPayload(payload) };
  } catch (reason) {
    const error = parsePcError(reason);
    if (error.status === 401 || error.code === "unauthorized") {
      const expired = /过期|不存在/.test(error.message);
      return expired
        ? { state: "expired", message: error.message }
        : { state: "anonymous" };
    }
    if (isPcAccountDisabled(reason)) {
      return { state: "disabled", message: error.message };
    }
    throw reason;
  }
}

async function webWorkspace(): Promise<PcCloudWorkspace> {
  try {
    const result = await authApi.syncDownload();
    return {
      board: result.board,
      sync: normalizeSync(result.sync)
    };
  } catch (reason) {
    if (!isNotSynced(reason)) throw reason;
    const status = await authApi.syncStatus();
    return {
      board: null,
      sync: normalizeSync(status.sync)
    };
  }
}

async function nativeWorkspace(): Promise<PcCloudWorkspace> {
  const result: CloudWorkspaceView = await cloudApi.workspace();
  return {
    board: result.board,
    sync: normalizeSync(result.sync)
  };
}

export const pcAccountApi = {
  async config(): Promise<AuthConfig> {
    return isNative ? cloudApi.config() : authApi.config();
  },

  async captcha(purpose: "login" | "register" = "login") {
    return isNative ? cloudApi.captcha(purpose) : authApi.captcha(purpose);
  },

  async login(payload: PcLoginPayload): Promise<PcAccount> {
    if (isNative) {
      const account = await cloudApi.login(
        payload.phone,
        payload.password,
        payload.captchaTicket ?? "",
        payload.captcha ?? ""
      );
      return fromCloudAccount(account);
    }
    return fromAuthPayload(await authApi.login(payload));
  },

  async register(payload: PcRegisterPayload): Promise<PcAccount> {
    if (isNative) {
      return fromCloudAccount(await cloudApi.register(payload));
    }
    return fromAuthPayload(await authApi.register(payload));
  },

  async session(): Promise<PcSessionState> {
    return isNative ? nativeSessionState() : webSessionState();
  },

  async logout(): Promise<void> {
    if (isNative) {
      await cloudApi.logout();
      return;
    }
    await authApi.logout();
  },

  async cloudWorkspace(): Promise<PcCloudWorkspace> {
    return isNative ? nativeWorkspace() : webWorkspace();
  },

  async sipCapability(): Promise<SipCapability> {
    return isNative ? cloudApi.sipCapability() : sipApi.capability();
  }
};

export function registrationMode(value: unknown): RegistrationMode {
  return value === "invite" || value === "closed" ? value : "open";
}
