import { useCallback, useEffect, useState } from "react";
import { accountingGate, accountingKpis, accountingKpisOccupancyDays, accountingReconciliation, accountingReports, creditCollectionAdd, creditSaleAdd, creditSaleList, dashboardStats, expenditureAdd, expenditureList, profitAndLoss, profitAndLossYear, profileGet, salesAnalysis, sessionUser } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { naira, toKobo, todayStr } from "../lib/utils";
import Letterhead from "../components/Letterhead";
import { DailyPosSales, DailyStock } from "./DailyReports";
import type { Profile } from "../lib/types";
import { StatisticsPanel } from "./Statistics";

// Accounting (proposal 3.4): the money the hotel spends and the monthly
// profit-and-loss statement, as v1's Accounting screens worked. Every
// amount is integer kobo and every subtotal is server arithmetic, so the
// books and this screen can never disagree. Months are Lagos calendar
// months, matching how the desk lives.

const DEPARTMENTS = [
  "Food & Beverage", "Front Desk", "Housekeeping", "Maintenance",
  "Management", "Security", "Accounting", "Electricity/Water"
];
// v1's category list, read off the Expenditure form's dropdown in the
// accounting walkthrough: the same 24 entries, in the same order.
const CATEGORIES = [
  "Utilities (Water, Electricity)", "Bank Charges", "Electronics", "Inventory",
  "Furniture & Equipment", "Building Expense", "Accounts Payable",
  "Government Charges (VAT, TAX)", "Service Charge", "Owner Capital", "Drinks",
  "Bed Linens", "Toiletries", "Stock", "Laundry supplies", "Hall and Event",
  "Staff Salaries", "Overtime Expense", "Fuel Expense", "Internet Expense",
  "Maintenance Expense", "Cleaning Materials", "Food Supplies", "Refund"
];
const UNITS = ["Litre", "Bag", "Kg", "Roll", "Pail", "Carton", "Cyl", "Crate", "Basket", "Bucket", "Box"];
const METHOD_LABEL: Record<string, string> = { cash: "Cash", pos: "Point of Sale", transfer: "Transfer" };

type ExpenditureItem = { description: string; unit: string; qty: number; unitCostKobo: number; subtotalKobo: number };
type ExpenditureEntry = {
  id: string; day: string; incurredDate: string; department: string; category: string; description: string;
  items: ExpenditureItem[]; totalKobo: number; postedBy: string; approvedBy: string;
};
type ExpenditureData = {
  month: string; entries: ExpenditureEntry[]; totalKobo: number;
  byCategory: { category: string; kobo: number }[];
  byDepartment: { department: string; kobo: number }[];
};
type PnlData = {
  month: string;
  revenue: { roomKobo: number; restaurantKobo: number; barKobo: number; laundryKobo: number; otherChargesKobo: number; otherIncomeKobo: number; creditSalesKobo: number; forfeitedKobo: number; vatKobo: number; netKobo: number };
  nightsSold: number; adrKobo: number;
  expenses: { byDepartment: { department: string; kobo: number }[]; totalKobo: number };
  profitKobo: number;
  deposits: { cashKobo: number; posKobo: number; transferKobo: number; totalKobo: number; collectionsKobo: number };
  payoutsKobo: number;
};
// v1's P&L screen: the year as month cards, each carrying the nights spent,
// the month's revenue (gross), expenditure, profit and the money the desk
// received net of refunds.
type PnlCard = { month: string; nightsSold: number; revenueKobo: number; vatKobo: number; expenditureKobo: number; profitKobo: number; depositsKobo: number; collectionsKobo: number; refundsKobo: number; totalReceivedKobo: number };
// Credit sales (audit stage 6): a sale posted on credit to an organisation,
// settled later through collections; the statement reads these ledgers.
type CreditSale = { id: string; organisation: string; description: string; amountKobo: number; day: string; collectedKobo: number; outstandingKobo: number };
type CreditData = { month: string; entries: CreditSale[]; salesKobo: number; collectedKobo: number; outstandingKobo: number };
type PnlYearData = { year: string; months: PnlCard[] };
// v1's KPIs screen in one read: the house tonight, the month's bookings by
// source with the average per day, the month's transactions and orders, and
// the ADR line month by month across the year.
type ReconCheck = { name: string; kind: "kobo" | "count"; ledger: number; report: number; gap: number; ok: boolean };
type ReconData = {
  month: string;
  checks: ReconCheck[];
  bridge: { revenueKobo: number; creditSalesKobo: number; cashReceivedKobo: number; differenceKobo: number; note: string };
};

type KpisData = {
  month: string;
  rooms: { totalRooms: number; occupied: number; vacant: number; outOfOrder: number };
  bookings: { total: number; days: number; perDayBp: number; bySource: { source: string; count: number }[] };
  transactions: { count: number; receivedKobo: number; refundedKobo: number };
  orders: { count: number; chargesKobo: number };
  adrByMonth: { month: string; adrKobo: number }[];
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
  revenue: { roomKobo: number; restaurantKobo: number; barKobo: number; laundryKobo: number; hallKobo: number; totalKobo: number; vatKobo: number; expensesKobo: number; creditSalesKobo: number; netKobo: number };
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

const DONUT_COLORS = ["#1E5B3F", "#B8892B", "#9CA3AF", "#2563EB", "#7C3AED", "#0F766E"];
const pct = (part: number, total: number) => (total > 0 ? Math.round((part / total) * 100) : 0);
const sourceLabel = (source: string) => {
  const labels: Record<string, string> = { walk_in: "Walk-in", phone: "Phone", online: "Online", corporate: "Corporate", organisation: "Organisation", ota: "OTA" };
  return labels[source] ?? source.charAt(0).toUpperCase() + source.slice(1);
};
// A short naira reading for chart labels only; every stored figure stays in kobo.
const nairaShort = (kobo: number) => {
  if (kobo >= 100_000_000) return `\u20a6${(kobo / 100_000_000).toFixed(1)}m`;
  if (kobo >= 100_000) return `\u20a6${Math.round(kobo / 100_000)}k`;
  return naira(kobo);
};

// v1's KPIs donut: the month's mix as a ring, its legend beside it, and the
// headline figure in the middle.
function Donut({ title, parts, centerTop, centerSub, empty }: { title: string; parts: { label: string; value: number; color: string }[]; centerTop: string; centerSub: string; empty: string }) {
  const total = parts.reduce((sum, p) => sum + p.value, 0);
  const r = 56;
  const circ = 2 * Math.PI * r;
  let offset = 0;
  return (
    <div className="border border-border bg-surface p-4">
      <div className="mb-3 text-[11px] font-semibold uppercase tracking-wider text-muted">{title}</div>
      <div className="flex items-center gap-5">
        <svg width="150" height="150" viewBox="0 0 150 150" className="shrink-0" role="img" aria-label={title}>
          <circle cx="75" cy="75" r={r} fill="none" stroke="#E5E7EB" strokeWidth="18" />
          {total > 0
            ? parts.filter((p) => p.value > 0).map((p) => {
                const len = (p.value / total) * circ;
                const slice = (
                  <circle key={p.label} cx="75" cy="75" r={r} fill="none" stroke={p.color} strokeWidth="18"
                    strokeDasharray={`${len} ${circ - len}`} strokeDashoffset={-offset} transform="rotate(-90 75 75)" />
                );
                offset += len;
                return slice;
              })
            : null}
          <text x="75" y="72" textAnchor="middle" style={{ fontSize: 18, fontWeight: 600, fill: "#111111" }}>{centerTop}</text>
          <text x="75" y="89" textAnchor="middle" style={{ fontSize: 10, fill: "#6B7280" }}>{centerSub}</text>
        </svg>
        <div className="min-w-0 flex-1 space-y-1.5">
          {total > 0
            ? parts.filter((p) => p.value > 0).map((p) => (
                <div key={p.label} className="flex items-center justify-between text-xs">
                  <span className="flex items-center gap-1.5 text-text/90">
                    <span className="h-2 w-2 shrink-0 rounded-full" style={{ background: p.color }} />{p.label}
                  </span>
                  <span className="text-muted">{p.value} · {pct(p.value, total)}%</span>
                </div>
              ))
            : <div className="text-xs text-muted">{empty}</div>}
        </div>
      </div>
    </div>
  );
}

// v1's ADR line: the year's average daily rate, month by month, straight
// off the P&L's month cards.
function AdrLine({ points }: { points: { month: string; adrKobo: number }[] }) {
  const w = 560, h = 170, padL = 46, padR = 12, padT = 20, padB = 26;
  const max = Math.max(1, ...points.map((p) => p.adrKobo));
  const stepX = (w - padL - padR) / Math.max(1, points.length - 1);
  const x = (i: number) => padL + i * stepX;
  const y = (v: number) => padT + (1 - v / max) * (h - padT - padB);
  const path = points.map((p, i) => `${i === 0 ? "M" : "L"} ${x(i).toFixed(1)} ${y(p.adrKobo).toFixed(1)}`).join(" ");
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-44 w-full" role="img" aria-label="Average daily rate by month">
      {[0, 0.5, 1].map((g) => (
        <g key={g}>
          <line x1={padL} x2={w - padR} y1={padT + g * (h - padT - padB)} y2={padT + g * (h - padT - padB)} stroke="#E5E7EB" strokeWidth="1" />
          <text x={padL - 6} y={padT + g * (h - padT - padB) + 3} textAnchor="end" style={{ fontSize: 9, fill: "#6B7280" }}>{g === 0 ? "\u20a60" : nairaShort(max * g)}</text>
        </g>
      ))}
      <path d={path} fill="none" stroke="#1E5B3F" strokeWidth="2" />
      {points.map((p, i) => (
        <g key={p.month}>
          <circle cx={x(i)} cy={y(p.adrKobo)} r="3" fill="#1E5B3F" />
          {p.adrKobo > 0 ? (
            <text x={x(i)} y={y(p.adrKobo) - 8} textAnchor="middle" style={{ fontSize: 9, fill: "#374151" }}>{nairaShort(p.adrKobo)}</text>
          ) : null}
          <text x={x(i)} y={h - 8} textAnchor="middle" style={{ fontSize: 9, fill: "#6B7280" }}>
            {new Date(`${p.month}-01T12:00:00`).toLocaleDateString("en-GB", { month: "short" })}
          </text>
        </g>
      ))}
    </svg>
  );
}

// Benedict's correction item 7 (Dec 16 2026): the KPIs occupancy bar became
// a vertical column chart of the daily occupancy rate over the last 30 days,
// drawn in the same visual language as the ADR line. The rate comes down as
// the server's integer basis points and is never recomputed as a float.
function OccColumns({ days }: { days: OccDay[] }) {
  const w = 560, h = 170, padL = 38, padR = 12, padT = 20, padB = 26;
  const n = Math.max(1, days.length);
  const stepX = (w - padL - padR) / n;
  const bw = Math.max(5, Math.min(16, stepX * 0.6));
  const baseY = h - padB;
  const y = (bp: number) => padT + (1 - bp / 10_000) * (baseY - padT);
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-44 w-full" role="img" aria-label="Daily occupancy rate, last 30 days">
      {[0, 25, 50, 75, 100].map((g) => (
        <g key={g}>
          <line x1={padL} x2={w - padR} y1={y(g * 100)} y2={y(g * 100)} stroke="#E5E7EB" strokeWidth="1" />
          <text x={padL - 6} y={y(g * 100) + 3} textAnchor="end" style={{ fontSize: 9, fill: "#6B7280" }}>{g}%</text>
        </g>
      ))}
      {days.map((d, i) => {
        const cx = padL + i * stepX + stepX / 2;
        const top = y(d.rateBp);
        return (
          <g key={d.day}>
            <rect x={cx - bw / 2} y={top} width={bw} height={Math.max(0.5, baseY - top)} fill="#1E5B3F">
              <title>{`${dayLabel(d.day)} · ${Math.round(d.rateBp / 100)}% · ${d.occupied} of ${d.totalRooms} rooms`}</title>
            </rect>
            {i % 5 === 4 || i === n - 1 ? (
              <text x={cx} y={h - 8} textAnchor="middle" style={{ fontSize: 9, fill: "#6B7280" }}>{dayLabel(d.day)}</text>
            ) : null}
          </g>
        );
      })}
    </svg>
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

// Benedict's correction item 7 (Dec 16 2026): one day of the KPIs daily
// occupancy chart, the server's integer basis points.
type OccDay = { day: string; occupied: number; totalRooms: number; rateBp: number };

type ItemDraft = { description: string; unit: string; qty: string; unitCost: string };

const emptyItem = (): ItemDraft => ({ description: "", unit: "Litre", qty: "1", unitCost: "0" });

// Benedict's correction item 2 (Dec 16 2026): the accounting subscription
// gate. active says the section opens at all; months lists the months of
// the read's year the subscription covers; currentCovered drives the
// New expenditure / New credit sale rule; salesMonth is v1's
// GetLastAccessibleDate fallback for the sales analysis; graceToday is
// v1's ShowGracePeriodNotice last-day renewal warning.
type GateData = { active: boolean; month: string; covered: boolean; year: string; months: string[]; currentMonth: string; currentCovered: boolean; salesMonth: string; graceToday: boolean };

export default function Accounting() {
  const [view, setView] = useState<"reports" | "posdsa" | "stockan" | "expenditures" | "credit" | "pnl" | "kpis" | "sales" | "recon">("reports");
  const [reportTab, setReportTab] = useState<"daily" | "monthly" | "yearly">("daily");
  const [reports, setReports] = useState<ReportsData | null>(null);
  const [rprofile, setRprofile] = useState<Profile | null>(null);
  const [printReport, setPrintReport] = useState<{ title: string; meta: { label: string; value: string }[]; group: ReportGroup } | null>(null);
  const [sales, setSales] = useState<SalesData | null>(null);
  const [salesDay, setSalesDay] = useState("");
  const [salesDoc, setSalesDoc] = useState(false);
  // Correction item 3: the Daily Sales Analysis prints A4 landscape. The
  // rule rides in only while the document is open, so the other print
  // views keep their own paper.
  useEffect(() => {
    if (!salesDoc) return;
    const style = document.createElement("style");
    style.textContent = "@page { size: A4 landscape; }";
    document.head.appendChild(style);
    return () => { style.remove(); };
  }, [salesDoc]);
  const [pnlYear, setPnlYear] = useState(thisMonth().slice(0, 4));
  const [pnlCards, setPnlCards] = useState<PnlYearData | null>(null);
  const [pnlStatement, setPnlStatement] = useState<PnlData | null>(null);
  const [kpis, setKpis] = useState<KpisData | null>(null);
  const [occDays, setOccDays] = useState<OccDay[] | null>(null);
  const [credit, setCredit] = useState<CreditData | null>(null);
  const [openCredit, setOpenCredit] = useState(false);
  const [csOrg, setCsOrg] = useState("");
  const [csDesc, setCsDesc] = useState("");
  const [csAmount, setCsAmount] = useState("");
  const [csDay, setCsDay] = useState(todayStr());
  const [collectSale, setCollectSale] = useState<CreditSale | null>(null);
  const [colAmount, setColAmount] = useState("");
  const [colMethod, setColMethod] = useState("cash");
  const [colDay, setColDay] = useState(todayStr());
  const [recon, setRecon] = useState<ReconData | null>(null);
  const [month, setMonth] = useState(thisMonth);
  const [exp, setExp] = useState<ExpenditureData | null>(null);
  const [pnl, setPnl] = useState<PnlData | null>(null);
  const [dash, setDash] = useState<DashData | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);
  // The subscription gate (correction item 2), refreshed with every load.
  const [gate, setGate] = useState<GateData | null>(null);

  const [openNew, setOpenNew] = useState(false);
  const [formDay, setFormDay] = useState(todayStr());
  const [formDepartment, setFormDepartment] = useState("Maintenance");
  const [formIncurred, setFormIncurred] = useState("");
  const [formCategory, setFormCategory] = useState("Fuel Expense");
  const [formDescription, setFormDescription] = useState("");
  const [formApproved, setFormApproved] = useState("");
  const [items, setItems] = useState<ItemDraft[]>([emptyItem()]);
  // v1's Monthly Expenditure toolbar (a department filter, a search box and
  // an export) plus the form's own Print, which lays the entry out as a
  // document before or instead of saving it.
  const [expDept, setExpDept] = useState("All");
  const [searchDraft, setSearchDraft] = useState("");
  const [searchQ, setSearchQ] = useState("");
  const [printExp, setPrintExp] = useState<{ day: string; incurredDate: string; department: string; category: string; description: string; approvedBy: string; items: ExpenditureItem[] } | null>(null);

  const load = useCallback(async (m: string) => {
    setLoading(true);
    setError("");
    setNotice("");
    try {
      // The subscription gate comes first (correction item 2): an
      // uncovered month keeps the ledger views open but the P&L statement
      // closed, so the books never render a month the subscription does
      // not cover.
      const g = (await accountingGate({ month: m })) as unknown as GateData;
      setGate(g);
      const [e, d] = await Promise.all([
        expenditureList({ month: m }) as unknown as Promise<ExpenditureData>,
        dashboardStats() as unknown as Promise<DashData>
      ]);
      setExp(e);
      setDash(d);
      setPnl(g.covered ? ((await profitAndLoss({ month: m })) as unknown as PnlData) : null);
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
    // Correction item 2: the month's sales open only while the
    // subscription covers it. Until the gate for the month's year is in,
    // nothing fetches and nothing locks.
    // v1's GetLastAccessibleDate: the sales analysis opens the last
    // covered month at or before the requested one when the requested
    // month is not covered; with nothing covered the warning stays.
    if (gate && gate.year === month.slice(0, 4) && !gate.months.includes(month) && gate.salesMonth && gate.salesMonth !== month) {
      setMonth(gate.salesMonth);
      return () => { alive = false; };
    }
    const gateKnown = gate !== null && gate.year === month.slice(0, 4);
    if (gateKnown && !gate.months.includes(month)) {
      if (alive) setSales(null);
      return () => { alive = false; };
    }
    if (!gateKnown) return () => { alive = false; };
    (async () => {
      try {
        const d = (await salesAnalysis({ month, ...(salesDay ? { day: salesDay } : {}) })) as unknown as SalesData;
        if (alive) setSales(d);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, month, salesDay, gate]);

  // The credit ledger reads on its own: opening the tab or moving the
  // month refetches the month's credit sales and collections.
  useEffect(() => {
    if (view !== "credit") return;
    let alive = true;
    (async () => {
      try {
        const d = (await creditSaleList({ month })) as unknown as CreditData;
        if (alive) setCredit(d);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, month]);

  // The P&L reads on its own: opening the tab or moving the year refetches
  // the year of month cards; opening a card fetches that month's statement.
  useEffect(() => {
    if (view !== "pnl") return;
    let alive = true;
    (async () => {
      try {
        const y = (await profitAndLossYear({ year: pnlYear })) as unknown as PnlYearData;
        if (alive) setPnlCards(y);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, pnlYear]);

  // The KPIs read on their own: opening the tab or moving the month
  // refetches the month's figures.
  useEffect(() => {
    if (view !== "kpis") return;
    let alive = true;
    (async () => {
      try {
        const k = (await accountingKpis({ month })) as unknown as KpisData;
        if (alive) setKpis(k);
        const od = (await accountingKpisOccupancyDays({})) as unknown as { days: OccDay[] };
        if (alive) setOccDays(od.days ?? []);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, month]);

  // The reconciliation reads on its own: opening the tab or moving the
  // month re-runs the cross-checks against the ledgers.
  useEffect(() => {
    if (view !== "recon") return;
    let alive = true;
    (async () => {
      try {
        const r = (await accountingReconciliation({ month })) as unknown as ReconData;
        if (alive) setRecon(r);
      } catch (err) {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      }
    })();
    return () => { alive = false; };
  }, [view, month]);

  const openPnlStatement = async (m: string) => {
    try {
      // Correction item 2: an uncovered month shows the warning and opens
      // nothing.
      let covered: boolean | null = null;
      if (gate && gate.year === m.slice(0, 4)) covered = gate.months.includes(m);
      if (covered === null) {
        const g = (await accountingGate({ month: m })) as unknown as GateData;
        setGate(g);
        covered = g.months.includes(m);
      }
      if (!covered) {
        setNotice("The subscription does not cover that month.");
        return;
      }
      const st = (await profitAndLoss({ month: m })) as unknown as PnlData;
      setPnlStatement(st);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  // The letterhead every report card and print sheet carries, straight from
  // the hotel profile.
  useEffect(() => {
    (async () => {
      try { setRprofile((await profileGet()) as unknown as Profile); } catch { setRprofile(null); }
    })();
  }, []);

  const draftsTotalKobo = items.reduce((sum, it) => sum + Math.max(0, parseInt(it.qty || "0", 10) || 0) * toKobo(it.unitCost || "0"), 0);

  // The expenditure ledger reads the way v1's Monthly Expenditure read: one
  // row per line item, narrowed by the department filter and the search
  // term. The export and its total follow the same narrowed set.
  const allExpRows = exp ? exp.entries.flatMap((e) => e.items.map((it) => ({ e, it }))) : [];
  const expQuery = searchQ.trim().toLowerCase();
  const expRows = allExpRows.filter(({ e, it }) =>
    (expDept === "All" || e.department === expDept) &&
    (!expQuery || [it.description, e.category, e.department, e.description, e.postedBy, e.approvedBy]
      .some((v) => (v || "").toLowerCase().includes(expQuery))));
  const expRowsTotalKobo = expRows.reduce((sum, r) => sum + r.it.subtotalKobo, 0);

  const saveExpenditure = async () => {
    setError("");
    setNotice("");
    try {
      const payload = {
        day: formDay,
        incurredDate: formIncurred,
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
      setFormIncurred("");
      setFormDepartment("Maintenance");
      setFormCategory("Fuel Expense");
      setFormDescription("");
      setFormApproved("");
      setItems([emptyItem()]);
      setNotice(`Expenditure of ${naira(res?.totalKobo ?? draftsTotalKobo)} posted for ${monthLabel(month)}`);
      await load(month);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  // v1's expenditure form carried a Print button: the entry laid out as a
  // document, letterhead up top, before or instead of saving.
  const printDraftExp = () => {
    setPrintExp({
      day: formDay,
      incurredDate: formIncurred,
      department: formDepartment,
      category: formCategory,
      description: formDescription,
      approvedBy: formApproved,
      items: items
        .filter((it) => it.description.trim())
        .map((it) => ({
          description: it.description.trim(),
          unit: it.unit,
          qty: Math.max(0, parseInt(it.qty || "0", 10) || 0),
          unitCostKobo: toKobo(it.unitCost || "0"),
          subtotalKobo: Math.max(0, parseInt(it.qty || "0", 10) || 0) * toKobo(it.unitCost || "0")
        }))
    });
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
      `Revenue: of which VAT 7.5%,${money(sales.revenue.vatKobo)}`,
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

  // The expenditure ledger's CSV export: the filtered rows exactly as the
  // screen shows them, v1's Export button carried over.
  const exportExpendituresCsv = () => {
    if (!exp) return;
    const esc = (v: string) => `"${v.replaceAll('"', '""')}"`;
    const money = (k: number) => (k / 100).toFixed(2);
    const lines = [
      `Monthly Expenditure,${monthLabel(exp.month)}`,
      `Hotel,${esc(rprofile?.hotelName || "")}`,
      `Department filter,${esc(expDept)}`,
      ...(searchQ.trim() ? [`Search,${esc(searchQ.trim())}`] : []),
      "",
      "Items,Category,Unit,Qty,Cost,Subtotal,Date posted,Incurred,Department,Description,Posted by,Approved by",
      ...expRows.map(({ e, it }) =>
        [esc(it.description), esc(e.category), esc(it.unit), it.qty, money(it.unitCostKobo), money(it.subtotalKobo),
         dayLabel(e.day), dayLabel(e.incurredDate || e.day), esc(e.department), esc(e.description || ""), esc(e.postedBy), esc(e.approvedBy || "")].join(",")),
      "",
      `Total (${expRows.length} line items),${money(expRowsTotalKobo)}`
    ];
    const blob = new Blob(["\ufeff" + lines.join("\r\n")], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `monthly-expenditure-${exp.month}.csv`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const saveCreditSale = async () => {
    try {
      const amountKobo = toKobo(csAmount || "0");
      if (amountKobo <= 0) { setError("Amount must be greater than zero"); return; }
      await creditSaleAdd({ organisation: csOrg.trim(), description: csDesc.trim(), amountKobo, day: csDay });
      setNotice(`Credit sale for ${csOrg.trim()} posted`);
      setOpenCredit(false); setCsOrg(""); setCsDesc(""); setCsAmount(""); setCsDay(todayStr());
      const d = (await creditSaleList({ month })) as unknown as CreditData;
      setCredit(d);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const saveCollection = async () => {
    if (!collectSale) return;
    try {
      const amountKobo = toKobo(colAmount || "0");
      if (amountKobo <= 0) { setError("Amount must be greater than zero"); return; }
      await creditCollectionAdd({ saleId: collectSale.id, amountKobo, method: colMethod, day: colDay });
      setNotice(`Collection of ${naira(amountKobo)} recorded for ${collectSale.organisation}`);
      setCollectSale(null); setColAmount("");
      const d = (await creditSaleList({ month })) as unknown as CreditData;
      setCredit(d);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const rev = pnl?.revenue;

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}
      {gate?.graceToday ? (
        <div className="border border-warn/40 bg-warn/10 px-3 py-2 text-sm text-warn">
          The accounting subscription ends today. Renew it to keep the accounting section open after today.
        </div>
      ) : null}
      {gate && !gate.active ? (
        <div className="border border-warn/40 bg-warn/10 px-3 py-2 text-sm text-warn">
          The subscription is not active. Months it covered stay viewable; renew it to add new records or view uncovered months.
        </div>
      ) : null}

      {/* Correction list #2 item 5: the month navigator and the section's
          action button stay on the tabs' own visual row at any window width;
          the tab strip scrolls inside itself when the window is narrow
          instead of wrapping them onto a band below. */}
      <div className="flex items-center gap-2">
        <div className="no-scrollbar flex min-w-0 gap-1 overflow-x-auto rounded-[var(--radius-control)] border border-border bg-surface p-0.5">
          {([["reports", "Reports"], ["posdsa", "POS sales"], ["stockan", "Stock analysis"], ["sales", "Sales analysis"], ["expenditures", "Expenditures"], ["credit", "Credit sales"], ["pnl", "Profit & loss"], ["kpis", "KPIs"], ["recon", "Reconciliation"]] as const).map(([k, label]) => (
            <button key={k} onClick={() => setView(k)}
              className={`shrink-0 whitespace-nowrap rounded-[var(--radius-control)] px-3 py-1.5 text-sm ${view === k ? "bg-brand text-brand-ink font-semibold" : "text-muted hover:bg-brand-soft"}`}>
              {label}
            </button>
          ))}
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-2">
          <Button variant="ghost" size="sm" onClick={() => setMonth(m => shiftMonth(m, -1))} aria-label="Previous month">‹</Button>
          <span className="min-w-36 text-center text-sm font-medium">{monthLabel(month)}</span>
          <Button variant="ghost" size="sm" disabled={month >= thisMonth()} onClick={() => setMonth(m => shiftMonth(m, 1))} aria-label="Next month">›</Button>
          {view === "pnl" ? (
            <>
              <Button variant="ghost" size="sm" onClick={() => setPnlYear(String(Number(pnlYear) - 1))} aria-label="Previous year">‹</Button>
              <span className="min-w-16 text-center text-sm font-medium">{pnlYear}</span>
              <Button variant="ghost" size="sm" onClick={() => setPnlYear(String(Number(pnlYear) + 1))} aria-label="Next year">›</Button>
            </>
          ) : null}
          {/* Correction Dec 17 (item 6): adding new records needs a CURRENT
              subscription, so the buttons key off gate.active, not month
              coverage; a covered month stays viewable either way. */}
          {view === "expenditures" ? <Button variant="primary" onClick={() => setOpenNew(true)} disabled={gate ? !gate.active : false} title={gate && !gate.active ? "Renew the subscription to add new records" : undefined}>New expenditure</Button> : null}
          {view === "credit" ? <Button variant="primary" onClick={() => setOpenCredit(true)} disabled={gate ? !gate.active : false} title={gate && !gate.active ? "Renew the subscription to add new records" : undefined}>New credit sale</Button> : null}
        </div>
      </div>

      {loading ? <div className="text-sm text-muted">Loading the books…</div> : null}

      {view === "expenditures" && exp ? (
        <>
          <div className="grid gap-3 sm:grid-cols-3">
            <Tile label="Total expenditure" value={naira(exp.totalKobo)} sub={monthLabel(exp.month)} />
            <Tile label="Entries" value={String(exp.entries.length)} sub="posted this month" />
            <Tile label="Top department" value={exp.byDepartment[0]?.department ?? "\u2014"} sub={exp.byDepartment[0] ? naira(exp.byDepartment[0].kobo) : "none posted"} />
          </div>

          {/* v1's Monthly Expenditure toolbar: the department filter, the
              search box with its Search button, and the export. */}
          <div className="flex flex-wrap items-center gap-2">
            <Select value={expDept} onChange={(ev) => setExpDept(ev.target.value)} className="w-44">
              <option value="All">All departments</option>
              {DEPARTMENTS.map((d) => <option key={d}>{d}</option>)}
            </Select>
            <div className="flex min-w-64 flex-1 items-center gap-2">
              <Input value={searchDraft} onChange={(ev) => setSearchDraft(ev.target.value)}
                onKeyDown={(ev) => { if (ev.key === "Enter") setSearchQ(searchDraft); }}
                placeholder="Search item, category, department, description…" />
              <Button variant="ghost" onClick={() => setSearchQ(searchDraft)}>Search</Button>
            </div>
            <Button variant="ghost" onClick={exportExpendituresCsv}>Export</Button>
          </div>

          {/* One row per line item, the way v1's ledger read: Items,
              Category, Unit, Qty, Cost, Subtotal, then the posting record. */}
          <DataTable>
            <thead>
              <tr>
                <Th>Items</Th>
                <Th>Category</Th>
                <Th>Unit</Th>
                <Th>Qty</Th>
                <Th className="text-right">Cost</Th>
                <Th className="text-right">Subtotal</Th>
                <Th>Date posted</Th>
                <Th>Incurred</Th>
                <Th>Department</Th>
                <Th>Description</Th>
                <Th>Posted by</Th>
                <Th>Approved by</Th>
              </tr>
            </thead>
            <tbody>
              {expRows.map(({ e, it }, i) => (
                <tr key={`${e.id}:${i}`} className="align-top">
                  <Td>{it.description}</Td>
                  <Td><Badge tone="dirty">{e.category}</Badge></Td>
                  <Td>{it.unit}</Td>
                  <Td>{it.qty}</Td>
                  <Td className="text-right">{naira(it.unitCostKobo)}</Td>
                  <Td className="text-right font-medium">{naira(it.subtotalKobo)}</Td>
                  <Td>{dayLabel(e.day)}</Td>
                  <Td>{dayLabel(e.incurredDate || e.day)}</Td>
                  <Td>{e.department}</Td>
                  <Td className="max-w-56">{e.description || "\u2014"}</Td>
                  <Td>{e.postedBy}</Td>
                  <Td>{e.approvedBy || "\u2014"}</Td>
                </tr>
              ))}
              {expRows.length === 0 ? (
                <tr>
                  <Td className="py-8 text-center text-muted" colSpan={12}>
                    {exp.entries.length === 0 ? `No expenditure posted for ${monthLabel(exp.month)}` : "No line item matches the filter"}
                  </Td>
                </tr>
              ) : null}
            </tbody>
          </DataTable>
        </>
      ) : null}


      {view === "credit" && credit ? (
        <div className="space-y-4">
          <div className="grid gap-3 sm:grid-cols-3">
            <Tile label="Credit sales" value={naira(credit.salesKobo)} sub={monthLabel(credit.month)} />
            <Tile label="Collected" value={naira(credit.collectedKobo)} sub="money the desk received" />
            <Tile label="Outstanding" value={naira(credit.outstandingKobo)} sub="still to collect" />
          </div>
          <DataTable>
            <thead>
              <tr>
                <Th>Organisation</Th>
                <Th>Description</Th>
                <Th className="text-right">Amount</Th>
                <Th className="text-right">Collected</Th>
                <Th className="text-right">Outstanding</Th>
                <Th>Date posted</Th>
                <Th></Th>
              </tr>
            </thead>
            <tbody>
              {credit.entries.map((s) => (
                <tr key={s.id}>
                  <Td>{s.organisation}</Td>
                  <Td className="max-w-56">{s.description || "\u2014"}</Td>
                  <Td className="text-right">{naira(s.amountKobo)}</Td>
                  <Td className="text-right">{naira(s.collectedKobo)}</Td>
                  <Td className="text-right font-medium">{naira(s.outstandingKobo)}</Td>
                  <Td>{dayLabel(s.day)}</Td>
                  <Td>{s.outstandingKobo > 0 ? <Button size="sm" variant="ghost" onClick={() => { setCollectSale(s); setColAmount(""); }}>Record collection</Button> : null}</Td>
                </tr>
              ))}
              {credit.entries.length === 0 ? (
                <tr><Td className="py-8 text-center text-muted" colSpan={7}>No credit sale posted for {monthLabel(credit.month)}</Td></tr>
              ) : null}
            </tbody>
          </DataTable>
        </div>
      ) : null}

      {view === "posdsa" ? <DailyPosSales profile={rprofile} /> : null}
      {view === "stockan" ? <DailyStock profile={rprofile} /> : null}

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
          {gate && gate.year === month.slice(0, 4) && !gate.months.includes(month) ? (
            <div className="border border-border bg-surface px-4 py-10 text-center text-sm text-muted">
              The subscription does not cover that month. Sales for {monthLabel(month)} open once the accounting subscription covers it.
            </div>
          ) : sales ? (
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

      {view === "pnl" ? (
        pnlCards ? (
          <>
            <div className="mb-2 text-xs text-muted">Cash received can carry deposits taken for future stays; it is not profit. Profit earned is the month's net revenue less expenditure.</div>
            {/* v1's P&L screen: the year as month cards, each carrying the
                nights spent, the month's revenue net of VAT, expenditure, profit
                and the money the desk received net of refunds. A card opens
                that month's statement. */}
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {pnlCards.months.map((c) => {
                const covered = gate && gate.year === pnlCards.year ? gate.months.includes(c.month) : null;
                return (
                <button key={c.month} type="button" onClick={() => openPnlStatement(c.month)}
                  className="relative overflow-hidden border border-border bg-surface px-4 py-3 text-left transition hover:border-brand">
                  <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
                  {covered === false ? <div className="absolute right-2 top-2 rounded bg-surface-2 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-muted">Locked</div> : null}
                  <div className="text-sm font-semibold text-text">{monthLabel(c.month)}</div>
                  <div className="mt-1 flex items-baseline gap-3 text-xs text-muted">
                    <span>{c.nightsSold} {c.nightsSold === 1 ? "night" : "nights"} spent</span>
                    <span>Revenue {naira(c.revenueKobo)}</span>
                    <span>of which VAT 7.5% {naira(c.vatKobo)}</span>
                  </div>
                  <div className="mt-0.5 text-xs text-muted">Expenditure {naira(c.expenditureKobo)}</div>
                  <div className="mt-2 flex items-center justify-between border-t border-border/60 pt-2">
                    <span className="text-xs font-semibold uppercase tracking-wider text-muted">Profit earned</span>
                    <span className={`text-sm font-semibold ${c.profitKobo < 0 ? "text-red-600" : "text-text"}`}>{naira(c.profitKobo)}</span>
                  </div>
                  <div className="mt-1 flex items-center justify-between text-xs text-muted">
                    <span>Cash received {naira(c.totalReceivedKobo)}</span>
                    <span>Deposits {naira(c.depositsKobo)} · Refunds {naira(c.refundsKobo)}</span>
                  </div>
                </button>
                );
              })}
            </div>
          </>
        ) : (
          <div className="text-sm text-muted">Loading the profit and loss…</div>
        )
      ) : null}

      {/* The statement a month card opens: the same books as the card, laid
          out as v1's monthly P&L statement, with the money the desk received
          netted the way the card footer carries it. */}
      {pnlStatement ? (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
          <div className="mx-auto mb-4 flex max-w-[900px] items-center justify-end gap-2 py-3">
            <Button variant="ghost" onClick={() => setPnlStatement(null)}>Close</Button>
          </div>
          <div className="mx-auto mb-10 max-w-[900px] border border-border bg-surface p-6">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Profit &amp; loss statement</div>
            <div className="mb-3 text-lg font-semibold text-text">{monthLabel(pnlStatement.month)}</div>
            <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">Revenue</div>
            <Row label="Room" kobo={pnlStatement.revenue.roomKobo} />
            {pnlStatement.revenue.restaurantKobo > 0 ? <Row label="Restaurant" kobo={pnlStatement.revenue.restaurantKobo} /> : null}
            {pnlStatement.revenue.barKobo > 0 ? <Row label="Bar" kobo={pnlStatement.revenue.barKobo} /> : null}
            {pnlStatement.revenue.laundryKobo > 0 ? <Row label="Laundry" kobo={pnlStatement.revenue.laundryKobo} /> : null}
            {pnlStatement.revenue.otherChargesKobo > 0 ? <Row label="Other charges" kobo={pnlStatement.revenue.otherChargesKobo} /> : null}
            <Row label="Income from other sources" kobo={pnlStatement.revenue.otherIncomeKobo} />
            {pnlStatement.revenue.forfeitedKobo > 0 ? <Row label="Forfeited deposits" kobo={pnlStatement.revenue.forfeitedKobo} /> : null}
            <Row label="Less credit sales" kobo={-pnlStatement.revenue.creditSalesKobo} />
            <Row label="of which VAT 7.5%" kobo={-pnlStatement.revenue.vatKobo} />
            <div className="mt-2 border-t-2 border-border pt-2">
              <Row label="Net revenue" kobo={pnlStatement.revenue.netKobo} strong />
            </div>
            <div className="mt-4 text-[11px] font-semibold uppercase tracking-wider text-muted">Departmental expenses</div>
            {pnlStatement.expenses.byDepartment.map(d => <Row key={d.department} label={d.department} kobo={d.kobo} />)}
            {pnlStatement.expenses.byDepartment.length === 0 ? <div className="py-1.5 text-sm text-muted">Nothing posted</div> : null}
            <div className="mt-2 border-t-2 border-border pt-2">
              <Row label="Total expenditure" kobo={pnlStatement.expenses.totalKobo} strong />
            </div>
            <div className="mt-4 border-t-2 border-border pt-2">
              <Row label="Profit earned" kobo={pnlStatement.profitKobo} strong />
            </div>
            <div className="mt-4 text-[11px] font-semibold uppercase tracking-wider text-muted">Money the desk received</div>
            <Row label="Cash" kobo={pnlStatement.deposits.cashKobo} />
            <Row label="Transfer" kobo={pnlStatement.deposits.transferKobo} />
            <Row label="Point of Sale" kobo={pnlStatement.deposits.posKobo} />
            {pnlStatement.deposits.collectionsKobo > 0 ? <Row label="Collections on credit sales" kobo={pnlStatement.deposits.collectionsKobo} /> : null}
            <div className="mt-2 border-t-2 border-border pt-2">
              <Row label="Total deposits" kobo={pnlStatement.deposits.totalKobo} strong />
            </div>
            <Row label="Payouts / refunds" kobo={pnlStatement.payoutsKobo} />
            <div className="mt-2 border-t-2 border-border pt-2">
              <Row label="Cash received (deposits, collections less refunds)" kobo={pnlStatement.deposits.totalKobo + pnlStatement.deposits.collectionsKobo - pnlStatement.payoutsKobo} strong />
            </div>
            <div className="mt-4 grid gap-3 sm:grid-cols-2">
              <Tile label="Room nights sold" value={String(pnlStatement.nightsSold)} sub="this month" />
              <Tile label="Average daily rate" value={naira(pnlStatement.adrKobo)} sub="room revenue ÷ nights sold" />
            </div>
          </div>
        </div>
      ) : null}

            {view === "kpis" ? (
        kpis ? (
          <div className="space-y-4">
            <div className="grid gap-3 sm:grid-cols-4">
              <Tile label="Occupancy tonight" value={`${kpis.rooms.totalRooms > 0 ? Math.round((kpis.rooms.occupied / kpis.rooms.totalRooms) * 100) : 0}%`} sub={`${kpis.rooms.occupied} of ${kpis.rooms.totalRooms} rooms`} />
              <Tile label="Rooms available" value={String(kpis.rooms.vacant)} sub="clean and open" />
              <Tile label="Arrivals today" value={String(dash?.arrival ?? 0)} sub="reservations checking in" />
              <Tile label="Due out today" value={String(dash?.checkingOut ?? 0)} sub="in-house stays closing" />
            </div>

            {/* v1's KPIs charts: the house tonight as a room-status pie, the
                month's bookings as a source donut with its average per day,
                the month's stat figures, and the ADR line month by month
                across the year. Every figure is read from the ledgers;
                nothing here is estimated. Benedict's correction item 7
                (Dec 16 2026): the horizontal occupancy bar became a vertical
                column chart of the DAILY occupancy rate over the last 30
                days, so the bar no longer repeats the donut. */}
            <div className="grid gap-4 lg:grid-cols-2">
              <div className="border border-border bg-surface p-4">
                <div className="mb-3 text-[11px] font-semibold uppercase tracking-wider text-muted">Daily occupancy · last 30 days</div>
                {occDays ? (
                  <>
                    <OccColumns days={occDays} />
                    <div className="mt-3 text-xs text-muted">Rate = rooms occupied that night over the hotel's rooms. Today's column is the Occupancy tonight figure.</div>
                  </>
                ) : (
                  <div className="text-sm text-muted">Loading the occupancy trend…</div>
                )}
              </div>
              <Donut
                title="Room status"
                parts={[
                  { label: "Occupied", value: kpis.rooms.occupied, color: "#1E5B3F" },
                  { label: "Vacant", value: kpis.rooms.vacant, color: "#B8892B" },
                  { label: "Out of order", value: kpis.rooms.outOfOrder, color: "#9CA3AF" }
                ]}
                centerTop={kpis.rooms.totalRooms > 0 ? `${Math.round((kpis.rooms.occupied / kpis.rooms.totalRooms) * 100)}%` : "0%"}
                centerSub="occupied"
                empty="No rooms yet"
              />
              <Donut
                title={`Bookings by source · ${monthLabel(kpis.month)}`}
                parts={kpis.bookings.bySource.map((b, i) => ({ label: sourceLabel(b.source), value: b.count, color: DONUT_COLORS[i % DONUT_COLORS.length] }))}
                centerTop={`${(kpis.bookings.perDayBp / 100).toFixed(1)}`}
                centerSub="bookings / day"
                empty="No bookings this month"
              />
              <div className="grid content-start gap-3 sm:grid-cols-3">
                <Tile label={`Revenue · ${monthLabel(kpis.month)}`} value={naira(pnl?.revenue.netKobo ?? 0)} sub="net of credit sales" />
                <Tile label="Transactions" value={String(kpis.transactions.count)} sub={`received ${naira(kpis.transactions.receivedKobo)} · refunded ${naira(kpis.transactions.refundedKobo)}`} />
                <Tile label="Orders posted" value={String(kpis.orders.count)} sub={naira(kpis.orders.chargesKobo)} />
              </div>
            </div>

            <div className="border border-border bg-surface p-4">
              <div className="mb-3 text-[11px] font-semibold uppercase tracking-wider text-muted">Average daily rate · {kpis.month.slice(0, 4)}</div>
              <AdrLine points={kpis.adrByMonth} />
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
            ) : gate && !gate.covered ? (
              <div className="border border-border bg-surface p-4 text-sm text-muted">
                The subscription does not cover that month. Revenue by division opens once it does.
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
            {/* Correction list #7 item 5 (Benedict, Dec 18 2026): the Statistics
                screen folded in here as the month's house statistics. */}
            <StatisticsPanel month={month} />
          </div>
        ) : (
          <div className="text-sm text-muted">Loading the KPIs…</div>
        )
      ) : null}

      {view === "recon" ? (
        recon ? (
          <>
            <div className="grid gap-3 md:grid-cols-2">
              {recon.checks.map((c) => {
                const fmt = (v: number) => (c.kind === "count" ? String(v) : naira(v));
                return (
                  <div key={c.name} className="border border-border bg-surface px-4 py-3">
                    <div className="flex items-center justify-between gap-2">
                      <div className="text-sm font-medium">{c.name}</div>
                      <Badge tone={c.ok ? "ok" : "warn"}>{c.ok ? "Match" : "Gap"}</Badge>
                    </div>
                    <div className="mt-2 space-y-1 text-sm">
                      <div className="flex items-center justify-between"><span className="text-text/90">Ledger</span><span>{fmt(c.ledger)}</span></div>
                      <div className="flex items-center justify-between"><span className="text-text/90">Report</span><span>{fmt(c.report)}</span></div>
                      <div className={`flex items-center justify-between ${c.ok ? "text-muted" : "font-semibold text-warn"}`}><span>Gap</span><span>{fmt(c.gap)}</span></div>
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="border border-border bg-surface px-4 py-3">
              <div className="mb-2 text-sm font-semibold">Earned against received &middot; {monthLabel(recon.month)}</div>
              <Row label="Revenue earned (net)" kobo={recon.bridge.revenueKobo} />
              <Row label="Less credit sales" kobo={recon.bridge.creditSalesKobo} />
              <Row label="Cash received (deposits less refunds)" kobo={recon.bridge.cashReceivedKobo} />
              <Row label="Difference (cash minus earned)" kobo={recon.bridge.differenceKobo} strong />
              <p className="mt-2 text-xs text-muted">{recon.bridge.note}</p>
            </div>
          </>
        ) : (
          <div className="text-sm text-muted">Running the cross-checks&hellip;</div>
        )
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
                    ["of which VAT 7.5%", naira(sales.revenue.vatKobo)],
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

      {printExp ? (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
          <div className="no-print mx-auto flex max-w-[820px] items-center justify-end gap-2 py-3">
            <Button onClick={() => window.print()}>Print</Button>
            <Button variant="ghost" onClick={() => setPrintExp(null)}>Close</Button>
          </div>
          <div className="print-sheet mx-auto mb-10 max-w-[820px] bg-white p-10 text-[#111111] shadow-lg">
            <Letterhead
              profile={rprofile ?? { hotelName: "", tagline: "", address: "", phone: "", email: "", logoDataUrl: null, paletteBrand: "#1E5B3F", paletteAccent: "#B8892B", bankName: "", bankAccountName: "", bankAccountNumber: "", features: { accommodation: true, bar: false, restaurant: false, laundry: false, smartDoors: false }, lockVendor: "", version: "", checkoutTime: "12:00", setupComplete: 1 }}
              documentTitle="Expenditure"
              meta={[
                { label: "Date posted", value: dayLabel(printExp.day) },
                { label: "Department", value: printExp.department },
                { label: "Category", value: printExp.category },
                { label: "Generated on", value: new Date().toLocaleString("en-GB", { timeZone: "Africa/Lagos" }) + " WAT" }
              ]}
            />
            {printExp.description ? <p className="mt-4 text-sm">{printExp.description}</p> : null}
            <table className="mt-4 w-full text-sm">
              <thead>
                <tr className="border-b border-[#CCCCCC] text-left text-[11px] uppercase tracking-wider text-[#666666]">
                  <th className="py-2 font-semibold">Description</th>
                  <th className="font-semibold">Unit</th>
                  <th className="font-semibold">Qty</th>
                  <th className="text-right font-semibold">Unit cost</th>
                  <th className="text-right font-semibold">Subtotal</th>
                </tr>
              </thead>
              <tbody>
                {printExp.items.map((it, i) => (
                  <tr key={i} className="border-b border-[#EEEEEE]">
                    <td className="py-1.5">{it.description}</td>
                    <td className="py-1.5">{it.unit}</td>
                    <td className="py-1.5">{it.qty}</td>
                    <td className="py-1.5 text-right">{naira(it.unitCostKobo)}</td>
                    <td className="py-1.5 text-right">{naira(it.subtotalKobo)}</td>
                  </tr>
                ))}
                {printExp.items.length === 0 ? (
                  <tr><td colSpan={5} className="py-4 text-center text-[#888888]">No line item entered yet</td></tr>
                ) : null}
              </tbody>
              <tfoot>
                <tr className="border-t-2 border-[#CCCCCC] font-semibold">
                  <td colSpan={4} className="py-2 text-right">Total</td>
                  <td className="py-2 text-right">{naira(printExp.items.reduce((sum, it) => sum + it.subtotalKobo, 0))}</td>
                </tr>
              </tfoot>
            </table>
            <div className="mt-5 grid grid-cols-2 gap-8 text-sm">
              <div>
                <div className="text-[11px] font-semibold uppercase tracking-wider text-[#666666]">Posted by</div>
                <div className="mt-1 border-b border-[#CCCCCC] pb-1">{sessionUser() || "\u2014"}</div>
              </div>
              <div>
                <div className="text-[11px] font-semibold uppercase tracking-wider text-[#666666]">Approved by</div>
                <div className="mt-1 border-b border-[#CCCCCC] pb-1">{printExp.approvedBy || "\u2014"}</div>
              </div>
            </div>
            <footer className="mt-6 border-t border-[#DDDDDD] pt-3 text-[10px] text-[#666666]">
              Generated by MacSuite. Amounts carry integer kobo and subtotals are server arithmetic.
            </footer>
          </div>
        </div>
      ) : null}

      <Drawer open={openCredit} onOpenChange={setOpenCredit} title="New credit sale" subtitle={`Posted by ${sessionUser() || "the desk"}`}>
        <div className="space-y-3">
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Organisation" required><Input value={csOrg} onChange={e => setCsOrg(e.target.value)} placeholder="Who the sale is on credit to" /></Field>
            <Field label="Date posted" required><Input type="date" value={csDay} onChange={e => setCsDay(e.target.value)} /></Field>
            <Field label="Amount" required><Input value={csAmount} onChange={e => setCsAmount(e.target.value)} placeholder="e.g. 5000" /></Field>
          </div>
          <Field label="Description"><Input value={csDesc} onChange={e => setCsDesc(e.target.value)} placeholder="What was sold on credit" /></Field>
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="ghost" onClick={() => setOpenCredit(false)}>Close</Button>
            <Button variant="primary" onClick={saveCreditSale}>Save credit sale</Button>
          </div>
        </div>
      </Drawer>
      <Drawer open={!!collectSale} onOpenChange={(o) => { if (!o) setCollectSale(null); }} title={`Record collection: ${collectSale?.organisation ?? ""}`} subtitle="Money the desk received against this credit sale">
        <div className="space-y-3">
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Amount" required><Input value={colAmount} onChange={e => setColAmount(e.target.value)} placeholder={collectSale ? `Outstanding ${naira(collectSale.outstandingKobo)}` : ""} /></Field>
            <Field label="Date" required><Input type="date" value={colDay} onChange={e => setColDay(e.target.value)} /></Field>
          </div>
          <Field label="Method" required>
            <Select value={colMethod} onChange={e => setColMethod(e.target.value)}>
              <option value="cash">Cash</option>
              <option value="pos">Point of Sale</option>
              <option value="transfer">Transfer</option>
            </Select>
          </Field>
          <div className="flex justify-end gap-2 pt-2">
            <Button variant="ghost" onClick={() => setCollectSale(null)}>Close</Button>
            <Button variant="primary" onClick={saveCollection}>Save collection</Button>
          </div>
        </div>
      </Drawer>
      <Drawer open={openNew} onOpenChange={setOpenNew} title="New expenditure" subtitle={`Posted by ${sessionUser() || "the desk"}`}>
        <div className="space-y-3">
          <div className="flex justify-end">
            <Button variant="ghost" size="sm" onClick={printDraftExp}>Print</Button>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Date posted" required><Input type="date" value={formDay} onChange={e => setFormDay(e.target.value)} /></Field>
            <Field label="Incurred date (optional)"><Input type="date" value={formIncurred} onChange={e => setFormIncurred(e.target.value)} /></Field>
            <Field label="Department" required>
              <Select value={formDepartment} onChange={e => setFormDepartment(e.target.value)}>
                {DEPARTMENTS.map(d => <option key={d}>{d}</option>)}
              </Select>
            </Field>
            <Field label="Category" required>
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
                    <Field label={i === 0 ? "Item" : `Item ${i + 1}`} required>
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
                    <Field label={i === 0 ? "Qty" : `Qty ${i + 1}`} required>
                      <Input inputMode="numeric" value={it.qty} onChange={e => setItems(xs => xs.map((x, j) => j === i ? { ...x, qty: e.target.value } : x))} />
                    </Field>
                  </div>
                  <div className="col-span-2">
                    <Field label={i === 0 ? "Unit cost" : `Unit cost ${i + 1}`} required>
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
