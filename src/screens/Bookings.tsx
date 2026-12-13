import { useEffect, useState } from "react";
import {
  bookingsList, bookingCreate, bookingGet, bookingCheckIn, bookingCheckOut, bookingCancel,
  roomsBoard, guestsList, naira, todayStr, addDays
} from "../api";

const STATUS_LABEL: Record<string, string> = {
  reserved: "Reserved", checked_in: "Checked in", checked_out: "Checked out", cancelled: "Cancelled"
};

export default function Bookings() {
  const [rows, setRows] = useState<any[]>([]);
  const [status, setStatus] = useState("");
  const [detail, setDetail] = useState<any | null>(null);
  const [showNew, setShowNew] = useState(false);
  const [error, setError] = useState("");

  const load = async () => setRows((await bookingsList(status, "")) as any[]);
  useEffect(() => { load(); }, [status]);

  const open = async (id: number) => setDetail((await bookingGet(id)) as any);

  const act = async (fn: () => Promise<any>, id: number) => {
    setError("");
    try {
      await fn();
      await open(id);
      await load();
    } catch (e: any) { setError(String(e)); }
  };

  return (
    <div>
      <div className="toolbar">
        <select value={status} onChange={e => setStatus(e.target.value)}>
          <option value="">All statuses</option>
          {Object.entries(STATUS_LABEL).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
        </select>
        <button className="primary" onClick={() => setShowNew(true)}>New booking</button>
      </div>
      {error && <div className="error">{error}</div>}
      <table className="data">
        <thead><tr><th>Code</th><th>Guest</th><th>Source</th><th>Check in</th><th>Check out</th><th>Nights</th><th>Rooms</th><th>Status</th></tr></thead>
        <tbody>
          {rows.map(r => (
            <tr key={r.id} className="click" onClick={() => open(r.id)}>
              <td>{r.code}</td><td>{r.guestName}</td><td>{r.source === "walk_in" ? "Walk-in" : "Reservation"}</td>
              <td>{r.checkIn}</td><td>{r.checkOut}</td><td>{r.nights}</td><td>{r.roomCount}</td>
              <td><span className={`pill st-${r.status}`}>{STATUS_LABEL[r.status]}</span></td>
            </tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={8} className="hint">No bookings yet.</td></tr>}
        </tbody>
      </table>

      {showNew && <NewBooking onClose={() => setShowNew(false)} onSaved={async (id: number) => { setShowNew(false); await load(); open(id); }} />}

      {detail && (
        <div className="overlay" onClick={() => setDetail(null)}>
          <div className="drawer" onClick={e => e.stopPropagation()}>
            <div className="drawer-head">
              <div>
                <div className="drawer-title">{detail.code} · {detail.guestName}</div>
                <div className="hint">{STATUS_LABEL[detail.status]} · {detail.checkIn} to {detail.checkOut} · {detail.nights} night(s) · {detail.guestPhone || "no phone"}</div>
              </div>
              <button className="ghost" onClick={() => setDetail(null)}>Close</button>
            </div>
            {error && <div className="error">{error}</div>}

            <h3>Rooms</h3>
            <table className="data">
              <thead><tr><th>Room</th><th>Type</th><th>Rate/night</th></tr></thead>
              <tbody>{(detail.rooms || []).map((r: any, i: number) => (
                <tr key={i}><td>{r.room}</td><td>{r.type}</td><td>{naira(r.rate)}</td></tr>
              ))}</tbody>
            </table>

            <h3>Bill (VAT-inclusive rates, discount per night, VAT by division)</h3>
            <table className="data">
              <thead><tr><th>Line</th><th>Nights</th><th>Per night net</th><th>VAT 7.5%</th><th>Per night gross</th><th>Line total</th></tr></thead>
              <tbody>{(detail.bill?.lines || []).map((l: any, i: number) => (
                <tr key={i}>
                  <td>{l.room} ({l.type}){detail.bill.discountPerNight > 0 ? ` · discount ${naira(detail.bill.discountPerNight)}/night` : ""}</td>
                  <td>{l.nights}</td>
                  <td>{naira(l.perNightNet)}</td>
                  <td>{naira(l.perNightVat)}</td>
                  <td>{naira(l.perNightGross)}</td>
                  <td>{naira(l.lineTotal)}</td>
                </tr>
              ))}</tbody>
            </table>
            <div className="trc">TRC (Total Room Charges): <b>{naira(detail.bill?.trc ?? 0)}</b></div>

            {(detail.keycards || []).length > 0 && (
              <>
                <h3>Keycards</h3>
                <table className="data">
                  <thead><tr><th>Room</th><th>Card code</th><th>Status</th><th>Issued</th><th>Deactivated</th></tr></thead>
                  <tbody>{detail.keycards.map((k: any) => (
                    <tr key={k.id}>
                      <td>{k.room}</td><td>{k.cardCode}</td>
                      <td><span className={`pill st-${k.status === "active" ? "checked_in" : "checked_out"}`}>{k.status}</span></td>
                      <td>{k.issuedAt}</td><td>{k.deactivatedAt || "-"}</td>
                    </tr>
                  ))}</tbody>
                </table>
              </>
            )}

            <div className="drawer-actions">
              {detail.status === "reserved" && (
                <>
                  <button className="primary" onClick={() => act(() => bookingCheckIn(detail.id), detail.id)}>Check in</button>
                  <button className="ghost" onClick={() => act(() => bookingCancel(detail.id), detail.id)}>Cancel booking</button>
                </>
              )}
              {detail.status === "checked_in" && (
                <button className="primary" onClick={() => act(() => bookingCheckOut(detail.id), detail.id)}>Check out</button>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function NewBooking({ onClose, onSaved }: { onClose: () => void; onSaved: (id: number) => void }) {
  const [source, setSource] = useState("walk_in");
  const [guestMode, setGuestMode] = useState<"new" | "existing">("new");
  const [guestQ, setGuestQ] = useState("");
  const [guestHits, setGuestHits] = useState<any[]>([]);
  const [guestId, setGuestId] = useState<number | null>(null);
  const [guest, setGuest] = useState({ fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "" });
  const [checkIn, setCheckIn] = useState(todayStr());
  const [checkOut, setCheckOut] = useState(addDays(todayStr(), 1));
  const [board, setBoard] = useState<any[]>([]);
  const [picked, setPicked] = useState<Record<number, number>>({});
  const [discount, setDiscount] = useState(0);
  const [notes, setNotes] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => { (async () => setBoard((await roomsBoard()) as any[]))(); }, []);
  useEffect(() => {
    (async () => setGuestHits(guestQ.trim().length >= 2 ? (await guestsList(guestQ)) as any[] : []))();
  }, [guestQ]);

  const selectable = board.filter(r => r.state === "available" || r.state === "dirty");
  const toggleRoom = (r: any) => {
    setPicked(p => {
      const n = { ...p };
      if (n[r.id] !== undefined) delete n[r.id]; else n[r.id] = r.rate;
      return n;
    });
  };

  const submit = async () => {
    setError("");
    if (guestMode === "new" && !guest.fullName.trim()) { setError("Guest name is required."); return; }
    if (guestMode === "existing" && !guestId) { setError("Pick an existing guest."); return; }
    const roomIds = Object.keys(picked).map(Number);
    if (roomIds.length === 0) { setError("Pick at least one room."); return; }
    setBusy(true);
    try {
      const payload: any = {
        source, checkIn, checkOut,
        rooms: roomIds.map(id => ({ roomId: id, rate: picked[id] })),
        discountPerNight: discount, notes,
        createdBy: "Reception",
        checkInNow: source === "walk_in"
      };
      if (guestMode === "existing") payload.guestId = guestId; else payload.guest = guest;
      const res: any = await bookingCreate(payload);
      onSaved(res.id);
    } catch (e: any) { setError(String(e)); setBusy(false); }
  };

  return (
    <div className="overlay" onClick={onClose}>
      <div className="drawer wide" onClick={e => e.stopPropagation()}>
        <div className="drawer-head">
          <div className="drawer-title">New booking</div>
          <button className="ghost" onClick={onClose}>Close</button>
        </div>
        {error && <div className="error">{error}</div>}

        <div className="form-grid">
          <label>Source
            <select value={source} onChange={e => setSource(e.target.value)}>
              <option value="walk_in">Walk-in (check in now)</option>
              <option value="reservation">Reservation (holds the room)</option>
            </select>
          </label>
          <label>Guest
            <select value={guestMode} onChange={e => setGuestMode(e.target.value as any)}>
              <option value="new">New guest</option>
              <option value="existing">Existing guest</option>
            </select>
          </label>
        </div>

        {guestMode === "existing" ? (
          <>
            <label>Search guests (name, phone or email)<input value={guestQ} onChange={e => setGuestQ(e.target.value)} placeholder="Type at least 2 characters" /></label>
            <div className="guest-hits">
              {guestHits.map(g => (
                <button key={g.id} className={guestId === g.id ? "ghost picked" : "ghost"} onClick={() => setGuestId(g.id)}>
                  {g.fullName} {g.phone ? `· ${g.phone}` : ""}
                </button>
              ))}
              {guestQ.trim().length >= 2 && guestHits.length === 0 && <span className="hint">No match yet.</span>}
            </div>
          </>
        ) : (
          <div className="form-grid">
            <label>Full name<input value={guest.fullName} onChange={e => setGuest({ ...guest, fullName: e.target.value })} /></label>
            <label>Phone<input value={guest.phone} onChange={e => setGuest({ ...guest, phone: e.target.value })} /></label>
            <label>Email<input value={guest.email} onChange={e => setGuest({ ...guest, email: e.target.value })} /></label>
            <label>Address<input value={guest.address} onChange={e => setGuest({ ...guest, address: e.target.value })} /></label>
            <label>ID type<input value={guest.idType} onChange={e => setGuest({ ...guest, idType: e.target.value })} placeholder="NIN, Passport, Driver's licence" /></label>
            <label>ID number<input value={guest.idNumber} onChange={e => setGuest({ ...guest, idNumber: e.target.value })} /></label>
          </div>
        )}

        <div className="form-grid">
          <label>Check in<input type="date" value={checkIn} onChange={e => setCheckIn(e.target.value)} /></label>
          <label>Check out<input type="date" value={checkOut} onChange={e => setCheckOut(e.target.value)} /></label>
        </div>

        <h3>Pick rooms</h3>
        <div className="room-pick">
          {selectable.map(r => (
            <button key={r.id} className={picked[r.id] !== undefined ? "ghost picked" : "ghost"} onClick={() => toggleRoom(r)}>
              {r.number} · {r.type} · {naira(r.rate)}
            </button>
          ))}
          {selectable.length === 0 && <span className="hint">No rooms free. Free one up in Rooms first.</span>}
        </div>

        <div className="form-grid">
          <label>Discount per night (optional)<input type="number" value={discount} onChange={e => setDiscount(Number(e.target.value))} /></label>
          <label>Notes<input value={notes} onChange={e => setNotes(e.target.value)} /></label>
        </div>

        <div className="drawer-actions">
          <button className="primary" onClick={submit} disabled={busy}>{busy ? "Saving…" : "Save booking"}</button>
        </div>
      </div>
    </div>
  );
}
