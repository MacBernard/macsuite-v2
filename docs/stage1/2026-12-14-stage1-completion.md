# Stage 1 completion report — MacSuite v2.0.0 (Foundation)

Date: 2026-12-14 · Authorized scope: "Stage 1 UI/UX corrections and front-desk workflow improvements", Tasks 1-3 · Implementation commit: 33dff7e · CI green: run 49387888141 on 7135c7a (rust tests, Windows installer build).

## What was delivered

Task 1 — Room status colours (video 01:45):
- `rooms_board` now derives a display status (out_of_order > occupied > reserved > available) from the live booking calendar, not the stored room state alone.
- Rooms cards carry the status as the card's own background in the specified palette (available surface, occupied blue, reserved amber, out-of-order red), with a legend at the top. Housekeeping shows as a separate Clean/Dirty chip and never changes a room's status colour.
- Room rack spans and tiles adopt the same palette. Every card refreshes on state changes through the global refresh key.

Task 2 — Reservation details view (video 02:30):
- The reservation card now shows guest count (adults) and notes.
- Guest bill sheet with VAT-extracted-by-division totals, per-payment receipt, and a Yes/No cancel confirmation.
- Move dates for a reservation (the existing move command), and change room with the new availability guard.

Task 3 — Guest chart profile (video 04:15):
- Clicking a guest chart record opens the shared GuestProfile drawer: guest details, visit history with per-stay charges/paid/balance, VIP flag, preferences and notes. The guest book reuses the same drawer.
- Profile totals come from the same bill rules as the booking card, so the two never disagree.

## Files and components modified (33dff7e, 974 insertions / 289 deletions across 15 files)

Backend (Rust): `src-tauri/src/desk.rs` (+244, rooms_board status derivation and the new booking_change_room command), `src-tauri/src/lib.rs` (+1, command registration), `src-tauri/tests/desk_audit_tests.rs` (+106, five Stage 1 tests).
Frontend (React/TS): `src/screens/Rooms.tsx` (status-coloured cards + legend), `src/screens/RackView.tsx` (same palette), `src/screens/Bookings.tsx` (reservation detail actions), `src/screens/GuestChart.tsx`, `src/screens/Guests.tsx` (rewritten to reuse the drawer), `src/components/GuestProfile.tsx` (new), `src/components/PrintDocs.tsx` (guest bill sheet), `src/lib/types.ts`, `src/api.ts`, `src/dev/mock.ts` (dev bridge: change-room command, guest profile aggregate), `src/styles.css` (status colour tokens), `src/App.tsx`.
Follow-up fix: reservation rows opened the table row index instead of the booking id, so a click read "Booking not found"; now they open the booking (this commit).

## Database and migration changes

None. Schema stays at SCHEMA_VERSION "7"; `db.rs` is untouched in Stage 1. Room changes reuse the existing booking_rooms, booking_nights and keycard tables; the move is audited as `booking.room_change` with the old and new room recorded, and emitted to the replication outbox.

## Tests performed and results

- 5 new Rust integration tests in desk_audit_tests.rs: room change moves the calendar nights and re-snapshots the new room's rate; refuses an out-of-order target; refuses a room another stay holds and rolls back cleanly (partial unique index); requires authorization; rooms_board status follows the status order. Full suite on CI: 19 integration tests + 11 billing unit tests (B1-B7 vectors), all passing.
- Frontend: `tsc` clean, `vite build` clean.
- Screenshots of the delivered interfaces taken from the dev bridge at 1366x768: `design/screens-stage1/01-rooms`, `02-reservation-detail`, `03-guest-profile`, `04-folio`, `05-invoice`, `06-receipt` (stay-wide guest receipt), `07-payment-receipt` (per-payment receipt), `08-guest-bill`.
- Task 4D verified in the live build by clicking through: both the stay-wide Guest receipt and the per-payment Receipt button (payments table) open the print pane; the per-payment receipt prints that single payment only.

## Remaining limitations

- The screenshot runs use the dev-bridge mock (demo bookings), not the live hotel database.
- `cargo check`/`cargo test` still cannot run in this workspace (no Rust toolchain); verification is CI-only.
- Manual-key hotels: room change hands the key card over only when the profile uses smart cards; manual-key hotels need the front desk to physically re-key, which the card shows but cannot do.
