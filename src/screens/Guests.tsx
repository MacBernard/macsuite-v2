import { useEffect, useState } from "react";
import { guestsList, guestAdd } from "../api";

const EMPTY = { fullName: "", phone: "", email: "", address: "", idType: "", idNumber: "", notes: "" };

export default function Guests() {
  const [rows, setRows] = useState<any[]>([]);
  const [query, setQuery] = useState("");
  const [form, setForm] = useState({ ...EMPTY });
  const [showAdd, setShowAdd] = useState(false);
  const [error, setError] = useState("");

  const load = async (q = query) => setRows((await guestsList(q)) as any[]);
  useEffect(() => { load(""); }, []);

  useEffect(() => {
    const t = setTimeout(() => { if (query.trim().length >= 2) load(); }, 250);
    return () => clearTimeout(t);
  }, [query]);

  const save = async () => {
    setError("");
    try {
      await guestAdd(form);
      setForm({ ...EMPTY });
      setShowAdd(false);
      await load();
    } catch (e: any) { setError(String(e)); }
  };

  return (
    <div>
      <div className="toolbar">
        <input value={query} onChange={e => setQuery(e.target.value)} placeholder="Search name, phone or email" />
        <button className="primary" onClick={() => setShowAdd(!showAdd)}>{showAdd ? "Close form" : "New guest"}</button>
      </div>
      {error && <div className="error">{error}</div>}
      {showAdd && (
        <div className="panel" style={{ marginBottom: 16 }}>
          <div className="form-grid">
            <label>Full name<input value={form.fullName} onChange={e => setForm({ ...form, fullName: e.target.value })} /></label>
            <label>Phone<input value={form.phone} onChange={e => setForm({ ...form, phone: e.target.value })} /></label>
            <label>Email<input value={form.email} onChange={e => setForm({ ...form, email: e.target.value })} /></label>
            <label>Address<input value={form.address} onChange={e => setForm({ ...form, address: e.target.value })} /></label>
            <label>ID type<input value={form.idType} onChange={e => setForm({ ...form, idType: e.target.value })} /></label>
            <label>ID number<input value={form.idNumber} onChange={e => setForm({ ...form, idNumber: e.target.value })} /></label>
            <label>Notes<input value={form.notes} onChange={e => setForm({ ...form, notes: e.target.value })} /></label>
          </div>
          <button className="primary" onClick={save}>Save guest</button>
        </div>
      )}
      <table className="data">
        <thead><tr><th>Name</th><th>Phone</th><th>Email</th><th>ID</th><th>Address</th></tr></thead>
        <tbody>
          {rows.map(g => (
            <tr key={g.id}><td>{g.fullName}</td><td>{g.phone}</td><td>{g.email}</td>
              <td>{[g.idType, g.idNumber].filter(Boolean).join(" ")}</td><td>{g.address}</td></tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={5} className="hint">No guests found.</td></tr>}
        </tbody>
      </table>
    </div>
  );
}
