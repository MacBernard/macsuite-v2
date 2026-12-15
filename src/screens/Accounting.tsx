import { useCallback, useEffect, useState } from "react";
import { dashboardStats, expenditureAdd, expenditureList, profitAndLoss, sessionUser } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { naira, toKobo, todayStr } from "../lib/utils";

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
  const [view, setView] = useState<"expenditures" | "pnl" | "kpis">("expenditures");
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

  const rev = pnl?.revenue;
  const dep = pnl?.deposits;

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}

      <div className="flex flex-wrap items-center gap-2">
        <div className="flex gap-1 rounded-[var(--radius-control)] border border-border bg-surface p-0.5">
          {([["expenditures", "Expenditures"], ["pnl", "Profit & loss"], ["kpis", "KPIs"]] as const).map(([k, label]) => (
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
