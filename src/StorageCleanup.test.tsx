import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import * as appShare from "./appShare";
import StorageCleanup from "./StorageCleanup";

describe("StorageCleanup", () => {
  beforeEach(() => {
    vi.spyOn(api, "cleanupUselessFiles").mockResolvedValue({
      removedTempFiles: 2,
      removedCacheFiles: 3,
      truncatedLogs: 1,
      freedBytes: 456789
    });
    vi.spyOn(api, "readFrontendLog").mockResolvedValue("2026-12-16 [error] boom\n");
    vi.spyOn(appShare, "copyTextToClipboard").mockResolvedValue(true);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("shows the cleanup report and keeps log loading on the log button", async () => {
    let resolveLog!: (value: string) => void;
    vi.spyOn(api, "readFrontendLog").mockReturnValue(new Promise((resolve) => { resolveLog = resolve; }));
    render(<StorageCleanup icon={<span />} />);

    const cleanupButton = screen.getByRole("button", { name: "清理无用文件" });
    const logButton = screen.getByRole("button", { name: "查看错误日志" });
    fireEvent.click(logButton);

    expect(screen.getByRole("button", { name: "查看错误日志" })).toBeDisabled();
    expect(cleanupButton).toBeDisabled();
    expect(screen.getByText("正在读取错误日志…")).toBeInTheDocument();
    expect(screen.queryByText("正在清理无用文件…")).not.toBeInTheDocument();

    resolveLog("2026-12-16 [error] boom\n");
    expect(await screen.findByText(/boom/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "复制日志" }));
    await waitFor(() => expect(appShare.copyTextToClipboard).toHaveBeenCalledWith("2026-12-16 [error] boom"));
    expect(await screen.findByText("错误日志已复制到剪贴板。")).toBeInTheDocument();

    // 清理会收起之前展开的旧日志，结果留在清理卡片里。
    fireEvent.click(cleanupButton);
    await waitFor(() => {
      expect(screen.getByRole("status")).toHaveTextContent(
        "已清理 2 个残留临时文件、3 个过期缓存、1 个过大日志已精简，释放 446.1 KB。"
      );
    });
    expect(screen.queryByText(/boom/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "复制日志" })).not.toBeInTheDocument();
  });

  it("tells the user when there is no error log yet", async () => {
    vi.spyOn(api, "readFrontendLog").mockResolvedValue("   \n");
    render(<StorageCleanup icon={<span />} />);

    fireEvent.click(screen.getByRole("button", { name: "查看错误日志" }));
    expect(await screen.findByText("暂无错误记录。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "复制日志" })).not.toBeInTheDocument();
  });

  it("reports copy failures without claiming success", async () => {
    vi.spyOn(appShare, "copyTextToClipboard").mockResolvedValue(false);
    render(<StorageCleanup icon={<span />} />);

    fireEvent.click(screen.getByRole("button", { name: "查看错误日志" }));
    await screen.findByText(/boom/);
    fireEvent.click(screen.getByRole("button", { name: "复制日志" }));
    expect(await screen.findByText("复制失败，请选中日志后手动复制。")).toBeInTheDocument();
    expect(screen.queryByText("错误日志已复制到剪贴板。")).not.toBeInTheDocument();
  });

  it("surfaces backend errors", async () => {
    vi.spyOn(api, "cleanupUselessFiles").mockRejectedValue(new Error("磁盘只读"));
    render(<StorageCleanup icon={<span />} />);

    fireEvent.click(screen.getByRole("button", { name: "清理无用文件" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("磁盘只读");
  });
});