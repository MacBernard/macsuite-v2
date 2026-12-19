//! Correction list #7 item 10 (Benedict, Dec 18 2026): the rack's orange
//! arrival marker. A reservation booked for a future day must reach the
//! rack grid as a reserved span carrying its own arrival date, so the date
//! strip can glow orange on the day the guest lands (his example: a
//! reservation for the 21st marks the 21st). The strip's marker reads the
//! same data the desk booked, never a second copy.

use macsuite_core::db::lagos_today;
use macsuite_core::desk::{booking_create_impl, rack_grid_impl};
use macsuite_core::{issue_session, open_in_memory};
use serde_json::json;

fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap()
        + chrono::Duration::days(offset))
        .to_string()
}

fn db() -> rusqlite::Connection {
    let c = open_in_memory().expect("test database opens");
    c.execute(
        "INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('rt1','Standard',20000,'2026-12-18T00:00:00Z','n1')",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO rooms (id, number, type_id, updated_at, origin_node) VALUES ('r101','101','rt1','2026-12-18T00:00:00Z','n1')",
        [],
    )
    .unwrap();
    // The booking gate (correction item 2) refuses bookings without an
    // active license; the test hotel carries one so the rack path runs.
    c.execute(
        "INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'admin', '2000-01-01T00:00:00Z', 1)",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    c
}

#[test]
fn a_future_reservation_reaches_the_rack_as_a_reserved_span_on_its_arrival_date() {
    let mut conn = db();
    let token = issue_session(&conn, "admin", 1).expect("session issues");

    // The desk books a reservation three days out (Benedict's example: on
    // the 18th for a stay starting the 21st).
    let b = booking_create_impl(
        &mut conn,
        json!({
            "checkIn": day(3), "checkOut": day(4), "source": "reservation",
            "rooms": [{"roomId": "r101"}],
            "guest": {"fullName": "Rack Arrival", "phone": "08011112233"},
            "checkInNow": false
        }),
        token,
    )
    .expect("future reservation books");
    let id = b["id"].as_str().unwrap().to_string();

    let grid = rack_grid_impl(&conn, lagos_today(), 14).expect("rack grid loads");
    assert!(
        grid["dates"].as_array().unwrap().iter().any(|d| d == &json!(day(3))),
        "the window the rack shows must contain the arrival date"
    );
    let row = grid["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["roomId"] == json!("r101"))
        .expect("the booked room appears on the rack");
    let span = row["spans"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["bookingId"] == json!(id))
        .expect("the future reservation appears on its room's row");
    assert_eq!(span["status"], json!("reserved"), "a future stay reads reserved, the status the arrival marker keys on");
    assert_eq!(span["checkIn"], json!(day(3)), "the span carries the booked arrival date, so the strip marks the right day");
    assert_eq!(span["checkOut"], json!(day(4)));
}
