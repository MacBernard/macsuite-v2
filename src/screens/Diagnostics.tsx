import { useEffect, useState } from "react";
import { dbInfo, VERSION_LABEL, BUILD_INFO } from "../api";
import { clearLastError, getLastError, subscribeLastError, type LastError } from "../lib/lastError";

type DbInfo = { app: string; schema_version: string; node_id: string; sqlite_version: string };

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-border/60 py-2 last:border-0">
      <span className="text-xs uppercase tracking-wide text-ink/55">{label}</span>
      <span className="break-all text-right text-sm font-medium text-ink">{value}</span>
    </div>
  );
}

// Diagnostics (correction list #9 item 2, Benedict, Dec 18 2026): moved
// under the header's Settings from its own sidebar tab, which was chalking
// up ambiguity. The panels render inside Settings for the Administrator,
// the Manager and the Developer, the same eyes that had the old tab.
export function DiagnosticsPanels() {
  const [info, setInfo] = useState<DbInfo | null>(null);
  const [loadError, setLoadError] = useState("");
  const [last, setLast] = useState<LastError | null>(getLastError());
  const [readAt, setReadAt] = useState("");

  const load = () => {
    setLoadError("");
    dbInfo()
      .then((d) => { setInfo(d); setReadAt(new Date().toLocaleTimeString()); })
      .catch((e) => setLoadError(String(e)));
  };

  useEffect(() => {
    load();
    return subscribeLastError(() => setLast(getLastError()));
  }, []);

  return (
    <div className="space-y-4">
      <div className="rounded-[var(--radius-card)] border border-border bg-surface p-5">
        <h3 className="text-sm font-semibold text-ink">Software</h3>
        <div className="mt-2">
          <Row label="Version" value={VERSION_LABEL} />
          <Row label="Build" value={BUILD_INFO} />
        </div>
      </div>

      <div className="rounded-[var(--radius-card)] border border-border bg-surface p-5">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold text-ink">Database</h3>
          <button className="rounded-md border border-border px-2.5 py-1 text-xs font-medium text-ink hover:bg-surface-2" onClick={load}>Refresh</button>
        </div>
        <div className="mt-2">
          {loadError ? <p className="text-sm text-red-600 dark:text-red-400">{loadError}</p> : null}
          {info ? (
            <>
              <Row label="Schema version" value={info.schema_version} />
              <Row label="Node id" value={info.node_id} />
              <Row label="SQLite" value={info.sqlite_version} />
              <Row label="Read at" value={readAt} />
            </>
          ) : !loadError ? <p className="text-sm text-ink/60">Reading…</p> : null}
        </div>
        <p className="mt-3 text-xs leading-relaxed text-ink/60">
          A schema version below the current one means this database came from an older build and was migrated on open.
          A node id is this terminal's identity; two terminals on one LAN never share one.
        </p>
      </div>

      <div className="rounded-[var(--radius-card)] border border-border bg-surface p-5">
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold text-ink">Last backend error</h3>
          {last ? <button className="rounded-md border border-border px-2.5 py-1 text-xs font-medium text-ink hover:bg-surface-2" onClick={() => clearLastError()}>Clear</button> : null}
        </div>
        {last ? (
          <div className="mt-2 space-y-1.5">
            <Row label="Command" value={last.cmd} />
            <Row label="When" value={new Date(last.at).toLocaleString()} />
            <p className="break-words whitespace-pre-wrap rounded-md bg-red-50 p-2.5 font-mono text-xs leading-relaxed text-red-800 dark:bg-red-950 dark:text-red-200">{last.message}</p>
          </div>
        ) : (
          <p className="mt-2 text-sm text-ink/60">None recorded since the app started.</p>
        )}
      </div>
    </div>
  );
}
