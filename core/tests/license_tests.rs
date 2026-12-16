//! Correction item 7 (Benedict, Dec 16 2026): per-module licensing. Only
//! the Developer generates a license code; the Administrator or the Manager
//! accepts one by typing it in, activating each licensed module. Codes are
//! HMAC-signed and verified offline; forged, tampered and expired codes are
//! refused.

use macsuite_core::accounting::accounting_month_covered;
use macsuite_core::db::{license_accept_impl, license_generate_impl, licenses_list_impl};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Admin One','admin','Administrator','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s4','Developer One','developer','Developer','x','2026-12-14T00:00:00Z')", []).unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

#[test]
fn only_the_developer_generates() {
    let conn = db();
    seed(&conn);

    // The Administrator reaches the licensing gate and is refused with the
    // Developer-only message; the Manager and Reception are refused by the
    // session gate itself, before licensing is even considered.
    let err = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "" }), session(&conn, "admin"))
        .unwrap_err();
    assert!(err.contains("Only the Developer"), "the Administrator must be refused: {err}");
    for username in ["manager", "reception"] {
        let err = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "" }), session(&conn, username))
            .unwrap_err();
        assert!(err.contains("not allowed"), "{username} must be refused: {err}");
    }

    // The Developer generates; note the Administrator's every-gate pass
    // stops here on purpose.
    let res = license_generate_impl(&conn, json!({ "modules": ["restaurant", "bar"], "expiresAt": "2027-12-31" }), session(&conn, "developer"))
        .expect("the developer generates");
    assert!(res["code"].as_str().unwrap().starts_with("MS2:restaurant,bar:2027-12-31:"));
}

#[test]
fn accept_activates_and_reaccepting_does_not_duplicate() {
    let mut conn = db();
    seed(&conn);
    let dev = session(&conn, "developer");
    let gen = license_generate_impl(&conn, json!({ "modules": ["restaurant", "bar", "laundry"], "expiresAt": "2027-12-31" }), dev)
        .expect("generate");
    let code = gen["code"].as_str().unwrap().to_string();

    let tok = session(&conn, "manager");
    let accepted = license_accept_impl(&mut conn, json!({ "code": code }), tok.clone()).expect("the manager accepts");
    assert_eq!(accepted["modules"].as_array().unwrap().len(), 3);

    let rows = licenses_list_impl(&conn, tok.clone()).expect("list");
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 1, "one accepted license, one row");
    assert_eq!(rows[0]["modules"], "restaurant,bar,laundry");
    assert_eq!(rows[0]["active"], true);
    assert_eq!(rows[0]["acceptedBy"], "manager");
    assert_eq!(rows[0]["expiresAt"], "2027-12-31");

    // Re-accepting the same code re-records the acceptance instead of
    // duplicating the row.
    license_accept_impl(&mut conn, json!({ "code": code }), tok).expect("re-accept");
    assert_eq!(licenses_list_impl(&conn, session(&conn, "manager")).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn forged_tampered_and_expired_codes_are_refused() {
    let mut conn = db();
    seed(&conn);
    let dev = session(&conn, "developer");
    let gen = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "2027-12-31" }), dev)
        .expect("generate");
    let code = gen["code"].as_str().unwrap().to_string();
    let tok = session(&conn, "manager");

    // A hand-typed look-alike: same shape, wrong signature.
    let forged = "MS2:restaurant:2027-12-31:00000000000000000000000000000000";
    let err = license_accept_impl(&mut conn, json!({ "code": forged }), tok.clone()).unwrap_err();
    assert!(err.contains("not genuine"), "a forged code must be refused: {err}");

    // Tampering with the modules invalidates the signature.
    let tampered = code.replace("restaurant", "restauranx");
    let err = license_accept_impl(&mut conn, json!({ "code": tampered }), tok.clone()).unwrap_err();
    assert!(err.contains("not genuine") || err.contains("does not know"), "a tampered code must be refused: {err}");

    // An expired license.
    let expired = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "2020-01-01" }), session(&conn, "developer"))
        .expect("generate (the Developer may issue a past date, the hotel refuses it)");
    let err = license_accept_impl(&mut conn, json!({ "code": expired["code"].as_str().unwrap() }), tok.clone()).unwrap_err();
    assert!(err.contains("expired"), "an expired code must be refused: {err}");

    // Not a MacSuite code at all.
    let err = license_accept_impl(&mut conn, json!({ "code": "HELLO-WORLD" }), tok).unwrap_err();
    assert!(err.contains("not a MacSuite license code"), "garbage must be refused: {err}");
}

#[test]
fn desk_roles_cannot_accept() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "reception");
    let err = license_accept_impl(&mut conn, json!({ "code": "MS2:restaurant::x" }), tok).unwrap_err();
    assert!(err.contains("not allowed"), "reception must be refused: {err}");
}

#[test]
fn perpetual_license_accepts_with_no_expiry() {
    let mut conn = db();
    seed(&conn);
    let gen = license_generate_impl(&conn, json!({ "modules": ["smartDoors"], "expiresAt": "" }), session(&conn, "developer"))
        .expect("generate");
    let tok = session(&conn, "manager");
    let accepted = license_accept_impl(&mut conn, json!({ "code": gen["code"].as_str().unwrap() }), tok)
        .expect("the manager accepts a perpetual license");
    assert_eq!(accepted["expiresAt"], "");
}

#[test]
fn a_month_an_older_license_covered_stays_covered() {
    let conn = db();
    seed(&conn);
    // v1 parity (Benedict's ModSubscription IsMonthCovered): every
    // subscription row counts, so a month an older license paid for stays
    // open after a newer license begins, and months before any license
    // stay shut.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-old', 'MS2:accounting:2026-11-30:old', 'accounting', '2026-11-30', '2026-10-31T00:00:00Z', 'manager', '2026-11-01T09:00:00Z', 0)", []).unwrap();
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-new', 'MS2:restaurant,accounting:2027-12-31:new', 'restaurant,accounting', '2027-12-31', '2026-11-30T00:00:00Z', 'manager', '2026-12-01T09:00:00Z', 1)", []).unwrap();
    assert!(accounting_month_covered(&conn, "2026-11"), "November is covered by the older license");
    assert!(accounting_month_covered(&conn, "2026-12"), "December is covered by the current license");
    assert!(!accounting_month_covered(&conn, "2026-10"), "October predates every license");
}
