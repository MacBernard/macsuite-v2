# Stage 1 implementation proposal: MacSuite v2.0.0 (Foundation)

Dec 14, 2026. Prepared for Benedict's approval; nothing here is started.
Grounded in docs/phase1 (01 inventory, 03 traceability matrix, 05 defect
register, 06 UI/UX plan, 07 roadmap, 08 unresolved questions), the Deep
Audit and the remediation. No invented requirements: wherever a decision is
Benedict's, it is listed as a question, not assumed.

Guiding rules carried over: correctness over speed, preserve original
functionality over redesign, integer-kobo money only, no fabricated data
anywhere, tokens-only theming, every state-changing command server-gated by
session and role.

## 1. Operational hotel dashboard (real queries, row 26)

Goal: the home screen answers "how is the hotel right now" from live SQL,
never placeholder numbers.

Requirements
- Tonight's occupancy: occupied rooms / sellable rooms (sellable = not
  out_of_order), checked-in bookings counted from booking_nights for today.
- Arrivals today: reservations with check-in = today, not yet checked in;
  Departures today: in-house bookings with check-out = today.
- In-house guests; outstanding balances total (folios minus payments, in
  kobo); revenue today and month-to-date from the payments table.
- Housekeeping snapshot: rooms by state (ready, dirty, occupied,
  out_of_order) plus open tasks.
- Every tile has an honest empty state ("No arrivals today"), never a
  fabricated figure or a shimmering fake chart.
- Role-scoped: question 6 in 08-unresolved-questions asks whether all
  roles see one dashboard or Reception sees a subset. Default until
  answered: one dashboard, Manager and Reception both see it; Developer
  sees the same.

Screen: one Dashboard replacing the current rack-only home; the rack stays
one click away. Layout follows the UI/UX plan (accent-bar cards, tokens
only).

Database dependencies: bookings, booking_nights, booking_rooms, rooms,
guests, payments, charges, housekeeping_tasks, hotel_profile. All existing
tables; no schema change needed. Each tile is one bounded SQL query over
the live database, computed server-side in Rust (never invented in the
frontend).

Backend commands: dashboard_get (one command returning all tile values in
one round-trip), session-gated, DESK_ROLES.

Acceptance tests: seed a known fixture (3 rooms, 1 occupied, 1 reservation
today, 1 due out, payments of known amounts) and assert every tile equals
the hand-computed value; empty database returns zeros with honest empty
states; the in-house count equals COUNT of checked-in booking_nights for
today, cross-checked against the rack.

## 2. Staff management and role administration (row 2)

Goal: create, edit and deactivate staff accounts; manage roles; audit
trail; plus the audit log viewer (row 23) and backup/restore (row 24) that
naturally live beside it.

Requirements
- Staff list with name, username, role, active flag, last login.
- Add staff (name, username, role, password), edit details, reset
  password, deactivate (never delete: FK-safe and audit-preserving).
- Roles: Manager, Reception (+ the app's Developer account untouched).
  Role changes write audit rows.
- Login audit + lockout (AUD-07, the largest remaining open audit item)
  fits naturally in this feature: record attempts, lock after N failed
  tries with an unlock by Manager. N and the lock duration are Benedict's
  to set (proposed default: 5 tries, 15 minutes).
- Audit log viewer: filterable list of audit_log with actor, action,
  object and time. Visible to Manager only, or Reception with redaction,
  per question 5 in 08-unresolved-questions.
- Backup/restore UI: one-click backup of the database file to a chosen
  folder, restore from a backup copy with a confirmation step. Automatic
  daily backup, destination and retention are question 3 in
  08-unresolved-questions.
- Staff password policy is question 2: may staff change their own
  password, or are resets manager-only? Default until answered:
  manager-only reset (matches v1's simpler posture).

Screens: Administration section: Staff list (table + drawer), Audit log
viewer (filterable table), Backup/restore panel.

Database dependencies: staff (exists), audit_log (exists), sessions
(exists); new: login_attempts (username, at, ok) if AUD-07 is approved;
backups write files outside the DB, no schema change.

Backend commands: staff_list, staff_add, staff_update, staff_set_active,
staff_reset_password, staff_change_own_password (if allowed), audit_list,
backup_create, backup_restore. All Manager-only except change_own_password
(self only); every write audited.

Acceptance tests: Reception cannot add or edit staff (refused
server-side); adding a staff member then logging in as them succeeds;
deactivating them refuses their login; 5 failed logins lock the account
and a Manager unlocks it; every action above produces the expected
audit_log rows; backup creates a file and restore from it reproduces the
data byte-for-byte (row counts + checksum).

## 3. Reports centre (rows 22, 19)

Goal: the reports v1's Access databases and videos show, rebuilt on real
queries, printable on the hotel letterhead.

Requirements (starting set per the roadmap)
- Bookings register: date-range, source (reservation/walk-in/online),
  status, guest, room, nights, total, balance; printable (same extraction
  path as the existing Bookings report button).
- Occupancy: rooms sold / available per day over a range, average occupancy
  percentage, arrivals and departures.
- Revenue: payments by method and category over a range, VAT extracted per
  the locked formula, discounts shown.
- Outstanding balances: folios with balance > 0, guest, room, last payment.
- Every figure comes from SQL at run time; a report with no data prints an
  honest empty report, never sample numbers.
- Which reports matter first beyond these four is question 4 in
  08-unresolved-questions.

Screens: Reports hub with date-range picker and per-report print/export.

Database dependencies: read-only over bookings, booking_nights, payments,
charges, guests, rooms; no schema change.

Backend commands: report_bookings, report_occupancy, report_revenue,
report_outstanding, each returning computed rows for a date range,
session-gated to DESK_ROLES (reports read everything; no write).

Acceptance tests: fixture of known bookings/payments across two days;
each report's totals match hand-computed sums; empty range returns an
empty report; the print sheet renders with the letterhead from
hotel_profile.

## 4. Completion of outstanding accommodation PMS functionality

- Discount authorisation (D-06, blocked on your answer): once the
  threshold is decided, the booking form shows a discount field for
  Reception only up to the threshold; above it, Manager approval
  required (server-side check, one audit row per approval). Test: below
  threshold allowed, above refused for Reception, allowed for Manager.
- Refund posting path (D-07): the payout category already exists;
  verify end-to-end on the guest card (post payment, post refund, balance
  recomputation, folio line). Test: refund reduces balance by exactly the
  refund, audit row written.
- Feature toggles in Hotel details (D-05): the setup-wizard selections
  (smart doors, modules) become editable in Hotel details for Manager, so
  a hotel can turn the Keycards tab on after setup. Test: toggling
  smart doors off hides Keycards and stops key enforcement on check-in.
- Same-day checkout policy (from the Stage 0 report, section D): whichever
  option you pick is implemented with its consistency work across
  availability, billing and reports, with tests pinning the policy.
- Guest phone/ID uniqueness (question 8): if family bookings share one
  phone in practice, no unique index; else add one. Your answer decides.
- Database-level double-booking concurrency test (D-08): the
  UNIQUE(room_id, date) index already enforces it; the remaining work is
  a concurrent-create test proving two racing creates cannot both win.

## Order and size

1. Dashboard (self-contained, no decisions blocking) - smallest, ships
   first.
2. Staff management + AUD-07 + audit viewer + backup/restore - one
   workstream; AUD-07's lockout limits need your yes.
3. Reports centre - independent; the four starting reports need no
   decisions.
4. Accommodation completion - depends on your answers (discount rule,
   same-day policy, uniqueness).

No architectural change in Stage 1: single-database desktop remains until
Stage 3 (LAN server), per the approved roadmap.

## Decisions I need from you

1. Same-day checkout policy (option 1, 2 or 3 in the Stage 0 report).
2. Discount authorisation: who may grant, above what threshold.
3. Staff passwords: self-change allowed, or manager-only reset.
4. Backups: automatic daily? Destination and retention.
5. Audit log viewer: Manager-only, or Reception with redaction.
6. Dashboard: one for all roles, or role-scoped tiles.
7. Which reports beyond bookings/occupancy/revenue/outstanding matter first.
8. Guest phone uniqueness in practice.

Defaults are stated for each so work can start the moment you approve;
answered questions replace the defaults.
