import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { afterEach, describe, expect, it, vi } from "vitest";
import { APP_SHARE_BODY, APP_SHARE_COPY, APP_SHARE_TITLE, APP_SHARE_URL } from "./appShare";
import ShareAppDialog from "./ShareAppDialog";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn()
}));

const openUrlMock = vi.mocked(openUrl);
const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const originalShare = Object.getOwnPropertyDescriptor(navigator, "share");

function restoreNavigator() {
  if (originalClipboard) Object.defineProperty(navigator, "clipboard", originalClipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
  if (originalShare) Object.defineProperty(navigator, "share", originalShare);
  else Reflect.deleteProperty(navigator, "share");
}

afterEach(() => {
  cleanup();
  restoreNavigator();
  vi.clearAllMocks();
});

describe("desktop share dialog", () => {
  it("shows the official QR code and copies the complete message or link", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    render(<ShareAppDialog onClose={vi.fn()} />);

    expect(screen.getByRole("dialog", { name: "分享基金看板" })).toBeInTheDocument();
    expect(screen.getByAltText("基金看板官网二维码")).toBeInTheDocument();
    expect(screen.getByLabelText("分享文案")).toHaveValue(APP_SHARE_COPY);

    await user.click(screen.getByRole("button", { name: "复制分享文案" }));
    expect(writeText).toHaveBeenCalledWith(APP_SHARE_COPY);
    expect(await screen.findByRole("status")).toHaveTextContent("打开微信或 QQ 群，粘贴并发送即可");

    await user.click(screen.getByRole("button", { name: "复制链接" }));
    expect(writeText).toHaveBeenLastCalledWith(APP_SHARE_URL);
    expect(await screen.findByRole("status")).toHaveTextContent("官网链接已复制");
  });

  it("opens the system share sheet when the desktop supports it", async () => {
    const user = userEvent.setup();
    const share = vi.fn().mockResolvedValue(undefined);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    Object.defineProperty(navigator, "share", { configurable: true, value: share });
    render(<ShareAppDialog onClose={vi.fn()} />);

    await user.click(screen.getByRole("button", { name: "系统分享" }));

    await waitFor(() => expect(share).toHaveBeenCalledWith({
      title: APP_SHARE_TITLE,
      text: APP_SHARE_BODY,
      url: APP_SHARE_URL
    }));
    expect(screen.getByRole("status")).toHaveTextContent("已打开系统分享");
  });

  it("opens the official site in the default browser", async () => {
    const user = userEvent.setup();
    openUrlMock.mockResolvedValue(undefined);
    render(<ShareAppDialog onClose={vi.fn()} />);

    await user.click(screen.getByRole("button", { name: "打开官网" }));

    await waitFor(() => expect(openUrlMock).toHaveBeenCalledWith(APP_SHARE_URL));
    expect(screen.getByRole("status")).toHaveTextContent("已在浏览器打开官网");
  });
});
