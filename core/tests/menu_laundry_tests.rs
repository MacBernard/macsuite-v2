//! Correction items 4 and 5 (Benedict, Dec 16 2026): the restaurant and bar
//! menu and the laundry services with their prices are managed by the
//! Administrator, the Manager and the Developer; the desk roles (Reception,
//! Accountant) cannot touch them. Every amount is integer kobo.

use macsuite_core::db::{
    laundry_service_add_impl, laundry_service_delete_impl, laundry_service_update_impl,
    laundry_services_list_impl, menu_item_add_impl, menu_item_delete_impl, menu_item_update_impl,
    menu_items_list_impl,
};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Accountant One','accountant','Accountant','x','2026-12-14T00:00:00Z')", []).unwrap();
}

/// A real backend-issued session for a seeded staff account.
fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

#[test]
fn manager_and_above_manage_the_menu() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");

    // Add: the manager (not just the Administrator) can add a menu item.
    let saved = menu_item_add_impl(
        &mut conn,
        json!({ "name": "Jollof Rice", "category": "restaurant", "priceKobo": 350_000 }),
        tok.clone(),
    )
    .expect("the manager adds a menu item");

    // Re-adding the same name in the same category reprices instead of duplicating.
    menu_item_add_impl(
        &mut conn,
        json!({ "name": "Jollof Rice", "category": "restaurant", "priceKobo": 375_000 }),
        tok.clone(),
    )
    .expect("the upsert reprices");
    let list = menu_items_list_impl(&conn).expect("menu lists");
    assert_eq!(list.as_array().unwrap().len(), 1, "the upsert must not duplicate the item");
    assert_eq!(list[0]["priceKobo"], 375_000);

    // Edit by id: rename and reprice through the update command.
    menu_item_update_impl(
        &mut conn,
        json!({ "id": saved["id"], "name": "Jollof Rice Special", "category": "restaurant", "priceKobo": 400_000 }),
        tok.clone(),
    )
    .expect("the manager edits the item");
    let list = menu_items_list_impl(&conn).expect("menu lists");
    assert_eq!(list[0]["name"], "Jollof Rice Special");
    assert_eq!(list[0]["priceKobo"], 400_000);

    // Remove.
    menu_item_delete_impl(&mut conn, saved["id"].as_str().unwrap().to_string(), tok)
        .expect("the manager removes the item");
    assert_eq!(menu_items_list_impl(&conn).unwrap().as_array().unwrap().len(), 0);
}

#[test]
fn desk_roles_cannot_touch_menu_or_laundry_prices() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "reception");

    let err = menu_item_add_impl(
        &mut conn,
        json!({ "name": "Chapman", "category": "bar", "priceKobo": 150_000 }),
        tok.clone(),
    )
    .unwrap_err();
    assert!(err.contains("not allowed"), "reception must be refused on the menu: {err}");

    let err = laundry_service_add_impl(
        &mut conn,
        json!({ "name": "Shirt", "service": "Wash", "priceKobo": 50_000 }),
        tok,
    )
    .unwrap_err();
    assert!(err.contains("not allowed"), "reception must be refused on laundry: {err}");
}

#[test]
fn manager_manages_laundry_services() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");

    laundry_service_add_impl(
        &mut conn,
        json!({ "name": "Shirt", "service": "Wash", "priceKobo": 50_000 }),
        tok.clone(),
    )
    .expect("the manager adds a laundry service");
    laundry_service_add_impl(
        &mut conn,
        json!({ "name": "Shirt", "service": "Wash", "priceKobo": 65_000 }),
        tok.clone(),
    )
    .expect("the upsert reprices");
    let list = laundry_services_list_impl(&conn).expect("laundry lists");
    assert_eq!(list.as_array().unwrap().len(), 1, "the upsert must not duplicate the item");
    assert_eq!(list[0]["priceKobo"], 65_000);

    let second = laundry_service_add_impl(
        &mut conn,
        json!({ "name": "Trouser", "service": "Wash & Iron", "priceKobo": 80_000 }),
        tok.clone(),
    )
    .expect("the manager adds a second service");
    let updated = laundry_service_update_impl(
        &mut conn,
        json!({ "id": second["id"], "name": "Trouser", "service": "Dry clean", "priceKobo": 100_000 }),
        tok.clone(),
    )
    .expect("the manager edits the service");
    assert_eq!(updated["service"], "Dry clean");
    assert_eq!(updated["priceKobo"], 100_000);

    laundry_service_delete_impl(&mut conn, second["id"].as_str().unwrap().to_string(), tok)
        .expect("the manager removes the service");
    let list = laundry_services_list_impl(&conn).expect("laundry lists");
    assert_eq!(list.as_array().unwrap().len(), 1);
}
