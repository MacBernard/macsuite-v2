// Benedict's privilege map (Dec 16 2026): a receptionist rides the rack
// through the payment records and nothing above; the accountant adds
// Accounting and Organisation; the manager holds the rest. The backend
// enforces the same map on every command, so a hidden tab is never the
// whole wall. The Developer role is the builder's own superuser account: it
// passes every backend check and sees every screen.
const ALL = ["Manager", "Accountant", "Reception", "Developer"];

export const NAV_ROLES: Record<string, string[]> = {
  rack: ALL,
  bookings: ALL,
  rooms: ALL,
  reservations: ALL,
  housekeeping: ALL,
  guests: ALL,
  chart: ALL,
  payments: ALL,
  accounting: ["Manager", "Accountant", "Developer"],
  administrator: ["Manager", "Developer"],
  organisation: ["Manager", "Accountant", "Developer"],
  keycards: ALL,
  diagnostics: ["Manager", "Developer"],
};

export function canOpen(role: string, key: string): boolean {
  return (NAV_ROLES[key] ?? ALL).includes(role);
}

// Hotel details: the letterhead, bank details and signature belong to the
// people who run the hotel, never to the desk.
export function canManageHotel(role: string): boolean {
  return role === "Manager" || role === "Developer";
}
