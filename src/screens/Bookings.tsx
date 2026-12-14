import { useEffect, useMemo, useState } from "react";
import {
  bookingsList, bookingCreate, bookingGet, bookingCheckIn, bookingCheckOut, bookingCancel,
  roomsBoard, guestsList, roomSetState
} from "../api";
import { flexRender, getCoreRowModel, getFilteredRowModel, getSortedRowModel, useReactTable, type ColumnDef, type SortingState } from "@tanstack/react-table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { DataTable, Td, Th } from "../components/ui/table";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { fmtDateTime, naira, todayStr, addDays, toKobo, cn } from "../lib/utils";
import type { BillLine, BookingDetail, BookingDetailKeycard, BookingDetailRoom, BookingRow, Guest, Ok, RoomBoardRow } from "../lib/types";

export type NewBookingPrefill =
  | { roomId: string; checkIn: string; checkOut: string }
  | { openBookingId: string };

const STATUS_LABEL: Record<string, string> = {
  reserved: "Reserved", checked_in: "Checked in", checked_out: "Checked out", cancelled: "Cancelled"
};

const fmtStamp = (iso?: string | null) => {
  if (!iso) return "-";
  const d = new Date(iso.includes("T") ? iso : iso.replace(" ", "T") + "Z");
  if (isNaN(d.getTime())) return iso;
  return fmtDateTime(d.toISOString());
};

export default function Bookings({ prefill, onPrefillDone, rackRefresh }: {
  prefill?: NewBookingPrefill | null; onPrefillDone?: () => void; rackRefresh?: () => void;
}) {
  const [rows, setRows] = useState<BookingRow[]>([]);
  const [status, setStatus] = useState("");
  const [search, setSearch] = useState("");
  const [sorting, setSorting] = useState<SortingState>([]);
  const [detail, setDetail] = useState<BookingDetail | null>(null);
  const [showNew, setShowNew] = useState(false);
  const [prefillState, setPrefillState] = useState<NewBookingPrefill | null>(null);
  const [error, setError] = useState("");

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

  const open = async (id: string) => setDetail((await bookingGet(id)) as BookingDetail);

  const act = async (fn: () => Promise<unknown>, id: string) => {
    setError("");
    try {
      await fn();
      await open(id);
      await load();
      rackRefresh?.();
    } catch (e) { setError(String(e)); }
  };

  const filtered = useMemo(
    () => rows.filter(r => !search || [r.code, r.guestName].join(" ").toLowerCase().includes(search.toLowerCase())),
    [rows, search]
  );

  const columns = useMemo<ColumnDef<BookingRow>[]>(() => [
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
          {[["", "All"], ["reserved", "Reserved"], ["checked_in", "In house"], ["checked_out", "Departed"]].map(([v, l]) => (
            <button key={v} onClick={() => setStatus(v)}
              className={cn("rounded-[var(--radius-control)] px-3 py-1.5 text-xs font-medium", status === v ? "bg-brand text-brand-ink" : "text-muted hover:bg-brand-soft")}>
              {l}
            </button>
          ))}
        </div>
        <Input value={search} onChange={e => setSearch(e.target.value)} placeholder="Search code or guest" className="max-w-xs" />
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
            <tr><td colSpan={8} className="px-4 py-10 text-center text-sm text-muted">No bookings here yet. New booking puts one in.</td></tr>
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
          error={error}
          onClose={() => setDetail(null)}
          onAct={(fn) => act(fn, detail.id)}
        />
      )}
    </div>
  );
}

function BookingDetail({ detail, error, onClose, onAct }: {
  detail: BookingDetail; error: string; onClose: () => void; onAct: (fn: () => Promise<unknown>) => void;
}) {
  const b = detail;
  return (
    <Drawer open onOpenChange={o => !o && onClose()} title={<>{b.code} · {b.guestName}</>}
      subtitle={<>{STATUS_LABEL[b.status]} · {b.checkIn} to {b.checkOut} · {b.nights} night(s) · {b.guestPhone || "no phone"}</>}>
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Rooms</h3>
      <DataTable className="mb-5">
        <thead><tr><Th>Room</Th><Th>Type</Th><Th className="text-right">Rate / night</Th></tr></thead>
        <tbody>{(b.rooms ?? []).map((r: BookingDetailRoom, i: number) => (
          <tr key={i}><Td>{r.room}</Td><Td>{r.type}</Td><Td className="tnum text-right">{naira(r.rate)}</Td></tr>
        ))}</tbody>
      </DataTable>

      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Bill (VAT-inclusive rates, discount per night, VAT by division)</h3>
      <DataTable className="mb-2">
        <thead><tr><Th>Line</Th><Th>Nights</Th><Th className="text-right">Per night gross</Th><Th className="text-right">Line total</Th></tr></thead>
        <tbody>{(b.bill?.lines ?? []).map((l: BillLine, i: number) => (
          <tr key={i}>
            <Td>{l.room} ({l.type}){b.bill.discountPerNight > 0 ? ` · discount ${naira(b.bill.discountPerNight)}/night` : ""}</Td>
            <Td className="tnum">{l.nights}</Td>
            <Td className="tnum text-right">{naira(l.perNightGross)}</Td>
            <Td className="tnum text-right font-medium">{naira(l.lineTotal)}</Td>
          </tr>
        ))}</tbody>
      </DataTable>
      <div className="mb-5 flex flex-col items-end gap-1 text-sm">
        <div className="flex items-center gap-4">
          <span className="text-muted">Total room charges (VAT-inclusive)</span>
          <span className="tnum text-base font-semibold text-brand-text">{naira(b.bill?.trc ?? 0)}</span>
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
            ))}</tbody>
          </DataTable>
        </>
      )}

      <div className="flex gap-2 border-t border-border pt-4">
        {b.status === "reserved" && (
          <>
            <Button onClick={() => onAct(() => bookingCheckIn(b.id))}>Check in</Button>
            <Button variant="ghost" onClick={() => onAct(() => bookingCancel(b.id))}>Cancel booking</Button>
          </>
        )}
        {b.status === "checked_in" && (
          <Button onClick={() => onAct(() => bookingCheckOut(b.id))}>Check out</Button>
        )}
      </div>
    </Drawer>
  );
}

export function NewBooking({ prefill, onClose, onSaved }: {
  prefill: NewBookingPrefill | null; onClose: () => void; onSaved: (id: string) => void;
}) {
  const [source, setSource] = useState("walk_in");
  const [guestMode, setGuestMode] = useState<"new" | "existing">("new");
  const [guestQ, setGuestQ] = useState("");
  const [guestHits, setGuestHits] = useState<Guest[]>([]);
  const [guestId, setGuestId] = useState<string | null>(null);
  const [guest, setGuest] = useState({ fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "" });
  const [checkIn, setCheckIn] = useState(todayStr());
  const [checkOut, setCheckOut] = useState(addDays(todayStr(), 1));
  const [board, setBoard] = useState<RoomBoardRow[]>([]);
  const [picked, setPicked] = useState<Record<string, number>>({});
  const [discount, setDiscount] = useState("");
  const [notes, setNotes] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => { (async () => {
    const b = (await roomsBoard()) as RoomBoardRow[];
    setBoard(b);
    if (prefill && "roomId" in prefill) {
      const r = b.find(x => x.id === prefill.roomId);
      if (r) {
        setPicked({ [r.id]: r.rate });
        if (prefill.checkIn) { setCheckIn(prefill.checkIn); setCheckOut(prefill.checkOut ?? addDays(prefill.checkIn, 1)); }
        setSource("walk_in");
      }
    }
  })(); }, []);
  useEffect(() => {
    (async () => setGuestHits(guestQ.trim().length >= 2 ? (await guestsList(guestQ)) as Guest[] : []))();
  }, [guestQ]);

  const selectable = board.filter(r => r.state === "available" || r.state === "dirty");
  const toggleRoom = (r: RoomBoardRow) => {
    setPicked(p => {
      const n = { ...p };
      if (n[r.id] !== undefined) delete n[r.id]; else n[r.id] = r.rate;
      return n;
    });
  };

  const nights = Math.max(1, Math.round((new Date(checkOut).getTime() - new Date(checkIn).getTime()) / 86400000));
  const pickedTotal = Object.values(picked).reduce((s, k) => s + Math.max(k - toKobo(discount || "0"), 0), 0) * nights;

  const submit = async () => {
    setError("");
    if (guestMode === "new" && !guest.fullName.trim()) { setError("Guest name is required."); return; }
    if (guestMode === "existing" && !guestId) { setError("Pick an existing guest."); return; }
    const roomIds = Object.keys(picked);
    if (roomIds.length === 0) { setError("Pick at least one room."); return; }
    setBusy(true);
    try {
      const payload: Record<string, unknown> = {
        source, checkIn, checkOut,
        rooms: roomIds.map(id => ({ roomId: id, rate: picked[id] })),
        discountPerNight: toKobo(discount || "0"), notes,
        createdBy: "Reception",
        checkInNow: source === "walk_in"
      };
      if (guestMode === "existing") payload.guestId = guestId; else payload.guest = guest;
      const res = (await bookingCreate(payload)) as Ok;
      if (!res.id) throw "Booking id missing after save";
      onSaved(res.id);
    } catch (e) { setError(String(e)); setBusy(false); }
  };

  return (
    <Drawer open onOpenChange={o => !o && onClose()} title="New booking" subtitle="Rooms hold the moment you save." width="max-w-2xl">
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      <div className="grid grid-cols-2 gap-4">
        <Field label="Source">
          <Select value={source} onChange={e => setSource(e.target.value)}>
            <option value="walk_in">Walk-in (check in now)</option>
            <option value="reservation">Reservation (holds the room)</option>
          </Select>
        </Field>
        <Field label="Guest">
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
          <Field label="Full name"><Input value={guest.fullName} onChange={e => setGuest({ ...guest, fullName: e.target.value })} /></Field>
          <Field label="Phone"><Input value={guest.phone} onChange={e => setGuest({ ...guest, phone: e.target.value })} /></Field>
          <Field label="Email"><Input value={guest.email} onChange={e => setGuest({ ...guest, email: e.target.value })} /></Field>
          <Field label="Address"><Input value={guest.address} onChange={e => setGuest({ ...guest, address: e.target.value })} /></Field>
          <Field label="ID type"><Input value={guest.idType} onChange={e => setGuest({ ...guest, idType: e.target.value })} placeholder="NIN, Passport, Driver's licence" /></Field>
          <Field label="ID number"><Input value={guest.idNumber} onChange={e => setGuest({ ...guest, idNumber: e.target.value })} /></Field>
        </div>
      )}

      <div className="mt-4 grid grid-cols-2 gap-4">
        <Field label="Check in"><Input type="date" value={checkIn} onChange={e => setCheckIn(e.target.value)} /></Field>
        <Field label="Check out"><Input type="date" value={checkOut} onChange={e => setCheckOut(e.target.value)} /></Field>
      </div>

      <h3 className="mb-2 mt-5 text-xs font-semibold uppercase tracking-wider text-muted">Pick rooms</h3>
      <div className="flex flex-wrap gap-2">
        {selectable.map(r => (
          <button key={r.id} onClick={() => toggleRoom(r)}
            className={cn("rounded-[var(--radius-pill)] border px-3 py-1.5 text-sm", picked[r.id] !== undefined ? "border-brand bg-brand text-brand-ink" : "border-border bg-surface hover:bg-brand-soft")}>
            {r.number} · {r.type} · {naira(r.rate)}
          </button>
        ))}
        {selectable.length === 0 && <span className="text-xs text-muted">No rooms free. Free one up in Rooms first.</span>}
      </div>

      <div className="mt-4 grid grid-cols-2 gap-4">
        <Field label="Discount per night (optional)"><Input type="number" value={discount} onChange={e => setDiscount(e.target.value)} /></Field>
        <Field label="Notes"><Input value={notes} onChange={e => setNotes(e.target.value)} /></Field>
      </div>

      <div className="mt-5 flex items-center justify-between border-t border-border pt-4">
        <div className="text-sm text-muted">
          {nights} night{nights === 1 ? "" : "s"} · <span className="tnum font-semibold text-text">{naira(pickedTotal)}</span> estimated TRC
        </div>
        <Button size="lg" onClick={submit} disabled={busy}>{busy ? "Saving…" : "Save booking"}</Button>
      </div>
    </Drawer>
  );
}
