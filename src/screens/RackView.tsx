import { useEffect, useMemo, useState } from "react";
import { dashboardStats, rackGrid, roomSetState, memoList, memoAdd } from "../api";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { dateLabel, naira, todayStr } from "../lib/utils";
import type { NewBookingPrefill } from "./Bookings";

type Stats = {
  totalRooms: number; occupied: number; available: number;
  checkingOut: number; arrival: number; outOfOrder: number;
  byType: { name: string; rate: number; total: number; occupied: number; available: number; checkingOut: number; outOfOrder: number }[];
};

const SPAN_TONE: Record<string, string> = {
  checked_in: "bg-occupied/15 text-occupied border-l-4 border-occupied font-medium",
  reserved: "bg-reserved/15 text-reserved border-l-4 border-reserved font-medium"
};

export default function RackView({ hotelName, onQuickBook, refreshKey }: { hotelName: string; onQuickBook: (p: any) => void; refreshKey: number }) {
  const [stats, setStats] = useState<Stats | null>(null);
  const [grid, setGrid] = useState<any>(null);
  const [days, setDays] = useState(14);
  const [dragFrom, setDragFrom] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [memos, setMemos] = useState<any[]>([]);
  const [memoDraft, setMemoDraft] = useState("");
  const today = todayStr();

  const load = async () => {
    setStats((await dashboardStats()) as Stats);
    setGrid(await rackGrid(today, days));
  };
  useEffect(() => { load(); }, [days, refreshKey]);
  useEffect(() => { (async () => setMemos((await memoList()) as any[]))(); }, []);

  const tiles = [
    { label: "Occupied", value: stats?.occupied ?? 0, tone: "bg-occupied/15 text-occupied border border-occupied/40" },
    { label: "Arrivals today", value: stats?.arrival ?? 0, tone: "bg-reserved/15 text-reserved border border-reserved/40" },
    { label: "Due out today", value: stats?.checkingOut ?? 0, tone: "bg-brand-soft text-brand-text" },
    { label: "Available", value: stats?.available ?? 0, tone: "bg-ok/15 text-ok border border-ok/40" },
    { label: "Out of order", value: stats?.outOfOrder ?? 0, tone: "bg-ooo/15 text-muted border border-ooo/40" }
  ];

  // Column index lookup for the drop target.
  const colIndex = useMemo(() => new Map<string, number>((grid?.dates ?? []).map((d: string, i: number) => [d as string, i as number])), [grid]);

  const openDrop = (roomId: string, dateIdx: number) => {
    onQuickBook({ roomId, checkIn: grid.dates[dateIdx], checkOut: grid.dates[dateIdx + 1] ?? grid.dates[dateIdx] });
  };

  const markClean = async (roomId: string) => {
    setError("");
    try { await roomSetState(roomId, "available"); await load(); } catch (e: any) { setError(String(e)); }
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
        <section>
          <div className="mb-2 flex items-center justify-between">
            <h2 className="text-sm font-semibold uppercase tracking-wider text-muted">Room rack · drag an empty night to book</h2>
            <div className="flex items-center gap-2 text-xs text-muted">
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm bg-brand" /> Staying</span>
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm bg-warn/90" /> Reserved</span>
              <select value={days} onChange={e => setDays(Number(e.target.value))} className="rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1">
                {[7, 14, 21, 31].map(d => <option key={d} value={d}>{d} days</option>)}
              </select>
            </div>
          </div>

          <div className="overflow-x-auto rounded-[var(--radius-card)] border border-border bg-surface shadow-sm">
            {grid && (
              <table className="w-full border-collapse text-xs">
                <thead>
                  <tr>
                    <th className="sticky left-0 z-10 min-w-[7rem] border-b border-border bg-surface px-3 py-2 text-left text-[11px] font-semibold uppercase tracking-wider text-muted">Room</th>
                    {grid.dates.map((d: string, i: number) => (
                      <th key={d} className={`border-b border-border px-1 py-1.5 text-center font-medium ${d === today ? "bg-brand-soft text-brand-text" : "text-muted"}`}>
                        {dateLabel(d)}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {grid.rows.map((row: any) => {
                    // Render spans across the date columns; uncovered cells are bookable.
                    const covered: boolean[] = new Array(grid.dates.length).fill(false);
                    const placed: { span: any; start: number; len: number }[] = [];
                    for (const s of row.spans) {
                      const start: number | undefined = colIndex.get(s.checkIn);
                      if (start === undefined) continue;
                      let len = 0;
                      for (let i = start; i < grid.dates.length && grid.dates[i] < s.checkOut; i++) { covered[i] = true; len++; }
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
                        {grid.dates.map((d: string, i: number) => {
                          if (covered[i]) return null;
                          const p = placed.find(x => x.start === i);
                          if (p) {
                            return (
                              <td key={d} colSpan={p.len} className="border-b border-border/70 p-[2px]">
                                <div
                                  title={`${p.span.code} · ${p.span.guestName} · ${p.span.checkIn} to ${p.span.checkOut}`}
                                  onClick={() => onQuickBook({ openBookingId: p.span.bookingId } as any)}
                                  className={`tnum cursor-pointer truncate rounded-[6px] px-2 py-1.5 text-[11px] font-medium ${SPAN_TONE[p.span.status] ?? "bg-brand text-brand-ink"} ${p.span.checkIn === d ? "rounded-l-[var(--radius-pill)]" : ""} ${p.span.checkOut === grid.dates[i + p.len] || i + p.len === grid.dates.length ? "rounded-r-[var(--radius-pill)]" : ""}`}
                                >
                                  {p.span.guestName}
                                </div>
                              </td>
                            );
                          }
                          const bookable = row.state === "available" || row.state === "dirty";
                          return (
                            <td key={d} className={`border-b border-border/70 p-[2px] ${d === today ? "bg-brand-soft" : ""}`}>
                              <div
                                draggable={bookable}
                                onDragStart={() => setDragFrom(row.roomId)}
                                onDragEnd={() => setDragFrom(null)}
                                onDragOver={e => { if (dragFrom === row.roomId) e.preventDefault(); }}
                                onDrop={() => { if (dragFrom === row.roomId) { setDragFrom(null); openDrop(row.roomId, i); } }}
                                onClick={() => bookable && openDrop(row.roomId, i)}
                                title={bookable ? "Click or drag to book this room from this date" : `Room ${row.state}`}
                                className={`h-7 rounded-[6px] border border-dashed ${bookable ? "cursor-pointer border-border hover:border-brand hover:bg-brand-soft" : "cursor-not-allowed border-transparent"} ${d === today ? "border-brand/60" : ""}`}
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
            <div className="text-xs text-muted">{new Date().toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric" })}</div>
          </div>
          <div className="rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-muted">Desk memo</div>
            <div className="max-h-40 space-y-2 overflow-y-auto">
              {memos.length === 0 && <div className="text-xs text-muted">No memos yet.</div>}
              {memos.map(m => (
                <div key={m.id} className="rounded-[var(--radius-control)] bg-brand-soft px-3 py-2">
                  <div className="text-xs text-text">{m.body}</div>
                  <div className="mt-0.5 text-[10px] text-muted">{m.author} · {new Date(m.createdAt).toLocaleString("en-GB", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" })} UTC</div>
                </div>
              ))}
            </div>
            <div className="mt-2 flex gap-2">
              <Input value={memoDraft} onChange={e => setMemoDraft(e.target.value)} placeholder="New memo" className="h-8 text-xs" />
              <Button size="sm" onClick={async () => {
                if (!memoDraft.trim()) return;
                await memoAdd(memoDraft.trim(), "Reception");
                setMemos((await memoList()) as any[]); setMemoDraft("");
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
