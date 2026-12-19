import { useEffect, useMemo, useRef, useState } from "react";
import {
  bookingsList, bookingCreate, bookingGet, bookingCheckIn, bookingCheckOut, bookingCancel, bookingNoShow, bookingExtend, bookingMove, bookingLineDiscount,
  bookingChangeRoom,
  paymentRecord, roomsBoard, guestsList, roomSetState, chargeAdd, chargeDelete, guestMatch, guestUpdate, sessionUser,
  bookingGuestLink, bookingGuestUnlink, guestAdd,
  menuItemsList, menuItemAdd, orgList
} from "../api";
import { BillSheet, FolioSheet, InvoiceSheet, ProformaSheet, ReceiptSheet, emptyProfile, type PrintDoc } from "../components/PrintDocs";
import { SendMailDialog } from "../components/MailDocs";
import ConfirmDeleteDialog from "../components/ConfirmDeleteDialog";
import { flexRender, getCoreRowModel, getFilteredRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { DataTable, Td, Th } from "../components/ui/table";
import { Drawer } from "../components/ui/dialog";
import { StateAutocomplete } from "../components/StateAutocomplete";
import { Field, Input, Select } from "../components/ui/input";
import { fmtDateTime, naira, todayStr,
  tomorrowStr, addDays, toKobo, cn } from "../lib/utils";
import Letterhead from "../components/Letterhead";

// Correction list #5 item 3 (Benedict, Dec 17 2026): the words the status
// history reads in, one per status the backend records.
const STATUS_HISTORY_LABEL: Record<string, string> = {
  reserved: "Booked",
  checked_in: "Checked in",
  cancelled: "Cancelled",
  no_show: "Did not turn up",
  checked_out: "Checked out",
};
import type { BillLine, BookingCharge, BookingDetail, BookingDetailKeycard, BookingDetailPayment, BookingDetailRoom, BookingRow, Guest, Ok, Profile, RoomBoardRow } from "../lib/types";

type MenuItem = { id: string; name: string; category: string; priceKobo: number };

export type NewBookingPrefill =
  | { roomId: string; checkIn: string; checkOut: string; source?: "walk_in" | "reservation" }
  | { openBookingId: string; nav?: "bookings" | "reservations" };

const STATUS_LABEL: Record<string, string> = {
  reserved: "Reserved", checked_in: "Checked in", checked_out: "Checked out", cancelled: "Cancelled"
};

const fmtStamp = (iso?: string | null) => {
  if (!iso) return "-";
  const d = new Date(iso.includes("T") ? iso : iso.replace(" ", "T") + "Z");
  if (isNaN(d.getTime())) return iso;
  return fmtDateTime(d.toISOString());
};

export default function Bookings({ prefill, onPrefillDone, rackRefresh, profile }: {
  prefill?: NewBookingPrefill | null; onPrefillDone?: () => void; rackRefresh?: () => void; profile: Profile | null;
}) {
  const [rows, setRows] = useState<BookingRow[]>([]);
  const [status, setStatus] = useState("");
  const [search, setSearch] = useState("");
  const [sorting, setSorting] = useState<SortingState>([]);
  const [detail, setDetail] = useState<BookingDetail | null>(null);
  const devDoc = (typeof window !== "undefined" && (window as unknown as { __DEV_SHOT__?: { doc?: string } }).__DEV_SHOT__?.doc || null) as PrintDoc | null;
  const [showNew, setShowNew] = useState(false);
  const [prefillState, setPrefillState] = useState<NewBookingPrefill | null>(null);
  const [error, setError] = useState("");
  const [showReport, setShowReport] = useState(false);
  const showReportScope = status === "checked_in" ? "In-house stays" : status === "checked_out" ? "Departed stays" : "All in-house and departed stays";

  const load = async () => setRows((await bookingsList(status, "")) as BookingRow[]);
  useEffect(() => { load(); }, [status]);

  useEffect(() => {
    if (!prefill) return;
    if ("openBookingId" in prefill) {
      setDetail(null);
      bookingGet(prefill.openBookingId).then(d => setDetail(d as BookingDetail)).catch(() => {});
    } else if ("roomId" in prefill) {
      setPrefillState(prefill);
      setShowNew(true);
    }
    onPrefillDone?.();
  }, [prefill]);

  const open = async (id: string) => {
    setError("");
    try { setDetail((await bookingGet(id)) as BookingDetail); }
    catch (e) { setError(String(e)); }
  };

  const act = async (fn: () => Promise<unknown>, id: string) => {
    setError("");
    try {
      await fn();
      await open(id);
      await load();
      rackRefresh?.();
    } catch (e) { setError(String(e)); }
  };

  // Reservations have their own tab; this list is strictly the stays the
  // desk works: in-house and departed (cancelled stays stay under All for
  // the record).
  const filtered = useMemo(
    () => rows
      .filter(r => r.status !== "reserved")
      .filter(r => !search || [r.code, r.guestName].join(" ").toLowerCase().includes(search.toLowerCase())),
    [rows, search]
  );

  const columns = useMemo<ColumnDef<BookingRow>[]>(() => [
    { id: "sn", header: "S/N", cell: (i) => i.row.index + 1 },
    { accessorKey: "code", header: "Code" },
    { accessorKey: "guestName", header: "Guest" },
    { accessorKey: "source", header: "Source", cell: i => (i.getValue() === "walk_in" ? "Walk-in" : "Reservation") },
    { accessorKey: "checkIn", header: "Check in" },
    { accessorKey: "checkOut", header: "Check out" },
    { accessorKey: "nights", header: "Nights" },
    { accessorKey: "roomCount", header: "Rooms" },
    { accessorKey: "status", header: "Status", cell: i => <Badge tone={i.getValue() as string}>{STATUS_LABEL[i.getValue() as string]}</Badge> }
  ], []);

  const table = useReactTable({
    data: filtered, columns, state: { sorting }, onSortingChange: setSorting,
    getCoreRowModel: getCoreRowModel(), getSortedRowModel: getSortedRowModel(), getFilteredRowModel: getFilteredRowModel()
  });

  return (
    <div>
      <div className="mb-3 flex flex-wrap items-center gap-3">
        <div className="flex rounded-[var(--radius-control)] border border-border bg-surface p-0.5">
          {[["", "All"], ["checked_in", "In house"], ["checked_out", "Departed"]].map(([v, l]) => (
            <button key={v} onClick={() => setStatus(v)}
              className={cn("rounded-[var(--radius-control)] px-3 py-1.5 text-xs font-medium", status === v ? "bg-brand text-brand-ink" : "text-muted hover:bg-brand-soft")}>
              {l}
            </button>
          ))}
        </div>
        <Input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search code or guest" className="max-w-xs" />
        <Button variant="ghost" onClick={() => setShowReport(true)} disabled={filtered.length === 0}>Report</Button>
        <Button className="ml-auto" onClick={() => { setPrefillState(null); setShowNew(true); }}>New booking</Button>
      </div>

      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      <DataTable>
        <thead>
          {table.getHeaderGroups().map(hg => (
            <tr key={hg.id}>
              {hg.headers.map(h => (
                <Th key={h.id} className="cursor-pointer select-none" onClick={h.column.getToggleSortingHandler()}>
                  {String(h.column.columnDef.header)}
                  {{ asc: " ↑", desc: " ↓" }[h.column.getIsSorted() as string] ?? ""}
                </Th>
              ))}
            </tr>
          ))}
        </thead>
        <tbody>
          {table.getRowModel().rows.map(row => (
            <tr key={row.id} className="cursor-pointer hover:bg-brand-soft" onClick={() => open(row.original.id)}>
              {row.getVisibleCells().map(cell => (
                <Td key={cell.id} className="tnum">{flexRender(cell.column.columnDef.cell, cell.getContext())}</Td>
              ))}
            </tr>
          ))}
          {table.getRowModel().rows.length === 0 && (
            <tr><td colSpan={9} className="px-4 py-10 text-center text-sm text-muted">No in-house or departed stays here. Reservations wait in their own tab until check-in.</td></tr>
          )}
        </tbody>
      </DataTable>

      {showNew && (
        <NewBooking
          prefill={prefillState}
          onClose={() => { setShowNew(false); setPrefillState(null); }}
          onSaved={async (id: string) => { setShowNew(false); setPrefillState(null); await load(); await open(id); rackRefresh?.(); }}
        />
      )}

      {detail && (
        <BookingDetail
          detail={detail}
          initialDoc={devDoc}
          profile={profile}
          error={error}
          onClose={() => setDetail(null)}
          refresh={async () => {
            await open(detail.id);
            await load();
            rackRefresh?.();
          }}
        />
      )}

      {showReport && (
        <div className="fixed inset-0 z-50 overflow-y-auto bg-surface-2/85 p-4 backdrop-blur-sm">
          <div className="no-print mx-auto flex max-w-[820px] items-center justify-end gap-2 py-3">
            <Button onClick={() => window.print()}>Print</Button>
            <Button variant="ghost" onClick={() => setShowReport(false)}>Close</Button>
          </div>
          <div className="print-sheet mx-auto mb-10 max-w-[820px] bg-white p-10 text-[#111111] shadow-lg">
            <Letterhead
              profile={profile ?? emptyProfile}
              documentTitle="Bookings Report"
              meta={[
                { label: "Generated on", value: new Date().toLocaleString("en-GB", { timeZone: "Africa/Lagos" }) + " WAT" },
                { label: "Scope", value: showReportScope }
              ]}
            />
            <table className="mt-5 w-full text-sm">
              <thead>
                <tr className="border-b border-[#CCCCCC] text-left text-[11px] uppercase tracking-wider text-[#666666]">
                  <th className="py-2 font-semibold">Code</th>
                  <th className="font-semibold">Guest</th>
                  <th className="font-semibold">Type</th>
                  <th className="font-semibold">Check in</th>
                  <th className="font-semibold">Check out</th>
                  <th className="text-right font-semibold">Nights</th>
                  <th className="text-right font-semibold">Rooms</th>
                  <th className="font-semibold">Status</th>
                </tr>
              </thead>
              <tbody>
                {filtered.map(r => (
                  <tr key={r.id} className="border-b border-[#EEEEEE]">
                    <td className="py-2">{r.code}</td>
                    <td>{r.guestName}</td>
                    <td>{r.source === "walk_in" ? "Walk-in" : "Reservation"}</td>
                    <td className="tnum">{r.checkIn}</td>
                    <td className="tnum">{r.checkOut}</td>
                    <td className="tnum text-right">{r.nights}</td>
                    <td className="tnum text-right">{r.roomCount}</td>
                    <td>{STATUS_LABEL[r.status] ?? r.status}</td>
                  </tr>
                ))}
                {filtered.length === 0 && (
                  <tr><td colSpan={8} className="py-6 text-center text-[#666666]">No stays in this view.</td></tr>
                )}
              </tbody>
            </table>
            <div className="mt-4 grid grid-cols-3 gap-4 text-xs text-[#444444]">
              <div>In house: <span className="tnum font-semibold">{filtered.filter(r => r.status === "checked_in").length}</span></div>
              <div>Departed: <span className="tnum font-semibold">{filtered.filter(r => r.status === "checked_out").length}</span></div>
              <div>Cancelled: <span className="tnum font-semibold">{filtered.filter(r => r.status === "cancelled").length}</span></div>
            </div>
            <p className="mt-6 text-[10px] text-[#666666]">Extracted from the Bookings register for security and audit purposes. This report reflects the register exactly as filtered on screen at the time it was generated.</p>
          </div>
        </div>
      )}
    </div>
  );
}

export function BookingDetail({ detail, profile, error, onClose, refresh, initialDoc = null }: {
  detail: BookingDetail; profile: Profile | null; error: string; onClose: () => void;
  refresh: () => Promise<void>; initialDoc?: PrintDoc | null;
}) {
  const b = detail;
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState("");
  const [extendOpen, setExtendOpen] = useState(false);
  const [newCheckOut, setNewCheckOut] = useState(b.checkOut);
  const [payOpen, setPayOpen] = useState(false);
  const [payAmount, setPayAmount] = useState("");
  const [payMethod, setPayMethod] = useState("cash");
  const [payCategory, setPayCategory] = useState("deposit");
  const [payDetails, setPayDetails] = useState("");
  const [payConfirm, setPayConfirm] = useState(false);
  // The document pane: folio, invoice or receipt rendered BESIDE the card,
  // never instead of it. The card stays open on the right the whole time.
  const [docView, setDocView] = useState<PrintDoc | null>(null);
  // Mail (correction list #6 items 2, 3): the open document travels by email
  // and the desk mails the booking's confirmation on demand.
  const [mailOpen, setMailOpen] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [chargeOpen, setChargeOpen] = useState(false);
  const [chgCategory, setChgCategory] = useState("restaurant");
  const [chgAmount, setChgAmount] = useState("");
  const [chgDescription, setChgDescription] = useState("");
  // Menu items power the Add-charge picker: pick an item, the price fills in.
  const [menuItems, setMenuItems] = useState<MenuItem[]>([]);
  const [chgItemId, setChgItemId] = useState("");
  const [newItemOpen, setNewItemOpen] = useState(false);
  const [newItemName, setNewItemName] = useState("");
  const [newItemPrice, setNewItemPrice] = useState("");
  useEffect(() => {
    if (!chargeOpen) return;
    menuItemsList().then((l) => setMenuItems(l as MenuItem[])).catch(() => {});
  }, [chargeOpen]);
  // The guest's details stay editable straight from the card: everything
  // collected at check-in (and on a reservation) can be corrected without
  // opening the guest book.
  const [guestEdit, setGuestEdit] = useState(false);
  const [guestForm, setGuestForm] = useState<Record<string, string>>({});
  // Item 8: the party on the stay. Link an existing guest record (or create
  // one straight from here) onto the booking; the guest chart carries the
  // party with the stay.
  const [partyOpen, setPartyOpen] = useState(false);
  const [partySearch, setPartySearch] = useState("");
  const [partyResults, setPartyResults] = useState<Array<{ id: string; fullName: string; phone: string }>>([]);
  const [newPartyOpen, setNewPartyOpen] = useState(false);
  const [partyForm, setPartyForm] = useState({ fullName: "", phone: "", idType: "", idNumber: "", relationship: "" });
  // Room change: the desk moves the guest to another room, subject to
  // availability; the rate re-snapshots on the server from the new room's
  // own type.
  const [roomChange, setRoomChange] = useState<string | null>(null);
  const [newRoomId, setNewRoomId] = useState("");
  const [board, setBoard] = useState<RoomBoardRow[]>([]);
  const [roomConfirm, setRoomConfirm] = useState(false);
  // Moving a reservation's dates (an in-house stay extends instead).
  const [moveOpen, setMoveOpen] = useState(false);
  const [newCheckIn, setNewCheckIn] = useState(b.checkIn);
  // Cancelling a reservation asks once, Yes or No, before the ledger moves.
  const [cancelConfirm, setCancelConfirm] = useState(false);
  const [noShowConfirm, setNoShowConfirm] = useState(false);
  // A receipt for ONE payment (from the payments table) vs the stay-wide receipt.
  const [receiptPaymentId, setReceiptPaymentId] = useState<string | null>(null);
  // The full-screen side panel: a document, the charges form or the payment
  // form takes the space beside the card, one at a time.
  const panel: "doc" | "charges" | "payment" | null = docView ? "doc" : chargeOpen ? "charges" : payOpen ? "payment" : null;

  const prevIdRef = useRef("");
  useEffect(() => {
    setNewCheckOut(b.checkOut); setExtendOpen(false); setPayOpen(false); setLocalError(""); setGuestEdit(false); setRoomChange(null); setRoomConfirm(false); setMoveOpen(false); setCancelConfirm(false); setReceiptPaymentId(null); setDocView(null); setChargeOpen(false); setPayOpen(false); setPartyOpen(false); setNewPartyOpen(false); setMailOpen(false); setConfirmOpen(false);
    if (prevIdRef.current !== b.id) setDocView(initialDoc);
    prevIdRef.current = b.id;
  }, [b.id, b.checkOut]);

  const [discEdits, setDiscEdits] = useState<Record<string, string>>({}); // per bill line, naira
  const act = async (fn: () => Promise<unknown>) => {
    setLocalError(""); setBusy(true);
    try { await fn(); await refresh(); } catch (e) { setLocalError(String(e)); } finally { setBusy(false); }
  };

  const payments: BookingDetailPayment[] = b.payments ?? [];
  const deposits = payments.filter(x => x.category === "deposit").reduce((s, x) => s + x.amountKobo, 0);
  const payouts = payments.filter(x => x.category === "payout").reduce((s, x) => s + x.amountKobo, 0);
  const trc = b.bill?.trc ?? 0;
  const otherTotal = b.bill?.otherTotal ?? 0;
  const totalBills = b.bill?.totalBills ?? trc;
  const balance = totalBills - deposits + payouts;
  const charges: BookingCharge[] = b.charges ?? [];

  const addCharge = async () => {
    if (!(parseFloat(chgAmount) > 0)) { setLocalError("Enter the charge amount."); return; }
    setLocalError("");
    setBusy(true);
    try {
      await chargeAdd({
        bookingId: b.id, category: chgCategory, description: chgDescription,
        amountKobo: toKobo(chgAmount), recordedBy: sessionUser() || "Reception"
      });
      setChargeOpen(false); setChgAmount(""); setChgDescription(""); setChgItemId(""); setNewItemOpen(false);
      await refresh();
    } catch (e) { setLocalError(String(e)); } finally { setBusy(false); }
  };

  const chargeItems = menuItems.filter((i) => i.category === chgCategory);
  const pickItem = (id: string) => {
    setChgItemId(id);
    const it = menuItems.find((i) => i.id === id);
    if (it) { setChgAmount(String(it.priceKobo / 100)); setChgDescription(it.name); }
  };
  const saveMenuItem = async () => {
    if (!newItemName.trim()) { setLocalError("Give the item a name."); return; }
    if (!(parseFloat(newItemPrice) > 0)) { setLocalError("Enter the item's price."); return; }
    setLocalError("");
    setBusy(true);
    try {
      const saved = (await menuItemAdd({ name: newItemName.trim(), category: chgCategory, priceKobo: toKobo(newItemPrice) })) as MenuItem;
      const list = (await menuItemsList()) as MenuItem[];
      setMenuItems(list);
      setNewItemOpen(false); setNewItemName(""); setNewItemPrice("");
      setChgItemId(saved.id);
      setChgAmount(String(saved.priceKobo / 100));
      setChgDescription(saved.name);
    } catch (e) { setLocalError(String(e)); } finally { setBusy(false); }
  };

  const recordPayment = async () => {
    if (!(parseFloat(payAmount) > 0)) { setLocalError("Enter the amount being paid."); return; }
    await act(() => paymentRecord({
      bookingId: b.id, category: payCategory, method: payMethod,
      amountKobo: toKobo(payAmount), details: payDetails,
      paidAt: new Date().toISOString(), recordedBy: sessionUser() || "Reception"
    }));
    setPayOpen(false); setPayAmount(""); setPayDetails("");
  };

  const openRoomChange = async (bookingRoomId: string) => {
    setRoomChange(bookingRoomId);
    setNewRoomId("");
    try { setBoard((await roomsBoard()) as RoomBoardRow[]); } catch (e) { setLocalError(String(e)); }
  };
  const availableRooms = board.filter(r => r.status === "available");
  const changingRow = (b.rooms ?? []).find(r => r.bookingRoomId === roomChange);
  const targetRoom = board.find(r => r.id === newRoomId);

  const startGuestEdit = () => {
    setGuestForm({
      fullName: b.guestName ?? "", phone: b.guestPhone ?? "", email: b.guestEmail ?? "",
      address: b.guestAddress ?? "", idType: b.guestIdType ?? "", idNumber: b.guestIdNumber ?? "",
      gender: b.guestGender ?? "", state: b.guestState ?? "", country: b.guestCountry ?? ""
    });
    setGuestEdit(true);
  };
  const searchParty = () => {
    guestsList(partySearch)
      .then((l) => setPartyResults((l as Array<{ id: string; fullName: string; phone: string }>).filter((g) => g.id !== b.guestId)))
      .catch(() => setPartyResults([]));
  };
  const linkGuest = async (guestId: string) => {
    await act(async () => { await bookingGuestLink(b.id, guestId, partyForm.relationship); });
    setPartyOpen(false); setNewPartyOpen(false);
    setPartyForm({ fullName: "", phone: "", idType: "", idNumber: "", relationship: "" });
  };
  const createAndLink = async () => {
    if (!partyForm.fullName.trim()) { setLocalError("The companion's name is required."); return; }
    await act(async () => {
      const g = (await guestAdd({ fullName: partyForm.fullName, phone: partyForm.phone, idType: partyForm.idType, idNumber: partyForm.idNumber })) as Record<string, unknown>;
      await bookingGuestLink(b.id, String(g.id), partyForm.relationship);
    });
    setPartyOpen(false); setNewPartyOpen(false);
    setPartyForm({ fullName: "", phone: "", idType: "", idNumber: "", relationship: "" });
  };
  const unlinkGuest = async (guestId: string) => {
    await act(async () => { await bookingGuestUnlink(b.id, guestId); });
  };

  // Benedict, Dec 19 2026: a Remove on a posted charge or a linked guest confirms first.
  const [confirmDel, setConfirmDel] = useState<null | { kind: "charge"; id: string; label: string } | { kind: "guest"; id: string; label: string }>(null);

  const saveGuest = async () => {
    if (!guestForm.fullName.trim()) { setLocalError("The guest's name is required."); return; }
    if (!guestForm.phone.trim()) { setLocalError("The guest's phone number is required."); return; }
    if (!guestForm.address.trim()) { setLocalError("The guest's address is required."); return; }
    await act(() => guestUpdate({ id: b.guestId, ...guestForm }));
    setGuestEdit(false);
  };

  return (
    <Drawer open width={panel ? "max-w-6xl" : "max-w-xl"} onOpenChange={o => !o && onClose()} title={<>{b.code} · {b.guestName}</>}
      subtitle={<>{STATUS_LABEL[b.status]} · {b.checkIn} to {b.checkOut} · {b.nights} night(s) · {b.guestPhone || "no phone"}</>}>

      {/* Two panes when a document is open: the folio, invoice or receipt
          takes the space to the LEFT of the card and the card stays open on
          the right. Nothing is ever replaced by the document. */}
      <div className={cn("gap-5", panel ? "fixed inset-0 z-[70] grid h-screen grid-cols-[minmax(0,1fr)_minmax(0,36rem)] overflow-hidden bg-surface" : "grid gap-5")}>
        {chargeOpen && (
          <div className="flex min-w-0 flex-col overflow-hidden bg-surface">
            <div className="no-print flex items-center justify-between gap-2 border-b border-border px-4 py-2">
              <span className="text-sm font-semibold text-text">Add other charges · {b.code}</span>
              <div className="flex items-center gap-2">
                <Button size="sm" onClick={addCharge} disabled={busy}>{busy ? "Posting…" : "Post charge"}</Button>
                <Button size="sm" variant="ghost" onClick={() => setChargeOpen(false)}>Close</Button>
              </div>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto p-6">
              <div className="mx-auto grid max-w-2xl grid-cols-2 gap-3">
                <Field label="Category" required>
                  <Select value={chgCategory} onChange={(e) => { setChgCategory(e.target.value); setChgItemId(""); }}>
                    <option value="restaurant">Restaurant</option>
                    <option value="bar">Bar</option>
                    <option value="laundry">Laundry</option>
                    <option value="other">Other</option>
                  </Select>
                </Field>
                {chgCategory !== "other" && (
                  <div className="col-span-2">
                    <Field label="Item" hint="Pick the item and its price fills in. Add your restaurant or bar items once here; every charge after is a pick.">
                      <Select value={chgItemId} onChange={(e) => pickItem(e.target.value)}>
                        <option value="">{chargeItems.length ? "Pick an item…" : "No items yet — add one below, or type the amount"}</option>
                        {chargeItems.map((it) => (
                          <option key={it.id} value={it.id}>{it.name} · ₦{(it.priceKobo / 100).toLocaleString()}</option>
                        ))}
                      </Select>
                    </Field>
                    <Button variant="ghost" size="sm" className="mt-2" onClick={() => setNewItemOpen((o) => !o)}>+ New item</Button>
                    {newItemOpen && (
                      <div className="mt-2 flex flex-wrap gap-2">
                        <Input value={newItemName} onChange={(e) => setNewItemName(e.target.value)} placeholder="Item name (e.g. Jollof rice)" className="max-w-60" />
                        <Input type="number" value={newItemPrice} onChange={(e) => setNewItemPrice(e.target.value)} placeholder="Price (₦)" className="max-w-40" />
                        <Button size="sm" disabled={busy} onClick={saveMenuItem}>{busy ? "Saving…" : "Save item"}</Button>
                      </div>
                    )}
                  </div>
                )}
                <Field label="Amount (₦)" required>
                  <Input type="number" value={chgAmount} onChange={e => setChgAmount(e.target.value)} placeholder="0.00" />
                </Field>
                <div className="col-span-2">
                  <Field label="Description">
                    <Input value={chgDescription} onChange={e => setChgDescription(e.target.value)} placeholder="e.g. 2 bottles of juice, 3 shirts washed" />
                  </Field>
                </div>
              </div>
              <p className="mx-auto mt-4 max-w-2xl text-xs text-muted">The charge posts to this stay's bill at once and shows in the charges table, on the guest bill and on the folio.</p>
            </div>
          </div>
        )}
        {payOpen && (
          <div className="flex min-w-0 flex-col overflow-hidden bg-surface">
            <div className="no-print flex items-center justify-between gap-2 border-b border-border px-4 py-2">
              <span className="text-sm font-semibold text-text">Record payment · {b.code}</span>
              <div className="flex items-center gap-2">
                <Button size="sm" disabled={busy} onClick={() => {
                  if (!(parseFloat(payAmount) > 0)) { setLocalError("Enter the amount being paid."); return; }
                  setPayConfirm(true);
                }}>{busy ? "Saving…" : "Save payment"}</Button>
                <Button size="sm" variant="ghost" onClick={() => setPayOpen(false)}>Close</Button>
              </div>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto p-6">
              <div className="mx-auto grid max-w-2xl grid-cols-2 gap-3">
                <Field label="Amount (₦)" required>
                  <Input type="number" value={payAmount} onChange={e => setPayAmount(e.target.value)} placeholder="0.00" />
                </Field>
                <Field label="Category" required>
                  <Select value={payCategory} onChange={e => setPayCategory(e.target.value)}>
                    <option value="deposit">Deposit</option>
                    <option value="payout">Payout (refund to guest)</option>
                  </Select>
                </Field>
                <Field label="Method" required>
                  <Select value={payMethod} onChange={e => setPayMethod(e.target.value)}>
                    <option value="cash">Cash</option>
                    <option value="pos">Point of Sale</option>
                    <option value="transfer">Transfer</option>
                  </Select>
                </Field>
                <Field label="Details (optional)">
                  <Input value={payDetails} onChange={e => setPayDetails(e.target.value)} placeholder="Reference, teller number…" />
                </Field>
              </div>
              <p className="mx-auto mt-4 max-w-2xl text-xs text-muted">Saving asks for one Yes before the payment posts; the record carries the signed-in user's name and shows on the folio and receipts.</p>
            </div>
          </div>
        )}
        {docView && (
          <div className="flex min-w-0 flex-col overflow-hidden bg-surface">
            <div className="no-print flex items-center justify-between gap-2 border-b border-border px-4 py-2">
              <span className="text-sm font-semibold text-text">
                {docView === "folio" ? "Guest folio" : docView === "invoice" ? "Guest invoice" : docView === "bill" ? "Guest bill" : docView === "proforma" ? "Proforma invoice" : receiptPaymentId ? "Payment receipt" : "Guest receipt"} · {b.code}
              </span>
              <div className="flex items-center gap-2">
                <Button size="sm" onClick={() => window.print()}>Print</Button>
                <Button size="sm" variant="ghost" onClick={() => setMailOpen(true)}>Mail</Button>
                <Button size="sm" variant="ghost" onClick={() => setDocView(null)}>Close document</Button>
              </div>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto bg-brand-hover/10 p-4">
              {docView === "folio" && <FolioSheet detail={b} profile={profile} />}
              {docView === "invoice" && <InvoiceSheet detail={b} profile={profile} />}
              {docView === "bill" && <BillSheet detail={b} profile={profile} />}
              {docView === "receipt" && <ReceiptSheet detail={b} profile={profile} paymentId={receiptPaymentId} />}
              {docView === "proforma" && <ProformaSheet detail={b} profile={profile} />}
            </div>
          </div>
        )}
        <div className={cn("min-w-0", panel && "relative flex min-h-0 flex-col border-l border-border bg-surface")}>
        {panel && (
          <button type="button" aria-label="Close" title="Close" onClick={onClose} className="absolute right-4 top-4 z-10 rounded-[var(--radius-control)] border border-border bg-surface p-2 text-muted hover:bg-surface-2 hover:text-text">
            <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M18 6 6 18" /><path d="m6 6 12 12" /></svg>
          </button>
        )}
        <div className={cn(panel && "min-h-0 flex-1 overflow-y-auto px-6 py-5")}>
        {(error || localError) && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error || localError}</p>}
        {/* Correction list #10 item 3 (Benedict, Dec 18 2026): the guest
            card carries the stay's dates as labeled fields, not only the
            small line in the drawer's header. */}
        <div data-card-stay className="mb-4 grid grid-cols-3 gap-3 rounded-[var(--radius-card)] border border-border bg-surface-2 px-3 py-2.5">
          <div>
            <div className="text-[10px] font-semibold uppercase tracking-wider text-muted">Check-in</div>
            <div className="tnum text-sm font-semibold text-text">{b.checkIn}</div>
          </div>
          <div>
            <div className="text-[10px] font-semibold uppercase tracking-wider text-muted">Check-out</div>
            <div className="tnum text-sm font-semibold text-text">{b.checkOut}</div>
          </div>
          <div>
            <div className="text-[10px] font-semibold uppercase tracking-wider text-muted">Nights</div>
            <div className="tnum text-sm font-semibold text-text">{b.nights}</div>
          </div>
        </div>
      {/* The action row sits at the top of the card, the same as the guest
          card: every stay action is one click from the header (issue 15). */}
      <div className="mb-4 flex flex-wrap gap-2">
        {b.status === "reserved" ? (
          <Button size="sm" variant={docView === "proforma" ? "primary" : "ghost"} className="min-w-32" onClick={() => { setReceiptPaymentId(null); setChargeOpen(false); setPayOpen(false); setDocView(v => (v === "proforma" ? null : "proforma")); }}>Proforma invoice</Button>
        ) : (
          <>
            <Button size="sm" variant={docView === "folio" ? "primary" : "ghost"} className="min-w-32" onClick={() => { setReceiptPaymentId(null); setChargeOpen(false); setPayOpen(false); setDocView(v => (v === "folio" ? null : "folio")); }}>Guest folio</Button>
            <Button size="sm" variant={docView === "invoice" ? "primary" : "ghost"} className="min-w-32" onClick={() => { setReceiptPaymentId(null); setChargeOpen(false); setPayOpen(false); setDocView(v => (v === "invoice" ? null : "invoice")); }}>Guest invoice</Button>
            <Button size="sm" variant={docView === "bill" ? "primary" : "ghost"} className="min-w-32" onClick={() => { setReceiptPaymentId(null); setChargeOpen(false); setPayOpen(false); setDocView(v => (v === "bill" ? null : "bill")); }}>Guest bill</Button>
          </>
        )}
        <Button size="sm" variant={docView === "receipt" && !receiptPaymentId ? "primary" : "ghost"} className="min-w-32" onClick={() => { setReceiptPaymentId(null); setChargeOpen(false); setPayOpen(false); setDocView(v => (v === "receipt" ? null : "receipt")); }}>Guest receipt</Button>
        <Button size="sm" variant="ghost" className="min-w-32" onClick={() => setConfirmOpen(true)}>Mail confirmation</Button>
        <Button size="sm" variant={chargeOpen ? "primary" : "ghost"} className="min-w-32" onClick={() => { setDocView(null); setPayOpen(false); setChargeOpen(o => !o); }}>{chargeOpen ? "Close charge" : "Add charge"}</Button>
        <Button size="sm" variant={payOpen ? "primary" : "ghost"} className="min-w-32" onClick={() => { setDocView(null); setChargeOpen(false); setPayOpen(o => !o); }}>{payOpen ? "Close payment" : "Make payment"}</Button>
        {b.status === "reserved" && (
          <>
            <Button size="sm" className="min-w-32" onClick={() => act(() => bookingCheckIn(b.id))} disabled={busy}>Check in</Button>
            <Button size="sm" variant="ghost" className="min-w-32" onClick={() => setCancelConfirm(true)} disabled={busy}>Cancel reservation</Button>
            {b.checkIn <= todayStr() ? (
              <Button size="sm" variant="ghost" className="min-w-32" title="The reserved guest did not turn up: frees the rooms and records the history" onClick={() => setNoShowConfirm(true)} disabled={busy}>Mark no-show</Button>
            ) : null}
          </>
        )}
        {b.status === "checked_in" && (
          <Button size="sm" className="min-w-32" onClick={() => act(() => bookingCheckOut(b.id))} disabled={busy}>Check out</Button>
        )}
        {(b.status === "reserved" || b.status === "checked_in") && (
          <>
            <Button size="sm" variant="ghost" className="min-w-32" title="Push the check-out later: adds nights, the check-in date stays" onClick={() => setExtendOpen(o => !o)}>Extend stay</Button>
            {b.status === "reserved" && (
              <Button size="sm" variant="ghost" className="min-w-32" title="Shift the whole stay to new dates: same nights and rate" onClick={() => setMoveOpen(o => !o)}>Move dates</Button>
            )}
          </>
        )}
      </div>

      {b.history && b.history.length > 0 ? (
        <div className="mb-5 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
          <h3 className="text-xs font-semibold uppercase tracking-wider text-muted">Reservation history</h3>
          <ul className="mt-2 space-y-1.5">
            {b.history.map((h, i) => (
              <li key={i} className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 text-xs">
                <span className="font-medium text-text">{STATUS_HISTORY_LABEL[h.status] ?? h.status}</span>
                <span className="text-muted">{h.recordedBy || "—"} · {fmtDateTime(h.createdAt)}</span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      <div className="mb-2 flex items-center justify-between">
        <h3 className="text-xs font-semibold uppercase tracking-wider text-muted">Guest</h3>
        {!guestEdit && (
          <Button variant="ghost" size="sm" onClick={startGuestEdit} title="Edit the guest's details: phone, address, email and more">Edit details</Button>
        )}
      </div>
      {guestEdit ? (
        <div className="mb-5 grid grid-cols-2 gap-3 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
          {([["fullName", "Full name"], ["phone", "Phone"], ["email", "Email"], ["address", "Address"], ["idType", "ID type"], ["idNumber", "ID number"], ["gender", "Gender"], ["state", "State"], ["country", "Country"]] as const).map(([k, label]) => (
            <Field key={k} label={label} required={k === "fullName" || k === "phone" || k === "address"}>
              {k === "gender" ? (
                <Select value={guestForm[k]} onChange={e => setGuestForm({ ...guestForm, [k]: e.target.value })}>
                  <option value="">Select…</option>
                  <option value="Male">Male</option>
                  <option value="Female">Female</option>
                </Select>
              ) : k === "state" ? (
                <StateAutocomplete value={guestForm[k]} onChange={v => setGuestForm({ ...guestForm, [k]: v })} />
              ) : (
                <Input value={guestForm[k]} onChange={e => setGuestForm({ ...guestForm, [k]: e.target.value })} />
              )}
            </Field>
          ))}
          <div className="col-span-2 flex justify-end gap-2">
            <Button variant="ghost" size="sm" onClick={() => setGuestEdit(false)}>Cancel</Button>
            <Button size="sm" disabled={busy} onClick={saveGuest}>Save guest details</Button>
          </div>
        </div>
      ) : (
      <div className="mb-5 grid grid-cols-2 gap-x-6 gap-y-1.5 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4 text-sm">
        <div><span className="text-muted">Name</span><div className="font-medium text-text">{b.guestName}</div></div>
        <div><span className="text-muted">Phone</span><div className="text-text">{b.guestPhone || "-"}</div></div>
        <div><span className="text-muted">Email</span><div className="text-text">{b.guestEmail || "-"}</div></div>
        <div><span className="text-muted">Address</span><div className="text-text">{b.guestAddress || "-"}</div></div>
        <div><span className="text-muted">ID</span><div className="text-text">{[b.guestIdType, b.guestIdNumber].filter(Boolean).join(" ") || "-"}</div></div>
        <div><span className="text-muted">Gender</span><div className="text-text">{b.guestGender || "-"}</div></div>
        <div><span className="text-muted">State</span><div className="text-text">{b.guestState || "-"}</div></div>
        <div><span className="text-muted">Country</span><div className="text-text">{b.guestCountry || "-"}</div></div>
        <div><span className="text-muted">Guest type</span><div className="text-text">{b.source === "walk_in" ? "Walk-in" : "Reservation"}</div></div>
        {b.organisationName ? <div><span className="text-muted">Organisation</span><div className="text-text">{b.organisationName}</div></div> : null}
        <div><span className="text-muted">Guests (adults)</span><div className="tnum text-text">{b.adults ?? 1}</div></div>
      </div>
      )}

      {/* Item 8: the party on the stay. Everyone besides the primary guest is
          linked here with their own guest record, so their ID and contact
          travel with the stay onto the guest chart. */}
      <div className="mb-5 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4 text-sm">
        <div className="mb-2 flex items-center justify-between">
          <span className="font-medium text-text">Guests in the room</span>
          <Button variant="ghost" size="sm" onClick={() => setPartyOpen(!partyOpen)}>
            {(b.companions ?? []).length ? "Link another guest" : "Link a guest"}
          </Button>
        </div>
        {(b.companions ?? []).length === 0 ? (
          <div className="text-muted">Just {b.guestName} on this stay.</div>
        ) : (
          <div className="flex flex-col gap-1.5">
            {(b.companions ?? []).map((c) => (
              <div key={c.guestId} className="flex items-center justify-between rounded-[var(--radius-control)] border border-border px-3 py-1.5">
                <div>
                  <span className="font-medium text-text">{c.fullName}</span>
                  {c.relationship ? <span className="text-muted"> · {c.relationship}</span> : null}
                  <div className="text-[11px] text-muted">
                    {[c.phone, [c.idType, c.idNumber].filter(Boolean).join(" ")].filter(Boolean).join(" · ") || "no contact or ID on file"}
                  </div>
                </div>
                <Button variant="ghost" size="sm" disabled={busy} onClick={() => setConfirmDel({ kind: "guest", id: c.guestId, label: c.fullName })}>Remove</Button>
              </div>
            ))}
          </div>
        )}
        {partyOpen ? (
          <div className="mt-3 rounded-[var(--radius-control)] border border-border bg-surface p-3">
            <div className="mb-2 flex items-center gap-2">
              <Input
                value={partySearch}
                onChange={(e) => setPartySearch(e.target.value)}
                placeholder="Search the guest book by name or phone…"
                className="flex-1"
              />
              <Button variant="ghost" size="sm" onClick={searchParty}>Search</Button>
              <Button variant="ghost" size="sm" onClick={() => setNewPartyOpen(!newPartyOpen)}>New guest</Button>
            </div>
            {partyResults.length ? (
              <div className="flex flex-col gap-1">
                {partyResults.slice(0, 6).map((g) => (
                  <div key={g.id} className="flex items-center justify-between rounded-[var(--radius-control)] border border-border px-3 py-1.5">
                    <span>{g.fullName}{g.phone ? <span className="text-muted"> · {g.phone}</span> : null}</span>
                    <Button size="sm" disabled={busy} onClick={() => linkGuest(g.id)}>Link</Button>
                  </div>
                ))}
              </div>
            ) : (
              <div className="text-muted">Search the guest book, or create the companion below.</div>
            )}
            {newPartyOpen ? (
              <div className="mt-3 grid grid-cols-2 gap-2">
                <Field label="Companion name" required><Input value={partyForm.fullName} onChange={(e) => setPartyForm({ ...partyForm, fullName: e.target.value })} /></Field>
                <Field label="Companion phone"><Input value={partyForm.phone} onChange={(e) => setPartyForm({ ...partyForm, phone: e.target.value })} /></Field>
                <Field label="ID type"><Input value={partyForm.idType} onChange={(e) => setPartyForm({ ...partyForm, idType: e.target.value })} /></Field>
                <Field label="ID number"><Input value={partyForm.idNumber} onChange={(e) => setPartyForm({ ...partyForm, idNumber: e.target.value })} /></Field>
                <Field label="Relationship"><Input value={partyForm.relationship} onChange={(e) => setPartyForm({ ...partyForm, relationship: e.target.value })} /></Field>
                <div className="col-span-2 flex justify-end">
                  <Button size="sm" disabled={busy} onClick={createAndLink}>Create &amp; link</Button>
                </div>
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
      {b.notes ? (
        <div className="mb-5 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4 text-sm">
          <div className="text-xs font-semibold uppercase tracking-wider text-muted">Notes</div>
          <p className="mt-1 whitespace-pre-wrap text-text">{b.notes}</p>
        </div>
      ) : null}

      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Rooms</h3>
      <DataTable className="mb-5">
        <thead><tr><Th>Room</Th><Th>Type</Th><Th className="text-right">Rate / night</Th><Th /></tr></thead>
        <tbody>{(b.rooms ?? []).map((r: BookingDetailRoom, i: number) => (
          <tr key={i}>
            <Td>{r.room}</Td><Td>{r.type}</Td><Td className="tnum text-right">{naira(r.rate)}</Td>
            <Td className="text-right">
              {(b.status === "reserved" || b.status === "checked_in") && (
                <button className="text-xs text-brand hover:underline disabled:opacity-50" disabled={busy}
                  title="Move the guest to another room; the new room must be free for every night of the stay"
                  onClick={() => openRoomChange(r.bookingRoomId)}>Change room</button>
              )}
            </Td>
          </tr>
        ))}
        </tbody>
      </DataTable>

      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Bill (VAT-inclusive rates, discount per night, VAT by division)</h3>
      <DataTable className="mb-2">
        <thead><tr><Th>Line</Th><Th>Nights</Th><Th className="text-right">Per night gross</Th><Th className="text-right">Line total</Th></tr></thead>
        <tbody>{(b.bill?.lines ?? []).map((l: BillLine, i: number) => (
          <tr key={i}>
            <Td>{l.room} ({l.type}){l.discountPerNight > 0 ? ` · discount ${naira(l.discountPerNight)}/night` : ""}{b.bill.vatExempt ? " · VAT exempt" : ""}</Td>
            <Td className="tnum">{l.nights}</Td>
            <Td className="tnum text-right">{naira(l.perNightGross)}</Td>
            <Td className="tnum text-right font-medium">{naira(l.lineTotal)}</Td>
          </tr>
        ))}
        </tbody>
      </DataTable>

      {(b.status === "reserved" || b.status === "checked_in") && (b.bill?.lines ?? []).length > 0 && (
        <div className="mb-4 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
          <h3 className="mb-1 text-xs font-semibold uppercase tracking-wider text-muted">Discount per room</h3>
          <p className="mb-3 text-xs text-muted">Each room carries its own discount per night; the bill below and every report follow it. A discount must stay below the room's own rate.</p>
          <div className="space-y-2">
            {(b.bill?.lines ?? []).map((l: BillLine, i: number) => (
              <div key={i} className="flex items-center gap-3">
                <span className="min-w-40 text-sm">{l.room} ({l.type})</span>
                <Input type="number" className="w-36" value={discEdits[l.id] ?? (l.discountPerNight ? String(l.discountPerNight / 100) : "")} onChange={e => setDiscEdits(d => ({ ...d, [l.id]: e.target.value }))} placeholder="0" />
                <Button size="sm" variant="ghost" disabled={busy} onClick={() => act(() => bookingLineDiscount(b.id, l.id, toKobo((discEdits[l.id] ?? (l.discountPerNight ? String(l.discountPerNight / 100) : "")) || "0")))}>Save</Button>
              </div>
            ))}
          </div>
        </div>
      )}
      <div className="mb-5 flex flex-col items-end gap-1 text-sm">
        <div className="flex items-center gap-4">
          <span className="text-muted">Total room charges (VAT-inclusive)</span>
          <span className="tnum font-semibold text-brand-text">{naira(trc)}</span>
        </div>
        {otherTotal > 0 && (
          <div className="flex items-center gap-4 text-xs">
            <span className="text-muted">Other charges (restaurant · bar · laundry)</span>
            <span className="tnum">{naira(otherTotal)}</span>
          </div>
        )}
        <div className="flex items-center gap-4">
          <span className="text-muted font-medium">Total bills</span>
          <span className="tnum text-base font-semibold text-brand-text">{naira(totalBills)}</span>
        </div>
        <div className="flex items-center gap-4 text-xs">
          <span className="text-muted">VAT 7.5% (extracted once, by division)</span>
          <span className="tnum">{naira(b.bill?.vat ?? 0)}</span>
        </div>
        <div className="flex items-center gap-4 text-xs">
          <span className="text-muted">Net</span>
          <span className="tnum">{naira(b.bill?.net ?? 0)}</span>
        </div>
      </div>

      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Other charges · bar, restaurant, laundry</h3>
      <DataTable className="mb-2">
        <thead><tr>
          <Th>Posted</Th><Th>Category</Th><Th>Description</Th>
          <Th className="text-right">Amount</Th><Th />
        </tr></thead>
        <tbody>
          {charges.length === 0 ? (
            <tr><td colSpan={5} className="px-4 py-3 text-center text-sm text-muted">Nothing posted yet. Every bill the guest runs up outside the room lands here and flows onto the folio, invoice and receipt.</td></tr>
          ) : charges.map(x => (
            <tr key={x.id}>
              <Td className="tnum">{fmtStamp(x.createdAt)}</Td>
              <Td className="capitalize">{x.category}</Td>
              <Td>{x.description || "-"}</Td>
              <Td className="tnum text-right font-medium">{naira(x.amountKobo)}</Td>
              <Td className="text-right">
                <button className="text-xs text-danger hover:underline disabled:opacity-50" disabled={busy} onClick={() => setConfirmDel({ kind: "charge", id: x.id, label: x.description || x.category })}>Remove</button>
              </Td>
            </tr>
          ))}
        </tbody>
      </DataTable>
      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Payments</h3>
      <DataTable className="mb-2">
        <thead><tr><Th>Date &amp; time</Th><Th>Category</Th><Th>Method</Th><Th>Details</Th><Th className="text-right">Amount</Th><Th /></tr></thead>
        <tbody>
          {payments.length === 0 ? (
            <tr><td colSpan={5} className="px-4 py-3 text-center text-sm text-muted">No payment recorded yet. Deposit now shows here and on the folio.</td></tr>
          ) : payments.map(x => (
            <tr key={x.id}>
              <Td className="tnum">{fmtStamp(x.paidAt)}</Td>
              <Td className="capitalize">{x.category}</Td>
              <Td className="capitalize">{x.method}</Td>
              <Td>{x.details || "-"}</Td>
              <Td className="tnum text-right font-medium">{naira(x.amountKobo)}</Td>
              <Td className="text-right">
                <button className="text-xs text-brand hover:underline disabled:opacity-50" disabled={busy}
                  title="Print the receipt for this single payment"
                  onClick={() => { setReceiptPaymentId(x.id); setChargeOpen(false); setPayOpen(false); setDocView("receipt"); }}>Receipt</button>
              </Td>
            </tr>
          ))}
        </tbody>
      </DataTable>
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-sm">
        <div className="text-muted">
          Payment made <span className="tnum font-medium text-text">{naira(deposits)}</span>
          {" "}· Refund <span className="tnum font-medium text-text">{naira(payouts)}</span>
          {" "}· Closing balance <span className={`tnum font-semibold ${balance > 0 ? "text-danger" : "text-ok"}`}>{naira(Math.abs(balance))}</span>
          {balance > 0 ? " owed" : balance < 0 ? " refund due" : " settled"}
        </div>
      </div>

      {/* A Yes/No confirmation stands between the desk and the ledger: the
          payment posts only on Yes, and the record carries the signed-in
          user's name. */}
      {payConfirm && (
        <div className="fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4">
          <div className="w-full max-w-sm rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-lg">
            <h3 className="text-base font-semibold text-text">Confirm this payment</h3>
            <p className="mt-2 text-sm text-muted">
              Record <span className="tnum font-semibold text-text">{naira(toKobo(payAmount || "0"))}</span> {payCategory === "deposit" ? "deposit" : "refund"} by {payMethod === "pos" ? "Point of Sale" : payMethod === "transfer" ? "Transfer" : "Cash"} for {b.guestName} ({b.code})?
            </p>
            <p className="mt-1 text-xs text-muted">Recorded by {sessionUser() || "Reception"}.</p>
            <div className="mt-4 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setPayConfirm(false)}>No</Button>
              <Button onClick={async () => { setPayConfirm(false); await recordPayment(); }} disabled={busy}>Yes</Button>
            </div>
          </div>
        </div>
      )}

      {(b.keycards || []).length > 0 && (
        <>
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Keycards</h3>
          <DataTable className="mb-5">
            <thead><tr><Th>Room</Th><Th>Card</Th><Th>Status</Th><Th>Issued</Th><Th>Expires</Th><Th>Deactivated</Th></tr></thead>
            <tbody>{b.keycards.map((k: BookingDetailKeycard) => (
              <tr key={k.id}>
                <Td>{k.room}</Td><Td className="tnum">{k.cardCode}</Td>
                <Td><Badge tone={k.status === "active" ? "checked_in" : "checked_out"}>{k.status}</Badge></Td>
                <Td className="tnum">{fmtStamp(k.issuedAt)}</Td>
                <Td className="tnum">{k.expiresAt || "-"}</Td>
                <Td className="tnum">{fmtStamp(k.deactivatedAt)}</Td>
              </tr>
            ))}
            </tbody>
          </DataTable>
        </>
      )}

      {extendOpen && (
        <div className="mb-4 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Extend stay</h3>
          <p className="mb-3 text-xs text-muted">This pushes the check-out later and adds nights; the check-in date stays where it is. To move the whole stay instead, use Move dates.</p>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="New check-out date" required>
              <Input type="date" value={newCheckOut} min={b.checkOut} onChange={e => setNewCheckOut(e.target.value)} />
            </Field>
            <Button onClick={() => act(() => bookingExtend(b.id, newCheckOut))} disabled={busy || newCheckOut <= b.checkOut}>Save new check-out</Button>
            <Button variant="ghost" onClick={() => { setExtendOpen(false); setNewCheckOut(b.checkOut); }}>Close</Button>
          </div>
          <p className="mt-2 text-xs text-muted">The extra nights take the same room and rate; the availability guard names the exact date if another booking holds one.</p>
        </div>
      )}

      {moveOpen && (
        <div className="mb-4 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Move reservation dates</h3>
          <p className="mb-3 text-xs text-muted">This shifts the whole stay to new dates; the number of nights and the rate stay the same. To add nights at the end instead, use Extend stay.</p>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="New check-in date" required>
              <Input type="date" value={newCheckIn} min={tomorrowStr()} onChange={e => setNewCheckIn(e.target.value)} />
            </Field>
            <Button onClick={() => act(() => bookingMove(b.id, newCheckIn))} disabled={busy || newCheckIn < todayStr() || newCheckIn === b.checkIn}>Save new dates</Button>
            <Button variant="ghost" onClick={() => { setMoveOpen(false); setNewCheckIn(b.checkIn); }}>Close</Button>
          </div>
          <p className="mt-2 text-xs text-muted">The reservation keeps the same rooms, nights and rate; only the whole stay shifts. The availability guard names the exact room and date if something already holds a night.</p>
        </div>
      )}


      {roomChange && (
        <div className="mb-4 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Change room</h3>
          <div className="flex flex-wrap items-end gap-3">
            <Field label={`Moving room ${changingRow?.room ?? ""} to`} required>
              <Select value={newRoomId} onChange={e => setNewRoomId(e.target.value)}>
                <option value="">Select an available room…</option>
                {availableRooms.map(r => (
                  <option key={r.id} value={r.id}>{r.number} · {r.type} · {naira(r.rate)} / night</option>
                ))}
              </Select>
            </Field>
            <Button onClick={() => setRoomConfirm(true)} disabled={busy || !newRoomId}>Review change</Button>
            <Button variant="ghost" onClick={() => { setRoomChange(null); setNewRoomId(""); }}>Close</Button>
          </div>
          <p className="mt-2 text-xs text-muted">Only rooms free for every night of the stay are listed. The rate re-snapshots to the new room's own type rate; an in-house move hands the key over. {b.status === "checked_in" ? "" : "The guest's check-in guard still applies on the arrival day."}</p>
        </div>
      )}

      {roomConfirm && targetRoom && (
        <div className="fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4">
          <div className="w-full max-w-sm rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-lg">
            <h3 className="text-base font-semibold text-text">Confirm the room change</h3>
            <p className="mt-2 text-sm text-muted">
              Move room <span className="font-semibold text-text">{changingRow?.room}</span> to <span className="font-semibold text-text">{targetRoom.number} ({targetRoom.type})</span> for {b.checkIn} to {b.checkOut}? The new rate is <span className="tnum font-semibold text-text">{naira(targetRoom.rate)}</span> per night.
            </p>
            <p className="mt-1 text-xs text-muted">Recorded by {sessionUser() || "Reception"}.</p>
            <div className="mt-4 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setRoomConfirm(false)}>No</Button>
              <Button onClick={async () => { setRoomConfirm(false); const rid = newRoomId; const brid = roomChange!; setRoomChange(null); setNewRoomId(""); await act(() => bookingChangeRoom(b.id, brid, rid)); }} disabled={busy}>Yes</Button>
            </div>
          </div>
        </div>
      )}

      <ConfirmDeleteDialog
        open={!!confirmDel}
        onCancel={() => setConfirmDel(null)}
        title={confirmDel?.kind === "charge" ? "Remove this charge" : "Remove this guest"}
        message={
          confirmDel?.kind === "charge"
            ? `${confirmDel.label} will be removed from this booking. This cannot be undone.`
            : confirmDel
              ? `${confirmDel.label} will be removed from the booking's party. This cannot be undone.`
              : ""
        }
        busy={busy}
        onConfirm={async () => {
          if (!confirmDel) return;
          const target = confirmDel;
          if (target.kind === "charge") await act(() => chargeDelete(target.id));
          else await unlinkGuest(target.id);
          setConfirmDel(null);
        }}
      />

      <SendMailDialog open={mailOpen} onClose={() => setMailOpen(false)} detail={b} profile={profile} kind={docView ?? "receipt"} paymentId={receiptPaymentId} />
      <SendMailDialog open={confirmOpen} onClose={() => setConfirmOpen(false)} detail={b} profile={profile} kind="confirmation" />

      {cancelConfirm && (
        <div className="fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4">
          <div className="w-full max-w-sm rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-lg">
            <h3 className="text-base font-semibold text-text">Cancel this reservation</h3>
            <p className="mt-2 text-sm text-muted">
              Cancel reservation <span className="font-semibold text-text">{b.code}</span> for {b.guestName}? The rooms free up immediately; any active keycards are deactivated.
            </p>
            <div className="mt-4 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setCancelConfirm(false)}>No</Button>
              <Button onClick={async () => { setCancelConfirm(false); await act(() => bookingCancel(b.id)); }} disabled={busy}>Yes, cancel it</Button>
            </div>
          </div>
        </div>
      )}

      {noShowConfirm && (
        <div className="fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4">
          <div className="w-full max-w-sm rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-lg">
            <h3 className="text-base font-semibold text-text">Mark this guest a no-show</h3>
            <p className="mt-2 text-sm text-muted">
              Mark reservation <span className="font-semibold text-text">{b.code}</span> for {b.guestName} as a no-show? The rooms free up immediately and the reservation history records it.
            </p>
            <div className="mt-4 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setNoShowConfirm(false)}>No</Button>
              <Button onClick={async () => { setNoShowConfirm(false); await act(() => bookingNoShow(b.id)); }} disabled={busy}>Yes, mark no-show</Button>
            </div>
          </div>
        </div>
      )}
        </div>
        </div>
      </div>
    </Drawer>
  );
}

export function NewBooking({ prefill, onClose, onSaved }: {
  prefill: NewBookingPrefill | null; onClose: () => void; onSaved: (id: string, status?: string) => void;
}) {
  const [source, setSource] = useState("walk_in");
  const [guestMode, setGuestMode] = useState<"new" | "existing">("new");
  const [guestQ, setGuestQ] = useState("");
  const [guestHits, setGuestHits] = useState<Guest[]>([]);
  const [guestId, setGuestId] = useState<string | null>(null);
  const [guest, setGuest] = useState({ fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", gender: "", state: "", country: "Nigeria" });
  const [matchedGuest, setMatchedGuest] = useState<string | null>(null);
  const [checkIn, setCheckIn] = useState(todayStr());
  const [checkOut, setCheckOut] = useState(addDays(todayStr(), 1));
  const [board, setBoard] = useState<RoomBoardRow[]>([]);
  const [picked, setPicked] = useState<Record<string, number>>({});
  const [pickedDisc, setPickedDisc] = useState<Record<string, string>>({}); // each picked room's discount, naira per night
  // A VAT-exempt booking prices its nights at the net, 40/43 of the
  // VAT-inclusive rate, the way v1's Exclude_VAT guests paid (audit rule 4).
  const [vatExempt, setVatExempt] = useState(false);
  const [notes, setNotes] = useState("");
  // A corporate account prices the stay with its discount rate per night;
  // the backend applies it, so no manual discount sits beside it.
  const [orgId, setOrgId] = useState("");
  const [orgs, setOrgs] = useState<{ id: string; name: string; discountRatePct: number }[]>([]);
  const [orgError, setOrgError] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => { (async () => {
    try {
      setOrgs((await orgList()) as unknown as { id: string; name: string; discountRatePct: number }[]);
    } catch (err) {
      setOrgError(err instanceof Error ? err.message : String(err));
    }
  })(); }, []);

  useEffect(() => { (async () => {
    const b = (await roomsBoard()) as RoomBoardRow[];
    setBoard(b);
    if (prefill && "roomId" in prefill) {
      const r = b.find(x => x.id === prefill.roomId);
      if (r) {
        setPicked({ [r.id]: r.rate });
        setPickedDisc({});
        if (prefill.checkIn) { setCheckIn(prefill.checkIn); setCheckOut(prefill.checkOut ?? addDays(prefill.checkIn, 1)); }
        setSource(prefill.source ?? "walk_in");
      }
    }
  })(); }, []);
  useEffect(() => {
    (async () => setGuestHits(guestQ.trim().length >= 2 ? (await guestsList(guestQ)) as Guest[] : []))();
  }, [guestQ]);

  // A walk-in checks into a room that is in service today. For a future date
  // the room may be occupied tonight yet free on the chosen nights, so every
  // room except one out of order can be held; the availability guard on save
  // names the exact date of any clash.
  const futureStay = checkIn > todayStr();
  const selectable = board.filter(r =>
    r.state !== "out_of_order" && (futureStay || r.state === "ready"));
  const toggleRoom = (r: RoomBoardRow) => {
    const wasPicked = picked[r.id] !== undefined;
    setPicked(p => {
      const n = { ...p };
      if (wasPicked) delete n[r.id]; else n[r.id] = r.rate;
      return n;
    });
    setPickedDisc(d => {
      const m = { ...d };
      if (wasPicked) delete m[r.id];
      return m;
    });
  };

  const nights = Math.max(1, Math.round((new Date(checkOut).getTime() - new Date(checkIn).getTime()) / 86400000));
  const pickedTotal = Object.entries(picked).reduce((s, [id, k]) => s + Math.max(k - toKobo(pickedDisc[id] || "0"), 0), 0) * nights;

  const submit = async () => {
    setError("");
    if (guestMode === "new" && !guest.fullName.trim()) { setError("Guest name is required."); return; }
    if (guestMode === "new" && !guest.phone.trim()) { setError("Guest phone number is required."); return; }
    if (guestMode === "new" && !guest.address.trim()) { setError("Guest address is required."); return; }
    if (guestMode === "existing" && !guestId) { setError("Pick an existing guest."); return; }
    const roomIds = Object.keys(picked);
    if (roomIds.length === 0) { setError("Pick at least one room."); return; }
    setBusy(true);
    try {
      // Only a stay starting today checks in now; a future walk-in date is
      // really a reservation.
      const checkInNow = source === "walk_in" && checkIn === todayStr();
      const payload: Record<string, unknown> = {
        source, checkIn, checkOut,
        rooms: roomIds.map(id => ({ roomId: id, rate: picked[id], discountKobo: toKobo(pickedDisc[id] || "0") })),
        discountPerNight: 0, vatExempt, notes,
        createdBy: "Reception",
        checkInNow,
      };
      if (guestMode === "existing") payload.guestId = guestId; else payload.guest = guest;
      if (orgId) payload.organisationId = orgId;
      const res = (await bookingCreate(payload)) as Ok;
      if (!res.id) throw "Booking id missing after save";
      onSaved(res.id, checkInNow ? "checked_in" : "reserved");
    } catch (e) { setError(String(e)); setBusy(false); }
  };

  return (
    <Drawer open onOpenChange={o => !o && onClose()} title="New booking" subtitle="Rooms hold the moment you save." width="max-w-2xl">
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      <div className="grid grid-cols-2 gap-4">
        <Field label="Source" required>
          <Select value={source} onChange={e => setSource(e.target.value)}>
            <option value="walk_in">Walk-in (check in now)</option>
            <option value="reservation">Reservation (holds the room)</option>
          </Select>
        </Field>
        <Field label="Guest" required>
          <Select value={guestMode} onChange={e => setGuestMode(e.target.value as "new" | "existing")}>
            <option value="new">New guest</option>
            <option value="existing">Existing guest</option>
          </Select>
        </Field>
      </div>

      {guestMode === "existing" ? (
        <div className="mt-4">
          <Field label="Search guests (name, phone or email)">
            <Input value={guestQ} onChange={e => setGuestQ(e.target.value)} placeholder="Type at least 2 characters" />
          </Field>
          <div className="mt-2 flex flex-wrap gap-2">
            {guestHits.map(g => (
              <button key={g.id} onClick={() => setGuestId(g.id)}
                className={cn("rounded-[var(--radius-pill)] border px-3 py-1.5 text-sm", guestId === g.id ? "border-brand bg-brand text-brand-ink" : "border-border bg-surface hover:bg-brand-soft")}>
                {g.fullName}{g.phone ? ` · ${g.phone}` : ""}
              </button>
            ))}
            {guestQ.trim().length >= 2 && guestHits.length === 0 && <span className="text-xs text-muted">No match yet.</span>}
          </div>
        </div>
      ) : (
        <div className="mt-4 grid grid-cols-2 gap-4">
          <Field label="Full name" required><Input value={guest.fullName} onChange={e => setGuest({ ...guest, fullName: e.target.value })} /></Field>
          <Field label="Phone" required>
            <Input value={guest.phone} onChange={e => setGuest({ ...guest, phone: e.target.value })}
              onBlur={async () => {
                const phone = guest.phone.trim();
                if (!phone) { setMatchedGuest(null); return; }
                const hit = await guestMatch(phone, "");
                if (hit) {
                  setMatchedGuest(hit.fullName);
                  setGuest(g => ({ ...g, fullName: hit.fullName, email: hit.email || g.email, address: hit.address || g.address, idType: hit.idType || g.idType, idNumber: hit.idNumber || g.idNumber, gender: hit.gender || g.gender, state: hit.state || g.state, country: hit.country || g.country }));
                } else setMatchedGuest(null);
              }} />
          </Field>
          <Field label="Email"><Input value={guest.email} onChange={e => setGuest({ ...guest, email: e.target.value })} /></Field>
          <Field label="Address" required><Input value={guest.address} onChange={e => setGuest({ ...guest, address: e.target.value })} /></Field>
          <Field label="ID type"><Input value={guest.idType} onChange={e => setGuest({ ...guest, idType: e.target.value })} placeholder="NIN, Passport, Driver's licence" /></Field>
          <Field label="ID number"><Input value={guest.idNumber} onChange={e => setGuest({ ...guest, idNumber: e.target.value })} /></Field>
          <Field label="Gender">
            <Select value={guest.gender} onChange={e => setGuest({ ...guest, gender: e.target.value })}>
              <option value="">Select…</option>
              <option value="Male">Male</option>
              <option value="Female">Female</option>
            </Select>
          </Field>
          <Field label="State"><StateAutocomplete value={guest.state} onChange={v => setGuest({ ...guest, state: v })} placeholder="Gombe" /></Field>
          <Field label="Country"><Input value={guest.country} onChange={e => setGuest({ ...guest, country: e.target.value })} placeholder="Nigeria" /></Field>
          {matchedGuest && <div className="col-span-2 rounded-[var(--radius-control)] border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">Returning guest: {matchedGuest}. Saving keeps this one record and adds the stay.</div>}
        </div>
      )}

      <div className="mt-4 grid grid-cols-2 gap-4">
        <Field label="Check in">
          {/* Changing the check-in moves the check-out with it: one night after
              the new arrival, which the desk then lengthens if the stay is
              longer. */}
          <Input type="date" min={todayStr()} value={checkIn} onChange={e => {
            const v = e.target.value;
            if (v) {
              // Moving the arrival keeps the stay length: check-out slides
              // with the check-in by however many nights were set.
              const keep = Math.max(1, Math.round((new Date(checkOut).getTime() - new Date(checkIn).getTime()) / 86400000));
              setCheckIn(v);
              setCheckOut(addDays(v, keep));
            }
          }} />
        </Field>
        <Field label="Check out"><Input type="date" min={checkIn || todayStr()} value={checkOut} onChange={e => setCheckOut(e.target.value)} /></Field>
      </div>

      <h3 className="mb-2 mt-5 text-xs font-semibold uppercase tracking-wider text-muted">Pick rooms</h3>
      <p className="mb-2 text-xs text-muted">
        {futureStay
          ? "Future stay: any room can be held for these nights, even one occupied today; availability is checked against your dates when you save."
          : "Checking in today: rooms in service are listed. Reserve a future date instead to hold an occupied room's free nights."}
      </p>
      <div className="flex flex-wrap gap-2">
        {selectable.map(r => (
          <button key={r.id} onClick={() => toggleRoom(r)}
            className={cn("rounded-[var(--radius-pill)] border px-3 py-1.5 text-sm", picked[r.id] !== undefined ? "border-brand bg-brand text-brand-ink" : "border-border bg-surface hover:bg-brand-soft")}>
            {r.number} · {r.type} · {naira(r.rate)}
          </button>
        ))}
        {selectable.length === 0 && <span className="text-xs text-muted">No rooms can be picked for these dates. Free one up in Rooms first.</span>}
      </div>

      {Object.keys(picked).length > 0 && (
        <div className="mt-3 space-y-2">
          {Object.entries(picked).map(([id, rate]) => {
            const row = board.find(r => r.id === id);
            return (
              <div key={id} className="flex items-end gap-3">
                <span className="pb-1 text-sm">{row?.number ?? id} · {naira(rate)}/night</span>
                <div className="w-44">
                  <Field label="Discount (₦/night, optional)">
                    <Input type="number" value={pickedDisc[id] || ""} onChange={e => setPickedDisc(d => ({ ...d, [id]: e.target.value }))} placeholder="0" />
                  </Field>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <div className="mt-4 grid grid-cols-2 gap-4">
        <Field label="Organisation (optional)">
          <Select value={orgId} onChange={e => setOrgId(e.target.value)}>
            <option value="">None · personal stay</option>
            {orgs.map(o => <option key={o.id} value={o.id}>{o.name}{o.discountRatePct > 0 ? ` (${o.discountRatePct}% off)` : ""}</option>)}
          </Select>
        </Field>
        <Field label="Notes"><Input value={notes} onChange={e => setNotes(e.target.value)} /></Field>
      </div>
      {orgError ? <p className="mt-1 text-xs text-danger">Corporate accounts unavailable: {orgError}</p> : null}
      {orgId ? (
        <p className="mt-1 text-xs text-muted">Corporate rate: {orgs.find(o => o.id === orgId)?.name ?? "the organisation"}'s discount applies per night automatically; the per-room discounts are not used.</p>
      ) : (
        <div className="mt-4">
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={vatExempt} onChange={(e) => setVatExempt(e.target.checked)} />
            VAT exempt (guest pays the net rate)
          </label>
        </div>
      )}

      <div className="mt-5 flex items-center justify-between border-t border-border pt-4">
        <div className="text-sm text-muted">
          {nights} night{nights === 1 ? "" : "s"} · <span className="tnum font-semibold text-text">{naira(pickedTotal)}</span> estimated TRC
        </div>
        <Button size="lg" onClick={submit} disabled={busy}>{busy ? "Saving…" : "Save booking"}</Button>
      </div>
    </Drawer>
  );
}
