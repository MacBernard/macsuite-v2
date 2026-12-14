# MacSuite v2 Deep Code Audit - Dec 14, 2026

Full technical audit against the original MacSuite software and its approved documentation.
No corrective code was written for this report; findings are classified and every confirmed
defect carries its regression-test specification, to land test-first with the fix.

Scope read in full this cycle: src/api.ts, src-tauri/src/billing.rs, the booking lifecycle in
src-tauri/src/desk.rs (create, check-in, check-out, auto-close, extend, move, payments,
charges, profile, housekeeping entry points), auth and schema in src-tauri/src/db.rs,
src-tauri/src/locks.rs, and the frontend submission paths (Bookings, HotelDetails, RackView,
App). TypeScript: `tsc --noEmit` clean (exit 0). Rust: CI build green (run 49326039543).

## A. Syntax and compilation

| Check | Result |
|---|---|
| TypeScript (tsc --noEmit) | Clean, 0 errors |
| Frontend build | Green in CI on every push |
| Rust compile + unit tests | Green in CI (run 49326039543, 3m31s); no local linker, CI is the gate |
| Imports/exports, component props | No errors found in the read pass |
| SQL syntax and parameters | All queries parameterised; no string-built SQL with user input |
| Dead code | room_type_add and room_add are wired in api.ts but used by no screen (AUD-05) |

## B. Logical defects (the core of this audit)

### AUD-01 - CRITICAL - booking_move writes the wrong nights
File: src-tauri/src/desk.rs, booking_move, the re-insert loop (~line 1057):
`let mut date = new_in; while date < old_out { ... }`.
The loop must fill the NEW span [new_in, new_check_out); it instead fills [new_in, old_out).
- Move a reservation LATER (new_in >= old_out): the loop never runs, ZERO nights are
  written. The booking keeps its new dates but holds no calendar: the room reads as
  available, the rack shows it free, another guest can be booked over it, and check-in
  guards pass. Silent double-booking.
- Any forward move under-inserts by delta nights (a 3-night stay moved 1 day later holds
  2 nights; its last night is sellable twice).
- Move a reservation EARLIER: the loop inserts old_out - new_in nights, i.e. |delta| MORE
  than the stay needs; the room is held past the new check-out for nights nobody pays for.
Root cause: the loop bound was written against the old check-out instead of the new one.
Fix: `while date < new_check_out`. Reproduction: seed booking Dec 20->22, move to Dec 25,
query live booking_nights: 0 rows; rack shows the room free while the reservation stands.
Regression test (test-first, lands with the fix): move forward, backward and by one day;
assert live night count == bookings.nights and first/last dates match the new span, plus a
clash test that a moved stay into an occupied span is refused by name and date.

### AUD-02 - CRITICAL - setup_complete can wipe hotel data
File: src-tauri/src/db.rs, setup_complete (~line 390).
The command has no role check, no audit, and no guard against a completed setup: every call
INSERTs a brand-new hotel_profile row (the id is always a fresh UUID, so the ON CONFLICT
clause never fires) and then runs DELETE FROM rooms and DELETE FROM room_types. The only
protection today is that the UI routes to the wizard only before setup. A stray or repeated
call from any surface erases the room inventory and room types of a live hotel and
duplicates its profile - exactly the "setup or configuration operations could delete or
overwrite existing hotel data" case the directive flags.
Fix: refuse when a profile with setup_complete = 1 exists ("Hotel is already set up; edit
details in Hotel settings"); require_role(Manager); audit the call.
Regression test: call setup_complete twice on a seeded database; the second call must fail
and rooms/room_types must survive byte-identical.

### AUD-03 - HIGH - Hotel details cannot be saved on a real install
Files: src/api.ts (call wrapper), src-tauri/src/desk.rs profile_update (~line 1481).
The wrapper attaches the signed-in actor to every mutating command EXCEPT those whose name
starts with "profile" - which exempts both profile_get (read, fine) and profile_update
(write, fatal). profile_update declares `actor: String`, so on a real install saving Hotel
details fails with a missing-argument error before the role check is ever reached. It works
only in the developer preview, which validates no arguments - the same preview-vs-real gap
as defect D-01/D-03 in the Phase 1 register.
Fix: exempt only "profile_get" (and reads generally), so profile_update carries the actor.
Regression test: covered by the AUD-03 UI-path test once the real-database harness exists
(D-03); immediate check: save Hotel details on the installed build and expect success.

### AUD-04 - HIGH - Identity is claimed by the client, not proven to the server
Files: src/api.ts (SESSION_USER), src-tauri/src/desk.rs require_role.
require_role correctly resolves the actor's role from the staff table (roles are not
spoofable strings) and rejects unknown users - good. But the username itself arrives from
the webview with every command and no session credential backs it: any code running in the
window can act as any staff username. On a single-PC install the practical risk is low
(release builds do not expose devtools), but the directive requires backend-validated
sessions, and the LAN multi-terminal stage makes this critical (a terminal is then a remote
client).
Fix (scheduled before Stage 3, cheap now): login returns an opaque session token stored
server-side with the username, role and expiry; every command takes the token, the server
resolves the actor itself; the frontend actor argument is removed.
Regression test: a command called with a stale or unknown token is refused; a Reception
token cannot pass a Manager-gated command.

### AUD-05 - HIGH - Rate-bearing configuration commands are unguarded
File: src-tauri/src/db.rs, room_type_add (~715), room_add (~740).
Both add rooms or room types - room types carry the rates the whole folio is priced from -
with no role check and no audit entry, and no screen uses them today. Any caller of the
window (or a future terminal) can alter the price structure silently.
Fix: require_role(Manager) plus audit on both; or remove them until the Rooms editor ships.
Regression test: Reception token refused on both; Manager succeeds and audit rows appear.

### AUD-06 - MEDIUM - Money writes are not atomic with their audit entry
Files: src-tauri/src/desk.rs payment_record (~1342), charge_add (~1399).
Each performs INSERT then audit() on the connection without a wrapping transaction. If the
audit write fails, the money row persists unlogged and the UI reports an error - a retry
then double-posts. The frontend already disables the button while busy and payments get a
confirm dialog, which covers the common double-click, but the server must not depend on it.
Fix: wrap insert + audit + outbox in one transaction like booking_create does.
Regression test: in-memory database test asserting a payment and its audit row commit or
vanish together.

### AUD-07 - MEDIUM - Failed sign-ins are not audited
File: src-tauri/src/db.rs login (~514). Successful logins are not audited either, and there
is no lockout after repeated failures. Password storage itself is solid: Argon2 hashes with
an in-place upgrade from the legacy sha256 scheme, and failures return a generic message.
Fix: audit both outcomes (never the password), add a simple per-username backoff.
Regression test: five failed logins then a correct one succeeds but the audit log shows the
attempts.

### AUD-08 - LOW - Booking codes come from COUNT(*)
File: src-tauri/src/desk.rs booking_create. Code = MS-<terminal>-COUNT+10000. Unique while
rows are never purged and while one app holds the database mutex; a purge or two concurrent
terminals (Stage 3) could mint a duplicate against bookings.code UNIQUE and fail the insert
(the transaction rolls back, so no corruption, but the booking fails). Fix at Stage 3 with
the terminal sequence table; harmless today.

### AUD-09 - LOW - Memo author is client-claimed
RackView.tsx:271 hardcodes author "Reception"; memo_add takes any author string with no
role check. Cosmetic integrity only. Fix with the session-token work (AUD-04).

### AUD-10 - LOW - prefs_set is unauthenticated
db.rs:578 writes any key for any username with no auth. Low impact (UI preferences).
Gate it with the session work.

### AUD-11 - LOW - A room type can be created with a zero rate
setup_complete defaults rateKobo to 0 when absent. A zero-rate type silently prices stays
at zero. Validate rate_kobo > 0 at setup and room_type_add.

### AUD-12 - MEDIUM - Foreign keys are declared but likely unenforced
Schema declares REFERENCES on bookings.guest_id, rooms.type_id, charges.booking_id and
others, but no PRAGMA foreign_keys = ON was found at connection open, and SQLite enforces
foreign keys only when that pragma is set per connection. Today application logic keeps
referential integrity (soft deletes everywhere), so no live corruption is expected; the
declarations are currently documentation, not protection.
Fix: set the pragma in open_fresh_or_migrate and add a migration-time integrity check
(PRAGMA foreign_key_check) after each migration.
Regression test: insert a charge for a nonexistent booking and expect a constraint error.

## What was checked and is CORRECT (evidence, not assumptions)
- Money core (billing.rs): exact integer fractions (3/43, 40/43), VAT extracted once by
  division, discount floored at zero, roll-up including payouts (refunds), 11 unit tests
  green in CI; rate snapshotted per booking so later rate edits never rewrite a bill.
- Double-booking prevention at the database level: partial UNIQUE index
  ux_booking_nights_live ON booking_nights(room_id, date) WHERE deleted_at IS NULL
  (db.rs:166) backs the application guard; booking_create also checks clashes explicitly
  and names the conflicting booking code.
- Check-in: three guards (arrival day reached, rooms clean and in service, previous guest
  out); smart-key hotels require successful key issue or the whole booking rolls back.
- Check-out and auto-close: early check-out releases unused nights to the calendar at once,
  rooms return dirty, keycards deactivate, clean tasks auto-open; the 12:00 cutoff honours
  the hotel's checkout time in Lagos time; per-booking transactions; failures are collected
  and reported, never silent.
- Extend-stay: correct added-night span, out-of-order room refused, keycard expiry moves
  with the new check-out.
- All desk commands are parameterised SQL; role checks count 18 require_role call sites
  covering every mutating desk command except those named in AUD-02/05.
- Migration safety: open_fresh_or_migrate takes a timestamped backup, applies idempotent
  ALTERs, records schema_version; verified across several live upgrades today.
- Frontend duplicate-submission protection: busy flags disable every mutating button and
  payments pass a confirmation dialog.

## E. UI/UX findings (specific corrections)
1. Booking card edit toggle reads "Cancel" while editing (noted in the Phase 1 pass); label
   it "Cancel edit" and keep the destructive cancel booking under its own labelled button
   with a confirm dialog.
2. Hotel details drawer: on a real install the save fails (AUD-03); after the fix, surface
   the success state ("Details saved") and inline field errors instead of a bare banner.
3. Keycards tab disappears entirely when smart doors were unticked at setup, and there is
   no post-setup way to change feature selections (D-05, proposal with the owner).
4. Empty states: guests list, bookings list and chart show bare space on an empty database;
   add one-line empty states with the next action ("No guests yet - Add a guest").
5. Loading states: rack and bookings render instantly from local data but give no feedback
   while a slow query runs; add skeleton rows on first load.
6. Currency and dates: consistently formatted through the shared helpers; keep it that way
   in every new screen; the dashboard must not introduce raw numbers.
7. Keyboard: command palette (Ctrl K) exists; ensure focus rings are visible on all
   controls and Esc closes drawers and dialogs consistently.
8. Contrast: gold #B8892B on cream passes for large text only; use it for accents, never
   for body text.

## F. Testing
Executed this cycle: tsc --noEmit (clean), frontend production build (green in CI), Rust
compile + 11 billing unit tests (green in CI, run 49326039543). No test was fabricated and
none was claimed to have run that did not.
Specified, to land test-first with each fix: AUD-01 move-span tests, AUD-02 setup-guard
test, AUD-06 payment atomicity test, AUD-12 FK pragma test, plus the D-01/D-03 harness from
the Phase 1 register (schema column assertions; real-database integration test).

## G. Severity summary
- Critical: AUD-01 (move corrupts the availability calendar), AUD-02 (setup can wipe rooms
  and duplicate the profile).
- High: AUD-03 (hotel details unsavable on a real install), AUD-04 (claimed identity),
  AUD-05 (unguarded rate-bearing commands).
- Medium: AUD-06 (money writes not atomic), AUD-07 (logins unaudited), AUD-12 (FK pragma).
- Low: AUD-08, AUD-09, AUD-10, AUD-11.
Recommended fix order: AUD-03 (one line, unblocks hotel details today), AUD-01 (one line +
tests), AUD-02 (guard + tests), then AUD-06/12 with the harness, AUD-04/05 with the session
work. Nothing in this report was fixed in this pass; the report comes first, per the
directive.
