//! Benedict's verification standard (Dec 15 2026): a database created by each
//! older build must migrate cleanly, and after migrating, every backend
//! command the screens use must run against it. The fixtures in
//! tests/fixtures are the real schemas of schema vintages 4, 5 and 6, lifted
//! verbatim from those builds in git history, so these tests exercise the
//! exact databases an older install would carry, not a hand-waved stand-in.

use macsuite_core::desk::{
    booking_cancel_impl, booking_change_room_impl, booking_check_in_impl, booking_check_out_impl,
    booking_create_impl, booking_extend_impl, booking_get_impl, booking_move_impl,
    bookings_list_impl, chart_ledger_impl, charge_add_impl, charge_delete_impl,
    desk_autoclose_impl, guest_add_impl, guest_get_impl, guest_match_impl, guest_update_impl,
    guests_list_impl, housekeeping_assign_impl, housekeeping_create_impl, housekeeping_list_impl,
    housekeeping_set_status_impl, keycard_deactivate_impl, keycards_list_impl, payment_forfeit_impl, payment_record_impl, payments_list_impl,
    profile_update_impl, rack_grid_impl, room_set_state_impl, rooms_board_impl,
};
use macsuite_core::accounting::{accounting_kpis_impl, accounting_kpis_occupancy_days_impl, accounting_reconciliation_impl, credit_collection_add_impl, credit_sale_add_impl, credit_sale_list_impl, expenditure_add_impl, expenditure_list_impl, profit_and_loss_impl, profit_and_loss_year_impl};
use macsuite_core::db::{ensure_a_manager, license_accept_impl, license_generate_impl, org_add_impl, org_list_impl, org_update_impl};
use macsuite_core::{staff_add_impl, staff_update_impl};
use macsuite_core::{
    dashboard_stats_impl, db_info_impl, issue_session, lagos_today, login_impl, memo_add_impl,
    memo_list_impl, memo_save_impl, menu_item_add_impl, menu_item_delete_impl, menu_items_list_impl,
    open_in_memory, prefs_get_impl, prefs_set_impl, profile_get_impl,
    rooms_list_impl, room_types_list_impl, setup_get_state_impl, staff_list_impl, Db,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// A date `offset` days from today (Lagos), so the tests never rot with the calendar.
fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap() + chrono::Duration::days(offset)).to_string()
}

// ---- Older-build databases: migrate, keep data, then run everything ----

fn vintage_path(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("macsuite-vintage-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("macsuite.db")
}

/// A database exactly as an older build left it on disk.
fn make_vintage(label: &str, version: &str, sql: &str) -> std::path::PathBuf {
    let path = vintage_path(&format!("{}-{}", label, version));
    let _ = std::fs::remove_file(&path);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(sql).unwrap();
    conn.execute("INSERT INTO meta (key, value) VALUES ('schema_version', ?1)", params![version]).unwrap();
    // A guest written by the older build, in that build's own column set.
    conn.execute(
        "INSERT INTO guests (id, full_name, phone, email, address, id_type, id_number, notes, created_at)
         VALUES ('g-legacy', 'Legacy Guest', '08011111111', '', '', '', '', 'returning guest', '2026-11-01T09:00:00Z')",
        [],
    ).unwrap();
    drop(conn);
    path
}

fn assert_migrated_columns(conn: &Connection) {
    for (table, col) in [
        ("guests", "gender"), ("guests", "state"), ("guests", "country"), ("guests", "vip"), ("guests", "preferences"),
        ("hotel_profile", "logo_data_url"), ("hotel_profile", "bank_name"), ("hotel_profile", "bank_account_name"),
        ("hotel_profile", "bank_account_number"), ("hotel_profile", "rc_number"), ("hotel_profile", "director_email"),
        ("hotel_profile", "manager_signature"), ("hotel_profile", "hotel_stamp"), ("charges", "created_at"),
    ] {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM pragma_table_info('{}') WHERE name = '{}'", table, col), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "after migration {}.{} must exist", table, col);
    }
}

#[test]
fn every_older_build_database_migrates_and_keeps_its_data() {
    for (version, sql) in [
        ("4", include_str!("fixtures/schema_v4.sql")),
        ("5", include_str!("fixtures/schema_v5.sql")),
        ("6", include_str!("fixtures/schema_v6.sql")),
        // The build the POS tables joined after (schema 7): lifted verbatim
        // from git history at the last commit that shipped version 7.
        ("7", include_str!("fixtures/schema_v7.sql")),
    ] {
        let path = make_vintage("mig", version, sql);
        let db = Db::open(&path).expect("an older-build database migrates on open");
        let conn = db.0.lock().unwrap();
        let v: String = conn.query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "15", "vintage {} must migrate to the current schema", version);
        assert_migrated_columns(&conn);
        let (name, vip, country): (String, i64, String) = conn
            .query_row("SELECT full_name, vip, country FROM guests WHERE id = 'g-legacy'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!(name, "Legacy Guest", "the older build's guest must survive the migration");
        assert_eq!(vip, 0, "new columns take their defaults, data is preserved");
        assert_eq!(country, "Nigeria");
        drop(conn);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}

#[test]
fn pre_foundation_database_is_set_aside_never_deleted() {
    let path = vintage_path("pre");
    let _ = std::fs::remove_file(&path);
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE guests (id INTEGER PRIMARY KEY, full_name TEXT);
             INSERT INTO guests (id, full_name) VALUES (1, 'Old Guest');",
        ).unwrap();
    }
    let db = Db::open(&path).expect("a pre-foundation database opens");
    {
        let conn = db.0.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM guests", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "a pre-foundation database starts clean, by design");
    }
    drop(db);
    let siblings: Vec<String> = std::fs::read_dir(path.parent().unwrap()).unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
        .collect();
    assert!(
        siblings.iter().any(|f| f.starts_with("macsuite.db-legacy-")),
        "the pre-foundation file is renamed aside, never deleted: {:?}",
        siblings
    );
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

// ---- Every backend command the screens use, on a migrated older-build database ----

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Standard',19250,'2026-12-14T00:00:00Z','node1')", []).unwrap();
    for (rid, num) in [("r101", "101"), ("r102", "102"), ("r201", "201")] {
        conn.execute("INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES (?1, ?2, 't1', 'ready', '2026-12-14T00:00:00Z', 'node1')", params![rid, num]).unwrap();
    }
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('sh1','Room Care','roomcare','Housekeeping','x','2026-12-14T00:00:00Z')", []).unwrap();
    // The subscription gate (correction item 2) must not block the sweep
    // or the accountant: the test hotel carries an accounting license
    // accepted long ago, perpetual, so every month of the books is covered.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
}

fn booking_room_of(conn: &Connection, booking_id: &str) -> String {
    conn.query_row(
        "SELECT id FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NULL",
        params![booking_id], |r| r.get(0),
    ).unwrap()
}

/// Calls every command the screens use. Assertions stay on shape: the audit
/// tests already own the behavioural rules; this sweep proves the commands
/// themselves run end to end on a database an older build created.
fn sweep(conn: &mut Connection) {
    let today = lagos_today();
    let tok = issue_session(conn, "manager", 1).expect("session issues");
    // This sweep exercises every command, so the actor carries the
    // Administrator role: rates and menu prices are the Administrator's now.
    conn.execute("UPDATE staff SET role = 'Administrator' WHERE username = 'manager'", []).unwrap();

    // The license gate (Benedict, Dec 19 2026): bookings and reservations
    // sit behind the accommodation license, so the sweep activates the
    // full code set first, exactly the way a real install does: the
    // Developer generates the code and the Administrator accepts it.
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('sdev','Developer One','developer','Developer','x','2026-12-14T00:00:00Z')", []).unwrap();
    let dev_tok = issue_session(conn, "developer", 1).expect("developer session");
    let gen = license_generate_impl(conn, json!({"modules": ["accommodation", "restaurant", "bar", "laundry"], "expiresAt": ""}), dev_tok)
        .expect("the sweep generates the license code");
    license_accept_impl(conn, json!({"code": gen["code"].as_str().unwrap()}), tok.clone())
        .expect("the sweep accepts the license code");

    // Software, session and hotel setup
    let st = setup_get_state_impl(conn).unwrap();
    assert_eq!(st["setup_complete"], json!(true));
    let lg = login_impl(conn, "manager".into(), "wrongpass".into()).unwrap();
    assert_eq!(lg["ok"], json!(false), "a wrong password is refused, not crashed");
    let prof = profile_get_impl(conn).unwrap();
    assert_eq!(prof["hotelName"], json!("Test Hotel"));
    profile_update_impl(conn, json!({"hotelName": "Test Hotel", "phone": "08099999999", "address": "12 Emergency Road, Gombe"}), tok.clone()).expect("profile saves");
    assert_eq!(prefs_get_impl(conn, "manager".into()).unwrap()["mode"], json!("system"));
    prefs_set_impl(conn, "manager".into(), "mode".into(), "dark".into()).unwrap();
    assert_eq!(prefs_get_impl(conn, "manager".into()).unwrap()["mode"], json!("dark"));
    assert!(dashboard_stats_impl(conn).unwrap().is_object());
    assert!(!rooms_list_impl(conn).unwrap().as_array().unwrap().is_empty());
    assert!(!room_types_list_impl(conn).unwrap().as_array().unwrap().is_empty());
    assert!(!staff_list_impl(conn, "Developer").unwrap().as_array().unwrap().is_empty());
    memo_add_impl(conn, "handover note".into(), tok.clone()).unwrap();
    assert_eq!(memo_list_impl(conn).unwrap().as_array().unwrap().len(), 1);

    // Guests
    assert!(guests_list_impl(conn, "".into()).unwrap().is_array());
    let g = guest_add_impl(conn, json!({"fullName": "Ada Obi", "phone": "08022222222", "idType": "NIN", "idNumber": "12345678901"}), tok.clone()).unwrap();
    assert_eq!(g["matched"], json!(false));
    let gid = g["id"].as_str().unwrap().to_string();
    let m = guest_match_impl(conn, "08022222222".into(), "".into()).unwrap();
    assert!(!m.is_null());
    guest_get_impl(conn, gid.clone()).unwrap();
    guest_update_impl(conn, json!({"id": gid, "fullName": "Ada Obi", "notes": "late arrival"}), tok.clone()).unwrap();

    // Booking lifecycle
    let b1 = booking_create_impl(conn, json!({
        "checkIn": day(2), "checkOut": day(4), "source": "reservation",
        "rooms": [{"roomId": "r101"}],
        "guest": {"fullName": "Ada Obi", "phone": "08022222222"}, "checkInNow": false
    }), tok.clone()).unwrap()["id"].as_str().unwrap().to_string();
    // A reservation dated ahead does not sit on the today list (date
    // discipline, Benedict Dec 19 2026); the checked-in stay below does.
    let det = booking_get_impl(conn, b1.clone()).unwrap();
    assert!(det["rooms"].as_array().unwrap().len() >= 1);
    booking_extend_impl(conn, b1.clone(), day(3), tok.clone()).expect("extend while reserved");
    booking_move_impl(conn, b1.clone(), day(5), Some("r101".into()), Some("r102".into()), tok.clone()).expect("move to another room");
    booking_change_room_impl(conn, b1.clone(), booking_room_of(conn, &b1), "r101".into(), tok.clone()).expect("room change back");

    // A second stay runs the whole in-house flow: check in, pay, charge, out.
    let b2 = booking_create_impl(conn, json!({
        "checkIn": day(1), "checkOut": day(3), "source": "walk_in",
        "rooms": [{"roomId": "r102"}],
        "guest": {"fullName": "Ada Obi", "phone": "08022222222"}, "checkInNow": false
    }), tok.clone()).unwrap()["id"].as_str().unwrap().to_string();
    // A late arrival (date discipline, Benedict Dec 19 2026): the walk
    // repairs the record the way real data looks — an arrival the desk once
    // backdated — then checks in, so the stay is stamped today and its past
    // nights leave the calendar.
    conn.execute("UPDATE bookings SET check_in = ?2, nights = 4 WHERE id = ?1", params![b2, day(-1)]).unwrap();
    for off in [-1i64, 0] {
        conn.execute(
            "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, 'r102', ?3, '2026-12-19T00:00:00Z', 'local')",
            params![format!("late{}", off), b2, day(off)],
        )
        .unwrap();
    }
    booking_check_in_impl(conn, b2.clone(), tok.clone()).expect("check in");
    assert!(keycards_list_impl(conn).unwrap().as_array().unwrap().is_empty(), "manual-key hotels issue no cards");
    assert!(!bookings_list_impl(conn, "".into(), "".into()).unwrap().as_array().unwrap().is_empty(),
        "the checked-in stay shows on today's list");
    payments_list_impl(conn, json!({}), tok.clone());
    expenditure_add_impl(conn, json!({
        "department": "Housekeeping", "category": "Cleaning Materials",
        "description": "coverage spend", "approvedBy": "manager",
        "items": [{ "description": "Detergent", "unit": "Bucket", "qty": 2, "unitCostKobo": 3500 }]
    }), tok.clone()).expect("expenditure posts on a migrated database");
    assert!(expenditure_list_impl(conn, json!({}), tok.clone()).unwrap()["entries"].as_array().unwrap().len() >= 1);

    // Credit sales (audit stage 6): post a sale, collect part of it, refuse
    // a collection larger than the outstanding.
    credit_sale_add_impl(conn, json!({
        "organisation": "Sunny Motors", "description": "Hall hire on credit", "amountKobo": 5_000i64
    }), tok.clone()).expect("credit sale posts on a migrated database");
    let credit = credit_sale_list_impl(conn, json!({}), tok.clone()).unwrap();
    let csid = credit["entries"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(credit["entries"][0]["outstandingKobo"].as_i64(), Some(5_000));
    credit_collection_add_impl(conn, json!({ "saleId": csid, "amountKobo": 2_000i64, "method": "cash" }), tok.clone())
        .expect("collection posts on a migrated database");
    assert!(credit_collection_add_impl(conn, json!({ "saleId": csid, "amountKobo": 4_000i64, "method": "cash" }), tok.clone()).is_err(),
        "a collection cannot exceed the outstanding");
    let credit2 = credit_sale_list_impl(conn, json!({}), tok.clone()).unwrap();
    assert_eq!(credit2["entries"][0]["outstandingKobo"].as_i64(), Some(3_000));
    assert!(profit_and_loss_impl(conn, json!({}), tok.clone()).unwrap().is_object(), "the P&L reads on a migrated database");
    assert!(
        profit_and_loss_year_impl(conn, json!({}), tok.clone()).unwrap()["months"].as_array().map(|a| a.len() == 12).unwrap_or(false),
        "the P&L year reads twelve cards on a migrated database"
    );
    assert!(accounting_kpis_impl(conn, json!({}), tok.clone()).unwrap().is_object(), "the KPIs read on a migrated database");
    assert!(
        accounting_kpis_occupancy_days_impl(conn, json!({}), tok.clone()).unwrap()["days"].as_array().map(|a| a.len() == 30).unwrap_or(false),
        "the daily occupancy read returns thirty days on a migrated database"
    );
    assert!(accounting_reconciliation_impl(conn, json!({}), tok.clone()).unwrap().is_object(), "the reconciliation reads on a migrated database");
    let new_staff = staff_add_impl(conn, json!({
        "fullName": "Coverage Staff", "username": "coverage_staff", "role": "Reception", "password": "secret1"
    }), tok.clone()).expect("staff_add runs on a migrated database");
    let sid = new_staff["id"].as_str().unwrap().to_string();
    assert!(staff_update_impl(conn, json!({ "id": sid, "fullName": "Coverage Staff Renamed" }), tok.clone())
        .is_ok(), "staff_update runs on a migrated database");
    let new_org = org_add_impl(conn, json!({
        "name": "Coverage Corp", "discountRate": 5
    }), tok.clone()).expect("org_add runs on a migrated database");
    let oid = new_org["id"].as_str().unwrap().to_string();
    assert!(org_update_impl(conn, json!({ "id": oid, "name": "Coverage Corp Renamed", "discountRate": 7 }), tok.clone())
        .is_ok(), "org_update runs on a migrated database");
    assert!(org_list_impl(conn).is_ok(), "org_list runs on a migrated database");
    payment_record_impl(conn, json!({
        "bookingId": b2, "category": "deposit", "method": "cash", "amountKobo": 10000,
        "details": "", "paidAt": format!("{}T10:00:00Z", today)
    }), tok.clone()).expect("payment records");
    // A deposit on a future arrival cannot forfeit: the 12:00 checkout has
    // not passed yet (audit stage 7).
    let fdep = payment_record_impl(conn, json!({
        "bookingId": b1, "category": "deposit", "method": "cash", "amountKobo": 2000,
        "details": "", "paidAt": format!("{}T10:00:00Z", today)
    }), tok.clone()).unwrap()["id"].as_str().unwrap().to_string();
    assert!(payment_forfeit_impl(conn, json!({ "paymentId": fdep }), tok.clone()).is_err(),
        "the arrival's 12:00 checkout has not passed");
    charge_add_impl(conn, json!({"bookingId": b2, "category": "bar", "amountKobo": 500, "description": "coke"}), tok.clone()).expect("charge posts");
    let det = booking_get_impl(conn, b2.clone()).unwrap();
    assert_eq!(det["payments"].as_array().unwrap().len(), 1, "the payment shows on the stay");
    assert_eq!(det["charges"].as_array().unwrap().len(), 1, "the charge shows on the stay");
    let cid = det["charges"][0]["id"].as_str().unwrap().to_string();
    charge_delete_impl(conn, cid, tok.clone()).expect("charge delete");
    assert_eq!(booking_get_impl(conn, b2.clone()).unwrap()["charges"].as_array().unwrap().len(), 0);
    booking_check_out_impl(conn, b2.clone(), tok.clone()).expect("check out");
    // The chart ledger lists in-house AND departed stays by design; what
    // checkout changes is the stay's status, not its presence.
    let ledger = chart_ledger_impl(conn).unwrap().as_array().unwrap().clone();
    assert_eq!(ledger.len(), 1, "the departed stay stays listed in the chart ledger");
    assert_eq!(ledger[0]["id"].as_str().unwrap(), b2, "the departed stay is the one just checked out");
    assert_eq!(ledger[0]["status"].as_str().unwrap(), "checked_out", "it shows as checked_out in the ledger");

    // Menu items power the Add-charge dropdown
    assert!(menu_items_list_impl(conn, tok.clone()).unwrap().as_array().unwrap().is_empty());
    let it = menu_item_add_impl(conn, json!({"name": "Jollof rice", "category": "restaurant", "priceKobo": 400000}), tok.clone()).expect("manager adds a menu item");
    assert_eq!(it["priceKobo"], json!(400000));
    assert_eq!(menu_items_list_impl(conn, tok.clone()).unwrap().as_array().unwrap().len(), 1);
    menu_item_add_impl(conn, json!({"name": "Jollof rice", "category": "restaurant", "priceKobo": 450000}), tok.clone()).expect("re-adding updates the price");
    assert_eq!(menu_items_list_impl(conn, tok.clone()).unwrap().as_array().unwrap().len(), 1, "the same item in the same category updates instead of duplicating");
    menu_item_delete_impl(conn, it["id"].as_str().unwrap().to_string(), tok.clone()).expect("item delete");
    assert_eq!(menu_items_list_impl(conn, tok.clone()).unwrap().as_array().unwrap().len(), 0);

    // Rooms, rack and housekeeping
    room_set_state_impl(conn, "r201".into(), "out_of_order".into(), tok.clone()).expect("room state");
    rooms_board_impl(conn).unwrap();
    rack_grid_impl(conn, today.clone(), 7).unwrap();
    let hk = housekeeping_list_impl(conn).unwrap();
    let tasks = hk.as_array().unwrap();
    assert!(!tasks.is_empty(), "check-out opens a clean task");
    let tid = tasks[0]["id"].as_str().unwrap().to_string();
    housekeeping_assign_impl(conn, tid.clone(), "sh1".into(), tok.clone()).expect("assign to housekeeping staff");
    let wrong_pool = housekeeping_assign_impl(conn, tid.clone(), "s2".into(), tok.clone());
    assert!(wrong_pool.is_err(), "assigning outside the housekeeping roster must refuse");
    housekeeping_set_status_impl(conn, tid.clone(), "in_progress".into(), tok.clone()).expect("start");
    housekeeping_set_status_impl(conn, tid.clone(), "done".into(), tok.clone()).expect("done returns the room to service");
    housekeeping_create_impl(conn, json!({"roomId": "r101", "task": "maintenance", "notes": "AC check"}), tok.clone()).expect("create task");

    // Cancellation and auto-close
    let b3 = booking_create_impl(conn, json!({
        "checkIn": day(9), "checkOut": day(11), "source": "reservation",
        "rooms": [{"roomId": "r101"}],
        "guest": {"fullName": "Ada Obi", "phone": "08022222222"}, "checkInNow": false
    }), tok.clone()).unwrap()["id"].as_str().unwrap().to_string();
    booking_cancel_impl(conn, b3, tok.clone()).expect("cancel reservation");
    desk_autoclose_impl(conn).expect("auto-close runs");

    // Keycards work for smart-door hotels too: a hand-issued card deactivates.
    conn.execute(
        "INSERT INTO keycards (id, booking_id, room_id, card_code, vendor, status, expires_at, issued_at)
         VALUES ('k1', ?1, 'r102', 'C-TEST-1', 'manual', 'active', '', '')",
        params![b2],
    ).unwrap();
    keycard_deactivate_impl(conn, "k1".into(), tok.clone()).expect("keycard deactivates");

    // Diagnostics
    let info = db_info_impl(conn).unwrap();
    assert_eq!(info["schema_version"], json!("15"));
    assert!(info["node_id"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
}

#[test]
fn every_command_runs_on_a_migrated_older_build_database() {
    let path = make_vintage("cmds", "4", include_str!("fixtures/schema_v4.sql"));
    let mut db = Db::open(&path).expect("the older database migrates");
    {
        let conn = db.0.lock().unwrap();
        seed(&conn);
    }
    {
        let mut conn = db.0.lock().unwrap();
        sweep(&mut conn);
    }
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn every_command_runs_on_a_fresh_database_too() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    sweep(&mut conn);
}

#[test]
fn menu_item_prices_are_manager_only() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let tok = issue_session(&conn, "reception", 1).expect("session");
    let err = menu_item_add_impl(&mut conn, json!({"name": "Shawarma", "category": "restaurant", "priceKobo": 300000}), tok).unwrap_err();
    assert!(err.contains("not allowed"), "got: {err}");
}

// ---- Benedict's privilege map (Dec 16 2026) ----
// The receptionist rides the rack through the payment records and reads no
// ledger; the accountant reads and posts the books and keeps the
// organisation; only a manager touches staff accounts or hotel config.

fn seed_roles(conn: &Connection) {
    seed(conn);
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('sa1','Accountant One','acct','Accountant','x','2026-12-16T00:00:00Z')", []).unwrap();
}

#[test]
fn accountant_reads_and_posts_the_books_but_never_administers() {
    let mut conn = open_in_memory().expect("test database opens");
    seed_roles(&conn);
    let tok = issue_session(&conn, "acct", 1).expect("accountant session");
    expenditure_list_impl(&conn, json!({}), tok.clone()).expect("the accountant reads the expenditure ledger");
    expenditure_add_impl(&mut conn, json!({
        "department": "Housekeeping", "category": "Cleaning Materials",
        "description": "accountant post", "approvedBy": "acct",
        "items": [{ "description": "Detergent", "unit": "Bucket", "qty": 2, "unitCostKobo": 3500 }]
    }), tok.clone()).expect("the accountant posts expenditure");
    org_add_impl(&mut conn, json!({ "name": "Acct Corp", "discountRate": 5 }), tok.clone())
        .expect("the accountant keeps the organisations");
    assert!(staff_add_impl(&mut conn, json!({
        "fullName": "Nope", "username": "nope1", "role": "Reception", "password": "secret1"
    }), tok.clone()).is_err(), "only a manager creates staff accounts");
    assert!(menu_item_add_impl(&mut conn, json!({ "name": "Nope", "priceKobo": 100 }), tok)
        .is_err(), "hotel configuration stays with the manager");
}

#[test]
fn receptionist_rides_the_rack_and_reads_no_ledger() {
    let mut conn = open_in_memory().expect("test database opens");
    seed_roles(&conn);
    let tok = issue_session(&conn, "reception", 1).expect("reception session");
    assert!(expenditure_list_impl(&conn, json!({}), tok.clone()).is_err(), "a receptionist reads no ledger");
    assert!(expenditure_add_impl(&mut conn, json!({
        "department": "Front Desk", "category": "Stationery",
        "description": "nope", "approvedBy": "reception",
        "items": []
    }), tok.clone()).is_err(), "a receptionist posts no expenditure");
    assert!(org_add_impl(&mut conn, json!({ "name": "Nope Corp", "discountRate": 5 }), tok.clone()).is_err(), "a receptionist keeps no organisations");
    assert!(staff_add_impl(&mut conn, json!({
        "fullName": "Nope", "username": "nope2", "role": "Reception", "password": "secret1"
    }), tok.clone()).is_err(), "a receptionist creates no staff accounts");
    // The desk is still theirs: the rack and the payment records.
    rooms_board_impl(&conn).expect("the receptionist still opens the rack");
    payments_list_impl(&conn, json!({}), tok).expect("the receptionist sees the payment records");
}

#[test]
fn a_database_without_a_manager_gets_its_oldest_account_promoted() {
    let conn = open_in_memory().expect("test database opens");
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('d1','Desk One','desk1','Reception','x','2026-12-01T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('d2','Desk Two','desk2','Reception','x','2026-12-05T00:00:00Z')", []).unwrap();
    ensure_a_manager(&conn).expect("the promotion runs");
    let promoted: String = conn.query_row("SELECT role FROM staff WHERE username = 'desk1'", [], |r| r.get(0)).unwrap();
    assert_eq!(promoted, "Manager", "the oldest account is promoted when no active manager exists");
    let other: String = conn.query_row("SELECT role FROM staff WHERE username = 'desk2'", [], |r| r.get(0)).unwrap();
    assert_eq!(other, "Reception", "only the oldest account is promoted");
    // A database that already has a manager is left alone.
    let conn2 = open_in_memory().expect("test database opens");
    conn2.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('m1','The Manager','mgr1','Manager','x','2026-12-10T00:00:00Z')", []).unwrap();
    conn2.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('r1','The Desk','rec1','Reception','x','2026-12-01T00:00:00Z')", []).unwrap();
    ensure_a_manager(&conn2).expect("the check runs");
    let kept: String = conn2.query_row("SELECT role FROM staff WHERE username = 'rec1'", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, "Reception", "a database with a manager needs no promotion");
}

/// Correction list #4 item 6 (Benedict, Dec 16 2026), restated by list #5
/// item 2: the desk memo is a list of published entries, newest first. A
/// save appends, the author comes from the signed-in session, and only desk
/// roles write it.
#[test]
fn desk_memo_records_its_entries_and_gates_its_roles() {
    let conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    memo_save_impl(&conn, mgr.clone(), "handover: run the generator".into()).unwrap();
    let first = memo_list_impl(&conn).unwrap();
    assert_eq!(first.as_array().unwrap().len(), 1);
    assert_eq!(first[0]["body"], json!("handover: run the generator"));
    assert_eq!(first[0]["author"], json!("Manager One"));
    // A second save appends its own entry, newest first.
    let rec = issue_session(&conn, "reception", 1).unwrap();
    memo_save_impl(&conn, rec, "handover: generator fixed".into()).unwrap();
    let second = memo_list_impl(&conn).unwrap();
    assert_eq!(second.as_array().unwrap().len(), 2);
    assert_eq!(second[0]["body"], json!("handover: generator fixed"));
    assert_eq!(second[0]["author"], json!("Reception One"));
    assert_eq!(second[1]["body"], json!("handover: run the generator"));
    // Housekeeping and the service roles cannot write the desk memo:
    // the housekeeper's rack access is view-only and the service roles
    // never reach the rack.
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('hk1','Housekeeper One','housekeeper','Housekeeping','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('bt1','Bartender One','bartender','Bartender','x','2026-12-14T00:00:00Z')", []).unwrap();
    assert!(memo_save_impl(&conn, issue_session(&conn, "housekeeper", 1).unwrap(), "x".into()).is_err());
    assert!(memo_save_impl(&conn, issue_session(&conn, "bartender", 1).unwrap(), "x".into()).is_err());
    // The refused writes left the list untouched.
    let kept = memo_list_impl(&conn).unwrap();
    assert_eq!(kept.as_array().unwrap().len(), 2);
    assert_eq!(kept[0]["body"], json!("handover: generator fixed"));
}

// ---- Correction list #5 item 2: a memo is a record. Every save appends a
// new entry; the list reads newest first and each entry carries its author. ----

#[test]
fn memo_save_publishes_new_entries_newest_first() {
    let conn = open_in_memory().expect("test database opens");
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    let tok = issue_session(&conn, "manager", 1).expect("session issues");
    memo_save_impl(&conn, tok.clone(), "handover note".into()).expect("first memo publishes");
    memo_save_impl(&conn, tok, "second memo".into()).expect("second memo publishes");
    let rows = memo_list_impl(&conn).expect("the memo list reads");
    let arr = rows.as_array().unwrap();
    assert_eq!(arr.len(), 2, "both memos survive; nothing is overwritten");
    assert_eq!(arr[0]["body"].as_str(), Some("second memo"), "the list reads newest first");
    assert_eq!(arr[0]["author"].as_str(), Some("Manager One"), "the author resolves from the signed-in session");
    assert_eq!(arr[1]["body"].as_str(), Some("handover note"));
}
