//! Audit fix 1 (Benedict, Dec 19 2026: "let's start fixing it one by one"):
//! the unauthenticated profile answer carries only what the login screen
//! shows. The manager's signature, the hotel stamp, the RC number, the bank
//! block and the letterhead template are what make a document look official,
//! so a stranger on the network must not read them without a session.

use macsuite_core::db::{profile_get_impl, profile_public_get_impl};
use macsuite_core::{issue_session, open_in_memory};
use serde_json::json;

fn db() -> rusqlite::Connection {
    open_in_memory().expect("test database opens")
}

fn seed_hotel(conn: &rusqlite::Connection) {
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url,
             palette_brand, palette_accent, rc_number, bank_name, bank_account_name,
             bank_account_number, manager_signature, hotel_stamp, lh_template, setup_complete, created_at)
         VALUES ('h1', 'Cactus Hotel Gombe', 'Comfort, redefined', '12 Awolowo Road', '0803 000 0000',
             'desk@cactus.example', 'data:image/png;base64,AAAA', '#1F3B2C', '#B8892B',
             'RC 123456', 'Zenith Bank', 'Cactus Hotel Ltd', '0123456789',
             'data:image/png;base64,SIG', 'data:image/png;base64,STAMP', 'classic', 1,
             '2026-12-19T00:00:00Z')",
        [],
    )
    .unwrap();
}

#[test]
fn the_public_profile_answers_with_login_fields_only() {
    let conn = db();
    seed_hotel(&conn);
    let public = json!(profile_public_get_impl(&conn).expect("public profile"));
    assert_eq!(public["hotelName"], "Cactus Hotel Gombe");
    assert_eq!(public["logoDataUrl"], "data:image/png;base64,AAAA");
    assert_eq!(public["paletteBrand"], "#1F3B2C");
    assert!(public.get("managerSignature").is_none(), "signature must not travel without a session");
    assert!(public.get("hotelStamp").is_none(), "stamp must not travel without a session");
    assert!(public.get("rcNumber").is_none());
    assert!(public.get("bankAccountNumber").is_none());
    assert!(public.get("bankAccountName").is_none());
    assert!(public.get("lhTemplate").is_none());
}

#[test]
fn the_signed_in_profile_still_carries_the_full_record() {
    let conn = db();
    seed_hotel(&conn);
    let full = json!(profile_get_impl(&conn).expect("full profile"));
    assert_eq!(full["bankAccountNumber"], "0123456789");
    assert_eq!(full["managerSignature"], "data:image/png;base64,SIG");
    assert_eq!(full["hotelStamp"], "data:image/png;base64,STAMP");
    assert_eq!(full["rcNumber"], "RC 123456");
}

#[test]
fn the_lan_dispatch_picks_by_session() {
    let mut conn = db();
    seed_hotel(&conn);
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at)
         VALUES ('s1','Admin One','admin','Administrator','x','2026-12-19T00:00:00Z')",
        [],
    )
    .unwrap();

    // No token: the dispatch falls back to the public answer.
    let stranger = json!(
        macsuite_core::lan::dispatch(&mut conn, "profile_get", &json!({})).expect("dispatch runs")
    );
    assert!(stranger.get("managerSignature").is_none());
    assert!(stranger.get("hotelName").is_some());

    // A live session sees the whole profile: a client machine prints the
    // hotel's invoices, which carry the bank block.
    let token = issue_session(&conn, "admin", 1).expect("session issues");
    let staff = json!(
        macsuite_core::lan::dispatch(&mut conn, "profile_get", &json!({ "token": token }))
            .expect("dispatch runs")
    );
    assert_eq!(staff["bankAccountNumber"], "0123456789");
    assert_eq!(staff["managerSignature"], "data:image/png;base64,SIG");
}
