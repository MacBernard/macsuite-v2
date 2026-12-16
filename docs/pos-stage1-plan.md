# Restaurant/Bar POS — stage 1 plan (v2)

Source of truth: Cactus v1 (Administrator (2).mp4, 16 frames studied + Sep report rows) and v2's existing groundwork (ServiceDashboard, menu_items, Bookings charge categories, license bits Restaurant=4 POS=16).

## What v1 does (preserved exactly)
- POS window with tabs: Dashboard, Order, RS, Menu, New Stock, Records, Payments, Store, Accounting, Administration.
- Order: Docket ID auto (next int), Customer ID, Customer type (Walk-In Guest / In-house Guest), Customer Name, Email; Order Type Dine-in or Room Service; Service Point = room (RS).
- Categories tab (DRINKS / SOFT MEAL / DESSERT / MAIN DISH) with per-category product buttons; Products tab lists per category with price + stock availability.
- Docket: line items with qty steppers and delete; DISCOUNT %, TOTAL, DUE (red while unpaid), TOTAL PAYMENTS; buttons Discount, Receipt, Payment, Invoice; Save, +Order, prev/next.
- Payment dialog: category (Deposit), Amount, Method (Cash / Point of Sales), details; payments list with delete; DUE goes black at 0.
- Receipt doc RCP-YYMM-<n>: header, customer, point/service, lines with QTY, payments section, totals (Total Charges, Discount, Total Dues, Payment, Closing Balance); Export/Send.
- Charges post to the guest booking card's Restaurant tab (Room, Order, Price, QTY, DISC, Subtotal, Date & Time) feeding Bills Info Restaurant line.
- Records: payments table (Guest, Deposit, Category, Method, Date, Details, Received By) with date filter, export; Deposit/Payout/Balance summary.
- Accounting tab holds the Daily/Monthly/Yearly deposit reports (per-day Guest/Deposit/Category/Method/Details, Deposit-Payout-Balance, Print) + Sales Analysis, Expenditure, P&L, KPIs.

## v2 stage 1 scope (proposed)
1. Core (Rust, integer kobo): tables pos_dockets, pos_docket_items, pos_payments (per site). Commands: create/add/remove line, set qty, set discount %, save/close, list, get; payments add/list/delete; posting to booking charges (category restaurant/bar) for in-house/room service dockets at Save, matching v1.
2. Frontend: Restaurant and Bar dashboards each get the POS tabs Order, RS, Records, Payments (v2 style, deep green/cream); Menu management lives in the existing menu/prices control (list #4 item 4, already approved). Receipt + Invoice as printable A4 documents from the same data.
3. Access: section gated on an active Restaurant (or POS) license bit; screens open to Administrator, Manager, Developer.
4. Laundry: stays as today (booking card + dashboard); a laundry POS can follow.

## Open question (yours)
Does the first POS build include stock control (New Stock + Store, the out-of-stock/running-low dashboard tiles) or do we ship ordering/payments/records first and add stock next stage?

## Defaults I'll take unless you say otherwise
- Discount = percent per docket (v1 shows DISCOUNT %).
- Docket numbers sequential per site; receipts RCP-YYMM-<n> like v1.
- Payment methods Cash and Point of Sales; category label "Deposit" as v1.
- Dashboard tiles show only real counts; if stock is deferred the tiles hold until that stage (no placeholders).
