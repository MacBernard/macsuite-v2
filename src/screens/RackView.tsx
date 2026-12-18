import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { bookingsList, dashboardStats, rackGrid, roomSetState, memoList, memoSave } from "../api";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { bookingExtend, bookingMove } from "../api";
import { DAY_LABELS, addDays, dateLabel, fmtDateTime, todayStr } from "../lib/utils";
import type { DashboardStats, Memo, RackGrid, RackSpan } from "../lib/types";
import type { NewBookingPrefill } from "./Bookings";

const SPAN_TONE: Record<string, string> = {
  // The same status palette the room cards use: a stay is green, a
  // reservation amber, a stay that checked out today red (needs cleaning),
  // always with the guest's name readable on it.
  checked_in: "bg-room-occupied text-room-ink font-semibold",
  reserved: "bg-room-reserved text-room-ink font-semibold",
  checked_out: "bg-room-ooo text-room-ink font-semibold"
};

// A pointer drag on a rack bar. An edge drag reshapes the stay: sweeping
// right grows it, sweeping left shrinks it (never below one night), the
// check-out always landing on the day after the last covered night. A
// whole-bar drag moves a reservation to a new date or another room.
// previewTo is the column under the pointer: -1 means the edge was dragged
// fully left of the window (an in-house check-out moved to today), null
// that there is no valid target under the pointer.
type Geom = {
  dates: string[];
  cols: { x: number; w: number }[];
  rows: { id: string; room: string; y: number; h: number }[];
};
type BarDrag = {
  kind: "extend" | "move";
  bookingId: string;
  code: string;
  guestName: string;
  status: string;
  roomId: string;
  checkIn: string;
  startIdx: number;
  endIdx: number;
  len: number;
  geom: Geom;
  placements: Map<string, { bookingId: string; start: number; len: number }[]>;
  previewTo: number | null;
  previewRoomId: string | null;
};

export default function RackView({ onQuickBook, refreshKey }: { onQuickBook: (p: NewBookingPrefill) => void; refreshKey: number }) {
  const [stats, setStats] = useState<DashboardStats | null>(null);
  const [grid, setGrid] = useState<RackGrid | null>(null);
  const [days, setDays] = useState(14);
  // Rack date control: the month calendar card replaces the old hotel-name
  // card. `focus` is the date the rack starts from (today until a calendar
  // pick moves it); calY/calM is the month the card displays, so browsing
  // months never moves the rack until a date is picked.
  const [focus, setFocus] = useState(todayStr());
  const [calY, setCalY] = useState(() => Number(todayStr().slice(0, 4)));
  const [calM, setCalM] = useState(() => Number(todayStr().slice(5, 7)) - 1);
  // Dragging across free nights books the whole range: the press point is
  // the check-in, the drop point the last night of the stay.
  const [dragFrom, setDragFrom] = useState<{ roomId: string; idx: number } | null>(null);
  const [dragTo, setDragTo] = useState<number | null>(null);
  // Bar drags are pointer drags, not HTML5 drag-and-drop: pressing a bar's
  // right edge and sweeping it over the rack grows the stay (right) or
  // shrinks it (left), and pressing a reserved bar's body and sliding it
  // moves the reservation to a new date or another room. drag holds the
  // live gesture for the ghost preview; the refs carry it through the
  // document-level listeners.
  const [drag, setDrag] = useState<BarDrag | null>(null);
  const tableRef = useRef<HTMLTableElement | null>(null);
  const dragRef = useRef<BarDrag | null>(null);
  // A drag that ends over the bar itself would otherwise read as a click
  // and open the booking card; this flag swallows that one click.
  const dragMovedRef = useRef(false);
  const downRef = useRef<{ x: number; y: number } | null>(null);
  const openRef = useRef<(() => void) | null>(null);
  const activeRef = useRef<{ move: (e: PointerEvent) => void; up: (e: PointerEvent) => void } | null>(null);
  const [error, setError] = useState("");
  const [memos, setMemos] = useState<Memo[]>([]);
  const [composerOpen, setComposerOpen] = useState(false);
  const [draft, setDraft] = useState("");
  const [memoSaving, setMemoSaving] = useState(false);
  const today = todayStr();

  // Calendar card cells: blanks for the first week's leading days, then one
  // ISO date per day of the displayed month (noon-UTC arithmetic, same rule
  // as addDays, so no zone shift).
  const calCells = useMemo(() => {
    const first = new Date(Date.UTC(calY, calM, 1));
    const len = new Date(Date.UTC(calY, calM + 1, 0)).getUTCDate();
    const cells: (string | null)[] = [];
    for (let i = 0; i < first.getUTCDay(); i++) cells.push(null);
    for (let d = 1; d <= len; d++) {
      cells.push(calY + "-" + String(calM + 1).padStart(2, "0") + "-" + String(d).padStart(2, "0"));
    }
    return cells;
  }, [calY, calM]);
  const calLabel = new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", month: "long", year: "numeric" }).format(new Date(Date.UTC(calY, calM, 1)));
  const fmtFocus = (iso: string) =>
    new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", weekday: "short", day: "numeric", month: "short" }).format(new Date(iso + "T12:00:00Z"));
  const calStep = (n: number) => {
    const m = calM + n;
    setCalM(((m % 12) + 12) % 12);
    if (m < 0) setCalY(calY - 1);
    if (m > 11) setCalY(calY + 1);
  };

  // Correction list #8 item 1 (Benedict, Dec 18 2026): the month calendar
  // carries the same orange arrival marks as the rack's date strip. The
  // rack grid only spans the strip's days, so the card reads the displayed
  // month's own bookings: a day glows when a reserved stay checks in on
  // it, today or later, and the mark drops off once the arrival date has
  // passed. Cancelled and past arrivals never light up.
  const [monthArrivals, setMonthArrivals] = useState<Set<string>>(new Set());
  useEffect(() => {
    let live = true;
    void (async () => {
      const first = `${calY}-${String(calM + 1).padStart(2, "0")}-01`;
      const month = first.slice(0, 7);
      try {
        const rows = (await bookingsList("", first)) as { status: string; checkIn: string }[];
        const s = new Set<string>();
        for (const b of rows) {
          if (b.status === "reserved" && b.checkIn.slice(0, 7) === month && b.checkIn >= today) s.add(b.checkIn);
        }
        if (live) setMonthArrivals(s);
      } catch { if (live) setMonthArrivals(new Set()); }
    })();
    return () => { live = false; };
  }, [calY, calM, today]);

  const load = async () => {
    setStats((await dashboardStats()) as DashboardStats);
    setGrid((await rackGrid(focus, days)) as RackGrid);
  };
  useEffect(() => { load(); }, [days, focus, refreshKey]);
  const loadMemos = useCallback(async () => {
    try { setMemos((await memoList()) as Memo[]); } catch { /* the rack still loads when the memo list cannot */ }
  }, []);
  useEffect(() => { void loadMemos(); }, [loadMemos, refreshKey]);

  // Correction list #5 item 2: the memo panel is a list of published memos.
  // "New memo" opens a composer; saving appends the entry and the list reads
  // newest first. memo_save resolves the author from the signed-in session,
  // never claimed by the client.
  const publishMemo = async () => {
    const body = draft.trim();
    if (!body || memoSaving) return;
    setMemoSaving(true);
    try {
      await memoSave(body);
      setDraft("");
      setComposerOpen(false);
      await loadMemos();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setMemoSaving(false);
    }
  };

  const tiles = [
    { label: "Occupied", value: stats?.occupied ?? 0, tone: "bg-room-occupied/60 text-room-ink border border-room-occupied" },
    { label: "Arrivals today", value: stats?.arrival ?? 0, tone: "bg-room-reserved/60 text-room-ink border border-room-reserved" },
    { label: "Due out today", value: stats?.checkingOut ?? 0, tone: "bg-brand-soft text-brand-text" },
    { label: "Available", value: stats?.available ?? 0, tone: "bg-room-available/60 text-room-ink border border-room-available" },
    { label: "Out of order", value: stats?.outOfOrder ?? 0, tone: "bg-room-ooo/60 text-room-ink border border-room-ooo" }
  ];

  // Column index lookup for the drop target.
  const colIndex = useMemo(() => new Map<string, number>((grid?.dates ?? []).map((d, i) => [d, i])), [grid]);
  // Upcoming reservation arrivals (Benedict, Dec 17 list 6 item 1): the
  // arrival date of a reservation made for a future day glows orange on
  // the date strip, so the calendar itself announces what is coming.
  const arrivalDates = useMemo(() => {
    const s = new Set<string>();
    if (!grid) return s;
    for (const row of grid.rows) {
      for (const sp of row.spans) {
        if (sp.status === "reserved" && sp.checkIn >= today) s.add(sp.checkIn);
      }
    }
    return s;
  }, [grid, today]);

  // Where each stay sits on its row, clamped to the visible window: the
  // bars and the drag geometry both read from this. Stays that began
  // before the window clamp to the first column, stays running past it to
  // the last, so an in-house guest is always visible.
  const rowPlaced = useMemo(() => {
    if (!grid) return [] as { roomId: string; placed: { span: RackSpan; start: number; len: number }[] }[];
    const first = grid.dates[0];
    return grid.rows.map((row) => {
      const placed: { span: RackSpan; start: number; len: number }[] = [];
      const departures: RackSpan[] = [];
      for (const s of row.spans) {
        if (s.checkOut <= first) {
          // A stay that ended today keeps today's column: an in-house guest
          // due out sits amber until the desk or the checkout-time
          // auto-close checks them out, and a stay that checked out today
          // stays red while the room waits for housekeeping (Benedict,
          // Dec 15: the bar must never just vanish).
          if ((s.status === "checked_in" || s.status === "checked_out") && s.checkOut === first) departures.push(s);
          continue;
        }
        const raw = colIndex.get(s.checkIn);
        const start = s.checkIn < first || raw === undefined ? 0 : raw;
        let len = 0;
        for (let i = start; i < grid.dates.length && grid.dates[i] < s.checkOut; i++) len++;
        if (len > 0) placed.push({ span: s, start, len });
      }
      // Departure bars land last, so a stay arriving today keeps the cell
      // when both would want it.
      for (const s of departures) placed.push({ span: s, start: 0, len: 1 });
      return { roomId: row.roomId, placed };
    });
  }, [grid, colIndex]);

  // The drag geometry: one rect per date column and per room row, read off
  // the live table when a drag starts.
  const geom = (): Geom | null => {
    const table = tableRef.current;
    if (!table || !grid) return null;
    const cols = Array.from(table.querySelectorAll("thead th")).slice(1).map((th) => {
      const r = th.getBoundingClientRect();
      return { x: r.x, w: r.width };
    });
    const rows = Array.from(table.querySelectorAll("tbody tr[data-room]")).map((tr) => {
      const r = (tr as HTMLElement).getBoundingClientRect();
      return { id: tr.getAttribute("data-room")!, room: tr.getAttribute("data-room-number") ?? "", y: r.y, h: r.height };
    });
    return { dates: grid.dates, cols, rows };
  };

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

  // Releasing an edge drag reshapes the stay: its check-out moves to the
  // day after the last covered night, later or earlier.
  const dropExtend = async (bookingId: string, newCheckOut: string) => {
    setError("");
    try {
      await bookingExtend(bookingId, newCheckOut);
      await load();
    } catch (e) { setError(String(e)); }
  };

  // Releasing a moved reservation lands its whole span on the new check-in,
  // and on the new room when the drag crossed rows.
  const dropMove = async (bookingId: string, newCheckIn: string, sourceRoomId?: string, newRoomId?: string) => {
    setError("");
    try {
      await bookingMove(bookingId, newCheckIn, sourceRoomId, newRoomId);
      await load();
    } catch (e) { setError(String(e)); }
  };

  const endBarDrag = () => {
    const h = activeRef.current;
    if (h) {
      document.removeEventListener("pointermove", h.move);
      document.removeEventListener("pointerup", h.up);
      document.removeEventListener("pointercancel", h.up);
      activeRef.current = null;
    }
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
    dragRef.current = null;
    downRef.current = null;
    openRef.current = null;
    setDrag(null);
  };

  const onBarPointerMove = (e: PointerEvent) => {
    const d = dragRef.current;
    if (!d || !downRef.current) return;
    const moved = Math.abs(e.clientX - downRef.current.x) > 3 || Math.abs(e.clientY - downRef.current.y) > 3;
    let col: number | null = null;
    let row: string | null = null;
    if (moved) {
      dragMovedRef.current = true;
      const g = d.geom;
      for (let i = 0; i < g.cols.length; i++) {
        if (e.clientX >= g.cols[i].x && e.clientX <= g.cols[i].x + g.cols[i].w) { col = i; break; }
      }
      if (col === null) {
        // Left of the first column an in-house edge drag means the stay
        // shrinks to nothing visible: check-out today. Right of the last
        // column clamps to it.
        if (e.clientX < g.cols[0].x) col = d.kind === "extend" && d.status === "checked_in" ? -1 : null;
        else if (e.clientX > g.cols[g.cols.length - 1].x + g.cols[g.cols.length - 1].w) col = g.cols.length - 1;
      }
      for (const r of g.rows) {
        if (e.clientY >= r.y && e.clientY <= r.y + r.h) { row = r.id; break; }
      }
    }
    let previewTo: number | null = null;
    let previewRoomId: string | null = null;
    if (col !== null && row !== null) {
      if (d.kind === "extend") {
        if (row === d.roomId) {
          // A reservation keeps at least one night; an in-house stay may
          // shrink until its check-out is today. Growing into nights
          // another guest holds is not a target.
          const minCol = d.status === "reserved" ? d.startIdx : -1;
          const newOut = col === -1 ? d.geom.dates[0] : addDays(d.geom.dates[col], 1);
          const others = (d.placements.get(d.roomId) ?? []).filter((s) => s.bookingId !== d.bookingId);
          const collides = col > d.endIdx && others.some((s) => s.start <= col && s.start + s.len - 1 >= d.endIdx + 1);
          if (col >= minCol && newOut > d.checkIn && !collides) previewTo = col;
        }
      } else {
        // A reservation may land on any row: the whole span shifts by the
        // pointer's offset, and the target room must hold every night.
        const newIn = addDays(d.checkIn, col - d.startIdx);
        const others = (d.placements.get(row) ?? []).filter((s) => !(s.bookingId === d.bookingId && row === d.roomId));
        const collides = others.some((s) => s.start <= col + d.len - 1 && s.start + s.len - 1 >= col);
        if (newIn >= todayStr() && !collides) { previewTo = col; previewRoomId = row; }
      }
    }
    if (previewTo !== d.previewTo || previewRoomId !== d.previewRoomId) {
      dragRef.current = { ...d, previewTo, previewRoomId };
      setDrag(dragRef.current);
    }
  };

  const onBarPointerUp = (e: PointerEvent) => {
    const d = dragRef.current;
    const down = downRef.current;
    if (!d || !down) { endBarDrag(); return; }
    const moved = Math.abs(e.clientX - down.x) > 3 || Math.abs(e.clientY - down.y) > 3;
    if (moved) setTimeout(() => { dragMovedRef.current = false; }, 60);
    if (!moved) { const open = openRef.current; endBarDrag(); open?.(); return; }
    const col = d.previewTo;
    if (col === null) { endBarDrag(); return; }
    if (d.kind === "extend") {
      const newOut = col === -1 ? d.geom.dates[0] : addDays(d.geom.dates[col], 1);
      const id = d.bookingId;
      endBarDrag();
      dropExtend(id, newOut);
    } else {
      const room = d.previewRoomId;
      if (!room) { endBarDrag(); return; }
      const id = d.bookingId;
      const newIn = addDays(d.checkIn, col - d.startIdx);
      endBarDrag();
      if (room === d.roomId) dropMove(id, newIn);
      else dropMove(id, newIn, d.roomId, room);
    }
  };

  // Pointer down on a bar (its body for a move, its right edge for an
  // extension) starts the gesture; a release without real movement still
  // counts as the click that opens the booking card.
  const beginBarDrag = (
    e: React.PointerEvent,
    span: RackSpan,
    roomId: string,
    startIdx: number,
    len: number,
    kind: "extend" | "move",
    open: () => void
  ) => {
    if (e.button !== 0) return;
    const g = geom();
    if (!g) return;
    e.stopPropagation();
    e.preventDefault();
    const placements = new Map<string, { bookingId: string; start: number; len: number }[]>();
    for (const r of rowPlaced) {
      placements.set(r.roomId, r.placed.map((pl) => ({ bookingId: pl.span.bookingId, start: pl.start, len: pl.len })));
    }
    dragRef.current = {
      kind, bookingId: span.bookingId, code: span.code, guestName: span.guestName, status: span.status,
      roomId, checkIn: span.checkIn, startIdx, endIdx: startIdx + len - 1, len, geom: g, placements,
      previewTo: null, previewRoomId: null
    };
    downRef.current = { x: e.clientX, y: e.clientY };
    dragMovedRef.current = false;
    openRef.current = open;
    setDrag(dragRef.current);
    const h = { move: onBarPointerMove, up: onBarPointerUp };
    activeRef.current = h;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "col-resize";
    document.addEventListener("pointermove", h.move);
    document.addEventListener("pointerup", h.up);
    document.addEventListener("pointercancel", h.up);
  };

  const markClean = async (roomId: string) => {
    setError("");
    try { await roomSetState(roomId, "ready"); await load(); } catch (e) { setError(String(e)); }
  };

  // The ghost bar that follows an active drag: it shows exactly the span
  // the stay will hold if released here, stretching, shrinking or landing
  // on another room.
  const ghost = (() => {
    if (!drag || drag.previewTo === null || drag.previewTo < 0) return null;
    if (drag.kind === "move" && !drag.previewRoomId) return null;
    const g = drag.geom;
    const from = drag.kind === "extend" ? drag.startIdx : drag.previewTo;
    const to = drag.kind === "extend" ? drag.previewTo : drag.previewTo + drag.len - 1;
    if (to < from) return null;
    const roomId = drag.kind === "extend" ? drag.roomId : drag.previewRoomId!;
    const row = g.rows.find((r) => r.id === roomId);
    if (!row) return null;
    const x = g.cols[from]?.x;
    const last = g.cols[to];
    if (x === undefined || !last) return null;
    const label = drag.kind === "move" && roomId !== drag.roomId ? `${drag.guestName} → ${row.room}` : drag.guestName;
    return { x, right: last.x + last.w, y: row.y, h: row.h, label, tone: SPAN_TONE[drag.status] ?? "bg-brand text-surface" };
  })();

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="mb-3 grid grid-cols-5 gap-3">
        {tiles.map(t => (
          <div key={t.label} className="rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className={`tnum inline-flex min-w-[2.25rem] justify-center rounded-[var(--radius-pill)] px-2.5 py-1 text-lg font-semibold ${t.tone}`}>{t.value}</div>
            <div className="mt-1.5 text-xs font-medium uppercase tracking-wide text-muted">{t.label}</div>
          </div>
        ))}
      </div>

      {error && <p className="mb-3 rounded-[var(--radius-control)] border border-danger/30 bg-danger/5 px-3 py-2 text-sm text-danger">{error}</p>}

      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1fr)_17rem] lg:grid-rows-[minmax(0,1fr)]">
        <section className="flex min-h-0 min-w-0 flex-col">
          <div className="mb-2 shrink-0 space-y-1">
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
              <h2 className="text-sm font-semibold uppercase tracking-wider text-muted">Room rack</h2>
              <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-room-occupied" /> Staying</span>
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-room-reserved" /> Reserved</span>
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-room-reserved" /> Due out</span>
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-room-ooo" /> Checked out</span>
              <span className="inline-flex items-center gap-1"><span className="h-2.5 w-4 rounded-sm border border-black/10 bg-ooo/40" /> Needs cleaning</span>
            </div>
            </div>
            <div className="flex min-w-0 flex-wrap items-center gap-2 text-xs text-muted">
              <span className="hidden min-w-0 max-w-full lg:inline text-[11px]">drag free nights for a range · drag a reservation to another room or date · drag any bar's right edge to grow or shrink the stay</span>
              <select value={days} onChange={e => setDays(Number(e.target.value))} className="rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1">
                {[7, 14, 21, 31].map(d => <option key={d} value={d}>{d} days</option>)}
              </select>
            </div>
          </div>

          <div data-rack-grid className="h-fit max-h-full min-w-0 shrink-0 overflow-y-auto rounded-[var(--radius-card)] border border-border bg-surface shadow-sm">
            {grid && (
              <table ref={tableRef} className="w-full table-fixed border-collapse text-xs">
                <colgroup>
                  <col className="w-[10rem]" />
                  {grid.dates.map(d => <col key={d} />)}
                </colgroup>
                <thead>
                  <tr>
                    <th className="sticky left-0 z-10 border-b border-border bg-surface px-3 py-2 text-left text-[11px] font-semibold uppercase tracking-wider text-muted">Room</th>
                    {grid.dates.map((d, i) => (
                      <th key={d} title={arrivalDates.has(d) ? "Reservation arrival" : undefined} className={`border-b border-border px-1 py-1.5 text-center font-medium ${d === today ? "bg-brand-soft text-brand-text" : arrivalDates.has(d) ? "bg-reserved/25 text-reserved" : "text-muted"}`}>
                        {dateLabel(d)}
                        {arrivalDates.has(d) && d !== today && <span className="mx-auto mt-0.5 block h-1 w-1 rounded-full bg-reserved" aria-hidden="true" />}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {grid.rows.map((row, ri) => {
                    const placed = rowPlaced[ri]?.placed ?? [];
                    return (
                      <tr key={row.roomId} data-room={row.roomId} data-room-number={row.room} className="h-9">
                        <td className="sticky left-0 z-10 border-b border-border/70 bg-surface px-3 py-1.5">
                          <div className="flex flex-nowrap items-center gap-x-2">
                            <span className="text-sm font-semibold text-text">{row.room}</span>
                            <span className="min-w-0 truncate text-[10px] uppercase tracking-wide text-muted">{row.type}</span>
                            {row.state === "dirty" && (
                              <button onClick={() => markClean(row.roomId)} title="Housekeeping cleared this room"
                                className="shrink-0 whitespace-nowrap rounded-[var(--radius-pill)] border border-warn/40 bg-warn/10 px-2 py-0.5 text-[10px] font-medium text-warn hover:bg-warn/20">
                                mark clean
                              </button>
                            )}
                            {row.state === "out_of_order" && <span title="Room is out of order" className="absolute left-full top-1/2 z-20 ml-1 -translate-y-1/2 whitespace-nowrap rounded-[var(--radius-pill)] bg-room-ooo px-2 py-0.5 text-[10px] font-semibold text-white shadow-sm">OOO</span>}
                          </div>
                        </td>
                        {grid.dates.map((d, i) => {
                          const p = placed.find(x => x.start === i);
                          // Correction list #10 item 2 (Benedict, Dec 18
                          // 2026): a bar covers the stay's nights, so its
                          // right edge reads like the last night. The
                          // checkout day itself carries a departure tick, so
                          // the rack reads exactly like the card (check-in
                          // 17, check-out 20). The guard keeps the one-column
                          // checked-out bar from faking a tick of its own.
                          const dep = placed.find(x => x.start + x.len === i && x.span.checkOut > grid.dates[x.start + x.len - 1]);
                          if (p) {
                            const open = () => onQuickBook({ openBookingId: p.span.bookingId, nav: p.span.status === "reserved" ? "reservations" : "bookings" });
                            return (
                              <td key={d} colSpan={p.len} className="border-b border-border/70 p-[2px]">
                                <div
                                  title={`${p.span.code} · ${p.span.guestName} · ${p.span.checkIn} to ${p.span.checkOut}${p.span.status === "reserved" ? " (drag the bar to another room or date, or grab its right edge to grow or shrink the stay)" : p.span.status === "checked_out" ? " · checked out; the room waits for housekeeping" : " (grab the bar's right edge and drag right to grow the stay, left to shrink it)"}`}
                                  onClick={p.span.status === "reserved" ? undefined : (e) => {
                                    if (dragMovedRef.current) { dragMovedRef.current = false; return; }
                                    open();
                                  }}
                                  onPointerDown={p.span.status === "reserved" ? (e) => beginBarDrag(e, p.span, row.roomId, p.start, p.len, "move", open) : undefined}
                                  className={`tnum group relative flex h-7 select-none items-center truncate rounded-[var(--radius-pill)] px-2.5 text-[11px] shadow-sm ${p.span.status === "checked_in" && p.span.checkOut === today ? SPAN_TONE.reserved : SPAN_TONE[p.span.status] ?? "bg-brand text-surface"}`}
                                >
                                  {p.span.guestName}
                                  {dep && (
                                    <span data-departure-tick={dep.span.code} title={`${dep.span.guestName} departs ${d}`} className="pointer-events-none absolute left-1 top-1/2 z-10 -translate-y-1/2">
                                      <span className={`block h-3.5 w-0.5 rounded-full ${dep.span.status === "checked_out" ? "bg-room-ooo" : "bg-room-reserved"}`} />
                                    </span>
                                  )}
                                  {p.span.status !== "checked_out" && (
                                    <span
                                      title="Drag to grow or shrink the stay"
                                      onPointerDown={(e) => beginBarDrag(e, p.span, row.roomId, p.start, p.len, "extend", open)}
                                      className="absolute right-0 top-0 flex h-full w-3 cursor-ew-resize items-center justify-center rounded-r-[var(--radius-pill)] opacity-40 transition-opacity group-hover:opacity-100"
                                    >
                                      <span className="h-3.5 w-0.5 rounded-full bg-current" />
                                    </span>
                                  )}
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
                          // While a drag sweeps over the rack, the nights it
                          // would take light up in place: the added nights for
                          // an edge drag, the whole destination span for a
                          // reservation being moved.
                          const preview =
                            drag !== null && drag.previewTo !== null && drag.previewTo >= 0 && freeNight &&
                            (drag.kind === "extend"
                              ? drag.previewRoomId === null && row.roomId === drag.roomId && i > drag.endIdx && i <= drag.previewTo
                              : drag.previewRoomId === row.roomId && i >= drag.previewTo && i < drag.previewTo + drag.len);
                          // While a range drag is live on this room, every
                          // free night between the anchor and the cursor
                          // lights up as part of the coming stay.
                          const inRange = !!dragFrom && dragFrom.roomId === row.roomId
                            && dragTo !== null && i >= Math.min(dragFrom.idx, dragTo) && i <= Math.max(dragFrom.idx, dragTo);
                          return (
                            <td key={d} data-col={freeNight ? i : undefined} className={`border-b border-border/70 p-[2px] ${d === today ? "bg-brand-soft" : ""}`}>
                              <div
                                draggable={freeNight}
                                onDragStart={() => { setDragFrom({ roomId: row.roomId, idx: i }); setDragTo(i); }}
                                onDragEnd={() => { setDragFrom(null); setDragTo(null); }}
                                onDragOver={e => {
                                  if (dragFrom && dragFrom.roomId === row.roomId && freeNight) { e.preventDefault(); setDragTo(i); }
                                }}
                                onDrop={() => {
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
                                    : row.state === "dirty"
                                      ? "This room needs housekeeping; mark it clean to return it to service"
                                      : d < today
                                      ? "This day has passed"
                                      : preview
                                        ? drag && drag.kind === "extend"
                                          ? `Drop to extend: check-out becomes ${dateLabel(addDays(d, 1))}`
                                          : "Drop to move this reservation to start on this day"
                                        : d === today
                                          ? "Click for a one-night check-in, or drag across free nights to book the range"
                                          : "Click for a one-night reservation, or drag across free nights to book the range"
                                }
                                className={`relative h-7 rounded-[6px] border border-dashed ${inRange ? "border-ok bg-ok/20" : preview ? "cursor-copy border-ok bg-ok/40" : row.state === "dirty" ? "cursor-pointer border-ooo/40 bg-ooo/15 hover:bg-ooo/25" : freeNight ? "cursor-pointer border-border hover:border-brand hover:bg-brand-soft" : "cursor-not-allowed border-transparent bg-surface-2/60"} ${d === today ? "border-brand/60" : ""}`}
                              >
                                {dep && (
                                  <span data-departure-tick={dep.span.code} title={`${dep.span.guestName} departs ${d}`} className="pointer-events-none absolute left-1 top-1/2 z-10 -translate-y-1/2">
                                    <span className={`block h-3.5 w-0.5 rounded-full ${dep.span.status === "checked_out" ? "bg-room-ooo" : "bg-room-reserved"}`} />
                                  </span>
                                )}
                              </div>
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

        <aside className="flex min-h-0 flex-col gap-3 self-start">
          <div className="shrink-0 rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className="mb-2 flex items-center justify-between">
              <button aria-label="Previous month" className="rounded-[var(--radius-control)] px-2 py-0.5 text-sm text-muted hover:bg-brand-soft" onClick={() => calStep(-1)}>‹</button>
              <div className="text-sm font-semibold text-text">{calLabel}</div>
              <button aria-label="Next month" className="rounded-[var(--radius-control)] px-2 py-0.5 text-sm text-muted hover:bg-brand-soft" onClick={() => calStep(1)}>›</button>
            </div>
            <div className="mb-1 grid grid-cols-7 text-center text-[10px] uppercase tracking-wide text-muted">
              {DAY_LABELS.map(l => <div key={l}>{l.slice(0, 2)}</div>)}
            </div>
            <div className="grid grid-cols-7 gap-y-0.5 text-center text-xs">
              {calCells.map((iso, i) => iso === null ? <div key={"b" + i} /> : (
                <button key={iso} onClick={() => setFocus(iso)}
                  title={monthArrivals.has(iso) ? "Reservation arrival" : undefined}
                  className={`tnum mx-auto w-7 rounded-full py-1 ${iso === focus ? "bg-brand font-semibold text-brand-ink" : iso === today ? "border border-brand font-semibold text-brand" : monthArrivals.has(iso) ? "bg-reserved/25 text-reserved hover:bg-reserved/35" : "text-text hover:bg-brand-soft"}`}>
                  {Number(iso.slice(8))}
                  {monthArrivals.has(iso) && iso !== today && <span className="mx-auto mt-0.5 block h-1 w-1 rounded-full bg-reserved" aria-hidden="true" />}
                </button>
              ))}
            </div>
            <div className="mt-2 text-[11px] text-muted">Rack from {fmtFocus(focus)} · pick a date to move it</div>
          </div>
          <div className="flex min-h-0 flex-1 flex-col rounded-[var(--radius-card)] border border-border bg-surface p-4 shadow-sm">
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="text-xs font-semibold uppercase tracking-wider text-muted">Desk memo</div>
              <Button size="sm" onClick={() => { setDraft(""); setComposerOpen(true); }}>New memo</Button>
            </div>
            <div className="min-h-[72px] max-h-[45vh] flex-1 space-y-2 overflow-y-auto pr-1">
              {memos.length === 0 ? (
                <p className="text-[11px] text-muted">No memos yet. Post the first one for the desk.</p>
              ) : memos.map((m) => (
                <div key={m.id} className="rounded-[var(--radius-control)] border border-border bg-surface-2 px-3 py-2">
                  <p className="whitespace-pre-wrap text-xs text-text">{m.body}</p>
                  <p className="mt-1 text-[10px] text-muted">{m.author} · {fmtDateTime(m.createdAt)} WAT</p>
                </div>
              ))}
            </div>
          </div>
          <Drawer open={composerOpen} onOpenChange={setComposerOpen} title="New desk memo" subtitle="It joins the list when you save, newest first." width="max-w-md">
            <textarea
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              rows={8}
              placeholder="Type the memo; it publishes when you save"
              className="w-full resize-none rounded-[var(--radius-control)] border border-border bg-surface px-3 py-2 text-sm text-text placeholder:text-muted/60 focus:border-brand focus:outline-none"
            />
            <div className="mt-3 flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setComposerOpen(false)}>Cancel</Button>
              <Button disabled={!draft.trim() || memoSaving} onClick={() => { void publishMemo(); }}>{memoSaving ? "Saving…" : "Save"}</Button>
            </div>
          </Drawer>
        </aside>
      </div>
      {ghost && (
        <div
          className={`tnum pointer-events-none fixed z-40 flex items-center truncate rounded-[var(--radius-pill)] px-2.5 text-[11px] opacity-80 shadow-lg ${ghost.tone}`}
          style={{ left: ghost.x, top: ghost.y, width: Math.max(ghost.right - ghost.x, 24), height: ghost.h }}
        >
          {ghost.label}
        </div>
      )}
    </div>
  );
}
