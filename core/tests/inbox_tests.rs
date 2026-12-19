//! The payment inbox's own tests (Benedict, Dec 17 2026): a poll can never
//! double-count a payment, a narration's booking code only suggests, nothing
//! posts until a person does, and posting walks the same payments row the
//! desk's own record-payment writes. Money is integer kobo end to end.

use macsuite_core::desk::{
    booking_create_impl, feed_config_get_impl, feed_config_save_impl, feed_poll_impl,
    inbox_ignore_impl, inbox_list_impl, inbox_match_impl,
};
use macsuite_core::{issue_session, lagos_today, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap() + chrono::Duration::days(offset)).to_string()
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Standard',19250,'2026-12-14T00:00:00Z','node1')", []).unwrap();
    conn.execute("INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES ('r101','101','t1','ready','2026-12-14T00:00:00Z','node1')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Service One','waiter','Waiter','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
}

fn booking(conn: &mut Connection, tok: &str) -> (String, String) {
    let b = booking_create_impl(conn, json!({
        "checkIn": lagos_today(), "checkOut": day(2), "source": "walk_in",
        "rooms": [{"roomId": "r101"}],
        "guest": {"fullName": "Ada Obi", "phone": "08022222222"}, "checkInNow": false
    }), tok.to_string()).unwrap();
    (b["id"].as_str().unwrap().to_string(), b["code"].as_str().unwrap().to_string())
}

fn poll(conn: &mut Connection, tok: &str, provider: &str, rows: Value) -> Value {
    feed_poll_impl(conn, tok.to_string(), json!({ "provider": provider, "rows": rows })).expect("poll stores")
}

#[test]
fn a_poll_normalizes_dedupes_and_never_double_counts() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let tok = issue_session(&conn, "manager", 1).unwrap();
    // Moniepoint shape: subunit amount, completed status.
    let moniepoint_row = json!({
        "id": "mp-txn-1", "status": "successful", "amount": { "subunit_amount": 715000 },
        "createdAt": "2026-12-17T08:00:00Z", "type": "SETTLEMENT", "narration": "Transfer for room deposit"
    });
    let r = poll(&mut conn, &tok, "moniepoint", json!([moniepoint_row.clone(), moniepoint_row]));
    assert_eq!(r["new"], json!(1), "the same transaction id polls once");
    assert_eq!(r["duplicates"], json!(1), "the repeat is counted, not stored");
    // Monnify shape: naira decimal, PAID, reserved-account transfer.
    let monnify_row = json!({
        "transactionReference": "MNFY-1", "transactionStatus": "PAID",
        "amountPaid": 7200.10, "paymentMethod": "ACCOUNT_TRANSFER",
        "paymentDate": "2026-12-17T09:00:00Z", "narration": "transfer 7200.10"
    });
    let r = poll(&mut conn, &tok, "monnify", json!([monnify_row]));
    assert_eq!(r["new"], json!(1));
    let list = inbox_list_impl(&conn, tok.clone()).unwrap();
    let rows = list["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let mp = rows.iter().find(|x| x["txnId"] == json!("mp-txn-1")).unwrap();
    assert_eq!(mp["amountKobo"], json!(715000), "subunits pass through as integer kobo");
    assert_eq!(mp["source"], json!("pos"));
    let mf = rows.iter().find(|x| x["txnId"] == json!("MNFY-1")).unwrap();
    assert_eq!(mf["amountKobo"], json!(720010), "7200.10 naira becomes 720010 kobo exactly");
    assert_eq!(mf["source"], json!("transfer"));
    // A failed transaction and a zero amount never become inbox rows.
    let r = poll(&mut conn, &tok, "monnify", json!([
        { "transactionReference": "MNFY-2", "transactionStatus": "FAILED", "amountPaid": 5000 },
        { "transactionReference": "MNFY-3", "transactionStatus": "PAID", "amountPaid": 0 }
    ]));
    assert_eq!(r["new"], json!(0));
    assert_eq!(r["skipped"], json!(2));
}

#[test]
fn a_narration_suggests_but_only_a_person_posts() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let tok = issue_session(&conn, "manager", 1).unwrap();
    let (bid, code) = booking(&mut conn, &tok);
    assert!(code.starts_with("MS-"), "booking codes mint as MS-");
    let r = poll(&mut conn, &tok, "mock", json!([
        { "txnId": "MOCK-1", "amountKobo": 500000, "occurredAt": "2026-12-17T07:30:00Z",
          "narration": format!("Deposit transfer for booking {} Ada Obi", code) },
        { "txnId": "MOCK-2", "amountKobo": 1200000, "occurredAt": "2026-12-17T07:40:00Z",
          "narration": "unexplained credit" }
    ]));
    assert_eq!(r["new"], json!(2));
    assert_eq!(r["autoMatched"], json!(1), "the narration's code suggests one booking");
    let list = inbox_list_impl(&conn, tok.clone()).unwrap();
    let rows = list["rows"].as_array().unwrap();
    let matched = rows.iter().find(|x| x["txnId"] == json!("MOCK-1")).unwrap();
    assert_eq!(matched["status"], json!("matched"));
    assert_eq!(matched["matchedBookingId"], json!(bid));
    assert_eq!(matched["matchedBy"], json!("auto"));
    assert_eq!(matched["bookingCode"], json!(code));
    assert_eq!(matched["guestName"], json!("Ada Obi"));
    let unmatched = rows.iter().find(|x| x["txnId"] == json!("MOCK-2")).unwrap();
    assert_eq!(unmatched["status"], json!("new"));
    // Nothing has posted yet: the payments ledger is empty.
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM payments", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "a poll never posts");
    // The desk confirms: the credit posts as the folio's deposit, carrying
    // the bank's own timestamp.
    let posted = inbox_match_impl(&mut conn, tok.clone(), json!({ "id": matched["id"], "bookingId": bid })).unwrap();
    let pid = posted["paymentId"].as_str().unwrap().to_string();
    let (cat, method, kobo, paid_at, details): (String, String, i64, String, String) = conn
        .query_row("SELECT category, method, amount_kobo, paid_at, details FROM payments WHERE id = ?1", params![pid], 
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap();
    assert_eq!(cat, "deposit");
    assert_eq!(method, "transfer");
    assert_eq!(kobo, 500000);
    assert_eq!(paid_at, "2026-12-17T07:30:00Z");
    assert!(details.contains("MOCK-1"), "the posting names its source credit");
    // The audit trail carries both lines: the payment and the inbox action.
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM audit_log WHERE action IN ('payment.record','inbox.post')", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2);
    // And the inbox row is done: a second post refuses.
    assert!(inbox_match_impl(&mut conn, tok.clone(), json!({ "id": matched["id"], "bookingId": bid })).is_err(), "a credit posts once");
    // The replication outbox carries the row to the other copies.
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM sync_outbox WHERE entity = 'inbox_payments'", [], |r| r.get(0)).unwrap();
    assert!(n >= 2, "the insert and the posting both replicate");
}

#[test]
fn ignoring_is_a_manager_call_and_can_be_taken_back() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let tok = issue_session(&conn, "manager", 1).unwrap();
    let rec = issue_session(&conn, "reception", 1).unwrap();
    poll(&mut conn, &tok, "mock", json!([
        { "txnId": "MOCK-9", "amountKobo": 300000, "occurredAt": "2026-12-17T06:00:00Z", "narration": "unknown credit" }
    ]));
    let list = inbox_list_impl(&conn, tok.clone()).unwrap();
    let row = list["rows"].as_array().unwrap()[0]["id"].as_str().unwrap().to_string();
    // No reason, no ignore.
    assert!(inbox_ignore_impl(&mut conn, tok.clone(), json!({ "id": row, "reason": "" })).is_err());
    // A receptionist never judges a credit.
    assert!(inbox_ignore_impl(&mut conn, rec.clone(), json!({ "id": row, "reason": "not ours" })).is_err());
    inbox_ignore_impl(&mut conn, tok.clone(), json!({ "id": row, "reason": "not ours" })).unwrap();
    let st: String = conn.query_row("SELECT status FROM inbox_payments WHERE id = ?1", params![row], |r| r.get(0)).unwrap();
    assert_eq!(st, "ignored");
    // An ignored row refuses to post until it is restored.
    let (bid, _) = booking(&mut conn, &tok);
    assert!(inbox_match_impl(&mut conn, tok.clone(), json!({ "id": row, "bookingId": bid })).is_err());
    inbox_ignore_impl(&mut conn, tok.clone(), json!({ "id": row, "restore": true })).unwrap();
    let st: String = conn.query_row("SELECT status FROM inbox_payments WHERE id = ?1", params![row], |r| r.get(0)).unwrap();
    assert_eq!(st, "new");
    inbox_match_impl(&mut conn, tok.clone(), json!({ "id": row, "bookingId": bid })).unwrap();
    // A posted credit cannot be ignored; money already on a folio reverses
    // from the folio, not from the inbox.
    assert!(inbox_ignore_impl(&mut conn, tok.clone(), json!({ "id": row, "reason": "changed my mind" })).is_err());
}

#[test]
fn the_feed_config_has_two_doors_and_validates() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let tok = issue_session(&conn, "manager", 1).unwrap();
    let rec = issue_session(&conn, "reception", 1).unwrap();
    // The wizard's door: the Developer master password, no session yet.
    assert!(feed_config_save_impl(&mut conn, json!({
        "provider": "moniepoint", "mode": "polling", "credentials": { "apiKey": "" }
    }), String::new()).is_err(), "the wizard needs the master password");
    feed_config_save_impl(&mut conn, json!({
        "provider": "moniepoint", "mode": "polling",
        "credentials": { "apiKey": "mp-live-key-123456", "merchantReference": "MCHT-1" },
        "intervalMinutes": 3, "masterPassword": "devpass"
    }), String::new()).expect_err("the master password must actually verify");
    // Reception reads no credentials.
    assert!(feed_config_get_impl(&conn, rec.clone()).is_err());
    // A saved configuration round-trips; provider none forces manual mode.
    feed_config_save_impl(&mut conn, json!({
        "provider": "monnify", "mode": "webhook",
        "credentials": { "apiKey": "mn-key-12345678", "secret": "mn-secret-123456" },
        "intervalMinutes": 99
    }), tok.clone()).unwrap();
    let got = feed_config_get_impl(&conn, tok.clone()).unwrap();
    assert_eq!(got["config"]["provider"], json!("monnify"));
    assert_eq!(got["config"]["intervalMinutes"], json!(60), "the interval clamps to the sane range");
    feed_config_save_impl(&mut conn, json!({ "provider": "none" }), tok.clone()).unwrap();
    let got = feed_config_get_impl(&conn, tok.clone()).unwrap();
    assert_eq!(got["config"]["mode"], json!("manual"));
    // A service role works no inbox.
    let waiter = issue_session(&conn, "waiter", 1).unwrap();
    assert!(inbox_list_impl(&conn, waiter.clone()).is_err());
}
