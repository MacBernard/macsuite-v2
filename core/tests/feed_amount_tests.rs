//! Audit fix 2 (Benedict, Dec 19 2026: "let's start fixing it one by one"):
//! the feed's amount unit is a saved setting, never a shape guess. Auto
//! keeps the documented shapes; a Kobo or Naira pin in Settings settles
//! every ambiguous shape the same way, so a live API cannot land wrong
//! money. Money becomes integer kobo exactly once, in the adapter.

use macsuite_core::feed::{feed_amount_unit, feed_config_normalize, normalize_row};
use serde_json::json;

fn mp_row(amount: serde_json::Value) -> serde_json::Value {
    json!({
        "id": "txn-1",
        "status": "successful",
        "amount": amount,
        "createdAt": "2026-12-19T06:00:00Z",
        "remarks": "Demo credit - MS-01A2-10003"
    })
}

#[test]
fn auto_reads_a_json_integer_as_kobo() {
    let n = normalize_row("moniepoint", &mp_row(json!(500_000)), "auto").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 500_000);
}

#[test]
fn auto_reads_a_string_and_a_decimal_as_naira() {
    let n = normalize_row("moniepoint", &mp_row(json!("5000.50")), "auto").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 500_050);
    // A whole-naira decimal stays whole: no phantom fifty kobo.
    let n = normalize_row("moniepoint", &mp_row(json!(105.0)), "auto").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 10_500);
    let n = normalize_row("moniepoint", &mp_row(json!(105.5)), "auto").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 10_550);
}

#[test]
fn a_naira_pin_multiplies_whole_numbers() {
    let n = normalize_row("moniepoint", &mp_row(json!(5000)), "naira").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 500_000);
    let n = normalize_row("moniepoint", &mp_row(json!("5000")), "naira").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 500_000);
}

#[test]
fn a_kobo_pin_reads_whole_numbers_as_minor_units_and_refuses_decimals() {
    let n = normalize_row("moniepoint", &mp_row(json!(5000)), "kobo").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 5_000);
    let err = normalize_row("moniepoint", &mp_row(json!(105.5)), "kobo").unwrap_err();
    assert!(err.contains("whole number"), "{err}");
}

#[test]
fn an_explicit_minor_unit_field_is_kobo_under_every_pin() {
    for unit in ["auto", "kobo", "naira"] {
        let mut row = mp_row(json!(999));
        row["amount"] = json!({ "subunit_amount": 720_000 });
        let n = normalize_row("moniepoint", &row, unit).unwrap().unwrap();
        assert_eq!(n["amountKobo"], 720_000);
    }
}

#[test]
fn monnify_stays_naira_by_default_and_honors_a_kobo_pin() {
    let row = json!({
        "transactionReference": "MNF-1",
        "transactionStatus": "PAID",
        "amountPaid": 7200.10,
        "paymentMethod": "ACCOUNT_TRANSFER",
        "paymentDate": "2026-12-19T06:00:00Z"
    });
    let n = normalize_row("monnify", &row, "auto").unwrap().unwrap();
    assert_eq!(n["amountKobo"], 720_010);
    let err = normalize_row("monnify", &row, "kobo").unwrap_err();
    assert!(err.contains("whole number"), "{err}");
}

#[test]
fn the_amount_unit_saves_with_the_config_and_defaults_to_auto() {
    let cfg = feed_config_normalize(&json!({ "provider": "none", "mode": "manual" })).unwrap();
    assert_eq!(cfg["amountUnit"], "auto");
    assert_eq!(feed_amount_unit(&cfg), "auto");
    assert_eq!(feed_amount_unit(&json!({})), "auto");
    let err = feed_config_normalize(&json!({ "provider": "none", "amountUnit": "dollars" })).unwrap_err();
    assert!(err.contains("Amount unit"), "{err}");
    // The Settings panel sends secretKey at the top level; the wizard sends
    // credentials.secret. Both doors must save a Monnify feed.
    let cfg = feed_config_normalize(&json!({ "provider": "monnify", "apiKey": "mn-key-123456", "secretKey": "mn-secret-123456", "amountUnit": "naira" })).unwrap();
    assert_eq!(cfg["amountUnit"], "naira");
    assert_eq!(cfg["credentials"]["secretKey"], "mn-secret-123456");
    assert_eq!(cfg["credentials"]["secret"], "mn-secret-123456");
    let cfg = feed_config_normalize(&json!({ "provider": "monnify", "credentials": { "apiKey": "mn-key-123456", "secret": "mn-secret-123456" } })).unwrap();
    assert_eq!(cfg["credentials"]["secret"], "mn-secret-123456");
}

#[test]
fn the_settings_panels_top_level_keys_reach_the_credentials() {
    let cfg = feed_config_normalize(&json!({ "provider": "moniepoint", "apiKey": "mp-live-key-12345" })).unwrap();
    assert_eq!(cfg["credentials"]["apiKey"], "mp-live-key-12345");
    // An explicit credentials object still wins over a top-level key.
    let cfg = feed_config_normalize(&json!({
        "provider": "moniepoint",
        "credentials": { "apiKey": "from-object-123456" },
        "apiKey": "top-level-123456"
    })).unwrap();
    assert_eq!(cfg["credentials"]["apiKey"], "from-object-123456");
}
