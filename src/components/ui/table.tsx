import { cn } from "../../lib/utils";

/** Dense, keyboard-friendly data table styling (TanStack renders into these). */
export function DataTable({ className, children }: { className?: string; children: React.ReactNode }) {
  return (
    <div className={cn("overflow-x-auto rounded-[var(--radius-card)] border border-line bg-cream-100", className)}>
      <table className="w-full text-sm">{children}</table>
    </div>
  );
}

export function Th({ className, ...props }: React.ThHTMLAttributes<HTMLTableCellElement>) {
  return (
    <th
      className={cn(
        "border-b border-line bg-brand-100/60 px-3 py-2 text-left text-[11px] font-semibold uppercase tracking-wider text-ink-600",
        className
      )}
      {...props}
    />
  );
}

export function Td({ className, ...props }: React.TdHTMLAttributes<HTMLTableCellElement>) {
  return <td className={cn("border-b border-line/70 px-3 py-2 text-ink-900", className)} {...props} />;
}
