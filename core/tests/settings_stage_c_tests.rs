//! Correction list #6 item 5 (Benedict, Dec 17 2026): Settings after
//! onboarding. The header's Settings screen keeps the wizard's configuration
//! controllable: branding for the manager and above, the module switches for
//! the Administrator (the Developer passes every gate), and nothing for the
//! desk, whose Settings shows only their own profile.

use macsuite_core::db::{profile_get_impl, settings_update_impl};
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
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true,\"bar\":true,\"restaurant\":true,\"laundry\":true,\"smartDoors\":true}', 1, '2026-12-17T00:00:00Z', '2026-12-17T00:00:00Z', 'local')",
        [],
    )
    .unwrap();
}

fn session(conn: &rusqlite::Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

#[test]
fn the_administrator_keeps_the_modules_and_branding_live() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");
    let res = settings_update_impl(
        &mut conn,
        json!({"features": {"accommodation": true, "bar": false, "restaurant": true, "laundry": true, "smartDoors": false}}),
        admin.clone(),
    )
    .unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let p = profile_get_impl(&conn).unwrap();
    assert_eq!(p["features"]["bar"].as_bool(), Some(false));
    assert_eq!(p["features"]["restaurant"].as_bool(), Some(true));
    let res = settings_update_impl(
        &mut conn,
        json!({"paletteBrand": "#123456", "paletteAccent": "#ABCDEF"}),
        admin,
    )
    .unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let p = profile_get_impl(&conn).unwrap();
    assert_eq!(p["paletteBrand"].as_str(), Some("#123456"));
    assert_eq!(p["paletteAccent"].as_str(), Some("#ABCDEF"));
}

#[test]
fn the_developer_passes_every_gate() {
    let mut conn = db();
    seed(&conn);
    let dev = session(&conn, "dev");
    let res = settings_update_impl(&mut conn, json!({"features": {"laundry": false}}), dev).unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let p = profile_get_impl(&conn).unwrap();
    assert_eq!(p["features"]["laundry"].as_bool(), Some(false));
}

#[test]
fn the_manager_sets_branding_but_not_the_modules() {
    let mut conn = db();
    seed(&conn);
    let manager = session(&conn, "manager");
    let res = settings_update_impl(
        &mut conn,
        json!({"paletteBrand": "#224488", "paletteAccent": "#C0C0C0"}),
        manager.clone(),
    )
    .unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let p = profile_get_impl(&conn).unwrap();
    assert_eq!(p["paletteBrand"].as_str(), Some("#224488"));
    let err = settings_update_impl(&mut conn, json!({"features": {"bar": false}}), manager).unwrap_err();
    assert!(err.contains("not allowed"), "manager refused the module switches, got: {}", err);
    // the refused write changed nothing
    let p = profile_get_impl(&conn).unwrap();
    assert_eq!(p["features"]["bar"].as_bool(), Some(true));
}

#[test]
fn the_desk_cannot_change_settings() {
    let mut conn = db();
    seed(&conn);
    let reception = session(&conn, "reception");
    let err = settings_update_impl(&mut conn, json!({"paletteBrand": "#123456"}), reception).unwrap_err();
    assert!(err.contains("not allowed"), "reception refused, got: {}", err);
}

#[test]
fn bad_colours_are_refused_and_empty_payloads_do_nothing() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");
    let err = settings_update_impl(&mut conn, json!({"paletteBrand": "green"}), admin.clone()).unwrap_err();
    assert!(err.contains("not a colour"), "bad colour refused, got: {}", err);
    let err = settings_update_impl(&mut conn, json!({}), admin).unwrap_err();
    assert!(err.contains("Nothing to update"), "empty payload refused, got: {}", err);
}
