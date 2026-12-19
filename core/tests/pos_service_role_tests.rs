//! Correction list #4 item 2 (Benedict, Dec 16 2026 ~11:27 PM WAT): the
//! restaurant, bar and laundry service roles. A waiter, bartender and
//! laundry attendant each work only their own outlet inside the POS; a
//! cashier covers restaurant and bar and can switch between them; no
//! service role reaches the desk (bookings, payments on the desk side,
//! expenditures, staff). The backend refuses every outlet the role does
//! not cover, on every POS command.

use macsuite_core::desk::booking_create_impl;
use macsuite_core::db::menu_items_list_impl;
use macsuite_core::pos::{
    pos_docket_create_impl, pos_docket_get_impl, pos_docket_item_add_impl, pos_docket_save_impl,
    pos_dockets_list_impl, pos_payment_add_impl, pos_payments_list_impl,
};
use macsuite_core::{issue_session, open_in_memory, staff_add_impl};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Waiter One','waiter1','Waiter','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Cashier One','cashier1','Cashier','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s4','Bartender One','bartender1','Bartender','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s5','Laundry One','laundry1','Laundry attendant','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
    // The license gate (Benedict, Dec 19 2026) must not block these role
    // tests: a license accepted long ago, covering every outlet.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn.execute("INSERT INTO menu_items (id, name, category, price_kobo) VALUES ('m1','Jollof plate','restaurant',350000)", []).unwrap();
    conn.execute("INSERT INTO menu_items (id, name, category, price_kobo) VALUES ('m2','Beer bottle','bar',150000)", []).unwrap();
    conn.execute("INSERT INTO laundry_items (id, name, service, price_kobo) VALUES ('l1','Shirt wash','Wash and press',80000)", []).unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn docket(conn: &mut Connection, token: &str, division: &str) -> Result<String, String> {
    let d = pos_docket_create_impl(conn, json!({
        "division": division, "customerType": "walk_in", "orderType": "dine_in", "guestName": "Guest"
    }), token.to_string())?;
    Ok(d["id"].as_str().unwrap_or("").to_string())
}

#[test]
fn the_desk_mints_the_service_roles_and_they_never_mint() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    for (name, username, role) in [
        ("Waiter Two", "waiter2", "Waiter"),
        ("Cashier Two", "cashier2", "Cashier"),
        ("Bartender Two", "bartender2", "Bartender"),
        ("Laundry Two", "laundry2", "Laundry attendant"),
    ] {
        let made = staff_add_impl(&mut conn, json!({
            "fullName": name, "username": username, "role": role, "password": "pass123"
        }), tok.clone());
        assert!(made.is_ok(), "the manager must be able to mint a {} account: {:?}", role, made.err());
    }
    let tok_w = session(&conn, "waiter1");
    let up = staff_add_impl(&mut conn, json!({
        "fullName": "Climber", "username": "climber", "role": "Waiter", "password": "pass123"
    }), tok_w);
    let err = up.err().unwrap();
    assert!(err.contains("not allowed to do this"), "a waiter minting an account must be refused by the role rule, got: {}", err);
}

#[test]
fn the_waiter_works_the_restaurant_outlet_only() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "waiter1");
    let rid = docket(&mut conn, &tok, "restaurant").expect("a waiter opens a restaurant docket");
    pos_docket_item_add_impl(&mut conn, json!({
        "docketId": rid, "menuItemId": "m1", "name": "Jollof plate", "unitKobo": 350000, "qty": 2
    }), tok.clone()).expect("a waiter adds a restaurant item");
    let bar = docket(&mut conn, &tok, "bar");
    let err = bar.err().unwrap();
    assert!(err.contains("does not cover the Bar outlet"), "a waiter opening a bar docket must be refused by the outlet rule, got: {}", err);
    let laundry = docket(&mut conn, &tok, "laundry");
    let err = laundry.err().unwrap();
    assert!(err.contains("does not cover the Laundry outlet"), "a waiter opening a laundry docket must be refused by the outlet rule, got: {}", err);
}

#[test]
fn the_cashier_covers_restaurant_and_bar_but_not_laundry() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "cashier1");
    docket(&mut conn, &tok, "restaurant").expect("a cashier opens a restaurant docket");
    docket(&mut conn, &tok, "bar").expect("a cashier switches to the bar and opens a docket");
    let laundry = docket(&mut conn, &tok, "laundry");
    let err = laundry.err().unwrap();
    assert!(err.contains("does not cover the Laundry outlet"), "a cashier opening a laundry docket must be refused, got: {}", err);
}

#[test]
fn the_bartender_works_the_bar_outlet_only() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "bartender1");
    let bid = docket(&mut conn, &tok, "bar").expect("a bartender opens a bar docket");
    pos_docket_item_add_impl(&mut conn, json!({
        "docketId": bid, "menuItemId": "m2", "name": "Beer bottle", "unitKobo": 150000, "qty": 3
    }), tok.clone()).expect("a bartender adds a bar item");
    let restaurant = docket(&mut conn, &tok, "restaurant");
    let err = restaurant.err().unwrap();
    assert!(err.contains("does not cover the Restaurant outlet"), "a bartender opening a restaurant docket must be refused, got: {}", err);
    let laundry = docket(&mut conn, &tok, "laundry");
    let err = laundry.err().unwrap();
    assert!(err.contains("does not cover the Laundry outlet"), "a bartender opening a laundry docket must be refused, got: {}", err);
}

#[test]
fn the_laundry_attendant_works_laundry_only() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "laundry1");
    let lid = docket(&mut conn, &tok, "laundry").expect("a laundry attendant opens a laundry docket");
    pos_docket_item_add_impl(&mut conn, json!({
        "docketId": lid, "menuItemId": "l1", "name": "Shirt wash", "unitKobo": 80000, "qty": 4
    }), tok.clone()).expect("a laundry attendant takes a laundry line");
    pos_docket_save_impl(&mut conn, lid, tok.clone()).expect("a laundry attendant saves the laundry docket");
    let restaurant = docket(&mut conn, &tok, "restaurant");
    let err = restaurant.err().unwrap();
    assert!(err.contains("does not cover the Restaurant outlet"), "a laundry attendant opening a restaurant docket must be refused, got: {}", err);
    let bar = docket(&mut conn, &tok, "bar");
    let err = bar.err().unwrap();
    assert!(err.contains("does not cover the Bar outlet"), "a laundry attendant opening a bar docket must be refused, got: {}", err);
}

#[test]
fn no_service_role_touches_another_outlets_docket() {
    let mut conn = db();
    seed(&conn);
    let tok_b = session(&conn, "bartender1");
    let bid = docket(&mut conn, &tok_b, "bar").expect("the bartender opens a bar docket");
    let tok_w = session(&conn, "waiter1");
    let item = pos_docket_item_add_impl(&mut conn, json!({
        "docketId": bid, "name": "Puff puff", "unitKobo": 50000, "qty": 1
    }), tok_w.clone());
    let err = item.err().unwrap();
    assert!(err.contains("does not cover the Bar outlet"), "a waiter adding to a bar docket must be refused by the outlet rule, got: {}", err);
    // Payments follow the same rule: the waiter cannot take money on a bar
    // docket.
    let pay = pos_payment_add_impl(&mut conn, json!({
        "docketId": bid, "method": "cash", "amountKobo": 100000, "details": ""
    }), tok_w);
    let err = pay.err().unwrap();
    assert!(err.contains("does not cover the Bar outlet"), "a waiter paying a bar docket must be refused by the outlet rule, got: {}", err);
}

#[test]
fn the_desk_keeps_every_outlet_and_service_roles_never_reach_the_desk() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    docket(&mut conn, &tok, "restaurant").expect("the manager opens a restaurant docket");
    docket(&mut conn, &tok, "bar").expect("the manager opens a bar docket");
    docket(&mut conn, &tok, "laundry").expect("the manager opens a laundry docket");
    let tok_w = session(&conn, "waiter1");
    let booking = booking_create_impl(&mut conn, json!({
        "checkIn": "2026-12-20", "checkOut": "2026-12-21", "source": "reservation",
        "rooms": [],
        "guest": {"fullName": "Guest", "phone": "08000000001"},
        "checkInNow": false
    }), tok_w);
    let err = booking.err().unwrap();
    assert!(err.contains("not allowed to do this"), "a waiter creating a booking must be refused by the role rule, got: {}", err);
}

#[test]
fn the_records_stay_inside_the_outlet() {
    let mut conn = db();
    seed(&conn);
    let mgr = session(&conn, "manager");
    // One docket per division, a payment on each.
    // One docket per division, each with one line of its own outlet and a
    // payment.
    let r = docket(&mut conn, &mgr, "restaurant").expect("restaurant docket");
    let b = docket(&mut conn, &mgr, "bar").expect("bar docket");
    let l = docket(&mut conn, &mgr, "laundry").expect("laundry docket");
    for (id, item_id, item_name, unit, amount) in [
        (&r, "m1", "Jollof plate", 350_000i64, 50_000),
        (&b, "m2", "Beer bottle", 150_000, 30_000),
        (&l, "l1", "Shirt wash", 80_000, 20_000),
    ] {
        pos_docket_item_add_impl(
            &mut conn,
            json!({ "docketId": id, "menuItemId": item_id, "name": item_name, "unitKobo": unit, "qty": 1 }),
            mgr.clone(),
        )
        .expect("the desk adds the docket's line");
        pos_docket_save_impl(&mut conn, id.clone(), mgr.clone()).expect("the desk saves the docket");
        pos_payment_add_impl(
            &mut conn,
            json!({ "docketId": id, "method": "cash", "amountKobo": amount, "details": "" }),
            mgr.clone(),
        )
        .expect("the desk records the payment");
    }

    // The waiter sees only the restaurant's dockets; the bar's records are
    // refused outright.
    let w = session(&conn, "waiter1");
    let rows = pos_dockets_list_impl(&conn, json!({}), w.clone()).expect("waiter lists the dockets");
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 1, "a waiter sees only the restaurant's dockets");
    assert_eq!(rows[0]["division"], "restaurant");
    assert_eq!(rows[0]["id"], json!(r));
    let err = pos_dockets_list_impl(&conn, json!({ "division": "bar" }), w.clone())
        .err()
        .unwrap();
    assert!(err.contains("does not cover"), "a waiter asking for the bar's records must be refused, got: {}", err);

    // The bartender sees only the bar, and cannot open a restaurant docket.
    let bt = session(&conn, "bartender1");
    let rows = pos_dockets_list_impl(&conn, json!({}), bt.clone()).expect("bartender lists the dockets");
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 1, "a bartender sees only the bar's dockets");
    assert_eq!(rows[0]["division"], "bar");
    assert!(pos_docket_get_impl(&conn, &b, bt.clone()).is_ok(), "the bartender opens the bar docket");
    assert!(pos_docket_get_impl(&conn, &r, bt).is_err(), "the bartender must not open a restaurant docket");

    // The cashier sees restaurant and bar together, never laundry.
    let c = session(&conn, "cashier1");
    let rows = pos_dockets_list_impl(&conn, json!({}), c.clone()).expect("cashier lists the dockets");
    assert_eq!(rows.as_array().unwrap().len(), 2, "the cashier sees restaurant and bar");
    let err = pos_dockets_list_impl(&conn, json!({ "division": "laundry" }), c)
        .err()
        .unwrap();
    assert!(err.contains("does not cover"), "the cashier asking for laundry's records must be refused, got: {}", err);

    // The laundry attendant sees only laundry.
    let la = session(&conn, "laundry1");
    let rows = pos_dockets_list_impl(&conn, json!({}), la.clone()).expect("laundry lists the dockets");
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 1, "the laundry attendant sees only laundry");
    assert_eq!(rows[0]["division"], "laundry");

    // The desk still sees everything.
    let all = pos_dockets_list_impl(&conn, json!({}), mgr.clone()).expect("desk lists the dockets");
    assert_eq!(all.as_array().unwrap().len(), 3, "the desk sees every division's dockets");

    // Payments follow the same rule.
    let pays = pos_payments_list_impl(&conn, json!({}), w).expect("waiter lists the payments");
    let pays = pays.as_array().unwrap();
    assert_eq!(pays.len(), 1, "a waiter sees only the restaurant's payments");
    assert_eq!(pays[0]["division"], "restaurant");
    let pays = pos_payments_list_impl(&conn, json!({}), la).expect("laundry lists the payments");
    let pays = pays.as_array().unwrap();
    assert_eq!(pays.len(), 1, "the laundry attendant sees only laundry's payments");
    assert_eq!(pays[0]["division"], "laundry");
    let pays = pos_payments_list_impl(&conn, json!({}), mgr).expect("desk lists the payments");
    assert_eq!(pays.as_array().unwrap().len(), 3, "the desk sees every division's payments");

    // The menu items follow the outlets too: a waiter works the
    // restaurant's items only, a bartender the bar's, and the laundry
    // attendant's lines come from the laundry price list, not the menu.
    let items = menu_items_list_impl(&conn, session(&conn, "waiter1")).expect("waiter lists the items");
    let items = items.as_array().unwrap();
    assert_eq!(items.len(), 1, "a waiter sees only the restaurant's items");
    assert_eq!(items[0]["category"], "restaurant");
    let items = menu_items_list_impl(&conn, session(&conn, "bartender1")).expect("bartender lists the items");
    let items = items.as_array().unwrap();
    assert_eq!(items.len(), 1, "a bartender sees only the bar's items");
    assert_eq!(items[0]["category"], "bar");
    let items = menu_items_list_impl(&conn, session(&conn, "laundry1")).expect("laundry lists the items");
    assert_eq!(
        items.as_array().unwrap().len(),
        0,
        "the laundry attendant's lines come from the laundry price list"
    );
    let items = menu_items_list_impl(&conn, session(&conn, "manager")).expect("desk lists the items");
    assert_eq!(items.as_array().unwrap().len(), 2, "the desk sees every division's items");
}
