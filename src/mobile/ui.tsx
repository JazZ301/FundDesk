import { useEffect, useRef, type ReactNode } from "react";

const ICONS: Record<string, string[]> = {
  dashboard: ["M4 13h6V4H4v9Zm0 7h6v-5H4v5Zm10 0h6v-9h-6v9Zm0-16v5h6V4h-6Z"],
  market: ["M3 20h18M5 17v-5h3v5H5Zm5.5 0V6h3v11h-3Zm5.5 0V9h3v8h-3Z"],
  futures: ["M2 12h3l2-5 3 10 3-14 3 18 3-12 2 3h2"],
  me: ["M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-7 8a7 7 0 0 1 14 0"],
  refresh: ["M20 6v5h-5", "M20 11a8 8 0 1 0 .2 4"],
  search: ["M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16Z", "m17 17 4 4"],
  plus: ["M12 5v14M5 12h14"],
  back: ["m15 18-6-6 6-6"],
  next: ["m9 18 6-6-6-6"],
  more: ["M5 12h.01M12 12h.01M19 12h.01"],
  eye: ["M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6S2 12 2 12Z", "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z"],
  eyeOff: ["m3 3 18 18", "M10.6 10.6a2 2 0 0 0 2.8 2.8", "M9.9 5.2A10.8 10.8 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-2.1 2.8M6.6 6.6C3.6 8.4 2 12 2 12s3.5 7 10 7c1.7 0 3.2-.5 4.5-1.2"],
  table: ["M3 5h18v14H3zM3 10h18M3 14.5h18M9 5v14"],
  cards: ["M4 5h7v6H4zM13 5h7v6h-7zM4 13h7v6H4zM13 13h7v6h-7z"],
  sliders: ["M4 7h16M4 17h16M8 4v6M16 14v6"],
  sort: ["M8 5v14m0 0-3-3m3 3 3-3M16 19V5m0 0-3 3m3-3 3 3"],
  edit: ["M4 20h4l11-11-4-4L4 16v4Z", "m13.5 6.5 4 4"],
  trash: ["M4 7h16M9 7V4h6v3M7 7l1 13h8l1-13M10 11v5M14 11v5"],
  group: ["M8 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm8 2a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5ZM2 20a6 6 0 0 1 12 0m2 0a5 5 0 0 0-3-4.6M18 20a4 4 0 0 0-2-3.4"],
  temperature: ["M14 14.8V5a2 2 0 1 0-4 0v9.8a4 4 0 1 0 4 0Z", "M12 9v7"],
  download: ["M12 3v12m0 0 4-4m-4 4-4-4M5 21h14"],
  upload: ["M12 21V9m0 0 4 4m-4-4-4 4M5 3h14"],
  share: ["M12 16V4m0 0 4 4m-4-4L8 8", "M5 12v8h14v-8"],
  settings: ["M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z", "M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2.8 2.8-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.6v.2h-4v-.2a1.7 1.7 0 0 0-1-1.6 1.7 1.7 0 0 0-1.9.3l-.1.1L4.2 17l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.6-1H2.8v-4H3a1.7 1.7 0 0 0 1.6-1 1.7 1.7 0 0 0-.3-1.9L4.2 7 7 4.2l.1.1A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.6v-.2h4V3a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1L19.8 7l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.6 1h.2v4H21a1.7 1.7 0 0 0-1.6 1Z"],
  theme: ["M12 21a9 9 0 1 1 9-9c0 2-1.5 3-3 3h-2a2 2 0 0 0-2 2c0 .6.3 1 .3 2 0 1.1-1 2-2.3 2Z", "M7 11h.01M10 7h.01M15 7h.01"],
  timer: ["M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z", "M12 9v5l3 2M9 2h6"],
  info: ["M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20Z", "M12 11v6M12 7h.01"],
  shield: ["m12 3-8 3v6c0 5 3.5 8 8 9 4.5-1 8-4 8-9V6l-8-3Z", "M12 8v5M12 16h.01"],
  chat: ["M21 11a8 8 0 0 1-8 8H7l-4 2v-6a8 8 0 0 1 8-12h2a8 8 0 0 1 8 8Z", "M8 11h.01M12 11h.01M16 11h.01"],
  heart: ["M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.6l-1-1a5.5 5.5 0 0 0-7.8 7.8l1 1L12 21l7.8-7.6 1-1a5.5 5.5 0 0 0 0-7.8Z"],
  guide: ["M12 6C9 4 6 4 3 5v14c3-1 6-1 9 1 3-2 6-2 9-1V5c-3-1-6-1-9 1Zm0 0v14", "M6 8l3 1M6 12l3 1M18 8l-3 1M18 12l-3 1"],
  widget: ["M3 4h18v16H3zM7 8h4v8H7zM14 8h3M14 12h3M14 16h3"],
  external: ["M14 4h6v6M20 4l-9 9", "M18 13v7H4V6h7"],
  rotate: ["M8 3h8a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z", "M3 9v6M21 9v6"],
  check: ["m5 12 4 4L19 6"],
  close: ["M6 6l12 12M18 6 6 18"],
  warning: ["M12 3 2.8 20h18.4L12 3Z", "M12 9v5M12 17h.01"],
  up: ["m6 15 6-6 6 6"],
  down: ["m6 9 6 6 6-6"],
  grip: ["M8 6h.01M8 12h.01M8 18h.01M16 6h.01M16 12h.01M16 18h.01"],
  folder: ["M3 6h7l2 2h9v11H3z"],
  cloud: ["M7 18h10a4 4 0 0 0 .7-7.9A6 6 0 0 0 6.3 8 5 5 0 0 0 7 18Z"],
  lock: ["M6 11h12v10H6zM8 11V7a4 4 0 0 1 8 0v4"],
  stock: ["M4 19V9m5 10V5m5 14v-7m5 7V7"],
  red: ["M4 6h16v12H4zM8 10h8M8 14h5"],
  macd: ["M2 12h4l2-8 4 16 3-12 2 4h5"],
  filter: ["M3 5h18l-7 8v6l-4 2v-8L3 5Z"],
  bell: ["M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9ZM10 21h4"],
  copy: ["M8 8h12v12H8zM4 16V4h12"],
  spark: ["M12 3v4M12 17v4M3 12h4M17 12h4M5.6 5.6l2.8 2.8M15.6 15.6l2.8 2.8M18.4 5.6l-2.8 2.8M8.4 15.6l-2.8 2.8"]
};

export function Icon({
  name,
  size = 20,
  className = ""
}: {
  name: keyof typeof ICONS | string;
  size?: number;
  className?: string;
}) {
  const paths = ICONS[name] ?? ICONS.info;
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {paths.map((path) => <path key={path} d={path} />)}
    </svg>
  );
}

export function Page({
  children,
  className = ""
}: {
  children: ReactNode;
  className?: string;
}) {
  return <div className={`m-page ${className}`}>{children}</div>;
}

export function AppBar({
  title,
  subtitle,
  onBack,
  actions,
  compact = false
}: {
  title: string;
  subtitle?: ReactNode;
  onBack?: () => void;
  actions?: ReactNode;
  compact?: boolean;
}) {
  return (
    <header className={`m-appbar ${compact ? "compact" : ""}`}>
      <div className="m-appbar-main">
        {onBack && (
          <button type="button" className="m-icon-button back" onClick={onBack} aria-label="返回">
            <Icon name="back" size={21} />
          </button>
        )}
        <div className="m-appbar-copy">
          <h1>{title}</h1>
          {subtitle && <div className="m-appbar-subtitle">{subtitle}</div>}
        </div>
      </div>
      {actions && <div className="m-appbar-actions">{actions}</div>}
    </header>
  );
}

export function IconButton({
  icon,
  label,
  onClick,
  primary = false,
  disabled = false
}: {
  icon: string;
  label: string;
  onClick?: () => void;
  primary?: boolean;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className={`m-icon-button ${primary ? "primary" : ""}`}
      aria-label={label}
      title={label}
      onClick={onClick}
      disabled={disabled}
    >
      <Icon name={icon} size={19} />
    </button>
  );
}

export function SectionTitle({
  title,
  hint,
  action
}: {
  title: ReactNode;
  hint?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="m-section-title">
      <h2>{title}{hint && <span>{hint}</span>}</h2>
      {action}
    </div>
  );
}

export function Card({
  children,
  className = "",
  onClick
}: {
  children: ReactNode;
  className?: string;
  onClick?: () => void;
}) {
  if (onClick) {
    return <button type="button" className={`m-card ${className}`} onClick={onClick}>{children}</button>;
  }
  return <section className={`m-card ${className}`}>{children}</section>;
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  blue = false
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  blue?: boolean;
}) {
  return (
    <div className={`m-segmented ${blue ? "blue" : ""}`} role="tablist">
      {options.map((option) => (
        <button
          type="button"
          key={option.value}
          className={value === option.value ? "active" : ""}
          aria-selected={value === option.value}
          role="tab"
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

export function Chip({
  active = false,
  pressed,
  children,
  onClick
}: {
  active?: boolean;
  pressed?: boolean;
  children: ReactNode;
  onClick?: () => void;
}) {
  return (
    <button
      type="button"
      className={`m-chip ${active ? "active" : ""}`}
      aria-pressed={pressed}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

export function Button({
  children,
  onClick,
  variant = "default",
  block = false,
  disabled = false,
  icon
}: {
  children: ReactNode;
  onClick?: () => void;
  variant?: "default" | "primary" | "danger" | "ghost";
  block?: boolean;
  disabled?: boolean;
  icon?: string;
}) {
  return (
    <button
      type="button"
      className={`m-button ${variant} ${block ? "block" : ""}`}
      onClick={onClick}
      disabled={disabled}
    >
      {icon && <Icon name={icon} size={17} />}
      {children}
    </button>
  );
}

export function Banner({
  children,
  tone = "info",
  icon
}: {
  children: ReactNode;
  tone?: "info" | "warn" | "error" | "success";
  icon?: string;
}) {
  return (
    <div className={`m-banner ${tone}`} role={tone === "error" ? "alert" : "status"}>
      <Icon name={icon ?? (tone === "error" ? "warning" : "info")} size={16} />
      <div>{children}</div>
    </div>
  );
}

export function Spinner({ label = "加载中…" }: { label?: string }) {
  return (
    <div className="m-loading" role="status">
      <span className="m-spinner" />
      <span>{label}</span>
    </div>
  );
}

export function EmptyState({
  icon = "dashboard",
  title,
  body,
  children
}: {
  icon?: string;
  title: string;
  body?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="m-empty">
      <span className="m-empty-icon"><Icon name={icon} size={30} /></span>
      <h2>{title}</h2>
      {body && <p>{body}</p>}
      {children && <div className="m-empty-actions">{children}</div>}
    </div>
  );
}

export function BottomSheet({
  open,
  onClose,
  title,
  subtitle,
  children,
  footer
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  subtitle?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const sheetRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const previous = document.activeElement as HTMLElement | null;
    requestAnimationFrame(() => sheetRef.current?.focus());
    return () => previous?.focus?.();
  }, [open]);
  if (!open) return null;
  return (
    <div className="m-sheet-backdrop" onPointerDown={(event) => {
      if (event.target === event.currentTarget) onClose();
    }}>
      <div className="m-sheet" role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} ref={sheetRef}>
        <div className="m-sheet-handle" />
        <header className="m-sheet-head">
          <div>
            <h2>{title}</h2>
            {subtitle && <p>{subtitle}</p>}
          </div>
          <button type="button" className="m-sheet-close" onClick={onClose} aria-label="关闭">
            <Icon name="close" size={18} />
          </button>
        </header>
        <div className="m-sheet-body">{children}</div>
        {footer && <footer className="m-sheet-footer">{footer}</footer>}
      </div>
    </div>
  );
}

export function ActionRow({
  icon,
  title,
  subtitle,
  value,
  badge,
  danger = false,
  onClick
}: {
  icon: string;
  title: ReactNode;
  subtitle?: ReactNode;
  value?: ReactNode;
  badge?: ReactNode;
  danger?: boolean;
  onClick?: () => void;
}) {
  return (
    <button type="button" className={`m-action-row ${danger ? "danger" : ""}`} onClick={onClick}>
      <span className="m-action-icon"><Icon name={icon} size={18} /></span>
      <span className="m-action-copy">
        <b>{title}</b>
        {subtitle && <small>{subtitle}</small>}
      </span>
      {badge && <span className="m-action-badge">{badge}</span>}
      {value && <span className="m-action-value">{value}</span>}
      <Icon name="next" size={16} className="m-action-next" />
    </button>
  );
}

export function DirectoryRow({
  icon,
  title,
  subtitle,
  badge,
  pill,
  onClick
}: {
  icon: string;
  title: ReactNode;
  subtitle?: ReactNode;
  badge?: ReactNode;
  pill?: ReactNode;
  onClick?: () => void;
}) {
  return (
    <button type="button" className="m-directory-row" onClick={onClick}>
      <span className="m-action-icon"><Icon name={icon} size={19} /></span>
      <span className="m-action-copy">
        <b>{title}</b>
        {subtitle && <small>{subtitle}</small>}
      </span>
      {badge && <span className="m-action-badge">{badge}</span>}
      {pill}
      <Icon name="next" size={16} className="m-action-next" />
    </button>
  );
}

export function Toggle({
  checked,
  onChange,
  label
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      className={`m-switch ${checked ? "on" : ""}`}
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
    >
      <span />
    </button>
  );
}

export function MetricTile({
  label,
  value,
  sub,
  tone
}: {
  label: string;
  value: ReactNode;
  sub?: ReactNode;
  tone?: "up" | "down" | "flat";
}) {
  return (
    <div className="m-metric-tile">
      <span>{label}</span>
      <b className={tone}>{value}</b>
      {sub && <em>{sub}</em>}
    </div>
  );
}

export function PullHint({ refreshing }: { refreshing: boolean }) {
  return (
    <div className={`m-pull-hint ${refreshing ? "active" : ""}`} aria-live="polite">
      <span className="m-spinner small" />
      <span>{refreshing ? "正在刷新行情…" : "下拉刷新 · 回到前台会自动更新"}</span>
    </div>
  );
}
