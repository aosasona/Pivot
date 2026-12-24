import { X } from "lucide-react";
import { useEffect } from "react";

export type Confirmation = {
  title: string;
  description: string;
  confirmLabel: string;
  alternateLabel?: string;
  cancelLabel?: string;
  hideCancel?: boolean;
  danger?: boolean;
  onConfirm: () => void;
  onAlternate?: () => void;
};

export function ConfirmDialog({
  confirmation,
  busy,
  onClose,
}: {
  confirmation: Confirmation | null;
  busy: boolean;
  onClose: () => void;
}) {
  useEffect(() => {
    if (!confirmation || busy) return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", closeOnEscape);
    return () => window.removeEventListener("keydown", closeOnEscape);
  }, [busy, confirmation, onClose]);

  if (!confirmation) return null;
  return (
    <div
      className="dialog-backdrop"
      role="presentation"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <section
        className={`confirm-dialog${confirmation.alternateLabel ? " has-alternate" : ""}`}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-title"
        onPointerDown={(event) => event.stopPropagation()}
      >
        <button
          className="dialog-close"
          aria-label="Close"
          disabled={busy}
          onClick={onClose}
        >
          <X />
        </button>
        <span className="eyebrow">Please confirm</span>
        <h2 id="confirm-title">{confirmation.title}</h2>
        <p>{confirmation.description}</p>
        <div className="confirm-dialog-actions">
          {!confirmation.hideCancel && (
            <button className="secondary" disabled={busy} onClick={onClose}>
              {confirmation.cancelLabel ?? "Cancel"}
            </button>
          )}
          {confirmation.alternateLabel && confirmation.onAlternate && (
            <button
              className="secondary alternate"
              disabled={busy}
              onClick={confirmation.onAlternate}
            >
              {confirmation.alternateLabel}
            </button>
          )}
          <button
            className={confirmation.danger ? "danger" : "primary"}
            disabled={busy}
            onClick={confirmation.onConfirm}
          >
            {confirmation.confirmLabel}
          </button>
        </div>
      </section>
    </div>
  );
}
