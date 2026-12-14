# Original Feature Comparison (audit section C)

Columns per the directive. Statuses use the Phase 1 vocabulary; evidence is CI / SHOT /
LIVE / CODE as defined in docs/phase1/00-README.md. Full data-flow verification was
performed for the accommodation core this cycle; the revenue modules have no v2 flow to
verify yet and are marked accordingly rather than assumed.

| Original feature | Original behaviour | V2 implementation | Status | Evidence | Required correction |
|---|---|---|---|---|---|
| Hotel registration and setup | One-time wizard writes hotel profile, room types, rooms, staff; letterhead details | SetupWizard writes profile, features, lock vendor, staff, room types, rooms | Implemented but defective | LIVE, CODE | AUD-02: guard + role-check + audit; AUD-11: refuse zero rates |
| Staff accounts and roles | Administrator manages staff; login/logout; role separation | Login with Argon2 hashes + legacy upgrade; role checks on 18 desk commands | Implemented but defective | CI, LIVE | AUD-04: server-side sessions; AUD-07: audit logins; staff management UI still missing |
| Room types, rates, inventory | Types with rates; rooms with states | 4 VAT-inclusive types; rooms ready/dirty/OOO; state changes role-checked | Implemented and verified | CI, LIVE | AUD-05: guard room_type_add/room_add |
| Guest registration; returning guests | Register once, recognise on return by phone/ID | match_guest on phone or ID; profile upsert enriches blanks | Implemented and verified | CI, LIVE | Confirm shared-family-phone policy (open question 8) |
| Walk-in bookings | Same-day booking with immediate check-in | checkInNow path runs the same three guards; smart-key issue or rollback | Implemented and verified | CI, LIVE | None outstanding |
| Advance reservations | Future booking holds the room | Reserved status, booking_nights calendar, clash naming | Implemented but defective | CI, LIVE | AUD-01: move corrupts the calendar (the reservation itself is sound) |
| Room moves / date changes | Reservation slides to a new arrival date | booking_move shifts stay and rewrites nights | Implemented but defective | CODE | AUD-01 fix + tests (critical) |
| Extend stay | Later check-out adds priced nights | booking_extend adds the correct span, guards OOO rooms, moves keycard expiry | Implemented and verified | CI, SHOT | None outstanding |
| Check-in | Guards then in-house; key activation for smart hotels | Three guards; card issue on activation or rollback | Implemented and verified | CI, LIVE | None outstanding |
| Check-out / auto-close | 12:00 checkout, releases unused nights, rooms dirty | checkout_in_tx + desk_autoclose at the hotel's checkout time | Implemented and verified | CI, LIVE | None outstanding |
| Guest folio (Bills Info) | TRC, restaurant, bar, laundry, discount, VAT, payments, refunds, balance | billing.rs single source; folio card, invoice, receipt | Implemented but defective -> fixed | LIVE, CI | D-01 fixed 2d0b231, awaiting re-verification; AUD-06 atomicity |
| Payments, deposits, refunds | Cash/POS/transfer deposits; refunds for overpayment | payment_record categories deposit/payout; refund due shown negative | Partially implemented | CI, CODE | Payout (refund) path needs end-to-end verification on a real stay |
| Per-night discounts | Discount per night, basis shown | discount_per_night_kobo, floored at zero, refused above the rate | Implemented and verified | CI, SHOT | Authorisation workflow pending owner decision |
| Guest chart | In-house ledger with what each guest owes | chart_ledger, check-in history only, owes columns | Implemented but defective -> fixed | LIVE | Fixed with D-01; re-verify after update |
| Housekeeping | Clean/maintenance tasks, room status flow | Tasks auto-open at checkout; assign, status flow, timing | Implemented and verified | CI, SHOT | None outstanding |
| Smart keys | Card issue at check-in, expiry at checkout, vendor-agnostic core | keycards lifecycle, vendor abstraction, gating rule | Partially implemented | CI, SHOT | Vendor SDK adapters and the manual custom-SDK avenue remain (Stage 5) |
| Dashboard | Operational overview | dashboard_stats command exists; no screen | Missing | CODE | Build with real queries only (Stage 1) |
| Restaurant POS | Receipt-level sales, salesperson, tiers, credit sales | Not built | Missing | - | Stage 2 per DSA design notes |
| Bar POS | As above for the bar | Not built | Missing | - | Stage 2 |
| Laundry | Per-item billing | Starter catalogue seeded; no workflow UI | Partially implemented | CODE | Stage 2 |
| Inventory / store control (DSA) | Stock ledger with counters | Not built | Missing | - | Stage 2 |
| Accounting (report-level) | Report summaries, no journals | Not built; journals removed by decision | Replaced by an approved alternative; reports pending | - | Stage 1 reports centre |
| Multi-branch / LAN | Separate Access pairs per site; up to 40 PCs | Single-PC SQLite; LAN architecture decided | Missing | - | Stage 3; AUD-04 session work first |
| Printed folio / invoice / receipt | Letterhead, logo, RC number, signatures | PrintDocs with letterhead, logo, bank details, e-signature, stamp | Implemented and verified | CI, SHOT, LIVE | None outstanding |
| Audit trail | Sensitive operations recorded | audit() on desk mutations | Partially implemented | CODE | AUD-07 logins; AUD-02/05 gaps; viewer UI (Stage 1) |
| Backup and recovery | Manual + migration backup | Timestamped backup before every migration | Partially implemented | CODE | User-facing scheduled backup (owner decision pending) |
| Online replication | Central host | sync_outbox written; no transport | Missing | - | Stage 4 on the owner's hosting |
| Booking codes | Sequential per site | MS-<terminal>-seq | Implemented but defective (minor) | CODE | AUD-08: sequence table at Stage 3 |
