import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, authApi, type AuthPayload, type RegistrationMode } from "../../api";
import AuthScreen from "./AuthScreen";

const authPayload = {
  user: {
    id: 1,
    phoneMasked: "138****0000",
    mustChangePassword: false,
    status: 1,
    createdAt: "2026-12-12 12:00:00",
    lastLoginAt: null,
    lastSyncAt: null
  },
  sync: {
    version: 0,
    syncedAt: null,
    syncedAtUnix: null,
    dirty: false,
    funds: 0,
    bytes: 0,
    snapshotCount: 0
  },
  mustChangePassword: false
} satisfies AuthPayload;

function mockConfig(mode: RegistrationMode) {
  (authApi.config as ReturnType<typeof vi.fn>).mockResolvedValue({ registrationMode: mode });
}

async function renderRegisterMode(mode: RegistrationMode) {
  vi.spyOn(authApi, "config").mockResolvedValue({ registrationMode: mode });
  const onAuthenticated = vi.fn();
  render(<AuthScreen onAuthenticated={onAuthenticated} />);
  await waitFor(() => expect(authApi.config).toHaveBeenCalled());
  if (mode !== "closed") {
    fireEvent.click(screen.getByRole("button", { name: "注册" }));
  }
  return onAuthenticated;
}

function fillPhoneAndPassword() {
  fireEvent.change(screen.getByPlaceholderText("请输入 11 位手机号"), {
    target: { value: "13800138000" }
  });
  fireEvent.change(screen.getByPlaceholderText("至少 6 位，由你自己设置"), {
    target: { value: "secret123" }
  });
}

function fillCommonFields() {
  fillPhoneAndPassword();
  fireEvent.click(screen.getByRole("checkbox"));
}

describe("AuthScreen registration mode", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.spyOn(authApi, "captcha").mockResolvedValue({ ticket: "ticket-1", image: "data:image/png;base64,x" });
    vi.spyOn(authApi, "register").mockResolvedValue(authPayload);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  it("hides the invite field and submits an empty invite code in open mode", async () => {
    await renderRegisterMode("open");

    expect(screen.queryByText("邀请码")).not.toBeInTheDocument();
    expect(screen.getByText("当前为开放注册，无需邀请码。")).toBeInTheDocument();
    await waitFor(() => expect(authApi.captcha).toHaveBeenCalledWith("register"));

    fillCommonFields();
    fireEvent.change(screen.getByPlaceholderText("5 位数字"), { target: { value: "12345" } });
    fireEvent.click(screen.getByRole("button", { name: "注册并登录" }));

    await waitFor(() => expect(authApi.register).toHaveBeenCalledWith(expect.objectContaining({
      inviteCode: ""
    })));
  });

  it("keeps invite validation and normalizes the code in invite mode", async () => {
    await renderRegisterMode("invite");
    await waitFor(() => expect(authApi.captcha).toHaveBeenCalledWith("register"));

    expect(screen.getByText("当前为邀请制注册，邀请码由管理员发放。")).toBeInTheDocument();
    fillCommonFields();
    fireEvent.change(screen.getByPlaceholderText("6 位字母或数字"), { target: { value: "ab-12cd" } });
    fireEvent.change(screen.getByPlaceholderText("5 位数字"), { target: { value: "12345" } });
    fireEvent.click(screen.getByRole("button", { name: "注册并登录" }));

    await waitFor(() => expect(authApi.register).toHaveBeenCalledWith(expect.objectContaining({
      inviteCode: "AB12CD"
    })));
  });

  it("shows the per-IP registration limit and refreshes the captcha", async () => {
    await renderRegisterMode("open");
    await waitFor(() => expect(authApi.captcha).toHaveBeenCalledWith("register"));
    vi.mocked(authApi.register).mockRejectedValueOnce(
      new ApiError(
        "当前网络最多注册 3 个账号，请使用已有账号登录或联系管理员。",
        429,
        "registration_ip_limit"
      )
    );

    fillCommonFields();
    fireEvent.change(screen.getByPlaceholderText("5 位数字"), { target: { value: "12345" } });
    fireEvent.click(screen.getByRole("button", { name: "注册并登录" }));

    await waitFor(() =>
      expect(
        screen.getByText("当前网络最多注册 3 个账号，请使用已有账号登录或联系管理员。")
      ).toBeInTheDocument()
    );
    await waitFor(() => expect(authApi.captcha).toHaveBeenCalledTimes(2));
  });

  it("disables registration and refreshes config when registration is closed", async () => {
    await renderRegisterMode("closed");

    const registerTab = screen.getByRole("button", { name: "注册" });
    expect(registerTab).toBeDisabled();
    expect(screen.getByText("当前暂未开放注册。")).toBeInTheDocument();

    const loginSpy = vi.spyOn(authApi, "login").mockRejectedValueOnce(
      new ApiError("当前暂未开放注册。", 403, "registration_closed")
    );
    mockConfig("open");
    fillPhoneAndPassword();
    fireEvent.click(screen.getAllByRole("button", { name: "登录" }).at(-1)!);

    await waitFor(() => expect(loginSpy).toHaveBeenCalledOnce());
    await waitFor(() => expect(authApi.config).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.getByRole("button", { name: "注册" })).not.toBeDisabled());
  });
});
