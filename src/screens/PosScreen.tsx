import { useCallback, useEffect, useMemo, useState } from "react";
import { Printer } from "lucide-react";
import {
  laundryServicesList,
  menuItemsList,
  posDocketCreate,
  posDocketGet,
  posDocketsList,
  posDocketItemAdd,
  posDocketItemRemove,
  posDocketItemSetQty,
  posDocketSave,
  posDocketSetDiscount,
  posDocketVoid,
  posPaymentAdd,
  posPaymentsList,
  posServicePoints,
  profileGet,
} from "../api";
import { Drawer } from "../components/ui/dialog";
import { Button } from "../components/ui/button";
import { Field, Input, Select } from "../components/ui/input";
import { Td, Th } from "../components/ui/table";
import Letterhead from "../components/Letterhead";
import type { Profile } from "../lib/types";
import { cn, fmtDateTime, naira, toKobo, todayStr } from "../lib/utils";

// The Restaurant/Bar point of sale (stage 1, Benedict's go-ahead Dec 16
// 2026): dockets replace the v1 order screens. One screen, two tabs. Order
// is the working surface: open a docket (walk-in or in-house, dine-in or
// room service), tap menu items, discount, save, take payment. Records
// lists dockets and payments with Lagos-day filters and the CSV export.
// Every figure on this screen comes from the backend; an in-house docket's
// saved total posts to the guest's bill, which the docket header says.
// Stock control lands in its own later stage (docs/pos-stage1-plan.md).

type Division = "restaurant" | "bar" | "laundry";
type DocketItem = { id: string; name: string; unitKobo: number; qty: number; lineKobo: number };
type DocketPayment = { id: string; method: string; amountKobo: number; details: string; receivedBy: string; receivedAt: string };
type Docket = {
  id: string; docketNo: string; receiptNo: string; division: string;
  customerType: string; orderType: string; bookingId: string; bookingCode: string;
  roomNumber: string; guestName: string; status: string; discountPct: number;
  subtotalKobo: number; discountKobo: number; totalKobo: number;
  createdBy: string; createdAt: string; paidAt: string; voidReason: string;
  paidKobo: number; dueKobo: number;
  items: DocketItem[]; payments: DocketPayment[];
};
type ListRow = Omit<Docket, "items" | "payments"> & { itemCount: number };
type PaymentRow = { id: string; docketId: string; docketNo: string; division: string; method: string; amountKobo: number; details: string; receivedBy: string; receivedAt: string };
type ServicePoint = { bookingId: string; code: string; guestName: string; roomId: string; roomNumber: string };
// Correction list #7 item 9: menu items carry their ledger count, so the
// picker shows what is left and a sold-out item says so on its face.
type MenuItem = { id: string; name: string; category?: string; menuCategory?: string; priceKobo: number; qty?: number; tracked?: boolean };

// The service roles' outlets inside the POS (correction list #4 item 2): a
// waiter works the restaurant, the bartender the bar, the laundry attendant
// laundry, and the cashier covers both restaurant and bar and can switch
// between the two. The backend refuses anything outside these on every
// POS command.
const SERVICE_OUTLETS: Record<string, Division[]> = {
  Waiter: ["restaurant"],
  Cashier: ["restaurant", "bar"],
  Bartender: ["bar"],
  "Laundry attendant": ["laundry"],
};

const METHOD_LABEL: Record<string, string> = { cash: "Cash", pos: "Point of Sale", transfer: "Transfer" };
const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));

const statusChip = (s: string) => {
  const map: Record<string, string> = {
    open: "border-amber-300 bg-amber-50 text-amber-800",
    paid: "border-emerald-300 bg-emerald-50 text-emerald-800",
    void: "border-red-300 bg-red-50 text-red-700",
  };
  const label: Record<string, string> = { open: "Open", paid: "Paid", void: "Void" };
  return (
    <span className={cn("inline-flex h-5 items-center rounded-full border px-2 text-[11px] font-medium", map[s] ?? "border-border bg-surface text-muted")}>
      {label[s] ?? s}
    </span>
  );
};

export default function PosScreen({ role }: { role: string }) {
  // The bartender auto-opens on the Bar and the laundry attendant on
  // laundry (correction list #4 item 2); everyone else opens on the
  // restaurant.
  const [division, setDivision] = useState<Division>(
    role === "Bartender" ? "bar" : role === "Laundry attendant" ? "laundry" : "restaurant"
  );
  const outlets: Division[] = SERVICE_OUTLETS[role] ?? ["restaurant", "bar", "laundry"];
  const [tab, setTab] = useState<"order" | "records">("order");
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [flash, setFlash] = useState("");
  const [dockets, setDockets] = useState<ListRow[]>([]);
  const [current, setCurrent] = useState<Docket | null>(null);
  const [menu, setMenu] = useState<MenuItem[]>([]);
  const [points, setPoints] = useState<ServicePoint[]>([]);
  const [profile, setProfile] = useState<Profile | null>(null);

  // The new-order form.
  const [newCustomer, setNewCustomer] = useState<"walk_in" | "in_house">("walk_in");
  const [newOrderType, setNewOrderType] = useState<"dine_in" | "room_service">("dine_in");
  const [newPoint, setNewPoint] = useState("");
  const [newGuest, setNewGuest] = useState("");

  // Discount.
  const [discountPct, setDiscountPct] = useState("");

  // The categorized order picker (correction list #5 item 6, Benedict's V1
  // bar demo Dec 17 2026): category tiles, a search box, and a Products view
  // that lists every item regardless of category. Tapping an item adds it
  // straight onto the open docket, as before.
  const [pickerCat, setPickerCat] = useState("all");
  const [pickerQuery, setPickerQuery] = useState("");

  // Payment drawer.
  const [payOpen, setPayOpen] = useState(false);
  const [payMethod, setPayMethod] = useState("cash");
  const [payAmount, setPayAmount] = useState("");
  const [payDetails, setPayDetails] = useState("");
  const [payError, setPayError] = useState("");

  // Void drawer (Administrator, Manager, Developer; the backend enforces it too).
  const [voidOpen, setVoidOpen] = useState(false);
  const [voidReason, setVoidReason] = useState("");
  const [voidError, setVoidError] = useState("");

  // Records tab.
  const [recFrom, setRecFrom] = useState(todayStr());
  const [recTo, setRecTo] = useState(todayStr());
  const [recStatus, setRecStatus] = useState("");
  const [recRows, setRecRows] = useState<ListRow[]>([]);
  const [payRows, setPayRows] = useState<PaymentRow[]>([]);

  // The print sheet.
  const [print, setPrint] = useState<{ d: Docket; kind: "receipt" | "invoice" } | null>(null);

  const canVoid = role === "Administrator" || role === "Manager" || role === "Developer";

  const loadDockets = useCallback(async () => {
    const rows = (await posDocketsList({})) as ListRow[];
    setDockets(rows);
  }, []);

  // The item list reloads after every docket change, so each chip's count
  // reflects the orders just taken (correction list #7 item 9).
  const loadMenu = useCallback(async () => {
    try {
      const [m, laundry] = await Promise.all([
        menuItemsList() as unknown as Promise<MenuItem[]>,
        laundryServicesList() as unknown as Promise<Record<string, unknown>[]>,
      ]);
      const laundryMenu: MenuItem[] = (laundry ?? []).map((r) => ({
        id: String(r.id ?? ""),
        name: String(r.name ?? ""),
        category: "laundry",
        priceKobo: Number(r.priceKobo ?? r.price_kobo ?? 0),
      }));
      setMenu([...(m as MenuItem[]), ...laundryMenu]);
    } catch {
      // The initial load already surfaces menu errors; a refresh failure
      // keeps the last good list.
    }
  }, []);

  useEffect(() => {
    let alive = true;
    (async () => {
      setLoading(true);
      try {
        const [p, m, pts, rows, laundry] = await Promise.all([
          profileGet() as unknown as Promise<Profile>,
          menuItemsList() as unknown as Promise<MenuItem[]>,
          posServicePoints() as unknown as Promise<ServicePoint[]>,
          posDocketsList({}) as unknown as Promise<ListRow[]>,
          // Laundry orders take their lines from the laundry price list
          // (correction list #4 item 2), not from the menu items.
          laundryServicesList() as unknown as Promise<Record<string, unknown>[]>,
        ]);
        if (!alive) return;
        setProfile(p);
        const laundryMenu: MenuItem[] = (laundry ?? []).map((r) => ({
          id: String(r.id ?? ""),
          name: String(r.name ?? ""),
          category: "laundry",
          priceKobo: Number(r.priceKobo ?? r.price_kobo ?? 0),
        }));
        setMenu([...(m as MenuItem[]), ...laundryMenu]);
        setPoints(pts);
        setDockets(rows);
        setError("");
      } catch (e) {
        if (alive) setError(errText(e));
      } finally {
        if (alive) setLoading(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, []);

  const divisionDockets = useMemo(
    () => dockets.filter((d) => d.division === division),
    [dockets, division],
  );
  const divisionMenu = useMemo(() => menu.filter((m) => m.category === division), [menu, division]);

  const pickerCats = useMemo(
    () => [...new Set(divisionMenu.map((m) => (m.menuCategory ?? "").trim()).filter(Boolean))].sort((a, b) => a.localeCompare(b)),
    [divisionMenu],
  );
  const hasUncategorised = useMemo(() => divisionMenu.some((m) => !(m.menuCategory ?? "").trim()), [divisionMenu]);
  const pickerItems = useMemo(() => {
    const q = pickerQuery.trim().toLowerCase();
    return divisionMenu.filter((m) => {
      const cat = (m.menuCategory ?? "").trim();
      const catOk = pickerCat === "all" || (pickerCat === "other" ? cat === "" : cat === pickerCat);
      const qOk = !q || m.name.toLowerCase().includes(q);
      return catOk && qOk;
    });
  }, [divisionMenu, pickerCat, pickerQuery]);
  const resetPicker = () => { setPickerCat("all"); setPickerQuery(""); };

  const openDocket = async (id: string) => {
    try {
      const d = (await posDocketGet(id)) as unknown as Docket;
      setCurrent(d);
      setDiscountPct(d.discountPct > 0 ? String(d.discountPct) : "");
      setFlash("");
      setError("");
      setTab("order");
      resetPicker();
    } catch (e) {
      setError(errText(e));
    }
  };

  const createDocket = async () => {
    setError("");
    const [bookingId, roomId] = newPoint.split("|");
    try {
      const d = (await posDocketCreate({
        division,
        customerType: newCustomer,
        orderType: newCustomer === "in_house" ? newOrderType : "dine_in",
        bookingId: newCustomer === "in_house" ? bookingId : "",
        roomId: newCustomer === "in_house" && newOrderType === "room_service" ? roomId : "",
        guestName: newCustomer === "walk_in" ? newGuest : "",
      })) as unknown as Docket;
      setCurrent(d);
      setDiscountPct("");
      setFlash(`Docket ${d.docketNo} opened.`);
      setNewGuest("");
      setNewPoint("");
      resetPicker();
      await loadDockets();
    } catch (e) {
      setError(errText(e));
    }
  };

  const act = async (fn: () => Promise<Docket>, note?: (d: Docket) => string) => {
    setError("");
    try {
      const d = await fn();
      setCurrent(d);
      if (note) setFlash(note(d));
      await loadDockets();
      await loadMenu();
    } catch (e) {
      setError(errText(e));
    }
  };

  const addItem = (m: MenuItem) => {
    if (!current) return;
    act(() =>
      posDocketItemAdd({ docketId: current.id, menuItemId: m.id, name: m.name, unitKobo: m.priceKobo, qty: 1 }) as unknown as Promise<Docket>,
    );
  };

  const setQty = (item: DocketItem, qty: number) => {
    if (!current) return;
    if (item.qty + qty < 0) return;
    act(() => posDocketItemSetQty({ docketId: current.id, itemId: item.id, qty: item.qty + qty }) as unknown as Promise<Docket>);
  };

  const removeItem = (item: DocketItem) => {
    if (!current) return;
    act(() => posDocketItemRemove({ docketId: current.id, itemId: item.id }) as unknown as Promise<Docket>);
  };

  const applyDiscount = () => {
    if (!current) return;
    const pct = Number(discountPct);
    if (Number.isNaN(pct) || pct < 0 || pct > 100) {
      setError("Discount must be between 0 and 100 percent");
      return;
    }
    act(() => posDocketSetDiscount({ docketId: current.id, pct }) as unknown as Promise<Docket>, (d) =>
      d.discountPct > 0 ? `Discount ${d.discountPct}% applied: ${naira(d.discountKobo)} off.` : "Discount removed.",
    );
  };

  const saveDocket = () => {
    if (!current) return;
    act(
      () => posDocketSave(current.id) as unknown as Promise<Docket>,
      (d) =>
        d.customerType === "in_house"
          ? `Saved. ${naira(d.totalKobo)} posts to ${d.guestName}'s bill${d.roomNumber ? ` (room ${d.roomNumber})` : ""}.`
          : `Docket ${d.docketNo} saved. ${naira(d.dueKobo)} still due.`,
    );
  };

  const openPayment = () => {
    if (!current) return;
    setPayMethod("cash");
    setPayAmount((current.dueKobo / 100).toFixed(2));
    setPayDetails("");
    setPayError("");
    setPayOpen(true);
  };

  const submitPayment = async () => {
    if (!current) return;
    setPayError("");
    const amount = toKobo(payAmount);
    if (!Number.isFinite(amount) || amount <= 0) {
      setPayError("Enter the amount received");
      return;
    }
    try {
      const d = (await posPaymentAdd({ docketId: current.id, method: payMethod, amountKobo: amount, details: payDetails })) as unknown as Docket;
      setCurrent(d);
      setPayOpen(false);
      setFlash(d.status === "paid" ? `Docket ${d.docketNo} fully paid: ${naira(d.totalKobo)}.` : `${naira(amount)} taken; ${naira(d.dueKobo)} still due.`);
      await loadDockets();
      await loadMenu();
    } catch (e) {
      setPayError(errText(e));
    }
  };

  const submitVoid = async () => {
    if (!current) return;
    setVoidError("");
    if (!voidReason.trim()) {
      setVoidError("A voided docket needs a reason");
      return;
    }
    try {
      const d = (await posDocketVoid(current.id, voidReason.trim())) as unknown as Docket;
      setCurrent(d);
      setVoidOpen(false);
      setVoidReason("");
      setFlash(`Docket ${d.docketNo} voided.`);
      await loadDockets();
      await loadMenu();
    } catch (e) {
      setVoidError(errText(e));
    }
  };

  const loadRecords = useCallback(async () => {
    setError("");
    try {
      const [rows, pays] = await Promise.all([
        posDocketsList({ from: recFrom, to: recTo, status: recStatus }) as unknown as Promise<ListRow[]>,
        posPaymentsList({ from: recFrom, to: recTo }) as unknown as Promise<PaymentRow[]>,
      ]);
      setRecRows(rows);
      setPayRows(pays);
    } catch (e) {
      setError(errText(e));
    }
  }, [recFrom, recTo, recStatus]);

  useEffect(() => {
    if (tab === "records") void loadRecords();
  }, [tab, loadRecords]);

  const exportCsv = () => {
    const head = ["Docket", "Division", "Status", "Customer", "Room", "Guest", "Items", "Subtotal", "Discount", "Total", "Paid", "Due", "Created by", "Created at"];
    const lines = recRows.map((r) =>
      [r.docketNo, r.division, r.status, r.customerType === "in_house" ? "In-house" : "Walk-in", r.roomNumber, r.guestName, r.itemCount, (r.subtotalKobo / 100).toFixed(2), (r.discountKobo / 100).toFixed(2), (r.totalKobo / 100).toFixed(2), (r.paidKobo / 100).toFixed(2), (r.dueKobo / 100).toFixed(2), r.createdBy, r.createdAt].join(","),
    );
    const blob = new Blob([[head.join(","), ...lines].join("\n")], { type: "text/csv" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `pos-dockets-${recFrom}-to-${recTo}.csv`;
    a.click();
    URL.revokeObjectURL(a.href);
  };

  const orderedDockets = useMemo(
    () =>
      [...divisionDockets].sort((a, b) => {
        const rank = (s: string) => (s === "open" ? 0 : s === "paid" ? 1 : 2);
        return rank(a.status) - rank(b.status) || b.createdAt.localeCompare(a.createdAt);
      }),
    [divisionDockets],
  );

  const lh = profile
    ? { hotelName: profile.hotelName, address: profile.address, phone: profile.phone, email: profile.email, logoDataUrl: profile.logoDataUrl, paletteAccent: profile.paletteAccent, rcNumber: profile.rcNumber }
    : { hotelName: "", address: "", phone: "", email: "", logoDataUrl: null, paletteAccent: "#B8892B" };

  const newOrderCard = (
    <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
      <div className="text-sm font-semibold text-text">New order</div>
      <div className="mt-3 grid grid-cols-2 gap-2">
        {(["walk_in", "in_house"] as const).map((c) => (
          <button
            key={c}
            onClick={() => { setNewCustomer(c); if (c === "walk_in") setNewOrderType("dine_in"); }}
            className={cn(
              "rounded-[var(--radius-control)] border px-3 py-2 text-xs font-medium",
              newCustomer === c ? "border-brand bg-brand-soft text-brand-text" : "border-border text-muted hover:bg-surface-2",
            )}
          >
            {c === "walk_in" ? "Walk-in" : "In-house guest"}
          </button>
        ))}
      </div>
      {newCustomer === "in_house" ? (
        <div className="mt-3 grid grid-cols-2 gap-2">
          {(["dine_in", "room_service"] as const).map((o) => (
            <button
              key={o}
              onClick={() => setNewOrderType(o)}
              className={cn(
                "rounded-[var(--radius-control)] border px-3 py-2 text-xs font-medium",
                newOrderType === o ? "border-brand bg-brand-soft text-brand-text" : "border-border text-muted hover:bg-surface-2",
              )}
            >
              {division === "laundry" ? (o === "dine_in" ? "Drop-off" : "Room pickup") : o === "dine_in" ? "Dine-in" : "Room service"}
            </button>
          ))}
        </div>
      ) : null}
      {newCustomer === "in_house" ? (
        <div className="mt-3 space-y-2">
          <Field label={newOrderType === "room_service" ? "Guest and room" : "Guest"}>
            <Select value={newPoint} onChange={(e) => setNewPoint(e.target.value)}>
              <option value="">{points.length === 0 ? "No checked-in guests" : "Choose the guest"}</option>
              {points.map((p) => (
                <option key={`${p.bookingId}|${p.roomId}`} value={`${p.bookingId}|${p.roomId}`}>
                  {p.roomNumber ? `Room ${p.roomNumber} — ` : ""}{p.guestName} ({p.code})
                </option>
              ))}
            </Select>
          </Field>
          <p className="text-[11px] text-muted">The saved total posts to this guest's bill.</p>
        </div>
      ) : (
        <div className="mt-3">
          <Field label="Guest name (optional)">
            <Input value={newGuest} onChange={(e) => setNewGuest(e.target.value)} placeholder="e.g. Mr. Adama" />
          </Field>
        </div>
      )}
      <Button className="mt-3 w-full" size="md" onClick={() => void createDocket()}>
        Open docket
      </Button>
    </div>
  );

  const docketListCard = (
    <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
      <div className="flex items-center justify-between">
        <div className="text-sm font-semibold text-text">Dockets</div>
        <div className="text-[11px] text-muted">{orderedDockets.length} in {division}</div>
      </div>
      <div className="mt-2 max-h-[420px] space-y-1 overflow-y-auto">
        {orderedDockets.length === 0 ? (
          <p className="py-6 text-center text-xs text-muted">No dockets yet</p>
        ) : (
          orderedDockets.map((d) => (
            <button
              key={d.id}
              onClick={() => void openDocket(d.id)}
              className={cn(
                "flex w-full items-center justify-between gap-2 rounded-[var(--radius-control)] border px-3 py-2 text-left text-xs",
                current?.id === d.id ? "border-brand bg-brand-soft" : "border-border hover:bg-surface-2",
              )}
            >
              <span className="min-w-0">
                <span className="block truncate font-medium text-text">{d.docketNo}</span>
                <span className="block truncate text-[11px] text-muted">
                  {d.customerType === "in_house" ? `${d.guestName}${d.roomNumber ? ` · room ${d.roomNumber}` : ""}` : d.guestName || "Walk-in"}
                </span>
              </span>
              <span className="flex shrink-0 items-center gap-2">
                <span className={cn("font-semibold", d.dueKobo > 0 && d.status === "open" ? "text-red-600" : "text-text")}>{naira(d.totalKobo)}</span>
                {statusChip(d.status)}
              </span>
            </button>
          ))
        )}
      </div>
    </div>
  );

  const editor = current ? (
    <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2">
            <span className="font-serif text-lg font-semibold text-text">{current.docketNo}</span>
            {statusChip(current.status)}
          </div>
          <div className="mt-0.5 text-xs text-muted">
            {current.customerType === "in_house"
              ? `${current.guestName}${current.roomNumber ? ` · room ${current.roomNumber}` : ""}${current.orderType === "room_service" ? (division === "laundry" ? " · room pickup" : " · room service") : division === "laundry" ? " · drop-off" : " · dine-in"}`
              : `${current.guestName || "Walk-in"} · dine-in`}
            {" · opened by "}
            {current.createdBy}
          </div>
        </div>
        <div className="flex gap-2">
          <Button variant="ghost" size="sm" onClick={() => setPrint({ d: current, kind: "receipt" })}>
            <Printer size={14} /> Receipt
          </Button>
          <Button variant="ghost" size="sm" onClick={() => setPrint({ d: current, kind: "invoice" })}>
            <Printer size={14} /> Invoice
          </Button>
          {canVoid && current.status !== "void" ? (
            <Button variant="danger" size="sm" onClick={() => { setVoidReason(""); setVoidError(""); setVoidOpen(true); }}>
              Void
            </Button>
          ) : null}
        </div>
      </div>

      <div className="mt-4 border-t border-border pt-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="text-xs font-semibold uppercase tracking-wider text-muted">Menu</div>
          <Input
            value={pickerQuery}
            onChange={(e) => setPickerQuery(e.target.value)}
            placeholder="Search items…"
            className="w-44"
            aria-label="Search menu items"
          />
        </div>
        <div className="mt-2 flex flex-wrap gap-1.5">
          {[{ key: "all", label: "Products" }, ...pickerCats.map((c) => ({ key: c, label: c })), ...(hasUncategorised ? [{ key: "other", label: "Other" }] : [])].map((c) => (
            <button
              key={c.key}
              onClick={() => setPickerCat(c.key)}
              className={cn(
                "rounded-full border px-3 py-1 text-[11px] font-medium",
                pickerCat === c.key ? "border-brand bg-brand-soft text-brand-text" : "border-border text-muted hover:bg-surface-2",
              )}
            >
              {c.label}
            </button>
          ))}
        </div>
        <div className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
          {divisionMenu.length === 0 ? (
            <p className="col-span-full py-3 text-xs text-muted">No {division} menu items yet. Add them on the {division} dashboard.</p>
          ) : pickerItems.length === 0 ? (
            <p className="col-span-full py-3 text-xs text-muted">No items match “{pickerQuery.trim() || pickerCat}”.</p>
          ) : (
            pickerItems.map((m) => (
              <button
                key={m.id}
                disabled={current.status !== "open"}
                onClick={() => addItem(m)}
                className="rounded-[var(--radius-control)] border border-border bg-surface px-3 py-2 text-left text-xs hover:bg-surface-2 disabled:opacity-40"
              >
                <span className="block truncate font-medium text-text">{m.name}</span>
                <span className="text-[11px] text-brand-text">{naira(m.priceKobo)}</span>
                {m.tracked && (m.category === "restaurant" || m.category === "bar") ? (
                  <span
                    className={cn(
                      "mt-0.5 block text-[11px] font-medium",
                      (m.qty ?? 0) <= 0 ? "text-red-600" : "text-muted",
                    )}
                  >
                    {(m.qty ?? 0) <= 0 ? "Out of stock" : `${m.qty} in stock`}
                  </span>
                ) : null}
              </button>
            ))
          )}
        </div>
      </div>

      <div className="mt-4 border-t border-border pt-4">
        <div className="text-xs font-semibold uppercase tracking-wider text-muted">Items on this docket</div>
        <table className="mt-2 w-full text-sm">
          <thead>
            <tr className="border-b border-border text-left text-[11px] uppercase tracking-wider text-muted">
              <th className="py-2">Item</th>
              <th className="py-2 text-right">Price</th>
              <th className="py-2 text-center">Qty</th>
              <th className="py-2 text-right">Line</th>
              <th className="py-2" />
            </tr>
          </thead>
          <tbody>
            {current.items.length === 0 ? (
              <tr>
                <td colSpan={5} className="py-4 text-center text-xs text-muted">
                  Tap menu items to add them
                </td>
              </tr>
            ) : (
              current.items.map((it) => (
                <tr key={it.id} className="border-b border-border/60">
                  <td className="py-2 text-text">{it.name}</td>
                  <td className="py-2 text-right text-muted">{naira(it.unitKobo)}</td>
                  <td className="py-2">
                    <div className="mx-auto flex w-fit items-center gap-2">
                      <button
                        disabled={current.status !== "open"}
                        onClick={() => setQty(it, -1)}
                        className="h-6 w-6 rounded-[var(--radius-control)] border border-border text-muted hover:bg-surface-2 disabled:opacity-40"
                      >
                        −
                      </button>
                      <span className="w-6 text-center font-medium text-text">{it.qty}</span>
                      <button
                        disabled={current.status !== "open"}
                        onClick={() => setQty(it, 1)}
                        className="h-6 w-6 rounded-[var(--radius-control)] border border-border text-muted hover:bg-surface-2 disabled:opacity-40"
                      >
                        +
                      </button>
                    </div>
                  </td>
                  <td className="py-2 text-right font-medium text-text">{naira(it.lineKobo)}</td>
                  <td className="py-2 text-right">
                    <button
                      disabled={current.status !== "open"}
                      onClick={() => removeItem(it)}
                      className="text-xs text-red-600 hover:underline disabled:opacity-40"
                    >
                      Remove
                    </button>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      <div className="mt-4 grid gap-3 border-t border-border pt-4 sm:grid-cols-2">
        <div className="flex items-end gap-2">
          <Field label="Discount %">
            <Input
              type="number"
              min={0}
              max={100}
              value={discountPct}
              onChange={(e) => setDiscountPct(e.target.value)}
              disabled={current.status !== "open"}
              className="w-24"
            />
          </Field>
          <Button variant="ghost" size="md" disabled={current.status !== "open"} onClick={applyDiscount}>
            Apply
          </Button>
        </div>
        <div className="rounded-[var(--radius-control)] border border-border bg-surface-2 p-3 text-sm">
          <div className="flex justify-between text-muted">
            <span>Subtotal</span>
            <span>{naira(current.subtotalKobo)}</span>
          </div>
          {current.discountPct > 0 ? (
            <div className="flex justify-between text-muted">
              <span>Discount ({current.discountPct}%)</span>
              <span>−{naira(current.discountKobo)}</span>
            </div>
          ) : null}
          <div className="mt-1 flex justify-between border-t border-border pt-1 text-base font-semibold text-text">
            <span>Total</span>
            <span>{naira(current.totalKobo)}</span>
          </div>
          <div className="mt-1 flex justify-between text-xs text-muted">
            <span>Payments</span>
            <span>{naira(current.paidKobo)}</span>
          </div>
          <div className={cn("flex justify-between font-semibold", current.dueKobo > 0 && current.status !== "void" ? "text-red-600" : "text-emerald-700")}>
            <span>{current.status === "void" ? "Voided" : "Due"}</span>
            <span>{current.status === "void" ? "—" : naira(current.dueKobo)}</span>
          </div>
        </div>
      </div>

      {current.payments.length > 0 ? (
        <div className="mt-3 flex flex-wrap gap-2 text-[11px] text-muted">
          {current.payments.map((p) => (
            <span key={p.id} className="rounded-full border border-border bg-surface px-2 py-0.5">
              {naira(p.amountKobo)} · {METHOD_LABEL[p.method] ?? p.method} · {fmtDateTime(p.receivedAt)}
            </span>
          ))}
        </div>
      ) : null}

      <div className="mt-4 flex flex-wrap gap-2 border-t border-border pt-4">
        <Button size="md" disabled={current.status !== "open"} onClick={saveDocket}>
          Save
        </Button>
        <Button variant="ghost" size="md" disabled={current.status !== "open"} onClick={openPayment}>
          Payment
        </Button>
        {current.status === "open" ? (
          <span className="self-center text-[11px] text-muted">
            {current.customerType === "in_house" ? "Saving posts the total to the guest's bill." : "Payments settle the docket; nothing posts to a folio."}
          </span>
        ) : null}
      </div>
    </div>
  ) : (
    <div className="grid h-64 place-items-center rounded-[var(--radius-card)] border border-dashed border-border text-sm text-muted">
      Open a docket on the left, or start a new order
    </div>
  );

  const records = (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end gap-2 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <Field label="From">
          <Input type="date" value={recFrom} onChange={(e) => setRecFrom(e.target.value)} />
        </Field>
        <Field label="To">
          <Input type="date" value={recTo} onChange={(e) => setRecTo(e.target.value)} />
        </Field>
        <Field label="Status">
          <Select value={recStatus} onChange={(e) => setRecStatus(e.target.value)}>
            <option value="">All</option>
            <option value="open">Open</option>
            <option value="paid">Paid</option>
            <option value="void">Void</option>
          </Select>
        </Field>
        <Button variant="ghost" size="md" onClick={() => void loadRecords()}>
          Refresh
        </Button>
        <Button variant="ghost" size="md" onClick={exportCsv}>
          Export CSV
        </Button>
      </div>

      <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div className="text-sm font-semibold text-text">Dockets</div>
        <table className="mt-2 w-full text-sm">
          <thead>
            <tr className="border-b border-border text-left text-[11px] uppercase tracking-wider text-muted">
              <Th className="py-2">Docket</Th>
              <Th className="py-2">When</Th>
              <Th className="py-2">Customer</Th>
              <Th className="py-2 text-right">Items</Th>
              <Th className="py-2 text-right">Total</Th>
              <Th className="py-2 text-right">Paid</Th>
              <Th className="py-2 text-right">Due</Th>
              <Th className="py-2">Status</Th>
            </tr>
          </thead>
          <tbody>
            {recRows.length === 0 ? (
              <tr>
                <td colSpan={8} className="py-6 text-center text-xs text-muted">
                  No dockets in this window
                </td>
              </tr>
            ) : (
              recRows.map((r) => (
                <tr
                  key={r.id}
                  onClick={() => void openDocket(r.id)}
                  className="cursor-pointer border-b border-border/60 hover:bg-surface-2"
                >
                  <Td className="py-2 font-medium text-text">{r.docketNo}</Td>
                  <Td className="py-2 text-muted">{fmtDateTime(r.createdAt)}</Td>
                  <Td className="py-2 text-text">
                    {r.customerType === "in_house" ? `${r.guestName}${r.roomNumber ? ` · ${r.roomNumber}` : ""}` : r.guestName || "Walk-in"}
                  </Td>
                  <Td className="py-2 text-right text-muted">{r.itemCount}</Td>
                  <Td className="py-2 text-right text-text">{naira(r.totalKobo)}</Td>
                  <Td className="py-2 text-right text-muted">{naira(r.paidKobo)}</Td>
                  <Td className={cn("py-2 text-right font-medium", r.dueKobo > 0 && r.status !== "void" ? "text-red-600" : "text-muted")}>
                    {r.status === "void" ? "—" : naira(r.dueKobo)}
                  </Td>
                  <Td className="py-2">{statusChip(r.status)}</Td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <div className="text-sm font-semibold text-text">Payments</div>
        <table className="mt-2 w-full text-sm">
          <thead>
            <tr className="border-b border-border text-left text-[11px] uppercase tracking-wider text-muted">
              <Th className="py-2">When</Th>
              <Th className="py-2">Docket</Th>
              <Th className="py-2">Method</Th>
              <Th className="py-2 text-right">Amount</Th>
              <Th className="py-2">Details</Th>
              <Th className="py-2">Received by</Th>
            </tr>
          </thead>
          <tbody>
            {payRows.length === 0 ? (
              <tr>
                <td colSpan={6} className="py-6 text-center text-xs text-muted">
                  No payments in this window
                </td>
              </tr>
            ) : (
              payRows.map((p) => (
                <tr key={p.id} className="border-b border-border/60">
                  <Td className="py-2 text-muted">{fmtDateTime(p.receivedAt)}</Td>
                  <Td className="py-2 font-medium text-text">{p.docketNo}</Td>
                  <Td className="py-2 text-text">{METHOD_LABEL[p.method] ?? p.method}</Td>
                  <Td className="py-2 text-right font-medium text-text">{naira(p.amountKobo)}</Td>
                  <Td className="py-2 text-muted">{p.details}</Td>
                  <Td className="py-2 text-muted">{p.receivedBy}</Td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex gap-1 rounded-[var(--radius-control)] border border-border p-0.5">
          {(["order", "records"] as const).map((t) => (
            <button
              key={t}
              onClick={() => setTab(t)}
              className={cn(
                "rounded-[var(--radius-control)] px-3 py-1.5 text-xs font-medium capitalize",
                tab === t ? "bg-brand text-brand-ink" : "text-muted hover:bg-surface-2",
              )}
            >
              {t}
            </button>
          ))}
        </div>
        {outlets.length > 1 ? (
          <div className="flex gap-1 rounded-[var(--radius-control)] border border-border p-0.5">
            {outlets.map((dv) => (
              <button
                key={dv}
                onClick={() => setDivision(dv)}
                className={cn(
                  "rounded-[var(--radius-control)] px-3 py-1.5 text-xs font-medium capitalize",
                  division === dv ? "bg-brand text-brand-ink" : "text-muted hover:bg-surface-2",
                )}
              >
                {dv}
              </button>
            ))}
          </div>
        ) : (
          // A single-outlet role (waiter, bartender, laundry attendant) has
          // nothing to switch: their outlet shows as a fixed label.
          <div className="rounded-[var(--radius-control)] border border-border px-3 py-1.5 text-xs font-medium capitalize text-muted">
            {outlets[0]}
          </div>
        )}
      </div>

      {error ? (
        <div className="rounded-[var(--radius-card)] border border-red-300 bg-red-50 p-3 text-sm text-red-700">{error}</div>
      ) : null}
      {flash ? (
        <div className="rounded-[var(--radius-card)] border border-emerald-300 bg-emerald-50 p-3 text-sm text-emerald-800">{flash}</div>
      ) : null}
      {loading ? <p className="text-sm text-muted">Loading…</p> : null}

      {tab === "order" ? (
        <div className="grid gap-4 xl:grid-cols-[340px,1fr]">
          <div className="space-y-3">
            {newOrderCard}
            {docketListCard}
          </div>
          {editor}
        </div>
      ) : (
        records
      )}

      <Drawer open={payOpen} onOpenChange={setPayOpen} title="Take payment" subtitle={current ? `${current.docketNo} · due ${naira(current.dueKobo)}` : ""}>
        <div className="space-y-3">
          <Field label="Method" required>
            <Select value={payMethod} onChange={(e) => setPayMethod(e.target.value)}>
              <option value="cash">Cash</option>
              <option value="pos">Point of Sale</option>
              <option value="transfer">Transfer</option>
            </Select>
          </Field>
          <Field label="Amount received (₦)" required>
            <Input type="number" step="0.01" min={0} value={payAmount} onChange={(e) => setPayAmount(e.target.value)} />
          </Field>
          <Field label="Details (optional)">
            <Input value={payDetails} onChange={(e) => setPayDetails(e.target.value)} placeholder="e.g. POS terminal ref" />
          </Field>
          {payError ? <p className="text-xs text-red-600">{payError}</p> : null}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" size="md" onClick={() => setPayOpen(false)}>
              Cancel
            </Button>
            <Button size="md" onClick={() => void submitPayment()}>
              Record payment
            </Button>
          </div>
        </div>
      </Drawer>

      <Drawer open={voidOpen} onOpenChange={setVoidOpen} title="Void docket" subtitle={current ? `${current.docketNo} · ${naira(current.totalKobo)}` : ""}>
        <div className="space-y-3">
          <p className="text-sm text-muted">
            Voiding reverses any charge already posted to the guest's bill and closes the docket. Payments already taken stay in the ledger.
          </p>
          <Field label="Reason">
            <Input value={voidReason} onChange={(e) => setVoidReason(e.target.value)} placeholder="Why this docket is being voided" />
          </Field>
          {voidError ? <p className="text-xs text-red-600">{voidError}</p> : null}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" size="md" onClick={() => setVoidOpen(false)}>
              Cancel
            </Button>
            <Button variant="danger" size="md" onClick={() => void submitVoid()}>
              Void docket
            </Button>
          </div>
        </div>
      </Drawer>

      {print ? (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-black/40">
          <div className="no-print mx-auto flex max-w-[1000px] items-center justify-end gap-2 py-3">
            <Button variant="ghost-dark" size="md" onClick={() => setPrint(null)}>
              Close
            </Button>
            <Button size="md" onClick={() => window.print()}>
              Print
            </Button>
          </div>
          <div className="print-sheet mx-auto mb-10 max-w-[1000px] bg-white p-10 text-[#111111]">
            <Letterhead
              profile={lh}
              shape={print.kind === "receipt" ? "receipt" : "full"}
              documentTitle={print.kind === "receipt" ? "Sales Receipt" : "Invoice"}
              meta={[
                { label: print.kind === "receipt" ? "Receipt No" : "Invoice No", value: print.d.receiptNo },
                { label: "Docket", value: print.d.docketNo },
                { label: "Date", value: fmtDateTime(print.d.createdAt) },
              ]}
            />
            <div className="mt-5 flex flex-wrap gap-8 text-sm">
              <div>
                <div className="text-[11px] uppercase tracking-wider text-[#666666]">{print.d.customerType === "in_house" ? "Guest" : "Customer"}</div>
                <div className="font-medium">
                  {print.d.customerType === "in_house"
                    ? `${print.d.guestName}${print.d.roomNumber ? ` · Room ${print.d.roomNumber}` : ""}`
                    : print.d.guestName || "Walk-in"}
                </div>
                {print.d.bookingCode ? <div className="text-xs text-[#666666]">Booking {print.d.bookingCode}</div> : null}
              </div>
              <div>
                <div className="text-[11px] uppercase tracking-wider text-[#666666]">Served by</div>
                <div className="font-medium">{print.d.createdBy}</div>
              </div>
              <div>
                <div className="text-[11px] uppercase tracking-wider text-[#666666]">Division</div>
                <div className="font-medium capitalize">{print.d.division}</div>
              </div>
            </div>
            <table className="mt-6 w-full text-sm">
              <thead>
                <tr className="border-b border-[#DDDDDD] text-left text-[11px] uppercase tracking-wider text-[#666666]">
                  <th className="py-2">S/N</th>
                  <th className="py-2">Item</th>
                  <th className="py-2 text-right">Price</th>
                  <th className="py-2 text-center">Qty</th>
                  <th className="py-2 text-right">Amount</th>
                </tr>
              </thead>
              <tbody>
                {print.d.items.map((it, i) => (
                  <tr key={it.id} className="border-b border-[#EEEEEE]">
                    <td className="py-2 text-[#444444]">{i + 1}</td>
                    <td className="py-2 text-[#111111]">{it.name}</td>
                    <td className="py-2 text-right text-[#444444]">{naira(it.unitKobo)}</td>
                    <td className="py-2 text-center text-[#444444]">{it.qty}</td>
                    <td className="py-2 text-right text-[#111111]">{naira(it.lineKobo)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <div className="mt-4 ml-auto w-64 text-sm">
              <div className="flex justify-between text-[#444444]">
                <span>Subtotal</span>
                <span>{naira(print.d.subtotalKobo)}</span>
              </div>
              {print.d.discountPct > 0 ? (
                <div className="flex justify-between text-[#444444]">
                  <span>Discount ({print.d.discountPct}%)</span>
                  <span>−{naira(print.d.discountKobo)}</span>
                </div>
              ) : null}
              <div className="flex justify-between border-t border-[#DDDDDD] pt-1 text-base font-semibold text-[#111111]">
                <span>Total</span>
                <span>{naira(print.d.totalKobo)}</span>
              </div>
              {print.d.payments.map((p) => (
                <div key={p.id} className="flex justify-between text-[#444444]">
                  <span>Paid ({METHOD_LABEL[p.method] ?? p.method})</span>
                  <span>{naira(p.amountKobo)}</span>
                </div>
              ))}
              <div className="flex justify-between border-t border-[#DDDDDD] pt-1 font-semibold text-[#111111]">
                <span>{print.d.status === "void" ? "Voided" : "Balance due"}</span>
                <span>{print.d.status === "void" ? "—" : naira(print.d.dueKobo)}</span>
              </div>
            </div>
            <div className="mt-8 flex items-end justify-between">
              <p className="text-xs text-[#666666]">Thank you for your patronage.</p>
              <div className="text-center text-xs text-[#666666]">
                <div className="mb-1 h-10 w-40 border-b border-[#999999]" />
                Authorised signature
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
