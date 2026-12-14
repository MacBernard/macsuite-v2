# 07 - Implementation Roadmap

Each stage ends with the directive's verification gate: tsc, production build, rustfmt-style
check, cargo check/test in CI, migration safety on a copy, workflow E2E, no regression.

## Stage 0 - Stabilise (in progress)
- Benedict updates his install to 2d0b231 and re-verifies booking cards, guest chart and
  reservations on his populated database.
- Regression tests for D-01/D-02 (schema column assertions; booking_get round-trips).
- Real-database integration test in CI (D-03).

## Stage 1 - Foundation completion
- Dashboard with real queries (row 26).
- Staff management UI and role administration (row 2).
- Audit log viewer (row 23), backup/restore UI (row 24), reports centre starting with
  bookings, occupancy, revenue, outstanding balances (rows 22, 19).
- Discount authorisation workflow once the threshold is decided (D-06).

## Stage 2 - Revenue modules
- Restaurant and bar POS with service points, salesperson, multi-tier pricing, credit
  sales and payment reconciliation (rows 15-16; DSA design notes).
- Stock ledger and Daily Stocks Analysis report with its counters (row 18).
- Laundry workflow end-to-end onto folios (row 17).
- Inventory/store control feeding the stock ledger.

## Stage 3 - Deployment architecture
- LAN server mode: one machine hosts the database, terminals connect over the hotel
  network (up to 40 PCs); WAL mode; connection and role hardening (row 20).
- Per-module licensing keys (row 28).

## Stage 4 - Replication and central services
- Online replication to Benedict's hosting using the existing sync_outbox (row 29);
  conflict rules by rev/origin_node; backup strategy server-side.

## Stage 5 - Integrations
- Smart-key vendor SDK adapters (Onity, dormakaba/Saflok, ASSA ABLOY, SALTO, generic
  RFID/Mifare) behind locks.rs; manual custom-SDK avenue in Administration (row 25).
- Verify printer behaviour for folio/invoice/receipt on client hardware.

Preservation rule throughout: no working module is rewritten for its own sake; changes are
small, controlled and reviewable; nothing is claimed complete until tested.
