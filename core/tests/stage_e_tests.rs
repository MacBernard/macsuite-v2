//! Correction list #4 stage E (Benedict, Dec 17 2026): item 10, discipline
//! and tracking, and item 11, the statistics module. The discipline register
//! records and resolves only under the manager and above; the tracking table
//! reads the real audit trail; the statistics module computes the house's
//! occupancy, room performance and division revenue from the records, in
//! integer kobo, never a fabricated figure.

use macsuite_core::db::lagos_today;
use macsuite_core::discipline::{discipline_add_impl, discipline_list_impl, discipline_resolve_impl, staff_activity_impl};
use macsuite_core::statistics::statistics_overview_impl;
use macsuite_core::billing::room_night_charge_kobo;
use macsuite_core::{issue_session, open_in_memory};
use serde_json::json;

fn db() -> rusqlite::Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &rusqlite::Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Manager One','manager','Manager','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Reception One','reception','Reception','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s4','Developer One','dev','Developer','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s5','Housekeeper One','housekeeping','Housekeeping','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s6','Accountant One','accountant','Accountant','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true,\"bar\":true,\"restaurant\":true,\"laundry\":true,\"smartDoors\":true}', 1, '2026-12-17T00:00:00Z', '2026-12-17T00:00:00Z', 'local')",
        [],
    ).unwrap();
}

fn seed_house(conn: &rusqlite::Connection) {
    conn.execute("INSERT INTO room_types (id, name, rate_kobo) VALUES ('rt1','Standard',100000)", []).unwrap();
    conn.execute("INSERT INTO rooms (id, number, type_id) VALUES ('r1','101','rt1')", []).unwrap();
    conn.execute("INSERT INTO guests (id, full_name, created_at) VALUES ('g1','Test Guest','2026-12-17T00:00:00Z')", []).unwrap();
    let today = macsuite_core::db::lagos_today();
    let tomorrow = (chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap()
        + chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    conn.execute(
        "INSERT INTO bookings (id, code, guest_id, source, status, check_in, check_out, nights, created_at) VALUES ('b1','BK-SE1','g1','walk_in','checked_in',?1,?2,2,'2026-12-17T00:00:00Z')",
        rusqlite::params![today, tomorrow],
    ).unwrap();
    conn.execute(
        "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo) VALUES ('br1','b1','r1',100000)",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO booking_nights (id, booking_id, room_id, date) VALUES ('bn1','b1','r1',?1)",
        rusqlite::params![today],
    ).unwrap();
    conn.execute(
        "INSERT INTO booking_nights (id, booking_id, room_id, date) VALUES ('bn2','b1','r1',?1)",
        rusqlite::params![tomorrow],
    ).unwrap();
    conn.execute(
        "INSERT INTO charges (id, booking_id, category, description, amount_kobo, recorded_by, created_at) VALUES ('c1','b1','restaurant','Dinner',5000,'reception','2026-12-18T12:00:00Z')",
        [],
    ).unwrap();
}

fn session(conn: &rusqlite::Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

#[test]
fn the_schema_carries_the_discipline_table() {
    let conn = db();
    let v: String = conn
        .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, "14");
}

#[test]
fn the_manager_records_discipline_and_the_desk_cannot() {
    let conn = db();
    seed(&conn);
    let manager = session(&conn, "manager");
    let res = discipline_add_impl(
        &conn,
        json!({"staffUsername": "reception", "kind": "query", "issuedOn": "2026-12-18", "description": "Late to the desk twice this week"}),
        manager,
    )
    .unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    assert_eq!(res["staffName"].as_str(), Some("Reception One"));
    assert_eq!(res["status"].as_str(), Some("open"));

    // The desk and the housekeeper may not record discipline.
    let reception = session(&conn, "reception");
    assert!(discipline_add_impl(
        &conn,
        json!({"staffUsername": "manager", "kind": "query", "issuedOn": "2026-12-18", "description": "no"}),
        reception,
    )
    .is_err());
    let housekeeping = session(&conn, "housekeeping");
    assert!(discipline_add_impl(
        &conn,
        json!({"staffUsername": "manager", "kind": "query", "issuedOn": "2026-12-18", "description": "no"}),
        housekeeping,
    )
    .is_err());

    // Validation: unknown staff, a bad kind, an empty description.
    let manager2 = session(&conn, "manager");
    assert!(discipline_add_impl(
        &conn,
        json!({"staffUsername": "ghost", "kind": "query", "issuedOn": "2026-12-18", "description": "x"}),
        manager2.clone(),
    )
    .is_err());
    assert!(discipline_add_impl(
        &conn,
        json!({"staffUsername": "reception", "kind": "dismissal", "issuedOn": "2026-12-18", "description": "x"}),
        manager2.clone(),
    )
    .is_err());
    assert!(discipline_add_impl(
        &conn,
        json!({"staffUsername": "reception", "kind": "query", "issuedOn": "2026-12-18", "description": "   "}),
        manager2,
    )
    .is_err());
}

#[test]
fn resolving_closes_a_record_once() {
    let conn = db();
    seed(&conn);
    let manager = session(&conn, "manager");
    let res = discipline_add_impl(
        &conn,
        json!({"staffUsername": "reception", "kind": "warning", "issuedOn": "2026-12-18", "description": "Rude to a guest"}),
        manager,
    )
    .unwrap();
    let id = res["id"].as_str().unwrap().to_string();

    let manager2 = session(&conn, "manager");
    let resolved = discipline_resolve_impl(&conn, json!({"id": id, "resolutionNote": "Warned formally"}), manager2.clone()).unwrap();
    assert_eq!(resolved["status"].as_str(), Some("resolved"));
    assert_eq!(resolved["resolvedOn"].as_str(), Some(macsuite_core::db::lagos_today().as_str()));

    // Resolving again, or a record that does not exist, refuses.
    assert!(discipline_resolve_impl(&conn, json!({"id": id}), manager2.clone()).is_err());
    assert!(discipline_resolve_impl(&conn, json!({"id": "nope"}), manager2).is_err());
}

#[test]
fn the_register_reads_for_management_only_and_the_trail_feeds_tracking() {
    let conn = db();
    seed(&conn);
    let manager = session(&conn, "manager");
    discipline_add_impl(
        &conn,
        json!({"staffUsername": "reception", "kind": "commendation", "issuedOn": "2026-12-18", "description": "Held the desk alone all weekend"}),
        manager.clone(),
    )
    .unwrap();

    // Management reads; the accountant does not.
    let list = discipline_list_impl(&conn, manager.clone()).unwrap();
    assert_eq!(list["rows"].as_array().unwrap().len(), 1);
    assert_eq!(list["openCount"].as_i64(), Some(1));
    let accountant = session(&conn, "accountant");
    assert!(discipline_list_impl(&conn, accountant.clone()).is_err());

    // The tracking summary counts the real audit entries and open records.
    let act = staff_activity_impl(&conn, json!({"days": 30}), manager).unwrap();
    let rows = act["staff"].as_array().unwrap();
    let reception_row = rows.iter().find(|r| r["username"].as_str() == Some("reception")).unwrap();
    assert_eq!(reception_row["openEntries"].as_i64(), Some(1));
    assert_eq!(reception_row["actions"].as_i64(), Some(0));
    let manager_row = rows.iter().find(|r| r["username"].as_str() == Some("manager")).unwrap();
    assert!(manager_row["actions"].as_i64().unwrap() >= 1, "the manager's discipline.add is in the audit trail");
    assert!(discipline_list_impl(&conn, accountant).is_err());
}

#[test]
fn statistics_compute_the_month_from_the_records() {
    let conn = db();
    seed(&conn);
    seed_house(&conn);
    let manager = session(&conn, "manager");
    let today = macsuite_core::db::lagos_today();
    let month = today[..7].to_string();
    let tomorrow = (chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap()
        + chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let nights_in_month: i64 = if tomorrow[..7] == month { 2 } else { 1 };
    let expected_room = nights_in_month * room_night_charge_kobo(100000, 0, false);

    let stats = statistics_overview_impl(&conn, json!({"month": month}), manager.clone()).unwrap();
    assert_eq!(stats["house"]["arrivals"].as_i64(), Some(1));
    assert_eq!(stats["house"]["departures"].as_i64(), Some(0));
    assert_eq!(stats["house"]["nightsSold"].as_i64(), Some(nights_in_month));
    assert_eq!(stats["house"]["uniqueGuests"].as_i64(), Some(1));
    assert_eq!(stats["house"]["totalRooms"].as_i64(), Some(1));
    assert_eq!(stats["revenueByDepartment"]["roomKobo"].as_i64(), Some(expected_room));
    assert_eq!(stats["revenueByDepartment"]["restaurantKobo"].as_i64(), Some(5000));
    assert_eq!(stats["revenueByDepartment"]["barKobo"].as_i64(), Some(0));
    let perf = stats["roomPerformance"].as_array().unwrap();
    assert_eq!(perf.len(), 1);
    assert_eq!(perf[0]["number"].as_str(), Some("101"));
    assert_eq!(perf[0]["nights"].as_i64(), Some(nights_in_month));
    assert_eq!(perf[0]["revenueKobo"].as_i64(), Some(expected_room));
    let days = stats["occupancy"]["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    let today_row = days.last().unwrap();
    assert_eq!(today_row["occupied"].as_i64(), Some(1));
    assert_eq!(today_row["totalRooms"].as_i64(), Some(1));
    assert_eq!(today_row["rateBp"].as_i64(), Some(10_000));

    // The desk cannot read the house's statistics; management and accounting can.
    let housekeeping = session(&conn, "housekeeping");
    assert!(statistics_overview_impl(&conn, json!({}), housekeeping).is_err());
    let accountant = session(&conn, "accountant");
    assert!(statistics_overview_impl(&conn, json!({}), accountant).is_ok());
}
