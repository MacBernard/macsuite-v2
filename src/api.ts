import { invoke } from "@tauri-apps/api/core";
// Every identifier is a UUID string; every amount is integer kobo.
// Under Tauri these go to the Rust commands. In a plain browser
// (vite dev / preview) they go to the dev bridge in src/dev/mock.ts
// so the real UI can be exercised and screenshotted without the shell.

import { recordError } from "./lib/lastError";

declare global {
  interface Window { __TAURI_INTERNALS__?: unknown }
}
const IS_TAURI = typeof window !== "undefined" && !!window.__TAURI_INTERNALS__;

// The signed-in desk user travels with every state-changing command so the
// server records who did what (payments, charges, cancellations, audit).
let SESSION_USER = "";
export const setSessionUser = (u: string) => { SESSION_USER = u; };
export const sessionUser = () => SESSION_USER;

// The backend-issued session token travels with every state-changing
// command; the server resolves who is acting from it, never from a name
// the frontend claims.
let SESSION_TOKEN = "";
export const setSessionToken = (t: string) => { SESSION_TOKEN = t; };

// LAN stage 2 (Benedict, Dec 18 2026): the client machine's target host.
// When it is set, every command travels to the host over HTTP instead of
// the local backend; the answers are exactly what the same commands answer
// on the host itself, under the same session and role gates. Read once at
// startup from the stored join record, and set the moment a connect
// succeeds.
let LAN_TARGET: { addr: string; port: number } | null = null;
export const lanTarget = () => LAN_TARGET;
export async function lanTargetInit(): Promise<boolean> {
  if (!IS_TAURI) return false;
  try {
    const res = await invoke<{ ok: boolean; client: { addr: string; port: number } | null }>("lan_client_get");
    if (res?.client) { LAN_TARGET = { addr: res.client.addr, port: res.client.port }; return true; }
  } catch { /* an older shell or a plain browser: no client record */ }
  return false;
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const merged = args ?? {};
  // The session travels with every call once there is one, login excepted
  // (it issues the session). The host's network guard admits a command only
  // with a live token outside its pre-login set, so a client machine must
  // present the session on the reads too: the rack, bookings, guests and
  // housekeeping lists all ride on it over the network (audit fix 1b,
  // Benedict, Dec 19 2026).
  if (SESSION_TOKEN && cmd !== "login") {
    merged.token = SESSION_TOKEN;
  }
  // A client machine carries no hotel data: its commands go to the host.
  if (IS_TAURI && LAN_TARGET) {
    let data: unknown;
    try {
      const res = await fetch(`http://${LAN_TARGET.addr}:${LAN_TARGET.port}/cmd`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ cmd, args: merged })
      });
      data = await res.json();
    } catch (e) {
      recordError(cmd, String(e));
      throw new Error(`The host at ${LAN_TARGET.addr}:${LAN_TARGET.port} is not answering. Is the host computer on and running MacSuite?`);
    }
    if (data && typeof data === "object" && (data as { ok?: unknown }).ok === false) {
      const message = (data as { error?: unknown }).error;
      recordError(cmd, typeof message === "string" ? message : "the host refused the command");
      throw new Error(typeof message === "string" && message ? message : `The host refused "${cmd}".`);
    }
    return data as T;
  }
  if (IS_TAURI) {
    try {
      return await invoke<T>(cmd, merged);
    } catch (e) {
      recordError(cmd, String(e));
      throw e;
    }
  }
  // The dev bridge exists only under the Vite dev server. It is imported
  // dynamically and behind a dev-only flag, so a production build emits no
  // mock chunk at all and a plain production page refuses to fake data.
  if (import.meta.env.DEV) {
    const { mockInvoke } = await import("./dev/mock");
    return mockInvoke<T>(cmd, merged) as Promise<T>;
  }
  recordError(cmd, "backend unavailable: the MacSuite shell is not running");
  throw new Error(`Backend unavailable: "${cmd}" needs the MacSuite shell.`);
}

export type ProfilePayload = {
  profile: { hotelName: string; tagline?: string; address?: string; phone?: string; email?: string; logoDataUrl?: string; paletteBrand?: string; paletteAccent?: string; bankName?: string; bankAccountName?: string; bankAccountNumber?: string; directorEmail?: string; managerSignatureDataUrl?: string; hotelStampDataUrl?: string; lhAccent?: string };
  features: { accommodation: boolean; bar: boolean; restaurant: boolean; laundry: boolean; smartDoors: boolean };
  lockVendor: string; roomTypes?: { name: string; rateKobo: number }[];
  rooms?: { number: string; typeName: string }[]; staff?: { fullName: string; username: string; role: string }[];
  laundryItems?: { name: string; service: string; price: number }[];
  menuItems?: { name: string; category: "restaurant" | "bar"; price: number }[];
};

export type DbInfo = { app: string; schema_version: string; node_id: string; sqlite_version: string };
export const dbInfo = () => call<DbInfo>("db_info");
export const getState = () => call<{ setup_complete: boolean; hotel_name: string }>("setup_get_state");
export const completeSetup = (payload: ProfilePayload) => call("setup_complete", { payload });
export const login = (username: string, password: string) =>
  call<{ ok: boolean; token?: string; error?: string }>("login", { username, password }).then((res) => {
    if (res && res.token) SESSION_TOKEN = res.token;
    return res;
  });
export const profileGet = () => call("profile_get");
export const prefsGet = (username: string) => call("prefs_get", { username });
export const prefsSet = (username: string, key: string, value: string) => call("prefs_set", { username, key, value });

// Stage 3a: the Developer's deployment settings (onboarding + Administration).
export type DeploymentInfo = { mode: string; hosting: string; onlineLicensed: boolean; hostUrl: string; hasHostToken: boolean };
export const deploymentGet = () => call<DeploymentInfo>("deployment_get");
export const deploymentUnlock = (password: string) => call<{ ok: boolean; error?: string }>("deployment_unlock", { password });
export const deploymentSet = (payload: { mode: string; hosting?: string; hostUrl?: string; hostToken?: string; masterPassword?: string }) =>
  call<{ ok: boolean }>("deployment_set", { payload });
export const syncStatus = () => call<{ mode: string; onlineLicensed: boolean; allowed: boolean; pending: number }>("sync_status");
export const dashboardStats = () => call("dashboard_stats");
export const roomsList = () => call("rooms_list");
export const roomTypesList = () => call("room_types_list");
export const roomTypeAdd = (name: string, rateKobo: number) => call("room_type_add", { name, rateKobo });
export const roomAdd = (number: string, typeName: string) => call("room_add", { number, typeName });
export const roomTypeUpdate = (payload: { id: string; name: string; rateKobo: number }) => call("room_type_update", { payload });
export const roomUpdate = (payload: { id: string; number: string; typeName: string }) => call("room_update", { payload });
export const staffList = () => call("staff_list");
// Administrator: staff accounts. Only a manager creates or edits them; the
// password is hashed server-side (Argon2id) and never travels back.
export const staffAdd = (payload: Record<string, unknown>) => call("staff_add", { payload });
export const staffUpdate = (payload: Record<string, unknown>) => call("staff_update", { payload });
// Organisation: corporate accounts. The list is open to the desk (a booking
// can carry one); creating or editing is manager-only. The discount rate is
// stored server-side as exact basis points, never a float in a money path.
export const orgList = () => call("org_list");
export const orgAdd = (payload: Record<string, unknown>) => call("org_add", { payload });
export const orgUpdate = (payload: Record<string, unknown>) => call("org_update", { payload });
export const memoList = () => call("memo_list");
export const memoSave = (body: string) => call("memo_save", { body });
// Discipline and tracking (correction list #4 item 10): management records
// and the audit-driven staff activity summary.
export const disciplineAdd = (payload: Record<string, unknown>) => call("discipline_add", { payload });
export const disciplineResolve = (payload: Record<string, unknown>) => call("discipline_resolve", { payload });
export const disciplineList = () => call("discipline_list");
export const staffActivity = (payload: Record<string, unknown>) => call("staff_activity", { payload });
// Statistics (correction list #4 item 11): the house's operational analytics.
export const statisticsOverview = (payload: Record<string, unknown>) => call("statistics_overview", { payload });

export const guestsList = (query: string) => call("guests_list", { query });
export const guestAdd = (payload: Record<string, unknown>) => call("guest_add", { payload });
export const bookingCreate = (payload: Record<string, unknown>) => call("booking_create", { payload });
export const bookingsList = (status: string, fromDate: string) => call("bookings_list", { status, fromDate });
export const bookingGet = (id: string) => call("booking_get", { id });
export const bookingCancel = (id: string) => call("booking_cancel", { id });
export const bookingNoShow = (id: string) => call("booking_no_show", { id });
export const bookingCheckIn = (id: string) => call("booking_check_in", { id });
export const bookingCheckOut = (id: string) => call("booking_check_out", { id });
export const bookingExtend = (id: string, newCheckOut: string) => call("booking_extend", { id, newCheckOut });
// A reservation whose guest shifted their arrival: the whole stay slides to
// the new date, same nights, same rooms.
export const bookingMove = (id: string, newCheckIn: string, sourceRoomId?: string, newRoomId?: string) => call("booking_move", { id, newCheckIn, sourceRoomId, newRoomId });
// Moving a guest to another room: the new room must be free for every
// night of the stay; the server re-snapshots the rate and, for an in-house
// move, hands the key card over in the same transaction.
export const bookingLineDiscount = (id: string, bookingRoomId: string, discountKobo: number) =>
  call("booking_line_discount", { payload: { id, bookingRoomId, discountKobo } });
export const bookingChangeRoom = (id: string, bookingRoomId: string, newRoomId: string) =>
  call("booking_change_room", { id, bookingRoomId, newRoomId });
export const profileUpdate = (payload: Record<string, unknown>) => call("profile_update", { payload });
// Settings after onboarding (correction list #6 item 5): module switches and
// the brand palette, saved from the header's Settings screen.
export const settingsUpdate = (payload: Record<string, unknown>) => call("settings_update", { payload });

// LAN host-and-client mode, stage 1 (Benedict, Dec 18 2026): the Settings
// switch that turns this machine into the network's host. `running` is the
// live answer (the port could be held by another program), so the panel
// shows it, not just the stored switch.
export type LanHostState = { ok: boolean; enabled: boolean; running: boolean; port: number };
export const lanHostGet = () => call<LanHostState>("lan_host_get");
export const lanHostSet = (on: boolean) => call<LanHostState>("lan_host_set", { on });
// Stage 2: onboarding's offline/online and host/client choice, the host's
// join code, and the client's one-tap connect. A client that has joined
// routes every command to its host through the LAN_TARGET branch above.
export type LanDiscovered = { ok: boolean; app: string; hotelName: string; hotelId: string; addr: string; port: number };
export type LanClientRecord = { hotelName: string; hotelId: string; addr: string; port: number };
export const lanDiscover = () => call<LanDiscovered[]>("lan_discover");
export const lanClientConnect = async (payload: { addr: string; port?: number; hotelId?: string; joinCode?: string }) => {
  const res = await call<{ ok: boolean; hotelName: string; hotelId: string; addr: string; port: number }>("lan_client_connect", { payload });
  LAN_TARGET = { addr: res.addr, port: res.port };
  return res;
};
export const lanClientGet = () => call<{ ok: boolean; client: LanClientRecord | null }>("lan_client_get");
export const lanJoinCodeGet = () => call<{ ok: boolean; code: string; hotelName: string; port: number }>("lan_join_code_get");
// Stage 3: online replication. A machine joined to the hotel's mirror
// keeps a full local copy and pushes and pulls changes; the thin LAN
// client from stage 2 keeps routing its commands to the host instead.
export type LanSyncTarget = { ok: boolean; configured: boolean; url?: string; hasCode?: boolean; joined?: boolean; hotelName?: string; hotelId?: string };
export type LanSyncStats = { ok: boolean; pushed: number; pulled: number; seeded: boolean; cursor: number; applied?: { applied?: number; skipped?: number; conflicts?: number; deferred?: number } };
export const lanSyncTargetGet = () => call<LanSyncTarget>("lan_cloud_get");
export const lanCloudSet = (payload: { url: string; joinCode?: string; clear?: boolean }) =>
  call<{ ok: boolean; url?: string; cleared?: boolean }>("lan_cloud_set", { payload });
export const lanSyncRun = (payload?: { url?: string; addr?: string; port?: number }) =>
  call<LanSyncStats>("lan_sync_run", payload ?? {});
export const lanOnlineJoin = (payload: { url?: string; addr?: string; port?: number; joinCode: string }) =>
  call<{ ok: boolean; hotelName: string; hotelId: string; sync: LanSyncStats }>("lan_online_join", { payload });
// Mail (correction list #6 items 2, 3): the SMTP settings the Administrator
// saves and every send of a document or confirmation through that server.
export const mailConfigGet = () => call<Record<string, unknown>>("mail_config_get");
export const mailConfigSave = (payload: Record<string, unknown>) => call("mail_config_save", { payload });
export const mailSend = (payload: Record<string, unknown>) => call("mail_send", { payload });
export const roomSetState = (roomId: string, state: string) => call("room_set_state", { roomId, state });
export const roomsBoard = () => call("rooms_board");
export const rackGrid = (startDate: string, days: number) => call("rack_grid", { startDate, days });
export const chartLedger = () => call("chart_ledger");
export const paymentRecord = (payload: Record<string, unknown>) => call("payment_record", { payload });
// The Payments tab: every payment across all bookings, with the day's totals
// (Deposit + Payout = Balance, as v1's Transactions screen showed).
export const paymentsList = (payload: Record<string, unknown> = {}) => call("payments_list", { payload });
// A deposit forfeits only when the arrival date's 12:00 checkout passed
// without check-in or cancellation; the desk decides, once, never automatic.
export const paymentForfeit = (payload: Record<string, unknown>) => call("payment_forfeit", { payload });

// The payment inbox (Benedict, Dec 17 2026): provider feeds, polling and
// matching. feed_config_get is a read; the rest change state and carry the
// session token automatically through call().
export const feedConfigGet = () => call<Record<string, unknown>>("feed_config_get");
export const feedConfigSave = (payload: Record<string, unknown>) => call("feed_config_save", { payload });
export const feedPoll = () => call<Record<string, unknown>>("feed_poll");
export const inboxList = () => call<Record<string, unknown>>("inbox_list");
export const inboxMatch = (id: string, bookingId: string) => call("inbox_match", { id, bookingId });
export const inboxIgnore = (id: string, reason: string, restore = false) => call("inbox_ignore", { id, reason, restore });
// Accounting: the expenditure ledger and the monthly profit-and-loss
// statement. Money travels as integer kobo; subtotals are server arithmetic.
export const expenditureAdd = (payload: Record<string, unknown>) => call("expenditure_add", { payload });
export const expenditureList = (payload: Record<string, unknown> = {}) => call("expenditure_list", { payload });
// Credit sales (audit stage 6): sales posted on credit to an organisation,
// settled later through collections. The statement reads these ledgers.
export const creditSaleAdd = (payload: Record<string, unknown>) => call("credit_sale_add", { payload });
export const creditSaleList = (payload: Record<string, unknown> = {}) => call("credit_sale_list", { payload });
export const creditCollectionAdd = (payload: Record<string, unknown>) => call("credit_collection_add", { payload });
export const profitAndLoss = (payload: Record<string, unknown> = {}) => call("profit_and_loss", { payload });
export const profitAndLossYear = (payload: Record<string, unknown> = {}) => call("profit_and_loss_year", { payload });
export const accountingReconciliation = (payload: Record<string, unknown> = {}) => call("accounting_reconciliation", { payload });
// v1's Daily, Monthly and Yearly reports: the deposit ledger grouped by
// Lagos day, month or year, each group with its own Deposit/Payout/Balance
// totals, all server arithmetic in integer kobo.
export const accountingReports = (payload: Record<string, unknown> = {}) => call("accounting_reports", { payload });
// v1's Daily Sales Analysis: one Lagos day's business as a single document,
// the guest folio rows, the occupancy block, the revenue block and the
// payments reconciliation, all server arithmetic in integer kobo.
export const salesAnalysis = (payload: Record<string, unknown> = {}) => call("sales_analysis", { payload });

// Benedict's correction item 2 (Dec 16 2026): the accounting subscription
// gate. The frontend reads it before opening the section or a month.
export const accountingGate = (payload: Record<string, unknown> = {}) => call("accounting_gate", { payload });
export const accountingKpis = (payload: Record<string, unknown> = {}) => call("accounting_kpis", { payload });
// Benedict's correction item 7 (Dec 16 2026): the KPIs occupancy bar became
// a vertical column chart of the daily occupancy rate over the last 30 days.
export const accountingKpisOccupancyDays = (payload: Record<string, unknown> = {}) => call("accounting_kpis_occupancy_days", { payload });
export const keycardsList = () => call("keycards_list");
export const keycardDeactivate = (id: string) => call("keycard_deactivate", { id });
export const chargeAdd = (payload: Record<string, unknown>) => call("charge_add", { payload });
export const menuItemsList = () => call("menu_items_list");
export const menuItemAdd = (payload: Record<string, unknown>) => call("menu_item_add", { payload });
export const menuItemDelete = (id: string) => call("menu_item_delete", { id });
export const menuItemUpdate = (payload: Record<string, unknown>) => call("menu_item_update", { payload });
export const stockEntryAdd = (payload: Record<string, unknown>) => call("stock_entry_add", { payload });
export const stockMovementsList = (payload: Record<string, unknown>) => call("stock_movements_list", { payload });
export const stockQuantities = () => call("stock_quantities", {});
export const stockAnalysis = (payload: Record<string, unknown>) => call("stock_analysis", { payload });
export const dailySalesAnalysis = (payload: Record<string, unknown>) => call("daily_sales_analysis", { payload });
export const laundryServicesList = () => call("laundry_services_list");
export const laundryServiceAdd = (payload: Record<string, unknown>) => call("laundry_service_add", { payload });
export const laundryServiceUpdate = (payload: Record<string, unknown>) => call("laundry_service_update", { payload });
export const laundryServiceDelete = (id: string) => call("laundry_service_delete", { id });
export const chargesSummary = (category: string) => call("charges_summary", { payload: { category } });

// POS (stage 1, Benedict's go-ahead Dec 16 2026): dockets, items, payments
// and the service points a room-service order attaches to. Money integer kobo.
export const posDocketCreate = (payload: Record<string, unknown>) => call("pos_docket_create", { payload });
export const posDocketGet = (id: string) => call("pos_docket_get", { id });
export const posDocketsList = (payload: Record<string, unknown> = {}) => call("pos_dockets_list", { payload });
export const posDocketItemAdd = (payload: Record<string, unknown>) => call("pos_docket_item_add", { payload });
export const posDocketItemSetQty = (payload: Record<string, unknown>) => call("pos_docket_item_set_qty", { payload });
export const posDocketItemRemove = (payload: Record<string, unknown>) => call("pos_docket_item_remove", { payload });
export const posDocketSetDiscount = (payload: Record<string, unknown>) => call("pos_docket_set_discount", { payload });
export const posDocketSave = (id: string) => call("pos_docket_save", { id });
export const posDocketVoid = (id: string, reason: string) => call("pos_docket_void", { id, reason });
export const posPaymentAdd = (payload: Record<string, unknown>) => call("pos_payment_add", { payload });
export const posPaymentDelete = (id: string) => call("pos_payment_delete", { id });
export const posServicePoints = () => call("pos_service_points");
export const posPaymentsList = (payload: Record<string, unknown> = {}) => call("pos_payments_list", { payload });
export const licenseGenerate = (payload: Record<string, unknown>) => call("license_generate", { payload });
export const licenseAccept = (payload: Record<string, unknown>) => call("license_accept", { payload });
export const licensesList = () => call("licenses_list");
export const licenseExpiryCheck = () => call("license_expiry_check");
// Backups (Benedict's backup plan, Dec 19 2026): the automatic rolling
// snapshots of the SQLite database file, with a manual "Back up now".
export const backupsConfigGet = () => call<Record<string, unknown>>("backups_config_get");
export const backupsConfigSave = (payload: Record<string, unknown>) => call("backups_config_save", { payload });
export const backupsRunNow = () => call<Record<string, unknown>>("backups_run_now");
export const backupsList = () => call<Record<string, unknown>>("backups_list");
export const chargeDelete = (id: string) => call("charge_delete", { id });

export const housekeepingList = () => call("housekeeping_list");
export const housekeepingCreate = (payload: Record<string, unknown>) => call("housekeeping_create", { payload });
export const housekeepingSetStatus = (id: string, status: string) => call("housekeeping_set_status", { id, status });
export const housekeepingAssign = (id: string, staffId: string) => call("housekeeping_assign", { id, staffId });
export const guestGet = (id: string) => call("guest_get", { id });
export const guestUpdate = (payload: Record<string, unknown>) => call("guest_update", { payload });
// Scan ID stage A (Benedict, Dec 17 2026): the guest's ID document. The
// document itself rides base64; the scanner source talks to the WIA layer.
export const guestIdImageSet = (id: string, mime: string, b64: string) => call("guest_id_image_set", { payload: { id, mime, b64 } });
export const guestIdImageGet = (id: string) => call("guest_id_image_get", { id });
export const scanIdScannerList = () => call("scan_id_scanner_list", {});
export const scanIdScannerCapture = (deviceIndex: number) => call("scan_id_scanner_capture", { deviceIndex });
// Item 8: the party on a stay. Everyone besides the primary guest is linked
// onto the booking with their own guest record, so their ID and contact
// travel with the stay on the chart and the card.
export const bookingGuestLink = (bookingId: string, guestId: string, relationship: string) =>
  call("booking_guest_link", { payload: { bookingId, guestId, relationship } });
export const bookingGuestUnlink = (bookingId: string, guestId: string) =>
  call("booking_guest_unlink", { payload: { bookingId, guestId } });
// A returning guest lookup: phone or ID number alone pulls the existing record.
export const guestMatch = (phone: string, idNumber: string) =>
  call<{ id: string; fullName: string; phone: string; email: string; address: string; idType: string; idNumber: string; gender?: string; state?: string; country?: string } | null>("guest_match", { phone, idNumber });

// The 12:00 auto-close: checked-in guests whose check-out date has passed are
// closed out automatically at checkout time, Lagos time, by the server.
export const deskAutoclose = () => call<{ closed: number; failed: number }>("desk_autoclose");

export const VERSION_LABEL = "MacSuite v2.0.0 (Foundation)";
export const BUILD_INFO = "build 2026-12-14 (9ce3913)";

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

export const RESTAURANT_SEED = [
  { name: "Jollof rice", price: 4000 },
  { name: "Fried rice", price: 4000 },
  { name: "Spaghetti jollof", price: 3500 },
  { name: "Grilled chicken", price: 6500 },
  { name: "Peppered chicken", price: 5500 },
  { name: "Chicken and chips", price: 5000 },
  { name: "Goat pepper soup", price: 4500 },
  { name: "Egusi and pounded yam", price: 5000 },
  { name: "Fried plantain (dodo)", price: 1000 },
  { name: "Moi moi", price: 800 }
];

export const BAR_SEED = [
  { name: "Star lager", price: 1200 },
  { name: "Heineken", price: 1500 },
  { name: "Guinness Foreign Extra", price: 1200 },
  { name: "Malta Guinness", price: 1000 },
  { name: "Maltina", price: 1000 },
  { name: "Coca-Cola", price: 500 },
  { name: "Fanta Orange", price: 500 },
  { name: "Sprite", price: 500 },
  { name: "Eva water", price: 500 },
  { name: "Tiger beer", price: 1000 }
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
