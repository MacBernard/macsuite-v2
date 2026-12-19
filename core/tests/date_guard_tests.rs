//! Date discipline (Benedict, Dec 19 2026): a check-in is dated today,
//! strictly; a reservation sits strictly ahead of today. A reservation
//! cannot be created for today or a day that has passed, a check-in cannot
//! be dated any day but today, a late arrival is checked in as of today
//! with the passed nights leaving the calendar, and a rack drag may still
//! pull a reservation onto today (the rack selection is fine).

use macsuite_core::db::lagos_today;
use macsuite_core::desk::{booking_check_in_impl, booking_create_impl, booking_get_impl, booking_move_impl};
use macsuite_core::{issue_session, open_in_memory};
use serde_json::json;

fn db() -> rusqlite::Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &rusqlite::Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-19T00:00:00Z')", []).unwrap();
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true}', 1, '2026-12-19T00:00:00Z', '2026-12-19T00:00:00Z', 'local')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO licenses (id, code, modules, expires_at, active, updated_at, origin_node) VALUES ('lic1','lic-accom','accommodation','',1,'2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Deluxe',4500000,'2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    for (id, number) in [("r1", "101"), ("r2", "102")] {
        conn.execute(
            "INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES (?1, ?2, 't1', 'ready', '2026-12-19T00:00:00Z', 'local')",
            rusqlite::params![id, number],
        )
        .unwrap();
    }
}

fn dated(offset: i64) -> String {
    let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
    (today + chrono::Duration::days(offset)).to_string()
}

fn create(conn: &mut rusqlite::Connection, token: &str, check_in: &str, check_out: &str, check_in_now: bool) -> Result<String, String> {
    let res = booking_create_impl(
        conn,
        json!({
            "source": "walk_in",
            "checkIn": check_in,
            "checkOut": check_out,
            "checkInNow": check_in_now,
            "rooms": [ { "roomId": "r1" } ],
            "guest": { "fullName": "Grace Test", "phone": "08033330001" }
        }),
        token.to_string(),
    )?;
    Ok(res["id"].as_str().unwrap().to_string())
}

#[test]
fn a_reservation_must_sit_ahead_of_today() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let err = create(&mut conn, &t, &dated(0), &dated(2), false).unwrap_err();
    assert!(err.contains("ahead of today"), "unexpected error: {err}");
    let err = create(&mut conn, &t, &dated(-1), &dated(1), false).unwrap_err();
    assert!(err.contains("ahead of today"), "unexpected error: {err}");
}

#[test]
fn a_checkin_is_dated_today() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let err = create(&mut conn, &t, &dated(-1), &dated(1), true).unwrap_err();
    assert!(err.contains("must be dated today"), "unexpected error: {err}");
    let err = create(&mut conn, &t, &dated(1), &dated(3), true).unwrap_err();
    assert!(err.contains("must be dated today"), "unexpected error: {err}");
}

#[test]
fn a_walkin_checks_in_on_today() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let id = create(&mut conn, &t, &dated(0), &dated(2), true).unwrap();
    let detail = booking_get_impl(&conn, id).unwrap();
    assert_eq!(detail["status"], json!("checked_in"));
    assert_eq!(detail["checkIn"], json!(dated(0)));
}

#[test]
fn a_late_arrival_is_checked_in_as_of_today() {
    let mut conn = db();
    seed(&conn);
    conn.execute(
        "INSERT INTO guests (id, full_name, created_at, updated_at, origin_node) VALUES ('g1','Old Guest','2026-12-19T00:00:00Z','2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO bookings (id, code, guest_id, status, check_in, check_out, nights, created_at, updated_at, origin_node) VALUES ('b1','MS-T-10001','g1','reserved',?1,?2,4,'2026-12-19T00:00:00Z','2026-12-19T00:00:00Z','local')",
        rusqlite::params![dated(-2), dated(2)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo, updated_at, origin_node) VALUES ('br1','b1','r1',4500000,'2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    for i in -2..2 {
        conn.execute(
            "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1,'b1','r1',?2,'2026-12-19T00:00:00Z','local')",
            rusqlite::params![format!("n{}", i), dated(i)],
        )
        .unwrap();
    }
    let t = issue_session(&conn, "admin", 1).unwrap();
    booking_check_in_impl(&mut conn, "b1".to_string(), t).unwrap();
    let detail = booking_get_impl(&conn, "b1".to_string()).unwrap();
    assert_eq!(detail["status"], json!("checked_in"));
    assert_eq!(detail["checkIn"], json!(dated(0)));
    assert_eq!(detail["nights"], json!(2));
    // The bill prices the stay from today: two nights at the line's rate.
    assert_eq!(detail["bill"]["lines"][0]["lineTotal"], json!(9_000_000));
    // No live night may sit before today.
    let past: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM booking_nights WHERE booking_id = 'b1' AND deleted_at IS NULL AND date < ?1",
            rusqlite::params![dated(0)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(past, 0);
}

#[test]
fn a_rack_move_may_pull_a_reservation_onto_today() {
    // The rack selection is fine (Benedict, Dec 19 2026): a drag may pull a
    // reservation's arrival onto today; the guest card is where backdating
    // is barred.
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let id = create(&mut conn, &t, &dated(2), &dated(4), false).unwrap();
    booking_move_impl(&mut conn, id.clone(), dated(0), None, None, t).expect("rack move lands on today");
    let detail = booking_get_impl(&conn, id).unwrap();
    assert_eq!(detail["checkIn"], json!(dated(0)));
}
