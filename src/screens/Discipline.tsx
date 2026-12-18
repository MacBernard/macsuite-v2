import { useCallback, useEffect, useState } from "react";
import { disciplineAdd, disciplineList, disciplineResolve, staffActivity, staffList } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Button } from "../components/ui/button";
import { Drawer } from "../components/ui/dialog";
import { Field, Input } from "../components/ui/input";
import { todayStr } from "../lib/utils";

// Discipline & tracking (correction list #4 item 10, Benedict, Dec 17 2026):
// the manager and above record commendations, queries, warnings and
// suspensions against a member of staff and resolve them when the matter
// closes; the tracking table shows what each member of staff has been doing
// on the system, computed from the real audit trail. The register starts
// empty and stays honest: an empty table means no discipline was recorded.
type DisciplineRow = {
  id: string; staffUsername: string; staffName: string; kind: string;
  issuedOn: string; recordedByName: string; description: string;
  status: string; resolvedOn: string; resolutionNote: string;
};
type ActivityRow = {
  fullName: string; username: string; role: string;
  actions: number; lastActionAt: string; openEntries: number;
};
type StaffRow = { fullName: string; username: string; role: string };

const KINDS: { value: string; label: string }[] = [
  { value: "commendation", label: "Commendation" },
  { value: "query", label: "Query" },
  { value: "warning", label: "Warning" },
  { value: "suspension", label: "Suspension" },
];

const kindLabel = (kind: string) => KINDS.find((k) => k.value === kind)?.label ?? kind;

function kindChip(kind: string): string {
  switch (kind) {
    case "commendation": return "inline-flex justify-center items-center rounded-full px-2 bg-ok/15 text-ok";
    case "query": return "inline-flex justify-center items-center rounded-full px-2 bg-warn/40 text-brand-ink";
    case "warning": return "inline-flex justify-center items-center rounded-full px-2 bg-warn text-brand-ink";
    case "suspension": return "inline-flex justify-center items-center rounded-full px-2 bg-danger text-brand-ink";
    default: return "";
  }
}

const whenShown = (raw: string) => (raw ? raw.slice(0, 16).replace("T", " ") : "-");

export default function Discipline({ role }: { role?: string }) {
  const canManage = role === "Manager" || role === "Administrator" || role === "Developer";
  const [rows, setRows] = useState<DisciplineRow[]>([]);
  const [openCount, setOpenCount] = useState(0);
  const [activity, setActivity] = useState<ActivityRow[]>([]);
  const [activityDays, setActivityDays] = useState(30);
  const [staff, setStaff] = useState<StaffRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [openNew, setOpenNew] = useState(false);
  const [resolving, setResolving] = useState<DisciplineRow | null>(null);
  const [form, setForm] = useState({ staffUsername: "", kind: "query", issuedOn: todayStr(), description: "" });
  const [resolveNote, setResolveNote] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const [reg, act] = await Promise.all([
        disciplineList() as unknown as { rows: DisciplineRow[]; openCount: number },
        staffActivity({ days: activityDays }) as unknown as { staff: ActivityRow[] },
      ]);
      setRows(reg.rows);
      setOpenCount(reg.openCount);
      setActivity(act.staff);
      if (canManage) {
        try {
          setStaff((await staffList()) as unknown as StaffRow[]);
        } catch {
          // The register table still loads; the form just has no picker.
        }
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [activityDays, canManage]);

  useEffect(() => { load(); }, [load]);

  const record = async () => {
    setError("");
    setNotice("");
    try {
      await disciplineAdd({ ...form });
      setOpenNew(false);
      setForm({ staffUsername: "", kind: "query", issuedOn: todayStr(), description: "" });
      setNotice("Discipline record saved");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const resolve = async () => {
    if (!resolving) return;
    setError("");
    setNotice("");
    try {
      await disciplineResolve({ id: resolving.id, resolutionNote: resolveNote });
      setResolving(null);
      setResolveNote("");
      setNotice("Record resolved");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}

      <div className="flex items-center justify-between">
        <div className="text-sm text-muted">
          Conduct records and staff activity; {openCount} open {openCount === 1 ? "record" : "records"}
        </div>
        {canManage ? (
          <Button variant="primary" onClick={() => setOpenNew(true)}>Record discipline</Button>
        ) : null}
      </div>

      <DataTable>
        <thead>
          <tr>
            <Th>Date</Th>
            <Th>Staff</Th>
            <Th>Kind</Th>
            <Th>Description</Th>
            <Th>Recorded by</Th>
            <Th>Status</Th>
            {canManage ? <Th></Th> : null}
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.id}>
              <Td className="tnum">{r.issuedOn}</Td>
              <Td className="font-medium text-text">{r.staffName}</Td>
              <Td><span className={kindChip(r.kind)}>{kindLabel(r.kind)}</span></Td>
              <Td className="max-w-[420px] whitespace-pre-wrap">{r.description}</Td>
              <Td>{r.recordedByName || "-"}</Td>
              <Td>
                {r.status === "open" ? (
                  <span className="text-xs font-medium text-warn">Open</span>
                ) : (
                  <span className="text-xs text-muted" title={r.resolutionNote || undefined}>
                    Resolved {r.resolvedOn}
                  </span>
                )}
              </Td>
              {canManage ? (
                <Td>
                  {r.status === "open" ? (
                    <button className="text-xs text-brand-text underline-offset-2 hover:underline" onClick={() => { setResolving(r); setResolveNote(""); }}>
                      Resolve
                    </button>
                  ) : null}
                </Td>
              ) : null}
            </tr>
          ))}
          {rows.length === 0 && !loading ? (
            <tr>
              <Td className="py-8 text-center text-muted" colSpan={canManage ? 7 : 6}>
                No discipline recorded yet
              </Td>
            </tr>
          ) : null}
        </tbody>
      </DataTable>

      <div className="flex items-center justify-between pt-2">
        <div className="text-sm font-medium text-text">Staff tracking</div>
        <select
          value={activityDays}
          onChange={(e) => setActivityDays(Number(e.target.value))}
          className="rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1 text-sm"
        >
          <option value={7}>Last 7 days</option>
          <option value={30}>Last 30 days</option>
          <option value={90}>Last 90 days</option>
        </select>
      </div>
      <p className="text-xs text-muted">
        Every member of staff's recorded actions on the system over the chosen window, straight from the audit trail.
      </p>
      <DataTable>
        <thead>
          <tr>
            <Th>Name</Th>
            <Th>Role</Th>
            <Th>Actions</Th>
            <Th>Last action</Th>
            <Th>Open discipline</Th>
          </tr>
        </thead>
        <tbody>
          {activity.map((a) => (
            <tr key={a.username}>
              <Td className="font-medium text-text">{a.fullName}</Td>
              <Td>{a.role}</Td>
              <Td className="tnum">{a.actions}</Td>
              <Td className="tnum">{whenShown(a.lastActionAt)}</Td>
              <Td>
                {a.openEntries > 0 ? (
                  <span className="inline-flex justify-center items-center rounded-full px-2 bg-warn text-brand-ink">{a.openEntries}</span>
                ) : (
                  <span className="text-muted">-</span>
                )}
              </Td>
            </tr>
          ))}
          {activity.length === 0 && !loading ? (
            <tr>
              <Td className="py-8 text-center text-muted" colSpan={5}>No staff accounts yet</Td>
            </tr>
          ) : null}
        </tbody>
      </DataTable>

      <Drawer open={openNew} onOpenChange={setOpenNew} title="Record discipline" subtitle="A commendation, query, warning or suspension">
        <div className="space-y-3">
          <Field label="Staff member">
            <select
              value={form.staffUsername}
              onChange={(e) => setForm((f) => ({ ...f, staffUsername: e.target.value }))}
              className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1.5 text-sm"
            >
              <option value="">Choose…</option>
              {staff.map((s) => (
                <option key={s.username} value={s.username}>
                  {s.fullName} ({s.role})
                </option>
              ))}
            </select>
          </Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Kind">
              <select
                value={form.kind}
                onChange={(e) => setForm((f) => ({ ...f, kind: e.target.value }))}
                className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1.5 text-sm"
              >
                {KINDS.map((k) => (
                  <option key={k.value} value={k.value}>{k.label}</option>
                ))}
              </select>
            </Field>
            <Field label="Date">
              <Input type="date" value={form.issuedOn} onChange={(e) => setForm((f) => ({ ...f, issuedOn: e.target.value }))} />
            </Field>
          </div>
          <Field label="What happened">
            <textarea
              value={form.description}
              onChange={(e) => setForm((f) => ({ ...f, description: e.target.value }))}
              rows={4}
              className="w-full rounded-[var(--radius-control)] border border-border bg-surface px-2 py-1.5 text-sm"
              placeholder="Describe the matter factually"
            />
          </Field>
          <div className="flex justify-end gap-2 pt-1">
            <Button variant="ghost" onClick={() => setOpenNew(false)}>Cancel</Button>
            <Button variant="primary" onClick={record} disabled={!form.staffUsername || !form.description.trim()}>Save record</Button>
          </div>
        </div>
      </Drawer>

      <Drawer open={!!resolving} onOpenChange={(o) => { if (!o) setResolving(null); }} title="Resolve record" subtitle={resolving ? `${resolving.staffName} · ${kindLabel(resolving.kind)} · ${resolving.issuedOn}` : ""}>
        <div className="space-y-3">
          <Field label="How it was resolved">
            <Input value={resolveNote} onChange={(e) => setResolveNote(e.target.value)} placeholder="e.g. Warned and monitored for two weeks" />
          </Field>
          <div className="flex justify-end gap-2 pt-1">
            <Button variant="ghost" onClick={() => setResolving(null)}>Cancel</Button>
            <Button variant="primary" onClick={resolve}>Resolve</Button>
          </div>
        </div>
      </Drawer>
    </div>
  );
}
