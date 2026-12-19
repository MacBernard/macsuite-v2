import { useEffect, useState } from "react";
import { guestsList, guestAdd } from "../api";
import { getCoreRowModel, getFilteredRowModel, useReactTable, type ColumnDef } from "@tanstack/react-table";
import { Button } from "../components/ui/button";
import { DataTable, Td, Th } from "../components/ui/table";
import { Drawer } from "../components/ui/dialog";
import { StateAutocomplete } from "../components/StateAutocomplete";
import { Field, Input, Select } from "../components/ui/input";
import { Badge } from "../components/ui/badge";
import GuestProfile from "../components/GuestProfile";
import type { Guest } from "../lib/types";

// Guests (proposal 3.5): the guest book. Every profile is the shared
// GuestProfile drawer: details, spend, CRM (VIP, preferences, notes) and
// the full visit history, with a link into each stay's own card.

const EMPTY = { fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", gender: "", state: "", country: "Nigeria", notes: "" };

export default function Guests() {
  const [rows, setRows] = useState<Guest[]>([]);
  const [filter, setFilter] = useState("");
  const [showAdd, setShowAdd] = useState(false);
  const [form, setForm] = useState({ ...EMPTY });
  const [error, setError] = useState("");
  const [profileId, setProfileId] = useState<string | null>(null);

  const load = async (q = "") => setRows((await guestsList(q)) as Guest[]);
  useEffect(() => { load(""); }, []);

  useEffect(() => {
    const t = setTimeout(() => { if (filter.trim().length >= 2) load(filter); }, 250);
    return () => clearTimeout(t);
  }, [filter]);

  const columns = [
    { accessorKey: "fullName", header: "Name" },
    { accessorKey: "phone", header: "Phone" },
    { accessorKey: "email", header: "Email" },
    { id: "id", accessorFn: (r: Guest) => [r.idType, r.idNumber].filter(Boolean).join(" "), header: "ID" },
    { accessorKey: "address", header: "Address" },
    { id: "vip", accessorFn: (r: Guest) => (r.vip ? "VIP" : ""), header: "VIP" },
    { id: "actions", header: "", enableSorting: false }
  ] as unknown as ColumnDef<Guest>[];
  const table = useReactTable({
    data: rows, columns,
    state: { globalFilter: filter }, onGlobalFilterChange: setFilter,
    getCoreRowModel: getCoreRowModel(), getFilteredRowModel: getFilteredRowModel()
  });

  const save = async () => {
    setError("");
    if (!form.fullName.trim() || !form.phone.trim() || !form.address.trim()) { setError("The guest's full name, phone number and address are required."); return; }
    try {
      await guestAdd(form);
      setForm({ ...EMPTY });
      setShowAdd(false);
      await load(filter);
    } catch (e) { setError(String(e)); }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold text-text">Guests</h1>
          <p className="text-sm text-muted">The guest book. Click a guest to open their profile, history and preferences.</p>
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
              <tr key={g.id} className="cursor-pointer hover:bg-brand-hover/10" onClick={() => setProfileId(g.id)} title="Open the guest's profile">
                <Td className="font-medium text-text">{g.fullName}</Td>
                <Td className="text-sm text-muted">{g.phone || "—"}</Td>
                <Td className="text-sm text-muted">{g.email || "—"}</Td>
                <Td className="text-sm text-muted">{[g.idType, g.idNumber].filter(Boolean).join(" ") || "—"}</Td>
                <Td className="text-sm text-muted">{g.address || "—"}</Td>
                <Td>{g.vip ? <Badge tone="checked_in">VIP</Badge> : <span className="text-muted">—</span>}</Td>
                <Td className="text-right">
                  <Button variant="ghost" size="sm" onClick={e => { e.stopPropagation(); setProfileId(g.id); }}>Profile</Button>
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
            <Field key={k} required={k === "fullName" || k === "phone" || k === "address"} label={k === "fullName" ? "Full name" : k === "idType" ? "ID type" : k === "idNumber" ? "ID number" : k === "gender" ? "Gender" : k === "state" ? "State" : k === "country" ? "Country" : k.charAt(0).toUpperCase() + k.slice(1)}>
              {k === "gender" ? (
                <Select value={form[k]} onChange={e => setForm({ ...form, [k]: e.target.value })}>
                  <option value="">Select…</option>
                  <option value="Male">Male</option>
                  <option value="Female">Female</option>
                </Select>
              ) : k === "state" ? (
                <StateAutocomplete value={form[k]} onChange={v => setForm({ ...form, [k]: v })} />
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

      <GuestProfile guestId={profileId} onClose={() => setProfileId(null)} />
    </div>
  );
}
