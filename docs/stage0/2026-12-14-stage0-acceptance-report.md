# Stage 0 acceptance report: MacSuite v2.0.0 (Foundation)

Dec 14, 2026, ~9:00 PM WAT. Prepared for Benedict's acceptance decision.
Automated verification is complete; the Windows installation checklist is
ready for manual execution. No Stage 1 work has started.

## A. Final repository state

- The remediation report is committed at
  docs/audit/2026-12-14-remediation-report.md (commit dbcee83, Dec 14
  19:13 UTC).
- That documentation-only push completed CI successfully: run 49369857926,
  green in 3m57s.
- After it, two Stage 0 acceptance-test commits landed: 7e31270 (four new
  acceptance tests; profile_update's body extracted unchanged into
  profile_update_impl so the Hotel-details test can drive it directly; CI
  red on borrow errors in the new tests only) and 73b390a (test borrow
  fixes; CI green).

| Commit | What it is |
|---|---|
| e839b4e | AUD-01 reservation-move span |
| 3c4ed74 | AUD-02 setup guard |
| 55135b3 | AUD-03 profile exemption |
| 4af9562 | AUD-05 rate/room role gates + audit rows |
| 30a3c00 | AUD-06 atomic money writes |
| ba1e8ec | AUD-12 explicit PRAGMA foreign_keys=ON |
| 970d006 + 84dd5e5 + 21fe728 + 38db50f | AUD-04 backend sessions + follow-ups |
| 63eccdc + e5d5a78 | test-harness corrections (first red run) |
| dbcee83 | remediation report (docs only) |
| 7e31270 + 73b390a | Stage 0 acceptance tests |

CI run links:

- Red (fail-before evidence): 49363575445, 49364323952, 49364852066
- Green after the six fixes: 49365707232
- Sessions follow-up runs (red, compile fixes): 49366868013, 49367559661,
  49368251812
- Remediation final green: 49368880481
- Docs-only green: 49369857926
- Stage 0 acceptance final green: 49374837841

All at https://github.com/MacBernard/macsuite-v2/actions/runs/<id>.

Windows installer: the artifact macsuite-windows-x64 from run 49374837841
was built from commit 73b390a, the latest code on main, and passes the full
test suite (14 integration + 11 billing tests). Download it from the run's
Artifacts section (GitHub sign-in required).

## B. Repaired workflows: automated verification

All of the following ran on run 49374837841 against real SQLite databases
that execute the exact production schema and migrations. Tests live in
src-tauri/tests/desk_audit_tests.rs.

| Benedict's verification item | Automated test | Result |
|---|---|---|
| Moving reservations forward | aud01_moving_forward_holds_every_night_of_the_new_span | pass |
| Moving reservations backward | aud01_moving_backward_holds_exactly_the_new_span | pass |
| Overlapping reservations prevented | aud01_moving_into_an_occupied_span_is_refused_and_rolls_back | pass |
| Original room-nights released correctly | the two move tests + baseline_check_in_then_checkout_releases_nights_and_dirties_room | pass |
| Repeated hotel setup refused | aud02_repeated_setup_is_refused_and_keeps_rooms | pass |
| Existing hotel information intact | same test asserts rooms intact and exactly one profile | pass |
| Hotel details saved under an authenticated Manager | stage0_hotel_details_save_requires_manager_and_persists | pass |
| Unauthorized users blocked from protected records | sessions_gate_state_changes + aud05_room_type_change_is_refused_without_authorization + the Reception refusal in the Hotel-details test | pass |
| Payment/charge rollback when an operation fails | stage0_payment_write_rolls_back_when_the_audit_fails, stage0_charge_write_rolls_back_when_the_audit_fails | pass |
| Backend session validation and role enforcement | sessions_gate_state_changes (forged token refused with nothing written; valid session acts; unauthorized role refused; expired session refused) | pass |
| Persistence after closing and reopening | stage0_database_persists_across_close_and_reopen (file-backed database closed and reopened; booking, hotel setup and room-night holds all survive) | pass |

Billing B1-B7 (11 cases) remain green. TypeScript check clean. The
rollback tests simulate a storage failure at exactly the audit step
(a test-only trigger aborts the audit write) and prove the money row rolls
back with it and nothing is left half-recorded.

## C. Real Windows installation verification (manual, yours)

I cannot run Windows here; everything below is yours to execute. The
automated half of the verification is section B. Checklist:

1. Download the installer artifact from run 49374837841 and install on a
   test PC, VM, or a fresh Windows user profile. Never the hotel's live
   machine.
2. Fresh-database path: the first launch shows the setup wizard. Complete
   it, sign in as the manager you create, and confirm the rack is seeded.
3. Existing-database path (migration): copy macsuite.db from your current
   install's data folder into the test machine's equivalent folder
   (AppData\Roaming\<app data folder>) BEFORE first launch. Launch, sign in
   with your real credentials, and confirm your rooms, bookings and guests
   are intact and setup is NOT offered again. Work on the copy only; the
   live database is never touched.
4. Login and sessions: log in, act, close the app, reopen. You should stay
   signed in until the 12-hour token expires, then be asked to sign in
   again.
5. Repaired workflows on the installed app: move a reservation forward and
   backward; try to move it onto an occupied room (must be refused);
   confirm the rack shows the right nights after each move; open Hotel
   details as Manager, edit and save, reopen to confirm it persisted; sign
   in as a Reception account and confirm manager-only actions are refused
   or hidden.
6. Restart persistence: create a booking, payment and charge; close the
   app fully; reopen; confirm all three are still there with correct
   amounts.
7. The audit viewer is not built yet, so audit entries are verifiable only
   by opening the database file (audit_log table) if you want to check.

## D. Same-day checkout investigation (no behaviour changed)

Where it lives:

- nights_between, src-tauri/src/desk.rs:52-63: rejects any stay whose
  check-out is not at least one day after check-in ("Check-out must be at
  least one night after check-in").
- booking_create_impl (desk.rs:553) calls it at creation: a same-day
  booking (check-out equals check-in) is refused outright.
- checkout_in_tx (desk.rs:179) calls it at early checkout: when a guest
  checks out ahead of schedule, the new check-out becomes today. If the
  guest checked in TODAY (walk-in who books for tonight and leaves the
  same evening), nights_between(today, today) is 0 and the checkout FAILS
  with the same message.
- booking_extend (desk.rs:950) re-validates it; extension to a same-day
  checkout is impossible by construction (expected, not a defect).

Business implications: v2 is a nightly model. Every stay is one or more
nights; booking_nights holds one row per night; availability is the
per-night UNIQUE(room_id, date) index; billing is the room rate times
nights; occupancy reports count room-nights. Day-use (a room let for
daytime hours, conference day packages, transit guests) cannot be
represented: there is no night row to hold, no rate to charge (0 nights =
naira 0), and forcing it through the nightly model would corrupt
occupancy reporting.

Three policy options for your decision; nothing was changed:

1. Keep nightly-only (recommended for Foundation): every guest is booked
   for at least one night; an early departure is billed per hotel policy.
   The same-day checkout failure for a same-day arrival remains, so if
   your hotels sell day rooms this option costs that revenue line.
2. Allow zero-night release: a guest who checks in and leaves the same day
   can check out with zero nights billed (the hotel gives the day away;
   simplest fix, one condition change in checkout_in_tx).
3. First-class day-use support: a stay_type ('overnight' | 'day_use') on
   bookings, a day-use rate per room type, the room held for the day
   separately from the night so one room can sell day-use AND overnight
   on the same date, and day-use excluded from (or separately reported
   in) overnight occupancy. This is the real revenue answer but it
   touches the calendar model, availability, billing, the rack and the
   reports; it deserves its own small design pass, and I would first
   check the walkthrough videos and the Access databases for how v1
   handled day use before designing it.

Consistency note for whichever option you pick: room availability, billing,
reservation dates and occupancy reporting must all move together, which is
why this is a policy decision rather than a quick patch.

## E. Recommended Stage 1 scope

Detailed in the companion document "Stage 1 implementation proposal":

1. Operational hotel dashboard on real database queries (no placeholder or
   fabricated figures anywhere; empty states shown honestly).
2. Staff management and role administration, with the audit log viewer and
   backup/restore adjacent.
3. Reports centre: bookings register, occupancy, revenue, outstanding
   balances, printable on Cactus letterhead.
4. Completion of outstanding accommodation PMS items (discount
   authorisation once you decide the threshold, refund flow verification,
   feature toggles in Hotel details, and the same-day checkout policy from
   section D).

Four decisions from you would unblock parts of it (the full list is in the
proposal): the same-day policy above, the discount authorisation rule
(who may grant, above what threshold), staff password policy (self-change
or manager-only reset), and whether backups should be automatic and where
they go.

## F. Final CI status and stop statement

Latest run 49374837841: SUCCESS, 3m37s, 14 integration tests + 11 billing
tests, installer artifact produced. Remaining open defects: AUD-07 (login
attempts unaudited, no lockout policy), AUD-08 (COUNT codes), AUD-11
(zero-rate room types), D-03/D-04 (process, compensated), D-05/D-06/D-07
(awaiting decisions or Stage 1), D-08 (database-level uniqueness now
exists via the booking_nights index; the dedicated concurrency test is
Stage 1 work). Stage 1 implementation has NOT started and waits for your
explicit approval.
