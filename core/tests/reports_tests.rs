//! Correction list item 11 (Benedict, Dec 17 2026): the daily sales
//! analysis and the daily stock analysis, one each for the restaurant and
//! the bar, computed from the stock ledger and the POS dockets. All money
//! stays in integer kobo.

use macsuite_core::db::{license_accept_impl, license_generate_impl, menu_item_add_impl, menu_item_update_impl, menu_items_list_impl};
use macsuite_core::pos::{pos_docket_create_impl, pos_docket_item_add_impl, pos_docket_void_impl, pos_payment_add_impl};
use macsuite_core::reports::{daily_sales_analysis_impl, stock_analysis_impl, stock_entry_add_impl, stock_movements_list_impl, stock_quantities_list_impl};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::{json, Value};

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    for (id, name, username, role) in [
        ("s1", "Manager One", "manager", "Manager"),
        ("s2", "Admin One", "admin", "Administrator"),
        ("s3", "Developer One", "developer", "Developer"),
        ("s4", "Kolawole Dimeji", "kolawole", "Manager"),
        ("s5", "Store Man", "storeman", "Stock keeper"),
        ("s6", "Waiter One", "waiter1", "Waiter"),
    ] {
        conn.execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, 'x', '2026-12-14T00:00:00Z')",
            rusqlite::params![id, name, username, role],
        )
        .unwrap();
    }
}

fn license(conn: &mut Connection) {
    seed(conn);
    let dev = issue_session(conn, "developer", 1).unwrap();
    let gen = license_generate_impl(conn, json!({ "modules": ["restaurant", "bar", "accounting"], "expiresAt": "2027-12-31" }), dev)
        .expect("the developer generates");
    let code = gen["code"].as_str().unwrap().to_string();
    let mgr = issue_session(conn, "manager", 1).unwrap();
    license_accept_impl(conn, json!({ "code": code }), mgr).expect("the manager accepts");
}

fn item(conn: &mut Connection, name: &str, category: &str, price: i64, reorder: i64, tiers: Value) -> String {
    let mgr = issue_session(conn, "manager", 1).unwrap();
    let mut payload = json!({ "name": name, "category": category, "priceKobo": price, "reorderLevel": reorder });
    if !tiers.is_null() {
        payload["tiers"] = tiers;
    }
    let res = menu_item_add_impl(conn, payload, mgr).expect("item adds");
    res["id"].as_str().unwrap().to_string()
}

fn docket(conn: &mut Connection, division: &str, order_type: &str, service_point: &str) -> (String, String) {
    let mgr = issue_session(conn, "manager", 1).unwrap();
    let res = pos_docket_create_impl(
        conn,
        json!({ "division": division, "customerType": "walk_in", "orderType": order_type, "servicePoint": service_point }),
        mgr,
    )
    .expect("docket opens");
    (res["id"].as_str().unwrap().to_string(), res["docketNo"].as_str().unwrap().to_string())
}

fn line(conn: &mut Connection, docket_id: &str, item_id: &str, name: &str, unit: i64, qty: i64) {
    let mgr = issue_session(conn, "manager", 1).unwrap();
    pos_docket_item_add_impl(conn, json!({ "docketId": docket_id, "menuItemId": item_id, "name": name, "unitKobo": unit, "qty": qty }), mgr)
        .expect("line adds");
}

fn pay(conn: &mut Connection, docket_id: &str, method: &str, amount: i64) {
    let mgr = issue_session(conn, "manager", 1).unwrap();
    pos_payment_add_impl(conn, json!({ "docketId": docket_id, "method": method, "amountKobo": amount }), mgr)
        .expect("payment lands");
}

fn stock(conn: &mut Connection, item_id: &str, day: &str, qty: i64, reason: &str) {
    let mgr = issue_session(conn, "manager", 1).unwrap();
    stock_entry_add_impl(conn, json!({ "menuItemId": item_id, "day": day, "qty": qty, "reason": reason }), mgr)
        .expect("stock entry lands");
}

fn today() -> String {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::Africa::Lagos)
        .format("%Y-%m-%d")
        .to_string()
}

fn tomorrow() -> String {
    let d = chrono::NaiveDate::parse_from_str(&today(), "%Y-%m-%d").unwrap();
    d.succ_opt().unwrap().format("%Y-%m-%d").to_string()
}

#[test]
fn tier_prices_ride_the_item() {
    let mut conn = db();
    license(&mut conn);
    let id = item(
        &mut conn,
        "Hennessy",
        "bar",
        100_000,
        10,
        json!([{ "tier": "Club Price", "priceKobo": 100_000 }, { "tier": "Lounge Price", "priceKobo": 120_000 }]),
    );
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let items = menu_items_list_impl(&conn, mgr).expect("list");
    let mine = items.as_array().unwrap().iter().find(|i| i["id"] == json!(id)).expect("the item is listed");
    assert_eq!(mine["reorderLevel"], json!(10));
    let tiers = mine["tiers"].as_array().unwrap();
    assert_eq!(tiers.len(), 2);
    assert!(tiers.iter().any(|t| t["tier"] == json!("Club Price") && t["priceKobo"] == json!(100_000)));
    assert!(tiers.iter().any(|t| t["tier"] == json!("Lounge Price") && t["priceKobo"] == json!(120_000)));

    // A later edit replaces the tier list wholesale.
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    menu_item_update_impl(
        &mut conn,
        json!({ "id": id, "name": "Hennessy", "category": "bar", "priceKobo": 100_000,
                "tiers": [{ "tier": "Joint Price", "priceKobo": 90_000 }] }),
        mgr,
    )
    .expect("update");
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let items = menu_items_list_impl(&conn, mgr).expect("list");
    let mine = items.as_array().unwrap().iter().find(|i| i["id"] == json!(id)).unwrap();
    let tiers = mine["tiers"].as_array().unwrap();
    assert_eq!(tiers.len(), 1);
    assert_eq!(tiers[0]["tier"], json!("Joint Price"));
}

#[test]
fn the_stock_ledger_carries_the_day() {
    let mut conn = db();
    license(&mut conn);
    let id = item(&mut conn, "Jollof rice", "restaurant", 4_000, 5, json!(null));
    let day = today();
    stock(&mut conn, &id, &day, 50, "opening");
    stock(&mut conn, &id, &day, 20, "new_stock");
    let (did, _) = docket(&mut conn, "restaurant", "dine_in", "Table 4");
    line(&mut conn, &did, &id, "Jollof rice", 4_000, 8);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = stock_analysis_impl(&conn, json!({ "division": "restaurant", "day": day }), mgr).expect("analysis");
    let row = res["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(row["opening"], json!(50));
    assert_eq!(row["newStock"], json!(20));
    assert_eq!(row["sold"], json!(8));
    assert_eq!(row["closing"], json!(62));

    // Tomorrow opens at today's closing without a new opening count.
    let next = tomorrow();
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = stock_analysis_impl(&conn, json!({ "division": "restaurant", "day": next }), mgr).expect("analysis");
    let row = res["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(row["opening"], json!(62));
    assert_eq!(row["closing"], json!(62));
}

#[test]
fn low_and_out_of_stock_count_from_closing() {
    let mut conn = db();
    license(&mut conn);
    let id = item(&mut conn, "Star beer", "bar", 1_500, 10, json!(null));
    let day = today();
    stock(&mut conn, &id, &day, 12, "opening");
    let (d1, _) = docket(&mut conn, "bar", "dine_in", "");
    line(&mut conn, &d1, &id, "Star beer", 1_500, 7);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = stock_analysis_impl(&conn, json!({ "division": "bar", "day": day }), mgr).expect("analysis");
    assert_eq!(res["counters"]["lowStock"], json!(1));
    assert_eq!(res["counters"]["outOfStock"], json!(0));

    let (d2, _) = docket(&mut conn, "bar", "dine_in", "");
    line(&mut conn, &d2, &id, "Star beer", 1_500, 5);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = stock_analysis_impl(&conn, json!({ "division": "bar", "day": day }), mgr).expect("analysis");
    assert_eq!(res["counters"]["outOfStock"], json!(1));
    assert_eq!(res["counters"]["unitsSold"], json!(12));
    assert_eq!(res["counters"]["unitsAdded"], json!(0));
    assert_eq!(res["counters"]["itemsMoved"], json!(1));
}

#[test]
fn an_exception_moves_the_count() {
    let mut conn = db();
    license(&mut conn);
    let id = item(&mut conn, "Coke", "bar", 500, 0, json!(null));
    let day = today();
    stock(&mut conn, &id, &day, 24, "opening");
    stock(&mut conn, &id, &day, -2, "exception");
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = stock_analysis_impl(&conn, json!({ "division": "bar", "day": day }), mgr).expect("analysis");
    let row = res["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(row["closing"], json!(22));
    assert_eq!(res["counters"]["exceptions"], json!(1));
    // The history lists it.
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let moves = stock_movements_list_impl(&conn, json!({ "day": day }), mgr).expect("movements");
    assert!(moves.as_array().unwrap().iter().any(|m| m["reason"] == json!("exception") && m["qty"] == json!(-2)));
}

#[test]
fn the_sales_analysis_reads_the_receipts() {
    let mut conn = db();
    license(&mut conn);
    let ritem = item(&mut conn, "Jollof rice", "restaurant", 4_000, 0, json!(null));
    let bitem = item(&mut conn, "Hennessy", "bar", 100_000, 0, json!(null));
    let (rd, rno) = docket(&mut conn, "restaurant", "dine_in", "Table 4");
    line(&mut conn, &rd, &ritem, "Jollof rice", 4_000, 5);
    pay(&mut conn, &rd, "cash", 20_000);
    let (bd, bno) = docket(&mut conn, "bar", "dine_in", "");
    line(&mut conn, &bd, &bitem, "Hennessy", 100_000, 1);
    pay(&mut conn, &bd, "pos", 50_000);

    let day = today();
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = daily_sales_analysis_impl(&conn, json!({ "division": "restaurant", "day": day }), mgr).expect("dsa");
    let rows = res["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["receiptNo"], json!(rno));
    assert_eq!(rows[0]["servicePoint"], json!("Dine-in"));
    assert_eq!(rows[0]["table"], json!("Table 4"));
    assert_eq!(rows[0]["qty"], json!(5));
    assert_eq!(rows[0]["subtotalKobo"], json!(20_000));
    assert_eq!(rows[0]["depositKobo"], json!(20_000));
    assert_eq!(rows[0]["utilisedKobo"], json!(20_000));
    assert_eq!(rows[0]["osKobo"], json!(0));
    assert_eq!(rows[0]["salesPerson"], json!("Manager One"));
    assert_eq!(res["totals"]["revenueKobo"], json!(20_000));
    assert_eq!(res["totals"]["unitsSold"], json!(5));
    let rec = res["reconciliation"].clone();
    assert_eq!(rec["receivedKobo"], json!(20_000));
    assert_eq!(rec["cashKobo"], json!(20_000));
    assert_eq!(rec["posKobo"], json!(0));
    assert_eq!(rec["netIncomeKobo"], json!(20_000));

    // The bar reads only the bar's receipts; the partially paid one owes.
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = daily_sales_analysis_impl(&conn, json!({ "division": "bar", "day": day }), mgr).expect("dsa");
    let rows = res["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["receiptNo"], json!(bno));
    assert_eq!(rows[0]["depositKobo"], json!(50_000));
    assert_eq!(rows[0]["utilisedKobo"], json!(50_000));
    assert_eq!(rows[0]["osKobo"], json!(50_000));
    assert_eq!(res["reconciliation"]["posKobo"], json!(50_000));
    assert_eq!(res["reconciliation"]["cashKobo"], json!(0));
}

#[test]
fn a_voided_receipt_leaves_the_report() {
    let mut conn = db();
    license(&mut conn);
    let ritem = item(&mut conn, "Jollof rice", "restaurant", 4_000, 0, json!(null));
    let (rd, _) = docket(&mut conn, "restaurant", "dine_in", "Table 2");
    line(&mut conn, &rd, &ritem, "Jollof rice", 4_000, 2);
    pay(&mut conn, &rd, "cash", 8_000);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    pos_docket_void_impl(&mut conn, rd, "wrong table".to_string(), mgr).expect("void");
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = daily_sales_analysis_impl(&conn, json!({ "division": "restaurant", "day": today() }), mgr).expect("dsa");
    assert_eq!(res["rows"].as_array().unwrap().len(), 0);
    assert_eq!(res["totals"]["revenueKobo"], json!(0));
}

#[test]
fn an_uncovered_month_is_refused() {
    let conn = db();
    seed(&conn);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let err = daily_sales_analysis_impl(&conn, json!({ "division": "bar", "day": today() }), mgr.clone()).unwrap_err();
    assert!(err.contains("subscription does not cover"), "{err}");
    let err = stock_analysis_impl(&conn, json!({ "division": "bar", "day": today() }), mgr).unwrap_err();
    assert!(err.contains("subscription does not cover"), "{err}");
}

// ---- Correction list #5 item 7: quantities and the stock keeper ----

#[test]
fn quantities_derive_from_the_ledger_and_the_sold_lines() {
    let mut conn = db();
    license(&mut conn);
    let id = item(&mut conn, "Jollof rice", "restaurant", 4_000, 5, json!(null));
    let day = today();

    // The stock keeper sees the item untracked: nobody has stocked or sold it.
    let keeper = issue_session(&conn, "storeman", 1).unwrap();
    let rows = stock_quantities_list_impl(&conn, keeper.clone()).expect("quantities list");
    let row = rows.as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(row["qty"], json!(0));
    assert_eq!(row["tracked"], json!(false));

    stock(&mut conn, &id, &day, 10, "opening");
    // The stock keeper issues stock out; a waiter may not feed the ledger.
    let issue = stock_entry_add_impl(&mut conn, json!({ "menuItemId": id, "day": day, "qty": -4, "reason": "issued" }), keeper.clone()).expect("the keeper issues");
    assert_eq!(issue["id"].as_str().is_some(), true);
    let waiter = issue_session(&conn, "waiter1", 1).unwrap();
    let refused = stock_entry_add_impl(&mut conn, json!({ "menuItemId": id, "day": day, "qty": 5, "reason": "new_stock" }), waiter.clone());
    assert!(refused.is_err(), "a waiter must not feed the stock ledger");

    // Sold lines drain the count without their own ledger row.
    let (did, _) = docket(&mut conn, "restaurant", "dine_in", "Table 4");
    line(&mut conn, &did, &id, "Jollof rice", 4_000, 2);
    let rows = stock_quantities_list_impl(&conn, keeper.clone()).expect("quantities list");
    let row = rows.as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(row["qty"], json!(4));
    assert_eq!(row["tracked"], json!(true));

    // The keeper cannot issue more than the store holds.
    let over = stock_entry_add_impl(&mut conn, json!({ "menuItemId": id, "day": day, "qty": -5, "reason": "issued" }), keeper.clone());
    let msg = over.err().unwrap_or_default();
    assert!(msg.contains("does not hold"), "over-issue refused, got: {msg}");

    // The menu management list carries the same derived count.
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let items = menu_items_list_impl(&conn, mgr).expect("menu list");
    let mrow = items.as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(mrow["qty"], json!(4));
    assert_eq!(mrow["tracked"], json!(true));
}

#[test]
fn the_daily_stock_analysis_counts_issued_out() {
    let mut conn = db();
    license(&mut conn);
    let id = item(&mut conn, "Star beer", "bar", 1_500, 10, json!(null));
    let day = today();
    stock(&mut conn, &id, &day, 10, "opening");
    stock(&mut conn, &id, &day, -4, "issued");
    let (did, _) = docket(&mut conn, "bar", "dine_in", "");
    line(&mut conn, &did, &id, "Star beer", 1_500, 2);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let res = stock_analysis_impl(&conn, json!({ "division": "bar", "day": day }), mgr).expect("analysis");
    let row = res["rows"].as_array().unwrap().iter().find(|r| r["id"] == json!(id)).unwrap().clone();
    assert_eq!(row["opening"], json!(10));
    assert_eq!(row["exception"], json!(-4));
    assert_eq!(row["sold"], json!(2));
    assert_eq!(row["closing"], json!(4));
}
