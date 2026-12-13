# MacSuite v2 — Findings in the Access source

Items already decided with Benedict are marked **resolved**; open items need his call.

1. **Inconsistent per-room VAT amounts** in Bills Info — some rooms carried hand-entered VAT. **Resolved:** one profile-level 7.5% rate, computed by division.
2. **"TRC" label** was ambiguous. **Resolved:** Total Room Charges, the room subtotal line.
3. **Discount basis ambiguous** — the source applies discounts without making clear whether they are per-night or per-stay. **Resolved (Benedict, Dec 13):** discounts apply **per night**; the discount amount on a folio line is the nightly discount × the nights it covers, shown on every line it touches.
4. **Plaintext staff passwords in every back-end** (the shared staff row, "Advantages=Developer"). **Resolved in v2:** Argon2id hashing + real role/permission sets.
5. **Journals** existed in the accounting area but were removed from real use. **Resolved:** no journals in v2; accounting stays report-level.
6. **Guest email column mostly empty.** **Resolved:** kept, for future guests with email.
7. **Smart keys had no software model at all** — the Cactus smart-door feature lived outside the database. **Resolved:** smart cards are a general module with a vendor-agnostic KeyProvider + per-vendor SDK adapters.
8. **Four diverging front-ends + four back-ends of the same schema** — the forks had already drifted. **Resolved:** one product with per-client profiles.
9. **Room availability derived by ad-hoc queries with no uniqueness guard** — nothing in the schema stops two bookings claiming the same room-night. **Resolved in v2:** `UNIQUE(room_id, date)` on active nights plus server-side re-validation at sync.
10. **No rate snapshot on bookings** — a later rate edit rewrote the value historical bills implied. **Resolved in v2:** rates snapshot at booking time.
