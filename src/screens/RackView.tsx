import { useEffect, useMemo, useState } from "react";
import { dashboardStats, rackGrid, roomSetState, memoList, memoAdd } from "../api";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { bookingExtend, bookingMove } from "../api";
import { addDays, dateLabel, fmtLongDate, fmtDateTime, naira, todayStr } from "../lib/utils";
import type { DashboardStats, Memo, RackGrid, RackSpan } from "../lib/types";
import type { NewBookingPrefill } from "./Bookings";

const SPAN_TONE: Record<string, string> = {
  // The same status palette the room cards use: a stay is green, a
  // reservation amber, always with the guest's name readable on it.
  checked_in: "bg-room-occupied text-room-ink font-semibold",
  reserved: "bg-room-reserved text-room-ink font-semibold"
};

export default function RackView({ hotelName, onQuickBook, refreshKey }: { hotelName: string; onQuickBook: (p: NewBookingPrefill) => void; refreshKey: number }) {
  const [stats, setStats] = useState<DashboardStats | null>(null);
  const [grid, setGrid] = useState<RackGrid | null>(null);
  const [days, setDays] = useState(14);
  // Dragging across free nights books the whole range: the press point is
  // the check-in, the drop point the last night of the stay.
  const [dragFrom, setDragFrom] = useState<{ roomId: string; idx: number } | null>(null);
  const [dragTo, setDragTo] = useState<number | null>(null);
  const [dragExtend, setDragExtend] = useState<string | null>(null); // in-house stay being dragged to extend
  // A reservation being dragged to a different date: the whole stay slides
  // (same nights, same rooms), so the anchor is the bar's first column.
  const [dragMove, setDragMove] = useState<{ id: string; roomId: string } | null>(null);
  const [error, setError] = useState("");
  const [memos, setMemos] = useState<Memo[]>([]);
  const [memoDraft, setMemoDraft] = useState("");
  const today = todayStr();

  const load = async () => {
    setStats((await dashboardStats()) as DashboardStats);
    setGrid((await rackGrid(today, days)) as RackGrid);
  };
  useEffect(() => { load(); }, [days, refreshKey]);
  useEffect(() => { (async () => setMemos((await memoList()) as Memo[]))(); }, []);

  const tiles = [
    { label: "Occupied", value: stats?.occupied ?? 0, tone: "bg-room-occupied/60 text-room-ink border border-room-occupied" },
    { label: "Arrivals today", value: stats?.arrival ?? 0, tone: "bg-room-reserved/60 text-room-ink border border-room-reserved" },
    { label: "Due out today", value: stats?.checkingOut ?? 0, tone: "bg-brand-soft text-brand-text" },
    { label: "Available", value: stats?.available ?? 0, tone: "bg-room-available/60 text-room-ink border border-room-available" },
    { label: "Out of order", value: stats?.outOfOrder ?? 0, tone: "bg-room-ooo/60 text-room-ink border border-room-ooo" }
  ];

  // Column index lookup for the drop target.
  const colIndex = useMemo(() => new Map<string, number>((grid?.dates ?? []).map((d, i) => [d, i])), [grid]);

  const openDrop = (roomId: string, startIdx: number, endIdx?: number) => {
    if (!grid) return;
    const end = Math.max(startIdx, endIdx ?? startIdx);
    const checkIn = grid.dates[startIdx];
    const checkOut = addDays(grid.dates[end], 1);
    // The nights dragged over become exactly the stay: check-in at the
    // first day of the range, check-out the day after the last. A stay
    // starting today checks in now; a later start is a reservation.
    onQuickBook({ roomId, checkIn, checkOut, source: checkIn <= today ? "walk_in" : "reservation" });
  };

  // Dropping a guest bar onto a free night extends that stay through that
  // night: the stay's check-out moves to the day after the drop target.
  const dropExtend = async (bookingId: string, dateIdx: number) => {
    if (!grid) return;
    setError("");
    try {
      await bookingExtend(bookingId, addDays(grid.dates[dateIdx], 1));
      await load();
    } catch (e) { setError(String(e)); }
  };

  // Dropping a reservation bar onto a free night moves the whole reservation
  // to start on that day: same nights, same rooms, new dates.
  const dropMove = async (bookingId: string, dateIdx: number) => {
    if (!grid) return;
    setError("");
    try {
      await bookingMove(bookingId, grid.dates[dateIdx]);
      await load();
    } catch (e) { setError(String(e)); }
  };

  const markClean = async (roomId: string) => {
    setError("");
    try { await roomSetState(roomId, "ready"); await load(); } catch (e) { setError(String(e)); }
  };

  return (
    <div>
      <div className="mb-5 grid grid-cols-5 gap-3">
        {tiles.map(t => (
          <div key={t.label} className="rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className={`tnum inline-flex min-w-[2.25rem] justify-center rounded-[var(--radius-pill)] px-2.5 py-1 text-lg font-semibold ${t.tone}`}>{t.value}</div>
            <div className="mt-1.5 text-xs font-medium uppercase tracking-wide text-muted">{t.label}</div>
          </div>
        ))}
      </div>

      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[minmax(0,1fr)_17rem]">
        <section className="min-w-0">
          <div className="mb-2 flex items-center justify-between">
            <h2 className="text-sm font-semibold uppercase tracking-wider text-muted">Room rack</h2>
            <div className="flex items-center gap-2 text-xs text-muted">
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-room-occupied" /> Staying</span>
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-room-reserved" /> Reserved</span>
              <span className="hidden xl:inline whitespace-nowrap text-[11px]">drag across free nights for a range · drag a reserved bar to its new date · drag a guest bar to extend</span>
              <select value={days} onChange={e => setDays(Number(e.target.value))} className="rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1">
                {[7, 14, 21, 31].map(d => <option key={d} value={d}>{d} days</option>)}
              </select>
            </div>
          </div>

          <div className="overflow-x-auto rounded-[var(--radius-card)] border border-border bg-surface shadow-sm">
            {grid && (
              <table className="w-full min-w-[52rem] table-fixed border-collapse text-xs">
                <colgroup>
                  <col className="w-[8.5rem]" />
                  {grid.dates.map(d => <col key={d} />)}
                </colgroup>
                <thead>
                  <tr>
                    <th className="sticky left-0 z-10 border-b border-border bg-surface px-3 py-2 text-left text-[11px] font-semibold uppercase tracking-wider text-muted">Room</th>
                    {grid.dates.map((d, i) => (
                      <th key={d} className={`border-b border-border px-1 py-1.5 text-center font-medium ${d === today ? "bg-brand-soft text-brand-text" : "text-muted"}`}>
                        {dateLabel(d)}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {grid.rows.map((row) => {
                    // A stay is drawn as one bar spanning its nights. Stays that
                    // began before the window are clamped to the first column,
                    // stays running past it are clamped to the last, so an
                    // in-house guest is always visible.
                    const first = grid.dates[0];
                    const placed: { span: RackSpan; start: number; len: number }[] = [];
                    for (const s of row.spans) {
                      if (s.checkOut <= first) continue;
                      const raw = colIndex.get(s.checkIn);
                      const start = s.checkIn < first || raw === undefined ? 0 : raw;
                      let len = 0;
                      for (let i = start; i < grid.dates.length && grid.dates[i] < s.checkOut; i++) len++;
                      if (len > 0) placed.push({ span: s, start, len });
                    }
                    return (
                      <tr key={row.roomId} className="h-9">
                        <td className="sticky left-0 z-10 border-b border-border/70 bg-surface px-3 py-1.5">
                          <div className="flex items-center gap-2">
                            <span className="text-sm font-semibold text-text">{row.room}</span>
                            <span className="text-[10px] uppercase tracking-wide text-muted">{row.type}</span>
                            {row.state === "dirty" && (
                              <button onClick={() => markClean(row.roomId)} title="Housekeeping cleared this room"
                                className="rounded-[var(--radius-pill)] border border-warn/40 bg-warn/10 px-2 py-0.5 text-[10px] font-medium text-warn hover:bg-warn/20">
                                mark clean
                              </button>
                            )}
                            {row.state === "out_of_order" && <span className="rounded-[var(--radius-pill)] border border-ooo/40 bg-ooo/15 px-2 py-0.5 text-[10px] text-muted">OOO</span>}
                          </div>
                        </td>
                        {grid.dates.map((d, i) => {
                          const p = placed.find(x => x.start === i);
                          if (p) {
                            return (
                              <td key={d} colSpan={p.len} className="border-b border-border/70 p-[2px]">
                                <div
                                  title={`${p.span.code} · ${p.span.guestName} · ${p.span.checkIn} to ${p.span.checkOut}${p.span.status === "reserved" ? " (drag this bar to another date to move the reservation)" : " (drag this bar onto a free day to extend the stay)"}`}
                                  draggable
                                  onDragStart={() => {
                                    if (p.span.status === "reserved") setDragMove({ id: p.span.bookingId, roomId: row.roomId });
                                    else setDragExtend(p.span.bookingId);
                                  }}
                                  onDragEnd={() => { setDragExtend(null); setDragMove(null); }}
                                  onClick={() => onQuickBook({ openBookingId: p.span.bookingId, nav: p.span.status === "reserved" ? "reservations" : "bookings" })}
                                  className={`tnum flex h-7 cursor-pointer items-center truncate rounded-[var(--radius-pill)] px-2.5 text-[11px] shadow-sm ${SPAN_TONE[p.span.status] ?? "bg-brand text-surface"}`}
                                >
                                  {p.span.guestName}
                                </div>
                              </td>
                            );
                          }
                          // Covered by a bar's colSpan: nothing to draw.
                          if (placed.some(x => x.start < i && i < x.start + x.len)) return null;
                          // A free night is bookable when the room is in
                          // service and the day is today or later. Checking
                          // in happens on today's column; any later free
                          // night opens a reservation for that date, even on
                          // a room occupied elsewhere in the window.
                          const freeNight = d >= today && row.state !== "out_of_order";
                          const extendable = dragExtend !== null && freeNight;
                          const movable = dragMove !== null && dragMove.roomId === row.roomId && freeNight;
                          const accepting = extendable || movable;
                          // While a range drag is live on this room, every
                          // free night between the anchor and the cursor
                          // lights up as part of the coming stay.
                          const inRange = !!dragFrom && dragFrom.roomId === row.roomId
                            && dragTo !== null && i >= Math.min(dragFrom.idx, dragTo) && i <= Math.max(dragFrom.idx, dragTo);
                          return (
                            <td key={d} className={`border-b border-border/70 p-[2px] ${d === today ? "bg-brand-soft" : ""}`}>
                              <div
                                draggable={!extendable}
                                onDragStart={() => { setDragFrom({ roomId: row.roomId, idx: i }); setDragTo(i); }}
                                onDragEnd={() => { setDragFrom(null); setDragTo(null); setDragExtend(null); setDragMove(null); }}
                                onDragOver={e => {
                                  if (dragExtend !== null || movable) { e.preventDefault(); return; }
                                  if (dragFrom && dragFrom.roomId === row.roomId && freeNight) { e.preventDefault(); setDragTo(i); }
                                }}
                                onDrop={() => {
                                  if (dragExtend !== null) { const b = dragExtend; setDragExtend(null); setDragFrom(null); setDragTo(null); dropExtend(b, i); return; }
                                  if (dragMove !== null) { const m = dragMove; setDragMove(null); setDragFrom(null); setDragTo(null); dropMove(m.id, i); return; }
                                  if (dragFrom && dragFrom.roomId === row.roomId) {
                                    const from = dragFrom;
                                    setDragFrom(null); setDragTo(null);
                                    openDrop(row.roomId, from.idx, i);
                                  }
                                }}
                                onClick={() => { if (freeNight) { setDragFrom(null); setDragTo(null); openDrop(row.roomId, i); } }}
                                title={
                                  row.state === "out_of_order"
                                    ? "Room is out of order"
                                    : d < today
                                      ? "This day has passed"
                                      : extendable
                                        ? "Drop to extend this stay through this night"
                                        : movable
                                          ? "Drop to move this reservation to start on this day"
                                          : d === today
                                          ? "Click for a one-night check-in, or drag across free nights to book the range"
                                          : "Click for a one-night reservation, or drag across free nights to book the range"
                                }
                                className={`h-7 rounded-[6px] border border-dashed ${freeNight ? (inRange ? "border-ok bg-ok/20" : accepting ? "cursor-copy border-ok bg-ok/10" : "cursor-pointer border-border hover:border-brand hover:bg-brand-soft") : "cursor-not-allowed border-transparent bg-surface-2/60"} ${d === today ? "border-brand/60" : ""}`}
                              />
                            </td>
                          );
                        })}
                      </tr>
                    );
                  })}
                  {grid.rows.length === 0 && (
                    <tr><td colSpan={grid.dates.length + 1} className="px-4 py-10 text-center text-sm text-muted">No rooms yet. Add them in Rooms.</td></tr>
                  )}
                </tbody>
              </table>
            )}
          </div>
        </section>

        <aside className="space-y-4">
          <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className="text-sm font-semibold text-text">{hotelName}</div>
            <div className="text-xs text-muted">{fmtLongDate()} · WAT</div>
          </div>
          <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Desk memo</div>
            <div className="max-h-40 space-y-2 overflow-y-auto">
              {memos.length === 0 && <div className="text-xs text-muted">No memos yet.</div>}
              {memos.map(m => (
                <div key={m.id} className="rounded-[var(--radius-control)] bg-brand-soft px-3 py-2">
                  <div className="text-xs text-text">{m.body}</div>
                  <div className="mt-0.5 text-[10px] text-muted">{m.author} · {fmtDateTime(m.createdAt)} WAT</div>
                </div>
              ))}
            </div>
            <div className="mt-2 flex gap-2">
              <Input value={memoDraft} onChange={e => setMemoDraft(e.target.value)} placeholder="New memo" className="h-8 text-xs" />
              <Button size="sm" onClick={async () => {
                if (!memoDraft.trim()) return;
                await memoAdd(memoDraft.trim());
                setMemos((await memoList()) as Memo[]); setMemoDraft("");
              }}>Post</Button>
            </div>
          </div>
          <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Rates · incl. VAT</div>
            {(stats?.byType ?? []).map(r => (
              <div key={r.name} className="flex items-center justify-between border-b border-border/60 py-1.5 text-sm last:border-0">
                <span className="text-text">{r.name}</span><span className="tnum font-medium">{naira(r.rate)}</span>
              </div>
            ))}
          </div>
        </aside>
      </div>
    </div>
  );
}
