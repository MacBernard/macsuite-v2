import { cn } from "../../lib/utils";

const TONES: Record<string, string> = {
  occupied: "bg-occupied/15 text-occupied border border-occupied/40",
  checked_in: "bg-occupied/15 text-occupied border border-occupied/40",
  reserved: "bg-reserved/15 text-reserved border border-reserved/40",
  available: "bg-ok/10 text-ok border border-ok/30",
  dirty: "bg-warn/10 text-warn border border-warn/30",
  out_of_order: "bg-ooo/15 text-muted border border-ooo/40",
  out_of_service: "bg-ooo/15 text-muted border border-ooo/40",
  checked_out: "bg-ooo/10 text-muted border border-ooo/30",
  cancelled: "bg-danger/10 text-danger border border-danger/30",
  inactive: "bg-ooo/10 text-muted border border-ooo/30",
  active: "bg-ok/10 text-ok border border-ok/30"
};

export function Badge({ tone, children, className }: { tone: string; children: React.ReactNode; className?: string }) {
  return (
    <span className={cn("inline-flex items-center rounded-[var(--radius-pill)] px-2.5 py-0.5 text-xs font-medium", TONES[tone] ?? "bg-brand-soft text-text", className)}>
      {children}
    </span>
  );
}
