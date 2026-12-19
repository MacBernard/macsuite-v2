//! Correction list #5 item 3 (Benedict, Dec 17 2026 ~11:47 AM WAT): every
//! reservation carries a comprehensive status history — booked, checked in,
//! cancelled, no-show, checked out — and the booking record reads it back,
//! newest first. A no-show frees the nights exactly like a cancellation.
//! Run against a real SQLite database (in memory, full schema).

use macsuite_core::desk::{booking_cancel_impl, booking_check_in_impl, booking_check_out_impl, booking_create_impl, booking_get_impl, booking_no_show_impl};
use macsuite_core::{issue_session, lagos_today, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    let conn = open_in_memory().expect("test database opens");
    // The booking gate (correction item 7) must not block these tests:
    // a license accepted long ago, perpetual.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Standard',19250,'2026-12-14T00:00:00Z','node1')", []).unwrap();
    for (rid, num) in [("r101", "101"), ("r102", "102")] {
        conn.execute("INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES (?1, ?2, 't1', 'ready', '2026-12-14T00:00:00Z', 'node1')", params![rid, num]).unwrap();
    }
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
}

/// A date `offset` days from today (Lagos), so the tests never rot with the calendar.
fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap() + chrono::Duration::days(offset)).to_string()
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn make_booking(conn: &mut Connection, room: &str, check_in: &str, check_out: &str, check_in_now: bool) -> String {
    let payload = json!({
        "checkIn": check_in, "checkOut": check_out, "source": "reservation",
        "rooms": [{"roomId": room}],
        "guest": {"fullName": "Test Guest", "phone": "08000000001"},
        "checkInNow": check_in_now
    });
    let tok = session(conn, "manager");
    let res = booking_create_impl(conn, payload, tok).expect("booking seeds");
    res["id"].as_str().unwrap().to_string()
}

/// Simulate real data from before the date discipline (Benedict, Dec 19
/// 2026): a reservation whose arrival day has come or passed. Only tests
/// touch this path; the desk cannot create such a record any more.
fn backdate(conn: &Connection, booking_id: &str, to: &str) {
    conn.execute("UPDATE bookings SET check_in = ?2 WHERE id = ?1", params![booking_id, to]).unwrap();
}

fn history(conn: &Connection, booking_id: &str) -> Vec<(String, String)> {
    let mut stmt = conn
        .prepare("SELECT status, recorded_by FROM booking_status_history WHERE booking_id = ?1 ORDER BY created_at DESC, id DESC")
        .unwrap();
    stmt.query_map(params![booking_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .map(|(a, b)| (a, b))
        .collect()
}

fn live_nights(conn: &Connection, booking_id: &str) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM booking_nights WHERE booking_id = ?1 AND deleted_at IS NULL", params![booking_id], |r| r.get(0)).unwrap()
}

#[test]
fn booked_then_checked_in_then_out_records_each_step() {
    let mut conn = db();
    seed(&conn);
    // A late arrival (date discipline, Benedict Dec 19 2026): the stay was
    // reserved ahead, the record carries an arrival that has passed, and
    // the check-in stamps today; checking out today closes a day-use stay,
    // which the zero-night allowance permits.
    let id = make_booking(&mut conn, "r101", &day(1), &day(3), false);
    backdate(&conn, &id, &day(-1));
    // Booked opens the history, recorded by the desk that took it.
    let h = history(&conn, &id);
    assert_eq!(h.len(), 1, "a fresh booking opens with one history entry: {:?}", h);
    assert_eq!(h[0].0, "reserved");
    assert_eq!(h[0].1, "manager");

    let tok = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), tok.clone()).expect("check-in passes the guards");
    let h = history(&conn, &id);
    assert_eq!(h.len(), 2, "check-in appends the second entry: {:?}", h);
    assert_eq!(h[0].0, "checked_in", "the newest entry reads first");

    booking_check_out_impl(&mut conn, id.clone(), tok).expect("check-out closes the stay");
    let h = history(&conn, &id);
    assert_eq!(h.len(), 3, "check-out appends the third entry: {:?}", h);
    assert_eq!(h[0].0, "checked_out");

    // The booking record reads the same list, newest first.
    let detail = booking_get_impl(&conn, id.clone()).expect("detail reads");
    let read_back: Vec<String> = detail["history"].as_array().unwrap().iter()
        .map(|e| e["status"].as_str().unwrap().to_string()).collect();
    assert_eq!(read_back, vec!["checked_out", "checked_in", "reserved"]);
}

#[test]
fn no_show_frees_the_nights_and_refuses_wrong_states() {
    let mut conn = db();
    seed(&conn);
    // A stay that starts tomorrow cannot be a no-show yet.
    let early = make_booking(&mut conn, "r102", &day(1), &day(3), false);
    let tok = session(&conn, "reception");
    let err = booking_no_show_impl(&mut conn, early.clone(), tok.clone()).unwrap_err();
    assert!(err.contains("has not started"), "too-early no-show refused: {}", err);
    assert_eq!(history(&conn, &early).len(), 1, "a refused no-show records nothing");

    // A stay whose arrival day has come (the record was reserved ahead and
    // the day arrived) can be marked: the guest did not turn up.
    let id = make_booking(&mut conn, "r101", &day(2), &day(4), false);
    backdate(&conn, &id, &day(0));
    booking_no_show_impl(&mut conn, id.clone(), tok.clone()).expect("no-show marks");
    let b = booking_get_impl(&conn, id.clone()).expect("detail reads");
    assert_eq!(b["status"].as_str().unwrap(), "no_show");
    assert_eq!(live_nights(&conn, &id), 0, "the no-show frees the nights like a cancellation");
    let freed: i64 = conn.query_row("SELECT COUNT(*) FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0)).unwrap();
    assert_eq!(freed, 0, "the no-show frees the rooms like a cancellation");
    let h = history(&conn, &id);
    assert_eq!(h[0].0, "no_show", "the no-show lands in the history");

    // A no-show cannot be marked twice, and the stay cannot check in after.
    let err = booking_no_show_impl(&mut conn, id.clone(), tok.clone()).unwrap_err();
    assert!(err.contains("Only a reserved booking"), "double no-show refused: {}", err);
    let err = booking_check_in_impl(&mut conn, id.clone(), tok).unwrap_err();
    assert!(err.contains("Only a reserved booking"), "check-in after no-show refused: {}", err);
}

#[test]
fn cancellation_and_walkin_record_their_entries() {
    let mut conn = db();
    seed(&conn);
    // A cancelled reservation closes its history with the cancellation.
    let id = make_booking(&mut conn, "r102", &day(2), &day(4), false);
    let tok = session(&conn, "manager");
    booking_cancel_impl(&mut conn, id.clone(), tok.clone()).expect("cancels");
    let h = history(&conn, &id);
    assert_eq!(h.len(), 2, "cancel appends the second entry: {:?}", h);
    assert_eq!(h[0].0, "cancelled");

    // A walk-in that checks in on save opens its history at the check-in.
    let walkin = make_booking(&mut conn, "r102", &day(0), &day(2), true);
    let h = history(&conn, &walkin);
    assert_eq!(h.len(), 1, "a walk-in records its check-in as the first entry: {:?}", h);
    assert_eq!(h[0].0, "checked_in");
    // And a cancelled walk-in is refused, as it always was.
    let err = booking_cancel_impl(&mut conn, walkin, tok).unwrap_err();
    assert!(err.contains("already checked in"), "cancel of an in-house guest refused: {}", err);
}
