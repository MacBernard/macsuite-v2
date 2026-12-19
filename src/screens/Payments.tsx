import { useCallback, useEffect, useState } from "react";
import { paymentForfeit, paymentsList } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Input, Select } from "../components/ui/input";
import { naira } from "../lib/utils";
import PaymentInbox from "./PaymentInbox";

// Payments (proposal 3.4): the desk's ledger of every payment recorded on
// any booking, with the day's totals, exactly as v1's Transactions screen
// showed them. Deposit + Payout = Balance: both categories are money that
// passed the desk. A payment's day is its Lagos calendar day.

type PaymentRow = {
  id: string; guest: string; code: string; category: string; method: string;
  amountKobo: number; details: string; paidAt: string; day: string; receivedBy: string;
  forfeited?: boolean; forfeitable?: boolean;
};

type PaymentsData = {
  rows: PaymentRow[];
  summary: { depositKobo: number; payoutKobo: number; balanceKobo: number };
  dates: { date: string; count: number }[];
  outlet?: boolean;
  outlets?: string[];
};

const METHOD_LABEL: Record<string, string> = { cash: "Cash", pos: "Point of Sale", transfer: "Transfer", charge: "Billed to room" };
// The ledger carries deposit and payout rows for the desk and, since
// correction list #5 item 5, outlet collections for the service roles.
const CATEGORY_LABEL: Record<string, string> = {
  deposit: "Deposit", payout: "Payout", restaurant: "Restaurant", bar: "Bar", laundry: "Laundry"
};
const catLabel = (c: string) => CATEGORY_LABEL[c] ?? c;
const PAGE_SIZE = 50;

function dayLabel(day: string) {
  const d = new Date(day + "T12:00:00");
  return d.toLocaleDateString("en-NG", { day: "2-digit", month: "short", year: "2-digit" });
}

function timeLabel(iso: string) {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "\u2014";
  return d.toLocaleTimeString("en-NG", { hour: "2-digit", minute: "2-digit", hour12: true, timeZone: "Africa/Lagos" });
}

function Tile({ label, kobo }: { label: string; kobo: number }) {
  return (
    <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
      <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{naira(kobo)}</div>
    </div>
  );
}

export default function Payments({ role = "" }: { role?: string }) {
  const [data, setData] = useState<PaymentsData | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [search, setSearch] = useState("");
  const [date, setDate] = useState("");
  const [page, setPage] = useState(1);
  // Correction list #5 item 4: one payments surface with a switch. The
  // manually tracked records and the payment inbox live side by side; the
  // inbox tab shows for the roles the inbox gate allows. Correction list
  // #9 item 1 (Benedict, Dec 19 2026): the Receptionist belongs in that
  // gate -- reception is who receives the payments and watches the
  // payment alerts, so the desk signs in to both tabs.
  const [tab, setTab] = useState<"records" | "inbox">("records");
  const canInbox = ["Administrator", "Manager", "Developer", "Receptionist"].includes(role);

  const load = useCallback(async (opts: { search?: string; date?: string } = {}) => {
    setLoading(true);
    setError("");
    try {
      const res = (await paymentsList({ search: opts.search ?? "", date: opts.date ?? "" })) as unknown as PaymentsData;
      setData(res);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  // Forfeiting a deposit is a management decision, marked once: the server
  // refuses anything the rule does not allow and the desk sees the reason.
  const forfeit = async (id: string) => {
    try {
      await paymentForfeit({ paymentId: id });
      load({ search, date });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const rows = data?.rows ?? [];
  const pageCount = Math.max(1, Math.ceil(rows.length / PAGE_SIZE));
  const safePage = Math.min(page, pageCount);
  const pageRows = rows.slice((safePage - 1) * PAGE_SIZE, safePage * PAGE_SIZE);

  const exportCsv = () => {
    const head = ["Guest", "Booking", "Category", "Payment", "Payment Date", "Payment Time", "Other Details", "Received By", "Amount (NGN)"];
    const esc = (v: unknown) => `"${String(v ?? "").replace(/"/g, '""')}"`;
    const lines = rows.map(r => [
      r.guest, r.code, catLabel(r.category),
      METHOD_LABEL[r.method] ?? r.method, dayLabel(r.day), timeLabel(r.paidAt),
      r.details, r.receivedBy, (r.amountKobo / 100).toFixed(2)
    ].map(esc).join(","));
    const csv = [head.map(esc).join(","), ...lines].join("\n");
    const url = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `transactions-${date || "all"}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="space-y-4">
      {canInbox && (
        <div className="flex w-fit items-center gap-1 rounded-[var(--radius-control)] border border-border bg-surface-2 p-1 text-sm" role="tablist" aria-label="Payments surface">
          <button
            onClick={() => setTab("records")}
            aria-pressed={tab === "records"}
            className={`rounded-[var(--radius-control)] px-3 py-1 ${tab === "records" ? "bg-brand font-semibold text-brand-ink" : "text-muted hover:text-text"}`}
          >
            Payment records
          </button>
          <button
            onClick={() => setTab("inbox")}
            aria-pressed={tab === "inbox"}
            className={`rounded-[var(--radius-control)] px-3 py-1 ${tab === "inbox" ? "bg-brand font-semibold text-brand-ink" : "text-muted hover:text-text"}`}
          >
            Payment inbox
          </button>
        </div>
      )}
      {tab === "inbox" ? <PaymentInbox /> : (
        <>
          {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}

          {data?.outlet ? (
            <div className="grid gap-3 sm:grid-cols-1">
              <Tile label={`Collected (${(data.outlets ?? []).join(" + ")})`} kobo={data?.summary.depositKobo ?? 0} />
            </div>
          ) : (
            <div className="grid gap-3 sm:grid-cols-3">
              <Tile label="Deposit" kobo={data?.summary.depositKobo ?? 0} />
              <Tile label="Payout" kobo={data?.summary.payoutKobo ?? 0} />
              <Tile label="Balance" kobo={data?.summary.balanceKobo ?? 0} />
            </div>
          )}

      <div className="flex flex-wrap items-center gap-2">
        <Select
          value={date}
          onChange={e => { const v = e.target.value; setDate(v); setPage(1); load({ search, date: v }); }}
          className="w-44"
          aria-label="Payment day"
        >
          <option value="">All days</option>
          {(data?.dates ?? []).map(d => (
            <option key={d.date} value={d.date}>{dayLabel(d.date)} \u00b7 {d.count}</option>
          ))}
        </Select>
        <Input
          value={search}
          onChange={e => setSearch(e.target.value)}
          onKeyDown={e => { if (e.key === "Enter") { setPage(1); load({ search, date }); } }}
          placeholder="Search guest or booking"
          className="w-64"
          aria-label="Search payments"
        />
        <Button onClick={() => { setPage(1); load({ search, date }); }}>Search</Button>
        <Button variant="ghost" onClick={exportCsv} disabled={rows.length === 0}>Export</Button>
        <span className="ml-auto text-xs text-muted">
          {loading ? "Loading\u2026" : `${rows.length} payment${rows.length === 1 ? "" : "s"}`}
        </span>
      </div>

      <DataTable>
        <thead>
          <tr>
            <Th>Guest</Th>
            <Th>Deposit</Th>
            <Th>Category</Th>
            <Th>Payment</Th>
            <Th>Payment date</Th>
            <Th>Payment time</Th>
            <Th>Other details</Th>
            <Th>Received by</Th>
            <Th></Th>
          </tr>
        </thead>
        <tbody>
          {pageRows.map(r => (
            <tr key={r.id}>
              <Td className="font-medium">{r.guest}</Td>
              <Td>{naira(r.amountKobo)}</Td>
              <Td><Badge tone={r.category === "payout" ? "dirty" : "available"}>{catLabel(r.category)}</Badge></Td>
              <Td>{METHOD_LABEL[r.method] ?? r.method}</Td>
              <Td>{dayLabel(r.day)}</Td>
              <Td>{timeLabel(r.paidAt)}</Td>
              <Td>{r.details || "\u2014"}</Td>
              <Td>{r.receivedBy}</Td>
              <Td className="text-right">
                {r.forfeited ? <Badge tone="dirty">Forfeited</Badge> : r.forfeitable ? <Button size="sm" variant="ghost" onClick={() => forfeit(r.id)}>Mark forfeited</Button> : null}
              </Td>
            </tr>
          ))}
          {pageRows.length === 0 && !loading ? (
            <tr>
              <Td className="py-8 text-center text-muted" colSpan={9}>
                {search || date ? "No payments match this filter" : "No payments recorded yet"}
              </Td>
            </tr>
          ) : null}
        </tbody>
      </DataTable>

      <div className="flex items-center justify-center gap-3 text-sm text-muted">
        <Button variant="ghost" size="sm" disabled={safePage <= 1} onClick={() => setPage(safePage - 1)}>{"\u2039"} Previous</Button>
        <span>Page {safePage} of {pageCount}</span>
        <Button variant="ghost" size="sm" disabled={safePage >= pageCount} onClick={() => setPage(safePage + 1)}>Next {"\u203a"}</Button>
      </div>
        </>
      )}
    </div>
  );
}
