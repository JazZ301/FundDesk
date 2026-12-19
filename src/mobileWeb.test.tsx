import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cloudApi, type CloudAccountView } from "./api";
import { CloudSyncCard, MOBILE_PAGE, MobileWebCard } from "./mobileWeb";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn()
}));

const openUrlMock = vi.mocked(openUrl);

function account(version = 3): CloudAccountView {
  return {
    userId: 1,
    phoneMasked: "138****0000",
    status: 1,
    mustChangePassword: false,
    sync: {
      version,
      syncedAt: "2026-12-14T12:00:00",
      dirty: false,
      funds: 15,
      bytes: 1024,
      snapshotCount: 3
    }
  };
}

describe("desktop mobile web entry", () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it("shows the mobile address, QR code and free-use note", () => {
    render(<MobileWebCard icon={<span>icon</span>} />);

    expect(screen.getByText("fund.52310.cn")).toBeInTheDocument();
    expect(screen.getByAltText("手机网页版二维码")).toBeInTheDocument();
    expect(screen.getByText(/不使用手机端、不注册、不开启云同步/)).toBeInTheDocument();
  });

  it("opens the mobile edition in the default browser", async () => {
    const user = userEvent.setup();
    render(<MobileWebCard icon={<span>icon</span>} />);

    await user.click(screen.getByRole("button", { name: "打开手机网页版" }));

    await waitFor(() =>
      expect(openUrlMock).toHaveBeenCalledWith(`${MOBILE_PAGE}/?desktop=1`)
    );
  });

  it("opens the three-step home screen demo and warns against in-app browsers", async () => {
    const user = userEvent.setup();
    render(<MobileWebCard icon={<span>icon</span>} />);

    await user.click(screen.getByRole("button", { name: "添加到桌面演示" }));

    expect(await screen.findByRole("heading", { name: "添加到手机桌面" })).toBeInTheDocument();
    expect(screen.getByText("必须使用手机浏览器打开")).toBeInTheDocument();
    expect(screen.getByText(/不要使用微信、QQ 或其他 App 的内置浏览器/)).toBeInTheDocument();
    expect(screen.getByText("从桌面打开")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Android" }));
    expect(screen.getByText(/点 Chrome 右上角的 ⋮/)).toBeInTheDocument();
  });

  it("logs in with phone, password and captcha, then uploads the local board", async () => {
    const user = userEvent.setup();
    vi.spyOn(cloudApi, "session").mockResolvedValue(null);
    vi.spyOn(cloudApi, "captcha").mockResolvedValue({
      ticket: "ticket-1",
      image: "data:image/png;base64,test"
    });
    vi.spyOn(cloudApi, "login").mockResolvedValue(account(0));
    vi.spyOn(cloudApi, "upload").mockResolvedValue(account(8).sync);

    render(
      <CloudSyncCard
        icon={<span>icon</span>}
        onBoardChange={vi.fn()}
        onOpenCommunity={vi.fn()}
      />
    );

    expect(await screen.findByText("使用前必须先注册手机号账号")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "同步到云端" }));

    expect(await screen.findByText("登录云端账号")).toBeInTheDocument();
    await user.type(screen.getByLabelText("手机号"), "13800138000");
    await user.type(screen.getByLabelText("密码"), "secret123");
    await user.type(screen.getByLabelText("验证码"), "12345");
    await user.click(screen.getByRole("button", { name: "登录并同步" }));

    await waitFor(() =>
      expect(cloudApi.login).toHaveBeenCalledWith(
        "13800138000",
        "secret123",
        "ticket-1",
        "12345"
      )
    );
    await waitFor(() => expect(cloudApi.upload).toHaveBeenCalledWith(0, false));
    expect(await screen.findByText(/已同步到云端，版本 8/)).toBeInTheDocument();
  });

  it("asks before a desktop login replaces an existing cloud workspace", async () => {
    const user = userEvent.setup();
    vi.spyOn(cloudApi, "session").mockResolvedValue(null);
    vi.spyOn(cloudApi, "captcha").mockResolvedValue({
      ticket: "ticket-2",
      image: "data:image/png;base64,test"
    });
    vi.spyOn(cloudApi, "login").mockResolvedValue(account(5));
    vi.spyOn(cloudApi, "upload").mockResolvedValue(account(6).sync);

    render(
      <CloudSyncCard
        icon={<span>icon</span>}
        onBoardChange={vi.fn()}
        onOpenCommunity={vi.fn()}
      />
    );

    expect(await screen.findByText("使用前必须先注册手机号账号")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "同步到云端" }));
    await screen.findByText("登录云端账号");
    await user.type(screen.getByLabelText("手机号"), "13800138000");
    await user.type(screen.getByLabelText("密码"), "secret123");
    await user.type(screen.getByLabelText("验证码"), "12345");
    await user.click(screen.getByRole("button", { name: "登录并同步" }));

    expect(await screen.findByText("云端已有版本 5")).toBeInTheDocument();
    expect(cloudApi.upload).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "确认用本机覆盖" }));
    await waitFor(() => expect(cloudApi.upload).toHaveBeenCalledWith(5, false));
  });

  it("requires an explicit confirmation before overwriting a newer cloud version", async () => {
    const user = userEvent.setup();
    vi.spyOn(cloudApi, "session").mockResolvedValue(account(4));
    vi.spyOn(cloudApi, "upload")
      .mockRejectedValueOnce({
        message: "服务端已更新到版本 5，请确认后再覆盖。",
        status: 409,
        code: "version_conflict"
      })
      .mockResolvedValueOnce(account(6).sync);

    render(
      <CloudSyncCard
        icon={<span>icon</span>}
        onBoardChange={vi.fn()}
        onOpenCommunity={vi.fn()}
      />
    );

    expect(await screen.findByText("138****0000")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "同步到云端" }));

    expect(await screen.findByText("云端已有更新")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "用本机覆盖云端" }));

    await waitFor(() => expect(cloudApi.upload).toHaveBeenLastCalledWith(4, true));
    expect(await screen.findByText(/已同步到云端，版本 6/)).toBeInTheDocument();
  });

  it("jumps from the invite hint to the community settings", async () => {
    const user = userEvent.setup();
    const openCommunity = vi.fn();
    vi.spyOn(cloudApi, "session").mockResolvedValue(null);

    render(
      <CloudSyncCard
        icon={<span>icon</span>}
        onBoardChange={vi.fn()}
        onOpenCommunity={openCommunity}
      />
    );

    await user.click(await screen.findByRole("button", { name: "加管理员微信反馈" }));
    expect(openCommunity).toHaveBeenCalledOnce();
  });
});
