// Vendor-agnostic smart-key core. The database holds the card lifecycle;
// each vendor gets an adapter here that turns a card record into whatever
// its SDK needs. New vendors join as new adapters without touching the core.

pub fn is_manual(vendor: &str) -> bool {
    vendor.is_empty() || vendor == "manual"
}

/// Produce the code the encoder writes to the card. Vendor SDK adapters will
/// replace this with real encoder calls; today every supported vendor gets a
/// locally-issued code the front desk can cut, and custom vendors are queued
/// for their SDK via Administration.
pub fn issue_code(vendor: &str, booking_id: i64, room_id: i64, seq: i64) -> String {
    if is_manual(vendor) {
        return String::new();
    }
    match vendor {
        "custom" => format!("CUSTOM-{}-{}-{:04}", booking_id, room_id, seq),
        _ => format!("K-{}-{}-{:04}", booking_id, room_id, seq),
    }
}
