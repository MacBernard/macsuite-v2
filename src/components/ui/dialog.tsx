import * as DialogPrimitive from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import { cn } from "../../lib/utils";

export const Dialog = DialogPrimitive.Root;
export const DialogTrigger = DialogPrimitive.Trigger;
export const DialogClose = DialogPrimitive.Close;
export const DialogTitle = DialogPrimitive.Title;

/** A right-hand drawer, the workflow surface for details and forms. */
export function Drawer({
  open, onOpenChange, title, subtitle, width = "max-w-xl", children, holdOpen
}: {
  open: boolean; onOpenChange: (o: boolean) => void;
  title: React.ReactNode; subtitle?: React.ReactNode;
  width?: string; children: React.ReactNode;
  /** While true (e.g. a document sheet sits beside the drawer), clicks and
   * focus outside the drawer do not dismiss it. */
  holdOpen?: boolean;
}) {
  const keepOpen = (e: { preventDefault: () => void }) => { if (holdOpen) e.preventDefault(); };
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-40 bg-brand-hover/60" />
        <DialogPrimitive.Content
          onPointerDownOutside={keepOpen}
          onFocusOutside={keepOpen}
          className={cn(
            "fixed inset-y-0 right-0 z-50 w-full overflow-y-auto bg-surface-2 p-6 shadow-2xl focus:outline-none",
            width
          )}
        >
          <div className="mb-5 flex items-start justify-between gap-4">
            <div>
              <DialogPrimitive.Title className="text-lg font-semibold text-text">{title}</DialogPrimitive.Title>
              {subtitle && <DialogPrimitive.Description className="mt-0.5 text-sm text-muted">{subtitle}</DialogPrimitive.Description>}
            </div>
            <DialogPrimitive.Close className="rounded-[var(--radius-control)] border border-border bg-surface p-1.5 text-muted hover:text-text" aria-label="Close">
              <X size={16} />
            </DialogPrimitive.Close>
          </div>
          {children}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
