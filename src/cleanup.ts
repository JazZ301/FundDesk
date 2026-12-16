import type { CleanupReport } from "./api";

export function formatStorageBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatCleanupReport(report: CleanupReport): string {
  const parts: string[] = [];
  if (report.removedTempFiles > 0) parts.push(`${report.removedTempFiles} 个残留临时文件`);
  if (report.removedCacheFiles > 0) parts.push(`${report.removedCacheFiles} 个过期缓存`);
  if (report.truncatedLogs > 0) parts.push(`${report.truncatedLogs} 个过大日志已精简`);
  if (parts.length === 0) return "没有需要清理的无用文件。";
  return `已清理 ${parts.join("、")}，释放 ${formatStorageBytes(report.freedBytes)}。`;
}