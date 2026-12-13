# MacSuite v2 (Foundation)

Offline-first Windows desktop hotel management system by MacBernard Soft Solutions.
One application, customized per client through a setup wizard and a per-hotel profile.

## Phase 1 (Foundation) scope

- Tauri 2 shell, SQLite database (bundled, offline)
- Setup wizard: hotel identity, feature selection (Restaurant / Laundry / Accounting / Smart doors / Mailer), lock-vendor choice, room inventory seed, laundry starter catalogue, staff accounts
- Login with role gating (hashed passwords)
- Dashboard: live KPI tiles, rooms-by-type summary, room state chips, date/clock panel, memo board
- Per-client theming (deep green / cream default, e.g. Cactus)

## Build

- Dev: `npm install`, `npm run tauri dev`
- Windows installer: GitHub Actions on every push to main (`.exe` NSIS + `.msi`), or `npm run tauri build`

## Roadmap

Phase 2 front-desk core (Bookings, Rooms grid, Reservations, Guests, Chart, keycards) comes next;
full plan lives in the MacSuite v2 feature specification.
