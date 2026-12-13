# MacSuite v2 — Data model

## Conventions (every table, no exceptions)

- `id TEXT PRIMARY KEY` — **UUIDv7** (time-ordered UUID; never auto-increment, so records created offline on any terminal never collide).
- `created_at TEXT`, `updated_at TEXT` — UTC ISO-8601.
- `deleted_at TEXT NULL` — tombstone; synced rows are never hard-deleted, so deletes replicate.
- `rev INTEGER` — bumped on every write; sync compares `rev` + `updated_at`.
- `origin_node TEXT` — the node (terminal/server) that made the write.
- Money is stored as integer minor units (kobo) plus a currency code; rates are **snapshotted onto the booking** at booking time so later rate edits never rewrite history.
- All reads filter `deleted_at IS NULL`.

## Core domain tables

**Property & setup**
- `properties` — hotel profile: name, branding (logo paths, colours), `module_flags` (accommodation always on; bar, restaurant, laundry, smart_cards, accounting), `vat_rate` (default 0.075), currency, timezone, key-provider selection.
- `settings` — per-property key/value settings, including `smart_key_required_for_checkin`.

**Rooms & rates**
- `room_types` — name, base capacity, default rate.
- `rooms` — number, floor, type, status (available / occupied / out_of_order), attributes.
- `rate_plans`, `room_rates` — per-night daily rates with weekday/weekend variants; effective dates.

**Guests & bookings**
- `guests` — name, phone, email (kept even though historically sparse), ID type/number, address, notes, VIP flag.
- `bookings` — status (`draft` → `confirmed` → `checked_in` → `checked_out`, plus `cancelled` / `no_show`), source (walk-in / reservation / phone / OTA), guest_id, arrival, departure, **rate snapshot**, total, discount, notes.
- `booking_nights` — one row per room per night: `booking_id`, `room_id`, `date`. **`UNIQUE(room_id, date)` among active rows** is the double-booking guard (checked locally at write and re-validated by the server at sync).

**Front desk**
- `checkins` — booking_id, room_id, checkin time, staff, key status, `manual_key BOOLEAN` (hotels without smart keys record a normal check-in here).
- `checkouts` — checkout time, folio settlement reference, key revoked flag.

**Folio & money**
- `folios` — one per stay; `folio_lines` — charge types: room / bar / restaurant / laundry / miscellaneous / payment / discount / tax. Append-only once any payment exists.
- `payments` — method (cash / POS / transfer), amount, reference, staff.
- `discounts` — basis decided: **per night**. Amount applies per night and the line shows its basis; math order is discount first, then VAT 7.5% by division (price includes VAT), one formula everywhere.
- VAT: one profile-level rate (7.5%), computed by division (gross ÷ 1.075) as decided.

**Smart keys**
- `key_cards` — booking_id, room_id, provider, card serial, `issued_at`, **`expires_at` (encoded onto the card at issue)**, status (issued / active / revoked / expired), audit trail.

**Optional modules**
- `laundry_orders` + `laundry_items` (starter catalogue seeded at setup, editable rates: washing only, washing + ironing, ironing only, per-item services…).
- `restaurant_orders` + `restaurant_order_items`; `bar_orders`; `inventory_items` with reorder levels.
- `accounting_payments`, `accounting_expenses` — report-level only; **no journals** (removed by decision).

**People, security, licensing**
- `users` — Argon2id password hash, role, permission set (successor to the Access "Advantages" field).
- `audit_log` — actor, action, entity, before/after, time.
- `licences` — base PMS key per hotel + module keys, signed, with offline grace state.

**Sync machinery**
- `sync_outbox` — op_type, table, row_id, payload, origin_node, seq, pushed_at.
- `sync_cursors` — per peer, last pulled position.
- `sync_conflicts` — the human-readable conflict log: entity, local vs server value, resolution, time.

## Conflict rules by data type

| Domain | Rule |
|---|---|
| Room-night availability | **Strict.** Server is the authority; a losing booking write is rejected with the winning booking named, and it lands in the conflict log for the manager to resolve (rebook, or move the guest). |
| Booking header fields | Last-write-wins only while `draft`/`confirmed`; after `checked_in`, remote edits are rejected. |
| Folio lines & payments | Append-only; never edited remotely once any payment exists. |
| Guests, notes, descriptive data | Last-write-wins by `updated_at`, tiebreak `origin_node`. |
| Hotel profile / settings | The server (or the originating admin terminal) wins; terminals never overwrite profile changes. |
| Deletes | Tombstones always win over concurrent edits. |
