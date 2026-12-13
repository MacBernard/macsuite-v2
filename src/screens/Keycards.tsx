import { useEffect, useState } from "react";
import { keycardsList, keycardDeactivate } from "../api";

export default function Keycards() {
  const [rows, setRows] = useState<any[]>([]);
  const [error, setError] = useState("");

  const load = async () => setRows((await keycardsList()) as any[]);
  useEffect(() => { load(); }, []);

  const kill = async (id: number) => {
    setError("");
    try { await keycardDeactivate(id); await load(); } catch (e: any) { setError(String(e)); }
  };

  return (
    <div>
      {error && <div className="error">{error}</div>}
      <table className="data">
        <thead><tr><th>Booking</th><th>Room</th><th>Card code</th><th>Status</th><th>Issued</th><th>Deactivated</th><th></th></tr></thead>
        <tbody>
          {rows.map(k => (
            <tr key={k.id}>
              <td>{k.bookingCode}</td><td>{k.room}</td><td>{k.cardCode}</td>
              <td><span className={`pill st-${k.status === "active" ? "checked_in" : "checked_out"}`}>{k.status}</span></td>
              <td>{k.issuedAt}</td><td>{k.deactivatedAt || "-"}</td>
              <td>{k.status === "active" && <button className="ghost small" onClick={() => kill(k.id)}>Deactivate</button>}</td>
            </tr>
          ))}
          {rows.length === 0 && <tr><td colSpan={7} className="hint">No keycards yet. Cards appear when a smart-key hotel checks guests in; manual-key hotels never see this list.</td></tr>}
        </tbody>
      </table>
    </div>
  );
}
