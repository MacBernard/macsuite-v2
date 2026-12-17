import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { clearLastError, getLastError, subscribeLastError, type LastError } from "../lib/lastError";

// A backend failure is never silent: this banner rides every screen and
// shows the exact command and the backend's own words, in place of an
// empty table nobody can explain.
export default function ErrorBanner() {
  const [last, setLast] = useState<LastError | null>(getLastError());
  useEffect(() => subscribeLastError(() => setLast(getLastError())), []);
  // Benedict, Dec 17 list 6 item 4: the popup "pops up all the time" and
  // was a war to cancel. It now closes itself after eight seconds (a newer
  // error restarts the clock) and the dismiss hit area is a real button.
  useEffect(() => {
    if (!last) return;
    const at = last.at;
    const t = setTimeout(() => {
      const cur = getLastError();
      if (!cur || cur.at === at) clearLastError();
    }, 8000);
    return () => clearTimeout(t);
  }, [last?.at]);
  if (!last) return null;
  const when = new Date(last.at).toLocaleTimeString();
  return (
    <div className="fixed bottom-4 right-4 z-[90] w-[26rem] max-w-[calc(100vw-2rem)] rounded-[var(--radius-card)] border border-red-300 bg-red-50 p-3 text-red-900 shadow-lg dark:border-red-800 dark:bg-red-950 dark:text-red-100">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="text-sm font-semibold">The last action failed</p>
          <p className="mt-0.5 break-words text-xs leading-relaxed">{last.message}</p>
          <p className="mt-1 text-[11px] opacity-70">Command: {last.cmd} · {when} · full details on the Diagnostics screen</p>
        </div>
        <button aria-label="Dismiss" title="Dismiss" className="shrink-0 rounded-[var(--radius-control)] border border-red-300 bg-red-50 p-1.5 text-red-900 hover:bg-red-200 dark:border-red-700 dark:bg-red-900 dark:text-red-100 dark:hover:bg-red-800" onClick={() => clearLastError()}>
          <X size={16} />
        </button>
      </div>
    </div>
  );
}
