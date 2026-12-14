import { useEffect, useMemo, useState } from "react";
import { guestsList, guestAdd } from "../api";
import { getCoreRowModel, getFilteredRowModel, useReactTable, type ColumnDef } from "@tanstack/react-table";
import { Button } from "../components/ui/button";
import { DataTable, Td, Th } from "../components/ui/table";
import { Drawer } from "../components/ui/dialog";
import { Field, Input } from "../components/ui/input";
import type { Guest } from "../lib/types";

const EMPTY = { fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", notes: "" };

export default function Guests() {
  const [rows, setRows] = useState<Guest[]>([]);
  const [filter, setFilter] = useState("");
  const [showAdd, setShowAdd] = useState(false);
  const [form, setForm] = useState({ ...EMPTY });
  const [error, setError] = useState("");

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
    { accessorKey: "address", header: "Address" }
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

  return (
    <div>
      <div className="mb-3 flex items-center gap-3">
        <Input value={filter} onChange={e => setFilter(e.target.value)} placeholder="Search name, phone or email" className="max-w-xs" />
        <Button className="ml-auto" onClick={() => setShowAdd(true)}>New guest</Button>
      </div>

      <DataTable>
        <thead>
          {table.getHeaderGroups().map(hg => (
            <tr key={hg.id}>{hg.headers.map(h => <Th key={h.id}>{String(h.column.columnDef.header)}</Th>)}</tr>
          ))}
        </thead>
        <tbody>
          {table.getRowModel().rows.map(row => (
            <tr key={row.id} className="hover:bg-brand-soft">
              {row.getVisibleCells().map(c => <Td key={c.id}>{String(c.getValue() ?? "")}</Td>)}
            </tr>
          ))}
          {table.getRowModel().rows.length === 0 && <tr><td colSpan={5} className="px-4 py-10 text-center text-sm text-muted">No guests found.</td></tr>}
        </tbody>
      </DataTable>

      <Drawer open={showAdd} onOpenChange={setShowAdd} title="New guest" subtitle="Saved to this hotel's guest book.">
        {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
        <div className="grid grid-cols-2 gap-4">
          <Field label="Full name"><Input value={form.fullName} onChange={e => setForm({ ...form, fullName: e.target.value })} /></Field>
          <Field label="Phone"><Input value={form.phone} onChange={e => setForm({ ...form, phone: e.target.value })} /></Field>
          <Field label="Email"><Input value={form.email} onChange={e => setForm({ ...form, email: e.target.value })} /></Field>
          <Field label="Address"><Input value={form.address} onChange={e => setForm({ ...form, address: e.target.value })} /></Field>
          <Field label="ID type"><Input value={form.idType} onChange={e => setForm({ ...form, idType: e.target.value })} /></Field>
          <Field label="ID number"><Input value={form.idNumber} onChange={e => setForm({ ...form, idNumber: e.target.value })} /></Field>
          <Field label="Notes"><Input value={form.notes} onChange={e => setForm({ ...form, notes: e.target.value })} /></Field>
        </div>
        <div className="mt-5 border-t border-border pt-4">
          <Button size="lg" onClick={save}>Save guest</Button>
        </div>
      </Drawer>
    </div>
  );
}
