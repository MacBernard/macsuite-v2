//! billing — the single money-arithmetic module for MacSuite v2.
//!
//! Addendum A section 4 rules, and they are law:
//! 1. Money is integer kobo. No floating point anywhere.
//! 2. Room rates are VAT-inclusive. The rate the guest sees is the rate paid.
//! 3. Discount is a fixed naira amount per night, taken off the VAT-inclusive
//!    rate before VAT is extracted.
//! 4. VAT is 7.5%, extracted by division, never by multiplying by 0.925 or
//!    by 0.075. 0.075 / 1.075 == 3/43 exactly.
//! 5. Per room-night: gross = rate - discount. room_total = gross * nights.
//! 6. VAT is computed ONCE on the total of taxable folio lines, not per
//!    night and not per line.
//! 7. VAT-exempt bookings pay the net amount: room_total / 1.075. Exemption
//!    applies per night (room_night_charge_kobo), so the folio total and
//!    every daily analysis sum agree to the kobo.
//!
//! No screen, report or query may do its own arithmetic. Everything goes
//! through this module.

/// 0.075 / 1.075 reduced to an exact integer fraction.
const VAT_NUM: i64 = 3;
const VAT_DEN: i64 = 43;
/// 1 / 1.075 reduced to an exact integer fraction (40/43).
const EXEMPT_NUM: i64 = 40;
const EXEMPT_DEN: i64 = 43;

/// round_half_up(n / d) for non-negative n and positive d, in integer math.
fn round_half_up(n: i64, d: i64) -> i64 {
    (2 * n + d) / (2 * d)
}

/// Gross for one room line: (rate - discount) * nights, floored at zero.
pub fn room_line_total_kobo(rate_kobo: i64, discount_per_night_kobo: i64, nights: i64) -> i64 {
    let gross_per_night = (rate_kobo - discount_per_night_kobo).max(0);
    gross_per_night * nights
}

/// VAT on a taxable total, computed once for the whole folio.
/// Returns (vat, net); vat + net == taxable_total always.
pub fn vat_extract_kobo(taxable_total_kobo: i64) -> (i64, i64) {
    let vat = round_half_up(taxable_total_kobo * VAT_NUM, VAT_DEN);
    (vat, taxable_total_kobo - vat)
}

/// A VAT-exempt booking pays the net amount of the VAT-inclusive total.
pub fn vat_exempt_payable_kobo(vat_inclusive_total_kobo: i64) -> i64 {
    round_half_up(vat_inclusive_total_kobo * EXEMPT_NUM, EXEMPT_DEN)
}

/// The charge for ONE room night. Non-exempt: the gross (rate - discount),
/// floored at zero. VAT-exempt: the net the exempt guest pays, 40/43 of the
/// gross, rounded half up (rule 7). Exemption applies per night so the
/// folio total and every daily analysis sum agree to the kobo.
pub fn room_night_charge_kobo(rate_kobo: i64, discount_per_night_kobo: i64, vat_exempt: bool) -> i64 {
    let gross = (rate_kobo - discount_per_night_kobo).max(0);
    if vat_exempt {
        round_half_up(gross * EXEMPT_NUM, EXEMPT_DEN)
    } else {
        gross
    }
}

/// Which folio lines attract VAT is owner question 8.3(1); the old app
/// charged VAT on room charges only, so that is the default until answered.
/// Returns the taxable total of the folio.
pub fn taxable_total_kobo(room_kobo: i64, restaurant_kobo: i64, laundry_kobo: i64, other_kobo: i64) -> i64 {
    let _ = (restaurant_kobo, laundry_kobo, other_kobo); // pending 8.3(1)
    room_kobo
}

/// Folio roll-up (addendum 4.1 rule 10). Positive balance: the guest owes
/// the hotel. Negative: the hotel owes the guest ("Refund due"). Zero: settled.
pub fn folio_totals_kobo(
    room_kobo: i64,
    restaurant_kobo: i64,
    laundry_kobo: i64,
    other_kobo: i64,
    deposits_kobo: i64,
    payouts_kobo: i64,
) -> (i64, i64) {
    let total_dues = room_kobo + restaurant_kobo + laundry_kobo + other_kobo;
    (total_dues, total_dues - deposits_kobo + payouts_kobo)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// naira -> kobo
    const fn k(naira: i64) -> i64 {
        naira * 100
    }

    // B1: Standard ₦19,250, 1 night, no discount.
    #[test]
    fn b1_standard_one_night() {
        let total = room_line_total_kobo(k(19_250), 0, 1);
        assert_eq!(total, k(19_250));
        let (vat, net) = vat_extract_kobo(total);
        assert_eq!(vat, 134_302, "VAT must be ₦1,343.02");
        assert_eq!(net, 1_790_698, "Net must be ₦17,906.98");
        assert_eq!(vat + net, total);
    }

    // B2: Luxury ₦31,725, discount ₦1,725 per night, 2 nights.
    #[test]
    fn b2_luxury_discount_two_nights() {
        let total = room_line_total_kobo(k(31_725), k(1_725), 2);
        assert_eq!(total, k(60_000), "gross per night ₦30,000, total ₦60,000");
        let (vat, net) = vat_extract_kobo(total);
        assert_eq!(vat, 418_605, "VAT must be ₦4,186.05");
        assert_eq!(net, 5_581_395, "Net must be ₦55,813.95");
    }

    // B3: Deluxe ₦25,650, discount ₦650 per night, 3 nights.
    #[test]
    fn b3_deluxe_discount_three_nights() {
        let total = room_line_total_kobo(k(25_650), k(650), 3);
        assert_eq!(total, k(75_000), "gross per night ₦25,000, total ₦75,000");
        let (vat, net) = vat_extract_kobo(total);
        assert_eq!(vat, 523_256, "VAT must be ₦5,232.56");
        assert_eq!(net, 6_976_744, "Net must be ₦69,767.44");
    }

    // B8: Folio roll-up with other charges. Room ₦40,000, restaurant
    // ₦5,000, laundry ₦1,500, misc ₦250; deposit ₦20,000, payout ₦0.
    // Total bills ₦46,750; closing balance ₦26,750 owed.
    #[test]
    fn b8_folio_totals_with_other_charges() {
        let (total, balance) = folio_totals_kobo(k(40_000), k(5_000), k(1_500), k(250), k(20_000), 0);
        assert_eq!(total, k(46_750), "Total bills = TRC + other charges");
        assert_eq!(balance, k(26_750), "Closing balance = total less deposit plus payout");
        let (total2, refund) = folio_totals_kobo(k(40_000), 0, 0, 0, k(45_000), 0);
        assert_eq!(total2, k(40_000));
        assert_eq!(refund, -k(5_000), "Overpaid stay shows a refund due");
        // VAT base stays the room division until owner question 8.3(1).
        assert_eq!(taxable_total_kobo(k(40_000), k(5_000), k(1_500), k(250)), k(40_000));
    }

    // B4: Standard ₦19,250, 2 nights, VAT-exempt. Pays the net: 35,813.95.
    #[test]
    fn b5_exempt_night_charge_per_night() {
        // 20,000 gross -> 40/43 = 18,604.65 -> 18,605 rounded half up.
        assert_eq!(room_night_charge_kobo(20_000, 0, true), 18_605);
        // The discount comes off the VAT-inclusive rate before the exemption.
        assert_eq!(room_night_charge_kobo(20_000, 2_000, true), 16_744);
        assert_eq!(room_night_charge_kobo(20_000, 0, false), 20_000);
        // A discount above the rate never bills a negative night.
        assert_eq!(room_night_charge_kobo(5_000, 6_000, true), 0);
    }

    #[test]
    fn b4_vat_exempt_pays_net() {
        let total = room_line_total_kobo(k(19_250), 0, 2);
        assert_eq!(total, k(38_500));
        let payable = vat_exempt_payable_kobo(total);
        assert_eq!(payable, 3_581_395, "Exempt booking pays ₦35,813.95");
        // Rule 7: exempt pays the NET. The payable must equal the net half of
        // vat_extract_kobo on the same total, i.e. no VAT added on top of the
        // net amount. (It is not a claim that extracting VAT from the net
        // yields zero; the payable simply carries no VAT.)
        let (_, net_of_total) = vat_extract_kobo(total);
        assert_eq!(payable, net_of_total, "Exempt payable == net of the same total");
    }

    // B5: Room ₦60,000 + laundry ₦4,500 + restaurant ₦9,000, deposit ₦55,000.
    #[test]
    fn b5_balance_positive_is_owed() {
        let (dues, balance) = folio_totals_kobo(k(60_000), k(9_000), k(4_500), 0, k(55_000), 0);
        assert_eq!(dues, k(73_500), "Total dues must be ₦73,500");
        assert_eq!(balance, k(18_500), "Balance due ₦18,500 (guest owes)");
    }

    // B6: same folio, deposit ₦80,000 -> refund due ₦6,500.
    #[test]
    fn b6_balance_negative_is_refund_due() {
        let (dues, balance) = folio_totals_kobo(k(60_000), k(9_000), k(4_500), 0, k(80_000), 0);
        assert_eq!(dues, k(73_500));
        assert_eq!(balance, -k(6_500), "Balance −₦6,500 (Refund due)");
    }

    // B7: same folio, deposit ₦73,500 -> settled at exactly zero.
    #[test]
    fn b7_balance_zero_is_settled() {
        let (_, balance) = folio_totals_kobo(k(60_000), k(9_000), k(4_500), 0, k(73_500), 0);
        assert_eq!(balance, 0, "Settled");
    }

    // BILL-8: the rate a booking was made at is snapshotted on booking_rooms,
    // so a later rate change never rewrites an existing booking's bill.
    #[test]
    fn bill8_rate_snapshot_is_per_booking() {
        // The module takes the rate as an argument; the caller passes the
        // snapshot stored on booking_rooms, never the current room-type rate.
        let booked_at = k(19_250);
        let raised_today = k(25_000);
        assert_ne!(
            room_line_total_kobo(booked_at, 0, 2),
            room_line_total_kobo(raised_today, 0, 2)
        );
    }

    // Discount can never push a line below zero.
    #[test]
    fn discount_never_negative_gross() {
        assert_eq!(room_line_total_kobo(k(1_000), k(5_000), 3), 0);
    }

    // VAT + net always sum back to the taxable total.
    #[test]
    fn vat_and_net_always_sum() {
        for total in [k(19_250), k(25_650), k(31_725), k(41_125), k(1), k(123_456_789)] {
            let (vat, net) = vat_extract_kobo(total);
            assert_eq!(vat + net, total);
        }
    }
}
