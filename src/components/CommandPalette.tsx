import { Command } from "cmdk";
import * as Dialog from "@radix-ui/react-dialog";
import { useEffect } from "react";
import { cn } from "../lib/utils";

export type PaletteItem = { id: string; label: string; hint?: string; run: () => void };

export function CommandPalette({ open, onOpenChange, items }: { open: boolean; onOpenChange: (o: boolean) => void; items: PaletteItem[] }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        onOpenChange(!open);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onOpenChange]);

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-brand-900/45" />
        <Dialog.Content className="fixed left-1/2 top-[14vh] z-50 w-full max-w-lg -translate-x-1/2 rounded-[var(--radius-card)] bg-cream-100 shadow-2xl outline-none">
          <Command className="rounded-[var(--radius-card)]">
            <div className="border-b border-line px-4 py-3">
              <Command.Input autoFocus placeholder="Search screens and actions…" className="w-full bg-transparent text-sm outline-none placeholder:text-ink-600/60" />
            </div>
            <Command.List className="max-h-80 overflow-y-auto p-2">
              <Command.Empty className="px-3 py-6 text-center text-sm text-ink-600">No matches.</Command.Empty>
              {items.map(it => (
                <Command.Item
                  key={it.id}
                  value={`${it.label} ${it.hint ?? ""}`}
                  onSelect={() => { onOpenChange(false); it.run(); }}
                  className={cn("flex cursor-pointer items-center justify-between rounded-[var(--radius-control)] px-3 py-2 text-sm text-ink-900 data-[selected=true]:bg-brand-100")}
                >
                  <span>{it.label}</span>
                  {it.hint && <span className="text-xs text-ink-600">{it.hint}</span>}
                </Command.Item>
              ))}
            </Command.List>
          </Command>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
