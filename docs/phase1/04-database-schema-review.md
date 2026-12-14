# 04 - Database Schema and Relationship Review

## Structure
- Primary keys: UUID text on every table. Good for replication; no autoincrement drift.
- Foreign keys: declared where written (e.g. charges.booking_id REFERENCES bookings(id));
  SQLite enforces FKs only when PRAGMA foreign_keys=ON - to verify and enable explicitly.
- Soft deletion: deleted_at on transactional tables; all read paths filter
  deleted_at IS NULL (pattern verified across desk.rs queries this cycle).
- Sync columns: updated_at, deleted_at, rev, origin_node on replicated tables;
  created_at is declared per table - which produced defect D-01 on charges (fixed).

## Defect found and fixed (2d0b231)
- charges had no created_at column while charges_for ordered by it: every booking card and
  the guest chart failed on every real database with "no such column: c.created_at".
  Fixed: column added to the schema for fresh databases; in-place ALTER plus backfill from
  updated_at for existing databases; charge_add now records created_at.
- Lesson: schema drift between tables is silent. Regression test owed (D-01 in 05): a Rust
  unit test asserting the required column set of every table via PRAGMA table_info, so a
  missing column fails CI instead of a client install.

## Migration safety
- open_fresh_or_migrate: existing database -> timestamped backup, then idempotent ALTERs,
  then schema_version recorded in meta. Non-destructive; verified across several upgrades
  on Benedict's install today without data loss.
- Recommendation: keep ALTERs grouped under numbered, ordered migrations so history is
  auditable; never destructive after production setup (directive item).

## Integrity observations and actions owed
- bookings/booking_nights: verify a partial UNIQUE index on (room_id, date) WHERE
  deleted_at IS NULL exists to make double-booking impossible at the database level, not
  only in application logic; add it in a migration if absent.
- Verify ON DELETE/UPDATE behaviour where REFERENCES is declared; prefer soft deletes
  (already the pattern) so references stay intact.
- Guests: phone/ID uniqueness is handled by match-then-update logic; consider a partial
  unique index on phone WHERE phone <> '' AND deleted_at IS NULL, after confirming v1
  allows shared phones (family bookings) - question logged (08).
- Money: integer kobo everywhere; billing.rs and billing.ts are mirrors - a test asserting
  they agree on a shared vector would prevent drift (owed).
- Concurrency: single Mutex<Connection> is correct for Foundation; WAL mode should be
  enabled when the LAN multi-terminal architecture lands (Stage 3).
- Backups: migration-time backup exists; scheduled user-facing backup is a roadmap item.
