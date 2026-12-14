# 06 - UI/UX Improvement Plan

## Design system (exists, to be documented in-repo)
- tokens.css is the single colour source; per-client palette from the hotel profile;
  Cactus: deep green #1E5B3F, gold #B8892B; serif lockups on printed documents only.
- To add: a documented component sheet (buttons, inputs, tables, dialogs, chips, states)
  with spacing, type scale and icon usage, so every new screen matches without guesswork.

## Screen-level plan (directive Phase 6)
- Every screen: consistent loading, empty, error and success states. Today error banners
  exist (verified LIVE); empty states and loading states to be audited screen by screen.
- Forms: labels above fields, required validation inline beside the field, sensible
  defaults (today = Lagos date, 12:00 checkout), duplicate-submission protection on save
  (disable while pending), clear success feedback.
- Destructive or consequential actions (check-out, cancel booking, delete charge, refund):
  confirmation dialog naming the consequence; never a silent one-click commit.
- Tables: search, sort, filters, pagination where lists grow (guests, bookings, audit),
  consistent naira formatting and date formatting via one shared helper; export where a
  report demands it.
- Keyboard: command palette exists (Ctrl K); ensure tab order and focus states across
  dialogs; Esc closes drawers.
- Contrast: verify text on surface/brand mixes meets WCAG AA, dark mode included.
- Dashboard (to be built): total rooms, occupied, available, out of order, arrivals today,
  departures today, occupancy rate, revenue today, outstanding balances, operational
  alerts - every figure from a real query; no decorative or fabricated charts.

## Per-client customisation
- Feature-gated navigation already works (Keycards appears only with smartDoors).
- Post-setup feature toggles in Hotel details proposed (D-05) so modules can be switched
  without reinstalling.
