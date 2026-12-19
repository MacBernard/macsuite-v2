//! Correction list #8 items 3 and 4 (Benedict, Dec 18 2026): the menu panel
//! and the point of sale must read ONE stock figure. Benedict found the
//! Restaurant tab showing 9 pieces where the docket claimed 14/15, and a
//! deleted order line never giving its pieces back on the menu. The root
//! was the dashboard's quantity query counting a line the order dropped
//! (removed or trimmed to zero) as still sold, while the POS released it.
//! After the fix every view derives its count from the ledger the same way:
//! movements minus every live docket line, deleted lines excluded. Money is
//! integer kobo throughout; every quantity a whole number of units.

use macsuite_core::db::{menu_item_add_impl, menu_items_list_impl};
use macsuite_core::pos::{
    pos_docket_create_impl, pos_docket_item_add_impl, pos_docket_item_remove_impl,
    pos_docket_void_impl,
};
use macsuite_core::reports::{item_qty_on_hand, stock_analysis_impl, stock_quantities_list_impl, today_lagos};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::params;
use serde_json::json;

fn db() -> rusqlite::Connection {
    let c = open_in_memory().expect("test database opens");
    // The stock analysis gates on an active license; the test hotel carries one.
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

fn seed_stock(conn: &rusqlite::Connection, item_id: &str, qty: i64) {
    conn.execute(
        "INSERT INTO stock_movements (id, menu_item_id, day, qty, reason, note, created_by, created_at, updated_at, rev, origin_node)
         VALUES ('mv1', ?1, ?2, ?3, 'new_stock', '', 'admin', '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z', 1, 'n1')",
        params![item_id, today_lagos(), qty],
    )
    .unwrap();
}

fn dashboard_qty(conn: &rusqlite::Connection, token: &str, item_id: &str) -> i64 {
    let rows = stock_quantities_list_impl(conn, token.to_string()).expect("stock quantities list");
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"].as_str() == Some(item_id))
        .expect("dashboard lists the item")["qty"]
        .as_i64()
        .unwrap()
}

fn menu_qty(conn: &rusqlite::Connection, token: &str, item_id: &str) -> i64 {
    let rows = menu_items_list_impl(conn, token.to_string()).expect("menu list");
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"].as_str() == Some(item_id))
        .expect("menu lists the item")["qty"]
        .as_i64()
        .unwrap()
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

fn add(
    conn: &mut rusqlite::Connection,
    token: &str,
    docket_id: &str,
    item_id: &str,
    name: &str,
    qty: i64,
) -> Result<serde_json::Value, String> {
    pos_docket_item_add_impl(
        conn,
        json!({ "docketId": docket_id, "menuItemId": item_id, "name": name, "unitKobo": 4_000_00, "qty": qty }),
        token.to_string(),
    )
}

fn analysis_row(conn: &rusqlite::Connection, token: &str, item_id: &str) -> serde_json::Value {
    let analysis = stock_analysis_impl(conn, json!({ "division": "restaurant" }), token.to_string())
        .expect("stock analysis");
    analysis["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"].as_str() == Some(item_id))
        .expect("analysis lists the item")
        .clone()
}

/// Benedict's scene: 15 pieces stocked, 6 ordered onto a docket, then the
/// line deleted. Every view must agree the pieces came back: the dashboard
/// quantity list, the menu list, the gate's own ledger figure, the gate's
/// willingness to sell them again, and the stock analysis (a dropped line
/// was never a sale).
#[test]
fn a_deleted_order_line_gives_its_pieces_back_to_every_stock_view() {
    let mut conn = db();
    let token = session(&conn, "admin");
    let item = menu_item(&mut conn, &token, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 15);

    // All three views agree before anything is sold.
    assert_eq!(dashboard_qty(&conn, &token, &item), 15);
    assert_eq!(menu_qty(&conn, &token, &item), 15);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 15);
    let row = analysis_row(&conn, &token, &item);
    assert_eq!(row["sold"].as_i64().unwrap(), 0);
    assert_eq!(row["closing"].as_i64().unwrap(), 15);

    // 6 pieces go onto a docket; the views agree they are held.
    let d = docket(&mut conn, &token);
    let first = add(&mut conn, &token, &d, &item, "Jollof rice", 6).expect("line added");
    let line_id = first["items"].as_array().unwrap()[0]["id"].as_str().unwrap().to_string();
    assert_eq!(dashboard_qty(&conn, &token, &item), 9);
    assert_eq!(menu_qty(&conn, &token, &item), 9);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 9);

    // The 28th-style overreach is still refused while the line holds.
    let refused = add(&mut conn, &token, &d, &item, "Jollof rice", 10).unwrap_err();
    assert!(
        refused.contains("This quantity is just 9 pieces"),
        "the gate must name the available count, got: {refused}"
    );

    // Benedict's complaint: deleting the line. The pieces must come back
    // everywhere, the menu included, the gate resells all 15, and the
    // analysis must not have counted the dropped line as a sale.
    pos_docket_item_remove_impl(
        &mut conn,
        json!({ "docketId": d, "itemId": line_id }),
        token.to_string(),
    )
    .expect("line removed");
    assert_eq!(dashboard_qty(&conn, &token, &item), 15);
    assert_eq!(menu_qty(&conn, &token, &item), 15);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 15);
    let row = analysis_row(&conn, &token, &item);
    assert_eq!(row["sold"].as_i64().unwrap(), 0);
    assert_eq!(row["closing"].as_i64().unwrap(), 15);

    // And the gate resells what it released: ordering all 15 succeeds.
    let d2 = docket(&mut conn, &token);
    add(&mut conn, &token, &d2, &item, "Jollof rice", 15)
        .expect("the released pieces are orderable again");
}

/// A voided docket releases its pieces too, and never reads as a sale.
#[test]
fn a_voided_docket_releases_its_pieces_everywhere() {
    let mut conn = db();
    let token = session(&conn, "admin");
    let item = menu_item(&mut conn, &token, "Jollof rice", "restaurant");
    seed_stock(&conn, &item, 15);
    let d = docket(&mut conn, &token);
    add(&mut conn, &token, &d, &item, "Jollof rice", 6).expect("line added");
    pos_docket_void_impl(&mut conn, d.clone(), "customer changed their mind".to_string(), token.to_string())
        .expect("voided");
    assert_eq!(dashboard_qty(&conn, &token, &item), 15);
    assert_eq!(menu_qty(&conn, &token, &item), 15);
    assert_eq!(item_qty_on_hand(&conn, &item).unwrap(), 15);
    let row = analysis_row(&conn, &token, &item);
    assert_eq!(row["sold"].as_i64().unwrap(), 0);
    assert_eq!(row["closing"].as_i64().unwrap(), 15);
}
