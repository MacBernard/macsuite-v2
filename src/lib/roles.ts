// Benedict's privilege map, refined Dec 16 2026: the Administrator stands
// above the manager and everybody. The Administrator adds users, adds rooms
// and sets rates, and holds the hotel's information. The manager runs the
// hotel: staff, the hotel's information, the desk and the books, but never
// adds rooms or touches rates. The receptionist rides the rack through the
// payment records and nothing above; the accountant adds Accounting and
// Organisation. The Developer role is the builder's own superuser account:
// it passes every backend check and sees every screen.
// Housekeeping (correction list #4 item 1) sees the desk the way reception
// does, but everything outside the housekeeping tab and the room status marks
// renders view-only: the App gate strips interactivity, and the backend
// refuses every other write from a Housekeeping sign-in.
const ALL = ["Administrator", "Manager", "Accountant", "Reception", "Developer", "Housekeeping"];

export const NAV_ROLES: Record<string, string[]> = {
  rack: ALL,
  bookings: ALL,
  rooms: ALL,
  reservations: ALL,
  housekeeping: ALL,
  guests: ALL,
  chart: ALL,
  // The payment segment opens to every desk role and, since correction
  // list #5 item 5 (Benedict, Dec 17 2026), to the service outlets too:
  // they collect money through the POS, so they read their own outlets'
  // payments. The inbox tab stays the supervisor's, gated in the screen.
  payments: [...ALL, "Waiter", "Cashier", "Bartender", "Laundry attendant"],
  accounting: ["Administrator", "Manager", "Accountant", "Developer"],
  administrator: ["Administrator", "Manager", "Developer"],
  organisation: ["Administrator", "Manager", "Accountant", "Developer"],
  keycards: ALL,
  diagnostics: ["Administrator", "Manager", "Developer"],
  // Discipline and tracking (correction list #4 item 10): recording and
  // reading discipline is management work.
  discipline: ["Administrator", "Manager", "Developer"],
  // The service dashboards sit with the price lists: the Administrator, the
  // Manager and the Developer (Benedict, Dec 16 2026, correction item 6);
  // since correction list #6 item 7 the storekeeper works each outlet's
  // menu inside its own tab too. Correction list #9 item 3 (Benedict, Dec
  // 18 2026): the service roles may now VIEW their own outlets' menus but
  // never manage them — the waiter and the cashier read the restaurant's
  // list, the cashier and the bartender the bar's, the laundry attendant
  // the laundry's, matching each one's POS outlets. Menu and laundry
  // writes stay with the stock keeper and above (canManageMenus and the
  // backend's MENU_SERVICE_ROLES).
  restaurant: ["Administrator", "Manager", "Developer", "Stock keeper", "Waiter", "Cashier"],
  bar: ["Administrator", "Manager", "Developer", "Stock keeper", "Cashier", "Bartender"],
  laundry: ["Administrator", "Manager", "Developer", "Stock keeper", "Laundry attendant"],
  // The point of sale: the people who run the hotel, the builder, and the
  // four service roles (correction list #4 item 2), who work nothing but it.
  pos: ["Administrator", "Manager", "Developer", "Waiter", "Cashier", "Bartender", "Laundry attendant"],
};

// The service roles' outlets inside the POS (correction list #4 item 2): a
// waiter works the restaurant, the bartender the bar and auto-opens on it,
// the laundry attendant stays on laundry, and the cashier covers both
// restaurant and bar and can switch between the two. The backend enforces
// the same rule on every POS command.
export const SERVICE_OUTLETS: Record<string, string[]> = {
  Waiter: ["restaurant"],
  Cashier: ["restaurant", "bar"],
  Bartender: ["bar"],
  "Laundry attendant": ["laundry"],
};

export function isServiceRole(role: string): boolean {
  return Object.prototype.hasOwnProperty.call(SERVICE_OUTLETS, role);
}

// Where a fresh sign-in lands: the service roles straight onto the POS,
// the stock keeper straight onto the Restaurant tab, where the outlets'
// stock has lived since correction list #7 items 3 and 4 (Benedict, Dec 18
// 2026) retired the standalone stock screen, everyone else on the rack.
export function landingNav(role: string): "pos" | "restaurant" | "rack" {
  if (isServiceRole(role)) return "pos";
  if (role === "Stock keeper") return "restaurant";
  return "rack";
}

export function canOpen(role: string, key: string): boolean {
  return (NAV_ROLES[key] ?? ALL).includes(role);
}

// Hotel details: the letterhead, bank details and signature belong to the
// people who run the hotel, never to the desk.
export function canManageHotel(role: string): boolean {
  return role === "Administrator" || role === "Manager" || role === "Developer";
}

// The strict privilege order: nobody assigns a privilege higher than their
// own (Benedict, Dec 16 2026). The backend enforces it on every account
// command; the dropdowns use the same ranks so they never even offer it.
export const ROLE_RANK: Record<string, number> = {
  Housekeeping: 0,
  Waiter: 0,
  Cashier: 0,
  Bartender: 0,
  "Laundry attendant": 0,
  Reception: 1,
  Accountant: 2,
  Manager: 3,
  Administrator: 4,
  Developer: 5,
};

// Rooms and rates are configuration, not the daily desk: only the
// Administrator (and the Developer) adds rooms or touches rates.
export function canManageRooms(role: string): boolean {
  return role === "Administrator" || role === "Developer";
}

// Outlet menus and laundry services (correction list #6 item 7): the
// storekeeper, the manager and the Administrator keep each outlet's list
// current, inside its own tab. The Developer passes every gate.
export function canManageMenus(role: string): boolean {
  return role === "Administrator" || role === "Manager" || role === "Developer" || role === "Stock keeper";
}

// Stock in and issue out on the outlet tabs mirror the backend's stock
// entry roles: the desk roles above, the storekeeper and the accountant.
// The service roles view the menu and its stock levels but never move
// stock (correction list #9 item 3, Benedict, Dec 18 2026).
export function canStockEntry(role: string): boolean {
  return role === "Administrator" || role === "Manager" || role === "Developer" || role === "Stock keeper" || role === "Accountant";
}
