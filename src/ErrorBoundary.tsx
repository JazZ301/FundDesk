import { Component, type ErrorInfo, type ReactNode } from "react";
import { reportFrontendError } from "./errorLog";

type Props = { children: ReactNode };
type State = { error: Error | null };

/// 兜底整个页面的渲染异常：记录错误并显示可恢复的提示页，
/// 避免异常导致整棵 React 树卸载后只剩深色背景（看起来像“黑屏”且点击无反应）。
export default class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: unknown): State {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    reportFrontendError(
      "react.render",
      error,
      `组件调用栈:\n${info.componentStack ?? ""}`
    );
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const nativeDesktop =
      typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    const logPathHint = nativeDesktop
      ? "可在「设置 → 版本与存储 → 查看错误日志」中查看记录。"
      : "可在「我的 → 数据与备份 → 查看错误日志」中查看记录。";
    return (
      <div
        role="alert"
        style={{
          minHeight: "100vh",
          boxSizing: "border-box",
          display: "grid",
          placeItems: "center",
          padding: "24px",
          background: "var(--bg, #f3f5fb)",
          color: "var(--ink, #282a2e)",
          fontFamily: '"PingFang SC", "Microsoft YaHei UI", system-ui, sans-serif'
        }}
      >
        <div style={{ maxWidth: "420px", width: "100%", textAlign: "center" }}>
          <h1 style={{ fontSize: "18px", margin: "0 0 12px" }}>页面遇到错误</h1>
          <p style={{ fontSize: "13px", lineHeight: 1.6, color: "var(--muted, #6e7480)", margin: "0 0 16px" }}>
            错误信息已记录，重新加载后通常可以恢复，持仓数据不会丢失。{logPathHint}
          </p>
          <pre
            style={{
              margin: "0 0 20px",
              padding: "10px 12px",
              borderRadius: "8px",
              background: "var(--panel, #ffffff)",
              border: "1px solid var(--line, #dbe2f1)",
              fontSize: "12px",
              lineHeight: 1.5,
              whiteSpace: "pre-wrap",
              wordBreak: "break-word",
              textAlign: "left",
              maxHeight: "160px",
              overflow: "auto"
            }}
          >
            {error.message || String(error)}
          </pre>
          <button
            type="button"
            onClick={() => window.location.reload()}
            style={{
              padding: "9px 22px",
              borderRadius: "999px",
              border: "none",
              background: "var(--brand, #3d63d6)",
              color: "#ffffff",
              fontSize: "13px",
              cursor: "pointer"
            }}
          >
            重新加载
          </button>
        </div>
      </div>
    );
  }
}