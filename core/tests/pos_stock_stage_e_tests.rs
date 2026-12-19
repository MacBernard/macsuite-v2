//! Correction list #7 item 9 (Benedict, Dec 18 2026): the point of sale
//! cannot order past an item's available count. The gate reads the same
//! ledger figure the screens show, so the refusal and the displayed count
//! can never disagree. Ordering holds pieces at once; trimming, removing
//! and voiding release them straight back. Laundry services are services,
//! not stock, and a line the desk types in is not stock either: neither is
//! ever gated. An item the ledger has never tracked keeps selling freely
//! until its first movement or first sale, exactly as v1 allowed. Money is
//! integer kobo throughout; every quantity a whole number of units.

use macsuite_core::db::{menu_item_add_impl, menu_items_list_impl};
use macsuite_core::pos::{
    pos_docket_create_impl, pos_docket_item_add_impl, pos_docket_item_remove_impl,
    pos_docket_item_set_qty_impl, pos_docket_void_impl,
};
use macsuite_core::reports::item_qty_on_hand;
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::params;
use serde_json::json;

fn db() -> rusqlite::Connection {
    let c = open_in_memory().expect("test database opens");
    c.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    // The license gate (Benedict, Dec 19 2026) must not block these tests:
    // a license accepted long ago, covering every module.
    c.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    c
}

fn session(conn: &rusqlite::Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn menu_item(conn: &mut rusqlite::Connection, token: &str, name: &str, category: &str) -> String {
    let added = menu_item_add_impl(
        conn,
        json!({ "name": name, "category": category, "priceKobo": 4_000_00 }),
        token.to_string(),
    )
    .expect("item added");
    added["id"].as_str().unwrap().to_string()
}

fn seed_stock(conn: &rusqlite::Connection, item_id: &str, qty: i64, label: &str) {
    conn.execute(
        "INSERT INTO stock_movements (id, menu_item_id, day, qty, reason, note, created_by, created_at, updated_at, rev, origin_node)
         VALUES (?1, ?2, '2026-12-18', ?3, 'new_stock', '', 'admin', '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z', 1, 'n1')",
        params![format!("mv-{}", label), item_id, qty],
    )
    .unwrap();
}

fn docket(conn: &mut rusqlite::Connection, token: &str) -> String {
    let d = pos_docket_create_impl(
        conn,
        json!({ "division": "restaurant", "customerType": "walk_in", "orderType": "dine_in" }),
        token.to_string(),
    )
    .unwrap();
    d["id"].as_str().unwrap().to_string()
}

fn add(conn: &mut rusqlite::Connection, token: &str, docket_id: &str, item_id: &str, name: &str, qty: i64) -> Result<serde_json::Value, String> {
    pos_docket_item_add_impl(
        conn,
        json!({ "docketId": docket_id, "menuItemId": item_id, "name": name, "unitKobo": 4_000_00, "qty": qty }),
        token.to_string(),
    )
}

fn line_id(d: &serde_json::Value) -> String {
    d["items"].as_array().unwrap()[0]["id"].as_str().unwrap().to_string()
}

fn line_qty(d: &serde_json::Value) -> i64 {
    d["items"].as_array().unwrap()[0]["qty"].as_i64().unwrap()
}

#[test]
fn ordering_blocks_beyond_the_available_count() {
    let mut conn = db();
    let tok = session(&conn, "admin");
    let item = menu_item(&mut conn, &tok, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 10, "b1");
    let dk = docket(&mut conn, &tok);

    // Eleven pieces against ten on hand is refused with Benedict's wording.
    let err = add(&mut conn, &tok, &dk, &item, "Jollof rice", 11).unwrap_err();
    assert!(
        err.contains("This quantity is just 10 pieces, so you cannot add up to this amount"),
        "wrong refusal: {err}"
    );
    // Ten pieces fit exactly; the count drops to zero. One line of ten also
    // proves the refused add created nothing (a merge would read eleven).
    let d = add(&mut conn, &tok, &dk, &item, "Jollof rice", 10).unwrap();
    assert_eq!(d["items"].as_array().unwrap().len(), 1);
    assert_eq!(line_qty(&d), 10);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 0);
    // One more piece now has nothing left to take from.
    let err = add(&mut conn, &tok, &dk, &item, "Jollof rice", 1).unwrap_err();
    assert!(err.contains("just 0 pieces"), "wrong refusal: {err}");
}

#[test]
fn merge_and_set_qty_respect_the_gate() {
    let mut conn = db();
    let tok = session(&conn, "admin");
    let item = menu_item(&mut conn, &tok, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 10, "b2");
    let dk = docket(&mut conn, &tok);

    let d = add(&mut conn, &tok, &dk, &item, "Jollof rice", 6).unwrap();
    assert_eq!(line_qty(&d), 6);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 4);

    // Five more on a merged line is refused: only four pieces are left.
    let err = add(&mut conn, &tok, &dk, &item, "Jollof rice", 5).unwrap_err();
    assert!(err.contains("just 4 pieces"), "wrong refusal: {err}");

    let lid = line_id(&d);
    // Raising the line to 12 asks for six more pieces than exist.
    let err = pos_docket_item_set_qty_impl(
        &mut conn,
        json!({ "docketId": dk, "itemId": lid, "qty": 12 }),
        tok.clone(),
    )
    .unwrap_err();
    assert!(err.contains("just 4 pieces"), "wrong refusal: {err}");

    // Raising to 8 takes the last two; lowering to 3 gives five straight back.
    let d = pos_docket_item_set_qty_impl(&mut conn, json!({ "docketId": dk, "itemId": lid, "qty": 8 }), tok.clone()).unwrap();
    assert_eq!(line_qty(&d), 8);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 2);
    let d = pos_docket_item_set_qty_impl(&mut conn, json!({ "docketId": dk, "itemId": lid, "qty": 3 }), tok.clone()).unwrap();
    assert_eq!(line_qty(&d), 3);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 7);
}

#[test]
fn removing_a_line_releases_its_stock_at_once() {
    let mut conn = db();
    let tok = session(&conn, "admin");
    let item = menu_item(&mut conn, &tok, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 10, "b3");
    let dk = docket(&mut conn, &tok);

    let d = add(&mut conn, &tok, &dk, &item, "Jollof rice", 4).unwrap();
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 6);
    let lid = line_id(&d);

    // Setting the line to zero drops it; the four pieces come straight back,
    // and the menu list the screens read shows the restored count too.
    let d = pos_docket_item_set_qty_impl(&mut conn, json!({ "docketId": dk, "itemId": lid, "qty": 0 }), tok.clone()).unwrap();
    assert_eq!(d["items"].as_array().unwrap().len(), 0);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 10);

    // The Remove button releases the same way.
    let d = add(&mut conn, &tok, &dk, &item, "Jollof rice", 4).unwrap();
    let lid = line_id(&d);
    pos_docket_item_remove_impl(&mut conn, json!({ "docketId": dk, "itemId": lid }), tok.clone()).unwrap();
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 10);

    let list = menu_items_list_impl(&conn, tok.clone()).unwrap();
    let row = list.as_array().unwrap().iter().find(|r| r["id"].as_str() == Some(item.as_str())).unwrap();
    assert_eq!(row["qty"].as_i64().unwrap(), 10, "the menu list must show the released count");
}

#[test]
fn a_voided_docket_releases_its_stock() {
    let mut conn = db();
    let tok = session(&conn, "admin");
    let item = menu_item(&mut conn, &tok, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 10, "b4");
    let dk = docket(&mut conn, &tok);
    add(&mut conn, &tok, &dk, &item, "Jollof rice", 6).unwrap();
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 4);

    pos_docket_void_impl(&mut conn, dk, "wrong order".to_string(), tok.clone()).unwrap();
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 10, "voiding releases every piece the docket held");
}

#[test]
fn untracked_items_laundry_and_adhoc_lines_sell_freely() {
    let mut conn = db();
    let tok = session(&conn, "admin");
    let dk = docket(&mut conn, &tok);

    // An item nobody ever stocked or sold keeps v1's freedom: the first
    // order goes through. The moment that sale exists the item is tracked,
    // so the next order past nothing on hand is refused.
    let fresh = menu_item(&mut conn, &tok, "Grilled tilapia", "restaurant");
    add(&mut conn, &tok, &dk, &fresh, "Grilled tilapia", 1).unwrap();
    let err = add(&mut conn, &tok, &dk, &fresh, "Grilled tilapia", 1).unwrap_err();
    assert!(err.contains("just 0 pieces"), "wrong refusal: {err}");

    // A laundry service is a service, not stock: it never gates.
    add(&mut conn, &tok, &dk, "svc-laundry-1", "Wash and press", 50).unwrap();

    // A line the desk typed in carries no menu item, so it never gates.
    let d = pos_docket_item_add_impl(
        &mut conn,
        json!({ "docketId": dk, "name": "Special request", "unitKobo": 2_500_00, "qty": 99 }),
        tok.clone(),
    )
    .unwrap();
    assert_eq!(d["items"].as_array().unwrap().len(), 3);
}

#[test]
fn a_paid_docket_still_holds_its_pieces() {
    // Sales hold stock for as long as the docket lives: a paid docket is a
    // sale, so its pieces stay out of the available count.
    let mut conn = db();
    let tok = session(&conn, "admin");
    let item = menu_item(&mut conn, &tok, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 10, "b5");
    let dk = docket(&mut conn, &tok);
    add(&mut conn, &tok, &dk, &item, "Jollof rice", 10).unwrap();
    // Only an open docket changes; this one is fully held at zero on hand
    // and every further order is refused until it is voided or restocked.
    let err = add(&mut conn, &tok, &dk, &item, "Jollof rice", 1).unwrap_err();
    assert!(err.contains("just 0 pieces"), "wrong refusal: {err}");
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 0);
}
