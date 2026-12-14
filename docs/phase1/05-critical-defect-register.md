# 05 - Critical Defect Register

Living register. Severity: critical (blocks hotel operations) / major / minor / process.

| ID | Severity | Defect | Status | Regression test owed |
|---|---|---|---|---|
| D-01 | critical | charges table lacked created_at; charges_for and every consumer (booking card, folio, guest chart) failed on all real databases: "no such column: c.created_at" | FIXED 2d0b231, CI run 49326039543 green; awaiting Benedict's re-verification on his install | Rust unit test asserting required columns per table (PRAGMA table_info) + a charges_for round-trip test on an in-memory database |
| D-02 | major | booking_row mapped every error, including NULL-field reads on older records, to "Booking not found"; reservations could not open | FIXED 2d0b231 (NULL-safe reads, LEFT JOIN guest, honest error mapping) | booking_get round-trip test incl. a booking with NULL optional fields and an orphaned guest_id |
| D-03 | process | The developer preview runs on the mock bridge and never touches SQLite, so schema-level defects (D-01) cannot surface in preview verification | OPEN | CI integration test that opens the real schema and exercises desk commands end-to-end |
| D-04 | process | No local Rust compile in the dev workspace (no system linker); all Rust verification rides on CI | OPEN, compensated | Keep CI as the gate; treat local tsc as pre-check only |
| D-05 | minor | Keycards tab hidden unless "Smart doors / keycards" was ticked at setup; no post-setup way to change feature selections | OPEN, proposal with Benedict | Feature toggles in Hotel details (proposed Dec 14, awaiting yes) |
| D-06 | major | Discount authorisation workflow absent (who may grant, above what threshold) | OPEN, question in 08 | Once decided: role test for the discount path |
| D-07 | major | Refund posting path not verified end-to-end | OPEN | Refund flow test: post payment, refund, balance recomputation |
| D-08 | major | Double-booking prevention relies on application logic; database-level uniqueness to verify/add | OPEN | Availability + concurrent create test |

Rules: no defect leaves this register without either a passing regression test or a
recorded owner decision. Fixed defects stay listed until re-verified on a real install.
