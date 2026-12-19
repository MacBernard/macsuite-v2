// Settings (correction list #6 item 5): onboarding's configuration, kept
// controllable after setup from the header's Settings button. The manager and
// the Administrator keep the hotel's branding and letterhead; the module
// switches and the payment feed stay with the Administrator (the Developer
// passes every gate). A normal user sees only their own profile.
import { useEffect, useState } from "react";
import { backupsConfigGet, backupsConfigSave, backupsList, backupsRunNow, feedConfigGet, feedConfigSave, lanCloudSet, lanHostGet, lanHostSet, lanJoinCodeGet, lanSyncRun, lanSyncTargetGet, mailConfigGet, mailConfigSave, settingsUpdate } from "../api";
import { PRESETS } from "../theme";
import Letterhead from "../components/Letterhead";
import { LETTERHEAD_TEMPLATES, DEFAULT_LETTERHEAD_TEMPLATE } from "../lib/letterheadTemplates";
import { extractPrimaryColor } from "../lib/logoColor";
import { DiagnosticsPanels } from "./Diagnostics";
import { canManageHotel } from "../lib/roles";
import { Button } from "../components/ui/button";
import { Field, Input, Select } from "../components/ui/input";
import type { Profile } from "../lib/types";

const MODULES: { key: keyof Profile["features"]; label: string; hint: string }[] = [
  { key: "accommodation", label: "Accommodation", hint: "Rooms, the rack, bookings, the guest chart and the desk" },
  { key: "bar", label: "Bar", hint: "The bar's POS, orders and stock" },
  { key: "restaurant", label: "Restaurant", hint: "The restaurant's POS, orders and stock" },
  { key: "laundry", label: "Laundry", hint: "Laundry services and orders" },
  { key: "smartDoors", label: "Smart doors", hint: "Keycards and smart locks" },
];

const isAdmin = (role: string) => role === "Administrator" || role === "Developer";

type FeedForm = { provider: string; apiKey: string; secretKey: string; merchantReference: string; amountUnit: string };

const hexOk = (v: string) => /^#[0-9a-fA-F]{3,8}$/.test(v.trim());

export default function SettingsScreen({ role, user, profile, onOpenHotelDetails, onSaved }: {
  role: string; user: string; profile: Profile | null;
  onOpenHotelDetails: () => void; onSaved: (p: Profile) => void;
}) {
  const manage = canManageHotel(role);
  const admin = isAdmin(role);
  // Correction list #9 item 2 (Benedict, Dec 18 2026): diagnostics lives
  // here now, open to the same eyes the old sidebar tab had.
  const canDiagnostics = role === "Administrator" || role === "Manager" || role === "Developer";
  const [brand, setBrand] = useState(profile?.paletteBrand ?? "#1E5B3F");
  const [accent, setAccent] = useState(profile?.paletteAccent ?? "#B8892B");
  // The letterhead template system (Benedict, Dec 18 2026): the design the
  // client chose, its accent line colour and the watermark switch.
  const [lhTemplate, setLhTemplate] = useState(profile?.lhTemplate ?? DEFAULT_LETTERHEAD_TEMPLATE);
  const [lhAccentHex, setLhAccentHex] = useState(profile?.lhAccent || profile?.paletteAccent || "#B8892B");
  const [lhWm, setLhWm] = useState((profile?.lhWatermark ?? 1) === 1);
  const [feat, setFeat] = useState<Profile["features"]>({
    accommodation: false, bar: false, restaurant: false, laundry: false, smartDoors: false,
  });
  const [feed, setFeed] = useState<FeedForm>({ provider: "none", apiKey: "", secretKey: "", merchantReference: "", amountUnit: "auto" });
  // The hotel's mail server (correction list #6 item 2): every emailed
  // document and confirmation leaves through it.
  const [smtp, setSmtp] = useState({ host: "", port: "587", username: "", password: "", fromName: "", secure: "starttls" });
  const [smtpMeta, setSmtpMeta] = useState<{ configured: boolean; hasPassword: boolean }>({ configured: false, hasPassword: false });
  // LAN host mode, stage 1 (Benedict, Dec 18 2026): the radio pair he
  // specified. Client mode arrives with stage 2 and stays disabled until
  // then, shown so the shape is visible from day one.
  const [lanMode, setLanMode] = useState<"standalone" | "host">("standalone");
  const [lanPort, setLanPort] = useState(5177);
  const [lanRunning, setLanRunning] = useState(false);
  // Stage 2: the hotel's join code, shown beside the switch so the admin
  // can read it out to a client machine without hunting for it.
  const [lanCode, setLanCode] = useState("");
  // Stage 3 (Benedict, Dec 18 2026): the machine's replication target and
  // the Developer's mirror address. Sync is automatic while the app is
  // open; this panel shows it and offers a manual push-and-pull.
  const [lanSyncCfg, setLanSyncCfg] = useState<{ configured: boolean; url?: string; hasCode?: boolean; joined?: boolean; hotelName?: string }>({ configured: false });
  const [cloudUrl, setCloudUrl] = useState("");
  const [cloudCode, setCloudCode] = useState("");
  const [syncNote, setSyncNote] = useState("");
  // Backups (Benedict's backup plan, Dec 19 2026): the automatic rolling
  // snapshots of the database file, with a manual "Back up now".
  // A failed backup attempt records its error as a small JSON record; the
// badge in the Backups panel reads it back humanly.
const backupErrorText = (raw: string): string => {
  try {
    const e = JSON.parse(raw) as { at?: string; error?: string };
    return [e.at, e.error].filter(Boolean).join(": ");
  } catch {
    return raw;
  }
};

const [backups, setBackups] = useState<{ enabled: boolean; interval: string; keep: number; folder: string; secondFolder: string; primaryFolder: string; lastRun: string; lastError: string }>({ enabled: true, interval: "daily", keep: 14, folder: "", secondFolder: "", primaryFolder: "", lastRun: "", lastError: "" });
  const [backupFiles, setBackupFiles] = useState<Array<{ folder: string; name: string; bytes: number; modified: number }>>([]);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [note, setNote] = useState("");

  useEffect(() => {
    if (!profile) return;
    setBrand(profile.paletteBrand);
    setAccent(profile.paletteAccent);
    setLhTemplate(profile.lhTemplate ?? DEFAULT_LETTERHEAD_TEMPLATE);
    setLhAccentHex(profile.lhAccent || profile.paletteAccent);
    setLhWm((profile.lhWatermark ?? 1) === 1);
    setFeat({ ...profile.features });
  }, [profile]);

  useEffect(() => {
    if (!admin) return;
    feedConfigGet().then((r) => {
      const cfg = (r as { config?: Record<string, unknown> }).config ?? {};
      setFeed({
        provider: (cfg.provider as string) ?? "none",
        apiKey: (cfg.apiKey as string) ?? "",
        secretKey: (cfg.secretKey as string) ?? "",
        merchantReference: (cfg.merchantReference as string) ?? "",
        amountUnit: (cfg.amountUnit as string) ?? "auto",
      });
    }).catch((e) => setError(String(e)));
  }, [admin]);

  useEffect(() => {
    if (!admin) return;
    backupsConfigGet().then((r) => setBackups((b) => ({ ...b, ...(r as Partial<typeof b>) }))).catch((e) => setError(String(e)));
    backupsList().then((r) => setBackupFiles(((r as { items?: Array<{ folder: string; name: string; bytes: number; modified: number }> }).items) ?? [])).catch(() => {});
  }, [admin]);

  useEffect(() => {
    if (!admin) return;
    mailConfigGet().then((r) => {
      const cfg = r as Record<string, unknown>;
      if (cfg.configured) {
        setSmtp((s) => ({ ...s, host: (cfg.host as string) ?? "", port: String((cfg.port as number) ?? 587), username: (cfg.username as string) ?? "", fromName: (cfg.fromName as string) ?? "", secure: (cfg.secure as string) ?? "starttls" }));
        setSmtpMeta({ configured: true, hasPassword: !!cfg.hasPassword });
      }
    }).catch((e) => setError(String(e)));
  }, [admin]);

  useEffect(() => {
    if (!admin) return;
    lanHostGet().then((r) => {
      setLanMode((r as { enabled?: boolean }).enabled ? "host" : "standalone");
      setLanPort((r as { port?: number }).port ?? 5177);
      setLanRunning(!!(r as { running?: boolean }).running);
      lanJoinCodeGet().then((c) => setLanCode((c as { code?: string }).code ?? "")).catch(() => {});
      lanSyncTargetGet().then((t) => {
        const c = t as { configured?: boolean; url?: string; hasCode?: boolean; joined?: boolean; hotelName?: string };
        setLanSyncCfg({ configured: !!c.configured, url: c.url, hasCode: c.hasCode, joined: c.joined, hotelName: c.hotelName });
        setCloudUrl(c.url ?? "");
      }).catch(() => {});
    }).catch(() => { /* the panel just shows the stored state as off */ });
  }, [admin]);

  // Stage 3: a manual push-and-pull with the machine's mirror.
  const syncNow = async () => {
    setBusy("sync"); setError(""); setNote(""); setSyncNote("");
    try {
      const r = (await lanSyncRun()) as { pushed?: number; pulled?: number; seeded?: boolean };
      setSyncNote(r.seeded ? "Full copy pulled." : `Pushed ${r.pushed ?? 0}, pulled ${r.pulled ?? 0}.`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setBusy("");
  };
  // The Developer points this machine at the hotel's mirror.
  const saveCloud = async () => {
    setBusy("cloud"); setError(""); setNote("");
    try {
      await lanCloudSet({ url: cloudUrl.trim(), joinCode: cloudCode.trim() || undefined });
      const t = (await lanSyncTargetGet()) as { configured?: boolean; url?: string; hasCode?: boolean; joined?: boolean; hotelName?: string };
      setLanSyncCfg({ configured: !!t.configured, url: t.url, hasCode: t.hasCode, joined: t.joined, hotelName: t.hotelName });
      setCloudCode("");
      setNote("Mirror saved.");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setBusy("");
  };

  const saveLan = async () => {
    setBusy("lan"); setError(""); setNote("");
    try {
      const r = await lanHostSet(lanMode === "host");
      const res = r as { running?: boolean };
      setLanRunning(!!res.running);
      setNote(res.running
        ? "This computer now serves the hotel\u2019s data on the premises network."
        : "The network service is off. This computer keeps its own data.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const savePalette = async () => {
    if (!hexOk(brand) || !hexOk(accent)) { setError("Colours must be hex values, like #1E5B3F."); return; }
    setBusy("palette"); setError(""); setNote("");
    try {
      await settingsUpdate({ paletteBrand: brand.trim(), paletteAccent: accent.trim() });
      if (profile) onSaved({ ...profile, paletteBrand: brand.trim(), paletteAccent: accent.trim() });
      setNote("Branding saved. The colours apply across the app.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const saveLetterhead = async () => {
    if (!hexOk(lhAccentHex)) { setError("The accent colour must be a hex value, like #1F3B2C."); return; }
    setBusy("lh"); setError(""); setNote("");
    try {
      await settingsUpdate({ letterheadTemplate: lhTemplate, letterheadAccent: lhAccentHex.trim(), letterheadWatermark: lhWm ? 1 : 0 });
      if (profile) onSaved({ ...profile, lhTemplate, lhAccent: lhAccentHex.trim(), lhAccentManual: 1, lhWatermark: lhWm ? 1 : 0 });
      setNote("Letterhead saved. Every document now leads with this design.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  // The accent line takes the logo's own primary colour, read off the image.
  const autoFromLogo = async () => {
    if (!profile?.logoDataUrl) return;
    setBusy("lh-auto"); setError(""); setNote("");
    try {
      const colour = await extractPrimaryColor(profile.logoDataUrl);
      if (!colour) { setNote("Could not read a colour from the logo; pick the accent by hand."); return; }
      await settingsUpdate({ letterheadAccent: colour });
      setLhAccentHex(colour);
      if (profile) onSaved({ ...profile, lhAccent: colour, lhAccentManual: 1 });
      setNote(`Accent set from the logo: ${colour}.`);
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const saveFeatures = async () => {
    setBusy("features"); setError(""); setNote("");
    try {
      await settingsUpdate({ features: feat });
      if (profile) onSaved({ ...profile, features: { ...feat } });
      setNote("Modules saved. Switched-off modules leave every screen.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const saveFeed = async () => {
    setBusy("feed"); setError(""); setNote("");
    try {
      await feedConfigSave({ provider: feed.provider, mode: "manual", apiKey: feed.apiKey, secretKey: feed.secretKey, merchantReference: feed.merchantReference, amountUnit: feed.amountUnit });
      setNote("Payment feed saved.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const saveMail = async () => {
    setBusy("mail"); setError(""); setNote("");
    try {
      await mailConfigSave({ host: smtp.host.trim(), port: Number(smtp.port) || 0, username: smtp.username.trim(), password: smtp.password, fromName: smtp.fromName.trim(), secure: smtp.secure });
      const fresh = (await mailConfigGet()) as Record<string, unknown>;
      setSmtpMeta({ configured: !!fresh.configured, hasPassword: !!fresh.hasPassword });
      setSmtp((s) => ({ ...s, password: "" }));
      setNote("Mail server saved. The desk can now send documents and confirmations by email.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const saveBackups = async () => {
    setBusy("backups"); setError(""); setNote("");
    try {
      await backupsConfigSave({ enabled: backups.enabled, interval: backups.interval, keep: Number(backups.keep) || 14, folder: backups.folder.trim(), secondFolder: backups.secondFolder.trim() });
      const fresh = (await backupsConfigGet()) as Partial<typeof backups>;
      setBackups((b) => ({ ...b, ...fresh }));
      setNote("Backup settings saved.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  const runBackups = async () => {
    setBusy("backup-now"); setError(""); setNote("");
    try {
      await backupsRunNow();
      const fresh = (await backupsConfigGet()) as Partial<typeof backups>;
      setBackups((b) => ({ ...b, ...fresh }));
      const list = (await backupsList()) as { items?: Array<{ folder: string; name: string; bytes: number; modified: number }> };
      setBackupFiles(list.items ?? []);
      setNote("Backup taken.");
    } catch (e) { setError(String(e)); } finally { setBusy(""); }
  };

  return (
    <div className="mx-auto max-w-3xl space-y-4 pb-10">
      {error && <p className="rounded-[var(--radius-control)] border border-red-300 bg-red-50 px-3 py-2 text-xs text-red-700 dark:border-red-800 dark:bg-red-950/40 dark:text-red-300">{error}</p>}
      {note && <p className="rounded-[var(--radius-control)] border border-emerald-300 bg-emerald-50 px-3 py-2 text-xs text-emerald-800 dark:border-emerald-800 dark:bg-emerald-950/40 dark:text-emerald-300">{note}</p>}

      <section className="space-y-2 rounded-[var(--radius-card)] border border-border bg-surface p-4">
        <h2 className="text-sm font-semibold text-text">My profile</h2>
        <p className="text-sm text-text">Signed in as <span className="font-semibold">{user}</span></p>
        <p className="text-xs text-muted">Role: {role}. Your account and anything sensitive are kept by the Administrator.</p>
      </section>

      {manage && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Hotel details</h2>
          <p className="text-xs text-muted">The letterhead every printed document leads with: name, address, phone, email, logo, the bank block, the RC number, the signature and the stamp.</p>
          <Button onClick={onOpenHotelDetails}>Edit hotel details</Button>
        </section>
      )}

      {manage && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Branding</h2>
          <div className="flex flex-wrap gap-2">
            {Object.entries(PRESETS).map(([key, p]) => (
              <button key={key} type="button" onClick={() => { setBrand(p.brand); setAccent(p.accent); }}
                title={`${key}: ${p.brand} on ${p.accent}`}
                className="flex items-center gap-1.5 rounded-[var(--radius-control)] border border-border bg-surface-2 px-2 py-1 text-xs text-text hover:bg-surface">
                <span className="h-3 w-3 rounded-full" style={{ background: p.brand }} />
                <span className="h-3 w-3 rounded-full" style={{ background: p.accent }} />
                <span className="capitalize">{key}</span>
              </button>
            ))}
          </div>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="Brand colour"><input type="color" value={brand} onChange={(e) => setBrand(e.target.value)} className="h-9 w-14 cursor-pointer rounded-[var(--radius-control)] border border-border bg-surface p-1" /></Field>
            <Field label="Brand (hex)"><Input value={brand} onChange={(e) => setBrand(e.target.value)} className="w-28" /></Field>
            <Field label="Accent colour"><input type="color" value={accent} onChange={(e) => setAccent(e.target.value)} className="h-9 w-14 cursor-pointer rounded-[var(--radius-control)] border border-border bg-surface p-1" /></Field>
            <Field label="Accent (hex)"><Input value={accent} onChange={(e) => setAccent(e.target.value)} className="w-28" /></Field>
            <Button onClick={savePalette} disabled={busy === "palette"}>{busy === "palette" ? "Saving..." : "Save branding"}</Button>
          </div>
        </section>
      )}

      {manage && profile && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Letterhead</h2>
          <p className="text-xs text-muted">The design every printed document, export and emailed copy leads with. The previews draw with this hotel's own details.</p>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            {LETTERHEAD_TEMPLATES.map((t) => (
              <button key={t.id} type="button" onClick={() => setLhTemplate(t.id)}
                className={`rounded-[var(--radius-sm)] border p-2 text-left transition hover:bg-surface-2 ${lhTemplate === t.id ? "border-2 border-current" : "border-border"}`}
                style={lhTemplate === t.id ? { borderColor: lhAccentHex } : undefined}>
                <div className="relative h-28 overflow-hidden rounded-[var(--radius-sm)] border border-border bg-white">
                  <div className="pointer-events-none absolute left-0 top-0 origin-top-left" style={{ transform: "scale(0.3)", width: "333.4%" }}>
                    <div className="p-6">
                      <Letterhead profile={{ ...profile, lhTemplate: t.id, lhWatermark: 0 }} documentTitle="Invoice" meta={[{ label: "Document no", value: "INV-0001" }]} />
                    </div>
                  </div>
                </div>
                <div className="mt-1.5 text-xs font-semibold text-text">{t.name}{t.id === DEFAULT_LETTERHEAD_TEMPLATE && <span className="ml-1 font-normal text-muted">(default)</span>}</div>
                <div className="text-[10px] leading-4 text-muted">{t.hint}</div>
              </button>
            ))}
          </div>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="Accent line colour">
              <input type="color" value={lhAccentHex} onChange={(e) => setLhAccentHex(e.target.value)} className="h-9 w-14 cursor-pointer rounded-[var(--radius-control)] border border-border bg-surface p-1" />
            </Field>
            <Field label="Accent (hex)">
              <Input value={lhAccentHex} onChange={(e) => setLhAccentHex(e.target.value)} className="w-28" />
            </Field>
            <Button variant="ghost" onClick={autoFromLogo} disabled={busy === "lh-auto" || !profile.logoDataUrl}>
              {busy === "lh-auto" ? "Reading..." : "Auto from logo"}
            </Button>
            <label className="flex items-center gap-2 text-xs text-text">
              <input type="checkbox" checked={lhWm} onChange={(e) => setLhWm(e.target.checked)} />
              Watermark the full sheets with the logo
            </label>
            <Button onClick={saveLetterhead} disabled={busy === "lh"}>{busy === "lh" ? "Saving..." : "Save letterhead"}</Button>
          </div>
        </section>
      )}

      {admin && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Modules</h2>
          <p className="text-xs text-muted">Switching a module off removes it from every screen. These switches belong to the Administrator; the Developer passes every gate.</p>
          <div className="space-y-2">
            {MODULES.map((m) => (
              <label key={m.key} className="flex items-start gap-2.5 text-sm text-text">
                <input type="checkbox" checked={feat[m.key]} onChange={(e) => setFeat({ ...feat, [m.key]: e.target.checked })} className="mt-0.5" />
                <span><span className="font-medium">{m.label}</span> <span className="text-xs text-muted">— {m.hint}</span></span>
              </label>
            ))}
          </div>
          <Button onClick={saveFeatures} disabled={busy === "features"}>{busy === "features" ? "Saving..." : "Save modules"}</Button>
        </section>
      )}

      {admin && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Payment feed</h2>
          <p className="text-xs text-muted">Where payment inbox rows come from. Live polling arrives with the next phase; today the desk records payments by hand.</p>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="Provider">
              <Select value={feed.provider} onChange={(e) => setFeed({ ...feed, provider: e.target.value })}>
                <option value="none">None for now</option>
                <option value="mock">Demo feed (walk the flow)</option>
                <option value="moniepoint">Moniepoint POS</option>
                <option value="monnify">Monnify transfers</option>
              </Select>
            </Field>
            {feed.provider === "moniepoint" && <Field label="API key"><Input value={feed.apiKey} onChange={(e) => setFeed({ ...feed, apiKey: e.target.value })} className="w-56" /></Field>}
            {(feed.provider === "moniepoint" || feed.provider === "monnify") && <Field label="Secret key"><Input value={feed.secretKey} onChange={(e) => setFeed({ ...feed, secretKey: e.target.value })} className="w-56" /></Field>}
            {feed.provider === "monnify" && <Field label="Merchant reference"><Input value={feed.merchantReference} onChange={(e) => setFeed({ ...feed, merchantReference: e.target.value })} className="w-56" /></Field>}
            {(feed.provider === "moniepoint" || feed.provider === "monnify") && (
              <Field label="Amount unit">
                <Select value={feed.amountUnit} onChange={(e) => setFeed({ ...feed, amountUnit: e.target.value })}>
                  <option value="auto">Auto (read the shape)</option>
                  <option value="kobo">Kobo (minor units)</option>
                  <option value="naira">Naira</option>
                </Select>
              </Field>
            )}
            {(feed.provider === "moniepoint" || feed.provider === "monnify") && feed.amountUnit === "auto" && (
              <p className="w-full text-xs text-muted">Auto reads a whole number as kobo and anything with a decimal as naira. Once the live API is connected, pin Kobo or Naira here so no amount is ever guessed.</p>
            )}
            <Button onClick={saveFeed} disabled={busy === "feed" || feed.provider === "none"}>{busy === "feed" ? "Saving..." : "Save feed"}</Button>
          </div>
        </section>
      )}

      {admin && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Backups</h2>
          <p className="text-xs text-muted">Automatic rolling snapshots of the whole database file, every booking, guest, payment and setting included. A snapshot is a consistent copy taken even while the desk works. Restore (putting an older snapshot back after a crash) comes with the next stage.</p>
          <label className="flex items-start gap-2.5 text-sm text-text">
            <input type="checkbox" checked={backups.enabled} onChange={(e) => setBackups({ ...backups, enabled: e.target.checked })} className="mt-0.5" />
            <span><span className="font-medium">Automatic backups</span> <span className="text-xs text-muted">— {backups.interval === "weekly" ? "one snapshot a week" : "one snapshot a day"}, keeping the latest {backups.keep || 14}</span></span>
          </label>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="How often">
              <Select value={backups.interval} onChange={(e) => setBackups({ ...backups, interval: e.target.value })}>
                <option value="daily">Every day</option>
                <option value="weekly">Every week</option>
              </Select>
            </Field>
            <Field label="Keep the latest">
              <Input type="number" min={1} max={365} value={backups.keep} onChange={(e) => setBackups({ ...backups, keep: Number(e.target.value) })} className="w-24" />
            </Field>
            <Button onClick={runBackups} disabled={busy === "backup-now"}>{busy === "backup-now" ? "Backing up..." : "Back up now"}</Button>
          </div>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="Backup folder (empty = the app's own data folder)">
              <Input value={backups.folder} onChange={(e) => setBackups({ ...backups, folder: e.target.value })} className="w-72" />
            </Field>
            <Field label="Second folder (optional, e.g. an external drive)">
              <Input value={backups.secondFolder} onChange={(e) => setBackups({ ...backups, secondFolder: e.target.value })} className="w-72" />
            </Field>
            <Button onClick={saveBackups} disabled={busy === "backups"}>{busy === "backups" ? "Saving..." : "Save backup settings"}</Button>
          </div>
          <p className="text-xs text-muted">Snapshots go to <span className="font-medium">{backups.primaryFolder || "…"}</span>. Last backup: {backups.lastRun || "never"}.</p>
          {backups.lastError && (
            <p className="text-xs text-red-600 dark:text-red-300">Last failed backup attempt: {backupErrorText(backups.lastError)}</p>
          )}
          {backupFiles.length > 0 && (
            <div className="space-y-1">
              {backupFiles.slice(0, 8).map((f) => (
                <p key={`${f.folder}-${f.name}`} className="text-xs text-muted">{f.name} · {(f.bytes / 1048576).toFixed(1)} MB · {f.folder === "second" ? "second folder" : "primary folder"}</p>
              ))}
            </div>
          )}
        </section>
      )}

      {admin && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Mail server (SMTP)</h2>
          <p className="text-xs text-muted">
            The hotel's own mail account sends every emailed document and confirmation: receipts, folios, invoices, guest bills and reservation confirmations.
            {smtpMeta.configured ? " A server is configured." : " No server is configured yet."}
          </p>
          <div className="flex flex-wrap items-end gap-3">
            <Field label="Host" required><Input value={smtp.host} onChange={(e) => setSmtp({ ...smtp, host: e.target.value })} className="w-56" placeholder="smtp.gmail.com" /></Field>
            <Field label="Port" required><Input value={smtp.port} onChange={(e) => setSmtp({ ...smtp, port: e.target.value })} className="w-20" /></Field>
            <Field label="Username (sending address)" required><Input value={smtp.username} onChange={(e) => setSmtp({ ...smtp, username: e.target.value })} className="w-64" placeholder="front.desk@hotel.com" /></Field>
            <Field label="Password"><Input type="password" value={smtp.password} onChange={(e) => setSmtp({ ...smtp, password: e.target.value })} className="w-48" placeholder={smtpMeta.hasPassword ? "Saved — type to replace" : ""} /></Field>
            <Field label="From name"><Input value={smtp.fromName} onChange={(e) => setSmtp({ ...smtp, fromName: e.target.value })} className="w-48" placeholder={profile?.hotelName ?? ""} /></Field>
            <Field label="Security">
              <Select value={smtp.secure} onChange={(e) => setSmtp({ ...smtp, secure: e.target.value })}>
                <option value="starttls">STARTTLS (port 587)</option>
                <option value="tls">TLS (port 465)</option>
                <option value="none">None (port 25)</option>
              </Select>
            </Field>
            <Button onClick={saveMail} disabled={busy === "mail"}>{busy === "mail" ? "Saving..." : "Save mail server"}</Button>
          </div>
        </section>
      )}

      {admin && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Network (LAN)</h2>
          <p className="text-xs text-muted">
            One computer holds the hotel\u2019s data; the others reach it over the premises network. The host is the machine that already keeps the data; a client machine chooses its role at its own onboarding and connects with one tap.
          </p>
          <div className="space-y-2">
            <label className="flex items-start gap-2.5 text-sm text-text">
              <input type="radio" name="lan-mode" checked={lanMode === "standalone"} onChange={() => setLanMode("standalone")} className="mt-0.5" />
              <span><span className="font-medium">Standalone</span> <span className="text-xs text-muted">\u2014 this computer keeps its own data, as it always has</span></span>
            </label>
            <label className="flex items-start gap-2.5 text-sm text-text">
              <input type="radio" name="lan-mode" checked={lanMode === "host"} onChange={() => setLanMode("host")} className="mt-0.5" />
              <span><span className="font-medium">Host</span> <span className="text-xs text-muted">\u2014 this computer holds the hotel\u2019s data and serves the network</span></span>
            </label>
            <label className="flex items-start gap-2.5 text-sm text-muted">
              <input type="radio" name="lan-mode" disabled className="mt-0.5" />
              <span><span className="font-medium">Client</span> <span className="text-xs">\u2014 connects to the host (chosen at onboarding)</span></span>
            </label>
          </div>
          <div className="flex flex-wrap items-center gap-3">
            <Button onClick={saveLan} disabled={busy === "lan"}>{busy === "lan" ? "Applying..." : "Save network"}</Button>
            <span className="text-xs text-muted" data-testid="lan-status">
              {lanRunning
                ? `Serving the hotel\u2019s data on port ${lanPort}. Other computers reach this one; the first start may ask Windows for firewall permission once.`
                : "Not serving. This computer keeps its own data."}
            </span>
            {lanCode && (
              <span className="text-xs text-muted" data-testid="lan-join-code">
                Clients join with this code: <span className="font-mono font-semibold text-text">{lanCode}</span>
              </span>
            )}
          </div>
          <div className="mt-3 border-t border-border pt-3">
            <div className="text-sm font-semibold text-text">Online replication</div>
            {lanSyncCfg.configured ? (
              <>
                <p className="mt-1 text-xs text-muted" data-testid="lan-sync-target">
                  This machine keeps a full copy of the hotel's data, level with {lanSyncCfg.hotelName || lanSyncCfg.url}. Changes push and pull automatically while the app is open.
                </p>
                <div className="mt-2 flex items-center gap-2">
                  <Button variant="ghost" onClick={syncNow} disabled={busy === "sync"}>{busy === "sync" ? "Syncing..." : "Sync now"}</Button>
                  {syncNote && <span className="text-xs text-muted" data-testid="lan-sync-note">{syncNote}</span>}
                </div>
              </>
            ) : (
              <p className="mt-1 text-xs text-muted">
                No replication target on this machine. In online mode it keeps a full copy of the hotel's data and keeps it level with the hotel's mirror, working offline between syncs.
              </p>
            )}
            {role === "Developer" && (
              <div className="mt-3 space-y-2 rounded-[var(--radius-control)] border border-border bg-surface p-3">
                <div className="text-xs font-semibold text-text">Developer: the hotel's mirror address</div>
                <Field label="Mirror address">
                  <Input value={cloudUrl} onChange={(e) => setCloudUrl(e.target.value)} placeholder="e.g. 102.89.44.10:8080 or cactus.example.com" />
                </Field>
                <Field label="Mirror join code (leave empty to keep the saved one)">
                  <Input value={cloudCode} onChange={(e) => setCloudCode(e.target.value)} placeholder="XXXX-XXXX" />
                </Field>
                <div className="flex gap-2">
                  <Button onClick={saveCloud} disabled={busy === "cloud" || !cloudUrl.trim()}>{busy === "cloud" ? "Saving..." : "Save mirror"}</Button>
                </div>
              </div>
            )}
          </div>
        </section>
      )}

      {canDiagnostics && (
        <section className="space-y-3 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Diagnostics</h2>
          <p className="text-xs text-muted">The build, the database and the last backend error, moved here from its own tab (correction list #9 item 2, Dec 18 2026).</p>
          <DiagnosticsPanels />
        </section>
      )}

      {manage && (
        <section className="space-y-1 rounded-[var(--radius-card)] border border-border bg-surface p-4">
          <h2 className="text-sm font-semibold text-text">Elsewhere</h2>
          <p className="text-xs text-muted">Rooms, rates and licensing live in Administration. Staff accounts and access live in the Administrator tab. The deployment mode sits in Administration too.</p>
        </section>
      )}
    </div>
  );
}
