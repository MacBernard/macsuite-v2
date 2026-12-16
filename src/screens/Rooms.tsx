import { useEffect, useState } from "react";
import { roomsBoard, roomSetState } from "../api";
import { naira, cn } from "../lib/utils";
import type { RoomBoardRow } from "../lib/types";

// The room card's own background carries the room's status, in the fixed
// palette the brief specifies: available is sky blue, occupied green,
// reserved amber, out of order red. Housekeeping is a separate chip, never
// the card's colour: an available room can be clean or dirty, an occupied
// room carries its own servicing state, and an out-of-order room stays out
// regardless of cleanliness. The status is derived on the server from the
// live booking calendar, so the UI cannot invent availability.
type StatusKey = "available" | "occupied" | "reserved" | "out_of_order";

const STATUS: Record<StatusKey, { label: string; card: string; swatch: string }> = {
  available: { label: "Available", card: "bg-room-available", swatch: "bg-room-available" },
  occupied: { label: "Occupied", card: "bg-room-occupied", swatch: "bg-room-occupied" },
  reserved: { label: "Reserved", card: "bg-room-reserved", swatch: "bg-room-reserved" },
  out_of_order: { label: "Out of order", card: "bg-room-ooo", swatch: "bg-room-ooo" }
};

// Housekeeping rides beside the status: a Clean/Dirty chip on the card,
// with its own readable label (never colour alone).
const HOUSEKEEPING: Record<string, { label: string; chip: string }> = {
  ready: { label: "Clean", chip: "border border-ok/50 bg-white/80 text-ok" },
  dirty: { label: "Dirty (needs cleaning)", chip: "border border-warn/50 bg-white/80 text-warn" }
};

const statusOf = (r: RoomBoardRow): StatusKey => (STATUS[r.status as StatusKey] ? (r.status as StatusKey) : "available");

export default function Rooms({ refreshKey = 0 }: { refreshKey?: number }) {
  const [rows, setRows] = useState<RoomBoardRow[]>([]);
  const [error, setError] = useState("");

  const load = async () => setRows((await roomsBoard()) as RoomBoardRow[]);
  useEffect(() => { load(); }, [refreshKey]);

  // The card reflects the change the moment the state-changing command
  // returns: the board is re-read before the next paint.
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

      {/* The legend names every colour: the same four statuses everywhere
          rooms are displayed, each with its text label so no one reads
          colour alone. */}
      <div className="mb-4 flex flex-wrap items-center gap-x-5 gap-y-2 rounded-[var(--radius-card)] border border-border bg-surface px-4 py-3 text-xs shadow-sm">
        <span className="font-semibold uppercase tracking-wider text-muted">Room status</span>
        {(Object.keys(STATUS) as StatusKey[]).map(k => (
          <span key={k} className="inline-flex items-center gap-1.5">
            <span className={cn("h-3.5 w-6 rounded-sm border border-black/10", STATUS[k].swatch)} />
            <span className="font-medium text-text">{STATUS[k].label}</span>
          </span>
        ))}
        <span className="text-muted">
          Housekeeping shows as the Clean / Dirty chip on each card; it never changes a room's status colour.
        </span>
      </div>

      <div className="grid grid-cols-[repeat(auto-fill,minmax(11.75rem,1fr))] gap-2.5">
        {rows.map(r => {
          const st = statusOf(r);
          const tone = STATUS[st];
          const hk = HOUSEKEEPING[r.state];
          return (
            <div key={r.id}
              className={cn("rounded-[var(--radius-card)] border border-black/10 p-2 shadow-sm text-room-ink", tone.card)}
              title={`${r.number}: ${tone.label}${hk ? " · " + hk.label : ""}`}>
              <div className="flex items-start justify-between gap-2">
                <div className="text-lg font-semibold leading-none tracking-tight">{r.number}</div>
                <span className="rounded-[var(--radius-pill)] bg-black/10 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide">
                  {tone.label}
                </span>
              </div>
              <div className="mt-1 text-[11px] font-medium opacity-90">{r.type} · {naira(r.rate)} / night</div>
              {r.currentGuest && <div className="mt-1 truncate text-[11px] font-semibold">Guest: {r.currentGuest}</div>}
              {r.nextGuest && <div className="mt-0.5 truncate text-[11px] font-medium opacity-80">Next: {r.nextGuest}</div>}
              {hk && (
                <div className="mt-1">
                  <span className={cn("inline-flex rounded-[var(--radius-pill)] px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide", hk.chip)}>
                    {hk.label}
                  </span>
                </div>
              )}
              {actionsFor(r).length > 0 && (
                <div className="mt-1.5 flex flex-wrap gap-1">
                  {actionsFor(r).map(a => (
                    <button key={a.state} type="button" onClick={() => act(r.id, a.state)}
                      className="inline-flex h-5 items-center rounded-[var(--radius-control)] px-2 text-[11px] font-medium text-room-ink transition-colors hover:bg-black/10 disabled:opacity-50 disabled:pointer-events-none">
                      {a.label}
                    </button>
                  ))}
                </div>
              )}
            </div>
          );
        })}
        {rows.length === 0 && <div className="col-span-full rounded-[var(--radius-card)] border border-border bg-surface px-4 py-10 text-center text-sm text-muted">No rooms yet. Add them from the setup wizard or Administration.</div>}
      </div>
    </div>
  );
}
