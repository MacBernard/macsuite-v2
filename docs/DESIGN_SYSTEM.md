# MacSuite v2 — Design system

Adopted stack: **Tailwind CSS + shadcn/ui** (Radix primitives), **Inter** font, **Lucide** icons (one set everywhere). Existing screens are restyled onto these tokens in the design-system phase; from then on every new screen is built from them.

## 1. Colour tokens

| Token | Value | Use |
|---|---|---|
| `brand-900` | #12281E | Page backgrounds (dark shell) |
| `brand-700` | #1F3B2C | Primary surface / buttons (deep green) |
| `brand-500` | #2E5A43 | Hover states, active nav |
| `brand-100` | #E8F0EA | Selected rows, subtle fills |
| `cream-50` | #F7F4EB | Content surfaces (panels, forms) |
| `ink-900` | #1A1F1B | Primary text on cream |
| `ink-600` | #5B6B60 | Secondary text |
| `line` | #DDE5DE | Borders and table gridlines |
| `status-occupied` | #1F3B2C | Occupied room-night |
| `status-reserved` | #C98A1B | Reserved / tentatively held |
| `status-available` | #FFFFFF + line border | Free night |
| `status-ooo` | #9AA5A0 | Out of order / maintenance |
| `danger` | #B3261E | Destructive actions, sync conflicts |
| `warn` | #C98A1B | Pending sync, unsaved changes |
| `ok` | #1F6F3D | Synced, success states |

Per-client theming: the profile swaps brand-700/cream for the client palette (GVH gold, TAMUSA, FH) — components never hard-code colours.

## 2. Type and spacing

- **Inter**, tabular numerals for all money and time columns.
- Scale: 12 (labels/footnotes), 13 (dense table body), 14 (body/inputs), 16 (section titles), 20 (page titles), 28 (login hero).
- Spacing on a 4px scale; table rows 32px (dense), control height 32px, page padding 16px, card padding 16px.
- Radius: 8px cards, 6px controls, 999px chips. Shadows: none on the dark shell, one soft elevation for drawers/dialogs only.

## 3. Components

- **DataTable (TanStack Table)**: dense rows, column sorting, per-column text filters, saved views, full keyboard navigation (arrows, Enter to open, Space to select), sticky header, row status chips.
- **DateRange picker**: nights-aware (checkout excludes the last night), blocks sold-out nights in the rack.
- **RoomRack grid**: the home screen component — rooms as rows, dates as columns, drag to create a booking, click to open, colour-coded by status, vertical "today" line.
- **Drawer** (right-side) for create/edit flows — never a modal stack; **Dialog** only for confirmations and destructive actions.
- **Toast** for background outcomes (synced, conflict detected, key issued).
- **Empty states** with the next action written in ("No bookings yet — press N to create one"); **skeleton rows** while loading, never spinners.
- **Status chips**: Occupied, Reserved, Due Out, Out of Order, Unpaid, Synced / Pending / Conflict.

## 4. Keyboard-first front desk

- Global: `Ctrl+K` command palette, `N` new booking, `F2` save, `Esc` close drawer, `?` shortcut sheet.
- Every screen reachable by keyboard; tab order mirrors reading order; focus rings always visible.

## 5. Sample screens (five, for approval)

Mock-ups rendered on the design page (login, room rack home, new booking, check-in with key issuance, folio/bill). Real screenshots of the built app follow in the design-system phase, per the phase process.

## Sample screens (screenshots)

Rendered from `design/mockups.html` (open it in any browser; screenshots in `design/shots/`):

| # | Screen | Image | What it demonstrates |
|---|--------|-------|----------------------|
| 1 | Login | `design/shots/01-login.png` | Split login: deep-green welcome panel with today's arrivals/departures/housekeeping counts, cream sign-in panel, offline-fallback note, real S-mark logo, F2 shortcut on the primary action |
| 2 | Room rack (home) | `design/shots/02-room-rack.png` | Room-by-date tape chart as the home screen: status KPI cards, occupied/reserved/OOO bars across days, legend, N new booking, drag-to-book, Ctrl+K |
| 3 | New booking | `design/shots/03-new-booking.png` | Booking drawer over the dimmed rack: guest search, arrival/departure, room, snapshotted rate, live totals with VAT 7.5% (computed by division), Save booking F2 / Save & check in |
| 4 | Check-in with smart key | `design/shots/04-checkin-keys.png` | Checklist (ID, deposit, key), key issue with expiry encoded at issue (Wed 16 Dec 12:00), check-in blocked until the key issues; manual-key hotels skip this panel |
| 5 | Folio & payment | `design/shots/05-folio-payment.png` | Append-only folio lines, payments in green, subtotal/VAT-in-prices/paid/balance-due panel, Print bill, Settle balance |
