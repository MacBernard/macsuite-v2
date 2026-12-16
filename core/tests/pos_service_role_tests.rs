//! Correction list #4 item 2 (Benedict, Dec 16 2026 ~11:27 PM WAT): the
//! restaurant, bar and laundry service roles. A waiter, bartender and
//! laundry attendant each work only their own outlet inside the POS; a
//! cashier covers restaurant and bar and can switch between them; no
//! service role reaches the desk (bookings, payments on the desk side,
//! expenditures, staff). The backend refuses every outlet the role does
//! not cover, on every POS command.

use macsuite_core::desk::booking_create_impl;
use macsuite_core::pos::{
    pos_docket_create_impl, pos_docket_item_add_impl, pos_docket_save_impl, pos_payment_add_impl,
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
