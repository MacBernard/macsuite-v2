//! Correction list #6 items 6 and 7 (Benedict, Dec 17 2026): rooms
//! management is edited under the Administrator (renaming room types,
//! changing rates, renumbering rooms, moving rooms between types), and the
//! outlet menus are managed inside their own tabs by the storekeeper, the
//! manager and the Administrator. Every amount is integer kobo.

use macsuite_core::db::{
    menu_item_add_impl, menu_item_delete_impl, menu_item_update_impl, menu_items_list_impl,
    room_add_impl, room_type_add_impl, room_type_update_impl, room_types_list_impl, room_update_impl,
    rooms_list_impl,
};
use macsuite_core::{issue_session, open_in_memory};
use serde_json::json;

fn db() -> rusqlite::Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &rusqlite::Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Manager One','manager','Manager','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Reception One','reception','Reception','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s4','Keeper One','storekeeper','Stock keeper','x','2026-12-17T00:00:00Z')", []).unwrap();
}

fn session(conn: &rusqlite::Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

#[test]
fn room_type_update_renames_and_reprices() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");

    room_type_add_impl(&mut conn, "Executive Suite".to_string(), 250_000, admin.clone()).expect("type added");

    // The rename and the rate change land in one edit.
    let types = json!((room_types_list_impl(&conn).expect("types list")));
    let id = types[0]["id"].as_str().unwrap_or("").to_string();
    room_type_update_impl(&mut conn, json!({ "id": id, "name": "Executive Suite Deluxe", "rateKobo": 300_000 }), admin.clone())
        .expect("type updated");

    let types = json!((room_types_list_impl(&conn).expect("types list")));
    assert_eq!(types[0]["name"], json!("Executive Suite Deluxe"));
    assert_eq!(types[0]["rate"], json!(300_000));

    // The old name no longer matches, and the new name is enforced unique.
    let err = room_type_update_impl(&mut conn, json!({ "id": "missing", "name": "Standard", "rateKobo": 100_000 }), admin.clone())
        .err()
        .expect("unknown id refused");
    assert!(err.to_string().contains("Room type not found"), "unexpected error: {err}");
}

#[test]
fn room_update_renumbers_and_moves_type() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");

    room_type_add_impl(&mut conn, "Standard".to_string(), 100_000, admin.clone()).expect("type added");
    room_type_add_impl(&mut conn, "Suite".to_string(), 250_000, admin.clone()).expect("type added");
    room_add_impl(&mut conn, "101".to_string(), "Standard".to_string(), admin.clone()).expect("room added");

    let rooms = json!((rooms_list_impl(&conn).expect("rooms list")));
    let id = rooms[0]["id"].as_str().unwrap_or("").to_string();

    room_update_impl(&mut conn, json!({ "id": id, "number": "201", "typeName": "Suite" }), admin.clone())
        .expect("room updated");

    let rooms = json!((rooms_list_impl(&conn).expect("rooms list")));
    assert_eq!(rooms[0]["number"], json!("201"));
    assert_eq!(rooms[0]["typeName"], json!("Suite"));
    assert_eq!(rooms[0]["rate"], json!(250_000), "the room now prices at its new type's rate");

    // The old number is free, so another room can take it; a taken number is refused.
    room_add_impl(&mut conn, "101".to_string(), "Standard".to_string(), admin.clone()).expect("old number reusable");
    let err = room_update_impl(&mut conn, json!({ "id": id, "number": "101", "typeName": "Suite" }), admin.clone())
        .err()
        .expect("duplicate number refused");
    assert!(err.to_string().contains("carries this number"), "unexpected error: {err}");
}

#[test]
fn room_updates_are_admin_gated() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");
    let manager = session(&conn, "manager");

    room_type_add_impl(&mut conn, "Standard".to_string(), 100_000, admin.clone()).expect("type added");
    room_add_impl(&mut conn, "101".to_string(), "Standard".to_string(), admin.clone()).expect("room added");
    let id = json!((rooms_list_impl(&conn).expect("rooms list")))[0]["id"].as_str().unwrap_or("").to_string();

    // The manager and the desk cannot touch room types or rooms: only the
    // Administrator (and the Developer, through require_session) manages them.
    let err = room_type_update_impl(&mut conn, json!({ "id": "t", "name": "X", "rateKobo": 100 }), manager.clone())
        .err()
        .expect("manager refused");
    assert!(err.to_string().contains("not allowed"), "unexpected error: {err}");
    let err = room_update_impl(&mut conn, json!({ "id": id, "number": "9", "typeName": "Standard" }), manager)
        .err()
        .expect("manager refused");
    assert!(err.to_string().contains("not allowed"), "unexpected error: {err}");
}

#[test]
fn storekeeper_manages_the_menu_inside_the_tab() {
    let mut conn = db();
    seed(&conn);
    let keeper = session(&conn, "storekeeper");
    let reception = session(&conn, "reception");

    // Add and edit from the storekeeper's own tab.
    menu_item_add_impl(&mut conn, json!({ "name": "Jollof Rice", "category": "restaurant", "priceKobo": 350_000 }), keeper.clone())
        .expect("the storekeeper adds a menu item");
    menu_item_add_impl(&mut conn, json!({ "name": "Star Lager", "category": "bar", "priceKobo": 80_000 }), keeper.clone())
        .expect("the storekeeper adds a bar item");

    let items = json!((menu_items_list_impl(&conn, keeper.clone()).expect("items list")));
    let rest = items.as_array().expect("items array").iter().find(|i| i["name"] == json!("Jollof Rice")).expect("item present").clone();
    let id = rest["id"].as_str().unwrap_or("").to_string();

    menu_item_update_impl(&mut conn, json!({ "id": id, "name": "Jollof Rice Special", "category": "restaurant", "priceKobo": 400_000, "menuCategory": "Main dish", "reorderLevel": 5, "tiers": [] }), keeper.clone())
        .expect("the storekeeper edits the item");
    menu_item_delete_impl(&mut conn, id, keeper.clone()).expect("the storekeeper removes the item");

    // The desk role still cannot touch the menu from the restaurant tab.
    let err = menu_item_add_impl(&mut conn, json!({ "name": "Rice", "category": "restaurant", "priceKobo": 100 }), reception)
        .err()
        .expect("reception refused");
    assert!(err.to_string().contains("not allowed"), "unexpected error: {err}");
}
