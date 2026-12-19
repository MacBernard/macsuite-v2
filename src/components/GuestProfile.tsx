import { useEffect, useState } from "react";
import { guestGet, guestUpdate, guestIdImageGet, guestIdImageSet, bookingGet, paymentRecord, profileGet, sessionUser, bookingExtend } from "../api";
import ScanIdDialog from "./ScanIdDialog";
import { Button } from "./ui/button";
import { DataTable, Td, Th } from "./ui/table";
import { Drawer } from "./ui/dialog";
import { StateAutocomplete } from "./StateAutocomplete";
import { Field, Input, Select } from "./ui/input";
import { Badge } from "./ui/badge";
import { naira, toKobo } from "../lib/utils";
import { BillSheet, InvoiceSheet, emptyProfile } from "./PrintDocs";
import { SendMailDialog } from "./MailDocs";
import type { BookingDetail, Profile } from "../lib/types";

// One guest-profile drawer shared by the guest book and the guest chart:
// the chart opens the same profile, which then links into the stay's own
// card for its actions. The profile is view-first; details and CRM stay
// editable for whoever the desk authorises.
export type GuestVisit = {
  id: string; code: string; status: string; checkIn: string; checkOut: string;
  nights: number; adults: number; rooms: string; paid: number;
  totalBills?: number; balance?: number;
};

export type GuestProfileData = {
  guest: {
    id: string; fullName: string; phone: string; email: string; address: string;
    idType: string; idNumber: string; notes: string; gender: string; state: string; country: string;
    vip: boolean; preferences: string;
    dateOfBirth?: string; idExpiry?: string; hasIdImage?: boolean; idImageMime?: string;
  };
  visits: GuestVisit[];
  totalVisits: number; totalNights: number; totalPaid: number;
  totalBills?: number; totalBalance?: number;
};

const STATUS_LABEL: Record<string, string> = {
  reserved: "Reserved", checked_in: "In house", checked_out: "Checked out", cancelled: "Cancelled"
};

export default function GuestProfile({ guestId, bookingId, onClose, onOpenStay }: {
  guestId: string | null;
  bookingId?: string | null;
  onClose: () => void;
  onOpenStay?: (bookingId: string) => void;
}) {
  const [data, setData] = useState<GuestProfileData | null>(null);
  const [crm, setCrm] = useState({ vip: false, preferences: "", notes: "" });
  const [editing, setEditing] = useState(false);
  const [detailForm, setDetailForm] = useState({
    fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", gender: "", state: "", country: "",
    dateOfBirth: "", idExpiry: ""
  });
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  // Scan ID stage A (Benedict, Dec 17 2026): the guest's ID document. The
  // dialog handles capture from the webcam, a file or a scanner; the stored
  // document previews inline right here.
  const [scanOpen, setScanOpen] = useState(false);
  const [idImage, setIdImage] = useState("");
  // Stay actions on this drawer when the caller knows which stay it is
  // (the guest chart passes the booking id; the guest book does not).
  const [stayDoc, setStayDoc] = useState<null | "bill" | "invoice">(null);
  const [stayDetail, setStayDetail] = useState<BookingDetail | null>(null);
  // Mail (correction list #6 items 2, 3): the stay's documents and the stay's
  // confirmation go out by email from this card.
  const [mailOpen, setMailOpen] = useState(false);
  const [confirmDetail, setConfirmDetail] = useState<BookingDetail | null>(null);
  const [mailMsg, setMailMsg] = useState("");
  const [stayProfile, setStayProfile] = useState<Profile | null>(null);
  const [stayBusy, setStayBusy] = useState(false);
  const [stayPayOpen, setStayPayOpen] = useState(false);
  const [stayPayConfirm, setStayPayConfirm] = useState(false);
  const [stayPay, setStayPay] = useState({ amount: "", category: "deposit", method: "cash", details: "" });
  const [stayPayMsg, setStayPayMsg] = useState("");
  const [stayExtendOpen, setStayExtendOpen] = useState(false);
  // Latches true when a stay panel opens and resets only when the drawer
  // closes, so the click that closes a document cannot also dismiss the
  // guest card through the drawer's outside-dismissal path.
  const [stayHold, setStayHold] = useState(false);
  const [stayNewCheckOut, setStayNewCheckOut] = useState("");
  const [stayExtendMsg, setStayExtendMsg] = useState("");

  const load = async (id: string) => {
    setError("");
    try {
      const p = (await guestGet(id)) as unknown as GuestProfileData;
      setData(p);
      setCrm({ vip: !!p.guest.vip, preferences: p.guest.preferences, notes: p.guest.notes });
      setEditing(false);
      setIdImage("");
      if (p.guest.hasIdImage && p.guest.idImageMime && p.guest.idImageMime !== "application/pdf") {
        // The preview is best effort: if it fails to load the section still
        // says a document is on file.
        try {
          const doc = (await guestIdImageGet(id)) as unknown as { mime: string; b64: string };
          if (doc.b64) setIdImage(`data:${doc.mime};base64,${doc.b64}`);
        } catch { /* best effort */ }
      }
    } catch (e) { setError(String(e)); }
  };

  useEffect(() => { if (guestId) load(guestId); else setData(null); }, [guestId]);

  useEffect(() => {
    setStayDoc(null); setStayPayOpen(false); setStayPayConfirm(false); setStayPayMsg("");
    setStayExtendOpen(false); setStayNewCheckOut(""); setStayExtendMsg(""); setStayHold(false);
    setStayDetail(null); setStayProfile(null);
    if (!bookingId) return;
    (async () => {
      try {
        setStayDetail((await bookingGet(bookingId)) as unknown as BookingDetail);
      } catch (e) { setError(String(e)); }
    })();
    (async () => {
      try { setStayProfile((await profileGet()) as unknown as Profile); } catch { setStayProfile(null); }
    })();
  }, [bookingId]);

  const recordStayPayment = async () => {
    if (!bookingId) return;
    setStayBusy(true); setError("");
    try {
      await paymentRecord({
        bookingId, category: stayPay.category, method: stayPay.method,
        amountKobo: toKobo(stayPay.amount), details: stayPay.details,
        paidAt: new Date().toISOString(), recordedBy: sessionUser() || "Reception"
      });
      setStayPayOpen(false); setStayPayConfirm(false); setStayPay({ amount: "", category: "deposit", method: "cash", details: "" });
      // The save must say so: name the amount recorded and the balance it
      // left behind (issue 7, Benedict Dec 15 2026).
      const fresh = (await bookingGet(bookingId)) as unknown as BookingDetail;
      setStayDetail(fresh);
      if (guestId) await load(guestId);
      const freshDeposits = (fresh.payments ?? []).filter(p => p.category === "deposit").reduce((t, p) => t + p.amountKobo, 0);
      const freshPayouts = (fresh.payments ?? []).filter(p => p.category === "payout").reduce((t, p) => t + p.amountKobo, 0);
      setStayPayMsg(`Payment of ${naira(toKobo(stayPay.amount))} recorded · balance now ${naira(fresh.bill.totalBills - freshDeposits + freshPayouts)}.`);
    } catch (e) { setError(String(e)); setStayPayMsg(""); }
    setStayBusy(false);
  };


  const extendStay = async () => {
    if (!bookingId || !stayDetail || !stayNewCheckOut || stayNewCheckOut <= stayDetail.checkOut) return;
    setStayBusy(true); setError("");
    try {
      await bookingExtend(bookingId, stayNewCheckOut);
      setStayExtendOpen(false);
      const fresh = (await bookingGet(bookingId)) as unknown as BookingDetail;
      setStayDetail(fresh);
      if (guestId) await load(guestId);
      // Issue 9 (Benedict, Dec 14): the save must say so, with the stay's
      // new check-out and the nights it now holds.
      setStayExtendMsg(`Check-out moved to ${fresh.checkOut} · the stay now holds ${fresh.nights} night${fresh.nights === 1 ? "" : "s"}.`);
      setStayNewCheckOut("");
    } catch (e) { setError(String(e)); setStayExtendMsg(""); }
    setStayBusy(false);
  };

  const startEdit = () => {
    if (!data) return;
    const g = data.guest;
    setDetailForm({ fullName: g.fullName, phone: g.phone, email: g.email, address: g.address, idType: g.idType, idNumber: g.idNumber, gender: g.gender, state: g.state, country: g.country, dateOfBirth: g.dateOfBirth ?? "", idExpiry: g.idExpiry ?? "" });
    setEditing(true);
  };

  const saveProfile = async () => {
    if (!data) return;
    setSaving(true);
    setError("");
    try {
      await guestUpdate({ id: data.guest.id, vip: crm.vip, preferences: crm.preferences, notes: crm.notes, ...(editing ? detailForm : {}) });
      await load(data.guest.id);
    } catch (e) { setError(String(e)); }
    setSaving(false);
  };

  const removeIdImage = async () => {
    if (!data) return;
    setError("");
    try {
      await guestIdImageSet(data.guest.id, "", "");
      setIdImage("");
      await load(data.guest.id);
    } catch (e) { setError(String(e)); }
  };

  // Escape closes the full-window document viewer.
  useEffect(() => {
    if (!stayDoc) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") setStayDoc(null); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [stayDoc]);

  const body = data ? (
        <div className="space-y-5">
          {error && <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div>}

          {bookingId && stayDetail && (() => {
            const pays = stayDetail.payments ?? [];
            const deposits = pays.filter(p => p.category === "deposit").reduce((t, p) => t + p.amountKobo, 0);
            const payouts = pays.filter(p => p.category === "payout").reduce((t, p) => t + p.amountKobo, 0);
            const balance = stayDetail.bill.totalBills - deposits + payouts;
            return (
              <div className="space-y-3">
                <div className="flex items-center justify-between">
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-muted">Stay · {stayDetail.code}</h3>
                  <span className="tnum text-xs text-muted">Balance {naira(balance)}</span>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button size="sm" variant={stayDoc === "bill" ? "primary" : "ghost"} className="min-w-32" onClick={() => { setStayPayOpen(false); setStayHold(true); setStayDoc(stayDoc === "bill" ? null : "bill"); }}>Guest bill</Button>
                  <Button size="sm" variant={stayDoc === "invoice" ? "primary" : "ghost"} className="min-w-32" onClick={() => { setStayPayOpen(false); setStayHold(true); setStayDoc(stayDoc === "invoice" ? null : "invoice"); }}>Guest invoice</Button>
                  <Button size="sm" variant={stayPayOpen ? "primary" : "ghost"} className="min-w-32" onClick={() => { setStayDoc(null); setStayPayMsg(""); setStayHold(true); setStayPayOpen(o => !o); }}>{stayPayOpen ? "Close payment" : "Make payment"}</Button>
                  <Button size="sm" variant={stayExtendOpen ? "primary" : "ghost"} className="min-w-32" onClick={() => { setStayDoc(null); setStayPayOpen(false); setStayPayMsg(""); setStayNewCheckOut(stayDetail ? stayDetail.checkOut : ""); setStayExtendMsg(""); setStayHold(true); setStayExtendOpen(o => !o); }}>Extend stay</Button>
                  {onOpenStay && (
                    <Button size="sm" variant="ghost" className="min-w-32" onClick={() => { onClose(); onOpenStay(bookingId); }}>Open in Bookings</Button>
                  )}
                </div>

                {stayPayMsg && (
                  <div className="rounded-[var(--radius-control)] border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{stayPayMsg}</div>
                )}

                {stayPayOpen && (
                  <div className="grid grid-cols-2 gap-3 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
                    <Field label="Amount (₦)" required>
                      <Input type="number" value={stayPay.amount} onChange={e => setStayPay(p => ({ ...p, amount: e.target.value }))} placeholder="0.00" />
                    </Field>
                    <Field label="Category" required>
                      <Select value={stayPay.category} onChange={e => setStayPay(p => ({ ...p, category: e.target.value }))}>
                        <option value="deposit">Deposit</option>
                        <option value="payout">Payout (refund to guest)</option>
                      </Select>
                    </Field>
                    <Field label="Method" required>
                      <Select value={stayPay.method} onChange={e => setStayPay(p => ({ ...p, method: e.target.value }))}>
                        <option value="cash">Cash</option>
                        <option value="pos">Point of Sale</option>
                        <option value="transfer">Transfer</option>
                      </Select>
                    </Field>
                    <Field label="Details (optional)">
                      <Input value={stayPay.details} onChange={e => setStayPay(p => ({ ...p, details: e.target.value }))} placeholder="Reference, teller number…" />
                    </Field>
                    <div className="col-span-2 flex justify-end">
                      <Button onClick={() => { if (!(parseFloat(stayPay.amount) > 0)) { setError("Enter the amount being paid."); return; } setStayPayConfirm(true); }} disabled={stayBusy}>{stayBusy ? "Saving…" : "Save payment"}</Button>
                    </div>
                  </div>
                )}

                {stayExtendMsg && (
                  <div className="rounded-[var(--radius-control)] border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{stayExtendMsg}</div>
                )}

                {stayExtendOpen && stayDetail && (
                  <div className="rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-4">
                    <h3 className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Extend stay</h3>
                    <div className="flex flex-wrap items-end gap-3">
                      <Field label="New check-out date" required>
                        <Input type="date" value={stayNewCheckOut} min={stayDetail.checkOut} onChange={e => setStayNewCheckOut(e.target.value)} />
                      </Field>
                      <Button onClick={extendStay} disabled={stayBusy || !stayNewCheckOut || stayNewCheckOut <= stayDetail.checkOut}>{stayBusy ? "Saving…" : "Save new check-out"}</Button>
                      <Button variant="ghost" onClick={() => { setStayExtendOpen(false); setStayNewCheckOut(stayDetail.checkOut); }}>Close</Button>
                    </div>
                    <p className="mt-2 text-xs text-muted">Current check-out {stayDetail.checkOut} · the extra nights take the same room and rate; the availability guard names the exact date if another booking holds one.</p>
                  </div>
                )}
              </div>
            );
          })()}

          <div className="flex items-center justify-between">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-muted">Guest details</h3>
            <Button variant="ghost" size="sm" onClick={() => (editing ? setEditing(false) : startEdit())}>
              {editing ? "Cancel edit" : "Edit details"}
            </Button>
          </div>
          {editing ? (
            <div className="grid grid-cols-2 gap-3">
              {([["fullName", "Full name"], ["phone", "Phone"], ["email", "Email"], ["address", "Address"], ["idType", "ID type"], ["idNumber", "ID number"], ["dateOfBirth", "Date of birth"], ["idExpiry", "ID expiry"], ["gender", "Gender"], ["state", "State"], ["country", "Country"]] as const).map(k => (
                <Field key={k[0]} label={k[1]}>
                  {k[0] === "gender" ? (
                    <Select value={detailForm[k[0]]} onChange={e => setDetailForm({ ...detailForm, [k[0]]: e.target.value })}>
                      <option value="">Select…</option>
                      <option value="Male">Male</option>
                      <option value="Female">Female</option>
                    </Select>
                  ) : k[0] === "state" ? (
                    <StateAutocomplete value={detailForm[k[0]]} onChange={v => setDetailForm({ ...detailForm, [k[0]]: v })} />
                  ) : k[0] === "dateOfBirth" || k[0] === "idExpiry" ? (
                    <Input type="date" value={detailForm[k[0]]} onChange={e => setDetailForm({ ...detailForm, [k[0]]: e.target.value })} />
                  ) : (
                    <Input value={detailForm[k[0]]} onChange={e => setDetailForm({ ...detailForm, [k[0]]: e.target.value })} />
                  )}
                </Field>
              ))}
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-x-6 gap-y-2 text-sm">
              <div><span className="text-muted">Phone: </span><span className="text-text">{data.guest.phone || "—"}</span></div>
              <div><span className="text-muted">Email: </span><span className="text-text">{data.guest.email || "—"}</span></div>
              <div><span className="text-muted">Address: </span><span className="text-text">{data.guest.address || "—"}</span></div>
              <div><span className="text-muted">ID: </span><span className="text-text">{[data.guest.idType, data.guest.idNumber].filter(Boolean).join(" ") || "—"}</span></div>
              <div><span className="text-muted">Gender: </span><span className="text-text">{data.guest.gender || "—"}</span></div>
              <div><span className="text-muted">State: </span><span className="text-text">{data.guest.state || "—"}</span></div>
              <div><span className="text-muted">Country: </span><span className="text-text">{data.guest.country || "—"}</span></div>
              <div><span className="text-muted">Date of birth: </span><span className="text-text">{data.guest.dateOfBirth || "—"}</span></div>
              <div><span className="text-muted">ID expiry: </span><span className="text-text">{data.guest.idExpiry || "—"}</span></div>
            </div>
          )}

          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-muted">ID document</h3>
              <Button variant="ghost" size="sm" onClick={() => setScanOpen(true)}>Scan ID</Button>
            </div>
            {data.guest.hasIdImage ? (
              <div className="flex items-start gap-4 rounded-[var(--radius-card)] border border-border bg-surface-2/60 p-3">
                {data.guest.idImageMime === "application/pdf" ? (
                  <div className="flex h-24 w-44 items-center justify-center rounded-[var(--radius-card)] border border-border bg-surface text-sm text-muted">PDF document on file</div>
                ) : idImage ? (
                  <img src={idImage} alt="Guest ID document" className="h-24 rounded-[var(--radius-card)] border border-border object-cover" />
                ) : (
                  <div className="flex h-24 w-44 items-center justify-center rounded-[var(--radius-card)] border border-border bg-surface text-sm text-muted">Loading document…</div>
                )}
                <div className="space-y-2">
                  <div className="text-xs text-muted">{data.guest.idImageMime === "application/pdf" ? "PDF" : data.guest.idImageMime || "document"}</div>
                  <Button variant="ghost" size="sm" onClick={removeIdImage}>Remove</Button>
                </div>
              </div>
            ) : (
              <p className="text-sm text-muted">No ID document on file. Use Scan ID to capture one from the webcam, a file or a scanner.</p>
            )}
          </div>

          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Visits</div>
              <div className="tnum mt-1 text-lg font-semibold text-text">{data.totalVisits}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Nights</div>
              <div className="tnum mt-1 text-lg font-semibold text-text">{data.totalNights}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Total charges</div>
              <div className="tnum mt-1 text-lg font-semibold text-text">{naira(data.totalBills ?? data.visits.reduce((t, v) => t + (v.totalBills ?? 0), 0))}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Total paid</div>
              <div className="tnum mt-1 text-lg font-semibold text-text">{naira(data.totalPaid)}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Outstanding</div>
              <div className="tnum mt-1 text-lg font-semibold text-text">{naira(Math.max(data.totalBalance ?? (data.visits.reduce((t, v) => t + (v.balance ?? 0), 0)), 0))}</div>
            </div>
          </div>

          <div className="space-y-3 border-t border-border pt-4">
            <div className="flex items-center gap-2">
              <input
                id="vip-flag"
                type="checkbox"
                checked={crm.vip}
                onChange={e => setCrm({ ...crm, vip: e.target.checked })}
                className="h-4 w-4 rounded border-border accent-[var(--brand)]"
              />
              <label htmlFor="vip-flag" className="text-sm font-medium text-text">VIP guest</label>
            </div>
            <Field label="Preferences" hint="Room choices, floor, breakfast, anything the front desk should honour.">
              <textarea
                value={crm.preferences}
                onChange={e => setCrm({ ...crm, preferences: e.target.value })}
                rows={2}
                className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-3 py-2 text-sm text-text placeholder:text-muted/60 focus:border-brand focus:outline-none"
              />
            </Field>
            <Field label="Notes">
              <textarea
                value={crm.notes}
                onChange={e => setCrm({ ...crm, notes: e.target.value })}
                rows={3}
                className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-3 py-2 text-sm text-text placeholder:text-muted/60 focus:border-brand focus:outline-none"
              />
            </Field>
            <div className="flex justify-end">
              <Button onClick={saveProfile} disabled={saving}>{saving ? "Saving…" : "Save profile"}</Button>
            </div>
          </div>

          <div>
            <h2 className="mb-2 text-sm font-semibold uppercase tracking-wider text-muted">Reservation and stay history</h2>
            {mailMsg && <p className="mb-2 text-xs text-danger">{mailMsg}</p>}
            <DataTable>
              <thead>
                <tr>
                  <Th>Code</Th>
                  <Th>Status</Th>
                  <Th>Check in</Th>
                  <Th>Check out</Th>
                  <Th className="w-16">Nights</Th>
                  <Th>Rooms</Th>
                  <Th className="text-right">Charges</Th>
                  <Th className="text-right">Paid</Th>
                  <Th className="text-right">Balance</Th>
                  <Th />
                </tr>
              </thead>
              <tbody>
                {data.visits.map(v => (
                  <tr key={v.id}>
                    <Td className="font-medium text-text">{v.code}</Td>
                    <Td><Badge tone={v.status}>{STATUS_LABEL[v.status] ?? v.status}</Badge></Td>
                    <Td className="text-sm text-muted">{v.checkIn}</Td>
                    <Td className="text-sm text-muted">{v.checkOut}</Td>
                    <Td className="tnum text-sm text-muted">{v.nights}</Td>
                    <Td className="text-sm text-muted">{v.rooms || "—"}</Td>
                    <Td className="tnum text-right text-sm text-text">{naira(v.totalBills ?? 0)}</Td>
                    <Td className="tnum text-right text-sm text-text">{naira(v.paid)}</Td>
                    <Td className={`tnum text-right text-sm font-medium ${(v.balance ?? 0) > 0 ? "text-danger" : "text-ok"}`}>{naira(Math.abs(v.balance ?? 0))}</Td>
                    <Td className="text-right">
                      {onOpenStay && (
                        <button className="text-xs text-brand hover:underline" onClick={() => onOpenStay(v.id)}>Open stay</button>
                      )}
                      <button className="ml-2 text-xs text-brand hover:underline" onClick={async () => { setMailMsg(""); try { setConfirmDetail((await bookingGet(v.id)) as BookingDetail); } catch (e) { setMailMsg(String(e)); } }}>Mail confirmation</button>
                    </Td>
                  </tr>
                ))}
                {data.visits.length === 0 && (
                  <tr><Td className="py-6 text-center text-sm text-muted" colSpan={10 as never}>No stays recorded yet.</Td></tr>
                )}
              </tbody>
            </DataTable>
          </div>
        </div>
  ) : (
    <p className="py-6 text-center text-sm text-muted">Loading profile…</p>
  );

  return (
    <>
    <Drawer
      open={!!guestId}
      onOpenChange={o => { if (!o) onClose(); }}
      title={data ? data.guest.fullName : ""}
      subtitle={data ? "Guest profile, history and preferences" : ""}
      width={stayDoc && stayDetail ? "max-w-6xl" : "max-w-xl"}
      holdOpen={stayHold}
    >
      {body}
      {stayPayConfirm && stayDetail && (
        <div className="fixed inset-0 z-50 grid place-items-center bg-black/40 p-4">
          <div className="w-full max-w-sm rounded-[var(--radius-card)] border border-border bg-surface p-5 shadow-lg">
            <h3 className="text-base font-semibold text-text">Confirm this payment</h3>
            <p className="mt-2 text-sm text-muted">
              Record <span className="tnum font-semibold text-text">{naira(toKobo(stayPay.amount || "0"))}</span> {stayPay.category === "deposit" ? "deposit" : "refund"} by {stayPay.method === "pos" ? "Point of Sale" : stayPay.method === "transfer" ? "Transfer" : "Cash"} for {data?.guest.fullName} ({stayDetail.code})?
            </p>
            <p className="mt-1 text-xs text-muted">Recorded by {sessionUser() || "Reception"}.</p>
            <div className="mt-4 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setStayPayConfirm(false)}>No</Button>
              <Button onClick={recordStayPayment} disabled={stayBusy}>Yes</Button>
            </div>
          </div>
        </div>
      )}
    </Drawer>

    <ScanIdDialog
      open={scanOpen}
      onClose={() => setScanOpen(false)}
      guestId={data?.guest.id ?? ""}
      onSaved={() => { if (guestId) load(guestId); }}
    />

    {/* The stay documents open exactly like the booking card's documents:
        the sheet takes the space to the LEFT of the card, the card stays
        open on the right, and nothing is ever replaced by the document. */}
    {stayDoc && stayDetail && (
      <div className="pointer-events-auto fixed inset-0 z-[70] grid h-screen grid-cols-[minmax(0,1fr)_minmax(0,36rem)] overflow-hidden bg-surface">
        <div className="flex min-w-0 flex-col overflow-hidden bg-surface">
          <div className="no-print flex items-center justify-between gap-2 border-b border-border px-4 py-2">
            <span className="text-sm font-semibold text-text">
              {stayDoc === "bill" ? "Guest bill" : "Guest invoice"} · {stayDetail.code}
            </span>
            <div className="flex items-center gap-2">
              <Button size="sm" onClick={() => window.print()}>Print</Button>
              <Button size="sm" variant="ghost" onClick={() => setMailOpen(true)}>Mail</Button>
              <Button size="sm" variant="ghost" onClick={() => setStayDoc(null)}>Close document</Button>
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto bg-brand-hover/10 p-4">
            {stayDoc === "bill" && <BillSheet detail={stayDetail} profile={stayProfile ?? emptyProfile} />}
            {stayDoc === "invoice" && <InvoiceSheet detail={stayDetail} profile={stayProfile ?? emptyProfile} />}
          </div>
        </div>
        <div className="relative flex min-h-0 flex-col border-l border-border bg-surface">
          <button type="button" aria-label="Close" title="Close" onClick={onClose} className="absolute right-4 top-4 z-10 rounded-[var(--radius-control)] border border-border bg-surface p-2 text-muted hover:bg-surface-2 hover:text-text">
            <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M18 6 6 18" /><path d="m6 6 12 12" /></svg>
          </button>
          <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
            {body}
          </div>
        </div>
      </div>
    )}
      {stayDetail && <SendMailDialog open={mailOpen} onClose={() => setMailOpen(false)} detail={stayDetail} profile={stayProfile ?? emptyProfile} kind={stayDoc ?? "bill"} />}
      {confirmDetail && <SendMailDialog open onClose={() => setConfirmDetail(null)} detail={confirmDetail} profile={stayProfile ?? emptyProfile} kind="confirmation" />}
    </>
  );
}
