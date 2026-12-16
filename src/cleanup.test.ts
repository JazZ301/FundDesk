import { describe, expect, it } from "vitest";
import { formatCleanupReport } from "./cleanup";

describe("formatCleanupReport", () => {
  it("returns a friendly empty message when nothing was cleaned", () => {
    expect(
      formatCleanupReport({ removedTempFiles: 0, removedCacheFiles: 0, truncatedLogs: 0, freedBytes: 0 })
    ).toBe("没有需要清理的无用文件。");
  });

  it("summarizes removed files and freed space", () => {
    expect(
      formatCleanupReport({
        removedTempFiles: 2,
        removedCacheFiles: 3,
        truncatedLogs: 1,
        freedBytes: 1.5 * 1024 * 1024
      })
    ).toBe("已清理 2 个残留临时文件、3 个过期缓存、1 个过大日志已精简，释放 1.50 MB。");
  });
});