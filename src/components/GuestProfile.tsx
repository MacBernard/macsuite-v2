import { useEffect, useState } from "react";
import { guestGet, guestUpdate } from "../api";
import { Button } from "./ui/button";
import { DataTable, Td, Th } from "./ui/table";
import { Drawer } from "./ui/dialog";
import { Field, Input, Select } from "./ui/input";
import { Badge } from "./ui/badge";
import { naira } from "../lib/utils";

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
  };
  visits: GuestVisit[];
  totalVisits: number; totalNights: number; totalPaid: number;
  totalBills?: number; totalBalance?: number;
};

const STATUS_LABEL: Record<string, string> = {
  reserved: "Reserved", checked_in: "In house", checked_out: "Checked out", cancelled: "Cancelled"
};

export default function GuestProfile({ guestId, onClose, onOpenStay }: {
  guestId: string | null;
  onClose: () => void;
  onOpenStay?: (bookingId: string) => void;
}) {
  const [data, setData] = useState<GuestProfileData | null>(null);
  const [crm, setCrm] = useState({ vip: false, preferences: "", notes: "" });
  const [editing, setEditing] = useState(false);
  const [detailForm, setDetailForm] = useState({
    fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", gender: "", state: "", country: ""
  });
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);

  const load = async (id: string) => {
    setError("");
    try {
      const p = (await guestGet(id)) as unknown as GuestProfileData;
      setData(p);
      setCrm({ vip: !!p.guest.vip, preferences: p.guest.preferences, notes: p.guest.notes });
      setEditing(false);
    } catch (e) { setError(String(e)); }
  };

  useEffect(() => { if (guestId) load(guestId); else setData(null); }, [guestId]);

  const startEdit = () => {
    if (!data) return;
    const g = data.guest;
    setDetailForm({ fullName: g.fullName, phone: g.phone, email: g.email, address: g.address, idType: g.idType, idNumber: g.idNumber, gender: g.gender, state: g.state, country: g.country });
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

  return (
    <Drawer
      open={!!guestId}
      onOpenChange={o => { if (!o) onClose(); }}
      title={data ? data.guest.fullName : ""}
      subtitle={data ? "Guest profile, history and preferences" : ""}
      width="max-w-2xl"
    >
      {data ? (
        <div className="space-y-5">
          {error && <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div>}

          <div className="flex items-center justify-between">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-muted">Guest details</h3>
            <Button variant="ghost" size="sm" onClick={() => (editing ? setEditing(false) : startEdit())}>
              {editing ? "Cancel edit" : "Edit details"}
            </Button>
          </div>
          {editing ? (
            <div className="grid grid-cols-2 gap-3">
              {([["fullName", "Full name"], ["phone", "Phone"], ["email", "Email"], ["address", "Address"], ["idType", "ID type"], ["idNumber", "ID number"], ["gender", "Gender"], ["state", "State"], ["country", "Country"]] as const).map(k => (
                <Field key={k[0]} label={k[1]}>
                  {k[0] === "gender" ? (
                    <Select value={detailForm[k[0]]} onChange={e => setDetailForm({ ...detailForm, [k[0]]: e.target.value })}>
                      <option value="">Select…</option>
                      <option value="Male">Male</option>
                      <option value="Female">Female</option>
                    </Select>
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
            </div>
          )}

          <div className="grid grid-cols-3 gap-3 sm:grid-cols-5">
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Visits</div>
              <div className="tnum mt-1 text-xl font-semibold text-text">{data.totalVisits}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Nights</div>
              <div className="tnum mt-1 text-xl font-semibold text-text">{data.totalNights}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Total charges</div>
              <div className="tnum mt-1 text-xl font-semibold text-text">{naira(data.totalBills ?? data.visits.reduce((t, v) => t + (v.totalBills ?? 0), 0))}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Total paid</div>
              <div className="tnum mt-1 text-xl font-semibold text-text">{naira(data.totalPaid)}</div>
            </div>
            <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
              <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Outstanding</div>
              <div className="tnum mt-1 text-xl font-semibold text-text">{naira(Math.max(data.totalBalance ?? (data.visits.reduce((t, v) => t + (v.balance ?? 0), 0)), 0))}</div>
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
      )}
    </Drawer>
  );
}
