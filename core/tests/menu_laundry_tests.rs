//! Correction items 4 and 5 (Benedict, Dec 16 2026): the restaurant and bar
//! menu and the laundry services with their prices are managed by the
//! Administrator, the Manager and the Developer; the desk roles (Reception,
//! Accountant) cannot touch them. Every amount is integer kobo.

use macsuite_core::db::{
    charges_summary_impl, laundry_service_add_impl, laundry_service_delete_impl,
    laundry_service_update_impl, laundry_services_list_impl, menu_item_add_impl,
    menu_item_delete_impl, menu_item_update_impl, menu_items_list_impl,
    setup_complete_impl,
};
use macsuite_core::{issue_session, now_utc, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::json;

// A guest and a stay to hang charges on, inserted directly (the booking
// flow is tested elsewhere); the charge rows carry real timestamps so the
// Lagos-day and Lagos-month buckets can be checked.
fn seed_stay(conn: &Connection) {
    conn.execute("INSERT INTO guests (id, full_name, created_at) VALUES ('g1','Test Guest','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO bookings (id, code, guest_id, check_in, check_out, nights, created_at) VALUES ('b1','BK-TEST-1','g1','2026-12-14','2026-12-16',2,'2026-12-14T00:00:00Z')", []).unwrap();
}

fn insert_charge(conn: &Connection, id: &str, category: &str, description: &str, amount_kobo: i64, created_at: &str) {
    conn.execute(
        "INSERT INTO charges (id, booking_id, category, description, amount_kobo, recorded_by, created_at, updated_at) VALUES (?1, 'b1', ?2, ?3, ?4, 'Reception', ?5, ?5)",
        params![id, category, description, amount_kobo, created_at],
    )
    .unwrap();
}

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
    let list = menu_items_list_impl(&conn, tok.clone()).expect("menu lists");
    assert_eq!(list.as_array().unwrap().len(), 1, "the upsert must not duplicate the item");
    assert_eq!(list[0]["priceKobo"], 375_000);

    // Edit by id: rename and reprice through the update command.
    menu_item_update_impl(
        &mut conn,
        json!({ "id": saved["id"], "name": "Jollof Rice Special", "category": "restaurant", "priceKobo": 400_000 }),
        tok.clone(),
    )
    .expect("the manager edits the item");
    let list = menu_items_list_impl(&conn, tok.clone()).expect("menu lists");
    assert_eq!(list[0]["name"], "Jollof Rice Special");
    // Correction list #5 item 6: the item carries its menu category for the
    // POS picker; a reprice that leaves the category out keeps what is stored.
    let item_id = saved["id"].as_str().unwrap().to_string();
    menu_item_update_impl(
        &mut conn,
        json!({ "id": item_id, "name": "Jollof Rice Special", "category": "restaurant", "menuCategory": "Main dish", "priceKobo": 400_000 }),
        tok.clone(),
    )
    .expect("the manager sets the menu category");
    let list = menu_items_list_impl(&conn, tok.clone()).expect("menu lists");
    assert_eq!(list[0]["menuCategory"], "Main dish");
    menu_item_update_impl(
        &mut conn,
        json!({ "id": item_id, "name": "Jollof Rice Special", "category": "restaurant", "priceKobo": 420_000 }),
        tok.clone(),
    )
    .expect("reprice without a category");
    let list = menu_items_list_impl(&conn, tok.clone()).expect("menu lists");
    assert_eq!(list[0]["menuCategory"], "Main dish", "a reprice that leaves the category out keeps it");
    assert_eq!(list[0]["priceKobo"], 420_000);

    // Remove.
    menu_item_delete_impl(&mut conn, saved["id"].as_str().unwrap().to_string(), tok.clone())
        .expect("the manager removes the item");
    assert_eq!(menu_items_list_impl(&conn, tok).unwrap().as_array().unwrap().len(), 0);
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

#[test]
fn charges_summary_is_gated_and_counts_lagos_days() {
    let mut conn = db();
    seed(&conn);
    seed_stay(&conn);
    let now = now_utc();
    insert_charge(&conn, "c1", "restaurant", "Jollof rice x2", 350_000, &now);
    // A bar charge must never appear in the restaurant dashboard.
    insert_charge(&conn, "c2", "bar", "Chapman", 150_000, &now);
    // A charge 40 days back: out of today, and in a different month.
    let old = (chrono::Utc::now() - chrono::Duration::days(40))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    insert_charge(&conn, "c3", "restaurant", "Old breakfast", 200_000, &old);

    let tok = session(&conn, "manager");
    let s = charges_summary_impl(&conn, json!({ "category": "restaurant" }), tok.clone())
        .expect("the manager reads the restaurant dashboard");
    assert_eq!(s["today"]["count"], 1, "only today's restaurant charges count for today");
    assert_eq!(s["today"]["kobo"], 350_000);
    assert_eq!(s["month"]["count"], 1, "the 40-day-old charge falls outside this month");
    assert_eq!(s["month"]["kobo"], 350_000);
    let recent = s["recent"].as_array().unwrap();
    assert_eq!(recent.len(), 2, "the recent list holds both restaurant charges");
    assert_eq!(recent[0]["guest"], "Test Guest");
    assert_eq!(recent[0]["bookingCode"], "BK-TEST-1");
    assert_eq!(recent[0]["amountKobo"], 350_000);

    // The desk roles cannot read the service dashboards.
    let err = charges_summary_impl(&conn, json!({ "category": "restaurant" }), session(&conn, "reception"))
        .unwrap_err();
    assert!(err.contains("not allowed"), "reception must be refused: {err}");
    let err = charges_summary_impl(&conn, json!({ "category": "rooms" }), session(&conn, "manager")).unwrap_err();
    assert!(err.contains("Restaurant, Bar or Laundry"), "an unknown category must be refused: {err}");
}

/// Correction item 5 (Benedict, Dec 16 2026): starter menus seed at setup,
/// following the laundry catalogue pattern (Benedict, Dec 13 2026): editable
/// rates, seeded per feature, naira arriving from the wizard and landing as
/// exact kobo. The seed must interplay with outlet scoping: a bartender sees
/// only the bar's seeded rows.
#[test]
fn setup_seeds_the_starter_menus() {
    let mut conn = db();
    let payload = json!({
        "profile": { "hotelName": "Seed Hotel" },
        "features": { "restaurant": true, "laundry": true },
        "staff": [{ "fullName": "M", "username": "manager", "role": "Manager", "password": "pw" }],
        "menuItems": [
            { "name": "Jollof rice", "category": "restaurant", "price": 4000 },
            { "name": "Star lager", "category": "bar", "price": 1200 }
        ],
        "laundryItems": [{ "name": "T-shirt", "service": "Washing", "price": 300 }]
    });
    setup_complete_impl(&mut conn, payload).expect("setup completes");

    let rows: Vec<(String, String, i64)> = conn
        .prepare("SELECT name, category, price_kobo FROM menu_items ORDER BY category, name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2, "the seed inserts one restaurant and one bar item: {rows:?}");
    assert_eq!(rows[0], ("Star lager".to_string(), "bar".to_string(), 120_000));
    assert_eq!(rows[1], ("Jollof rice".to_string(), "restaurant".to_string(), 400_000));

    let n: i64 = conn.query_row("SELECT COUNT(*) FROM laundry_items", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "the laundry seed lands with its feature on");
    let kobo: i64 = conn.query_row("SELECT price_kobo FROM laundry_items", [], |r| r.get(0)).unwrap();
    assert_eq!(kobo, 30_000, "naira prices land as exact kobo");

    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s9','Bar One','bartender','Bartender','x','2026-12-14T00:00:00Z')", []).unwrap();
    let tok = session(&conn, "bartender");
    let list = menu_items_list_impl(&conn, tok).expect("menu lists");
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 1, "the bartender's menu shows only the bar's seed: {list:?}");
    assert_eq!(list[0]["name"], "Star lager");
}

#[test]
fn setup_seeds_nothing_for_unticked_features() {
    let mut conn = db();
    let payload = json!({
        "profile": { "hotelName": "Bare Hotel" },
        "features": { "restaurant": false, "laundry": false },
        "staff": [{ "fullName": "M", "username": "manager", "role": "Manager", "password": "pw" }]
    });
    setup_complete_impl(&mut conn, payload).expect("setup completes");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM menu_items", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "no menu seed without the restaurant feature");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM laundry_items", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "no laundry seed without the laundry feature");
}
