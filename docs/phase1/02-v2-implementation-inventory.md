# 02 - MacSuite v2 Current Implementation Inventory

Repository state as of commit 2d0b231 (Dec 14, 2026), all verified LIVE on Benedict's
installed build with a populated database, or via CI/SHOT as marked.

## Architecture
- Desktop: Tauri 2. Rust backend (src-tauri/src): db.rs (schema, migrations, connection),
  desk.rs (all desk commands, 1,879 lines), billing.rs (money core, 191 lines, 11 unit tests),
  locks.rs (lock-vendor abstraction), winstate.rs, lib.rs (command registry).
- Frontend: React + TypeScript + Vite. 10 screens (Login, SetupWizard, RackView, Rooms,
  Reservations, Bookings, Housekeeping, Guests, GuestChart, Keycards) + components
  (Sidebar, HotelDetails, Letterhead, PrintDocs, CommandPalette). 6,680 LOC total.
- Design system: tokens.css is the single colour source; per-client palette from the hotel
  profile; Cactus palette #1E5B3F / #B8892B; serif lockups on printed documents.
- Developer preview only: src/dev/mock.ts mirrors the backend for browser screenshots and
  is bypassed entirely when the Tauri runtime is present.

## Backend commands (desk.rs, all parameterised SQL)
guests_list, guest_add, guest_get, guest_update, guest_match; booking_create, bookings_list,
booking_get, booking_cancel, booking_check_in, booking_check_out, booking_extend,
booking_move, desk_autoclose; rooms_board, rack_grid, room_set_state; chart_ledger;
payment_record, charge_add, charge_delete; keycards_list, keycard_deactivate;
housekeeping_list/create/set_status/assign; profile_update; plus login, staff and profile
commands in db.rs/lib.rs. Mutating commands enforce role via require_role; the frontend
session guard exempts read commands only.

## Database (SQLite, macsuite.db in app data)
Tables: meta, hotel_profile, staff, guests, rooms, room_types, bookings, booking_rooms,
booking_nights, charges, payments, keycards, housekeeping_tasks, audit_log, sync_outbox.
Every identifier is a UUID string; every amount is integer kobo; soft deletion via
deleted_at on transactional tables; sync columns (updated_at, deleted_at, rev, origin_node)
on replicated tables. Migrations: open_fresh_or_migrate takes a timestamped backup, applies
idempotent ALTERs, records schema_version in meta.

## Business rules implemented
VAT-inclusive rates with 7.5% VAT extracted once by division; per-night discount; TRC =
total room charges; folio = room charges + restaurant + bar + laundry; checkout releases
unused nights; check-in guards (arrival day, room clean, previous guest out); returning
guest matched by phone or ID; keycard expiry at checkout time; smart-key hotels require
successful key activation for check-in (manual-key hotels check in without activation).

## Verification performed this cycle
- CI (run 49326039543, green, 3m31s): tsc + vite production build; 11 Rust unit tests
  (billing B1-B7 suite and related).
- LIVE on Benedict's install: room rack with real occupancy, guests screen and profile,
  bookings list; the real-database defects below were found here and fixed in 2d0b231.
- SHOT harness: reservation routing from rack, guest profile editing, booking card,
  hotel details drawer, chart behaviour.

## Intentionally not yet built (tracked in the matrix and roadmap)
Dashboard, staff management UI, audit log viewer, backup/restore UI, reports centre,
restaurant POS, bar POS, laundry workflow, inventory/store, licensing keys, LAN
multi-terminal architecture, online replication service, real lock-vendor SDK adapters.
