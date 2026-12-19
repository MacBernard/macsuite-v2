import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** Every date, "today" and display time in the app is hotel-local: West Africa Time. */
export const HOTEL_TZ = "Africa/Lagos";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

/** Money is stored in kobo (integer). Format kobo for display. */
export function naira(kobo: number | null | undefined) {
  const n = (kobo ?? 0) / 100;
  return "\u20A6" + n.toLocaleString("en-NG", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

/** Naira typed by a user becomes integer kobo for the database. */
export function toKobo(nairaValue: number | string) {
  const n = typeof nairaValue === "string" ? parseFloat(nairaValue) : nairaValue;
  if (!isFinite(n)) return 0;
  return Math.round(n * 100);
}

/** Today in Lagos, as YYYY-MM-DD, regardless of the machine's own zone. */
export const todayStr = () =>
  new Intl.DateTimeFormat("en-CA", { timeZone: HOTEL_TZ }).format(new Date());

/** Tomorrow in Lagos, as YYYY-MM-DD: the earliest day a reservation may start. */
export const tomorrowStr = () => addDays(todayStr(), 1);

export const addDays = (iso: string, n: number) => {
  // Parse as noon UTC so the arithmetic never shifts across zones, then read
  // the date parts back in UTC.
  const d = new Date(iso + "T12:00:00Z");
  d.setUTCDate(d.getUTCDate() + n);
  return d.getUTCFullYear() + "-" + String(d.getUTCMonth() + 1).padStart(2, "0") + "-" + String(d.getUTCDate()).padStart(2, "0");
};

export const DAY_LABELS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export const dateLabel = (iso: string) => {
  const d = new Date(iso + "T12:00:00Z");
  return DAY_LABELS[d.getUTCDay()] + " " + d.getUTCDate();
};

/** "14 Dec, 05:30" in Lagos time, from a stored UTC timestamp. */
export const fmtDateTime = (iso: string) =>
  new Intl.DateTimeFormat("en-GB", {
    timeZone: HOTEL_TZ, day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit", hour12: false
  }).format(new Date(iso));

/** The stay's checked-in/out moment: "13 Dec, 18:51" when timed, "13 Dec 26" for a date-only arrival. */
export const fmtStayWhen = (s: string) =>
  s.includes("T")
    ? fmtDateTime(s)
    : new Intl.DateTimeFormat("en-GB", { timeZone: HOTEL_TZ, day: "2-digit", month: "short", year: "2-digit" }).format(
        new Date(`${s}T12:00:00Z`)
      );

/** "Monday 14 December 2026" in Lagos time. */
export const fmtLongDate = (d: Date = new Date()) =>
  new Intl.DateTimeFormat("en-GB", {
    timeZone: HOTEL_TZ, weekday: "long", day: "numeric", month: "long", year: "numeric"
  }).format(d);
