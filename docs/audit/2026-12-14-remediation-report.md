# MacSuite v2.0.0 (Foundation): critical defect remediation report

Dec 14, 2026. Scope: Benedict's authorization of Dec 14, limited to defect
remediation and regression tests. All authorized work is complete and CI is
fully green (run 49368880481: 21 tests pass, Windows installer built in
3m47s). Work stops here until the next stage is authorized.

## 1. Reservation movement (AUD-01, critical)

What was wrong: `booking_move` re-inserted the room's held nights while
`date < old_check_out`. A forward move therefore wrote ZERO new nights: the
room showed free across its new dates, so another guest could be booked
straight into it. A backward move over-held the old check-out date.

The fix: the new check-out is computed as the stay's own length from the new
check-in (`old_out + delta`), and the hold loop runs to the NEW check-out.
The move runs inside one transaction: the stay's own old nights release
first (so a shift that keeps shared nights does not collide with itself),
each new night is inserted against the live `UNIQUE(room_id, date)` index,
and any clash aborts the whole move with a full rollback.

Files: src-tauri/src/desk.rs (booking_move_impl).

Evidence: three tests (forward, backward, collision + rollback) failed on
CI runs 49363575445, 49364323952 and 49364852066 before the fix and pass on
the final run.

## 2. Setup command protection (AUD-02, critical)

What was wrong: `setup_complete` was unguarded; a repeated run inserted a
duplicate hotel profile and executed `DELETE FROM rooms` / `room_types`,
silently wiping operational data.

The fix: the command refuses when a completed hotel profile exists ("This
hotel is already set up. Sign in and make changes in Hotel settings
instead."). Only first-run setup executes. Corrections go through
`profile_update`, which is Manager-gated and audited. An interrupted setup
(leaving no completed profile) still allows setup to finish: the guard keys
on the completed-profile row, not on a "has run once" flag.

Files: src-tauri/src/db.rs.

Evidence: the aud02 test failed before the fix (rooms wiped to 0) and passes
after, asserting rooms intact and exactly one profile.

## 3. Hotel details saving (AUD-03, high)

What was wrong: the api wrapper exempted every `profile*` command from
attaching the signed-in user, so `profile_update` reached the server without
an actor and the save failed on a real install.

The fix: only `profile_get` stays exempt; `profile_update` now carries the
caller. The server-side Manager-role check was already in place and now
actually receives an identity to check.

Files: src/api.ts.

## 4. Backend-issued sessions (AUD-04, high; the hardening centerpiece)

What was wrong: every state-changing command trusted a username string sent
by the frontend. Anyone driving the command API directly could claim to be
any user, including the manager.

The fix: login now issues a 12-hour session token stored server-side in a
new `sessions` table. Every state-changing command resolves its actor from
`require_session(token)`, which verifies the token exists, has not expired,
and that the account's role is allowed; a forged or expired token is refused
and writes nothing. The client-claimed username path was deleted outright
(`require_role` retired). `prefs_set` and `memo_add` are now session-gated,
and the memo author is the signed-in user rather than the hardcoded
"Reception" (closes the AUD-09 author half). `setup_complete` stays
tokenless by design because it runs before any login exists; the AUD-02
guard covers it.

Database: one new table, `sessions (token, username, created_at,
expires_at)`, added by the standing idempotent schema that runs at every
database open; no existing table altered; SCHEMA_VERSION unchanged at 7.

Files: src-tauri/src/db.rs, src-tauri/src/desk.rs, src/api.ts, src/App.tsx,
src/screens/RackView.tsx, src/dev/mock.ts.

Honest note: the sessions regression test was written together with the fix
rather than before it; the old signature accepted any username string, so a
red run of the token test needed the new signatures. The defect itself was
established by the audit's code reading, and the vulnerable path no longer
exists in the codebase.

## 5. Atomicity of financial transactions (AUD-06, medium)

`payment_record`, `charge_add` and `charge_delete` now write (or reverse)
the row and its audit entry inside one transaction. A failed audit write can
no longer leave an unrecorded payment, charge or reversal behind.

Files: src-tauri/src/desk.rs.

## 6. Authorization for rate and room configuration (AUD-05, high)

`room_type_add` and `room_add` resolve the caller's role on the server
(Manager only) before touching rates or rooms, and write audit rows. The api
wrapper no longer exempts `room_type_add` from carrying the caller.

Files: src-tauri/src/db.rs, src/api.ts, tests.

With the session work above, every state-changing backend command now
resolves and checks its actor server-side. No check relies on hiding a
button or guarding a frontend route.

## 7. SQLite foreign-key enforcement (AUD-12, medium, with an honest finding)

The schema declared foreign keys but nothing forced enforcement. `PRAGMA
foreign_keys = ON` is now set on every connection in `Db::prepare` (install,
migration and test connections alike).

Honest finding: the regression test passed BEFORE the pragma was added, so
fail-before was not demonstrable. The bundled SQLite build already enforces
foreign keys in practice; the audit's "likely off" was cautious rather than
correct. The pragma makes the guarantee explicit and independent of build
flags, and the test pins it so it can never silently regress.

## Database changes and migration details

- One new table: `sessions`. Created by `CREATE TABLE IF NOT EXISTS` inside
  the standing schema that runs at every open, so existing hotel databases
  pick it up in place with no migration step and no data touched.
- Foreign-key enforcement is now on for every connection, including existing
  databases. All relationships are soft-delete-compatible (nothing
  hard-deletes rows other rows reference), so live databases should see no
  change; enforcement is pinned by the aud12 test.
- Tests run on in-memory databases that execute the exact production
  migration path. No production data was touched.

## Regression tests added (src-tauri/tests/desk_audit_tests.rs)

Real SQLite (in-memory, full production schema + migrations), persistence
asserted by reading rows back:

- aud01_moving_forward_holds_every_night_of_the_new_span
- aud01_moving_backward_holds_exactly_the_new_span
- aud01_moving_into_an_occupied_span_is_refused_and_rolls_back
- aud02_repeated_setup_is_refused_and_keeps_rooms
- aud05_room_type_change_is_refused_without_authorization (refusal +
  authorization + persistence)
- sessions_gate_state_changes (forged token refused with nothing written,
  valid session acts, unauthorized role refused, expired session refused)
- aud12_foreign_keys_reject_orphan_financial_rows (pragma pinned + orphan
  rejected)
- baselines (must pass throughout): check-in guards refuse early arrival;
  check-in then checkout releases unused nights, keeps the slept night,
  marks status and dirties the room; extend adds exactly the new nights

Billing tests B1-B7 (11 cases) unchanged and green.

## Test and CI results

- Fail-before (red): runs 49363575445, 49364323952, 49364852066 show the
  AUD-01 x3, AUD-02 and AUD-05 tests failing exactly as the audit predicted,
  with the baseline tests green throughout.
- After the six fixes: run 49365707232 green (9 integration tests + 11
  billing tests, installer built).
- Sessions hardening: three compile-fix cycles (wrapper token pass-through,
  test borrow fixes), then final green.
- Final: run 49368880481 green in 3m47s; 10 integration tests + 11 billing
  tests pass; Windows installer (.exe/.msi) built. TypeScript check clean.

## New finding logged, deliberately not fixed

- Same-day checkout is refused with "Check-out must be at least one night
  after check-in" (surfaced while writing the checkout baseline). Left
  unchanged per the change-control rules; flag it for a future stage.

## Remaining limitations and risks

- AUD-07 (login attempts unaudited, no lockout policy) and AUD-11 (zero-rate
  room types) remain open; outside this authorization.
- Sessions expire after 12 hours with no refresh or manual revocation; a
  lockout/audit policy belongs with AUD-07.
- Foreign keys now reject orphan writes on every database. If an old
  database somehow holds orphan rows, the affected commands would fail
  loudly rather than silently; none were observed.
- Verified in CI (real SQLite tests + production build), as with every stage
  so far; end-to-end use on the Windows app remains Benedict's acceptance
  step.

## Commits (all on main, each documented)

e839b4e AUD-01 move span | 3c4ed74 AUD-02 setup guard | 55135b3 AUD-03
profile exemption | 4af9562 AUD-05 rate/room roles + audit | 30a3c00 AUD-06
atomic money writes | ba1e8ec AUD-12 explicit pragma | 970d006 AUD-04
sessions | 84dd5e5 + 21fe728 + 38db50f session follow-ups | 63eccdc +
e5d5a78 test-harness corrections.
