import { useCallback, useEffect, useState } from "react";
import { accountingReports, dashboardStats, expenditureAdd, expenditureList, profitAndLoss, profileGet, salesAnalysis, sessionUser } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { naira, toKobo, todayStr } from "../lib/utils";
import Letterhead from "../components/Letterhead";
import type { Profile } from "../lib/types";

// Accounting (proposal 3.4): the money the hotel spends and the monthly
// profit-and-loss statement, as v1's Accounting screens worked. Every
// amount is integer kobo and every subtotal is server arithmetic, so the
// books and this screen can never disagree. Months are Lagos calendar
// months, matching how the desk lives.

const DEPARTMENTS = [
  "Food & Beverage", "Front Desk", "Housekeeping", "Maintenance",
  "Management", "Security", "Accounting", "Electricity/Water"
];
const CATEGORIES = [
  "Fuel Expense", "Building Expense", "Utilities (Water/Electricity)", "Staff Salaries",
  "Other Expense", "Internet Expense", "Cleaning Materials", "Security", "Refunds", "Taxes"
];
const UNITS = ["Litre", "Bag", "Kg", "Roll", "Pail", "Carton", "Cyl", "Crate", "Basket", "Bucket", "Box"];
const METHOD_LABEL: Record<string, string> = { cash: "Cash", pos: "Point of Sale", transfer: "Transfer" };

type ExpenditureItem = { description: string; unit: string; qty: number; unitCostKobo: number; subtotalKobo: number };
type ExpenditureEntry = {
  id: string; day: string; department: string; category: string; description: string;
  items: ExpenditureItem[]; totalKobo: number; postedBy: string; approvedBy: string;
};
type ExpenditureData = {
  month: string; entries: ExpenditureEntry[]; totalKobo: number;
  byCategory: { category: string; kobo: number }[];
  byDepartment: { department: string; kobo: number }[];
};
type PnlData = {
  month: string;
  revenue: { roomKobo: number; restaurantKobo: number; barKobo: number; laundryKobo: number; otherChargesKobo: number; otherIncomeKobo: number; creditSalesKobo: number; netKobo: number };
  nightsSold: number; adrKobo: number;
  expenses: { byDepartment: { department: string; kobo: number }[]; totalKobo: number };
  profitKobo: number;
  deposits: { cashKobo: number; posKobo: number; transferKobo: number; totalKobo: number };
  payoutsKobo: number;
};
type DashData = { total: number; occupied: number; available: number; ooo: number; checkingOut: number; arrival: number };
// v1's Daily, Monthly and Yearly reports: one card per Lagos day, month or
// year, each with its own Deposit, Payout and Balance totals.
type ReportRow = { paidAt: string; day: string; guest: string; code: string; category: string; method: string; details: string; amountKobo: number; receivedBy: string };
type ReportGroup = { key: string; rows: ReportRow[]; depositKobo: number; payoutKobo: number; balanceKobo: number };
type ReportsData = { period: string; anchor: string; groups: ReportGroup[]; totalDepositKobo: number; totalPayoutKobo: number; totalBalanceKobo: number };
// v1's Daily Sales Analysis: one Lagos day's business as a single document.
// The guest rows carry each stay's folio arithmetic; the occupancy block
// counts the house; the revenue block nets the day's takings against the
// day's expenditure; the payments reconciliation splits the day's money by
// method, received against refunded.
type SalesGuest = {
  sn: number; code: string; guest: string; room: string; rateKobo: number;
  checkIn: string; checkOut: string; nights: number; discountKobo: number;
  roomChargesKobo: number; restaurantKobo: number; barKobo: number; laundryKobo: number; otherKobo: number;
  totalBillsKobo: number; depositKobo: number; payoutKobo: number; balanceKobo: number;
};
type SalesData = {
  month: string; day: string;
  days: { date: string; guests: number; revenueKobo: number; depositsKobo: number; expensesKobo: number }[];
  guests: SalesGuest[];
  occupancy: { totalRooms: number; occupied: number; vacant: number; occupancyRateBp: number; checkInsToday: number; checkOutsToday: number; stayOver: number };
  revenue: { roomKobo: number; restaurantKobo: number; barKobo: number; laundryKobo: number; hallKobo: number; totalKobo: number; expensesKobo: number; creditSalesKobo: number; netKobo: number };
  payments: { rows: { method: string; methodLabel: string; receivedKobo: number; refundedKobo: number }[]; totalReceivedKobo: number; totalRefundedKobo: number; totalKobo: number };
};

const monthOf = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
const thisMonth = () => monthOf(new Date());
const shiftMonth = (m: string, delta: number) => {
  const [y, mm] = m.split("-").map(Number);
  return monthOf(new Date(y, mm - 1 + delta, 1));
};
const monthLabel = (m: string) =>
  new Date(`${m}-01T12:00:00`).toLocaleDateString("en-NG", { month: "long", year: "numeric" });
const dayLabel = (day: string) =>
  new Date(`${day}T12:00:00`).toLocaleDateString("en-NG", { day: "2-digit", month: "short", year: "numeric" });

function Tile({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
      <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{value}</div>
      {sub ? <div className="text-xs text-muted">{sub}</div> : null}
    </div>
  );
}

function Row({ label, kobo, strong }: { label: string; kobo: number; strong?: boolean }) {
  return (
    <div className={`flex items-center justify-between border-b border-border/60 py-1.5 text-sm ${strong ? "font-semibold text-text" : "text-text/90"}`}>
      <span>{label}</span>
      <span>{naira(kobo)}</span>
    </div>
  );
}

type ItemDraft = { description: string; unit: string; qty: string; unitCost: string };

const emptyItem = (): ItemDraft => ({ description: "", unit: "Litre", qty: "1", unitCost: "0" });

export default function Accounting() {
  const [view, setView] = useState<"reports" | "expenditures" | "pnl" | "kpis" | "sales">("expenditures");
  const [reportTab, setReportTab] = useState<"daily" | "monthly" | "yearly">("daily");
  const [reports, setReports] = useState<ReportsData | null>(null);
  const [rprofile, setRprofile] = useState<Profile | null>(null);
  const [printReport, setPrintReport] = useState<{ title: string; meta: { label: string; value: string }[]; group: ReportGroup } | null>(null);
  const [sales, setSales] = useState<SalesData | null>(null);
  const [salesDay, setSalesDay] = useState("");
  const [salesDoc, setSalesDoc] = useState(false);
  const [month, setMonth] = useState(thisMonth);
  const [exp, setExp] = useState<ExpenditureData | null>(null);
  const [pnl, setPnl] = useState<PnlData | null>(null);
  const [dash, setDash] = useState<DashData | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);

  const [openNew, setOpenNew] = useState(false);
  const [formDay, setFormDay] = useState(todayStr());
  const [formDepartment, setFormDepartment] = useState(DEPARTMENTS[2]);
  const [formCategory, setFormCategory] = useState(CATEGORIES[6]);
  const [formDescription, setFormDescription] = useState("");
  const [formApproved, setFormApproved] = useState("");
  const [items, setItems] = useState<ItemDraft[]>([emptyItem()]);
  const [expanded, setExpanded] = useState<string | null>(null);

  const load = useCallback(async (m: string) => {
    setLoading(true);
    setError("");
    setNotice("");
    try {
      const [e, p, d] = await Promise.all([
        expenditureList({ month: m }) as unknown as Promise<ExpenditureData>,
        profitAndLoss({ month: m }) as unknown as Promise<PnlData>,
        dashboardStats() as unknown as Promise<DashData>
      ]);
      setExp(e);
      setPnl(p);
      setDash(d);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { load(month); }, [load, month]);

  // The reports read on their own: opening the Reports tab, switching
  // between Daily/Monthly/Yearly or moving the month refetches the ledger.
  useEffect(() => {
    if (view !== "reports") return;
    let alive = true;
    (async () => {
      try {
        const r = (await accountingReports({ period: reportTab, month })) as unknown as ReportsData;
        if (alive) setReports(r);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, reportTab, month]);

  // The Sales analysis reads on its own: opening the tab, moving the month
  // or picking a day refetches. With no day named the desk opens today, the
  // day the report is for.
  useEffect(() => {
    if (view !== "sales") return;
    let alive = true;
    (async () => {
      try {
        const d = (await salesAnalysis({ month, ...(salesDay ? { day: salesDay } : {}) })) as unknown as SalesData;
        if (alive) setSales(d);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, month, salesDay]);

  // The letterhead every report card and print sheet carries, straight from
  // the hotel profile.
  useEffect(() => {
    (async () => {
      try { setRprofile((await profileGet()) as unknown as Profile); } catch { setRprofile(null); }
    })();
  }, []);

  const draftsTotalKobo = items.reduce((sum, it) => sum + Math.max(0, parseInt(it.qty || "0", 10) || 0) * toKobo(it.unitCost || "0"), 0);

  const saveExpenditure = async () => {
    setError("");
    setNotice("");
    try {
      const payload = {
        day: formDay,
        department: formDepartment,
        category: formCategory,
        description: formDescription,
        approvedBy: formApproved,
        items: items
          .filter(it => it.description.trim() && parseInt(it.qty || "0", 10) > 0)
          .map(it => ({ description: it.description.trim(), unit: it.unit, qty: parseInt(it.qty, 10), unitCostKobo: toKobo(it.unitCost || "0") }))
      };
      const res = (await expenditureAdd(payload)) as unknown as { totalKobo?: number };
      setOpenNew(false);
      setFormDay(todayStr());
      setFormDepartment(DEPARTMENTS[2]);
      setFormCategory(CATEGORIES[6]);
      setFormDescription("");
      setFormApproved("");
      setItems([emptyItem()]);
      setNotice(`Expenditure of ${naira(res?.totalKobo ?? draftsTotalKobo)} posted for ${monthLabel(month)}`);
      await load(month);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  // The sales document's CSV export: the guest rows exactly as the day's
  // document shows them, one line per booked room, sums included.
  const exportSalesCsv = () => {
    if (!sales) return;
    const esc = (v: string) => `"${v.replaceAll('"', '""')}"`;
    const money = (k: number) => (k / 100).toFixed(2);
    const lines = [
      `Daily Sales Analysis,${sales.day}`,
      `Hotel,${esc(rprofile?.hotelName || "")}`,
      "",
      "S/N,Guest,Room,Rate,Check-in,Check-out,LoS,Discount,Room charges,Restaurant,Laundry,Deposit,Amount utilised,O/S balance",
      ...sales.guests.map((g) =>
        [g.sn, esc(g.guest), esc(g.room), money(g.rateKobo), g.checkIn, g.checkOut, g.nights,
         money(g.discountKobo), money(g.roomChargesKobo), money(g.restaurantKobo), money(g.laundryKobo),
         money(g.depositKobo), money(g.totalBillsKobo), money(g.balanceKobo)].join(",")
      ),
      "",
      `Occupancy: Total rooms,${sales.occupancy.totalRooms}`,
      `Occupancy: Rooms occupied,${sales.occupancy.occupied}`,
      `Occupancy: Rooms vacant,${sales.occupancy.vacant}`,
      `Occupancy: Occupancy rate,${(sales.occupancy.occupancyRateBp / 100).toFixed(2)}%`,
      `Occupancy: Check-ins today,${sales.occupancy.checkInsToday}`,
      `Occupancy: Check-outs today,${sales.occupancy.checkOutsToday}`,
      `Occupancy: Stay-over guests,${sales.occupancy.stayOver}`,
      "",
      `Revenue: Room revenue,${money(sales.revenue.roomKobo)}`,
      `Revenue: Restaurant revenue,${money(sales.revenue.restaurantKobo)}`,
      `Revenue: Bar revenue,${money(sales.revenue.barKobo)}`,
      `Revenue: Laundry revenue,${money(sales.revenue.laundryKobo)}`,
      `Revenue: Hall revenue,${money(sales.revenue.hallKobo)}`,
      `Revenue: Total revenue,${money(sales.revenue.totalKobo)}`,
      `Revenue: Less expenses,${money(sales.revenue.expensesKobo)}`,
      `Revenue: Less credit sales,${money(sales.revenue.creditSalesKobo)}`,
      `Revenue: Net income,${money(sales.revenue.netKobo)}`,
      "",
      "Payments reconciliation: Method,Received,Refunded",
      ...sales.payments.rows.map((r) => `Payments reconciliation: ${esc(r.methodLabel)},${money(r.receivedKobo)},${money(r.refundedKobo)}`),
      `Payments reconciliation: Total,${money(sales.payments.totalReceivedKobo)},${money(sales.payments.totalRefundedKobo)}`
    ];
    const blob = new Blob(["\ufeff" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `daily-sales-analysis-${sales.day}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const rev = pnl?.revenue;
  const dep = pnl?.deposits;

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}

      <div className="flex flex-wrap items-center gap-2">
        <div className="flex gap-1 rounded-[var(--radius-control)] border border-border bg-surface p-0.5">
          {([["reports", "Reports"], ["sales", "Sales analysis"], ["expenditures", "Expenditures"], ["pnl", "Profit & loss"], ["kpis", "KPIs"]] as const).map(([k, label]) => (
            <button key={k} onClick={() => setView(k)}
              className={`rounded-[var(--radius-control)] px-3 py-1.5 text-sm ${view === k ? "bg-brand text-brand-ink font-semibold" : "text-muted hover:bg-brand-soft"}`}>
              {label}
            </button>
          ))}
        </div>
        <div className="ml-auto flex items-center gap-2">
          <Button variant="ghost" size="sm" onClick={() => setMonth(m => shiftMonth(m, -1))} aria-label="Previous month">‹</Button>
          <span className="min-w-36 text-center text-sm font-medium">{monthLabel(month)}</span>
          <Button variant="ghost" size="sm" disabled={month >= thisMonth()} onClick={() => setMonth(m => shiftMonth(m, 1))} aria-label="Next month">›</Button>
          {view === "expenditures" ? <Button variant="primary" onClick={() => setOpenNew(true)}>New expenditure</Button> : null}
        </div>
      </div>

      {loading ? <div className="text-sm text-muted">Loading the books…</div> : null}

      {view === "expenditures" && exp ? (
        <>
          <div className="grid gap-3 sm:grid-cols-3">
            <Tile label="Total expenditure" value={naira(exp.totalKobo)} sub={monthLabel(exp.month)} />
            <Tile label="Entries" value={String(exp.entries.length)} sub="posted this month" />
            <Tile label="Top department" value={exp.byDepartment[0]?.department ?? "—"} sub={exp.byDepartment[0] ? naira(exp.byDepartment[0].kobo) : "none posted"} />
          </div>

          <DataTable>
            <thead>
              <tr>
                <Th>Date posted</Th>
                <Th>Department</Th>
                <Th>Category</Th>
                <Th>Description</Th>
                <Th className="text-right">Total</Th>
                <Th>Posted by</Th>
                <Th>Approved by</Th>
                <Th></Th>
              </tr>
            </thead>
            <tbody>
              {exp.entries.map(e => (
                <tr key={e.id} className="align-top">
                  <Td>{dayLabel(e.day)}</Td>
                  <Td>{e.department}</Td>
                  <Td><Badge tone="dirty">{e.category}</Badge></Td>
                  <Td className="max-w-64">{e.description || "—"}</Td>
                  <Td className="text-right font-medium">{naira(e.totalKobo)}</Td>
                  <Td>{e.postedBy}</Td>
                  <Td>{e.approvedBy || "—"}</Td>
                  <Td>
                    <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => setExpanded(expanded === e.id ? null : e.id)}>
                      {expanded === e.id ? "Hide items" : `${e.items.length} item${e.items.length === 1 ? "" : "s"}`}
                    </button>
                    {expanded === e.id ? (
                      <div className="mt-2 border-t border-border/60 pt-2">
                        {e.items.map((it, i) => (
                          <div key={i} className="flex items-center justify-between gap-3 py-0.5 text-xs text-muted">
                            <span className="text-text/90">{it.description}</span>
                            <span>{it.qty} {it.unit} × {naira(it.unitCostKobo)} = {naira(it.subtotalKobo)}</span>
                          </div>
                        ))}
                      </div>
                    ) : null}
                  </Td>
                </tr>
              ))}
              {exp.entries.length === 0 ? (
                <tr><Td className="py-8 text-center text-muted" colSpan={8}>No expenditure posted for {monthLabel(exp.month)}</Td></tr>
              ) : null}
            </tbody>
          </DataTable>
        </>
      ) : null}


      {view === "reports" ? (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <div className="flex gap-1 rounded-[var(--radius-control)] border border-border bg-surface p-0.5">
              {([["daily", "Daily report"], ["monthly", "Monthly report"], ["yearly", "Yearly report"]] as const).map(([k, label]) => (
                <button key={k} onClick={() => setReportTab(k)}
                  className={`rounded-[var(--radius-control)] px-3 py-1.5 text-sm ${reportTab === k ? "bg-brand text-brand-ink font-semibold" : "text-muted hover:bg-brand-soft"}`}>
                  {label}
                </button>
              ))}
            </div>
          </div>

          {reports ? (
            <>
              <div className="grid gap-3 sm:grid-cols-3">
                <Tile label="Total deposits" value={naira(reports.totalDepositKobo)} sub={reports.period === "daily" ? monthLabel(reports.anchor) : reports.period === "monthly" ? monthLabel(reports.anchor) : reports.anchor} />
                <Tile label="Total payouts" value={naira(reports.totalPayoutKobo)} sub="paid back this period" />
                <Tile label="Balance" value={naira(reports.totalBalanceKobo)} sub="deposits minus payouts" />
              </div>

              {reports.groups.map((g) => {
                const title = reports.period === "daily" ? "Daily Report" : reports.period === "monthly" ? "Monthly Report" : "Yearly Report";
                const when = reports.period === "daily" ? dayLabel(g.key) : reports.period === "monthly" ? monthLabel(g.key) : g.key;
                const meta = [{ label: "Period", value: when }];
                const p = rprofile;
                const contacts = p ? [p.address, p.phone, p.email].filter(Boolean).join("  \u00b7  ") : "";
                return (
                  <div key={g.key} className="border border-border bg-surface">
                    <div className="flex items-start justify-between gap-4 border-b border-border px-4 py-3">
                      <div>
                        <div className="font-serif text-lg font-semibold text-text">{p?.hotelName || "Hotel"}</div>
                        {contacts ? <div className="text-xs text-muted">{contacts}</div> : null}
                        <div className="mt-1 text-sm font-medium text-text/90">{title} · {when}</div>
                      </div>
                      <Button variant="ghost" size="sm" onClick={() => setPrintReport({ title, meta, group: g })}>Print</Button>
                    </div>
                    <div className="overflow-x-auto">
                      <table className="w-full text-sm">
                        <thead>
                          <tr className="border-b border-border text-left text-[11px] uppercase tracking-wider text-muted">
                            <Th>Guest</Th>
                            <Th>Booking</Th>
                            <Th>Category</Th>
                            <Th>Payment method</Th>
                            <Th>Other details</Th>
                            <Th className="text-right">Amount</Th>
                          </tr>
                        </thead>
                        <tbody>
                          {g.rows.map((r, i) => (
                            <tr key={i} className="border-b border-border/60">
                              <Td>{r.guest}</Td>
                              <Td className="text-xs text-muted">{r.code}</Td>
                              <Td><Badge tone={r.category === "deposit" ? "ok" : "warn"}>{r.category === "deposit" ? "Deposit" : "Payout"}</Badge></Td>
                              <Td>{METHOD_LABEL[r.method] || r.method}</Td>
                              <Td className="max-w-56">{r.details || "\u2014"}</Td>
                              <Td className="text-right font-medium">{naira(r.amountKobo)}</Td>
                            </tr>
                          ))}
                          {g.rows.length === 0 ? (
                            <tr><Td className="py-6 text-center text-muted" colSpan={6}>No money recorded this period</Td></tr>
                          ) : null}
                        </tbody>
                        <tfoot>
                          <tr className="border-t-2 border-border text-sm font-semibold">
                            <Td colSpan={4}></Td>
                            <Td className="text-right">Deposit {naira(g.depositKobo)} · Payout {naira(g.payoutKobo)} · Balance {naira(g.balanceKobo)}</Td>
                            <Td></Td>
                          </tr>
                        </tfoot>
                      </table>
                    </div>
                  </div>
                );
              })}

              {reports.groups.length === 0 ? (
                <div className="border border-border bg-surface px-4 py-10 text-center text-sm text-muted">
                  No deposits recorded for {reports.period === "daily" || reports.period === "monthly" ? monthLabel(reports.anchor) : reports.anchor}
                </div>
              ) : null}
            </>
          ) : (
            <div className="text-sm text-muted">Loading the reports…</div>
          )}
        </>
      ) : null}

      {view === "sales" ? (
        <>
          {/* v1's Daily Sales Analysis: the month's days as cards; each one
              opens the full document, the way the desk walked v1's day list. */}
          {sales ? (
            sales.days.length === 0 ? (
              <div className="border border-border bg-surface px-4 py-10 text-center text-sm text-muted">
                No business recorded for {monthLabel(month)}. The day the desk sold or spent, it appears here.
              </div>
            ) : (
              <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                {sales.days.map((d) => (
                  <button key={d.date} type="button"
                    onClick={() => { setSalesDay(d.date); setSalesDoc(true); }}
                    className={`relative overflow-hidden border bg-surface px-4 py-3 text-left transition hover:border-brand ${salesDay === d.date && salesDoc ? "border-brand" : "border-border"}`}>
                    <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
                    <div className="text-sm font-semibold text-text">{dayLabel(d.date)}</div>
                    <div className="mt-1 flex items-baseline gap-3 text-xs text-muted">
                      <span>{d.guests} {d.guests === 1 ? "stay" : "stays"}</span>
                      <span>Revenue {naira(d.revenueKobo)}</span>
                    </div>
                    <div className="mt-0.5 text-xs text-muted">
                      Deposits {naira(d.depositsKobo)} · Expenses {naira(d.expensesKobo)}
                    </div>
                  </button>
                ))}
              </div>
            )
          ) : (
            <div className="text-sm text-muted">Loading the sales analysis…</div>
          )}
        </>
      ) : null}

      {view === "pnl" && pnl && rev && dep ? (
        <div className="grid gap-4 lg:grid-cols-2">
          <div className="border border-border bg-surface p-4">
            <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">Revenue · {monthLabel(pnl.month)}</div>
            <Row label="Room" kobo={rev.roomKobo} />
            {pnl.revenue.restaurantKobo > 0 || pnl.revenue.barKobo > 0 || pnl.revenue.laundryKobo > 0 || pnl.revenue.otherChargesKobo > 0 ? (
              <>
                {rev.restaurantKobo > 0 ? <Row label="Restaurant" kobo={rev.restaurantKobo} /> : null}
                {rev.barKobo > 0 ? <Row label="Bar" kobo={rev.barKobo} /> : null}
                {rev.laundryKobo > 0 ? <Row label="Laundry" kobo={rev.laundryKobo} /> : null}
                {rev.otherChargesKobo > 0 ? <Row label="Other charges" kobo={rev.otherChargesKobo} /> : null}
              </>
            ) : null}
            <Row label="Income from other sources" kobo={rev.otherIncomeKobo} />
            <Row label="Less credit sales" kobo={-rev.creditSalesKobo} />
            <div className="mt-2 border-t-2 border-border pt-2">
              <Row label="Net revenue" kobo={rev.netKobo} strong />
            </div>
            <div className="mt-4 text-[11px] font-semibold uppercase tracking-wider text-muted">Departmental expenses</div>
            {pnl.expenses.byDepartment.map(d => <Row key={d.department} label={d.department} kobo={d.kobo} />)}
            {pnl.expenses.byDepartment.length === 0 ? <div className="py-1.5 text-sm text-muted">Nothing posted</div> : null}
            <div className="mt-2 border-t-2 border-border pt-2">
              <Row label="Total expenditure" kobo={pnl.expenses.totalKobo} strong />
            </div>
            <div className="mt-4 border-t-2 border-border pt-2">
              <Row label="Profit" kobo={pnl.profitKobo} strong />
            </div>
          </div>
          <div className="space-y-4">
            <div className="border border-border bg-surface p-4">
              <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">Money the desk received · {monthLabel(pnl.month)}</div>
              <Row label="Cash" kobo={dep.cashKobo} />
              <Row label="Transfer" kobo={dep.transferKobo} />
              <Row label="Point of Sale" kobo={dep.posKobo} />
              <div className="mt-2 border-t-2 border-border pt-2">
                <Row label="Total deposits" kobo={dep.totalKobo} strong />
              </div>
              <Row label="Payouts" kobo={pnl.payoutsKobo} />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <Tile label="Room nights sold" value={String(pnl.nightsSold)} sub="this month" />
              <Tile label="Average daily rate" value={naira(pnl.adrKobo)} sub="room revenue ÷ nights sold" />
            </div>
          </div>
        </div>
      ) : null}

      {view === "kpis" && dash ? (
        <div className="space-y-4">
          <div className="grid gap-3 sm:grid-cols-4">
            <Tile label="Occupancy tonight" value={`${dash.total > 0 ? Math.round((dash.occupied / dash.total) * 100) : 0}%`} sub={`${dash.occupied} of ${dash.total} rooms`} />
            <Tile label="Rooms available" value={String(dash.available)} sub="clean and open" />
            <Tile label="Arrivals today" value={String(dash.arrival)} sub="reservations checking in" />
            <Tile label="Due out today" value={String(dash.checkingOut)} sub="in-house stays closing" />
          </div>
          {pnl && rev ? (
            <div className="border border-border bg-surface p-4">
              <div className="mb-3 text-[11px] font-semibold uppercase tracking-wider text-muted">Revenue by division · {monthLabel(pnl.month)}</div>
              {([
                ["Room", rev.roomKobo], ["Restaurant", rev.restaurantKobo], ["Bar", rev.barKobo],
                ["Laundry", rev.laundryKobo], ["Other charges", rev.otherChargesKobo]
              ] as const).map(([label, kobo]) => {
                const max = Math.max(1, rev.roomKobo, rev.restaurantKobo, rev.barKobo, rev.laundryKobo, rev.otherChargesKobo);
                return (
                  <div key={label} className="mb-2">
                    <div className="flex items-center justify-between text-xs">
                      <span className="text-text/90">{label}</span>
                      <span className="text-muted">{naira(kobo)}</span>
                    </div>
                    <div className="mt-1 h-2 rounded-full bg-surface-2">
                      <div className="h-2 rounded-full bg-brand" style={{ width: `${Math.round((kobo / max) * 100)}%` }} />
                    </div>
                  </div>
                );
              })}
            </div>
          ) : null}
          {exp ? (
            <div className="border border-border bg-surface p-4">
              <div className="mb-3 text-[11px] font-semibold uppercase tracking-wider text-muted">Expenditure by category · {monthLabel(exp.month)}</div>
              {exp.byCategory.length === 0 ? <div className="text-sm text-muted">Nothing posted</div> : exp.byCategory.map(c => (
                <div key={c.category} className="mb-2">
                  <div className="flex items-center justify-between text-xs">
                    <span className="text-text/90">{c.category}</span>
                    <span className="text-muted">{naira(c.kobo)}</span>
                  </div>
                  <div className="mt-1 h-2 rounded-full bg-surface-2">
                    <div className="h-2 rounded-full bg-warn" style={{ width: `${Math.round((c.kobo / Math.max(1, exp.totalKobo)) * 100)}%` }} />
                  </div>
                </div>
              ))}
            </div>
          ) : null}
        </div>
      ) : null}


      {view === "sales" && sales && salesDoc ? (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
          <div className="no-print mx-auto flex max-w-[1000px] items-center justify-end gap-2 py-3">
            <Button onClick={exportSalesCsv}>Export CSV</Button>
            <Button onClick={() => window.print()}>Print</Button>
            <Button variant="ghost" onClick={() => { setSalesDoc(false); setSalesDay(""); }}>Close</Button>
          </div>
          <div className="print-sheet mx-auto mb-10 max-w-[1000px] bg-white p-10 text-[#111111]">
            <Letterhead
              profile={rprofile ?? { hotelName: "", tagline: "", address: "", phone: "", email: "", logoDataUrl: null, paletteBrand: "#1E5B3F", paletteAccent: "#B8892B", bankName: "", bankAccountName: "", bankAccountNumber: "", features: { accommodation: true, bar: false, restaurant: false, laundry: false, smartDoors: false }, lockVendor: "", version: "", checkoutTime: "12:00", setupComplete: 1 }}
              documentTitle="Daily Sales Analysis"
              meta={[
                { label: "Period", value: dayLabel(sales.day) },
                { label: "Generated on", value: new Date().toLocaleString("en-GB", { timeZone: "Africa/Lagos" }) + " WAT" }
              ]}
            />

            {/* The guest rows: every stay holding a room that day, one row per
                booked room, the way the nights were sold. */}
            <div className="mt-5 overflow-x-auto">
              <table className="w-full text-[11px]">
                <thead>
                  <tr className="border-b-2 border-[#CCCCCC] text-left text-[10px] uppercase tracking-wider text-[#666666]">
                    <th className="py-2 font-semibold">S/N</th>
                    <th className="font-semibold">Guest</th>
                    <th className="font-semibold">Room</th>
                    <th className="text-right font-semibold">Rate</th>
                    <th className="font-semibold">Check-in</th>
                    <th className="font-semibold">Check-out</th>
                    <th className="text-center font-semibold">LoS</th>
                    <th className="text-right font-semibold">Discount</th>
                    <th className="text-right font-semibold">Room charges</th>
                    <th className="text-right font-semibold">Restaurant</th>
                    <th className="text-right font-semibold">Laundry</th>
                    <th className="text-right font-semibold">Deposit</th>
                    <th className="text-right font-semibold">Amount utilised</th>
                    <th className="text-right font-semibold">O/S balance</th>
                  </tr>
                </thead>
                <tbody>
                  {sales.guests.map((g) => (
                    <tr key={g.sn} className="border-b border-[#EEEEEE]">
                      <td className="py-1.5">{g.sn}</td>
                      <td className="py-1.5">{g.guest}</td>
                      <td className="py-1.5">{g.room}</td>
                      <td className="py-1.5 text-right">{naira(g.rateKobo)}</td>
                      <td className="py-1.5">{g.checkIn}</td>
                      <td className="py-1.5">{g.checkOut}</td>
                      <td className="py-1.5 text-center">{g.nights}</td>
                      <td className="py-1.5 text-right">{naira(g.discountKobo)}</td>
                      <td className="py-1.5 text-right">{naira(g.roomChargesKobo)}</td>
                      <td className="py-1.5 text-right">{naira(g.restaurantKobo)}</td>
                      <td className="py-1.5 text-right">{naira(g.laundryKobo)}</td>
                      <td className="py-1.5 text-right">{naira(g.depositKobo)}</td>
                      <td className="py-1.5 text-right">{naira(g.totalBillsKobo)}</td>
                      <td className="py-1.5 text-right font-medium">{naira(g.balanceKobo)}</td>
                    </tr>
                  ))}
                  {sales.guests.length === 0 ? (
                    <tr><td colSpan={14} className="py-4 text-center text-[#888888]">No stays held a room this day</td></tr>
                  ) : null}
                </tbody>
              </table>
            </div>

            {/* Occupancy: the house as the day found it; revenue: the day's
                takings less the day's expenditure; and the payments
                reconciliation, the day's money by method, received against
                refunded. */}
            <div className="mt-6 grid gap-8 sm:grid-cols-3">
              <div>
                <div className="border-b-2 border-[#CCCCCC] pb-1 text-[11px] font-semibold uppercase tracking-wider text-[#666666]">Occupancy</div>
                <div className="mt-2 space-y-1 text-sm">
                  {([["Total rooms", String(sales.occupancy.totalRooms)],
                    ["Rooms occupied", String(sales.occupancy.occupied)],
                    ["Rooms vacant", String(sales.occupancy.vacant)],
                    ["Occupancy rate", `${(sales.occupancy.occupancyRateBp / 100).toFixed(2)}%`],
                    ["Check-ins today", String(sales.occupancy.checkInsToday)],
                    ["Check-outs today", String(sales.occupancy.checkOutsToday)],
                    ["Stay-over guests", String(sales.occupancy.stayOver)]] as const).map(([label, value]) => (
                    <div key={label} className="flex items-center justify-between border-b border-[#EEEEEE] py-1">
                      <span>{label}</span><span className="font-medium">{value}</span>
                    </div>
                  ))}
                </div>
              </div>
              <div>
                <div className="border-b-2 border-[#CCCCCC] pb-1 text-[11px] font-semibold uppercase tracking-wider text-[#666666]">Revenue</div>
                <div className="mt-2 space-y-1 text-sm">
                  {([["Room revenue", naira(sales.revenue.roomKobo)],
                    ["Restaurant revenue", naira(sales.revenue.restaurantKobo)],
                    ["Bar revenue", naira(sales.revenue.barKobo)],
                    ["Laundry revenue", naira(sales.revenue.laundryKobo)],
                    ["Hall revenue", naira(sales.revenue.hallKobo)],
                    ["Total revenue", naira(sales.revenue.totalKobo)],
                    ["Less expenses", naira(sales.revenue.expensesKobo)],
                    ["Less credit sales", naira(sales.revenue.creditSalesKobo)],
                    ["Net income", naira(sales.revenue.netKobo)]] as const).map(([label, value], i, all) => (
                    <div key={label} className={`flex items-center justify-between border-b border-[#EEEEEE] py-1 ${i === all.length - 1 ? "border-b-2 border-[#CCCCCC] font-semibold" : ""}`}>
                      <span>{label}</span><span className="font-medium">{value}</span>
                    </div>
                  ))}
                </div>
              </div>
              <div>
                <div className="border-b-2 border-[#CCCCCC] pb-1 text-[11px] font-semibold uppercase tracking-wider text-[#666666]">Payments reconciliation</div>
                <table className="mt-2 w-full text-sm">
                  <thead>
                    <tr className="text-[10px] uppercase tracking-wider text-[#666666]">
                      <th className="py-1 text-left font-semibold">Method</th>
                      <th className="text-right font-semibold">Received</th>
                      <th className="text-right font-semibold">Refunded</th>
                    </tr>
                  </thead>
                  <tbody>
                    {sales.payments.rows.map((r) => (
                      <tr key={r.method} className="border-b border-[#EEEEEE]">
                        <td className="py-1">{r.methodLabel}</td>
                        <td className="py-1 text-right">{naira(r.receivedKobo)}</td>
                        <td className="py-1 text-right">{naira(r.refundedKobo)}</td>
                      </tr>
                    ))}
                    <tr className="border-t-2 border-[#CCCCCC] font-semibold">
                      <td className="py-1">Total</td>
                      <td className="py-1 text-right">{naira(sales.payments.totalReceivedKobo)}</td>
                      <td className="py-1 text-right">{naira(sales.payments.totalRefundedKobo)}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </div>

            <footer className="mt-6 border-t border-[#DDDDDD] pt-3 text-[10px] text-[#666666]">
              Generated by MacSuite. Occupancy rate, room charges and balances are server arithmetic in kobo; deposits, payouts and charges are the stay's own ledger lines.
            </footer>
          </div>
        </div>
      ) : null}

      {printReport ? (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
          <div className="no-print mx-auto flex max-w-[820px] items-center justify-end gap-2 py-3">
            <Button onClick={() => window.print()}>Print</Button>
            <Button variant="ghost" onClick={() => setPrintReport(null)}>Close</Button>
          </div>
          <div className="print-sheet mx-auto mb-10 max-w-[820px] bg-white p-10 text-[#111111] shadow-lg">
            <Letterhead
              profile={rprofile ?? { hotelName: "", tagline: "", address: "", phone: "", email: "", logoDataUrl: null, paletteBrand: "#1E5B3F", paletteAccent: "#B8892B", bankName: "", bankAccountName: "", bankAccountNumber: "", features: { accommodation: true, bar: false, restaurant: false, laundry: false, smartDoors: false }, lockVendor: "", version: "", checkoutTime: "12:00", setupComplete: 1 }}
              documentTitle={printReport.title}
              meta={[...printReport.meta, { label: "Generated on", value: new Date().toLocaleString("en-GB", { timeZone: "Africa/Lagos" }) + " WAT" }]}
            />
            <table className="mt-5 w-full text-sm">
              <thead>
                <tr className="border-b border-[#CCCCCC] text-left text-[11px] uppercase tracking-wider text-[#666666]">
                  <th className="py-2 font-semibold">Guest</th>
                  <th className="font-semibold">Category</th>
                  <th className="font-semibold">Payment method</th>
                  <th className="font-semibold">Other details</th>
                  <th className="text-right font-semibold">Amount</th>
                </tr>
              </thead>
              <tbody>
                {printReport.group.rows.map((r, i) => (
                  <tr key={i} className="border-b border-[#EEEEEE]">
                    <td className="py-1.5">{r.guest}</td>
                    <td className="py-1.5">{r.category === "deposit" ? "Deposit" : "Payout"}</td>
                    <td className="py-1.5">{METHOD_LABEL[r.method] || r.method}</td>
                    <td className="py-1.5">{r.details || "-"}</td>
                    <td className="py-1.5 text-right">{naira(r.amountKobo)}</td>
                  </tr>
                ))}
                {printReport.group.rows.length === 0 ? (
                  <tr><td colSpan={5} className="py-4 text-center text-[#888888]">No money recorded this period</td></tr>
                ) : null}
              </tbody>
              <tfoot>
                <tr className="border-t-2 border-[#CCCCCC] font-semibold">
                  <td colSpan={4} className="py-2 text-right">Deposit {naira(printReport.group.depositKobo)} · Payout {naira(printReport.group.payoutKobo)} · Balance {naira(printReport.group.balanceKobo)}</td>
                  <td></td>
                </tr>
              </tfoot>
            </table>
            <footer className="mt-6 border-t border-[#DDDDDD] pt-3 text-[10px] text-[#666666]">
              Generated by MacSuite. Balance is deposits less payouts, as the books carry them.
            </footer>
          </div>
        </div>
      ) : null}

      <Drawer open={openNew} onOpenChange={setOpenNew} title="New expenditure" subtitle={`Posted by ${sessionUser() || "the desk"}`}>
        <div className="space-y-3">
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Date posted"><Input type="date" value={formDay} onChange={e => setFormDay(e.target.value)} /></Field>
            <Field label="Department">
              <Select value={formDepartment} onChange={e => setFormDepartment(e.target.value)}>
                {DEPARTMENTS.map(d => <option key={d}>{d}</option>)}
              </Select>
            </Field>
            <Field label="Category">
              <Select value={formCategory} onChange={e => setFormCategory(e.target.value)}>
                {CATEGORIES.map(c => <option key={c}>{c}</option>)}
              </Select>
            </Field>
            <Field label="Approved by"><Input value={formApproved} onChange={e => setFormApproved(e.target.value)} placeholder="Who approved this spend" /></Field>
          </div>
          <Field label="Description"><Input value={formDescription} onChange={e => setFormDescription(e.target.value)} placeholder="What this spend was for" /></Field>

          <div className="rounded-[var(--radius-card)] border border-border p-3">
            <div className="mb-2 flex items-center justify-between">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Line items</div>
              <Button variant="ghost" size="sm" onClick={() => setItems(xs => [...xs, emptyItem()])}>Add item</Button>
            </div>
            {items.map((it, i) => {
              const subKobo = Math.max(0, parseInt(it.qty || "0", 10) || 0) * toKobo(it.unitCost || "0");
              return (
                <div key={i} className="mb-2 grid grid-cols-12 items-end gap-2">
                  <div className="col-span-5">
                    <Field label={i === 0 ? "Item" : `Item ${i + 1}`}>
                      <Input value={it.description} placeholder="Diesel" onChange={e => setItems(xs => xs.map((x, j) => j === i ? { ...x, description: e.target.value } : x))} />
                    </Field>
                  </div>
                  <div className="col-span-2">
                    <Field label={i === 0 ? "Unit" : `Unit ${i + 1}`}>
                      <Select value={it.unit} onChange={e => setItems(xs => xs.map((x, j) => j === i ? { ...x, unit: e.target.value } : x))}>
                        {UNITS.map(u => <option key={u}>{u}</option>)}
                      </Select>
                    </Field>
                  </div>
                  <div className="col-span-1">
                    <Field label={i === 0 ? "Qty" : `Qty ${i + 1}`}>
                      <Input inputMode="numeric" value={it.qty} onChange={e => setItems(xs => xs.map((x, j) => j === i ? { ...x, qty: e.target.value } : x))} />
                    </Field>
                  </div>
                  <div className="col-span-2">
                    <Field label={i === 0 ? "Unit cost" : `Unit cost ${i + 1}`}>
                      <Input inputMode="decimal" value={it.unitCost} onChange={e => setItems(xs => xs.map((x, j) => j === i ? { ...x, unitCost: e.target.value } : x))} />
                    </Field>
                  </div>
                  <div className="col-span-2 pb-2 text-right text-xs text-muted">{naira(subKobo)}</div>
                </div>
              );
            })}
            <div className="border-t border-border pt-2 text-right text-sm font-semibold">Total {naira(draftsTotalKobo)}</div>
          </div>

          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setOpenNew(false)}>Close expenditure</Button>
            <Button variant="primary" onClick={saveExpenditure} disabled={draftsTotalKobo <= 0}>Save expenditure</Button>
          </div>
        </div>
      </Drawer>
    </div>
  );
}
