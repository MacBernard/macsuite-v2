# 01 - Original Feature Inventory (MacSuite v1)

Compiled from the shared Drive folder (MacSuite): the 8 walkthrough videos, the Software
Proposal, the 10 business .docx, the Access front/back-end databases and the Daily Stocks
Analysis samples. Source names are cited per module; the Access databases remain the
authoritative record of v1 data structures and were studied in the earlier build sessions.

## Front desk / accommodation (videos: Booking, Rooms, Reservation, Guest & Chart, Payment & Organisation, Dashboard (2); Access: MacSuite.accdb / MacSuite_be.accdb)
- Hotel registration and setup; hotel profile with letterhead details (name, RC number, contacts, bank details).
- Staff accounts and roles (Administrator, Receptionist); login/logout.
- Room types with rates; room inventory with states (occupied, reserved, dirty, out of order).
- Walk-in bookings with immediate check-in; advance reservations holding rooms.
- Availability control: a room cannot be double-booked; check-in guards (arrival day reached, room clean, previous guest checked out).
- Check-in and check-out; 12:00 checkout time; overnight auto-close of due stays.
- Room transfers and booking date changes (move/extend), re-pricing nights.
- Guest registration with returning-guest recognition (phone / ID number); guest profile with history.
- Guest folio ("Bills Info"): Total Room Charges, restaurant, bar, laundry/other charges, per-night discount, VAT, payments made, refunds, balance due.
- Payments: deposits and part-payments by cash, POS, transfer; refunds; outstanding balances.
- Guest chart / ledger: who is in-house and what they owe.
- Printed documents on hotel letterhead: folio, invoice, receipt; signature lines (manager/guest).
- Operational dashboard (video: Dashboard (2)) and desk memo board.

## Money rules (Software Proposal + business documents + Benedict's Dec 13 2026 confirmations)
- Rates are VAT-inclusive; VAT 7.5% extracted once by division, shown per division.
- Discount applied per night; every line shows its basis.
- All money in naira/kobo; integer minor units.

## Revenue modules (videos: Accounting; DSA samples; Access tables)
- Restaurant POS and bar POS with receipt-level sales lines (INV- numbering), salesperson, service point, discount, deposit, credit sales and payment reconciliation (DSA samples, Majestic Club).
- Daily Stocks Analysis: item catalogue with categories and multiple price tiers (club/lounge/joint), opening stock, new stock, items sold, closing stock; counters for low stock, units sold, units added, out of stock, exceptions.
- Laundry: per-item/service billing.
- Accounting: report-level summaries (v1 keeps no double-entry journals - confirmed by Benedict Dec 13 2026).
- Inventory and store control feeding the stock ledger.

## Platform capabilities
- Multi-branch support (Access: separate front/back-end pairs per client site).
- Smart-key/keycard integration per lock vendor (Administrator (2).mp4; Benedict Dec 13 2026: vendor-agnostic core + per-vendor SDK adapters, manual SDK customisation avenue in Administration).
- Per-module licensing keys (Accounting/Laundry/Restaurant) per the trial and subscription .docx set.
- Backup and recovery; audit trail of sensitive operations.
- Online replication to a central host (Benedict Dec 13 2026: hosted on his own infrastructure).
- Business-document set: trial activation, subscription agreement, proforma invoice, payment receipt, renewal reminder, termination notice, SLA, data-processing agreement.
