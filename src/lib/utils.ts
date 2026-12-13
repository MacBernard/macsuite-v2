import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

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

export const todayStr = () => {
  const d = new Date();
  return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
};

export const addDays = (iso: string, n: number) => {
  const d = new Date(iso + "T00:00:00");
  d.setDate(d.getDate() + n);
  return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
};

export const DAY_LABELS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export const dateLabel = (iso: string) => {
  const d = new Date(iso + "T00:00:00");
  return DAY_LABELS[d.getDay()] + " " + d.getDate();
};
