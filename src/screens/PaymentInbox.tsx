import { useCallback, useEffect, useMemo, useState } from "react";
import { bookingsList, feedConfigGet, feedConfigSave, feedPoll, inboxIgnore, inboxList, inboxMatch } from "../api";
import { DataTable, Td, Th } from "../components/ui/table";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Input, Select } from "../components/ui/input";
import { naira } from "../lib/utils";

// The payment inbox (Benedict, Dec 17 2026, approved spec): money a provider
// reported that no desk hand recorded yet. The poll brings rows in; a person
// matches a row to a booking and posts it as a normal deposit through the
// desk's payment path, so the folio, invoice and reports read one ledger.
// Nothing posts by itself. Kobo throughout; the desk never types an amount
// from the bank message: the amount travels with the row.

type InboxRow = {
  id: string; provider: string; source: string; providerTxnId: string;
  amountKobo: number; occurredAt: string; narration: string;
  status: string; matchedBookingId: string; matchedBy: string;
  postedPaymentId: string; ignoredReason: string; updatedAt: string;
  bookingCode: string; guestName: string;
};

type InboxData = { rows: InboxRow[]; count: number; pendingKobo: number };

type FeedConfig = {
  provider: string; mode: string; apiKey: string; secretKey?: string;
  merchantReference?: string; accountNumber?: string; intervalMinutes: number; lastPoll?: string;
};

type BookingLite = { id: string; code: string; guestName: string; status: string; checkIn: string; checkOut: string };

const PROVIDER_LABEL: Record<string, string> = { none: "None configured", mock: "Demo feed", moniepoint: "Moniepoint POS", monnify: "Monnify transfers" };
const SOURCE_LABEL: Record<string, string> = { pos: "POS card", transfer: "Bank transfer" };
const STATUS_TONE: Record<string, string> = { new: "warn", matched: "info", posted: "ok", ignored: "muted" };

function timeLabel(iso: string) {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "\u2014";
  return d.toLocaleString("en-NG", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit", hour12: true, timeZone: "Africa/Lagos" });
}

function Tile({ label, value }: { label: string; value: string }) {
  return (
    <div className="relative overflow-hidden border border-border bg-surface-2 px-4 py-3">
      <div className="absolute inset-x-0 top-0 h-0.5 bg-brand" />
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">{label}</div>
      <div className="mt-1 text-xl font-semibold text-text">{value}</div>
    </div>
  );
}

export default function PaymentInbox() {
  const [data, setData] = useState<InboxData | null>(null);
  const [config, setConfig] = useState<FeedConfig | null>(null);
  const [bookings, setBookings] = useState<BookingLite[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState<FeedConfig | null>(null);
  const [matchId, setMatchId] = useState("");
  const [pick, setPick] = useState("");

  const [ignoreId, setIgnoreId] = useState("");
  const [reason, setReason] = useState("");

  const load = useCallback(async () => {
    setError(""); setNotice("");
    try {
      const [cfg, list, books] = await Promise.all([
        feedConfigGet() as unknown as FeedConfig,
        inboxList() as unknown as InboxData,
        bookingsList("", "") as unknown as BookingLite[],
      ]);
      setConfig(cfg); setDraft(cfg); setData(list); setBookings(books);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  const pollNow = async () => {
    setBusy(true); setError(""); setNotice("");
    try {
      const r = (await feedPoll()) as unknown as Record<string, number | string>;
      setNotice(r.count && Number(r.count) > 0
        ? `Polled: ${r.count} new payment${Number(r.count) === 1 ? "" : "s"} brought in.`
        : "Polled. Nothing new since the last pull.");
      if (r.skipped && Number(r.skipped) > 0) setNotice((n) => `${n} ${r.skipped} row${Number(r.skipped) === 1 ? "" : "s"} skipped as unreadable or unpaid.`);
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally { setBusy(false); }
  };

  const saveConfig = async () => {
    if (!draft) return;
    setBusy(true); setError(""); setNotice("");
    try {
      await feedConfigSave({ provider: draft.provider, mode: draft.mode, apiKey: draft.apiKey, secretKey: draft.secretKey ?? "", merchantReference: draft.merchantReference ?? "", intervalMinutes: draft.intervalMinutes });
      setNotice("Feed settings saved.");
      setEditing(false);
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally { setBusy(false); }
  };

  const doMatch = async () => {
    if (!matchId || !pick) return;
    setBusy(true); setError(""); setNotice("");
    try {
      await inboxMatch(matchId, pick);
      setNotice("Payment posted to the booking's folio.");
      setMatchId(""); setPick("");
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally { setBusy(false); }
  };

  const doIgnore = async () => {
    if (!ignoreId || !reason.trim()) { setError("A reason is required to take a row out of the inbox."); return; }
    setBusy(true); setError(""); setNotice("");
    try {
      await inboxIgnore(ignoreId, reason.trim());
      setNotice("Row ignored. It can be brought back.");
      setIgnoreId(""); setReason("");
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally { setBusy(false); }
  };

  const rows = data?.rows ?? [];
  const open = useMemo(() => rows.filter(r => r.status === "new"), [rows]);
  const waiting = useMemo(() => rows.filter(r => r.status === "matched" || r.status === "posted" || r.status === "ignored"), [rows]);
  const matchRow = rows.find(r => r.id === matchId) ?? null;
  const matchBookings = useMemo(() => {
    const q = pick.trim().toLowerCase();
    const cands = q ? bookings.filter(b => b.code.toLowerCase().includes(q) || b.guestName.toLowerCase().includes(q)) : bookings;
    return cands.slice(0, 8);
  }, [bookings, pick]);

  return (
    <div className="space-y-4">
      {error ? <div className="border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</div> : null}
      {notice ? <div className="border border-ok/40 bg-ok/10 px-3 py-2 text-sm text-ok">{notice}</div> : null}

      <div className="grid gap-3 sm:grid-cols-3">
        <Tile label="Waiting to match" value={String(data?.count ?? 0)} />
        <Tile label="Money waiting" value={naira(data?.pendingKobo ?? 0)} />
        <Tile label="Feed" value={config ? PROVIDER_LABEL[config.provider] ?? config.provider : "None configured"} />
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <Button onClick={pollNow} disabled={busy}>{busy ? "Working…" : "Poll now"}</Button>
        <Button variant="ghost" onClick={() => { setDraft(config); setEditing(true); }} disabled={!config}>Feed settings</Button>
        {config?.lastPoll ? <span className="text-xs text-muted">Last poll {timeLabel(config.lastPoll)}</span> : <span className="text-xs text-muted">Never polled</span>}
        {config && config.provider !== "none" && config.mode === "polling"
          ? <span className="text-xs text-muted">Auto-poll every {config.intervalMinutes} minute{config.intervalMinutes === 1 ? "" : "s"} while the app is open</span>
          : null}
      </div>

      {editing && draft ? (
        <div className="border border-border bg-surface-2 p-4 space-y-3">
          <div className="text-sm font-semibold text-text">Payment feed settings</div>
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="block text-sm">
              <span className="text-muted">Provider</span>
              <Select className="mt-1" value={draft.provider} onChange={e => setDraft({ ...draft, provider: e.target.value, mode: e.target.value === "none" ? "manual" : draft.mode })}>
                <option value="none">None</option>
                <option value="mock">Demo feed</option>
                <option value="moniepoint">Moniepoint POS</option>
                <option value="monnify">Monnify transfers</option>
              </Select>
            </label>
            <label className="block text-sm">
              <span className="text-muted">How money arrives</span>
              <Select className="mt-1" value={draft.mode} onChange={e => setDraft({ ...draft, mode: e.target.value })} disabled={draft.provider === "none"}>
                <option value="manual">Manual: poll only when I press Poll now</option>
                <option value="polling">Automatic: pull every few minutes</option>
              </Select>
            </label>
            {draft.provider === "moniepoint" ? (
              <>
                <label className="block text-sm sm:col-span-2">
                  <span className="text-muted">API key</span>
                  <Input className="mt-1" type="password" value={draft.apiKey} onChange={e => setDraft({ ...draft, apiKey: e.target.value })} placeholder="Moniepoint API key (at least 8 characters)" />
                </label>
                <label className="block text-sm">
                  <span className="text-muted">Merchant reference</span>
                  <Input className="mt-1" value={draft.merchantReference ?? ""} onChange={e => setDraft({ ...draft, merchantReference: e.target.value })} placeholder="e.g. CACTUS-GOMBE" />
                </label>
              </>
            ) : null}
            {draft.provider === "monnify" ? (
              <>
                <label className="block text-sm">
                  <span className="text-muted">API key</span>
                  <Input className="mt-1" type="password" value={draft.apiKey} onChange={e => setDraft({ ...draft, apiKey: e.target.value })} placeholder="Monnify API key" />
                </label>
                <label className="block text-sm">
                  <span className="text-muted">Secret key</span>
                  <Input className="mt-1" type="password" value={draft.secretKey ?? ""} onChange={e => setDraft({ ...draft, secretKey: e.target.value })} placeholder="Monnify secret key" />
                </label>
              </>
            ) : null}
            <label className="block text-sm">
              <span className="text-muted">Poll interval (minutes)</span>
              <Input className="mt-1" type="number" min={1} max={60} value={draft.intervalMinutes} onChange={e => setDraft({ ...draft, intervalMinutes: Number(e.target.value) })} disabled={draft.provider === "none" || draft.mode !== "polling"} />
            </label>
          </div>
          <div className="flex gap-2">
            <Button onClick={saveConfig} disabled={busy}>Save</Button>
            <Button variant="ghost" onClick={() => setEditing(false)}>Cancel</Button>
          </div>
        </div>
      ) : null}

      <DataTable>
        <thead>
          <tr>
            <Th>Provider</Th>
            <Th>Source</Th>
            <Th>Time</Th>
            <Th>Narration</Th>
            <Th>Amount</Th>
            <Th>Status</Th>
            <Th>Booking</Th>
            <Th></Th>
          </tr>
        </thead>
        {open.length === 0 && waiting.length === 0 ? (
          <tr><Td className="text-muted" colSpan={8}>Nothing reported yet. Poll the feed or wait for the next automatic pull.</Td></tr>
        ) : null}
        {open.map(r => (
          <tr key={r.id}>
            <Td>{PROVIDER_LABEL[r.provider] ?? r.provider}</Td>
            <Td>{SOURCE_LABEL[r.source] ?? r.source}</Td>
            <Td>{timeLabel(r.occurredAt)}</Td>
            <Td className="max-w-[16rem] truncate" title={r.narration}>{r.narration}</Td>
            <Td className="font-semibold">{naira(r.amountKobo)}</Td>
            <Td><Badge tone={STATUS_TONE[r.status] ?? "muted"}>{r.status}</Badge></Td>
            <Td>
              {r.bookingCode ? <span className="text-xs">{r.bookingCode} · {r.guestName}</span> : <Button variant="ghost" onClick={() => { setMatchId(r.id); setPick(r.bookingCode ?? ""); }}>Match</Button>}
            </Td>
            <Td>
              <Button variant="ghost" onClick={() => { setIgnoreId(r.id); setReason(""); }}>Ignore</Button>
            </Td>
          </tr>
        ))}
        {waiting.map(r => (
          <tr key={r.id} className="opacity-70">
            <Td>{PROVIDER_LABEL[r.provider] ?? r.provider}</Td>
            <Td>{SOURCE_LABEL[r.source] ?? r.source}</Td>
            <Td>{timeLabel(r.occurredAt)}</Td>
            <Td className="max-w-[16rem] truncate" title={r.narration}>{r.narration}</Td>
            <Td className="font-semibold">{naira(r.amountKobo)}</Td>
            <Td><Badge tone={STATUS_TONE[r.status] ?? "muted"}>{r.status}</Badge></Td>
            <Td>{r.bookingCode ? <span className="text-xs">{r.bookingCode} · {r.guestName}</span> : r.ignoredReason ? <span className="text-xs text-muted">{r.ignoredReason}</span> : null}</Td>
            <Td>
              {r.status === "ignored"
                ? <Button variant="ghost" onClick={async () => { await inboxIgnore(r.id, "", true); await load(); }}>Restore</Button>
                : r.status === "matched"
                  ? <Button variant="ghost" onClick={() => { setMatchId(r.id); setPick(r.matchedBookingId); }}>Post</Button>
                  : null}
            </Td>
          </tr>
        ))}
      </DataTable>

      {matchRow ? (
        <div className="border border-border bg-surface-2 p-4 space-y-3">
          <div className="text-sm font-semibold text-text">
            Post {naira(matchRow.amountKobo)} to a booking
          </div>
          <p className="text-xs text-muted">
            The money posts as a {matchRow.source === "pos" ? "Point of Sale" : "Transfer"} deposit on the booking you pick, recorded under your name. The amount comes from the provider; you cannot change it here.
          </p>
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="block text-sm">
              <span className="text-muted">Find the booking</span>
              <Input className="mt-1" value={pick} onChange={e => setPick(e.target.value)} placeholder="Booking code or guest name" />
              <div className="mt-2 space-y-1">
                {matchBookings.map(b => (
                  <button key={b.id} type="button"
                    className={"block w-full border px-2 py-1 text-left text-xs " + (pick === b.id ? "border-brand bg-brand/10 text-text" : "border-border text-muted hover:text-text")}
                    onClick={() => setPick(b.id)}>
                    <span className="font-semibold text-text">{b.code}</span> · {b.guestName} · {b.status} · out {b.checkOut}
                  </button>
                ))}
                {matchBookings.length === 0 ? <div className="text-xs text-muted">No bookings match that search.</div> : null}
              </div>
            </label>

          </div>
          <div className="flex gap-2">
            <Button onClick={doMatch} disabled={busy || !pick}>Post payment</Button>
            <Button variant="ghost" onClick={() => { setMatchId(""); setPick(""); }}>Cancel</Button>
          </div>
        </div>
      ) : null}

      {ignoreId ? (
        <div className="border border-border bg-surface-2 p-4 space-y-3">
          <div className="text-sm font-semibold text-text">Ignore this payment</div>
          <p className="text-xs text-muted">Say why it does not belong to the hotel. A Manager or above records the reason; the row can be brought back later.</p>
          <Input value={reason} onChange={e => setReason(e.target.value)} placeholder="Reason, e.g. personal transfer, duplicate" />
          <div className="flex gap-2">
            <Button onClick={doIgnore} disabled={busy}>Ignore</Button>
            <Button variant="ghost" onClick={() => { setIgnoreId(""); setReason(""); }}>Cancel</Button>
          </div>
        </div>
      ) : null}
    </div>
  );
}
