//! Per-room discounts (Benedict, Dec 19 2026): each room line carries its own
//! discount per night. The bill prices every line on its own discount, a
//! corporate rate seeds every line the way the folio always did, a line's
//! discount must stay below its room's rate, a room change carries the line's
//! discount (and refuses one that would not fit), the desk can edit one
//! line's discount on a live booking, and the in-place upgrade copies every
//! existing line's booking-level discount onto the line so no bill moves.

use macsuite_core::db::lagos_today;
use macsuite_core::desk::{booking_change_room_impl, booking_create_impl, booking_get_impl, booking_line_discount_impl};
use macsuite_core::{issue_session, open_in_memory};
use serde_json::{json, Value};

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
    for (id, name, rate) in [("t1", "Deluxe", 4_500_000i64), ("t2", "Standard", 3_300_000i64), ("t3", "Suite", 6_000_000i64), ("t4", "Budget", 200_000i64)] {
        conn.execute(
            "INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, '2026-12-19T00:00:00Z', 'local')",
            rusqlite::params![id, name, rate],
        )
        .unwrap();
    }
    for (id, number, ty) in [("r1", "101", "t1"), ("r2", "102", "t2"), ("r3", "201", "t3"), ("r4", "202", "t4")] {
        conn.execute(
            "INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES (?1, ?2, ?3, 'ready', '2026-12-19T00:00:00Z', 'local')",
            rusqlite::params![id, number, ty],
        )
        .unwrap();
    }
}

fn dated(days_ahead: i64) -> String {
    let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
    (today + chrono::Duration::days(days_ahead)).to_string()
}

fn create_two_discounted(conn: &mut rusqlite::Connection, token: &str) -> String {
    let res = booking_create_impl(
        conn,
        json!({
            "source": "walk_in",
            "checkIn": dated(2),
            "checkOut": dated(4),
            "rooms": [ { "roomId": "r1", "discountKobo": 500_000 }, { "roomId": "r2", "discountKobo": 300_000 } ],
            "guest": { "fullName": "Grace Test", "phone": "08033330001", "address": "Gombe" },
            "adults": 1
        }),
        token.to_string(),
    )
    .unwrap();
    res["id"].as_str().unwrap().to_string()
}

fn line_for<'a>(detail: &'a Value, room: &str) -> &'a Value {
    detail["bill"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["room"] == json!(room))
        .unwrap()
}

#[test]
fn each_room_line_prices_on_its_own_discount() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let id = create_two_discounted(&mut conn, &t);
    let detail = booking_get_impl(&conn, id).unwrap();
    let lines = detail["bill"]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    let l1 = line_for(&detail, "101");
    let l2 = line_for(&detail, "102");
    assert_eq!(l1["discountPerNight"], json!(500_000));
    assert_eq!(l1["lineTotal"], json!(8_000_000));
    assert_eq!(l2["discountPerNight"], json!(300_000));
    assert_eq!(l2["lineTotal"], json!(6_000_000));
    assert_eq!(detail["bill"]["trc"], json!(14_000_000));
}

#[test]
fn a_discount_may_not_reach_its_rooms_rate() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let err = booking_create_impl(
        &mut conn,
        json!({
            "source": "walk_in",
            "checkIn": dated(2),
            "checkOut": dated(3),
            "rooms": [ { "roomId": "r1", "discountKobo": 4_500_000 } ],
            "guest": { "fullName": "Grace Test", "phone": "08033330002" }
        }),
        t,
    )
    .unwrap_err();
    assert!(err.contains("cannot be equal to or above"), "unexpected error: {err}");
}

#[test]
fn a_corporate_rate_seeds_every_line() {
    let mut conn = db();
    seed(&conn);
    conn.execute(
        "INSERT INTO orgs (id, name, discount_bps, updated_at, origin_node) VALUES ('o1','Gombe Energy',1000,'2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    let t = issue_session(&conn, "admin", 1).unwrap();
    let res = booking_create_impl(
        &mut conn,
        json!({
            "source": "walk_in",
            "checkIn": dated(2),
            "checkOut": dated(4),
            "rooms": [ { "roomId": "r1" }, { "roomId": "r2" } ],
            "guest": { "fullName": "Corp Guest", "phone": "08033330003" },
            "organisationId": "o1"
        }),
        t,
    )
    .unwrap();
    let id = res["id"].as_str().unwrap().to_string();
    let detail = booking_get_impl(&conn, id).unwrap();
    assert_eq!(line_for(&detail, "101")["discountPerNight"], json!(390_000));
    assert_eq!(line_for(&detail, "102")["discountPerNight"], json!(390_000));
    assert_eq!(detail["bill"]["trc"], json!(14_040_000));
    assert_eq!(detail["bill"]["discountPerNight"], json!(390_000));
}

#[test]
fn a_room_change_carries_the_lines_discount() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let id = create_two_discounted(&mut conn, &t);
    let detail = booking_get_impl(&conn, id.clone()).unwrap();
    let rooms = detail["rooms"].as_array().unwrap();
    let br101 = rooms.iter().find(|r| r["room"] == json!("101")).unwrap()["bookingRoomId"].as_str().unwrap().to_string();
    let br102 = rooms.iter().find(|r| r["room"] == json!("102")).unwrap()["bookingRoomId"].as_str().unwrap().to_string();
    booking_change_room_impl(&mut conn, id.clone(), br101.clone(), "r3".to_string(), t.clone()).unwrap();
    let after = booking_get_impl(&conn, id.clone()).unwrap();
    let moved = line_for(&after, "201");
    assert_eq!(moved["discountPerNight"], json!(500_000));
    assert_eq!(moved["lineTotal"], json!(11_000_000));
    let err = booking_change_room_impl(&mut conn, id.clone(), br102, "r4".to_string(), t.clone()).unwrap_err();
    assert!(err.contains("cannot follow"), "unexpected error: {err}");
}

#[test]
fn the_desk_can_edit_one_lines_discount() {
    let mut conn = db();
    seed(&conn);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let id = create_two_discounted(&mut conn, &t);
    let detail = booking_get_impl(&conn, id.clone()).unwrap();
    let br101 = detail["rooms"].as_array().unwrap().iter().find(|r| r["room"] == json!("101")).unwrap()["bookingRoomId"].as_str().unwrap().to_string();
    booking_line_discount_impl(&mut conn, json!({ "id": id, "bookingRoomId": br101, "discountKobo": 1_000_000 }), t.clone()).unwrap();
    let after = booking_get_impl(&conn, id.clone()).unwrap();
    assert_eq!(line_for(&after, "101")["discountPerNight"], json!(1_000_000));
    assert_eq!(line_for(&after, "101")["lineTotal"], json!(7_000_000));
    assert_eq!(line_for(&after, "102")["discountPerNight"], json!(300_000));
    let err = booking_line_discount_impl(&mut conn, json!({ "id": id, "bookingRoomId": br101, "discountKobo": 4_500_000 }), t).unwrap_err();
    assert!(err.contains("cannot be equal to or above"), "unexpected error: {err}");
}

#[test]
fn the_upgrade_backfills_lines_from_the_booking() {
    let conn = db();
    seed(&conn);
    conn.execute(
        "INSERT INTO guests (id, full_name, created_at, updated_at, origin_node) VALUES ('g1','Old Guest','2026-12-19T00:00:00Z','2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO bookings (id, code, guest_id, status, check_in, check_out, nights, discount_per_night_kobo, created_at, updated_at, origin_node) VALUES ('b1','MS-T-10001','g1','checked_in','2026-12-18','2026-12-20',2,650000,'2026-12-19T00:00:00Z','2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo, updated_at, origin_node) VALUES ('br1','b1','r1',4500000,'2026-12-19T00:00:00Z','local')",
        [],
    )
    .unwrap();
    // The same statement the migration runs, on the old shape's rows.
    conn.execute(
        "UPDATE booking_rooms SET discount_per_night_kobo = COALESCE((SELECT b.discount_per_night_kobo FROM bookings b WHERE b.id = booking_rooms.booking_id), 0)",
        [],
    )
    .unwrap();
    let got: i64 = conn
        .query_row("SELECT discount_per_night_kobo FROM booking_rooms WHERE id = 'br1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(got, 650_000);
}
