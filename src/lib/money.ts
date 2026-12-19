// Audit cleanup (Benedict, Dec 19 2026): money inputs parse strictly.
// "5,000" and "5,000.50" are naira amounts; "1.000" is not one thousand,
// and malformed text like "12.3.4" is refused instead of half-parsed.
// Returns the amount in kobo, or null when the text is not a clean amount.
export function parseNairaToKobo(text: string): number | null {
  const cleaned = text.replace(/[\u20A6\s]/g, "").replace(/^N(?=\d)/i, "");
  if (!/^(\d{1,3}(,\d{3})+|\d+)(\.\d{1,2})?$/.test(cleaned) && !/^\.\d{1,2}$/.test(cleaned)) return null;
  const value = Number(cleaned.replace(/,/g, ""));
  if (!Number.isFinite(value)) return null;
  return Math.round(value * 100);
}
