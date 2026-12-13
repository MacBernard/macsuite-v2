# MacSuite v2 — Architecture

Status: draft for approval. One product, customized per client (CACTUS, GVH, TAMUSA, FH are profiles, never forks).

## 1. Stack and justification

| Layer | Choice | Why |
|---|---|---|
| Shell | **Tauri 2** (Rust core + WebView2 UI) | Real Windows .exe; ~10 MB installer vs Electron's 100+; far less RAM, which matters on older hotel PCs. The Rust side owns SQLite, the LAN server, file system, and key-encoder SDK calls. |
| UI | React 18 + TypeScript (strict) + Vite | Modern web-quality UI with type safety across 40+ screens. |
| Styling | **Tailwind CSS + shadcn/ui** (Radix primitives) | Accessible, keyboard-friendly primitives (dialogs, drawers, menus, tables) with full control over the visual tokens. Inter font, Lucide icon set (one set, everywhere). |
| Local data | **SQLite (WAL mode)**, one database per machine | Zero administration on hotel machines, single-file backup/restore, WAL comfortably serves the front-desk read load. |
| Cloud | **PostgreSQL on our own hosting** | The online tier lives on Benedict's hosting — no third-party SaaS in the critical path. One schema per hotel (multi-tenant), reached over HTTPS. |

Why SQLite + a LAN server rather than putting Postgres on the LAN: hotel machines are unmanaged; a single-file database with WAL is the lowest-risk thing a receptionist's PC can run. Write volume at a front desk is small and is serialized through the server role, so SQLite is never the bottleneck.

## 2. Runtime topology (up to 40 terminals per hotel)

- **Terminal mode** (default): every change is written to the local SQLite first and queued in an outbox; UI never waits on the network.
- **Server mode**: the same binary run on the machine that hosts the canonical hotel database. It serves terminals over the hotel LAN (HTTP + token auth, mDNS discovery so terminals find it without typing IPs).
- **Failover**: server down → terminals keep working fully offline and reconcile when it returns. Terminals never block on the server for reads they hold locally.
- Clocks: all timestamps UTC; the server's clock is authoritative for availability math; ULID keys are time-ordered so offline-created records sort correctly everywhere.

## 3. Offline-first replication (the main feature)

- **Outbox pattern**: every local write appends an operation (insert / update / tombstone) to `sync_outbox` with origin node and per-node sequence. A drain loop pushes ops in order and tracks the server cursor.
- **Pull**: server sends deltas since each terminal's cursor; tombstones propagate deletes.
- **Conflict rules are per data type** (see DATA_MODEL.md): room-night availability is strict (the server validates and rejects a losing booking, with the reason shown in the conflict log); descriptive data (guests, notes) is last-write-wins by `updated_at` with an origin-node tiebreak.
- **Visible sync health**: a status indicator in the shell (green = synced, amber = N pending, red = server unreachable) and a **conflict log** screen the manager can read — no silent overwrites.

## 4. Modules and feature flags

- First-run **setup wizard** writes the hotel profile: accommodation (core), plus optional Bar, Restaurant, Laundry, Smart Cards; Accounting is licence-gated.
- Flags live in the router and navigation: a disabled module has no menu entry, no route, no command palette entry, and no reports.

## 5. Smart keys (vendor-agnostic)

- One `KeyProvider` interface: `issue(booking, room, expiry)`, `activate`, `revoke`, `read`. Each lock vendor is a separate adapter (Onity, dormakaba/Saflok, ASSA ABLOY, SALTO, generic RFID/Mifare encoders), selectable in the hotel profile. Administration includes an avenue to add or customize an SDK when a client's vendor is not captured.
- **Expiry is encoded onto the card at issue time.** Many door locks are offline and cannot be told to deactivate later, so a scheduled "deactivate at checkout" job is not relied on for door access; after checkout the card simply stops opening the door at the encoded expiry. A nightly job only *flags* cards of checked-out guests for the audit trail.
- Setting **"Smart key required for check-in"**: on → check-in cannot complete until key issue succeeds; off → manual keys, check-in records normally. Hotels without smart keys are unaffected.

## 6. Licensing

- Base PMS licence per hotel; separate module keys unlock Accounting, Laundry, Restaurant.
- Signed licence file verified fully offline (first activation), with monthly online revalidation and a grace window so a hotel never locks out mid-stay because of a network outage. Licence server on our hosting.

## 7. Accounting

Report-level, like v1: payments, expenses, and per-module revenue reports. No double-entry journals — removed by decision.

## 8. Security

- Staff passwords hashed with Argon2id (the Access back-ends stored plaintext — see ACCESS_NOTES.md).
- Role-based permissions (the "Advantages" field becomes a real role/permission set), and a full audit log over every money movement and room-state change.

## 9. Delivery and process

- GitHub Actions builds the Windows installer (.exe/.msi) on every push to `main`; semantic versioning with release codenames — current line: **MacSuite v2.0.0 (Foundation)**.
- Per Benedict's process: each phase ends with screenshots and a short self-review, and stops for approval before the next phase.
