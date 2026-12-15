// Vendor-agnostic smart-key core. The database holds the card lifecycle
// (issue, activate, revoke, expiry); each vendor gets an adapter here that
// turns a KeyIssueRequest into whatever its SDK needs. A new vendor joins as
// a new adapter without touching the core (docs/ARCHITECTURE.md, KeyProvider).

use serde_json::{json, Value};

pub struct KeyIssueRequest {
    pub booking_id: String,
    pub room_id: String,
    pub seq: i64,
    /// Encoded into the card AT ISSUE. An offline lock cannot be told to
    /// expire later, so the deadline rides on the card from day one.
    pub expires_at: String,
    pub guest_name: String,
    pub room_number: String,
}

pub struct KeyCredential {
    pub code: String,
    pub vendor: String,
    pub expires_at: String,
    pub payload: Value,
}

pub trait KeyProvider {
    fn vendor(&self) -> &str;
    /// Write the credential to a blank card. Errors block check-in.
    fn issue(&self, req: &KeyIssueRequest) -> Result<KeyCredential, String>;
    /// Re-encode an existing card (front desk reissue after a lost card).
    fn activate(&self, cred: &KeyCredential) -> Result<(), String> {
        let _ = cred;
        Ok(())
    }
    /// Kill a card before its expiry (lost card, early departure).
    fn revoke(&self, cred: &KeyCredential) -> Result<(), String> {
        let _ = cred;
        Ok(())
    }
    /// Read a presented card (audit, lost-card lookup).
    fn read(&self, code: &str) -> Result<Value, String> {
        Ok(json!({ "cardCode": code }))
    }
}

pub fn is_manual(vendor: &str) -> bool {
    vendor.is_empty() || vendor == "manual"
}

/// Manual keys are not a provider: smart-key hotels must never fall back to
/// them silently. The desk layer only calls a provider when the hotel's
/// profile says smart cards are in use.
pub struct ManualKeyProvider;
impl KeyProvider for ManualKeyProvider {
    fn vendor(&self) -> &str { "manual" }
    fn issue(&self, _req: &KeyIssueRequest) -> Result<KeyCredential, String> {
        Err("Smart cards are enabled but this hotel is configured for manual keys; fix the lock vendor in Administration".into())
    }
}

/// Locally-issued RFID/Mifare credential. Real vendor SDKs (Onity, Saflok,
/// ASSA ABLOY, SALTO, custom) slot in beside this with the same shape; today
/// every configured vendor gets a locally-issued code the front desk can cut,
/// and custom vendors stay queueable from Administration.
pub struct GenericRfidProvider { vendor: String }
impl GenericRfidProvider {
    pub fn new(vendor: &str) -> Self { Self { vendor: vendor.to_string() } }
}
impl KeyProvider for GenericRfidProvider {
    fn vendor(&self) -> &str { &self.vendor }
    fn issue(&self, req: &KeyIssueRequest) -> Result<KeyCredential, String> {
        if req.expires_at.is_empty() {
            return Err("A smart key cannot be issued without an expiry; check the booking's check-out date".into());
        }
        let code = match self.vendor.as_str() {
            "custom" => format!("CUSTOM-{}-{}-{:04}", short(&req.booking_id), short(&req.room_id), req.seq),
            _ => format!("MIF-{:04}", 1000 + (seq_hash(&req.booking_id, &req.room_id, req.seq) % 9000)),
        };
        Ok(KeyCredential {
            code: code.clone(),
            vendor: self.vendor.clone(),
            expires_at: req.expires_at.clone(),
            payload: json!({
                "bookingId": req.booking_id, "roomId": req.room_id,
                "guest": req.guest_name, "room": req.room_number,
                "expiresAt": req.expires_at, "code": code
            }),
        })
    }
}

fn short(id: &str) -> String { id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect() }
fn seq_hash(a: &str, b: &str, seq: i64) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for byte in a.bytes().chain(b.bytes()).chain(seq.to_le_bytes()) {
        h ^= byte as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

pub fn provider_for(vendor: &str) -> Box<dyn KeyProvider> {
    if is_manual(vendor) {
        Box::new(ManualKeyProvider)
    } else {
        Box::new(GenericRfidProvider::new(vendor))
    }
}
