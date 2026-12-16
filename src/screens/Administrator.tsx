import { useCallback, useEffect, useState } from "react";
import { sessionUser, staffAdd, staffList, staffUpdate } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";

// Administrator (v1's Administration screen): the staff accounts and their
// roles. Only a manager creates or edits accounts, and the password is
// hashed server-side, so this screen never holds one. v2 runs two roles:
// Manager (the keys to the building) and Reception (the desk).
const ROLES = ["Manager", "Accountant", "Reception", "Developer"];

type StaffRow = { id: string; fullName: string; username: string; role: string };

const emptyForm = (): { fullName: string; username: string; role: string; password: string } => ({
  fullName: "", username: "", role: "Reception", password: ""
});

export default function Administrator() {
  const [rows, setRows] = useState<StaffRow[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(true);
  const [openNew, setOpenNew] = useState(false);
  const [form, setForm] = useState(emptyForm);
  const [editing, setEditing] = useState<StaffRow | null>(null);
  const [editName, setEditName] = useState("");
  const [editRole, setEditRole] = useState("Reception");
  const [editPassword, setEditPassword] = useState("");
  const [confirmDeactivate, setConfirmDeactivate] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    setNotice("");
    try {
      setRows((await staffList()) as unknown as StaffRow[]);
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
      const res = (await staffAdd({
        fullName: form.fullName, username: form.username, role: form.role, password: form.password
      })) as unknown as { username?: string };
      setOpenNew(false);
      setForm(emptyForm());
      setNotice(`Account created for ${res?.username ?? "the new staff member"}; they can sign in with the password you set`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const openEdit = (r: StaffRow) => {
    setEditing(r);
    setEditName(r.fullName);
    setEditRole(r.role);
    setEditPassword("");
    setConfirmDeactivate(false);
  };

  const saveEdit = async () => {
    if (!editing) return;
    setError("");
    setNotice("");
    try {
      await staffUpdate({
        id: editing.id, fullName: editName, role: editRole,
        ...(editPassword ? { password: editPassword } : {})
      });
      setEditing(null);
      setNotice(`${editName}'s account updated`);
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
      await staffUpdate({ id: editing.id, deactivate: true });
      setEditing(null);
      setNotice("Account deactivated; they can no longer sign in");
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
        <div className="text-sm text-muted">Signed in as {sessionUser() || "the desk"} · passwords are hashed on the server and never shown again</div>
        <Button variant="primary" onClick={() => { setForm(emptyForm()); setOpenNew(true); }}>Add staff</Button>
      </div>

      <DataTable>
        <thead>
          <tr>
            <Th>Full name</Th>
            <Th>Username</Th>
            <Th>Role</Th>
            <Th></Th>
          </tr>
        </thead>
        <tbody>
          {rows.map(r => (
            <tr key={r.id}>
              <Td>{r.fullName}</Td>
              <Td>{r.username}</Td>
              <Td><Badge tone={r.role === "Manager" ? "occupied" : "reserved"}>{r.role}</Badge></Td>
              <Td>
                <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => openEdit(r)}>Edit</button>
              </Td>
            </tr>
          ))}
          {rows.length === 0 && !loading ? (
            <tr><Td className="py-8 text-center text-muted" colSpan={4}>No staff accounts yet</Td></tr>
          ) : null}
        </tbody>
      </DataTable>

      <Drawer open={openNew} onOpenChange={setOpenNew} title="Add staff" subtitle="A new account for the hotel's system">
        <div className="space-y-3">
          <Field label="Full name"><Input value={form.fullName} onChange={e => setForm(f => ({ ...f, fullName: e.target.value }))} placeholder="e.g. Hauwa Bala" /></Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Username"><Input value={form.username} onChange={e => setForm(f => ({ ...f, username: e.target.value }))} placeholder="one word, no spaces" /></Field>
            <Field label="Role">
              <Select value={form.role} onChange={e => setForm(f => ({ ...f, role: e.target.value }))}>
                {ROLES.map(r => <option key={r}>{r}</option>)}
              </Select>
            </Field>
          </div>
          <Field label="Password" hint="At least 6 characters; it is hashed on the server and never shown again">
            <Input type="password" value={form.password} onChange={e => setForm(f => ({ ...f, password: e.target.value }))} />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setOpenNew(false)}>Close</Button>
            <Button variant="primary" onClick={saveNew}>Save account</Button>
          </div>
        </div>
      </Drawer>

      <Drawer open={!!editing} onOpenChange={o => { if (!o) setEditing(null); }} title={`Edit ${editing?.fullName ?? ""}`} subtitle={editing ? `@${editing.username}` : ""}>
        <div className="space-y-3">
          <Field label="Full name"><Input value={editName} onChange={e => setEditName(e.target.value)} /></Field>
          <Field label="Role">
            <Select value={editRole} onChange={e => setEditRole(e.target.value)}>
              {ROLES.map(r => <option key={r}>{r}</option>)}
            </Select>
          </Field>
          <Field label="New password" hint="Leave blank to keep the current password">
            <Input type="password" value={editPassword} onChange={e => setEditPassword(e.target.value)} />
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setEditing(null)}>Close</Button>
            <Button variant="primary" onClick={saveEdit}>Save changes</Button>
          </div>
          {editing ? (
            <div className="border-t border-border pt-3">
              {confirmDeactivate ? (
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs text-danger">They will no longer be able to sign in.</span>
                  <div className="flex gap-2">
                    <Button variant="ghost" size="sm" onClick={() => setConfirmDeactivate(false)}>Keep account</Button>
                    <Button variant="danger" size="sm" onClick={deactivate}>Confirm deactivate</Button>
                  </div>
                </div>
              ) : (
                <button className="text-xs text-danger underline-offset-2 hover:underline" onClick={() => setConfirmDeactivate(true)}>
                  Deactivate this account
                </button>
              )}
            </div>
          ) : null}
        </div>
      </Drawer>
    </div>
  );
}
