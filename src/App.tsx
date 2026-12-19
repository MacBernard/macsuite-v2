import { useEffect, useMemo, useState } from "react";
import { getState, lanSyncRun, lanSyncTargetGet, lanTargetInit, login, profileGet, prefsGet, prefsSet, setSessionUser, deskAutoclose, bookingsList, licenseExpiryCheck, VERSION_LABEL, BUILD_INFO } from "./api";
import { applyTheme, type Mode } from "./theme";
import { canOpen, isServiceRole, landingNav } from "./lib/roles";
import type { BookingRow, Profile } from "./lib/types";

type DevShot = { nav?: NavKey; openFirst?: boolean; quickBook?: boolean; doc?: string; dark?: boolean };
const devShot = (): DevShot | null => {
  if (typeof window === "undefined") return null;
  const w = window as unknown as { __DEV_SHOT__?: DevShot; __TAURI_INTERNALS__?: unknown };
  return w.__TAURI_INTERNALS__ ? null : (w.__DEV_SHOT__ ?? null);
};
import Login from "./screens/Login";
import SetupWizard from "./screens/SetupWizard";
import RackView from "./screens/RackView";
import Bookings, { NewBooking, type NewBookingPrefill } from "./screens/Bookings";
import Rooms from "./screens/Rooms";
import Reservations from "./screens/Reservations";
import Guests from "./screens/Guests";
import Housekeeping from "./screens/Housekeeping";
import Keycards from "./screens/Keycards";
import GuestChart from "./screens/GuestChart";
import Payments from "./screens/Payments";
import Accounting from "./screens/Accounting";
import Administrator from "./screens/Administrator";
import ServiceDashboard from "./screens/ServiceDashboard";
import PosScreen from "./screens/PosScreen";
import Organisation from "./screens/Organisation";
import { Sidebar, type NavKey } from "./components/Sidebar";
import ErrorBanner from "./components/ErrorBanner";
import { CommandPalette, type PaletteItem } from "./components/CommandPalette";
import HotelDetails from "./components/HotelDetails";
import SettingsScreen from "./screens/Settings";
import { Settings as SettingsIcon, X } from "lucide-react";
import { Button } from "./components/ui/button";

const TITLES: Record<NavKey, [string, string]> = {
  rack: ["Room rack", "Who is in, who arrives, who leaves"],
  bookings: ["Bookings", "In-house and departed stays · reservations live in their own tab"],
  rooms: ["Rooms", "Housekeeping and maintenance states"],
  reservations: ["Reservations", "Upcoming arrivals holding rooms"],
  housekeeping: ["Housekeeping", "Room servicing tasks and timing"],
  guests: ["Guests", "This hotel's guest book"],
  chart: ["Guest chart", "The in-stay ledger: who is here and what they owe"],
  payments: ["Payments", "Every deposit and payout the desk recorded"],
  accounting: ["Accounting", "Expenditures, the monthly profit and loss, and the numbers that matter"],
  administrator: ["Administrator", "Staff accounts and access"],
  organisation: ["Organisation", "Corporate accounts and their discount rates"],
  keycards: ["Keycards", "Smart keys issued, active and expired"],
  restaurant: ["Restaurant", "Meals charged to stays, today and this month"],
  bar: ["Bar", "Drinks charged to stays, today and this month"],
  laundry: ["Laundry", "Wash and press services charged to stays, today and this month"],
  pos: ["POS", "Restaurant and bar orders, payments and records"],
  settings: ["Settings", "Onboarding's configuration, kept live"],
};

export default function App() {
  const [phase, setPhase] = useState<"loading" | "setup" | "login" | "app">("loading");
  const [hotelName, setHotelName] = useState("");
  const [user, setUser] = useState("");
  const [role, setRole] = useState("");
  const [profile, setProfile] = useState<Profile | null>(null);
  const [nav, setNav] = useState<NavKey>("rack");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [quickBook, setQuickBook] = useState(false);
  const [bookingPrefill, setBookingPrefill] = useState<NewBookingPrefill | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const [mode, setModeState] = useState<Mode>("system");
  const [detailsOpen, setDetailsOpen] = useState(false);
  // Fix 3 (Benedict, Dec 19 2026): the license expiry reminder, fetched
  // once per sign-in. Every seat sees it from 30 days out; it turns red
  // in the last week. The expiry day itself still counts as licensed.
  // Correction list #9 item 2 (Benedict, Dec 19 2026 ~3 PM WAT): from 30
  // days out down to two days left the notice is a pop-up that dismisses
  // itself after eight seconds (one-click close stays); on the last day
  // before expiration and on the expiry day it stays pinned in place.
  const [expiry, setExpiry] = useState<{ daysLeft: number | null; expiresAt: string; modules: string } | null>(null);
  const [expiryToastOpen, setExpiryToastOpen] = useState(true);
  useEffect(() => {
    if (!expiry || typeof expiry.daysLeft !== "number" || expiry.daysLeft < 2 || expiry.daysLeft > 30) return;
    setExpiryToastOpen(true);
    const t = setTimeout(() => setExpiryToastOpen(false), 8000);
    return () => clearTimeout(t);
  }, [expiry]);

  const moduleList = (mods: string) => mods.split(",").map((m) => m.trim()).filter(Boolean).join(", ");

  const paletteOf = (p: Profile | null) => ({ brand: p?.paletteBrand ?? "#1E5B3F", accent: p?.paletteAccent ?? "#B8892B" });

  const setMode = (m: Mode) => {
    setModeState(m);
    applyTheme(paletteOf(profile), m);
    if (user) prefsSet(user, "mode", m).catch(() => {});
  };

  useEffect(() => {
    (async () => {
      // LAN stage 2: a client machine joined a host at its own onboarding.
      // It holds no hotel data, skips setup entirely, and signs in against
      // the host, with every command travelling over the network.
      if (await lanTargetInit()) { setPhase("login"); return; }
      const s = (await getState()) as { setup_complete: boolean; hotel_name: string };
      if (!s.setup_complete) { setPhase("setup"); return; }
      // Screenshot harness: sign in as the developer account straight away.
      const shot = devShot();
      if (shot) {
        const res = (await login("bernard", "dev")) as { ok: boolean; role: string; hotel_name: string };
        if (res.ok) { setHotelName(res.hotel_name); setRole(res.role); setUser("bernard"); setSessionUser("bernard"); setPhase("app"); return; }
      }
      setPhase("login");
    })();
  }, []);

  // Stage 3 (Benedict, Dec 18 2026): on a machine joined to the hotel's
  // mirror, keep the local copy level: one push-and-pull when the app
  // opens, then every two minutes while it stays open. A quiet failure
  // just waits for the next sync; nothing blocks the work in between.
  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setInterval> | null = null;
    lanSyncTargetGet()
      .then((r) => {
        if (!alive || !(r as { configured?: boolean }).configured) return;
        const run = () => { if (alive) lanSyncRun().catch(() => {}); };
        run();
        timer = setInterval(run, 120000);
      })
      .catch(() => {});
    return () => {
      alive = false;
      if (timer) clearInterval(timer);
    };
  }, [phase]);

  // Once the hotel profile exists, its palette re-themes the whole shell; the
  // user's light/dark choice comes from user_prefs (server-stored, per user).
  useEffect(() => {
    if (phase !== "app") return;
    (async () => {
      const p = (await profileGet()) as Profile;
      setProfile(p);
      setHotelName(p.hotelName);
      const prefs = (await prefsGet(user || "bernard")) as { mode: Mode };
      setModeState(((prefs.mode as Mode) || "system") as Mode);
    })();
  }, [phase, user]);

  useEffect(() => {
    if (phase !== "app") return;
    applyTheme(paletteOf(profile), mode);
  }, [phase, profile, mode]);

  // Fix 3 (Benedict, Dec 19 2026): one expiry read per sign-in; a failed
  // read just means no banner, the gates still hold the line themselves.
  useEffect(() => {
    if (phase !== "app") return;
    licenseExpiryCheck()
      .then((r) => setExpiry(r as { daysLeft: number | null; expiresAt: string; modules: string }))
      .catch(() => {});
  }, [phase]);

  // The 12:00 auto-close is the server's rule; the desk only triggers the
  // sweep while it is open, so rooms and the rack stay current without a
  // night audit.
  useEffect(() => {
    if (phase !== "app") return;
    let stop = false;
    const sweep = async () => {
      try {
        const r = (await deskAutoclose()) as { closed: number };
        if (!stop && r.closed > 0) setRefreshKey(k => k + 1);
      } catch { /* next tick */ }
    };
    sweep();
    const t = window.setInterval(sweep, 60000);
    return () => { stop = true; window.clearInterval(t); };
  }, [phase]);

  useEffect(() => {
    if (phase !== "app" || mode !== "system") return;
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => applyTheme(paletteOf(profile), "system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [phase, mode, profile]);

  // Screenshot harness stage two: pick the screen, open a booking, open a
  // document, flip the theme.
  useEffect(() => {
    if (phase !== "app" || !profile) return;
    const shot = devShot();
    if (!shot) return;
    if (shot.dark) { setModeState("dark"); applyTheme(paletteOf(profile), "dark"); }
    if (shot.nav) setNav(shot.nav);
    if (shot.quickBook) { setBookingPrefill(null); setQuickBook(true); }
    if (shot.openFirst) {
      (async () => {
        const rows = (await bookingsList("", "")) as BookingRow[];
        const first = rows.find(r => r.status === "checked_in") ?? rows[0];
        if (first) setBookingPrefill({ openBookingId: first.id });
      })();
    }
  }, [phase, profile]);

  const features: Record<string, boolean> = profile?.features ?? {};

  // The Housekeeping role's view-only gate: on every screen but the
  // housekeeping tab, interactive controls are stripped down to the room
  // status marks (correction list #4 item 1).
  const viewOnlyDesk = role === "Housekeeping" && nav !== "housekeeping";

  // A role change (a fresh sign-in) can strand the app on a screen the role
  // may no longer open; fall back to the rack.
  useEffect(() => {
    // A service role (correction list #4 item 2) opens the point of sale, its
    // only screen; every other role falls back to the rack.
    if (phase === "app" && role && !canOpen(role, nav)) setNav(landingNav(role));
  }, [phase, role, nav]);

  const paletteItems = useMemo<PaletteItem[]>(() => {
    const go = (k: NavKey) => () => setNav(k);
    const items: PaletteItem[] = [
      { id: "n-rack", label: "Room rack", hint: "Front desk", run: go("rack") },
      { id: "n-bookings", label: "Bookings", hint: "Front desk", run: go("bookings") },
      { id: "n-rooms", label: "Rooms", hint: "Front desk", run: go("rooms") },
      { id: "n-reservations", label: "Reservations", hint: "Front desk", run: go("reservations") },
      { id: "n-guests", label: "Guests", hint: "Front desk", run: go("guests") },
      { id: "n-chart", label: "Guest chart", hint: "Front desk", run: go("chart") },
      { id: "n-payments", label: "Payments", hint: "Front desk", run: go("payments") },
      { id: "n-accounting", label: "Accounting", hint: "Front desk", run: go("accounting") },
      { id: "n-administrator", label: "Administrator", hint: "Admin", run: go("administrator") },
      { id: "n-organisation", label: "Organisation", hint: "Manager", run: go("organisation") },
      { id: "n-restaurant", label: "Restaurant", hint: "Services", run: go("restaurant") },
      { id: "n-pos", label: "POS", hint: "Services", run: go("pos") },
      { id: "n-bar", label: "Bar", hint: "Services", run: go("bar") },
      { id: "n-laundry", label: "Laundry", hint: "Services", run: go("laundry") },
      { id: "a-newbooking", label: "New booking", hint: "Action", run: () => { setBookingPrefill(null); setQuickBook(true); } },
      { id: "a-newguest", label: "New guest", hint: "Action", run: () => setNav("guests") }
    ];
    if (features.smartDoors) items.push({ id: "n-keycards", label: "Keycards", hint: "Front desk", run: go("keycards") });
    // Administration is the manager's screen; the desk does not see it.
    // Benedict's privilege map: the palette opens only what the role opens.
    // Actions ("a-...") are the signed-in user's own desk work.
    return items.filter(i => {
      // A service role's palette has no desk actions (correction list #4
      // item 3): everything outside the station is removed, not hidden.
      if (!i.id.startsWith("n-")) return !isServiceRole(role);
      return canOpen(role, i.id.slice(2));
    });
  }, [features.smartDoors, role]);

  if (phase === "loading") {
    return <div className="grid h-screen place-items-center bg-brand-hover text-brand-ink"><div className="text-sm text-brand-ink/70">Starting MacSuite…</div></div>;
  }
  if (phase === "setup") return <SetupWizard onDone={() => setPhase("login")} />;
  // A service role (correction list #4 item 3) starts at its station: the
    // point of sale is the opening screen, set before the first paint so the
    // desk never mounts under the service account.
  if (phase === "login") return <Login onSignedIn={(h, r, u) => { setHotelName(h); setRole(r); setUser(u); setSessionUser(u); setNav(isServiceRole(r) ? "pos" : r === "Stock keeper" ? "restaurant" : nav); setPhase("app"); }} />;

  const [title, subtitle] = TITLES[nav];

  return (
    <div className="flex h-screen overflow-hidden bg-bg">
      <Sidebar hotelName={hotelName} user={user} nav={nav} onNav={setNav}
        onSearch={() => setPaletteOpen(true)} onExit={() => setPhase("login")} features={features}
        mode={mode} onMode={setMode} role={role} />

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center gap-4 border-b border-border bg-surface-2 px-6 py-3">
          <div className="min-w-0">
            <h1 className="truncate text-lg font-semibold text-text">{title}</h1>
            <p className="truncate text-xs text-muted">{subtitle}</p>
          </div>
          <div className="ml-auto flex items-center gap-3">
            {/* The header's Settings button (correction list #6 item 5):
                every signed-in role reaches Settings here; the New booking
                button stays gone (correction Dec 17, item 8). */}
            <button onClick={() => setNav("settings")} title="Settings"
              className="flex items-center gap-1.5 rounded-[var(--radius-control)] border border-border bg-surface px-2.5 py-1.5 text-xs font-medium text-text hover:bg-surface-2">
              <SettingsIcon size={14} /> Settings
            </button>
            <span className="hidden text-[11px] uppercase tracking-wider text-muted md:inline">{VERSION_LABEL}</span>
          </div>
        </header>

        {/* Fix 3 (Benedict, Dec 19 2026) as reworked by correction list #9
            item 2: the countdown notice is a pop-up from 30 days down to two
            days left, dismissing itself after eight seconds with a one-click
            close; from one day to the expiration through the expiry day it
            stays pinned in place, and past the day the gates themselves take
            over. The expiry day still counts as licensed. */}
        {expiry && typeof expiry.daysLeft === "number" && expiry.daysLeft <= 1 && (
          <div
            className={
              "px-6 py-1.5 text-center text-xs font-medium " +
              (expiry.daysLeft <= 0
                ? "border-b border-red-300 bg-red-50 text-red-900 dark:border-red-800 dark:bg-red-950 dark:text-red-100"
                : "border-b border-red-300 bg-red-50 text-red-900 dark:border-red-800 dark:bg-red-950 dark:text-red-100")
            }
          >
            {expiry.daysLeft <= 0
              ? `License expired${expiry.modules ? ` (${moduleList(expiry.modules)})` : ""} — renew to keep the modules working.`
              : `License expires in 1 day${expiry.modules ? ` (${moduleList(expiry.modules)})` : ""} — renew today with the Developer.`}
          </div>
        )}
        {expiry && typeof expiry.daysLeft === "number" && expiry.daysLeft >= 2 && expiry.daysLeft <= 30 && expiryToastOpen && (
          <div
            className={
              "fixed bottom-16 right-4 z-[90] w-[26rem] max-w-[calc(100vw-2rem)] rounded-[var(--radius-card)] border p-3 shadow-lg " +
              (expiry.daysLeft <= 7
                ? "border-red-300 bg-red-50 text-red-900 dark:border-red-800 dark:bg-red-950 dark:text-red-100"
                : "border-amber-300 bg-amber-50 text-amber-900 dark:border-amber-700 dark:bg-amber-950 dark:text-amber-100")
            }
            role="status"
          >
            <div className="flex items-start justify-between gap-2">
              <p className="min-w-0 break-words text-xs font-medium leading-relaxed">
                {`License expires in ${expiry.daysLeft} day${expiry.daysLeft === 1 ? "" : "s"}${expiry.modules ? ` (${moduleList(expiry.modules)})` : ""} — plan the renewal with the Developer.`}
              </p>
              <button
                aria-label="Dismiss"
                title="Dismiss"
                className={
                  "shrink-0 rounded-[var(--radius-control)] border p-1.5 " +
                  (expiry.daysLeft <= 7
                    ? "border-red-300 bg-red-50 text-red-900 hover:bg-red-200 dark:border-red-700 dark:bg-red-900 dark:text-red-100 dark:hover:bg-red-800"
                    : "border-amber-300 bg-amber-50 text-amber-900 hover:bg-amber-200 dark:border-amber-700 dark:bg-amber-900 dark:text-amber-100 dark:hover:bg-amber-800")
                }
                onClick={() => setExpiryToastOpen(false)}
              >
                <X size={16} />
              </button>
            </div>
          </div>
        )}

        {/* The Housekeeping role works only the housekeeping tab and the room
            status marks; everywhere else the screen renders view-only
            (correction list #4 item 1). */}
        <main className={(nav === "rack" ? "flex min-w-0 flex-1 flex-col overflow-y-auto p-6 lg:overflow-hidden" : "min-w-0 flex-1 overflow-y-auto p-6") + (viewOnlyDesk ? " ro-gate" : "")}>
          {nav === "rack" && <RackView refreshKey={refreshKey} onQuickBook={p => {
            // A reservation's card lives in Reservations; a stay's card in Bookings.
            if ("openBookingId" in p) { setNav(p.nav === "reservations" ? "reservations" : "bookings"); setBookingPrefill(p); }
            else { setNav("bookings"); setBookingPrefill(p); }
          }} />}
          {nav === "bookings" && <Bookings profile={profile} prefill={bookingPrefill} onPrefillDone={() => setBookingPrefill(null)} rackRefresh={() => setRefreshKey(k => k + 1)} />}
          {nav === "rooms" && <Rooms refreshKey={refreshKey} />}
          {nav === "reservations" && <Reservations profile={profile} prefill={bookingPrefill} onPrefillDone={() => setBookingPrefill(null)} />}
          {nav === "housekeeping" && <Housekeeping role={role} />}
          {nav === "guests" && <Guests />}
          {nav === "chart" && <GuestChart profile={profile} />}
          {nav === "payments" && <Payments role={role} />}
          {nav === "accounting" && <Accounting />}

          {nav === "administrator" && <Administrator role={role} onOpenHotelDetails={() => setDetailsOpen(true)} features={features} />}
          {nav === "organisation" && <Organisation role={role} />}

          {nav === "keycards" && features.smartDoors && <Keycards />}
          {nav === "settings" && <SettingsScreen role={role} user={user} profile={profile} onOpenHotelDetails={() => setDetailsOpen(true)} onSaved={(p) => setProfile(p)} />}
          {nav === "restaurant" && <ServiceDashboard kind="restaurant" role={role} />}
          {nav === "bar" && <ServiceDashboard kind="bar" role={role} />}
          {nav === "laundry" && <ServiceDashboard kind="laundry" role={role} />}
          {nav === "pos" && <PosScreen role={role} />}
        </main>

        <footer className="border-t border-border bg-surface-2 px-6 py-2 text-center text-[11px] text-muted">
          Designed &amp; Developed By MacBernard Soft Solutions · {VERSION_LABEL} · {BUILD_INFO}
        </footer>
      </div>

      <ErrorBanner />

      {/* The command palette is a desk surface (correction list #4 item 3):
          not mounted at all for a service role, so Ctrl+K is dead there. */}
      {!isServiceRole(role) && <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} items={paletteItems} />}

      {detailsOpen && profile && (
        <HotelDetails profile={profile} onSaved={(p) => { setProfile(p); setHotelName(p.hotelName); }} onClose={() => setDetailsOpen(false)} />
      )}

      {/* The booking drawer never mounts under a service role (correction
          list #4 item 3), however it is triggered. */}
      {quickBook && !isServiceRole(role) && (
        <NewBooking prefill={bookingPrefill} onClose={() => { setQuickBook(false); setBookingPrefill(null); }}
          onSaved={async (id: string, status?: string) => {
            setQuickBook(false);
            setBookingPrefill(null);
            setRefreshKey(k => k + 1);
            // A save must open the booking's own card (Benedict, Dec 15 2026):
            // a reservation's card lives in Reservations, a stay's in Bookings.
            if (id) {
              const target = status === "reserved" ? "reservations" : "bookings";
              setNav(target);
              setBookingPrefill({ openBookingId: id, nav: target });
            }
          }} />
      )}
    </div>
  );
}
