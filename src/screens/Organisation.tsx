import { useCallback, useEffect, useState } from "react";
import { orgAdd, orgList, orgUpdate } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input } from "../components/ui/input";

// Organisation (v1's screen of the same name): the hotel's corporate
// accounts. A booking can carry one, and its discount rate prices the stay
// per night. The rate is typed as a percent and stored server-side as exact
// basis points, so the money math never touches a float.
type Org = {
  id: string; name: string; phone: string; email: string;
  officeAddress: string; state: string; country: string; discountRatePct: number;
};

const emptyForm = (): Omit<Org, "id"> => ({
  name: "", phone: "", email: "", officeAddress: "", state: "", country: "Nigeria", discountRatePct: 0
});

export default function Organisation({ role }: { role?: string }) {
  const canManage = role === "Manager" || role === "Accountant" || role === "Developer";
  const [rows, setRows] = useState<Org[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);
  const [openNew, setOpenNew] = useState(false);
  const [form, setForm] = useState(emptyForm);
  const [editing, setEditing] = useState<Org | null>(null);
  const [editForm, setEditForm] = useState(emptyForm);
  const [confirmDeactivate, setConfirmDeactivate] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    setNotice("");
    try {
      setRows((await orgList()) as unknown as Org[]);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  const saveNew = async () => {
    setError("");
    setNotice("");
    try {
      const res = (await orgAdd({ ...form, discountRate: Number(form.discountRatePct) || 0 })) as unknown as { name?: string };
      setOpenNew(false);
      setForm(emptyForm());
      setNotice(`${res?.name ?? "The organisation"} saved with a ${form.discountRatePct}% corporate rate`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const openEdit = (r: Org) => {
    setEditing(r);
    setEditForm({ ...r });
    setConfirmDeactivate(false);
  };

  const saveEdit = async () => {
    if (!editing) return;
    setError("");
    setNotice("");
    try {
      await orgUpdate({ id: editing.id, ...editForm, discountRate: Number(editForm.discountRatePct) || 0 });
      setEditing(null);
      setNotice(`${editForm.name} updated`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const deactivate = async () => {
    if (!editing) return;
    setError("");
    setNotice("");
    try {
      await orgUpdate({ id: editing.id, name: editForm.name, discountRate: Number(editForm.discountRatePct) || 0, deactivate: true });
      setEditing(null);
      setNotice("Organisation deactivated; it no longer appears when booking");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}

      <div className="flex items-center justify-between">
        <div className="text-sm text-muted">Corporate accounts a booking can carry; the discount rate prices the stay per night</div>
        {canManage ? <Button variant="primary" onClick={() => { setForm(emptyForm()); setOpenNew(true); }}>Add organisation</Button> : null}
      </div>

      <DataTable>
        <thead>
          <tr>
            <Th>Name</Th>
            <Th>Phone</Th>
            <Th>Email</Th>
            <Th>Office address</Th>
            <Th>Discount rate</Th>
            {canManage ? <Th></Th> : null}
          </tr>
        </thead>
        <tbody>
          {rows.map(r => (
            <tr key={r.id}>
              <Td className="font-medium text-text">{r.name}</Td>
              <Td>{r.phone || "-"}</Td>
              <Td>{r.email || "-"}</Td>
              <Td>{[r.officeAddress, r.state, r.country].filter(Boolean).join(", ") || "-"}</Td>
              <Td className="tnum">{r.discountRatePct > 0 ? `${r.discountRatePct}% per night` : "-"}</Td>
              {canManage ? (
                <Td>
                  <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openEdit(r)}>Edit</button>
                </Td>
              ) : null}
            </tr>
          ))}
          {rows.length === 0 && !loading ? (
            <tr><Td className="py-8 text-center text-muted" colSpan={canManage ? 6 : 5}>No corporate accounts yet</Td></tr>
          ) : null}
        </tbody>
      </DataTable>

      <Drawer open={openNew} onOpenChange={setOpenNew} title="Add organisation" subtitle="A corporate account for bookings">
        <div className="space-y-3">
          <Field label="Name" required><Input value={form.name} onChange={e => setForm(f => ({ ...f, name: e.target.value }))} placeholder="e.g. Zenith Travels" /></Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Phone"><Input value={form.phone} onChange={e => setForm(f => ({ ...f, phone: e.target.value }))} /></Field>
            <Field label="Email"><Input value={form.email} onChange={e => setForm(f => ({ ...f, email: e.target.value }))} /></Field>
          </div>
          <Field label="Office address"><Input value={form.officeAddress} onChange={e => setForm(f => ({ ...f, officeAddress: e.target.value }))} /></Field>
          <div className="grid gap-3 sm:grid-cols-3">
            <Field label="State"><Input value={form.state} onChange={e => setForm(f => ({ ...f, state: e.target.value }))} /></Field>
            <Field label="Country"><Input value={form.country} onChange={e => setForm(f => ({ ...f, country: e.target.value }))} /></Field>
            <Field label="Discount rate (%)" hint="Per night; 0 for none"><Input type="number" min={0} max={99} value={form.discountRatePct} onChange={e => setForm(f => ({ ...f, discountRatePct: Number(e.target.value) || 0 }))} /></Field>
          </div>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setOpenNew(false)}>Close</Button>
            <Button variant="primary" onClick={saveNew}>Save</Button>
          </div>
        </div>
      </Drawer>

      <Drawer open={!!editing} onOpenChange={o => { if (!o) setEditing(null); }} title={`Edit ${editing?.name ?? ""}`} subtitle="Corporate account">
        <div className="space-y-3">
          <Field label="Name" required><Input value={editForm.name} onChange={e => setEditForm(f => ({ ...f, name: e.target.value }))} /></Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Phone"><Input value={editForm.phone} onChange={e => setEditForm(f => ({ ...f, phone: e.target.value }))} /></Field>
            <Field label="Email"><Input value={editForm.email} onChange={e => setEditForm(f => ({ ...f, email: e.target.value }))} /></Field>
          </div>
          <Field label="Office address"><Input value={editForm.officeAddress} onChange={e => setEditForm(f => ({ ...f, officeAddress: e.target.value }))} /></Field>
          <div className="grid gap-3 sm:grid-cols-3">
            <Field label="State"><Input value={editForm.state} onChange={e => setEditForm(f => ({ ...f, state: e.target.value }))} /></Field>
            <Field label="Country"><Input value={editForm.country} onChange={e => setEditForm(f => ({ ...f, country: e.target.value }))} /></Field>
            <Field label="Discount rate (%)" hint="Per night; 0 for none"><Input type="number" min={0} max={99} value={editForm.discountRatePct} onChange={e => setEditForm(f => ({ ...f, discountRatePct: Number(e.target.value) || 0 }))} /></Field>
          </div>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setEditing(null)}>Close</Button>
            <Button variant="primary" onClick={saveEdit}>Save changes</Button>
          </div>
          {editing ? (
            <div className="border-t border-border pt-3">
              {confirmDeactivate ? (
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs text-danger">It will no longer appear when booking.</span>
                  <div className="flex gap-2">
                    <Button variant="ghost" size="sm" onClick={() => setConfirmDeactivate(false)}>Keep</Button>
                    <Button variant="danger" size="sm" onClick={deactivate}>Confirm deactivate</Button>
                  </div>
                </div>
              ) : (
                <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => setConfirmDeactivate(true)}>
                  Deactivate this organisation
                </button>
              )}
            </div>
          ) : null}
        </div>
      </Drawer>
    </div>
  );
}
