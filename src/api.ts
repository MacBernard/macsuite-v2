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
