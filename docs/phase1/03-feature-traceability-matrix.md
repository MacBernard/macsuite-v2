# 03 - Feature Traceability Matrix

Status vocabulary per the directive. Evidence: CI / SHOT / LIVE / CODE as defined in 00-README.

| # | Original feature (source) | Status | Evidence | Notes |
|---|---|---|---|---|
| 1 | Hotel registration and setup (Booking.mp4; profile) | Implemented and verified | CI, SHOT, LIVE | Setup wizard writes profile; editable afterwards in Hotel details incl. director email, manager e-signature, hotel e-stamp (2d0b231 lineage) |
| 2 | Staff accounts, login/logout, roles (Administrator (2).mp4) | Partially implemented | CI, SHOT, LIVE | Login, logout, role-gated commands verified; staff management UI (create staff, role assignment, password reset) not built |
| 3 | Room types, inventory, rates (Rooms.mp4) | Implemented and verified | CI, SHOT, LIVE | 4 VAT-inclusive types; rooms with ready/dirty/OOO states |
| 4 | Guest registration + returning-guest match (Guest & Chart.mp4) | Implemented and verified | CI, LIVE | Match by phone or ID number; profile with history, preferences, VIP |
| 5 | Walk-in bookings (Booking.mp4) | Implemented and verified | CI, LIVE | Walk-in with check-in-now path; guards enforced |
| 6 | Advance reservations (Reservation.mp4) | Implemented but defective -> fixed, awaiting re-verification | LIVE defect, fix 2d0b231 | booking_get mislabelled data hiccups as "Booking not found" and aborted on NULL fields; fixed, LEFT-JOINed guest, honest errors |
| 7 | Availability / double-booking prevention (Booking.mp4) | Implemented and verified | CI, CODE | Availability derives from bookings + nights (1d6e935); automated double-booking attempt test still to add |
| 8 | Check-in / check-out (Booking.mp4, Guest & Chart.mp4) | Implemented and verified | CI, SHOT, LIVE | Three guards; 12:00 checkout; desk auto-close; checkout releases unused nights |
| 9 | Room transfer / date change (Booking.mp4) | Implemented and verified | CI, SHOT | booking_move + extend-stay; rack drag routing fixed (e04a175) |
| 10 | Guest folio / bills info (Payment & Organisation.mp4) | Implemented but defective -> fixed, awaiting re-verification | LIVE defect, fix 2d0b231 | charges table lacked created_at; schema fixed + backfill migration; card/chart re-open correctly after update |
| 11 | Payments, deposits, refunds (Payment & Organisation.mp4) | Partially implemented | CI, LIVE | Cash/POS/transfer deposits and payments verified; refund posting path not yet verified end-to-end |
| 12 | Per-night discounts (Dec 13 2026 decision) | Implemented and verified | CI, SHOT | Basis shown on card and chart lines; discount authorisation workflow not built (see 08) |
| 13 | Guest chart as in-stay ledger (review-video decision) | Implemented and verified | CI, SHOT | Check-in history only; owes/balance columns |
| 14 | Housekeeping (Rooms.mp4) | Implemented and verified | CI, SHOT | Tasks, status flow, assignment; room state normalisation |
| 15 | Restaurant POS (Accounting.mp4; DSA) | Missing | - | Multi-tier pricing per service point captured in design notes (8d73e3a0) |
| 16 | Bar POS (Accounting.mp4; DSA) | Missing | - | Same notes as 15 |
| 17 | Laundry module (Payment & Organisation.mp4) | Partially implemented | CODE | Starter catalogue seeded at setup with editable rates; full workflow and folio integration pending |
| 18 | Inventory / store control, Daily Stocks Analysis (DSA PDFs) | Missing | - | Item categories, tiers, stock ledger counters captured in design notes |
| 19 | Accounting, report-level, no journals (Accounting.mp4; Dec 13 decision) | Replaced by an approved alternative; reports pending | - | Journals removed per owner decision; report surfaces not yet built |
| 20 | Multi-branch / LAN multi-terminal (Access pairs; Dec 13 decision) | Missing | - | Architecture decided (one host DB, terminals over LAN); not built |
| 21 | Printed folio / invoice / receipt on letterhead | Implemented and verified | CI, SHOT, LIVE | Letterhead + logo + RC number + bank details + signature/stamp; sample PDFs in the shared folder (Dec 14) |
| 22 | Operational reports (Dashboard (2).mp4) | Partially implemented | CODE | Bookings report button present; reports centre, occupancy/revenue/outstanding reports not built |
| 23 | Audit trail of sensitive operations (SEC-2 addendum) | Partially implemented | CODE | audit_log written by desk commands; no viewer UI yet |
| 24 | Backup and recovery | Partially implemented | CODE | Automatic timestamped backup before every migration; no user-facing backup/restore |
| 25 | Smart-key / keycard lifecycle (Administrator (2).mp4; Dec 13 decisions) | Partially implemented | CI, SHOT | Issue/deactivate/expiry-at-checkout verified; check-in gating rule in place; vendor SDK adapters (Onity, dormakaba, ASSA ABLOY, SALTO, generic RFID) and the manual custom-SDK avenue not built |
| 26 | Dashboard (Dashboard (2).mp4) | Missing | - | To be built with real queries only; no decorative charts |
| 27 | Desk memo board | Implemented and verified | SHOT, LIVE | Rack side panel; v2 addition consistent with v1 desk notes |
| 28 | Per-module licensing keys (subscription .docx set) | Missing | - | Decision to keep the system confirmed; not built |
| 29 | Online replication to central host (Dec 13 decision) | Missing | - | sync_outbox written by commands; transport and host service not built |
| 30 | Business-document lifecycle (.docx set) | Awaiting clarification | - | Which documents v2 itself generates vs. office templates (see 08) |
