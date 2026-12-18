//! Correction list #7 items 6 and 7 (Benedict, Dec 18 2026): the item
//! editors carry the standard category lists as dropdown selections and an
//! editable quantity. The quantity posts an opening or correction movement
//! in the same transaction, so the ledger stays the count's single source
//! and the history explains itself. Every amount is integer kobo; every
//! quantity a whole number of units.

use macsuite_core::db::{menu_item_add_impl, menu_item_update_impl, menu_items_list_impl};
use macsuite_core::reports::item_qty_on_hand;
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::params;
use serde_json::json;

fn db() -> rusqlite::Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &rusqlite::Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-18T00:00:00Z')", []).unwrap();
}

fn session(conn: &rusqlite::Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn movements(conn: &rusqlite::Connection, item_id: &str) -> Vec<(i64, String)> {
    let mut stmt = conn
        .prepare("SELECT qty, reason FROM stock_movements WHERE menu_item_id = ?1 ORDER BY created_at")
        .unwrap();
    stmt.query_map(params![item_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
}

#[test]
fn opening_quantity_opens_the_ledger_and_edits_correct_it() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");

    // A new item with an opening count of 20 posts the opening movement.
    let added = menu_item_add_impl(
        &mut conn,
        json!({ "name": "Jollof rice", "category": "restaurant", "menuCategory": "Main dish", "priceKobo": 350_000, "openingQty": 20 }),
        admin.clone(),
    )
    .expect("item added");
    let id = added["id"].as_str().unwrap().to_string();
    assert_eq!(item_qty_on_hand(&conn, &id).unwrap(), 20);
    let mv = movements(&conn, &id);
    assert_eq!(mv, vec![(20, "opening".to_string())], "the opening count opens the ledger");

    // Editing the quantity in the editor to 12 posts one correction of -8.
    menu_item_update_impl(
        &mut conn,
        json!({ "id": id, "name": "Jollof rice", "category": "restaurant", "menuCategory": "Main dish", "priceKobo": 350_000, "quantity": 12 }),
        admin.clone(),
    )
    .expect("item updated");
    assert_eq!(item_qty_on_hand(&conn, &id).unwrap(), 12);
    let mv = movements(&conn, &id);
    assert_eq!(mv.len(), 2);
    assert_eq!(mv[1], (-8, "correction".to_string()), "the edit posts the missing -8");

    // And upward too: 12 to 30 posts +18.
    menu_item_update_impl(
        &mut conn,
        json!({ "id": id, "name": "Jollof rice", "category": "restaurant", "menuCategory": "Main dish", "priceKobo": 350_000, "quantity": 30 }),
        admin.clone(),
    )
    .expect("item updated again");
    assert_eq!(item_qty_on_hand(&conn, &id).unwrap(), 30);
    let mv = movements(&conn, &id);
    assert_eq!(mv[2], (18, "correction".to_string()), "the edit posts the missing +18");
}

#[test]
fn readding_a_name_treats_the_quantity_as_a_correction() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");

    menu_item_add_impl(
        &mut conn,
        json!({ "name": "Star lager", "category": "bar", "menuCategory": "Bitters", "priceKobo": 120_000, "openingQty": 10 }),
        admin.clone(),
    )
    .expect("item added");
    let items = json!((menu_items_list_impl(&conn, admin.clone()).expect("list")));
    let id = items[0]["id"].as_str().unwrap().to_string();

    // The same name added again reprices; the quantity corrects the count.
    menu_item_add_impl(
        &mut conn,
        json!({ "name": "Star lager", "category": "bar", "menuCategory": "Bitters", "priceKobo": 130_000, "openingQty": 24 }),
        admin.clone(),
    )
    .expect("re-added");
    assert_eq!(item_qty_on_hand(&conn, &id).unwrap(), 24);
    let mv = movements(&conn, &id);
    assert_eq!(mv.len(), 2);
    assert_eq!(mv[1], (14, "correction".to_string()), "the re-add corrects +14");
}

#[test]
fn blank_and_unchanged_quantities_leave_the_ledger_alone() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");

    let added = menu_item_add_impl(
        &mut conn,
        json!({ "name": "Water", "category": "restaurant", "menuCategory": "Drinks", "priceKobo": 50_000, "openingQty": 40 }),
        admin.clone(),
    )
    .expect("item added");
    let id = added["id"].as_str().unwrap().to_string();

    // No quantity in the payload means leave the ledger alone.
    menu_item_update_impl(
        &mut conn,
        json!({ "id": id, "name": "Water", "category": "restaurant", "menuCategory": "Water", "priceKobo": 60_000 }),
        admin.clone(),
    )
    .expect("reprice without quantity");
    assert_eq!(item_qty_on_hand(&conn, &id).unwrap(), 40);
    assert_eq!(movements(&conn, &id).len(), 1, "no extra movement");

    // The same figure back posts nothing either.
    menu_item_update_impl(
        &mut conn,
        json!({ "id": id, "name": "Water", "category": "restaurant", "menuCategory": "Water", "priceKobo": 60_000, "quantity": 40 }),
        admin.clone(),
    )
    .expect("same quantity");
    assert_eq!(movements(&conn, &id).len(), 1, "an unchanged quantity posts nothing");
}

#[test]
fn quantities_refuse_negative_and_honour_the_standard_lists_upstream() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");

    let added = menu_item_add_impl(
        &mut conn,
        json!({ "name": "Fanta", "category": "bar", "menuCategory": "Soft drinks", "priceKobo": 100_000, "openingQty": 6 }),
        admin.clone(),
    )
    .expect("item added");
    let id = added["id"].as_str().unwrap().to_string();

    let err = menu_item_update_impl(
        &mut conn,
        json!({ "id": id, "name": "Fanta", "category": "bar", "menuCategory": "Soft drinks", "priceKobo": 100_000, "quantity": -1 }),
        admin.clone(),
    )
    .err()
    .expect("negative quantity refused");
    assert!(err.to_string().contains("cannot be negative"), "unexpected error: {err}");

    let err = menu_item_add_impl(
        &mut conn,
        json!({ "name": "Fanta", "category": "bar", "menuCategory": "Soft drinks", "priceKobo": 100_000, "openingQty": -3 }),
        admin.clone(),
    )
    .err()
    .expect("negative opening refused");
    assert!(err.to_string().contains("cannot be negative"), "unexpected error: {err}");
}
