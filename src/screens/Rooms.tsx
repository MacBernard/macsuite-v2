import { useEffect, useState } from "react";
import { roomsBoard, roomSetState } from "../api";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { naira, cn } from "../lib/utils";

const STATE_LABEL: Record<string, string> = {
  ready: "Ready (clean)",
  dirty: "Dirty (needs cleaning)", out_of_order: "Out of order"
};

// The card carries the housekeeping state; whether a guest is in the room
// shows separately, because occupancy belongs to the booking calendar.
const CARD_TONE: Record<string, string> = {
  ready: "border-ok/40 bg-ok/5",
  dirty: "border-warn/40 bg-warn/10",
  out_of_order: "border-ooo/50 bg-ooo/10"
};

const OCC_LABEL: Record<string, string> = {
  occupied: "Guest in", reserved: "Arrives today", free: "Free"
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
      case "dirty": return [{ label: "Mark clean", state: "ready" }];
      case "ready": return [{ label: "Out of order", state: "out_of_order" }];
      case "out_of_order": return [{ label: "Back in service", state: "ready" }];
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
            <div className="mt-2 flex flex-wrap items-center gap-1.5">
              <Badge tone={r.state}>{STATE_LABEL[r.state] || r.state}</Badge>
              <span className="rounded-full border border-border px-2 py-0.5 text-[10px] uppercase tracking-wide text-muted">{OCC_LABEL[r.occupancy] || "Free"}</span>
            </div>
            {r.currentGuest && <div className="mt-2 truncate text-xs text-muted">Guest: {r.currentGuest}</div>}
            {r.nextGuest && <div className="mt-1 truncate text-xs text-muted">Next: {r.nextGuest}</div>}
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
