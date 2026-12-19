//! The Restaurant/Bar POS stage-1 tests (Benedict's go-ahead, Dec 16 2026):
//! the docket lifecycle end to end, the folio posting an in-house docket
//! makes on save and re-save, the void reversing it, and the v7 to v8
//! migration an existing install runs when this build first opens its
//! database. Money assertions are integer kobo throughout.

use macsuite_core::db::{open_in_memory, Db};
use macsuite_core::pos::{
    docket_json, pos_docket_create_impl, pos_docket_item_add_impl, pos_docket_save_impl,
    pos_docket_set_discount_impl, pos_docket_void_impl, pos_dockets_list_impl,
    pos_payment_add_impl, pos_payments_list_impl, pos_service_points_impl,
};
use macsuite_core::db::issue_session;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

fn conn() -> Connection {
    let c = open_in_memory().unwrap();
    // A manager account for the session gate; the password never matters to
    // these tests because the session token is issued directly.
    c.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-01T00:00:00Z')",
        [],
    )
    .unwrap();
    // The license gate (Benedict, Dec 19 2026) must not block these tests:
    // a license accepted long ago, covering every module.
    c.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    c
}

fn count(c: &Connection, sql: &str, id: &str) -> i64 {
    c.query_row(sql, params![id], |r| r.get(0)).unwrap()
}

// ---- Walk-in dockets: items, totals, discount, payments ---------------------

#[test]
fn walk_in_lifecycle_totals_and_payments() {
    let mut c = conn();
    let tok = issue_session(&c, "manager", 1).unwrap();

    let d = pos_docket_create_impl(
        &mut c,
        json!({ "division": "restaurant", "customerType": "walk_in", "orderType": "dine_in", "guestName": "Mr. Adama" }),
        tok.clone(),
    )
    .unwrap();
    let id = d["id"].as_str().unwrap().to_string();
    assert!(d["docketNo"].as_str().unwrap().starts_with("POS-"));
    assert_eq!(d["receiptNo"].as_str().unwrap().starts_with("RCP-"), true);
    assert_eq!(d["status"].as_str().unwrap(), "open");

    // Two adds of the same menu item merge into one line of qty 2.
    pos_docket_item_add_impl(
        &mut c,
        json!({ "docketId": id, "menuItemId": "m-jollof", "name": "Jollof Rice", "unitKobo": 350_000, "qty": 1 }),
        tok.clone(),
    )
    .unwrap();
    let d = pos_docket_item_add_impl(
        &mut c,
        json!({ "docketId": id, "menuItemId": "m-jollof", "name": "Jollof Rice", "unitKobo": 350_000, "qty": 1 }),
        tok.clone(),
    )
    .unwrap();
    assert_eq!(d["items"].as_array().unwrap().len(), 1);
    assert_eq!(d["subtotalKobo"].as_i64().unwrap(), 700_000);
    assert_eq!(d["totalKobo"].as_i64().unwrap(), 700_000);
    assert_eq!(d["dueKobo"].as_i64().unwrap(), 700_000);

    // A ten percent discount is derived server-side, floored in kobo.
    let d = pos_docket_set_discount_impl(&mut c, json!({ "docketId": id, "pct": 10 }), tok.clone()).unwrap();
    assert_eq!(d["discountKobo"].as_i64().unwrap(), 70_000);
    assert_eq!(d["totalKobo"].as_i64().unwrap(), 630_000);

    // A payment above the balance due is refused, not pocketed as change.
    assert!(pos_payment_add_impl(&mut c, json!({ "docketId": id, "method": "cash", "amountKobo": 700_000 }), tok.clone()).is_err());

    let d = pos_payment_add_impl(&mut c, json!({ "docketId": id, "method": "cash", "amountKobo": 300_000 }), tok.clone()).unwrap();
    assert_eq!(d["status"].as_str().unwrap(), "open");
    assert_eq!(d["paidKobo"].as_i64().unwrap(), 300_000);
    assert_eq!(d["dueKobo"].as_i64().unwrap(), 330_000);

    // Saving a walk-in docket posts nothing to any folio.
    pos_docket_save_impl(&mut c, id.clone(), tok.clone()).unwrap();
    let charges: i64 = c.query_row("SELECT COUNT(*) FROM charges", [], |r| r.get(0)).unwrap();
    assert_eq!(charges, 0);

    let d = pos_payment_add_impl(&mut c, json!({ "docketId": id, "method": "pos", "amountKobo": 330_000 }), tok.clone()).unwrap();
    assert_eq!(d["status"].as_str().unwrap(), "paid");
    assert!(d["paidAt"].as_str().unwrap().len() > 0);

    // A settled docket takes no more payments, and a settled docket cannot
    // be edited either.
    assert!(pos_payment_add_impl(&mut c, json!({ "docketId": id, "method": "cash", "amountKobo": 100 }), tok.clone()).is_err());
    assert!(pos_docket_item_add_impl(&mut c, json!({ "docketId": id, "name": "Water", "unitKobo": 5_000, "qty": 1 }), tok.clone()).is_err());

    // The records list and the payments list both see it.
    let list = pos_dockets_list_impl(&c, json!({}), tok.clone()).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["itemCount"].as_i64().unwrap(), 1);
    assert_eq!(list[0]["paidKobo"].as_i64().unwrap(), 630_000);
    let pays = pos_payments_list_impl(&c, json!({}), tok.clone()).unwrap();
    assert_eq!(pays.as_array().unwrap().len(), 2);

    // The docket reads back whole from storage.
    let back = docket_json(&c, &id).unwrap();
    assert_eq!(back["items"].as_array().unwrap().len(), 1);
    assert_eq!(back["payments"].as_array().unwrap().len(), 2);
}

// ---- In-house dockets: the folio charge posts, re-posts, and voids ----------

#[test]
fn in_house_charge_posts_resaves_and_voids() {
    let mut c = conn();
    let tok = issue_session(&c, "manager", 1).unwrap();

    c.execute("INSERT INTO room_types (id, name, rate_kobo) VALUES ('rt1','Standard',5_000_000)", []).unwrap();
    c.execute("INSERT INTO rooms (id, number, type_id) VALUES ('r1','101','rt1')", []).unwrap();
    c.execute("INSERT INTO guests (id, full_name, phone) VALUES ('g1','Imrana Bello','08011111111')", []).unwrap();
    c.execute(
        "INSERT INTO bookings (id, code, guest_id, source, status, check_in, check_out, nights)
         VALUES ('b1','BK-0001','g1','walk_in','checked_in','2026-12-15','2026-12-17',2)",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo) VALUES ('br1','b1','r1',5_000_000)", []).unwrap();

    let points = pos_service_points_impl(&c).unwrap();
    assert_eq!(points.as_array().unwrap().len(), 1);
    assert_eq!(points[0]["roomNumber"].as_str().unwrap(), "101");

    let d = pos_docket_create_impl(
        &mut c,
        json!({ "division": "bar", "customerType": "in_house", "orderType": "room_service", "bookingId": "b1", "roomId": "r1" }),
        tok.clone(),
    )
    .unwrap();
    let id = d["id"].as_str().unwrap().to_string();
    assert_eq!(d["guestName"].as_str().unwrap(), "Imrana Bello");
    assert_eq!(d["roomNumber"].as_str().unwrap(), "101");

    pos_docket_item_add_impl(&mut c, json!({ "docketId": id, "name": "Star Lager", "unitKobo": 150_000, "qty": 2 }), tok.clone()).unwrap();
    pos_docket_save_impl(&mut c, id.clone(), tok.clone()).unwrap();
    let n: i64 = c
        .query_row("SELECT COUNT(*) FROM charges WHERE deleted_at IS NULL AND booking_id = 'b1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
    let (cat, amt): (String, i64) = c
        .query_row("SELECT category, amount_kobo FROM charges WHERE booking_id = 'b1' AND deleted_at IS NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(cat, "bar");
    assert_eq!(amt, 300_000);

    // A change and re-save reverses the old line and posts a fresh one; the
    // charges ledger keeps both rows, one soft-deleted.
    pos_docket_item_add_impl(&mut c, json!({ "docketId": id, "name": "Malt", "unitKobo": 100_000, "qty": 1 }), tok.clone()).unwrap();
    pos_docket_save_impl(&mut c, id.clone(), tok.clone()).unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM charges WHERE booking_id = 'b1' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    let (amt, desc): (i64, String) = c
        .query_row("SELECT amount_kobo, description FROM charges WHERE booking_id = 'b1' AND deleted_at IS NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(amt, 400_000);
    assert!(desc.contains("POS "));
    let reversed: i64 = c.query_row("SELECT COUNT(*) FROM charges WHERE booking_id = 'b1' AND deleted_at IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(reversed, 1);

    // A void with a reason reverses the folio charge and freezes the docket.
    pos_docket_void_impl(&mut c, id.clone(), "Guest refused the order".into(), tok.clone()).unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM charges WHERE booking_id = 'b1' AND deleted_at IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    let d = docket_json(&c, &id).unwrap();
    assert_eq!(d["status"].as_str().unwrap(), "void");
    assert!(pos_docket_save_impl(&mut c, id.clone(), tok.clone()).is_err());
}

// ---- The migration an existing install runs ---------------------------------

#[test]
fn schema_v7_database_migrates_and_pos_tables_exist() {
    let dir = std::env::temp_dir().join(format!("macsuite-pos-mig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("m.db");
    let _ = std::fs::remove_file(&path);
    {
        let _db = Db::open(&path).unwrap();
    }
    {
        // Pretend this database came from the previous build.
        let c = Connection::open(&path).unwrap();
        c.execute("UPDATE meta SET value = '7' WHERE key = 'schema_version'", []).unwrap();
    }
    let _db = Db::open(&path).unwrap();
    let c = Connection::open(&path).unwrap();
    let v: String = c.query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0)).unwrap();
    assert_eq!(v, "15");
    let n: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('pos_dockets','pos_docket_items','pos_payments')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 3);
    // The pre-migration copy is kept aside, never deleted.
    let backups = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.unwrap().file_name().into_string().ok()).filter(|f| f.contains("backup")).count();
    assert!(backups >= 1);
}
