import { useCallback, useEffect, useState } from "react";
import { dailySalesAnalysis, stockAnalysis, stockEntryAdd, stockMovementsList } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Field, Input, Select } from "../components/ui/input";
import { naira, todayStr } from "../lib/utils";
import Letterhead from "../components/Letterhead";
import type { Profile } from "../lib/types";

// Correction list #4 item 11 (Benedict, Dec 17 2026): the daily sales
// analysis and the daily stock analysis, one each for the restaurant and
// the bar, modelled on the Majestic Club sample documents. Every amount is
// integer kobo and every subtotal is server arithmetic; these screens only
// read what the backend computed. Both documents print and export on A4
// landscape paper (the printable-document paper policy, Dec 16 2026).

type SalesRow = { id: string; receiptNo: string; servicePoint: string; table: string; qty: number; subtotalKobo: number; discountKobo: number; totalKobo: number; depositKobo: number; utilisedKobo: number; osKobo: number; salesPerson: string };
type SalesData = {
  division: string; day: string; rows: SalesRow[];
  totals: { revenueKobo: number; unitsSold: number; depositsKobo: number; utilisedKobo: number; outstandingKobo: number };
  reconciliation: { receivedKobo: number; refundedKobo: number; creditSalesKobo: number; cashKobo: number; transferKobo: number; posKobo: number; expensesKobo: number; netIncomeKobo: number };
};
type StockTier = { tier: string; priceKobo: number };
type StockRow = { id: string; name: string; priceKobo: number; tiers: StockTier[]; reorderLevel: number; opening: number; newStock: number; sold: number; exception: number; closing: number };
type StockData = {
  division: string; day: string; rows: StockRow[];
  counters: { lowStock: number; unitsSold: number; unitsAdded: number; outOfStock: number; exceptions: number; itemsMoved: number };
};
type Movement = { id: string; menuItemId: string; item: string; day: string; qty: number; reason: string; note: string; createdBy: string; createdAt: string };

const EMPTY_PROFILE: Profile = {
  hotelName: "", tagline: "", address: "", phone: "", email: "", logoDataUrl: null,
  paletteBrand: "#1E5B3F", paletteAccent: "#B8892B", bankName: "", bankAccountName: "", bankAccountNumber: "",
  features: { accommodation: true, bar: false, restaurant: false, laundry: false, smartDoors: false },
  lockVendor: "", version: "", checkoutTime: "12:00", setupComplete: 1
};

const OUTLET_LABEL: Record<string, string> = { restaurant: "Restaurant", bar: "Bar", laundry: "Laundry" };
const REASON_LABEL: Record<string, string> = { opening: "Opening stock", new_stock: "New stock", exception: "Exception", correction: "Correction" };

const dayLabel = (day: string) => {
  const d = new Date(day + "T12:00:00");
  return isNaN(d.getTime()) ? day : d.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
};

function downloadCsv(name: string, lines: string[][]) {
  const csv = lines.map((l) => l.map((c) => `"${String(c).replace(/"/g, '""')}"`).join(",")).join("\r\n");
  const url = URL.createObjectURL(new Blob(["\uFEFF" + csv], { type: "text/csv;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
}

// The shared document chrome: an A4 landscape print sheet under the
// letterhead, with the toolbar hidden from the printer.
function DocSheet({ profile, title, meta, children, onClose, onCsv }: {
  profile: Profile; title: string; meta: { label: string; value: string }[];
  children: React.ReactNode; onClose: () => void; onCsv: () => void;
}) {
  return (
    <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
      <div className="no-print mx-auto flex max-w-[1100px] items-center justify-end gap-2 py-3">
        <Button onClick={onCsv}>Export CSV</Button>
        <Button onClick={() => window.print()}>Print</Button>
        <Button variant="ghost" onClick={onClose}>Close</Button>
      </div>
      <div className="print-sheet print-sheet-landscape mx-auto mb-10 max-w-[1100px] bg-white p-10 text-[#111111]">
        <Letterhead profile={profile} documentTitle={title} meta={meta} />
        {children}
      </div>
    </div>
  );
}

// ---- The daily sales analysis ----

export function DailyPosSales({ profile }: { profile: Profile | null }) {
  const [division, setDivision] = useState("restaurant");
  const [day, setDay] = useState(todayStr());
  const [data, setData] = useState<SalesData | null>(null);
  const [doc, setDoc] = useState(false);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try { setData((await dailySalesAnalysis({ division, day })) as unknown as SalesData); }
    catch (err) { setError(err instanceof Error ? err.message : String(err)); setData(null); }
    setLoading(false);
  }, [division, day]);
  useEffect(() => { load(); }, [load]);

  const exportCsv = () => {
    if (!data) return;
    const lines: string[][] = [
      ["S/N", "Receipt No", "Service Point", "Table", "Qty", "Subtotal", "Discount", "Total", "Deposit", "O/S Balance", "Amount Utilised", "Sales Person"],
      ...data.rows.map((r, i) => [
        String(i + 1), r.receiptNo, r.servicePoint, r.table, String(r.qty),
        (r.subtotalKobo / 100).toFixed(2), (r.discountKobo / 100).toFixed(2), (r.totalKobo / 100).toFixed(2),
        (r.depositKobo / 100).toFixed(2), (r.osKobo / 100).toFixed(2), (r.utilisedKobo / 100).toFixed(2), r.salesPerson
      ]),
      [],
      ["Revenue", (data.totals.revenueKobo / 100).toFixed(2), "Units sold", String(data.totals.unitsSold)],
      ["Received", (data.reconciliation.receivedKobo / 100).toFixed(2)],
      ["Refunded", (data.reconciliation.refundedKobo / 100).toFixed(2)],
      ["Less Credit Sales", (data.reconciliation.creditSalesKobo / 100).toFixed(2)],
      ["Cash", (data.reconciliation.cashKobo / 100).toFixed(2)],
      ["Transfer", (data.reconciliation.transferKobo / 100).toFixed(2)],
      ["Point of Sale", (data.reconciliation.posKobo / 100).toFixed(2)],
      ["Less Expenses", (data.reconciliation.expensesKobo / 100).toFixed(2)],
      ["Net Income", (data.reconciliation.netIncomeKobo / 100).toFixed(2)]
    ];
    downloadCsv(`daily-sales-analysis-${data.division}-${data.day}.csv`, lines);
  };

  const reconciliation: [string, number][] = data ? [
    ["Received", data.reconciliation.receivedKobo],
    ["Refunded", data.reconciliation.refundedKobo],
    ["Less Credit Sales", data.reconciliation.creditSalesKobo],
    ["Cash", data.reconciliation.cashKobo],
    ["Transfer", data.reconciliation.transferKobo],
    ["Point of Sale", data.reconciliation.posKobo],
    ["Less Expenses", data.reconciliation.expensesKobo],
    ["Net Income", data.reconciliation.netIncomeKobo]
  ] : [];

  return (
    <>
      <div className="flex flex-wrap items-end gap-3">
        <Field label="Outlet">
          <Select value={division} onChange={(e) => setDivision(e.target.value)}>
            <option value="restaurant">Restaurant</option>
            <option value="bar">Bar</option>
            <option value="laundry">Laundry</option>
          </Select>
        </Field>
        <Field label="Day">
          <Input type="date" value={day} onChange={(e) => setDay(e.target.value)} />
        </Field>
        <Button onClick={load} disabled={loading}>{loading ? "Loading…" : "Refresh"}</Button>
        <Button variant="ghost" onClick={() => setDoc(true)} disabled={!data}>Open document</Button>
      </div>
      {error ? <div className="border border-warn/40 bg-warn/10 px-3 py-2 text-sm text-warn">{error}</div> : null}
      {data ? (
        <>
          <div className="flex flex-wrap items-center gap-2 text-sm">
            <Badge tone="available">Revenue {naira(data.totals.revenueKobo)}</Badge>
            <Badge tone="active">Units sold {data.totals.unitsSold}</Badge>
            <Badge tone="dirty">O/S balance {naira(data.totals.outstandingKobo)}</Badge>
          </div>
          <DataTable>
            <thead>
              <tr>
                <Th>S/N</Th><Th>Receipt No</Th><Th>Service Point</Th><Th>Table</Th><Th>Qty</Th>
                <Th>Subtotal</Th><Th>Discount</Th><Th>Total</Th><Th>Deposit</Th><Th>O/S Balance</Th>
                <Th>Amount Utilised</Th><Th>Sales Person</Th>
              </tr>
            </thead>
            <tbody>
              {data.rows.length === 0 ? (
                <tr><Td className="py-6 text-center text-muted" colSpan={12}>No receipts for this day.</Td></tr>
              ) : data.rows.map((r, i) => (
                <tr key={r.id}>
                  <Td>{i + 1}</Td><Td>{r.receiptNo}</Td><Td>{r.servicePoint}</Td><Td>{r.table}</Td><Td>{r.qty}</Td>
                  <Td>{naira(r.subtotalKobo)}</Td><Td>{naira(r.discountKobo)}</Td><Td>{naira(r.totalKobo)}</Td>
                  <Td>{naira(r.depositKobo)}</Td><Td>{naira(r.osKobo)}</Td><Td>{naira(r.utilisedKobo)}</Td>
                  <Td>{r.salesPerson}</Td>
                </tr>
              ))}
            </tbody>
          </DataTable>
          <div className="grid gap-3 sm:grid-cols-2">
            <DataTable>
              <thead><tr><Th colSpan={2}>Payments reconciliation</Th></tr></thead>
              <tbody>
                {reconciliation.map(([label, kobo]) => (
                  <tr key={label}><Td>{label}</Td><Td className="text-right">{naira(kobo)}</Td></tr>
                ))}
              </tbody>
            </DataTable>
            <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4 text-sm text-muted">
              Refunds, credit sales and expenses read zero until each carries an outlet tag on its record; they join the
              subtraction the day the records do, so the books never take a figure the ledger did not post.
            </div>
          </div>
        </>
      ) : null}

      {data && doc ? (
        <DocSheet
          profile={profile ?? EMPTY_PROFILE}
          title={`Daily Sales Analysis — ${OUTLET_LABEL[data.division] ?? data.division}`}
          meta={[
            { label: "Period", value: dayLabel(data.day) },
            { label: "Generated on", value: new Date().toLocaleString("en-GB", { timeZone: "Africa/Lagos" }) + " WAT" }
          ]}
          onClose={() => setDoc(false)}
          onCsv={exportCsv}
        >
          <table className="mt-6 w-full border-collapse text-[11px]">
            <thead>
              <tr className="bg-[#f3f0e6] text-left">
                {["S/N", "Receipt No", "Service Point", "Table", "Qty", "Subtotal", "Discount", "Total", "Deposit", "O/S Balance", "Amount Utilised", "Sales Person"].map((h) => (
                  <th key={h} className="border border-[#c9c2ae] px-2 py-1.5 font-semibold">{h}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.rows.map((r, i) => (
                <tr key={r.id}>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{i + 1}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{r.receiptNo}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{r.servicePoint}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{r.table}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{r.qty}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.subtotalKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.discountKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.totalKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.depositKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.osKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.utilisedKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{r.salesPerson}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="mt-4 flex gap-6 text-sm">
            <div><span className="font-semibold">Revenue:</span> {naira(data.totals.revenueKobo)}</div>
            <div><span className="font-semibold">Units sold:</span> {data.totals.unitsSold}</div>
            <div><span className="font-semibold">O/S balance:</span> {naira(data.totals.outstandingKobo)}</div>
          </div>
          <div className="mt-4 w-1/2">
            <div className="border border-[#c9c2ae] px-3 py-2 text-sm font-semibold">Payments reconciliation</div>
            {reconciliation.map(([label, kobo]) => (
              <div key={label} className="flex justify-between border border-t-0 border-[#c9c2ae] px-3 py-1.5 text-[12px]">
                <span>{label}</span><span>{naira(kobo)}</span>
              </div>
            ))}
          </div>
        </DocSheet>
      ) : null}
    </>
  );
}

// ---- The daily stock analysis ----

export function DailyStock({ profile }: { profile: Profile | null }) {
  const [division, setDivision] = useState("restaurant");
  const [day, setDay] = useState(todayStr());
  const [data, setData] = useState<StockData | null>(null);
  const [doc, setDoc] = useState(false);
  const [moves, setMoves] = useState<Movement[] | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(false);
  // The stock entry form: the ledger feed behind the analysis.
  const [entryItem, setEntryItem] = useState("");
  const [entryDay, setEntryDay] = useState(todayStr());
  const [entryQty, setEntryQty] = useState("");
  const [entryReason, setEntryReason] = useState("new_stock");
  const [entryNote, setEntryNote] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      setData((await stockAnalysis({ division, day })) as unknown as StockData);
      try { setMoves((await stockMovementsList({ day })) as unknown as Movement[]); } catch { setMoves(null); }
    }
    catch (err) { setError(err instanceof Error ? err.message : String(err)); setData(null); }
    setLoading(false);
  }, [division, day]);
  useEffect(() => { load(); }, [load]);

  // The price columns: every tier name any item carries, then the base
  // price. An item without a tier shows a dash in that tier's column.
  const tierNames: string[] = [];
  for (const r of data?.rows ?? []) {
    for (const t of r.tiers) if (!tierNames.includes(t.tier)) tierNames.push(t.tier);
  }
  tierNames.sort();

  const saveEntry = async () => {
    setError(""); setNotice("");
    const qty = Number(entryQty.replace(/[^0-9-]/g, ""));
    try {
      await stockEntryAdd({ menuItemId: entryItem, day: entryDay, qty, reason: entryReason, note: entryNote.trim() });
      setNotice("Stock entry recorded");
      setEntryQty(""); setEntryNote("");
      await load();
    } catch (err) { setError(err instanceof Error ? err.message : String(err)); }
  };

  const counters: [string, number][] = data ? [
    ["Low stock", data.counters.lowStock],
    ["Units sold", data.counters.unitsSold],
    ["Units added", data.counters.unitsAdded],
    ["Out of stock", data.counters.outOfStock],
    ["Exceptions", data.counters.exceptions],
    ["Items moved", data.counters.itemsMoved]
  ] : [];

  const exportCsv = () => {
    if (!data) return;
    const head = ["S/N", "Item", ...tierNames, "Base Price", "Opening Stock", "New Stock", "Items Sold", "Closing Stock"];
    const lines: string[][] = [
      head,
      ...data.rows.map((r, i) => [
        String(i + 1), r.name,
        ...tierNames.map((t) => { const tier = r.tiers.find((x) => x.tier === t); return tier ? (tier.priceKobo / 100).toFixed(2) : ""; }),
        (r.priceKobo / 100).toFixed(2),
        String(r.opening), String(r.newStock), String(r.sold), String(r.closing)
      ]),
      [],
      ...counters.map(([label, n]) => [label, String(n)])
    ];
    downloadCsv(`daily-stock-analysis-${data.division}-${data.day}.csv`, lines);
  };

  return (
    <>
      <div className="flex flex-wrap items-end gap-3">
        <Field label="Outlet">
          <Select value={division} onChange={(e) => setDivision(e.target.value)}>
            <option value="restaurant">Restaurant</option>
            <option value="bar">Bar</option>
          </Select>
        </Field>
        <Field label="Day">
          <Input type="date" value={day} onChange={(e) => setDay(e.target.value)} />
        </Field>
        <Button onClick={load} disabled={loading}>{loading ? "Loading…" : "Refresh"}</Button>
        <Button variant="ghost" onClick={() => setDoc(true)} disabled={!data}>Open document</Button>
      </div>
      {error ? <div className="border border-warn/40 bg-warn/10 px-3 py-2 text-sm text-warn">{error}</div> : null}
      {notice ? <div className="border border-brand/40 bg-brand-soft px-3 py-2 text-sm text-brand">{notice}</div> : null}
      {data ? (
        <>
          <div className="flex flex-wrap gap-2">
            {counters.map(([label, n]) => <Badge key={label} tone="info">{label}: {n}</Badge>)}
          </div>
          <DataTable>
            <thead>
              <tr>
                <Th>S/N</Th><Th>Item</Th>
                {tierNames.map((t) => <Th key={t}>{t}</Th>)}
                <Th>Base Price</Th><Th>Opening Stock</Th><Th>New Stock</Th><Th>Items Sold</Th><Th>Closing Stock</Th>
              </tr>
            </thead>
            <tbody>
              {data.rows.length === 0 ? (
                <tr><Td className="py-6 text-center text-muted" colSpan={7 + tierNames.length}>No items on this outlet's menu yet.</Td></tr>
              ) : data.rows.map((r, i) => (
                <tr key={r.id}>
                  <Td>{i + 1}</Td><Td>{r.name}</Td>
                  {tierNames.map((t) => {
                    const tier = r.tiers.find((x) => x.tier === t);
                    return <Td key={t}>{tier ? naira(tier.priceKobo) : "—"}</Td>;
                  })}
                  <Td>{naira(r.priceKobo)}</Td>
                  <Td>{r.opening}</Td><Td>{r.newStock}</Td><Td>{r.sold}</Td>
                  <Td className={r.reorderLevel > 0 && r.closing <= r.reorderLevel ? "font-semibold text-warn" : ""}>{r.closing}</Td>
                </tr>
              ))}
            </tbody>
          </DataTable>
          <div className="grid gap-3 lg:grid-cols-2">
            <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
              <div className="mb-3 text-sm font-semibold">Record a stock entry</div>
              <div className="grid gap-3 sm:grid-cols-2">
                <Field label="Item">
                  <Select value={entryItem} onChange={(e) => setEntryItem(e.target.value)}>
                    <option value="">Pick an item…</option>
                    {data.rows.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
                  </Select>
                </Field>
                <Field label="Day"><Input type="date" value={entryDay} onChange={(e) => setEntryDay(e.target.value)} /></Field>
                <Field label="Quantity"><Input value={entryQty} onChange={(e) => setEntryQty(e.target.value)} placeholder="e.g. 24" /></Field>
                <Field label="Entry type">
                  <Select value={entryReason} onChange={(e) => setEntryReason(e.target.value)}>
                    <option value="opening">Opening stock</option>
                    <option value="new_stock">New stock</option>
                    <option value="exception">Exception</option>
                    <option value="correction">Correction</option>
                  </Select>
                </Field>
                <Field label="Note"><Input value={entryNote} onChange={(e) => setEntryNote(e.target.value)} placeholder="optional" /></Field>
              </div>
              <Button className="mt-3" onClick={saveEntry} disabled={!entryItem}>Record entry</Button>
            </div>
            <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
              <div className="mb-3 text-sm font-semibold">Movements this day</div>
              <DataTable>
                <thead><tr><Th>Item</Th><Th>Type</Th><Th>Qty</Th><Th>Note</Th><Th>By</Th></tr></thead>
                <tbody>
                  {!moves || moves.length === 0 ? (
                    <tr><Td className="py-4 text-center text-muted" colSpan={5}>No stock entries recorded for this day.</Td></tr>
                  ) : moves.map((m) => (
                    <tr key={m.id}>
                      <Td>{m.item}</Td><Td>{REASON_LABEL[m.reason] ?? m.reason}</Td>
                      <Td>{m.qty > 0 ? `+${m.qty}` : m.qty}</Td><Td>{m.note}</Td><Td>{m.createdBy}</Td>
                    </tr>
                  ))}
                </tbody>
              </DataTable>
            </div>
          </div>
        </>
      ) : null}

      {data && doc ? (
        <DocSheet
          profile={profile ?? EMPTY_PROFILE}
          title={`Daily Stock Analysis — ${OUTLET_LABEL[data.division] ?? data.division}`}
          meta={[
            { label: "Period", value: dayLabel(data.day) },
            { label: "Generated on", value: new Date().toLocaleString("en-GB", { timeZone: "Africa/Lagos" }) + " WAT" }
          ]}
          onClose={() => setDoc(false)}
          onCsv={exportCsv}
        >
          <table className="mt-6 w-full border-collapse text-[11px]">
            <thead>
              <tr className="bg-[#f3f0e6] text-left">
                {["S/N", "Item", ...tierNames, "Base Price", "Opening Stock", "New Stock", "Items Sold", "Closing Stock"].map((h) => (
                  <th key={h} className="border border-[#c9c2ae] px-2 py-1.5 font-semibold">{h}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.rows.map((r, i) => (
                <tr key={r.id}>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{i + 1}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5">{r.name}</td>
                  {tierNames.map((t) => {
                    const tier = r.tiers.find((x) => x.tier === t);
                    return <td key={t} className="border border-[#c9c2ae] px-2 py-1.5 text-right">{tier ? naira(tier.priceKobo) : "—"}</td>;
                  })}
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{naira(r.priceKobo)}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{r.opening}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{r.newStock}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{r.sold}</td>
                  <td className="border border-[#c9c2ae] px-2 py-1.5 text-right">{r.closing}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="mt-4 flex flex-wrap gap-3 text-[12px]">
            {counters.map(([label, n]) => (
              <span key={label} className="rounded-full border border-[#c9c2ae] px-3 py-1"><span className="font-semibold">{label.toUpperCase()}</span> {n}</span>
            ))}
          </div>
        </DocSheet>
      ) : null}
    </>
  );
}
