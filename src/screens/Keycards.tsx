import { useEffect, useState } from "react";
import { keycardsList, keycardDeactivate } from "../api";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { DataTable, Td, Th } from "../components/ui/table";

const fmt = (iso?: string | null) => {
  if (!iso) return "-";
  const d = new Date(iso.includes("T") ? iso : iso.replace(" ", "T") + "Z");
  if (isNaN(d.getTime())) return iso;
  return d.toLocaleString("en-GB", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
};

export default function Keycards() {
  const [rows, setRows] = useState<any[]>([]);
  const [error, setError] = useState("");

  const load = async () => setRows((await keycardsList()) as any[]);
  useEffect(() => { load(); }, []);

  const kill = async (id: string) => {
    setError("");
    try { await keycardDeactivate(id); await load(); } catch (e: any) { setError(String(e)); }
  };

  return (
    <div>
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
      <DataTable>
        <thead><tr><Th>Booking</Th><Th>Room</Th><Th>Card</Th><Th>Status</Th><Th>Issued</Th><Th>Expires</Th><Th>Deactivated</Th><Th /></tr></thead>
        <tbody>
          {rows.map(k => (
            <tr key={k.id} className="hover:bg-brand-100/50">
              <Td>{k.bookingCode}</Td><Td>{k.room}</Td><Td className="tnum">{k.cardCode}</Td>
              <Td><Badge tone={k.status === "active" ? "active" : "inactive"}>{k.status}</Badge></Td>
              <Td className="tnum">{fmt(k.issuedAt)}</Td>
              <Td className="tnum">{k.expiresAt || "-"}</Td>
              <Td className="tnum">{fmt(k.deactivatedAt)}</Td>
              <Td>{k.status === "active" && <Button variant="ghost" size="sm" onClick={() => kill(k.id)}>Deactivate</Button>}</Td>
            </tr>
          ))}
          {rows.length === 0 && (
            <tr><td colSpan={8} className="px-4 py-10 text-center text-sm text-ink-600">No keycards yet. Cards appear when a smart-key hotel checks guests in; manual-key hotels never see this list.</td></tr>
          )}
        </tbody>
      </DataTable>
    </div>
  );
}
