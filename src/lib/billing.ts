// Front-end mirror of src-tauri/src/billing.rs, the single money-arithmetic
// module. The Rust module is authoritative for the real app; this file exists
// so the browser dev bridge (src/dev/mock.ts) shows the same numbers without
// the shell. Same rules: kobo integers, VAT computed ONCE on the folio total
// by division (3/43 == 0.075/1.075 exactly), round-half-up.

/** One room line: rate is VAT-inclusive, discount is per night. */
export function roomLineTotalKobo(rateKobo: number, discountPerNightKobo: number, nights: number): number {
  const perNight = Math.max(rateKobo - discountPerNightKobo, 0);
  return perNight * nights;
}

/** VAT-exempt payable: the VAT-inclusive total divided by 1.075, rounded half up. */
export function vatExemptPayableKobo(vatInclusiveTotalKobo: number): number {
  return Math.floor((2000 * vatInclusiveTotalKobo + 1075) / 2150);
}

/** Split a VAT-inclusive total into VAT and net: VAT = round_half_up(total x 3/43). */
export function vatExtractKobo(taxableTotalKobo: number): [number, number] {
  const vat = Math.floor((2 * taxableTotalKobo * 3 + 43) / 86);
  return [vat, taxableTotalKobo - vat];
}

/** Taxable total: room charges plus the optional module charges, all VAT-inclusive. */
export function taxableTotalKobo(roomKobo: number, restaurantKobo: number, laundryKobo: number, otherKobo: number): number {
  return roomKobo + restaurantKobo + laundryKobo + otherKobo;
}

/** Dues, deposits, payouts to balance. Positive: guest owes. Negative: refund due. */
export function folioTotalsKobo(
  roomKobo: number, restaurantKobo: number, laundryKobo: number, otherKobo: number,
  depositsKobo: number, payoutsKobo: number
): { totalDuesKobo: number; vatKobo: number; netKobo: number; balanceKobo: number } {
  const totalDuesKobo = roomKobo + restaurantKobo + laundryKobo + otherKobo;
  const [vatKobo, netKobo] = vatExtractKobo(taxableTotalKobo(roomKobo, restaurantKobo, laundryKobo, otherKobo));
  const balanceKobo = totalDuesKobo - depositsKobo + payoutsKobo;
  return { totalDuesKobo, vatKobo, netKobo, balanceKobo };
}
