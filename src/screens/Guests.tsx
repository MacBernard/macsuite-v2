import { useEffect, useMemo, useState } from "react";
import { guestsList, guestAdd, guestGet, guestUpdate } from "../api";
import { getCoreRowModel, getFilteredRowModel, useReactTable, type ColumnDef } from "@tanstack/react-table";
import { Button } from "../components/ui/button";
import { DataTable, Td, Th } from "../components/ui/table";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { Badge } from "../components/ui/badge";
import { naira } from "../lib/utils";
import type { Guest } from "../lib/types";

// Guests (proposal 3.5): the guest book plus the CRM drawer. Every profile
// carries their history: past visits, what they paid across those visits,
// stay patterns, VIP flag and preferences.

const EMPTY = { fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", gender: "", state: "", country: "Nigeria", notes: "" };

type Visit = {
  id: string; code: string; status: string; checkIn: string; checkOut: string;
  nights: number; adults: number; rooms: string; paid: number;
};

type GuestProfile = {
  guest: {
    id: string; fullName: string; phone: string; email: string; address: string;
    idType: string; idNumber: string; notes: string; gender: string; state: string; country: string;
    vip: boolean; preferences: string;
  };
  visits: Visit[];
  totalVisits: number; totalNights: number; totalPaid: number;
};

export default function Guests() {
  const [rows, setRows] = useState<Guest[]>([]);
  const [filter, setFilter] = useState("");
  const [showAdd, setShowAdd] = useState(false);
  const [form, setForm] = useState({ ...EMPTY });
  const [error, setError] = useState("");

  const [profile, setProfile] = useState<GuestProfile | null>(null);
  const [crm, setCrm] = useState({ vip: false, preferences: "", notes: "" });
  // Every detail collected at check-in is editable from the profile drawer.
  const [editing, setEditing] = useState(false);
  const [detailForm, setDetailForm] = useState({ ...EMPTY });
  const [saving, setSaving] = useState(false);

  const load = async (q = "") => setRows((await guestsList(q)) as Guest[]);
  useEffect(() => { load(""); }, []);

  useEffect(() => {
    const t = setTimeout(() => { if (filter.trim().length >= 2) load(filter); }, 250);
    return () => clearTimeout(t);
  }, [filter]);

  const columns = useMemo<ColumnDef<Guest>[]>(() => [
    { accessorKey: "fullName", header: "Name" },
    { accessorKey: "phone", header: "Phone" },
    { accessorKey: "email", header: "Email" },
    { id: "id", accessorFn: r => [r.idType, r.idNumber].filter(Boolean).join(" "), header: "ID" },
    { accessorKey: "address", header: "Address" },
    { id: "vip", accessorFn: r => (r.vip ? "VIP" : ""), header: "VIP" },
    { id: "actions", header: "", enableSorting: false }
  ], []);
  const table = useReactTable({
    data: rows, columns,
    state: { globalFilter: filter }, onGlobalFilterChange: setFilter,
    getCoreRowModel: getCoreRowModel(), getFilteredRowModel: getFilteredRowModel()
  });

  const save = async () => {
    setError("");
    try {
      await guestAdd(form);
      setForm({ ...EMPTY });
      setShowAdd(false);
      await load(filter);
    } catch (e) { setError(String(e)); }
  };

  const openProfile = async (g: Guest) => {
    setError("");
    try {
      const p = (await guestGet(g.id)) as unknown as GuestProfile;
      setProfile(p);
      setCrm({ vip: !!p.guest.vip, preferences: p.guest.preferences, notes: p.guest.notes });
      setEditing(false);
    } catch (e) { setError(String(e)); }
  };

  const startEdit = () => {
    if (!profile) return;
    const g = profile.guest;
    setDetailForm({ fullName: g.fullName, phone: g.phone, email: g.email, address: g.address, idType: g.idType, idNumber: g.idNumber, gender: g.gender, state: g.state, country: g.country, notes: g.notes });
    setEditing(true);
  };

  const saveProfile = async () => {
    if (!profile) return;
    setSaving(true);
    setError("");
    try {
      await guestUpdate({ id: profile.guest.id, vip: crm.vip, preferences: crm.preferences, notes: crm.notes, ...(editing ? detailForm : {}) });
      const p = (await guestGet(profile.guest.id)) as unknown as GuestProfile;
      setProfile(p);
      setCrm({ vip: !!p.guest.vip, preferences: p.guest.preferences, notes: p.guest.notes });
      setEditing(false);
      await load(filter);
    } catch (e) { setError(String(e)); }
    setSaving(false);
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold text-text">Guests</h1>
          <p className="text-sm text-muted">The guest book. Open a profile for their history, spend and preferences.</p>
        </div>
        <Button onClick={() => { setError(""); setShowAdd(true); }}>Add guest</Button>
      </div>

      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}

      <DataTable>
        <thead>
          <tr>
            <Th>Name</Th>
            <Th>Phone</Th>
            <Th>Email</Th>
            <Th>ID</Th>
            <Th>Address</Th>
            <Th className="w-16">VIP</Th>
            <Th className="w-24 text-right" />
          </tr>
        </thead>
        <tbody>
          {table.getRowModel().rows.map(row => {
            const g = row.original;
            return (
              <tr key={g.id}>
                <Td className="font-medium text-text">{g.fullName}</Td>
                <Td className="text-sm text-muted">{g.phone || "—"}</Td>
                <Td className="text-sm text-muted">{g.email || "—"}</Td>
                <Td className="text-sm text-muted">{[g.idType, g.idNumber].filter(Boolean).join(" ") || "—"}</Td>
                <Td className="text-sm text-muted">{g.address || "—"}</Td>
                <Td>{g.vip ? <Badge tone="checked_in">VIP</Badge> : <span className="text-muted">—</span>}</Td>
                <Td className="text-right">
                  <Button variant="ghost" size="sm" onClick={() => openProfile(g)}>Profile</Button>
                </Td>
              </tr>
            );
          })}
        </tbody>
      </DataTable>

      <Drawer
        open={showAdd}
        onOpenChange={setShowAdd}
        title="Add guest"
        subtitle="The details the front desk captures at booking time."
      >
        <div className="space-y-4">
          {(["fullName", "phone", "email", "address", "idType", "idNumber", "gender", "state", "country", "notes"] as const).map(k => (
            <Field key={k} label={k === "fullName" ? "Full name" : k === "idType" ? "ID type" : k === "idNumber" ? "ID number" : k === "gender" ? "Gender" : k === "state" ? "State" : k === "country" ? "Country" : k.charAt(0).toUpperCase() + k.slice(1)}>
              {k === "gender" ? (
                <Select value={form[k]} onChange={e => setForm({ ...form, [k]: e.target.value })}>
                  <option value="">Select…</option>
                  <option value="Male">Male</option>
                  <option value="Female">Female</option>
                </Select>
              ) : (
                <Input value={form[k]} onChange={e => setForm({ ...form, [k]: e.target.value })} placeholder={k === "country" ? "Nigeria" : undefined} />
              )}
            </Field>
          ))}
          {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setShowAdd(false)}>Cancel</Button>
            <Button onClick={save}>Save guest</Button>
          </div>
        </div>
      </Drawer>

      <Drawer
        open={!!profile}
        onOpenChange={o => { if (!o) setProfile(null); }}
        title={profile ? profile.guest.fullName : ""}
        subtitle={profile ? "Guest profile, history and preferences" : ""}
        width="max-w-2xl"
      >
        {profile ? (
          <div className="space-y-5">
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
              <div><span className="text-muted">Phone: </span><span className="text-text">{profile.guest.phone || "—"}</span></div>
              <div><span className="text-muted">Email: </span><span className="text-text">{profile.guest.email || "—"}</span></div>
              <div><span className="text-muted">Address: </span><span className="text-text">{profile.guest.address || "—"}</span></div>
              <div><span className="text-muted">ID: </span><span className="text-text">{[profile.guest.idType, profile.guest.idNumber].filter(Boolean).join(" ") || "—"}</span></div>
              <div><span className="text-muted">Gender: </span><span className="text-text">{profile.guest.gender || "—"}</span></div>
              <div><span className="text-muted">State: </span><span className="text-text">{profile.guest.state || "—"}</span></div>
              <div><span className="text-muted">Country: </span><span className="text-text">{profile.guest.country || "—"}</span></div>
            </div>
            )}

            <div className="grid grid-cols-3 gap-3">
              <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
                <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Visits</div>
                <div className="mt-1 text-xl font-semibold text-text">{profile.totalVisits}</div>
              </div>
              <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
                <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Nights</div>
                <div className="mt-1 text-xl font-semibold text-text">{profile.totalNights}</div>
              </div>
              <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
                <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Total paid</div>
                <div className="mt-1 text-xl font-semibold text-text tnum">{naira(profile.totalPaid)}</div>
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
              <h2 className="mb-2 text-sm font-semibold uppercase tracking-wider text-muted">Visit history</h2>
              <DataTable>
                <thead>
                  <tr>
                    <Th>Code</Th>
                    <Th>Status</Th>
                    <Th>Check in</Th>
                    <Th>Check out</Th>
                    <Th className="w-16">Nights</Th>
                    <Th>Rooms</Th>
                    <Th className="text-right">Paid</Th>
                  </tr>
                </thead>
                <tbody>
                  {profile.visits.map(v => (
                    <tr key={v.id}>
                      <Td className="font-medium text-text">{v.code}</Td>
                      <Td><Badge tone={v.status}>{v.status === "checked_in" ? "In house" : v.status === "checked_out" ? "Checked out" : v.status === "reserved" ? "Reserved" : "Cancelled"}</Badge></Td>
                      <Td className="text-sm text-muted">{v.checkIn}</Td>
                      <Td className="text-sm text-muted">{v.checkOut}</Td>
                      <Td className="tnum text-sm text-muted">{v.nights}</Td>
                      <Td className="text-sm text-muted">{v.rooms || "—"}</Td>
                      <Td className="tnum text-right text-sm font-medium text-text">{naira(v.paid)}</Td>
                    </tr>
                  ))}
                  {profile.visits.length === 0 && (
                    <tr><Td className="py-6 text-center text-sm text-muted" colSpan={7 as never}>No stays recorded yet.</Td></tr>
                  )}
                </tbody>
              </DataTable>
            </div>
          </div>
        ) : null}
      </Drawer>
    </div>
  );
}
