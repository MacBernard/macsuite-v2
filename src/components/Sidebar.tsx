import { Activity, BedDouble, CalendarCheck2, Clock3, CreditCard, FileWarning, LayoutGrid, LogOut, Monitor, Moon, ScrollText, Search, Shirt, Sparkles, Sun, TrendingUp, Users, UtensilsCrossed, Wallet, Wine, Building2, Calculator, ShieldCheck, Boxes, type LucideIcon, ShoppingCart } from "lucide-react";
import { cn } from "../lib/utils";
import { VERSION_LABEL } from "../api";
import { canOpen, isServiceRole } from "../lib/roles";

export type NavKey = "rack" | "bookings" | "rooms" | "reservations" | "housekeeping" | "guests" | "chart" | "payments" | "accounting" | "statistics" | "administrator" | "organisation" | "discipline" | "keycards" | "diagnostics" | "restaurant" | "bar" | "laundry" | "stock" | "pos" | "settings";

const LIVE: { key: NavKey; label: string; icon: LucideIcon }[] = [
  { key: "rack", label: "Room rack", icon: LayoutGrid },
  { key: "bookings", label: "Bookings", icon: CalendarCheck2 },
  { key: "rooms", label: "Rooms", icon: BedDouble },
  { key: "reservations", label: "Reservations", icon: Clock3 },
  { key: "housekeeping", label: "Housekeeping", icon: Sparkles },
  { key: "guests", label: "Guests", icon: Users },
  { key: "chart", label: "Guest chart", icon: ScrollText },
  { key: "payments", label: "Payments", icon: Wallet },
  { key: "accounting", label: "Accounting", icon: Calculator },
  // Statistics (correction list #4 item 11): the house's operational
  // analytics, opened to management and accounting by canOpen.
  { key: "statistics", label: "Statistics", icon: TrendingUp },
  // The stock screen (correction list #5 item 7): the desk roles plus the
  // stock keeper.
  { key: "stock", label: "Stock", icon: Boxes },
  { key: "administrator", label: "Administrator", icon: ShieldCheck },
  { key: "organisation", label: "Organisation", icon: Building2 },
  // Discipline and tracking (correction list #4 item 10): management work.
  { key: "discipline", label: "Discipline & tracking", icon: FileWarning },
  { key: "keycards", label: "Keycards", icon: CreditCard },
  { key: "diagnostics", label: "Diagnostics", icon: Activity }
];

// Benedict's correction item 6 (Dec 16 2026): the Restaurant, Bar and
// Laundry dashboards live in their own sidebar section, opened only to the
// higher-privilege roles (Administrator, Manager, Developer) by canOpen.
const SERVICES: { key: NavKey; label: string; icon: LucideIcon }[] = [
  { key: "restaurant", label: "Restaurant", icon: UtensilsCrossed },
  { key: "bar", label: "Bar", icon: Wine },
  { key: "laundry", label: "Laundry", icon: Shirt },
  { key: "pos", label: "POS", icon: ShoppingCart }
];


export function Sidebar({
  hotelName, user, nav, onNav, onSearch, onExit, features, mode, onMode, role
}: {
  hotelName: string; user: string; role?: string;
  nav: NavKey; onNav: (k: NavKey) => void;
  onSearch: () => void; onExit: () => void;
  features: Record<string, boolean>;
  mode: "light" | "dark" | "system"; onMode: (m: "light" | "dark" | "system") => void;
}) {
  // The sidebar opens only what the role opens (Benedict's privilege map;
  // the backend enforces the same map on every command).
  const live = LIVE.filter(x => x.key !== "keycards" || features.smartDoors).filter(x => canOpen(role ?? "", x.key));
  const services = SERVICES.filter(x => canOpen(role ?? "", x.key));
  // A service role's session is its station (correction list #4 item 3):
  // the search affordance goes with the rest of the desk.
  const station = isServiceRole(role ?? "");
  return (
    <aside className="flex h-screen w-60 shrink-0 flex-col bg-brand-hover text-brand-ink">
      <div className="flex items-center gap-2.5 px-5 pb-4 pt-5">
        <img src="/macsuite-logo-s.png" alt="MacSuite logo" className="h-9 w-9 rounded-[var(--radius-control)]" />
        <div className="min-w-0">
          <div className="truncate text-[15px] font-semibold leading-tight">MacSuite</div>
          <div className="truncate text-[11px] text-brand-ink/60">{hotelName}</div>
        </div>
      </div>

      {!station && (
        <button
          onClick={onSearch}
          className="mx-4 mb-4 flex items-center gap-2 rounded-[var(--radius-control)] border border-brand-ink/20 bg-surface/5 px-3 py-2 text-xs text-brand-ink/70 hover:bg-surface/10"
        >
          <Search size={13} /> Search <kbd className="ml-auto rounded bg-surface/10 px-1.5 py-0.5 text-[10px]">Ctrl K</kbd>
        </button>
      )}

      <nav className="no-scrollbar flex-1 overflow-y-auto px-3">
        <div className="px-2 pb-1 pt-1 text-[10px] font-semibold uppercase tracking-widest text-brand-ink/40">Front desk</div>
        {live.map(x => {
          return (
            <button
              key={x.key}
              onClick={() => onNav(x.key)}
              className={cn(
                "mb-0.5 flex w-full items-center gap-2.5 rounded-[var(--radius-control)] px-3 py-2 text-sm",
                nav === x.key ? "bg-surface-2 font-semibold text-brand-text" : "text-brand-ink/85 hover:bg-surface/10"
              )}
            >
              <x.icon size={16} className={nav === x.key ? "text-brand-text" : "text-brand-ink/70"} />
              {x.label}
            </button>
          );
        })}

        {services.length > 0 ? (
          <>
            <div className="px-2 pb-1 pt-4 text-[10px] font-semibold uppercase tracking-widest text-brand-ink/40">Restaurant &amp; services</div>
            {services.map(x => (
              <button
                key={x.key}
                onClick={() => onNav(x.key)}
                className={cn(
                  "mb-0.5 flex w-full items-center gap-2.5 rounded-[var(--radius-control)] px-3 py-2 text-sm",
                  nav === x.key ? "bg-surface-2 font-semibold text-brand-text" : "text-brand-ink/85 hover:bg-surface/10"
                )}
              >
                <x.icon size={16} className={nav === x.key ? "text-brand-text" : "text-brand-ink/70"} />
                {x.label}
              </button>
            ))}
          </>
        ) : null}

      </nav>

      <div className="border-t border-brand-ink/10 px-4 py-3">
        <div className="mb-3 flex gap-1 rounded-[var(--radius-control)] border border-brand-ink/15 p-0.5">
          {([["light", Sun], ["dark", Moon], ["system", Monitor]] as const).map(([m, Icon]) => (
            <button key={m} onClick={() => onMode(m)} title={`${m[0].toUpperCase()}${m.slice(1)} mode`}
              className={cn("flex flex-1 items-center justify-center rounded-[var(--radius-sm)] py-1 transition-colors",
                mode === m ? "bg-brand-ink/15 text-brand-ink" : "text-brand-ink/55 hover:bg-brand-ink/10")}>
              <Icon size={13} />
            </button>
          ))}
        </div>
        <div className="flex items-center justify-between">
          <div className="min-w-0">
            <div className="truncate text-sm font-medium">{user}</div>
            <div className="text-[10px] text-brand-ink/50">{VERSION_LABEL}</div>
          </div>
          <button onClick={onExit} title="Exit" className="rounded-[var(--radius-control)] border border-brand-ink/20 p-1.5 text-brand-ink/70 hover:bg-surface/10">
            <LogOut size={14} />
          </button>
        </div>
      </div>
    </aside>
  );
}

