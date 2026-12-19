import { useEffect, useState } from "react";
import { housekeepingList, housekeepingCreate, housekeepingSetStatus, housekeepingAssign, roomsList, staffList } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input, Select } from "../components/ui/input";
import { todayStr, cn } from "../lib/utils";
import type { HousekeepingTask } from "../lib/types";

// Housekeeping (proposal 3.6): the servicing list. Check-out opens a clean
// task automatically; completing a clean or maintenance task returns the room
// to service. Timing is recorded so management can read servicing speed.

type Row = HousekeepingTask & { room: string; type: string; assignee: string };
type Staff = { id: string; fullName: string; username: string; role: string };
type RoomOpt = { id: string; number: string; typeName: string; state: string };

const TASK_LABEL: Record<string, string> = { clean: "Clean", maintenance: "Maintenance", inspection: "Inspection" };
const STATE_LABEL: Record<string, string> = {
  ready: "Ready (clean)",
  dirty: "Dirty", out_of_order: "Out of order"
};
const STATUS_TONE: Record<string, string> = { pending: "dirty", in_progress: "reserved", done: "ready" };
const STATUS_LABEL: Record<string, string> = { pending: "Pending", in_progress: "In progress", done: "Done" };

function timeOf(iso: string | null) {
  if (!iso) return "—";
  return new Date(iso).toLocaleTimeString("en-NG", { hour: "2-digit", minute: "2-digit" });
}

function durationMins(startedAt: string | null, completedAt: string | null) {
  if (!startedAt || !completedAt) return null;
  const m = Math.round((new Date(completedAt).getTime() - new Date(startedAt).getTime()) / 60000);
  return m >= 0 ? m : null;
}

type Chip = "open" | "pending" | "in_progress" | "done";
const CHIPS: { key: Chip; label: string }[] = [
  { key: "open", label: "Open" },
  { key: "pending", label: "Pending" },
  { key: "in_progress", label: "In progress" },
  { key: "done", label: "Done today" }
];

function Kpi({ label, value, sub }: { label: string; value: string | number; sub?: string }) {
  return (
    <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
      <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{value}</div>
      {sub ? <div className="text-xs text-muted">{sub}</div> : null}
    </div>
  );
}

// A Housekeeping sign-in works the task list but not the management controls:
// creating tasks and assigning staff stay with the desk roles (correction
// list #4 item 1); the backend refuses them regardless. Item 9: the assign
// pool is the housekeeping staff only, on the tab and in the backend.
export default function Housekeeping({ role }: { role: string }) {
  const [rows, setRows] = useState<Row[]>([]);
  const [staff, setStaff] = useState<Staff[]>([]);
  const [rooms, setRooms] = useState<RoomOpt[]>([]);
  const [chip, setChip] = useState<Chip>("open");
  const [showNew, setShowNew] = useState(false);
  const [form, setForm] = useState({ roomId: "", task: "clean", notes: "" });
  const [error, setError] = useState("");

  const load = async () => setRows((await housekeepingList()) as Row[]);
  useEffect(() => {
    load();
    staffList().then(s => setStaff(s as Staff[]));
    roomsList().then(r => setRooms(r as RoomOpt[]));
  }, []);

  const act = async (fn: () => Promise<unknown>) => {
    setError("");
    try { await fn(); await load(); } catch (e) { setError(String(e)); }
  };

  const today = todayStr();
  const doneToday = rows.filter(r => r.status === "done" && (r.completedAt ?? "").slice(0, 10) === today);
  const durations = doneToday.map(r => durationMins(r.startedAt, r.completedAt)).filter((m): m is number => m !== null);
  const avgMins = durations.length ? Math.round(durations.reduce((a, b) => a + b, 0) / durations.length) : null;
  const counts = {
    open: rows.filter(r => r.status !== "done").length,
    pending: rows.filter(r => r.status === "pending").length,
    in_progress: rows.filter(r => r.status === "in_progress").length,
    done: doneToday.length
  };

  const filtered =
    chip === "open" ? rows.filter(r => r.status !== "done")
    : chip === "done" ? doneToday
    : rows.filter(r => r.status === chip);

  const create = async () => {
    if (!form.roomId) { setError("Choose a room"); return; }
    await act(async () => {
      await housekeepingCreate(form);
      setForm({ roomId: "", task: "clean", notes: "" });
      setShowNew(false);
    });
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold text-text">Housekeeping</h1>
          <p className="text-sm text-muted">Room servicing tasks. Check-out opens a clean task automatically; completing one returns the room to service.</p>
        </div>
        {role !== "Housekeeping" && (
          <Button onClick={() => { setError(""); setShowNew(true); }}>New task</Button>
        )}
      </div>

      <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
        <Kpi label="Open" value={counts.open} sub={`${counts.pending} pending · ${counts.in_progress} started`} />
        <Kpi label="Pending" value={counts.pending} />
        <Kpi label="In progress" value={counts.in_progress} />
        <Kpi label="Done today" value={counts.done} sub={avgMins !== null ? `avg ${avgMins} min` : undefined} />
      </div>

      <div className="flex flex-wrap gap-2">
        {CHIPS.map(c => (
          <button
            key={c.key}
            onClick={() => setChip(c.key)}
            className={cn(
              "rounded-[var(--radius-pill)] border px-3 py-1.5 text-xs font-medium",
              chip === c.key ? "border-brand bg-brand text-white" : "border-border bg-surface text-muted hover:text-text"
            )}
          >
            {c.label}
            <span className={cn("ml-1.5", chip === c.key ? "text-white/70" : "text-muted/70")}>
              {c.key === "open" ? counts.open : c.key === "done" ? counts.done : counts[c.key]}
            </span>
          </button>
        ))}
      </div>

      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}

      <DataTable>
        <thead>
          <tr>
            <Th className="w-28">Room</Th>
            <Th className="w-32">Task</Th>
            <Th className="w-28">Status</Th>
            <Th className="w-44">Assigned to</Th>
            <Th className="w-20">Started</Th>
            <Th className="w-24">Completed</Th>
            <Th className="w-20">Duration</Th>
            <Th>Notes</Th>
            <Th className="w-40 text-right">Actions</Th>
          </tr>
        </thead>
        <tbody>
          {filtered.map(t => (
            <tr key={t.id}>
              <Td>
                <div className="font-medium text-text">{t.room}</div>
                <div className="text-xs text-muted">{t.type}</div>
              </Td>
              <Td><span className="text-sm text-text">{TASK_LABEL[t.task] ?? t.task}</span></Td>
              <Td><Badge tone={STATUS_TONE[t.status] ?? ""}>{STATUS_LABEL[t.status] ?? t.status}</Badge></Td>
              <Td>
                {role !== "Housekeeping" ? (
                  <Select
                    className="h-8 text-xs"
                    value={t.assignedTo}
                    onChange={e => act(() => housekeepingAssign(t.id, e.target.value))}
                  >
                    <option value="">Unassigned</option>
                    {staff.filter(s => s.role === "Housekeeping").map(s => <option key={s.id} value={s.id}>{s.fullName}</option>)}
                  </Select>
                ) : (
                  <span className="text-sm text-muted">{t.assignee || "Unassigned"}</span>
                )}
              </Td>
              <Td className="text-sm text-muted">{timeOf(t.startedAt)}</Td>
              <Td className="text-sm text-muted">{timeOf(t.completedAt)}</Td>
              <Td className="tnum text-sm text-muted">
                {t.status === "done" ? `${durationMins(t.startedAt, t.completedAt) ?? "—"}${durationMins(t.startedAt, t.completedAt) ? " min" : ""}` : "—"}
              </Td>
              <Td className="text-sm text-muted">{t.notes || "—"}</Td>
              <Td className="text-right">
                <div className="flex justify-end gap-1.5">
                  {t.status === "pending" && <Button variant="ghost" size="sm" onClick={() => act(() => housekeepingSetStatus(t.id, "in_progress"))}>Start</Button>}
                  {t.status !== "done" && <Button variant="ghost" size="sm" onClick={() => act(() => housekeepingSetStatus(t.id, "done"))}>Complete</Button>}
                  {t.status === "done" && <Button variant="ghost" size="sm" onClick={() => act(() => housekeepingSetStatus(t.id, "pending"))}>Reopen</Button>}
                </div>
              </Td>
            </tr>
          ))}
          {filtered.length === 0 && (
            <tr><Td className="py-8 text-center text-sm text-muted" colSpan={9 as never}>No tasks in this view.</Td></tr>
          )}
        </tbody>
      </DataTable>

      <Drawer
        open={showNew}
        onOpenChange={setShowNew}
        title="New housekeeping task"
        subtitle="Pick the room, the kind of work, and any note for the attendant."
      >
        <div className="space-y-4">
          <Field label="Room" required>
            <Select value={form.roomId} onChange={e => setForm({ ...form, roomId: e.target.value })}>
              <option value="">Choose a room…</option>
              {rooms.map(r => (
                <option key={r.id} value={r.id}>
                  {r.number} · {r.typeName} ({STATE_LABEL[r.state] ?? r.state})
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Task" required>
            <Select value={form.task} onChange={e => setForm({ ...form, task: e.target.value })}>
              <option value="clean">Clean</option>
              <option value="maintenance">Maintenance</option>
              <option value="inspection">Inspection</option>
            </Select>
          </Field>
          <Field label="Notes" hint="Optional. What the attendant should know.">
            <Input value={form.notes} onChange={e => setForm({ ...form, notes: e.target.value })} />
          </Field>
          {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setShowNew(false)}>Cancel</Button>
            <Button onClick={create}>Create task</Button>
          </div>
        </div>
      </Drawer>
    </div>
  );
}
