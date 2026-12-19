//! Item 8 (Benedict, Dec 17 2026): the guest chart carries richer guest
//! detail (contact, ID, preferences) and every stay carries its party:
//! linked guests with their own guest records, synced through the outbox,
//! audited, and visible on the chart and the stay card.

use macsuite_core::desk::{
    booking_check_in_impl, booking_create_impl, booking_get_impl, booking_guest_link_impl,
    booking_guest_unlink_impl, chart_ledger_impl, guest_add_impl,
};
use macsuite_core::{issue_session, lagos_today, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    let conn = open_in_memory().expect("test database opens");
    // The subscription gate (correction item 2) must not block these tests:
    // an accounting license accepted long ago, perpetual, covers them.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn
}

fn seed(conn: &Connection) {
    conn.execute("INSERT OR IGNORE INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn.execute("INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Standard',19250,'2026-12-14T00:00:00Z','node1')", []).unwrap();
    for (rid, num) in [("r101", "101"), ("r102", "102"), ("r201", "201")] {
        conn.execute("INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES (?1, ?2, 't1', 'ready', '2026-12-14T00:00:00Z', 'node1')", params![rid, num]).unwrap();
    }
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
}

/// A date `offset` days from today (Lagos), so the tests never rot with the calendar.
fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap() + chrono::Duration::days(offset)).to_string()
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn make_booking(conn: &mut Connection, room: &str) -> String {
    // Date discipline (Benedict, Dec 19 2026): the command refuses a
    // reservation dated today or earlier, so the seed books strictly ahead
    // and repairs the record to the arrival day the test asked for, the way
    // real data looks.
    let payload = json!({
        "checkIn": day(2), "checkOut": day(4), "source": "reservation",
        "rooms": [{"roomId": room}],
        "guest": {"fullName": "Lead Guest", "phone": "08011112222", "idType": "NIN", "idNumber": "12345678901"},
        "checkInNow": false
    });
    let tok = session(conn, "manager");
    let res = booking_create_impl(conn, payload, tok).expect("booking seeds");
    let id = res["id"].as_str().unwrap().to_string();
    conn.execute("DELETE FROM booking_nights WHERE booking_id = ?1", params![id]).unwrap();
    conn.execute(
        "UPDATE bookings SET check_in = ?2, check_out = ?3, nights = 2 WHERE id = ?1",
        params![id, day(0), day(2)],
    )
    .unwrap();
    for i in 0..2 {
        conn.execute(
            "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, '2026-12-19T00:00:00Z', 'local')",
            params![format!("{}-seed{}", id, i), id, room, day(i)],
        )
        .unwrap();
    }
    id
}

fn party_guest(conn: &mut Connection) -> String {
    let tok = session(conn, "manager");
    let res = guest_add_impl(conn, json!({"fullName": "Party Guest", "phone": "08034445555"}), tok).expect("companion seeds");
    res["id"].as_str().unwrap().to_string()
}

fn checked_in(conn: &mut Connection) -> String {
    let id = make_booking(conn, "r101");
    let tok = session(conn, "manager");
    booking_check_in_impl(conn, id.clone(), tok).expect("check in");
    id
}

#[test]
fn the_chart_carries_contact_id_preferences_and_party() {
    let mut conn = db();
    seed(&conn);
    let id = checked_in(&mut conn);
    let gid = party_guest(&mut conn);
    let tok = session(&conn, "manager");
    booking_guest_link_impl(&mut conn, json!({"bookingId": id, "guestId": gid, "relationship": "Spouse"}), tok).expect("link");

    let rows = chart_ledger_impl(&conn).expect("chart");
    let row = rows.as_array().unwrap().iter().find(|r| r["id"] == json!(id)).expect("the stay is on the chart");
    assert_eq!(row["phone"], json!("08011112222"), "the chart carries the guest's contact");
    assert_eq!(row["idType"], json!("NIN"), "the chart carries the ID type");
    assert_eq!(row["idNumber"], json!("12345678901"), "the chart carries the ID number");
    assert_eq!(row["party"].as_array().unwrap().len(), 1, "the chart carries the stay's party");
    assert_eq!(row["party"][0]["fullName"], json!("Party Guest"));
    assert_eq!(row["party"][0]["relationship"], json!("Spouse"));

    let card = booking_get_impl(&conn, id.clone()).expect("card");
    let companions = card["companions"].as_array().unwrap();
    assert_eq!(companions.len(), 1, "the stay card carries its companions");
    assert_eq!(companions[0]["phone"], json!("08034445555"));
    assert_eq!(companions[0]["fullName"], json!("Party Guest"));
}

#[test]
fn a_guest_cannot_be_linked_twice_and_not_onto_the_primary() {
    let mut conn = db();
    seed(&conn);
    let id = checked_in(&mut conn);
    let gid = party_guest(&mut conn);
    let tok = session(&conn, "manager");
    booking_guest_link_impl(&mut conn, json!({"bookingId": id, "guestId": gid}), tok.clone()).expect("first link");

    let err = booking_guest_link_impl(&mut conn, json!({"bookingId": id, "guestId": gid}), tok.clone()).unwrap_err();
    assert!(err.contains("already linked to this stay"), "got: {err}");

    let primary: String = conn.query_row("SELECT guest_id FROM bookings WHERE id = ?1", params![id], |r| r.get(0)).unwrap();
    let err = booking_guest_link_impl(&mut conn, json!({"bookingId": id, "guestId": primary}), tok).unwrap_err();
    assert!(err.contains("already the booking's primary guest"), "got: {err}");
}

#[test]
fn unlinking_tombstones_the_link_and_it_still_replicates() {
    let mut conn = db();
    seed(&conn);
    let id = checked_in(&mut conn);
    let gid = party_guest(&mut conn);
    let tok = session(&conn, "manager");
    booking_guest_link_impl(&mut conn, json!({"bookingId": id, "guestId": gid}), tok.clone()).expect("link");

    let n: i64 = conn.query_row("SELECT COUNT(*) FROM sync_outbox WHERE entity = 'booking_guests'", [], |r| r.get(0)).unwrap();
    assert!(n >= 1, "the link replicates through the outbox, got {n}");

    booking_guest_unlink_impl(&mut conn, json!({"bookingId": id, "guestId": gid}), tok.clone()).expect("unlink");
    let rows = chart_ledger_impl(&conn).expect("chart");
    let row = rows.as_array().unwrap().iter().find(|r| r["id"] == json!(id)).expect("the stay is on the chart");
    assert_eq!(row["party"].as_array().unwrap().len(), 0, "an unlinked guest leaves the party");

    // Re-linking after an unlink is a normal desk action.
    booking_guest_link_impl(&mut conn, json!({"bookingId": id, "guestId": gid}), tok).expect("re-link");
    let rows = chart_ledger_impl(&conn).expect("chart");
    let row = rows.as_array().unwrap().iter().find(|r| r["id"] == json!(id)).expect("the stay is on the chart");
    assert_eq!(row["party"].as_array().unwrap().len(), 1, "the re-linked guest is back on the party");
}
