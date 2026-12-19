//! Review item 3 (Benedict, Dec 19 2026): the license expiry reminder.
//! The earliest dated expiry on an active license is what every seat is
//! reminded about; perpetual licenses (empty expiry) never trigger it,
//! superseded (inactive) rows never count, and any signed-in role may read
//! it, reception included. The expiry day itself still counts as licensed,
//! matching license_covers_module (expires >= today).

use macsuite_core::db::{lagos_today, license_expiry_check_impl};
use macsuite_core::{issue_session, open_in_memory};
use serde_json::json;

fn db() -> rusqlite::Connection {
    open_in_memory().expect("test database opens")
}

fn seed_staff(conn: &rusqlite::Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-19T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-19T00:00:00Z')", []).unwrap();
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true,\"restaurant\":true,\"bar\":true,\"laundry\":true,\"smartDoors\":true}', 1, '2026-12-19T00:00:00Z', '2026-12-19T00:00:00Z', 'local')",
        [],
    )
    .unwrap();
}

fn license(conn: &rusqlite::Connection, id: &str, modules: &str, expires_at: &str, active: i64) {
    conn.execute(
        "INSERT INTO licenses (id, code, modules, expires_at, active, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, '2026-12-19T00:00:00Z', 'local')",
        rusqlite::params![id, format!("lic-{id}"), modules, expires_at, active],
    )
    .unwrap();
}

fn dated(days_ahead: i64) -> String {
    let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
    (today + chrono::Duration::days(days_ahead)).to_string()
}

#[test]
fn perpetual_licenses_never_trigger_the_reminder() {
    let conn = db();
    seed_staff(&conn);
    license(&conn, "a", "accommodation", "", 1);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let res = license_expiry_check_impl(&conn, t).unwrap();
    assert_eq!(res["daysLeft"], json!(null));
    assert_eq!(res["expiresAt"], json!(""));
}

#[test]
fn the_earliest_dated_expiry_wins() {
    let conn = db();
    seed_staff(&conn);
    license(&conn, "a", "accommodation", "", 1);
    license(&conn, "b", "restaurant, bar", &dated(45), 1);
    license(&conn, "c", "laundry", &dated(20), 1);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let res = license_expiry_check_impl(&conn, t).unwrap();
    assert_eq!(res["daysLeft"].as_i64(), Some(20));
    assert_eq!(res["expiresAt"].as_str(), Some(dated(20).as_str()));
    assert_eq!(res["modules"].as_str(), Some("laundry"));
}

#[test]
fn superseded_rows_never_count() {
    let conn = db();
    seed_staff(&conn);
    license(&conn, "old", "accommodation", &dated(3), 0);
    license(&conn, "new", "accommodation", &dated(40), 1);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let res = license_expiry_check_impl(&conn, t).unwrap();
    assert_eq!(res["daysLeft"].as_i64(), Some(40));
}

#[test]
fn every_signed_in_role_may_read_it() {
    let conn = db();
    seed_staff(&conn);
    license(&conn, "a", "restaurant", &dated(12), 1);
    let t = issue_session(&conn, "reception", 1).unwrap();
    let res = license_expiry_check_impl(&conn, t).unwrap();
    assert_eq!(res["daysLeft"].as_i64(), Some(12));
}

#[test]
fn a_bogus_expiry_string_is_skipped() {
    let conn = db();
    seed_staff(&conn);
    license(&conn, "bad", "bar", "not-a-date", 1);
    license(&conn, "good", "bar", &dated(9), 1);
    let t = issue_session(&conn, "admin", 1).unwrap();
    let res = license_expiry_check_impl(&conn, t).unwrap();
    assert_eq!(res["daysLeft"].as_i64(), Some(9));
}
