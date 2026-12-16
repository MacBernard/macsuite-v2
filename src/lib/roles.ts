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
  payments: ALL,
  accounting: ["Administrator", "Manager", "Accountant", "Developer"],
  administrator: ["Administrator", "Manager", "Developer"],
  organisation: ["Administrator", "Manager", "Accountant", "Developer"],
  keycards: ALL,
  diagnostics: ["Administrator", "Manager", "Developer"],
  // The service dashboards sit with the price lists: the Administrator, the
  // Manager and the Developer (Benedict, Dec 16 2026, correction item 6).
  restaurant: ["Administrator", "Manager", "Developer"],
  bar: ["Administrator", "Manager", "Developer"],
  laundry: ["Administrator", "Manager", "Developer"],
  // The point of sale rides with the service dashboards: the people who run
  // the hotel and the builder (Benedict, Dec 16 2026).
  pos: ["Administrator", "Manager", "Developer"],
};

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
