import { afterEach, describe, expect, it, vi } from "vitest";
import {
  APP_SHARE_BODY,
  APP_SHARE_TITLE,
  APP_SHARE_URL,
  copyTextToClipboard,
  shareApp
} from "./appShare";

const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
const originalShare = Object.getOwnPropertyDescriptor(navigator, "share");
const originalExecCommand = Object.getOwnPropertyDescriptor(document, "execCommand");

function setNavigatorValue(key: "clipboard" | "share", value: unknown) {
  Object.defineProperty(navigator, key, { configurable: true, value });
}

afterEach(() => {
  if (originalClipboard) Object.defineProperty(navigator, "clipboard", originalClipboard);
  else Reflect.deleteProperty(navigator, "clipboard");
  if (originalShare) Object.defineProperty(navigator, "share", originalShare);
  else Reflect.deleteProperty(navigator, "share");
  if (originalExecCommand) Object.defineProperty(document, "execCommand", originalExecCommand);
  else Reflect.deleteProperty(document, "execCommand");
  vi.restoreAllMocks();
});

describe("app sharing helpers", () => {
  it("uses the Clipboard API when available", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    setNavigatorValue("clipboard", { writeText });

    await expect(copyTextToClipboard("分享文案")).resolves.toBe(true);
    expect(writeText).toHaveBeenCalledWith("分享文案");
  });

  it("falls back to execCommand when the Clipboard API rejects", async () => {
    setNavigatorValue("clipboard", { writeText: vi.fn().mockRejectedValue(new Error("denied")) });
    const execCommand = vi.fn().mockReturnValue(true);
    Object.defineProperty(document, "execCommand", { configurable: true, value: execCommand });

    await expect(copyTextToClipboard("备用复制")).resolves.toBe(true);
    expect(execCommand).toHaveBeenCalledWith("copy");
    expect(document.querySelector("textarea")).toBeNull();
  });

  it("passes title, description and official URL to the system share sheet", async () => {
    const share = vi.fn().mockResolvedValue(undefined);
    setNavigatorValue("share", share);

    await expect(shareApp()).resolves.toBe("shared");
    expect(share).toHaveBeenCalledWith({
      title: APP_SHARE_TITLE,
      text: APP_SHARE_BODY,
      url: APP_SHARE_URL
    });
  });

  it("distinguishes cancellation from other share failures", async () => {
    setNavigatorValue("share", vi.fn().mockRejectedValue({ name: "AbortError" }));
    await expect(shareApp()).resolves.toBe("cancelled");

    setNavigatorValue("share", vi.fn().mockRejectedValue(new Error("blocked")));
    await expect(shareApp()).resolves.toBe("failed");
  });

  it("reports unsupported environments without throwing", async () => {
    Reflect.deleteProperty(navigator, "share");
    await expect(shareApp()).resolves.toBe("unsupported");
  });
});
