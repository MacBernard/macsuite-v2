import { invoke } from "@tauri-apps/api/core";
import { mockInvoke } from "./dev/mock";

// Every identifier is a UUID string; every amount is integer kobo.
// Under Tauri these go to the Rust commands. In a plain browser
// (vite dev / preview) they go to the dev bridge in src/dev/mock.ts
// so the real UI can be exercised and screenshotted without the shell.

declare global {
  interface Window { __TAURI_INTERNALS__?: unknown }
}
const IS_TAURI = typeof window !== "undefined" && !!window.__TAURI_INTERNALS__;

export function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (IS_TAURI) return invoke<T>(cmd, args ?? {});
  return mockInvoke<T>(cmd, args ?? {});
}

export type ProfilePayload = {
  profile: { hotelName: string; tagline?: string; address?: string; phone?: string; email?: string; logoDataUrl?: string; paletteBrand?: string; paletteAccent?: string; bankName?: string; bankAccountName?: string; bankAccountNumber?: string };
  features: { accommodation: boolean; bar: boolean; restaurant: boolean; laundry: boolean; smartDoors: boolean };
  lockVendor: string; roomTypes?: { name: string; rateKobo: number }[];
  rooms?: { number: string; typeName: string }[]; staff?: { fullName: string; username: string; role: string }[];
  laundryItems?: { name: string; service: string; price: number }[];
};

export const getState = () => call<{ setup_complete: boolean; hotel_name: string }>("setup_get_state");
export const completeSetup = (payload: ProfilePayload) => call("setup_complete", { payload });
export const login = (username: string, password: string) => call("login", { username, password });
export const profileGet = () => call("profile_get");
export const prefsGet = (username: string) => call("prefs_get", { username });
export const prefsSet = (username: string, key: string, value: string) => call("prefs_set", { username, key, value });
export const dashboardStats = () => call("dashboard_stats");
export const roomsList = () => call("rooms_list");
export const roomTypesList = () => call("room_types_list");
export const roomTypeAdd = (name: string, rateKobo: number) => call("room_type_add", { name, rateKobo });
export const roomAdd = (number: string, typeName: string) => call("room_add", { number, typeName });
export const staffList = () => call("staff_list");
export const memoList = () => call("memo_list");
export const memoAdd = (body: string, author: string) => call("memo_add", { body, author });

export const guestsList = (query: string) => call("guests_list", { query });
export const guestAdd = (payload: Record<string, unknown>) => call("guest_add", { payload });
export const bookingCreate = (payload: Record<string, unknown>) => call("booking_create", { payload });
export const bookingsList = (status: string, fromDate: string) => call("bookings_list", { status, fromDate });
export const bookingGet = (id: string) => call("booking_get", { id });
export const bookingCancel = (id: string) => call("booking_cancel", { id });
export const bookingCheckIn = (id: string) => call("booking_check_in", { id });
export const bookingCheckOut = (id: string) => call("booking_check_out", { id });
export const bookingExtend = (id: string, newCheckOut: string) => call("booking_extend", { id, newCheckOut });
export const profileUpdate = (payload: Record<string, unknown>) => call("profile_update", { payload });
export const roomSetState = (roomId: string, state: string) => call("room_set_state", { roomId, state });
export const roomsBoard = () => call("rooms_board");
export const rackGrid = (startDate: string, days: number) => call("rack_grid", { startDate, days });
export const chartLedger = () => call("chart_ledger");
export const paymentRecord = (payload: Record<string, unknown>) => call("payment_record", { payload });
export const keycardsList = () => call("keycards_list");
export const keycardDeactivate = (id: string) => call("keycard_deactivate", { id });
export const chargeAdd = (payload: Record<string, unknown>) => call("charge_add", { payload });
export const chargeDelete = (id: string) => call("charge_delete", { id });

export const housekeepingList = () => call("housekeeping_list");
export const housekeepingCreate = (payload: Record<string, unknown>) => call("housekeeping_create", { payload });
export const housekeepingSetStatus = (id: string, status: string) => call("housekeeping_set_status", { id, status });
export const housekeepingAssign = (id: string, staffId: string) => call("housekeeping_assign", { id, staffId });
export const guestGet = (id: string) => call("guest_get", { id });
export const guestUpdate = (payload: Record<string, unknown>) => call("guest_update", { payload });

export const VERSION_LABEL = "MacSuite v2.0.0 (Foundation)";

export const LAUNDRY_SEED = [
  { name: "T-shirt", service: "Washing", price: 300 },
  { name: "T-shirt", service: "Washing and ironing", price: 400 },
  { name: "Shirt", service: "Washing", price: 350 },
  { name: "Shirt", service: "Washing and ironing", price: 450 },
  { name: "Trousers", service: "Washing and ironing", price: 450 },
  { name: "Gown", service: "Washing and ironing", price: 600 },
  { name: "Suit", service: "Dry wash and ironing", price: 900 },
  { name: "Duvet", service: "Washing", price: 1500 },
  { name: "Blanket", service: "Washing", price: 1200 },
  { name: "Curtain", service: "Washing", price: 1000 },
  { name: "Bed sheet", service: "Washing and ironing", price: 500 }
];

export const LOCK_VENDORS = [
  { id: "manual", label: "Manual keys (no smart locks)" },
  { id: "onity", label: "Onity" },
  { id: "dormakaba_saflok", label: "dormakaba / Saflok" },
  { id: "assa_abloy", label: "ASSA ABLOY" },
  { id: "salto", label: "SALTO" },
  { id: "rfid_generic", label: "Generic RFID / Mifare encoder" },
  { id: "custom", label: "Other (custom SDK, added in Administration)" }
];
