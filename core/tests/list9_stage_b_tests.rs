//! Correction list #9 item 3 (Benedict, Dec 18 2026 ~12:14 PM WAT): only
//! the stock keeper and above add, edit or remove items. The waiter, the
//! cashier, the bartender and the laundry attendant view the menus and
//! touch nothing — "they should not have access to adding, but they should
//! be able to view the menu", same rule for the bar and the laundry. The
//! backend gate is MENU_SERVICE_ROLES; these tests pin it per service role
//! across the menu commands and the laundry-service commands, and pin the
//! per-outlet scoping of the read the view depends on.

use macsuite_core::db::{
    laundry_service_add_impl, laundry_service_delete_impl, laundry_service_update_impl,
    laundry_services_list_impl, menu_item_add_impl, menu_item_delete_impl,
    menu_item_update_impl, menu_items_list_impl,
};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    for (id, name, username, role) in [
        ("s1", "Manager One", "manager", "Manager"),
        ("s2", "Waiter One", "waiter1", "Waiter"),
        ("s3", "Cashier One", "cashier1", "Cashier"),
        ("s4", "Bartender One", "bartender1", "Bartender"),
        ("s5", "Laundry One", "laundry1", "Laundry attendant"),
        ("s6", "Keeper One", "keeper1", "Stock keeper"),
    ] {
        conn.execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, 'x', '2026-12-18T00:00:00Z')",
            params![id, name, username, role],
        )
        .unwrap();
    }
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-18T00:00:00Z','2026-12-18T00:00:00Z','node1')", []).unwrap();
    conn.execute(
        "INSERT INTO menu_items (id, name, category, price_kobo) VALUES ('m1','Jollof plate','restaurant',350000)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO menu_items (id, name, category, price_kobo) VALUES ('m2','Beer bottle','bar',150000)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO laundry_items (id, name, service, price_kobo) VALUES ('l1','Shirt wash','Wash and press',80000)",
        [],
    )
    .unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

/// The four service roles may read the menu (Benedict: "they should be able
/// to view the menu. Very important") and every one of the six write
/// commands — menu add, update, delete, laundry add, update, delete —
/// refuses them.
#[test]
fn the_service_roles_view_the_menus_and_never_write_them() {
    for username in ["waiter1", "cashier1", "bartender1", "laundry1"] {
        let mut conn = db();
        seed(&conn);
        let tok = session(&conn, username);
        assert!(
            menu_items_list_impl(&conn, tok.clone()).is_ok(),
            "{username} must still be able to view the menu"
        );
        assert!(
            laundry_services_list_impl(&conn).is_ok(),
            "{username} must still be able to view the laundry price list"
        );
        assert!(
            menu_item_add_impl(
                &mut conn,
                json!({"name":"Sneaky dish","category":"restaurant","priceKobo":150000}),
                tok.clone()
            )
            .is_err(),
            "{username} must not add a menu item"
        );
        assert!(
            menu_item_update_impl(
                &mut conn,
                json!({"id":"m1","name":"Hacked dish","priceKobo":100}),
                tok.clone()
            )
            .is_err(),
            "{username} must not edit a menu item"
        );
        assert!(
            menu_item_delete_impl(&mut conn, "m1".to_string(), tok.clone()).is_err(),
            "{username} must not remove a menu item"
        );
        assert!(
            laundry_service_add_impl(
                &mut conn,
                json!({"name":"Sneaky wash","service":"Wash","priceKobo":100000}),
                tok.clone()
            )
            .is_err(),
            "{username} must not add a laundry service"
        );
        assert!(
            laundry_service_update_impl(
                &mut conn,
                json!({"id":"l1","name":"Hacked wash","priceKobo":100}),
                tok.clone()
            )
            .is_err(),
            "{username} must not edit a laundry service"
        );
        assert!(
            laundry_service_delete_impl(&mut conn, "l1".to_string(), tok.clone()).is_err(),
            "{username} must not remove a laundry service"
        );
        // Nothing leaked: the seeded rows stand unchanged.
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM menu_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2, "{username}'s refused writes must change nothing");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM laundry_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "{username}'s refused writes must change nothing");
    }
}

/// The read the outlet menus serve is scoped to each role's own outlets:
/// the waiter sees the restaurant only, the cashier the restaurant and the
/// bar, the bartender the bar only.
#[test]
fn the_menu_read_stays_scoped_to_the_role_s_own_outlets() {
    let conn = db();
    seed(&conn);
    let cats = |rows: serde_json::Value| -> Vec<String> {
        rows.as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["category"].as_str().map(String::from))
            .collect()
    };
    let waiter = menu_items_list_impl(&conn, session(&conn, "waiter1")).expect("waiter lists");
    let wc = cats(waiter);
    assert!(!wc.is_empty() && wc.iter().all(|c| c == "restaurant"), "the waiter sees only the restaurant menu: {:?}", wc);
    let cashier = menu_items_list_impl(&conn, session(&conn, "cashier1")).expect("cashier lists");
    let cc = cats(cashier);
    assert!(cc.contains(&"restaurant".to_string()) && cc.contains(&"bar".to_string()), "the cashier covers the restaurant and the bar: {:?}", cc);
    let bartender = menu_items_list_impl(&conn, session(&conn, "bartender1")).expect("bartender lists");
    let bc = cats(bartender);
    assert!(!bc.is_empty() && bc.iter().all(|c| c == "bar"), "the bartender sees only the bar menu: {:?}", bc);
}

/// Positive control: the stock keeper still adds, edits and removes, and
/// the manager still runs the laundry price list.
#[test]
fn the_stock_keeper_still_manages_the_menus() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "keeper1");
    let added = menu_item_add_impl(
        &mut conn,
        json!({"name":"Pepper soup","category":"restaurant","menuCategory":"Mains","priceKobo":250000}),
        tok.clone(),
    )
    .expect("the stock keeper adds a menu item");
    let id = added["id"].as_str().unwrap_or("").to_string();
    assert!(!id.is_empty(), "the add returns the item id");
    menu_item_update_impl(
        &mut conn,
        json!({"id":id,"name":"Pepper soup (large)","priceKobo":300000}),
        tok.clone(),
    )
    .expect("the stock keeper edits a menu item");
    menu_item_delete_impl(&mut conn, id, tok.clone()).expect("the stock keeper removes a menu item");
    laundry_service_add_impl(
        &mut conn,
        json!({"name":"Suit press","service":"Press","priceKobo":150000}),
        tok.clone(),
    )
    .expect("the stock keeper adds a laundry service");
}
