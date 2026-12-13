import { invoke } from "@tauri-apps/api/core";

export const getState = () => invoke<any>("setup_get_state");
export const completeSetup = (payload: any) => invoke<any>("setup_complete", { payload });
export const login = (username: string, password: string) =>
  invoke<any>("login", { username, password });
export const profileGet = () => invoke<any>("profile_get");
export const dashboardStats = () => invoke<any>("dashboard_stats");
export const roomsList = () => invoke<any>("rooms_list");
export const roomTypesList = () => invoke<any>("room_types_list");
export const roomTypeAdd = (name: string, rate: number) =>
  invoke<any>("room_type_add", { name, rate });
export const roomAdd = (number: string, typeName: string) =>
  invoke<any>("room_add", { number, typeName });
export const staffList = () => invoke<any>("staff_list");
export const memoList = () => invoke<any>("memo_list");
export const memoAdd = (body: string, author: string) =>
  invoke<any>("memo_add", { body, author });

export const VERSION_LABEL = "MacSuite v2.0.0 Foundation";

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

export const guestsList = (query: string) => invoke<any>("guests_list", { query });
export const guestAdd = (payload: any) => invoke<any>("guest_add", { payload });
export const bookingCreate = (payload: any) => invoke<any>("booking_create", { payload });
export const bookingsList = (status: string, fromDate: string) =>
  invoke<any>("bookings_list", { status, fromDate });
export const bookingGet = (id: number) => invoke<any>("booking_get", { id });
export const bookingCancel = (id: number) => invoke<any>("booking_cancel", { id });
export const bookingCheckIn = (id: number) => invoke<any>("booking_check_in", { id });
export const bookingCheckOut = (id: number) => invoke<any>("booking_check_out", { id });
export const roomSetState = (roomId: number, state: string) =>
  invoke<any>("room_set_state", { roomId, state });
export const roomsBoard = () => invoke<any>("rooms_board");
export const chartGrid = (startDate: string, days: number) =>
  invoke<any>("chart_grid", { startDate, days });
export const keycardsList = () => invoke<any>("keycards_list");
export const keycardDeactivate = (id: number) => invoke<any>("keycard_deactivate", { id });

export const naira = (v: number) =>
  "\u20A6" + (v ?? 0).toLocaleString("en-NG", { maximumFractionDigits: 2 });

export const todayStr = () => new Date().toISOString().slice(0, 10);
export const addDays = (iso: string, n: number) => {
  const d = new Date(iso + "T00:00:00");
  d.setDate(d.getDate() + n);
  return d.toISOString().slice(0, 10);
};
