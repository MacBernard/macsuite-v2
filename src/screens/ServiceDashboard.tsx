import { useEffect, useState } from "react";
import { chargesSummary, laundryServicesList, menuItemsList } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";

// The Restaurant, Bar and Laundry dashboards (Benedict's correction item 6,
// Dec 16 2026). One screen, three kinds: today's and this month's charges
// from the real charges table, the most recent entries, and the price list
// that feeds the desk's Add-charge dropdown. Every figure is real; an empty
// state says so plainly, never a placeholder number.
type Summary = {
  today: { count: number; kobo: number };
  month: { count: number; kobo: number };
  recent: { id: string; description: string; amountKobo: number; createdAt: string; recordedBy: string; bookingCode: string; guest: string; room: string }[];
};
type ItemRow = { id: string; name: string; category?: string; service?: string; priceKobo: number };

const naira = (kobo: number) => `₦${(kobo / 100).toLocaleString()}`;
const fmtTime = (iso: string) =>
  iso
    ? new Date(iso).toLocaleString("en-NG", { timeZone: "Africa/Lagos", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })
    : "";

const LABELS: Record<"restaurant" | "bar" | "laundry", { priceCard: string; priceNote: string; empty: string }> = {
  restaurant: { priceCard: "Restaurant menu", priceNote: "The items the desk charges guests from.", empty: "No items on the restaurant menu yet" },
  bar: { priceCard: "Bar menu", priceNote: "The drinks the desk charges guests from.", empty: "No items on the bar menu yet" },
  laundry: { priceCard: "Laundry price list", priceNote: "The hotel's wash-and-press services.", empty: "No laundry services yet" },
};

export default function ServiceDashboard({ kind }: { kind: "restaurant" | "bar" | "laundry" }) {
  const [summary, setSummary] = useState<Summary | null>(null);
  const [items, setItems] = useState<ItemRow[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const isLaundry = kind === "laundry";
  const labels = LABELS[kind];

  useEffect(() => {
    let alive = true;
    (async () => {
      setLoading(true);
      try {
        const s = (await chargesSummary(kind)) as Summary;
        if (!alive) return;
        setSummary(s);
        if (isLaundry) {
          setItems(((await laundryServicesList()) as ItemRow[]) ?? []);
        } else {
          setItems((((await menuItemsList()) as ItemRow[]) ?? []).filter((i) => i.category === kind));
        }
        setError("");
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      } finally {
        if (alive) setLoading(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, [kind, isLaundry]);

  const stat = (label: string, count: number | undefined, kobo: number | undefined) => (
    <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
      <div className="text-xs font-medium text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{count === undefined ? "—" : String(count)}</div>
      <div className="text-sm text-brand-text">{kobo === undefined ? "" : naira(kobo)}</div>
    </div>
  );

  return (
    <div className="space-y-4">
      {error ? (
        <div className="rounded-[var(--radius-card)] border border-red-300 bg-red-50 p-3 text-sm text-red-700">{error}</div>
      ) : null}
      {loading ? (
        <p className="text-sm text-muted">Loading…</p>
      ) : (
        <>
          <div className="grid gap-3 sm:grid-cols-3">
            {stat("Charges today", summary?.today.count, summary?.today.kobo)}
            {stat("Charges this month", summary?.month.count, summary?.month.kobo)}
            {stat(isLaundry ? "Services on the price list" : "Items on the menu", items.length, undefined)}
          </div>

          <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
            <div>
              <h2 className="text-sm font-semibold text-text">Recent charges</h2>
              <p className="text-xs text-muted">The newest entries posted to guest stays.</p>
            </div>
            <DataTable>
              <thead>
                <tr><Th>Time</Th><Th>Guest</Th><Th>Room</Th><Th>Description</Th><Th>Amount</Th><Th>By</Th></tr>
              </thead>
              <tbody>
                {(summary?.recent ?? []).map((r) => (
                  <tr key={r.id}>
                    <Td>{fmtTime(r.createdAt)}</Td>
                    <Td>{r.guest || r.bookingCode}</Td>
                    <Td>{r.room}</Td>
                    <Td>{r.description}</Td>
                    <Td>{naira(r.amountKobo)}</Td>
                    <Td>{r.recordedBy}</Td>
                  </tr>
                ))}
                {(summary?.recent ?? []).length === 0 ? (
                  <tr><Td className="py-6 text-center text-muted" colSpan={6}>No charges yet</Td></tr>
                ) : null}
              </tbody>
            </DataTable>
          </section>

          <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
            <div>
              <h2 className="text-sm font-semibold text-text">{labels.priceCard}</h2>
              <p className="text-xs text-muted">{labels.priceNote}</p>
            </div>
            <DataTable>
              <thead>
                <tr><Th>Item</Th>{isLaundry ? <Th>Service</Th> : null}<Th>Price</Th></tr>
              </thead>
              <tbody>
                {items.map((i) => (
                  <tr key={i.id}>
                    <Td>{i.name}</Td>
                    {isLaundry ? <Td>{i.service}</Td> : null}
                    <Td>{naira(i.priceKobo)}</Td>
                  </tr>
                ))}
                {items.length === 0 ? (
                  <tr><Td className="py-6 text-center text-muted" colSpan={isLaundry ? 3 : 2}>{labels.empty}</Td></tr>
                ) : null}
              </tbody>
            </DataTable>
          </section>
        </>
      )}
    </div>
  );
}
