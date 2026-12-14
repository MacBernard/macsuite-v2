import { useEffect, useState } from "react";
import { roomsBoard, roomSetState } from "../api";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { naira, cn } from "../lib/utils";

const STATE_LABEL: Record<string, string> = {
  available: "Available", reserved: "Reserved", occupied: "Occupied",
  dirty: "Dirty (needs cleaning)", out_of_order: "Out of order", out_of_service: "Out of service"
};

const CARD_TONE: Record<string, string> = {
  available: "border-ok/40 bg-ok/5",
  reserved: "border-warn/40 bg-warn/5",
  occupied: "border-brand-700/40 bg-brand-soft",
  dirty: "border-warn/40 bg-warn/10",
  out_of_order: "border-ooo/50 bg-ooo/10",
  out_of_service: "border-ooo/50 bg-ooo/10"
};

import type { RoomBoardRow } from "../lib/types";

export default function Rooms() {
  const [rows, setRows] = useState<RoomBoardRow[]>([]);
  const [error, setError] = useState("");

  const load = async () => setRows((await roomsBoard()) as RoomBoardRow[]);
  useEffect(() => { load(); }, []);

  const act = async (roomId: string, state: string) => {
    setError("");
    try { await roomSetState(roomId, state); await load(); } catch (e) { setError(String(e)); }
  };

  const actionsFor = (r: RoomBoardRow): { label: string; state: string }[] => {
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
      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3">
        {rows.map(r => (
          <div key={r.id} className={cn("rounded-[var(--radius-card)] border bg-surface p-4 shadow-sm", CARD_TONE[r.state])}>
            <div className="text-2xl font-semibold text-text">{r.number}</div>
            <div className="text-xs text-muted">{r.type} · {naira(r.rate)} / night</div>
            <div className="mt-2"><Badge tone={r.state}>{STATE_LABEL[r.state] || r.state}</Badge></div>
            {r.nextGuest && <div className="mt-2 truncate text-xs text-muted">Next: {r.nextGuest}</div>}
            <div className="mt-3 flex flex-wrap gap-1.5">
              {actionsFor(r).map(a => (
                <Button key={a.state} variant="ghost" size="sm" onClick={() => act(r.id, a.state)}>{a.label}</Button>
              ))}
            </div>
          </div>
        ))}
        {rows.length === 0 && <div className="col-span-full rounded-[var(--radius-card)] border border-border bg-surface px-4 py-10 text-center text-sm text-muted">No rooms yet. Add them from the setup wizard or Administration.</div>}
      </div>
    </div>
  );
}
