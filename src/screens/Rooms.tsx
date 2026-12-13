import { useEffect, useState } from "react";
import { roomsBoard, roomSetState } from "../api";

const STATE_LABEL: Record<string, string> = {
  available: "Available", reserved: "Reserved", occupied: "Occupied",
  dirty: "Dirty (needs cleaning)", out_of_order: "Out of order", out_of_service: "Out of service"
};

export default function Rooms() {
  const [rows, setRows] = useState<any[]>([]);
  const [error, setError] = useState("");

  const load = async () => setRows((await roomsBoard()) as any[]);
  useEffect(() => { load(); }, []);

  const act = async (roomId: number, state: string) => {
    setError("");
    try { await roomSetState(roomId, state); await load(); } catch (e: any) { setError(String(e)); }
  };

  const actionsFor = (r: any): { label: string; state: string }[] => {
    switch (r.state) {
      case "dirty": return [{ label: "Mark clean", state: "available" }];
      case "available": return [
        { label: "Out of order", state: "out_of_order" },
        { label: "Out of service", state: "out_of_service" }
      ];
      case "out_of_order":
      case "out_of_service": return [{ label: "Back in service", state: "available" }];
      default: return [];
    }
  };

  return (
    <div>
      {error && <div className="error">{error}</div>}
      <div className="room-grid">
        {rows.map(r => (
          <div key={r.id} className={`room-card rs-${r.state}`}>
            <div className="room-num">{r.number}</div>
            <div className="room-type">{r.type} · {r.rate ? `NGN ${r.rate.toLocaleString()}` : ""}</div>
            <div className={`pill st-${r.state}`}>{STATE_LABEL[r.state] || r.state}</div>
            {r.nextGuest && <div className="room-guest">{r.nextGuest}</div>}
            <div className="room-actions">
              {actionsFor(r).map(a => (
                <button key={a.state} className="ghost small" onClick={() => act(r.id, a.state)}>{a.label}</button>
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
