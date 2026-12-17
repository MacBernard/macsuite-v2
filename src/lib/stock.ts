// Quantity states on the stock displays (correction list #5 item 8,
// Benedict Dec 17 2026): 0 or below is red (out of stock), 1-3 is yellow
// (low), above 3 carries no state at all — no green.
export function qtyToneClass(qty: number): string {
  if (qty <= 0) return "inline-flex justify-center items-center rounded-full px-2 text-brand-ink bg-danger";
  if (qty <= 3) return "inline-flex justify-center items-center rounded-full px-2 text-brand-ink bg-warn";
  return "";
}
