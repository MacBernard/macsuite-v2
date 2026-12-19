import type { ReactNode } from "react";
import { Button } from "./ui/button";

// Benedict, Dec 19 2026: no saved record is destroyed on a stray click any
// more. Every persisted delete opens this small centered confirmation first;
// the same look BookingDetail's cancel and no-show confirms already use.
export default function ConfirmDeleteDialog({ open, title, message, busy, onCancel, onConfirm }: {
  open: boolean;
  title: string;
  message: ReactNode;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void | Promise<void>;
}) {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4">
      <div className="w-full max-w-sm rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-lg">
        <h3 className="text-base font-semibold text-text">{title}</h3>
        <p className="mt-2 text-sm text-muted">{message}</p>
        <div className="mt-4 flex justify-end gap-2">
          <Button variant="ghost" disabled={busy} onClick={onCancel}>No</Button>
          <Button variant="danger" disabled={busy} onClick={onConfirm}>Yes, delete</Button>
        </div>
      </div>
    </div>
  );
}
