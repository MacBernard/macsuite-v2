// The last backend error the UI saw. A failing command must never leave an
// empty table as the only signal: every invoke failure lands here, the
// banner in the shell shows it, and the Diagnostics screen keeps the
// details (which command, what the backend said, when it happened).
export type LastError = { cmd: string; message: string; at: string };

let last: LastError | null = null;
let version = 0;
const listeners = new Set<() => void>();

export function recordError(cmd: string, message: string) {
  last = { cmd, message, at: new Date().toISOString() };
  version += 1;
  for (const l of listeners) l();
}

export function getLastError(): LastError | null {
  return last;
}

export function clearLastError() {
  last = null;
  version += 1;
  for (const l of listeners) l();
}

export function lastErrorVersion(): number {
  return version;
}

export function subscribeLastError(fn: () => void): () => void {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}
