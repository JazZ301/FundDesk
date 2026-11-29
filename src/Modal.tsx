import { useId, useLayoutEffect, useRef, type ReactNode } from "react";

export default function Modal({
  title,
  className,
  initialFocus,
  onClose,
  children
}: {
  title: string;
  className: string;
  initialFocus?: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const pressedBackdrop = useRef(false);
  const nativeDialog = typeof HTMLDialogElement !== "undefined"
    && typeof HTMLDialogElement.prototype.showModal === "function";

  useLayoutEffect(() => {
    const dialog = ref.current!;
    const trigger = document.activeElement;
    if (nativeDialog) dialog.showModal();
    if (initialFocus || !nativeDialog) {
      dialog.querySelector<HTMLElement>(initialFocus ?? ".sheet-done")?.focus();
    }
    return () => {
      if (nativeDialog) dialog.close();
      if (trigger instanceof HTMLElement && trigger.isConnected) trigger.focus();
    };
  }, [initialFocus, nativeDialog]);

  const dialog = (
    <dialog
      ref={ref}
      className="app-dialog"
      open={!nativeDialog}
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onPointerDown={(event) => {
        pressedBackdrop.current = event.target === event.currentTarget;
      }}
      onClick={(event) => {
        if (pressedBackdrop.current && event.target === event.currentTarget) onClose();
        pressedBackdrop.current = false;
      }}
      onKeyDown={(event) => {
        if (!nativeDialog && event.key === "Escape") {
          event.preventDefault();
          onClose();
          return;
        }
        if (event.key !== "Tab") return;
        const items = [...event.currentTarget.querySelectorAll<HTMLElement>(
          "button, input, select, textarea, a[href], summary, [tabindex]"
        )].filter((item) => !item.matches(":disabled") &&
          (item.tabIndex >= 0 || (item.matches("summary") && !item.hasAttribute("tabindex"))) &&
          item.getClientRects().length > 0 && getComputedStyle(item).visibility === "visible");
        const first = items[0];
        const last = items.at(-1);
        if (event.shiftKey ? document.activeElement === first : document.activeElement === last) {
          event.preventDefault();
          (event.shiftKey ? last : first)?.focus();
        }
      }}
    >
      <div className={`modal ${className}`}>
        <header className="sheet-head">
          <h2 id={titleId}>{title}</h2>
          <button className="sheet-done" onClick={onClose}>完成</button>
        </header>
        {children}
      </div>
    </dialog>
  );
  if (nativeDialog) return dialog;
  return (
    <div className="modal-backdrop app-dialog-fallback" onClick={(event) => {
      if (event.target === event.currentTarget) onClose();
    }}>
      {dialog}
    </div>
  );
}
