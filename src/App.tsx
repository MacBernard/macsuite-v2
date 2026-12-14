import { useEffect, useMemo, useState } from "react";
import { getState, profileGet, prefsGet, prefsSet, VERSION_LABEL } from "./api";
import { applyTheme, type Mode } from "./theme";
import type { Profile } from "./lib/types";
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
import { Sidebar, type NavKey } from "./components/Sidebar";
import { CommandPalette, type PaletteItem } from "./components/CommandPalette";
import HotelDetails from "./components/HotelDetails";
import { Button } from "./components/ui/button";

const TITLES: Record<NavKey, [string, string]> = {
  rack: ["Room rack", "Who is in, who arrives, who leaves"],
  bookings: ["Bookings", "In-house and departed stays · reservations live in their own tab"],
  rooms: ["Rooms", "Housekeeping and maintenance states"],
  reservations: ["Reservations", "Upcoming arrivals holding rooms"],
  housekeeping: ["Housekeeping", "Room servicing tasks and timing"],
  guests: ["Guests", "This hotel's guest book"],
  chart: ["Guest chart", "The in-stay ledger: who is here and what they owe"],
  keycards: ["Keycards", "Smart keys issued, active and expired"]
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

  const paletteOf = (p: Profile | null) => ({ brand: p?.paletteBrand ?? "#1E5B3F", accent: p?.paletteAccent ?? "#B8892B" });

  const setMode = (m: Mode) => {
    setModeState(m);
    applyTheme(paletteOf(profile), m);
    if (user) prefsSet(user, "mode", m).catch(() => {});
  };

  useEffect(() => {
    (async () => {
      const s = (await getState()) as { setup_complete: boolean; hotel_name: string };
      if (!s.setup_complete) { setPhase("setup"); return; }
      setPhase("login");
    })();
  }, []);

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

  useEffect(() => {
    if (phase !== "app" || mode !== "system") return;
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => applyTheme(paletteOf(profile), "system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [phase, mode, profile]);

  const features: Record<string, boolean> = profile?.features ?? {};

  const paletteItems = useMemo<PaletteItem[]>(() => {
    const go = (k: NavKey) => () => setNav(k);
    const items: PaletteItem[] = [
      { id: "n-rack", label: "Room rack", hint: "Front desk", run: go("rack") },
      { id: "n-bookings", label: "Bookings", hint: "Front desk", run: go("bookings") },
      { id: "n-rooms", label: "Rooms", hint: "Front desk", run: go("rooms") },
      { id: "n-reservations", label: "Reservations", hint: "Front desk", run: go("reservations") },
      { id: "n-guests", label: "Guests", hint: "Front desk", run: go("guests") },
      { id: "n-chart", label: "Guest chart", hint: "Front desk", run: go("chart") },
      { id: "a-newbooking", label: "New booking", hint: "Action", run: () => { setBookingPrefill(null); setQuickBook(true); } },
      { id: "a-newguest", label: "New guest", hint: "Action", run: () => setNav("guests") }
    ];
    if (features.smartDoors) items.push({ id: "n-keycards", label: "Keycards", hint: "Front desk", run: go("keycards") });
    return items;
  }, [features.smartDoors]);

  if (phase === "loading") {
    return <div className="grid h-screen place-items-center bg-brand-hover text-brand-ink"><div className="text-sm text-brand-ink/70">Starting MacSuite…</div></div>;
  }
  if (phase === "setup") return <SetupWizard onDone={() => setPhase("login")} />;
  if (phase === "login") return <Login onSignedIn={(h, r, u) => { setHotelName(h); setRole(r); setUser(u); setPhase("app"); }} />;

  const [title, subtitle] = TITLES[nav];

  return (
    <div className="flex h-screen overflow-hidden bg-brand-hover">
      <Sidebar hotelName={hotelName} user={user} nav={nav} onNav={setNav}
        onSearch={() => setPaletteOpen(true)} onExit={() => setPhase("login")} onHotelDetails={() => setDetailsOpen(true)} features={features}
        mode={mode} onMode={setMode} />

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center gap-4 border-b border-border bg-surface-2 px-6 py-3">
          <div className="min-w-0">
            <h1 className="truncate text-lg font-semibold text-text">{title}</h1>
            <p className="truncate text-xs text-muted">{subtitle}</p>
          </div>
          <div className="ml-auto flex items-center gap-3">
            <Button variant="primary" size="sm" onClick={() => { setBookingPrefill(null); setQuickBook(true); }}>New booking</Button>
            <span className="hidden text-[11px] uppercase tracking-wider text-muted md:inline">{VERSION_LABEL}</span>
          </div>
        </header>

        <main className="min-w-0 flex-1 overflow-y-auto p-6">
          {nav === "rack" && <RackView hotelName={hotelName} refreshKey={refreshKey} onQuickBook={p => {
            if ("openBookingId" in p) { setNav("bookings"); setBookingPrefill(p); }
            else { setNav("bookings"); setBookingPrefill(p); }
          }} />}
          {nav === "bookings" && <Bookings profile={profile} prefill={bookingPrefill} onPrefillDone={() => setBookingPrefill(null)} rackRefresh={() => setRefreshKey(k => k + 1)} />}
          {nav === "rooms" && <Rooms />}
          {nav === "reservations" && <Reservations profile={profile} />}
          {nav === "housekeeping" && <Housekeeping />}
          {nav === "guests" && <Guests />}
          {nav === "chart" && <GuestChart profile={profile} />}
          {nav === "keycards" && features.smartDoors && <Keycards />}
        </main>

        <footer className="border-t border-border bg-surface-2 px-6 py-2 text-center text-[11px] text-muted">
          Designed &amp; Developed By MacBernard Soft Solutions · {VERSION_LABEL}
        </footer>
      </div>

      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} items={paletteItems} />

      {detailsOpen && profile && (
        <HotelDetails profile={profile} onSaved={(p) => { setProfile(p); setHotelName(p.hotelName); }} onClose={() => setDetailsOpen(false)} />
      )}

      {quickBook && (
        <NewBooking prefill={bookingPrefill} onClose={() => { setQuickBook(false); setBookingPrefill(null); }}
          onSaved={async () => { setQuickBook(false); setBookingPrefill(null); setRefreshKey(k => k + 1); }} />
      )}
    </div>
  );
}
