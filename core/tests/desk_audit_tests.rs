//! Integration tests for the audit defects (AUD-01, AUD-02, AUD-05, AUD-12)
//! and the surrounding desk workflow, run against a real SQLite database
//! (in memory, full production schema). Committed RED on purpose: the AUD
//! tests document the defects found in the Dec 14 audit and must fail until
//! their fixes land; the baseline tests must pass throughout.

use macsuite_core::desk::{
    booking_change_room_impl, booking_check_in_impl, booking_create_impl, booking_extend_impl, booking_get_impl,
    booking_move_impl, booking_row, charge_add_impl, checkout_in_tx, payment_record_impl,
    profile_update_impl, rooms_board_impl,
};
use macsuite_core::accounting::{expenditure_add_impl, reports_impl, sales_analysis_impl};
use macsuite_core::db::{org_add_impl, org_list_impl, org_update_impl};
use macsuite_core::{staff_add_impl, staff_update_impl};
use macsuite_core::pos::{pos_docket_create_impl, pos_docket_item_add_impl, pos_payment_add_impl};
use macsuite_core::{issue_session, lagos_today, open_in_memory, room_type_add_impl, setup_complete_impl};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    let conn = open_in_memory().expect("test database opens");
    // The subscription gate (correction item 2) must not block the audit
    // tests, which exercise the books on months before and after today:
    // every test database carries an accounting license accepted long ago,
    // perpetual.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn
}

fn seed(conn: &Connection) {
    // The subscription gate (correction item 2) must not block the audit
    // tests, which exercise the books on months before and after today:
    // an accounting license accepted long ago, perpetual, covers them.
    conn.execute("INSERT OR IGNORE INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn.execute("INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Standard',19250,'2026-12-14T00:00:00Z','node1')", []).unwrap();
    for (rid, num) in [("r101", "101"), ("r102", "102"), ("r201", "201")] {
        conn.execute("INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES (?1, ?2, 't1', 'ready', '2026-12-14T00:00:00Z', 'node1')", params![rid, num]).unwrap();
    }
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Accountant One','accountant','Accountant','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
}

/// A date `offset` days from today (Lagos), so the tests never rot with the calendar.
fn day(offset: i64) -> String {
    (chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap() + chrono::Duration::days(offset)).to_string()
}

fn make_booking(conn: &mut Connection, room: &str, check_in: &str, check_out: &str) -> String {
    // Date discipline (Benedict, Dec 19 2026): the command refuses a
    // reservation dated today or earlier, so the seed books strictly ahead
    // and then repairs the record to the historical dates the test asked
    // for, the way real data looks.
    let ci = chrono::NaiveDate::parse_from_str(check_in, "%Y-%m-%d").unwrap();
    let co = chrono::NaiveDate::parse_from_str(check_out, "%Y-%m-%d").unwrap();
    let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
    let span = (co - ci).num_days();
    let seeded_in = if ci > today {
        ci
    } else {
        static SEED_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let slot = SEED_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as i64;
        today + chrono::Duration::days(30 + 14 * slot)
    };
    let seeded_out = seeded_in + chrono::Duration::days(span);
    let payload = json!({
        "checkIn": seeded_in.to_string(), "checkOut": seeded_out.to_string(), "source": "reservation",
        "rooms": [{"roomId": room}],
        "guest": {"fullName": "Test Guest", "phone": "08000000001"},
        "checkInNow": false
    });
    let tok = session(conn, "manager");
    let res = booking_create_impl(conn, payload, tok).expect("booking seeds");
    let id = res["id"].as_str().unwrap().to_string();
    if seeded_in != ci {
        conn.execute("DELETE FROM booking_nights WHERE booking_id = ?1", params![id]).unwrap();
        conn.execute(
            "UPDATE bookings SET check_in = ?2, check_out = ?3, nights = ?4 WHERE id = ?1",
            params![id, check_in, check_out, span],
        )
        .unwrap();
        for i in 0..span {
            conn.execute(
                "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, '2026-12-19T00:00:00Z', 'local')",
                params![format!("{}-seed{}", id, i), id, room, (ci + chrono::Duration::days(i)).to_string()],
            )
            .unwrap();
        }
    }
    id
}

/// A real backend-issued session for a seeded staff account.
fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn live_nights(conn: &Connection, booking_id: &str) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT date FROM booking_nights WHERE booking_id = ?1 AND deleted_at IS NULL ORDER BY date").unwrap();
    stmt.query_map(params![booking_id], |r| r.get::<_, String>(0)).unwrap().map(|r| r.unwrap()).collect()
}

// ---- Baseline: the surrounding workflow must keep working ----

#[test]
fn baseline_check_in_guards_refuse_early_arrival() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let tok = session(&conn, "manager");
    let err = booking_check_in_impl(&mut conn, id, tok).unwrap_err();
    assert!(err.contains("check-in opens on the arrival day"), "got: {err}");
}

#[test]
fn baseline_check_in_then_checkout_releases_nights_and_dirties_room() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(0), &day(2));
    let tok = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), tok).expect("check in");
    // Tomorrow morning's desk checkout, driven through the same core the
    // 12:00 auto-close uses (it takes `today` as a parameter).
    {
        let mut tx = conn.transaction().expect("tx");
        let released = checkout_in_tx(&tx, &id, "manager", &day(1), "test").expect("check out");
        assert_eq!(released, 1, "only the night from tomorrow onward is unused");
        tx.commit().expect("commit");
    }
    let live = live_nights(&conn, &id);
    assert_eq!(live, vec![day(0)], "the night already slept stays on record");
    let status: String = conn.query_row("SELECT status FROM bookings WHERE id = ?1", params![id], |r| r.get(0)).unwrap();
    assert_eq!(status, "checked_out");
    let room_state: String = conn.query_row("SELECT state FROM rooms WHERE id = 'r101'", [], |r| r.get(0)).unwrap();
    assert_eq!(room_state, "dirty");
}

#[test]
fn baseline_extend_adds_exactly_the_new_nights() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let tok = session(&conn, "manager");
    booking_extend_impl(&mut conn, id.clone(), day(10), tok).expect("extend");
    assert_eq!(live_nights(&conn, &id), vec![day(6), day(7), day(8), day(9)]);
}

// ---- AUD-01: booking_move writes the wrong nights ----

#[test]
fn aud01_moving_forward_holds_every_night_of_the_new_span() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let tok = session(&conn, "manager");
    booking_move_impl(&mut conn, id.clone(), day(11), None, None, tok).expect("move forward");
    assert_eq!(live_nights(&conn, &id), vec![day(11), day(12)], "a moved reservation must hold every night of its new span");
}

#[test]
fn aud01_moving_backward_holds_exactly_the_new_span() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let tok = session(&conn, "manager");
    booking_move_impl(&mut conn, id.clone(), day(1), None, None, tok).expect("move backward");
    assert_eq!(live_nights(&conn, &id), vec![day(1), day(2)], "the room must not be held past the new check-out");
}

#[test]
fn aud01_moving_into_an_occupied_span_is_refused_and_rolls_back() {
    let mut conn = db();
    seed(&conn);
    let a = make_booking(&mut conn, "r101", &day(6), &day(8));
    let _c = make_booking(&mut conn, "r101", &day(20), &day(22));
    let tok = session(&conn, "manager");
    let err = booking_move_impl(&mut conn, a.clone(), day(20), None, None, tok).unwrap_err();
    assert!(err.contains("already booked"), "got: {err}");
    assert_eq!(live_nights(&conn, &a), vec![day(6), day(7)], "a refused move must roll back to the original nights");
}

// ---- Rack edge drag: shortening a stay ----

#[test]
fn rack_edge_drag_shortens_a_stay_and_frees_the_dropped_nights() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(10));
    let tok = session(&conn, "manager");
    booking_extend_impl(&mut conn, id.clone(), day(8), tok).expect("shorten");
    assert_eq!(live_nights(&conn, &id), vec![day(6), day(7)], "shortening must release every night from the new check-out on");
}

#[test]
fn rack_edge_drag_never_shortens_below_one_night() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let tok = session(&conn, "manager");
    let err = booking_extend_impl(&mut conn, id.clone(), day(6), tok).unwrap_err();
    assert!(err.contains("at least one night"), "got: {err}");
    assert_eq!(live_nights(&conn, &id), vec![day(6), day(7)], "a refused shortening must keep the original nights");
}

// ---- Rack drag: moving a reservation to another room ----

#[test]
fn rack_drag_moves_a_reservation_to_another_room_at_its_rate() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let tok = session(&conn, "manager");
    booking_move_impl(&mut conn, id.clone(), day(9), Some("r101".into()), Some("r102".into()), tok).expect("move to another room");
    assert_eq!(live_nights(&conn, &id), vec![day(9), day(10)]);
    let (room, rate): (String, i64) = conn
        .query_row(
            "SELECT r.number, br.rate_kobo FROM booking_rooms br JOIN rooms r ON r.id = br.room_id WHERE br.booking_id = ?1 AND br.deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(room, "102", "the reservation must now hold room 102");
    assert_eq!(rate, 19250, "the new room's own rate is written onto the assignment");
}

// ---- AUD-02: repeated setup wipes operational data ----

#[test]
fn aud02_repeated_setup_is_refused_and_keeps_rooms() {
    let mut conn = db();
    let payload = json!({
        "profile": {"hotelName": "Test Hotel", "logoDataUrl": ""},
        "features": {}, "lockVendor": "",
        "roomTypes": [{"name": "Standard", "rateKobo": 19250}],
        "rooms": [{"number": "101", "typeName": "Standard"}],
        "staff": [{"fullName": "Manager", "username": "manager", "role": "Manager", "password": "dev"}]
    });
    setup_complete_impl(&mut conn, payload.clone()).expect("first setup succeeds");
    let rooms: i64 = conn.query_row("SELECT COUNT(*) FROM rooms", [], |r| r.get(0)).unwrap();
    assert_eq!(rooms, 1);
    let err = setup_complete_impl(&mut conn, payload).unwrap_err();
    assert!(err.contains("already set up"), "got: {err}");
    let rooms: i64 = conn.query_row("SELECT COUNT(*) FROM rooms", [], |r| r.get(0)).unwrap();
    assert_eq!(rooms, 1, "repeated setup must not delete rooms");
    let profiles: i64 = conn.query_row("SELECT COUNT(*) FROM hotel_profile", [], |r| r.get(0)).unwrap();
    assert_eq!(profiles, 1, "repeated setup must not duplicate the profile");
}

// ---- AUD-05: rate-bearing configuration is unguarded ----

#[test]
fn aud05_room_type_change_is_refused_without_authorization() {
    let mut conn = db();
    seed(&conn);
    // Reception may not touch rates; the manager may not either (Benedict,
    // Dec 16 2026); the Administrator may, and it persists.
    let tok = session(&conn, "reception");
    let err = room_type_add_impl(&mut conn, "Suite".to_string(), 50_000, tok).unwrap_err();
    assert!(err.contains("not allowed"), "got: {err}");
    conn.execute("UPDATE staff SET role = 'Administrator' WHERE username = 'manager'", []).unwrap();
    let tok = session(&conn, "manager");
    room_type_add_impl(&mut conn, "Suite".to_string(), 50_000, tok).expect("the Administrator sets rates");
    let rate: i64 = conn.query_row("SELECT rate_kobo FROM room_types WHERE name = 'Suite'", [], |r| r.get(0)).unwrap();
    assert_eq!(rate, 50_000, "the authorized rate change must persist");
    // A manager account the Administrator created is refused.
    let tok_admin = session(&conn, "manager");
    staff_add_impl(&mut conn, json!({"fullName": "Rates Manager", "username": "ratesmgr", "role": "Manager", "password": "pass123"}), tok_admin)
        .expect("the Administrator adds a manager");
    let tok_m = session(&conn, "ratesmgr");
    let err = room_type_add_impl(&mut conn, "Standard".to_string(), 30_000, tok_m).unwrap_err();
    assert!(err.contains("not allowed"), "the manager must not set rates; got: {err}");
}

// ---- Benedict's privilege map, Dec 16 2026: the Administrator holds the
// overall privilege over the manager and everybody; the manager adds staff
// and manages the hotel's information but never rooms or rates. ----

#[test]
fn administrator_holds_the_overall_privilege_over_the_manager() {
    let mut conn = db();
    seed(&conn);
    conn.execute("UPDATE staff SET role = 'Administrator' WHERE username = 'manager'", []).unwrap();
    let tok_admin = session(&conn, "manager");
    // The Administrator creates a manager.
    staff_add_impl(&mut conn, json!({"fullName": "Second Manager", "username": "manager2", "role": "Manager", "password": "pass123"}), tok_admin)
        .expect("the Administrator adds a manager");
    let tok_m = session(&conn, "manager2");
    // The manager adds staff too, but cannot mint an Administrator above them.
    staff_add_impl(&mut conn, json!({"fullName": "Front Desk", "username": "desk1", "role": "Reception", "password": "pass123"}), tok_m.clone())
        .expect("the manager adds staff");
    let err = staff_add_impl(&mut conn, json!({"fullName": "Above", "username": "up1", "role": "Administrator", "password": "pass123"}), tok_m.clone()).unwrap_err();
    assert!(err.contains("Administrator"), "the manager must not create an Administrator; got: {err}");
    // The manager cannot edit or demote the Administrator account.
    let admin_id: String = conn.query_row("SELECT id FROM staff WHERE username = 'manager'", [], |r| r.get(0)).unwrap();
    let err = staff_update_impl(&mut conn, json!({"id": admin_id, "role": "Reception"}), tok_m.clone()).unwrap_err();
    assert!(err.contains("Administrator"), "the manager must not manage an Administrator; got: {err}");
    // Hotel information is the manager's to manage.
    profile_update_impl(&mut conn, json!({"hotelName": "Cactus Hotel Gombe", "phone": "08012345678", "address": "12 Emergency Road, Gombe"}), tok_m)
        .expect("the manager manages the hotel's information");
    // The strict order runs one rung higher too: the Administrator cannot
    // mint or manage a Developer.
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s9','The Builder','builder','Developer','x','2026-12-14T00:00:00Z')",
        [],
    ).unwrap();
    let tok_a = session(&conn, "manager");
    let err = staff_add_impl(&mut conn, json!({"fullName": "Second Dev", "username": "dev2", "role": "Developer", "password": "pass123"}), tok_a.clone()).unwrap_err();
    assert!(err.contains("Developer"), "the Administrator must not mint a Developer; got: {err}");
    let dev_id: String = conn.query_row("SELECT id FROM staff WHERE username = 'builder'", [], |r| r.get(0)).unwrap();
    let err = staff_update_impl(&mut conn, json!({"id": dev_id, "role": "Reception"}), tok_a).unwrap_err();
    assert!(err.contains("Developer"), "the Administrator must not manage a Developer; got: {err}");
}

// ---- Stage 0 acceptance: operational verification on top of the fixes ----

#[test]
fn stage0_payment_write_rolls_back_when_the_audit_fails() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    // Simulate the storage layer failing at exactly the audit step: the money
    // row and its audit entry must live or die together.
    conn.execute_batch(
        "CREATE TRIGGER fail_audit BEFORE INSERT ON audit_log BEGIN SELECT RAISE(ABORT, 'test: audit write fails'); END;",
    ).unwrap();
    let pay = json!({"bookingId": id, "category": "deposit", "method": "cash", "amountKobo": 30000, "details": "", "paidAt": "2026-12-14T10:00:00Z"});
    let tok = session(&conn, "manager");
    let err = payment_record_impl(&mut conn, pay, tok).unwrap_err();
    assert!(!err.is_empty(), "the failure must surface, not vanish");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM payments", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "a failed audit write must roll the payment back too");
    let still: i64 = conn.query_row("SELECT COUNT(*) FROM bookings WHERE id = ?1", params![id], |r| r.get(0)).unwrap();
    assert_eq!(still, 1, "the booking itself is untouched by the rollback");
}

#[test]
fn stage0_charge_write_rolls_back_when_the_audit_fails() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    conn.execute_batch(
        "CREATE TRIGGER fail_audit BEFORE INSERT ON audit_log BEGIN SELECT RAISE(ABORT, 'test: audit write fails'); END;",
    ).unwrap();
    let chg = json!({"bookingId": id, "category": "bar", "amountKobo": 100, "description": "coke"});
    let tok = session(&conn, "manager");
    let err = charge_add_impl(&mut conn, chg, tok).unwrap_err();
    assert!(!err.is_empty(), "the failure must surface, not vanish");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM charges", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "a failed audit write must roll the charge back too");
}

#[test]
fn stage0_hotel_details_save_requires_manager_and_persists() {
    let mut conn = db();
    seed(&conn);
    let payload = json!({"hotelName": "Cactus Hotel Gombe", "phone": "08012345678", "address": "12 Emergency Road, Gombe"});
    // Reception is refused; the manager's save lands and persists.
    let tok_r = session(&conn, "reception");
    let err = profile_update_impl(&mut conn, payload.clone(), tok_r).unwrap_err();
    assert!(err.contains("not allowed"), "got: {err}");
    let tok_m = session(&conn, "manager");
    profile_update_impl(&mut conn, payload, tok_m).expect("manager saves");
    let (name, phone): (String, String) = conn.query_row(
        "SELECT hotel_name, phone FROM hotel_profile WHERE id = 'p1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(name, "Cactus Hotel Gombe");
    assert_eq!(phone, "08012345678");
}

#[test]
fn stage0_database_persists_across_close_and_reopen() {
    let dir = std::env::temp_dir().join(format!("macsuite-stage0-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("macsuite.db");
    {
        let mut handle = macsuite_core::Db::open(&db_path).expect("first open");
        let mut conn = handle.0.lock().unwrap();
        seed(&conn);
        let tok = issue_session(&conn, "manager", 1).unwrap();
        let res = booking_create_impl(&mut conn, booking_payload("r101", &day(6), &day(8)), tok).expect("booking seeds");
        assert!(res["id"].as_str().is_some());
    } // the connection is dropped here: the app has "closed"
    {
        let handle = macsuite_core::Db::open(&db_path).expect("reopen");
        let conn = handle.0.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM bookings WHERE deleted_at IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "the booking survives close and reopen");
        let hotel: String = conn.query_row("SELECT hotel_name FROM hotel_profile WHERE setup_complete = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(hotel, "Test Hotel", "the hotel setup survives close and reopen");
        let nights: i64 = conn.query_row("SELECT COUNT(*) FROM booking_nights WHERE booking_id IN (SELECT id FROM bookings) AND deleted_at IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(nights, 2, "the room-night holds survive close and reopen");
    }
    std::fs::remove_dir_all(&dir).ok();
}

// ---- AUD-04: the backend issues and verifies sessions ----

fn booking_payload(room: &str, check_in: &str, check_out: &str) -> serde_json::Value {
    json!({
        "checkIn": check_in, "checkOut": check_out, "source": "reservation",
        "rooms": [{"roomId": room}],
        "guest": {"fullName": "Test Guest", "phone": "08000000001"},
        "checkInNow": false
    })
}

#[test]
fn sessions_gate_state_changes() {
    let mut conn = db();
    seed(&conn);
    // A forged token is refused and nothing is written.
    let err = booking_create_impl(&mut conn, booking_payload("r101", &day(6), &day(8)), "forged".to_string()).unwrap_err();
    assert!(err.contains("Sign in"), "got: {err}");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "a refused write must leave nothing behind");
    // A real session issued by the backend books normally.
    let tok = session(&conn, "reception");
    booking_create_impl(&mut conn, booking_payload("r101", &day(6), &day(8)), tok).expect("reception books");
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "a valid session acts normally");
    // The same role may not touch room configuration.
    let tok = session(&conn, "reception");
    let err = room_type_add_impl(&mut conn, "Suite".to_string(), 50_000, tok).unwrap_err();
    assert!(err.contains("not allowed"), "got: {err}");
    // An expired session is refused even with a once-valid token.
    let tok = session(&conn, "reception");
    conn.execute("UPDATE sessions SET expires_at = '2000-01-01T00:00:00Z'", []).unwrap();
    let err = booking_create_impl(&mut conn, booking_payload("r102", &day(6), &day(8)), tok).unwrap_err();
    assert!(err.contains("Sign in"), "got: {err}");
}

// ---- AUD-12: foreign keys are declared but unenforced ----

#[test]
fn aud12_foreign_keys_reject_orphan_financial_rows() {
    let conn = db();
    seed(&conn);
    // The fix under test is the explicit PRAGMA; the row itself is otherwise
    // fully valid, so only the foreign key can reject it.
    let fk_on: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
    assert_eq!(fk_on, 1, "foreign key enforcement must be explicitly on");
    let res = conn.execute(
        "INSERT INTO charges (id, booking_id, category, description, amount_kobo, recorded_by, created_at, updated_at, origin_node) VALUES ('c-orphan', 'no-such-booking', 'bar', 'x', 100, 'manager', '', '', 'node1')",
        [],
    );
    assert!(res.is_err(), "a charge for a nonexistent booking must be rejected by the database");
}

// ---- Stage 1: room change (the desk moves a guest to another room) ----

fn booking_room_of(conn: &Connection, booking_id: &str) -> String {
    conn.query_row(
        "SELECT id FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NULL",
        params![booking_id], |r| r.get(0),
    ).unwrap()
}

fn nights_on_room(conn: &Connection, booking_id: &str, room_id: &str) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT date FROM booking_nights WHERE booking_id = ?1 AND room_id = ?2 AND deleted_at IS NULL ORDER BY date").unwrap();
    stmt.query_map(params![booking_id, room_id], |r| r.get::<_, String>(0)).unwrap().map(|r| r.unwrap()).collect()
}

#[test]
fn stage1_room_change_moves_nights_and_snapshots_the_new_rate() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let br_id = booking_room_of(&conn, &id);
    let tok = session(&conn, "manager");
    let res = booking_change_room_impl(&mut conn, id.clone(), br_id.clone(), "r102".into(), tok).expect("room change");
    assert_eq!(res["room"], "102");
    // The stay now holds its two nights on the new room and none on the old.
    assert_eq!(nights_on_room(&conn, &id, "r102"), vec![day(6), day(7)]);
    assert!(nights_on_room(&conn, &id, "r101").is_empty());
    // The rate re-snapshots from the new room's type, and the audit carries
    // the change under a dedicated action.
    let rate: i64 = conn.query_row("SELECT rate_kobo FROM booking_rooms WHERE id = ?1", params![br_id], |r| r.get(0)).unwrap();
    assert_eq!(rate, 19250);
    let audited: i64 = conn.query_row("SELECT COUNT(*) FROM audit_log WHERE action = 'booking.room_change'", [], |r| r.get(0)).unwrap();
    assert_eq!(audited, 1);
}

#[test]
fn stage1_room_change_refuses_an_out_of_order_target() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let br_id = booking_room_of(&conn, &id);
    conn.execute("UPDATE rooms SET state='out_of_order' WHERE id='r102'", []).unwrap();
    let tok = session(&conn, "manager");
    let err = booking_change_room_impl(&mut conn, id.clone(), br_id, "r102".into(), tok).unwrap_err();
    assert!(err.contains("out of order"), "got: {err}");
    // The refused move leaves nothing behind.
    assert_eq!(nights_on_room(&conn, &id, "r101"), vec![day(6), day(7)]);
}

#[test]
fn stage1_room_change_refuses_a_room_another_stay_holds_and_rolls_back() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let br_id = booking_room_of(&conn, &id);
    let _other = make_booking(&mut conn, "r102", &day(6), &day(8));
    let tok = session(&conn, "manager");
    let err = booking_change_room_impl(&mut conn, id.clone(), br_id, "r102".into(), tok).unwrap_err();
    assert!(err.contains("already booked"), "got: {err}");
    // Rollback: the calendar still holds both nights on the old room and the
    // room assignment still points at it.
    assert_eq!(nights_on_room(&conn, &id, "r101"), vec![day(6), day(7)]);
    let room: String = conn.query_row("SELECT room_id FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0)).unwrap();
    assert_eq!(room, "r101");
}

#[test]
fn stage1_room_change_requires_authorization() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(6), &day(8));
    let br_id = booking_room_of(&conn, &id);
    let err = booking_change_room_impl(&mut conn, id, br_id, "r102".into(), "bogus-token".into()).unwrap_err();
    assert!(!err.is_empty());
}

#[test]
fn stage1_rooms_board_status_follows_the_status_order() {
    let mut conn = db();
    seed(&conn);
    // 101: a reservation covering today. 102: free and ready. 201: a
    // reservation covering today BUT marked out of order; the break wins.
    let reserved = make_booking(&mut conn, "r101", &day(0), &day(2));
    let ooo_booking = make_booking(&mut conn, "r201", &day(0), &day(2));
    conn.execute("UPDATE rooms SET state='out_of_order' WHERE id='r201'", []).unwrap();
    let status_of = |conn: &Connection, rid: &str| -> String {
        let board = rooms_board_impl(conn).unwrap();
        let row = board.as_array().unwrap().iter().find(|r| r["id"] == rid).unwrap().clone();
        row["status"].as_str().unwrap().to_string()
    };
    assert_eq!(status_of(&conn, "r101"), "reserved");
    assert_eq!(status_of(&conn, "r102"), "available");
    assert_eq!(status_of(&conn, "r201"), "out_of_order", "a broken room stays out even with a reservation on it");
    // Check in: 101 turns green (occupied) with no room-state write at all.
    let tok = session(&conn, "manager");
    booking_check_in_impl(&mut conn, reserved.clone(), tok).expect("check in");
    assert_eq!(status_of(&conn, "r101"), "occupied");
    let state_101: String = conn.query_row("SELECT state FROM rooms WHERE id='r101'", [], |r| r.get(0)).unwrap();
    assert_eq!(state_101, "ready", "housekeeping state is untouched by the status colour");
    let _ = ooo_booking;
}
// ---- Benedict's rack review, correction 5: a room reads RESERVED only
// when the arrival is today. A booking that starts tomorrow must leave the
// room available (the rack timeline still shows the future stay), and the
// stats tiles must agree with the chips. ----

#[test]
fn rooms_board_reserved_only_when_arrival_is_today() {
    let mut conn = db();
    seed(&conn);
    let _tomorrow = make_booking(&mut conn, "r102", &day(1), &day(3));
    let _today = make_booking(&mut conn, "r101", &day(0), &day(2));
    let status_of = |conn: &Connection, rid: &str| -> String {
        let board = rooms_board_impl(conn).unwrap();
        board.as_array().unwrap().iter()
            .find(|r| r["id"] == rid).unwrap()["status"].as_str().unwrap().to_string()
    };
    assert_eq!(status_of(&conn, "r102"), "available",
        "a room held by a booking arriving tomorrow stays available until the day comes");
    assert_eq!(status_of(&conn, "r101"), "reserved",
        "a room whose guest arrives today reads reserved");
    let stats = macsuite_core::db::dashboard_stats_impl(&conn).expect("stats");
    assert_eq!(stats["available"].as_i64(), Some(2),
        "the available tile excludes the room held from today, agreeing with the chips");
    assert_eq!(stats["arrival"].as_i64(), Some(1),
        "arrivals today counts the reservation arriving today");
    assert_eq!(stats["reservedToday"].as_i64(), Some(1));
    let by_type = stats["byType"].as_array().unwrap();
    assert_eq!(by_type[0]["available"].as_i64(), Some(2),
        "the per-type available count agrees with the chips too");
}


// ---- AUD-13: booking_row reads its columns in SELECT order ----
// The detail query used to read the guest fields one column early: the
// desk saw "Invalid column type Integer at index: 12, name: adults" on
// every booking card. Guest fields must come back as text and adults as
// a number, from their own columns.

#[test]
fn aud13_booking_row_maps_guest_fields_and_adults_to_the_right_indices() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    let res = booking_create_impl(&mut conn, json!({
        "checkIn": day(9), "checkOut": day(11), "source": "reservation", "adults": 2,
        "rooms": [{"roomId": "r102"}],
        "guest": {"fullName": "Musa Kabir", "phone": "08060000009"}
    }), tok).expect("booking seeds");
    let id = res["id"].as_str().unwrap().to_string();
    let row = booking_row(&conn, &id).expect("booking_row reads");
    assert_eq!(row["guestName"].as_str(), Some("Musa Kabir"), "guest name must be text from its own column, not the adults integer");
    assert_eq!(row["adults"].as_i64(), Some(2), "adults must be numeric from its own column, not the guest name");
}


// ---- Rack: a due-out stay shows on its departure day, and a stay checked
// out today stays on the rack for the day (Benedict, Dec 15 video: amber
// before check-out, red after, never vanishing). ----

#[test]
fn rack_due_out_and_checked_out_stays_show_on_their_day() {
    let mut conn = db();
    seed(&conn);
    let today = lagos_today();
    let yesterday = day(-1);
    let id = make_booking(&mut conn, "r102", &yesterday, &today);
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token)
        .expect("the due-out guest checks in");
    let spans_for = |conn: &Connection, room: &str| -> Vec<(String, String)> {
        let grid = macsuite_core::desk::rack_grid_impl(conn, today.clone(), 7).expect("rack grid");
        grid["rows"].as_array().unwrap()
            .iter().find(|r| r["room"].as_str() == Some(room)).unwrap()["spans"].as_array().unwrap()
            .iter()
            .map(|s| (s["bookingId"].as_str().unwrap_or("").to_string(), s["status"].as_str().unwrap_or("").to_string()))
            .collect()
    };
    assert!(
        spans_for(&conn, "102").iter().any(|(bid, st)| bid == id.as_str() && st == "checked_in"),
        "a stay due out today must be returned for its departure day"
    );
    let stats = macsuite_core::db::dashboard_stats_impl(&conn).expect("stats");
    assert_eq!(stats["checkingOut"].as_i64(), Some(1), "the Due out today tile counts the in-house stay");
    let tx = conn.transaction().expect("transaction");
    checkout_in_tx(&tx, &id, "manager", &today, "test").expect("check-out");
    tx.commit().unwrap();
    assert!(
        spans_for(&conn, "102").iter().any(|(bid, st)| bid == id.as_str() && st == "checked_out"),
        "a stay checked out today must stay on the rack for the day"
    );
    let state: String = conn.query_row("SELECT state FROM rooms WHERE id = 'r102'", [], |r| r.get(0)).unwrap();
    assert_eq!(state, "dirty", "check-out leaves the room for housekeeping");
}


// ---- Payments tab: the ledger lists every payment with the day's totals.
// Balance = Deposit + Payout, as v1's Transactions screen showed it, and a
// payment's day is its Lagos calendar day. ----

#[test]
fn payments_ledger_lists_rows_totals_and_dates() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r102", &day(-1), &day(1));
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "cash",
        "amountKobo": 155_000i64, "details": "night one", "paidAt": "2026-12-15T16:16:00Z"
    }), token.clone()).expect("deposit records");
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "payout", "method": "pos",
        "amountKobo": 5_000i64, "details": "taxi for the guest", "paidAt": "2026-12-15T18:07:00Z"
    }), token.clone()).expect("payout records");

    let ledger = macsuite_core::desk::payments_list_impl(&conn, json!({}), token.clone())
        .expect("ledger reads");
    let rows = ledger["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "both payments list, newest first");
    assert_eq!(rows[0]["category"].as_str(), Some("payout"), "the newest payment sits first");
    let summary = &ledger["summary"];
    assert_eq!(summary["depositKobo"].as_i64(), Some(155_000), "the Deposit tile totals the deposits");
    assert_eq!(summary["payoutKobo"].as_i64(), Some(5_000), "the Payout tile totals the payouts");
    assert_eq!(summary["balanceKobo"].as_i64(), Some(160_000), "Balance = Deposit + Payout, as v1 showed it");

    // The date dropdown: distinct Lagos days with counts, newest first.
    let dates = ledger["dates"].as_array().unwrap();
    assert_eq!(dates.len(), 1, "both payments share one Lagos day");
    assert_eq!(dates[0]["date"].as_str(), Some("2026-12-15"), "23:16 UTC is already Dec 16 nowhere near Lagos; 16:16Z and 18:07Z are Dec 15 in Lagos");
    assert_eq!(dates[0]["count"].as_i64(), Some(2));

    // The date filter narrows both the rows and the totals to that day.
    let filtered = macsuite_core::desk::payments_list_impl(&conn, json!({ "date": "2026-12-15" }), token.clone())
        .expect("ledger filters");
    assert_eq!(filtered["rows"].as_array().unwrap().len(), 2, "the day's payments list under their own day");
    assert_eq!(filtered["summary"]["balanceKobo"].as_i64(), Some(160_000), "the tiles recompute for the selected day");
    let empty = macsuite_core::desk::payments_list_impl(&conn, json!({ "date": "2030-01-01" }), token)
        .expect("ledger filters an empty day");
    assert_eq!(empty["rows"].as_array().unwrap().len(), 0, "a day with no payments lists none");
    assert_eq!(empty["summary"]["balanceKobo"].as_i64(), Some(0), "an empty day's Balance is zero, never a fabricated figure");
}


// ---- Accounting: the expenditure ledger and the monthly profit and loss.
// Every subtotal is server arithmetic in integer kobo; the P&L counts room
// revenue from the booking calendar, not from a stored guess. ----

#[test]
fn accounting_expenditures_and_profit_and_loss() {
    let mut conn = db();
    seed(&conn);
    let today = lagos_today();
    let id = make_booking(&mut conn, "r102", &today, &day(1));
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");

    // The stay's rate, read back from the booking, so the P&L's room line is
    // asserted against real data, never a guess.
    let rate: i64 = conn
        .query_row(
            "SELECT br.rate_kobo FROM booking_rooms br WHERE br.booking_id = ?1 AND br.deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .unwrap();

    charge_add_impl(&mut conn, json!({
        "bookingId": id, "category": "restaurant", "amountKobo": 3_000i64, "description": "dinner"
    }), token.clone()).expect("charge posts");

    // A deposit paid at noon UTC sits in today's Lagos month either way.
    let paid_at = format!("{}T12:00:00Z", today);
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "cash",
        "amountKobo": 20_000i64, "details": "", "paidAt": paid_at
    }), token.clone()).expect("deposit records");

    // Only a manager posts to the books.
    let reception_token = session(&conn, "reception");
    assert!(
        expenditure_add_impl(&mut conn, json!({
            "department": "Housekeeping", "category": "Cleaning Materials",
            "items": [{ "description": "Detergent", "unit": "Bucket", "qty": 1, "unitCostKobo": 100 }]
        }), reception_token).is_err(),
        "a receptionist must not post expenditure"
    );

    expenditure_add_impl(&mut conn, json!({
        "department": "Housekeeping", "category": "Cleaning Materials",
        "description": "Cleaning supplies", "approvedBy": "manager",
        "items": [{ "description": "Detergent", "unit": "Bucket", "qty": 2, "unitCostKobo": 3_500i64 }]
    }), token.clone()).expect("expenditure posts");
    assert!(
        expenditure_add_impl(&mut conn, json!({
            "department": "Nightclub", "category": "Cleaning Materials",
            "items": [{ "description": "x", "unit": "Bag", "qty": 1, "unitCostKobo": 100 }]
        }), token.clone()).is_err(),
        "a department outside v1's list must be refused"
    );

    let ledger = macsuite_core::accounting::expenditure_list_impl(&conn, json!({}), token.clone())
        .expect("ledger reads");
    assert_eq!(ledger["entries"].as_array().unwrap().len(), 1, "this month's expenditure lists");
    assert_eq!(ledger["totalKobo"].as_i64(), Some(7_000), "2 buckets at ₦3,500 is ₦7,000, computed server-side");
    assert_eq!(ledger["entries"][0]["items"][0]["subtotalKobo"].as_i64(), Some(7_000), "the line's subtotal is server arithmetic");

    let pnl = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({}), token.clone())
        .expect("the P&L reads");
    let (vat, _room_net) = macsuite_core::billing::vat_extract_kobo(rate);
    assert_eq!(pnl["revenue"]["roomKobo"].as_i64(), Some(rate), "one night sold this month, at the stay's own rate");
    assert_eq!(pnl["revenue"]["vatKobo"].as_i64(), Some(vat), "the VAT inside the room revenue is extracted, 7.5% by the folio's division");
    assert_eq!(pnl["revenue"]["restaurantKobo"].as_i64(), Some(3_000), "charges feed their division");
    assert_eq!(pnl["nightsSold"].as_i64(), Some(1));
    assert_eq!(pnl["adrKobo"].as_i64(), Some(rate), "ADR is room revenue over nights sold");
    assert_eq!(pnl["deposits"]["cashKobo"].as_i64(), Some(20_000), "deposits group by method for the Lagos month");
    assert_eq!(pnl["expenses"]["totalKobo"].as_i64(), Some(7_000));
    assert_eq!(pnl["profitKobo"].as_i64(), Some(rate - vat + 3_000 - 7_000), "profit is net revenue after VAT, less expenditure, exact in kobo");

    // The year reads as v1's twelve month cards, and the card for this
    // month agrees with the statement it opens, with the money the desk
    // received carried as deposits less refunds.
    let pnl_year = macsuite_core::accounting::profit_and_loss_year_impl(&conn, json!({}), token.clone())
        .expect("the P&L year reads");
    let cards = pnl_year["months"].as_array().expect("the year carries month cards");
    assert_eq!(cards.len(), 12, "the year reads as twelve month cards");
    let card = cards.iter().find(|c| c["profitKobo"].as_i64() == Some(rate - vat + 3_000 - 7_000))
        .expect("this month's card carries the month's profit");
    assert_eq!(card["nightsSold"].as_i64(), Some(1), "the card's nights agree with the statement");
    assert_eq!(card["revenueKobo"].as_i64(), Some(rate - vat + 3_000), "the card's revenue is the statement's net revenue, after VAT");
    assert_eq!(card["vatKobo"].as_i64(), Some(vat), "the card carries the VAT taken out");
    assert_eq!(card["expenditureKobo"].as_i64(), Some(7_000), "the card's expenditure agrees with the statement");
    let dep_total = pnl["deposits"]["totalKobo"].as_i64().unwrap_or(0);
    let payouts = pnl["payoutsKobo"].as_i64().unwrap_or(0);
    assert_eq!(card["totalReceivedKobo"].as_i64(), Some(dep_total - payouts), "total received is deposits less refunds");

    // An expenditure posted today for a cost incurred earlier: the P&L
    // matches it to the month the cost was incurred; the ledger still
    // lists it on the day it was posted (audit stage 5).
    let posted_day = macsuite_core::db::lagos_today();
    expenditure_add_impl(&mut conn, json!({
        "day": posted_day, "incurredDate": "2020-01-15",
        "department": "Housekeeping", "category": "Cleaning Materials",
        "items": [{ "description": "Register", "unit": "Bucket", "qty": 1, "unitCostKobo": 2_000i64 }]
    }), token.clone()).expect("an expenditure with an incurred date posts");
    let later = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({}), token.clone())
        .expect("the P&L reads after the back-incurred post");
    assert_eq!(later["expenses"]["totalKobo"].as_i64(), Some(7_000), "a cost incurred earlier does not land in the posting month's P&L");
    let jan = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({ "month": "2020-01" }), token.clone())
        .expect("the P&L reads January 2020");
    assert_eq!(jan["expenses"]["totalKobo"].as_i64(), Some(2_000), "the cost lands in the month it was incurred");
    let ledger2 = macsuite_core::accounting::expenditure_list_impl(&conn, json!({}), token.clone())
        .expect("the ledger reads again");
    let back = ledger2["entries"].as_array().unwrap().iter()
        .find(|e| e["incurredDate"].as_str() == Some("2020-01-15"))
        .expect("the ledger carries the incurred date");
    assert_eq!(back["day"].as_str(), Some(posted_day.as_str()), "the ledger still lists the day the spend was posted");

    // The KPIs read the same books: the house tonight, the month's bookings
    // by source, the transactions the desk handled, the orders posted, and
    // the ADR line across the year.
    let kpis = macsuite_core::accounting::accounting_kpis_impl(&conn, json!({}), token.clone())
        .expect("the KPIs read");
    assert!(kpis["rooms"]["totalRooms"].as_i64().unwrap_or(0) >= 1, "the house tonight counts real rooms");
    assert!(kpis["bookings"]["total"].as_i64().unwrap_or(0) >= 1, "the month's bookings are counted");
    assert!(kpis["transactions"]["count"].as_i64().unwrap_or(0) >= 1, "the desk's transactions are counted");
    assert!(kpis["orders"]["count"].as_i64().unwrap_or(0) >= 1, "posted orders are counted");
    assert_eq!(kpis["adrByMonth"].as_array().map(|a| a.len()), Some(12), "the ADR line reads twelve months");

    // An empty month reads as honest zeros, never a fabricated figure.
    let quiet = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({ "month": "2030-01" }), token)
        .expect("the P&L reads a quiet month");
    assert_eq!(quiet["revenue"]["netKobo"].as_i64(), Some(0));
    assert_eq!(quiet["expenses"]["totalKobo"].as_i64(), Some(0));
    assert_eq!(quiet["profitKobo"].as_i64(), Some(0));
}


// ---- Administrator: staff accounts are created and edited only by a
// manager, passwords hash with the login scheme, and the hotel always keeps
// one active manager. ----

#[test]
fn staff_accounts_are_managed_by_a_manager() {
    let mut conn = db();
    seed(&conn);
    let manager_token = session(&conn, "manager");

    let created = staff_add_impl(&mut conn, json!({
        "fullName": "Night Auditor", "username": "Auditor1", "role": "Reception", "password": "secret1"
    }), manager_token.clone()).expect("a manager creates a staff account");
    let sid = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["username"].as_str(), Some("auditor1"), "usernames file lowercase so sign-in is predictable");

    // The new account signs in with the password the manager set.
    let sign_in = macsuite_core::login_impl(&conn, "auditor1".into(), "secret1".into()).expect("login reads");
    assert_eq!(sign_in["ok"], json!(true), "the new account signs in with its password");

    assert!(
        staff_add_impl(&mut conn, json!({
            "fullName": "Dup", "username": "auditor1", "role": "Reception", "password": "secret2"
        }), manager_token.clone()).is_err(),
        "a taken username is refused"
    );
    assert!(
        staff_add_impl(&mut conn, json!({
            "fullName": "X", "username": "x1", "role": "Store Keeper", "password": "secret2"
        }), manager_token.clone()).is_err(),
        "a role the app does not recognise is refused"
    );

    let reception_token = session(&conn, "reception");
    assert!(
        staff_add_impl(&mut conn, json!({
            "fullName": "Y", "username": "y1", "role": "Reception", "password": "secret2"
        }), reception_token).is_err(),
        "only a manager creates staff accounts"
    );

    // Promote the auditor, then deactivate them: two managers briefly, then one.
    staff_update_impl(&mut conn, json!({ "id": sid, "role": "Manager" }), manager_token.clone())
        .expect("a manager promotes another account");
    staff_update_impl(&mut conn, json!({ "id": sid, "deactivate": true }), manager_token.clone())
        .expect("deactivating a second manager is safe while another remains");

    // The last manager protects themselves: no self-demotion, no self-deactivation.
    assert!(
        staff_update_impl(&mut conn, json!({ "id": "s1", "role": "Reception" }), manager_token.clone()).is_err(),
        "a manager cannot change their own role"
    );
    assert!(
        staff_update_impl(&mut conn, json!({ "id": "s1", "deactivate": true }), manager_token).is_err(),
        "the last active manager cannot be deactivated"
    );

    // The deactivated account no longer signs in.
    let gone = macsuite_core::login_impl(&conn, "auditor1".into(), "secret1".into()).expect("login reads");
    assert_eq!(gone["ok"], json!(false), "a deactivated account is locked out");
}


// ---- Organisation: corporate accounts are created only by a manager, and
// a booking that carries one prices its nights with the org's discount
// rate, in exact integer kobo. ----

#[test]
fn corporate_accounts_price_bookings() {
    let mut conn = db();
    seed(&conn);
    let manager_token = session(&conn, "manager");

    let created = org_add_impl(&mut conn, json!({
        "name": "Zenith Travels", "phone": "08030000001", "email": "corp@zenith.example",
        "officeAddress": "12 Bank Road, Gombe", "state": "Gombe", "country": "Nigeria",
        "discountRate": 10
    }), manager_token.clone()).expect("a manager creates a corporate account");
    let org_id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["discountBps"], json!(1000), "a 10% rate stores as 1000 basis points, an exact integer");

    let list = org_list_impl(&conn).expect("the org list reads");
    assert!(list.as_array().unwrap().iter().any(|o| o["name"] == json!("Zenith Travels")), "the new account lists");
    assert_eq!(list.as_array().unwrap()[0]["discountRatePct"], json!(10.0), "the list shows the rate as a percent");

    let reception_token = session(&conn, "reception");
    assert!(
        org_add_impl(&mut conn, json!({ "name": "Nope", "discountRate": 5 }), reception_token).is_err(),
        "only a manager creates corporate accounts"
    );

    // A booking under the account prices its nights with the org's rate:
    // the room is 19,250 kobo, 10% off is 1,925 kobo per night, exact.
    let mut payload = booking_payload("r101", &day(20), &day(23));
    payload["organisationId"] = json!(org_id);
    let res = booking_create_impl(&mut conn, payload, manager_token.clone()).expect("an org booking books");
    let bid = res["id"].as_str().unwrap().to_string();
    let detail = booking_get_impl(&conn, bid).expect("the booking reads back");
    assert_eq!(detail["bill"]["discountPerNight"], json!(1925), "10% of the 19,250 kobo rate is 1,925 kobo per night, floored to the kobo");
    assert_eq!(detail["organisationName"], json!("Zenith Travels"), "the card carries the corporate account's name");

    // Deactivated accounts stop pricing new bookings.
    org_update_impl(&mut conn, json!({ "id": org_id, "name": "Zenith Travels", "discountRate": 10, "deactivate": true }), manager_token.clone())
        .expect("a manager deactivates an account");
    let mut payload2 = booking_payload("r102", &day(30), &day(33));
    payload2["organisationId"] = json!(org_id);
    let err = booking_create_impl(&mut conn, payload2, manager_token).unwrap_err();
    assert!(err.contains("no longer exists"), "a deactivated account is refused: {err}");
}

// ---- Accounting: v1's Daily, Monthly and Yearly deposit reports. Each
// group carries its own Deposit, Payout and Balance totals in integer kobo,
// and the grouping runs in Lagos time, so a payment recorded just before
// Lagos midnight belongs to the Lagos day it was received. ----

#[test]
fn accounting_deposit_reports_group_by_lagos_time() {
    let mut conn = db();
    seed(&conn);
    let today = lagos_today();
    let id = make_booking(&mut conn, "r102", &today, &day(1));
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");

    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "cash",
        "amountKobo": 20_000i64, "details": "first deposit", "paidAt": format!("{}T12:00:00Z", today)
    }), token.clone()).expect("deposit records");
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "payout", "method": "cash",
        "amountKobo": 5_000i64, "details": "", "paidAt": format!("{}T13:00:00Z", today)
    }), token.clone()).expect("payout records");

    // Recorded at 23:30 UTC, which is 00:30 the next Lagos day: the report
    // must put it in tomorrow's group, never today's.
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "transfer",
        "amountKobo": 5_000i64, "details": "late transfer", "paidAt": format!("{}T23:30:00Z", today)
    }), token.clone()).expect("late deposit records");

    let daily = reports_impl(&conn, json!({ "period": "daily" }), token.clone()).expect("daily report reads");
    let groups = daily["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "today and tomorrow each carry a report card");
    assert_eq!(groups[0]["key"].as_str(), Some(day(1).as_str()), "the late transfer lands on the next Lagos day");
    assert_eq!(groups[0]["depositKobo"].as_i64(), Some(5_000));
    assert_eq!(groups[1]["key"].as_str(), Some(today.as_str()));
    assert_eq!(groups[1]["depositKobo"].as_i64(), Some(20_000), "today's deposits total in kobo");
    assert_eq!(groups[1]["payoutKobo"].as_i64(), Some(5_000));
    assert_eq!(groups[1]["balanceKobo"].as_i64(), Some(15_000), "Balance is Deposit minus Payout, as v1's reports carried it");
    assert_eq!(daily["totalDepositKobo"].as_i64(), Some(25_000));
    assert_eq!(daily["totalPayoutKobo"].as_i64(), Some(5_000));
    assert_eq!(daily["totalBalanceKobo"].as_i64(), Some(20_000));

    let monthly = reports_impl(&conn, json!({ "period": "monthly" }), token.clone()).expect("monthly report reads");
    let mgroups = monthly["groups"].as_array().unwrap();
    assert_eq!(mgroups.len(), 1, "the anchor month is one report card");
    assert_eq!(mgroups[0]["rows"].as_array().unwrap().len(), 3, "every payment that month lists");
    assert_eq!(monthly["totalDepositKobo"].as_i64(), Some(25_000));
    assert_eq!(monthly["totalBalanceKobo"].as_i64(), Some(20_000));

    let yearly = reports_impl(&conn, json!({ "period": "yearly" }), token.clone()).expect("yearly report reads");
    assert_eq!(yearly["groups"].as_array().unwrap().len(), 1, "the anchor year is one report card");
    assert_eq!(yearly["totalBalanceKobo"].as_i64(), Some(20_000));

    // The desk can read the books; the reports are a read.
    let reception = session(&conn, "reception");
    // The books are the accountant's and the manager's; the desk stops at the
    // payment records (Benedict's privilege map, Dec 16 2026).
    assert!(reports_impl(&conn, json!({ "period": "daily" }), session(&conn, "accountant")).is_ok(), "the accountant reads the reports");
    assert!(reports_impl(&conn, json!({ "period": "daily" }), reception).is_err(), "a receptionist reads no ledger");

    assert!(reports_impl(&conn, json!({ "period": "weekly" }), token.clone()).is_err(), "an unknown period is refused");

    // A quiet month reads as an empty ledger, never a fabricated figure.
    let quiet = reports_impl(&conn, json!({ "period": "daily", "month": "2030-01" }), token)
        .expect("quiet month reads");
    assert_eq!(quiet["groups"].as_array().unwrap().len(), 0);
    assert_eq!(quiet["totalBalanceKobo"].as_i64(), Some(0));
}

// ---- Accounting: v1's Daily Sales Analysis. One day's business: the stay
// rows carry the folio arithmetic, the occupancy block counts the house, the
// revenue block nets takings against expenditure, and the payments
// reconciliation splits the day's money by method in Lagos time. ----

#[test]
fn accounting_sales_analysis_reads_one_lagos_day() {
    let mut conn = db();
    seed(&conn);
    let today = lagos_today();
    let id = make_booking(&mut conn, "r102", &today, &day(1));
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");

    let rate: i64 = conn
        .query_row(
            "SELECT br.rate_kobo FROM booking_rooms br WHERE br.booking_id = ?1 AND br.deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .unwrap();

    charge_add_impl(&mut conn, json!({
        "bookingId": id, "category": "restaurant", "amountKobo": 3_000i64, "description": "dinner"
    }), token.clone()).expect("charge posts");

    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "cash",
        "amountKobo": 20_000i64, "details": "", "paidAt": format!("{}T12:00:00Z", today)
    }), token.clone()).expect("deposit records");

    // Recorded at 23:30 UTC: 00:30 the next Lagos day, so today's
    // reconciliation must not count it and the day list must grow tomorrow.
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "transfer",
        "amountKobo": 5_000i64, "details": "late", "paidAt": format!("{}T23:30:00Z", today)
    }), token.clone()).expect("late deposit records");

    expenditure_add_impl(&mut conn, json!({
        "department": "Housekeeping", "category": "Cleaning Materials",
        "description": "Cleaning supplies", "approvedBy": "manager",
        "items": [{ "description": "Detergent", "unit": "Bucket", "qty": 2, "unitCostKobo": 3_500i64 }]
    }), token.clone()).expect("expenditure posts");

    let sa = sales_analysis_impl(&conn, json!({}), token.clone()).expect("the analysis reads");
    assert_eq!(sa["day"].as_str(), Some(today.as_str()), "the newest active day opens by default");

    let guests = sa["guests"].as_array().unwrap();
    assert_eq!(guests.len(), 1, "one stay holds a room today");
    let g = &guests[0];
    assert_eq!(g["roomChargesKobo"].as_i64(), Some(rate), "room charges come from the stay's own nights");
    assert_eq!(g["discountKobo"].as_i64(), Some(0));
    assert_eq!(g["restaurantKobo"].as_i64(), Some(3_000));
    assert_eq!(g["totalBillsKobo"].as_i64(), Some(rate + 3_000), "amount utilised is the stay's bills");
    assert_eq!(g["depositKobo"].as_i64(), Some(25_000), "the deposit column is the folio's deposits to date, both payments included");
    assert_eq!(g["balanceKobo"].as_i64(), Some(rate + 3_000 - 25_000), "the outstanding balance is bills less deposits plus payouts");
    assert!(!g["room"].as_str().unwrap().is_empty(), "each row names its room and type");

    let occ = &sa["occupancy"];
    assert_eq!(occ["totalRooms"].as_i64(), Some(3), "the seed's three rooms");
    assert_eq!(occ["occupied"].as_i64(), Some(1));
    assert_eq!(occ["vacant"].as_i64(), Some(2));
    assert_eq!(occ["checkInsToday"].as_i64(), Some(1));
    assert_eq!(occ["checkOutsToday"].as_i64(), Some(0), "checkout is tomorrow, not today");
    assert_eq!(occ["stayOver"].as_i64(), Some(0), "a one-night stay neither stays over today nor arrived before today");
    assert!(occ["occupancyRateBp"].as_i64() == Some(3_333), "occupancy rate is exact basis points, never float");

    let rev = &sa["revenue"];
    assert_eq!(rev["roomKobo"].as_i64(), Some(rate));
    assert_eq!(rev["restaurantKobo"].as_i64(), Some(3_000));
    assert_eq!(rev["hallKobo"].as_i64(), Some(0), "no hall module yet: an honest zero, never a guess");
    assert_eq!(rev["expensesKobo"].as_i64(), Some(7_000), "the day's expenditure nets against takings");
    let (vat, _) = macsuite_core::billing::vat_extract_kobo(rate);
    assert_eq!(rev["vatKobo"].as_i64(), Some(vat), "the VAT inside the day's room revenue is extracted");
    assert_eq!(rev["netKobo"].as_i64(), Some(rate - vat + 3_000 - 7_000), "net income is after VAT is taken out");

    let pay = &sa["payments"];
    let rows = pay["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3, "every method lists, zero or not, as v1's reconciliation did");
    let cash = rows.iter().find(|r| r["method"] == "cash").unwrap();
    assert_eq!(cash["receivedKobo"].as_i64(), Some(20_000));
    let transfer = rows.iter().find(|r| r["method"] == "transfer").unwrap();
    assert_eq!(transfer["receivedKobo"].as_i64(), Some(0), "the 23:30 UTC payment belongs to tomorrow in Lagos");
    assert_eq!(pay["totalReceivedKobo"].as_i64(), Some(20_000));

    let days = sa["days"].as_array().unwrap();
    assert!(days.iter().any(|d| d["date"] == json!(today) && d["guests"] == json!(1)), "the day list carries today's business");
    assert!(days.iter().any(|d| d["date"] == json!(day(1))), "the late Lagos-midnight payment puts tomorrow on the day list");

    // The books are the accountant's and the manager's; the desk stops at the
    // payment records (Benedict's privilege map, Dec 16 2026).
    assert!(sales_analysis_impl(&conn, json!({}), session(&conn, "accountant")).is_ok(), "the accountant reads the sales analysis");
    assert!(sales_analysis_impl(&conn, json!({}), session(&conn, "reception")).is_err(), "a receptionist reads no ledger");

    assert!(sales_analysis_impl(&conn, json!({ "day": "16/12/2026" }), token).is_err(), "a malformed day is refused");
}

#[test]
fn accounting_reconciliation_cross_checks_the_ledgers() {
    let mut conn = db();
    seed(&conn);
    let today = lagos_today();
    let id = make_booking(&mut conn, "r102", &today, &day(1));
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");
    let rate: i64 = conn
        .query_row(
            "SELECT br.rate_kobo FROM booking_rooms br WHERE br.booking_id = ?1 AND br.deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .unwrap();

    charge_add_impl(&mut conn, json!({
        "bookingId": id, "category": "bar", "amountKobo": 1_500i64, "description": "drinks"
    }), token.clone()).expect("charge posts");

    let paid_at = format!("{}T12:00:00Z", today);
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "cash",
        "amountKobo": 20_000i64, "details": "", "paidAt": paid_at
    }), token.clone()).expect("deposit records");

    expenditure_add_impl(&mut conn, json!({
        "department": "Housekeeping", "category": "Cleaning Materials",
        "description": "Cleaning supplies", "approvedBy": "manager",
        "items": [{ "description": "Detergent", "unit": "Bucket", "qty": 2, "unitCostKobo": 3_500i64 }]
    }), token.clone()).expect("expenditure posts");

    let recon = macsuite_core::accounting::accounting_reconciliation_impl(&conn, json!({}), token.clone())
        .expect("the reconciliation reads");
    let checks = recon["checks"].as_array().expect("the reconciliation carries checks");
    assert_eq!(checks.len(), 6, "five ledger checks plus the deposit-report check");
    for c in checks {
        assert_eq!(c["gap"].as_i64(), Some(0), "every check must match on consistent books: {}", c["name"]);
        assert!(c["ok"].as_bool().unwrap_or(false), "every check reads ok on consistent books: {}", c["name"]);
    }

    // The bridge: what the books earned against what the desk received,
    // different by design and both exact.
    let (vat, _) = macsuite_core::billing::vat_extract_kobo(rate);
    assert_eq!(recon["bridge"]["revenueKobo"].as_i64(), Some(rate - vat + 1_500), "earned revenue is net of the VAT inside the room rate");
    assert_eq!(recon["bridge"]["cashReceivedKobo"].as_i64(), Some(20_000));
    assert_eq!(recon["bridge"]["differenceKobo"].as_i64(), Some(20_000 - (rate - vat + 1_500)));
}

// ---- Credit sales and collections (audit stage 6, Fo's design under
// Benedict's Dec 16 decision): a sale posted on credit reduces the month's
// earned revenue; collections are the money the desk received; a collection
// can never exceed the outstanding balance. ----
#[test]
fn credit_sales_and_collections_read_on_the_books() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let token = session(&conn, "manager");

    macsuite_core::accounting::credit_sale_add_impl(&mut conn, json!({
        "organisation": "Sunny Motors", "description": "Hall hire on credit", "amountKobo": 5_000i64
    }), token.clone()).expect("the credit sale posts");
    assert!(macsuite_core::accounting::credit_sale_add_impl(&mut conn, json!({ "organisation": "", "amountKobo": 100 }), token.clone()).is_err(),
        "an organisation is required");

    let credit = macsuite_core::accounting::credit_sale_list_impl(&conn, json!({}), token.clone()).expect("the ledger reads");
    let entry = &credit["entries"].as_array().unwrap()[0];
    assert_eq!(entry["outstandingKobo"].as_i64(), Some(5_000), "nothing collected yet");
    assert!(macsuite_core::accounting::credit_collection_add_impl(&mut conn, json!({ "saleId": entry["id"], "amountKobo": 6_000i64, "method": "cash" }), token.clone()).is_err(),
        "a collection cannot exceed the outstanding");
    macsuite_core::accounting::credit_collection_add_impl(&mut conn, json!({ "saleId": entry["id"], "amountKobo": 2_000i64, "method": "pos" }), token.clone())
        .expect("the collection posts");

    let credit2 = macsuite_core::accounting::credit_sale_list_impl(&conn, json!({}), token.clone()).expect("the ledger reads again");
    assert_eq!(credit2["entries"][0]["collectedKobo"].as_i64(), Some(2_000));
    assert_eq!(credit2["entries"][0]["outstandingKobo"].as_i64(), Some(3_000));
    assert_eq!(credit2["salesKobo"].as_i64(), Some(5_000));
    assert_eq!(credit2["outstandingKobo"].as_i64(), Some(3_000));

    // The statement reads the ledgers: the credit sale reduces earned
    // revenue and the collection is money the desk received.
    let pnl = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({}), token.clone()).expect("the P&L reads");
    assert_eq!(pnl["revenue"]["creditSalesKobo"].as_i64(), Some(5_000), "the month's credit sales carry into the statement");
    assert_eq!(pnl["deposits"]["collectionsKobo"].as_i64(), Some(2_000), "collections count as money received");
    assert_eq!(pnl["deposits"]["totalKobo"].as_i64(), Some(0), "the total-deposits figure stays the deposit ledger's own");
}

// ---- Forfeited deposits (audit stage 7, Fo's design under Benedict's
// decision): a deposit forfeits only when the arrival date's 12:00 checkout
// passes without check-in or cancellation; the desk decides, one action,
// never automatic; the kept money is the month's earned revenue. ----
#[test]
fn forfeited_deposit_rule_and_revenue() {
    let mut conn = open_in_memory().expect("test database opens");
    seed(&conn);
    let token = session(&conn, "manager");

    // A no-show from yesterday: the arrival's 12:00 has passed.
    let noshow = make_booking(&mut conn, "r101", &day(-1), &day(1));
    let dep = macsuite_core::desk::payment_record_impl(&mut conn, json!({
        "bookingId": noshow, "category": "deposit", "method": "cash", "amountKobo": 3_000i64
    }), token.clone()).unwrap()["id"].as_str().unwrap().to_string();

    // A future arrival: the 12:00 checkout has not passed.
    let future = make_booking(&mut conn, "r102", &day(1), &day(3));
    let dep2 = macsuite_core::desk::payment_record_impl(&mut conn, json!({
        "bookingId": future, "category": "deposit", "method": "cash", "amountKobo": 2_000i64
    }), token.clone()).unwrap()["id"].as_str().unwrap().to_string();
    assert!(macsuite_core::desk::payment_forfeit_impl(&mut conn, json!({ "paymentId": dep2 }), token.clone()).is_err(),
        "the arrival's 12:00 checkout has not passed yet");

    // A guest who checked in keeps their deposit.
    let checked = make_booking(&mut conn, "r102", &day(-1), &day(1));
    macsuite_core::desk::booking_check_in_impl(&mut conn, checked.clone(), token.clone()).expect("check in");
    let dep3 = macsuite_core::desk::payment_record_impl(&mut conn, json!({
        "bookingId": checked, "category": "deposit", "method": "cash", "amountKobo": 1_000i64
    }), token.clone()).unwrap()["id"].as_str().unwrap().to_string();
    assert!(macsuite_core::desk::payment_forfeit_impl(&mut conn, json!({ "paymentId": dep3 }), token.clone()).is_err(),
        "a guest who checked in keeps their deposit");

    // A second no-show still awaiting the desk's word: the list marks it.
    let noshow2 = make_booking(&mut conn, "r201", &day(-2), &day(0));
    let _dep4 = macsuite_core::desk::payment_record_impl(&mut conn, json!({
        "bookingId": noshow2, "category": "deposit", "method": "cash", "amountKobo": 5_000i64
    }), token.clone()).unwrap()["id"].as_str().unwrap().to_string();

    // The kept money is the month's earned revenue, net revenue included:
    // the books before and after the forfeit differ by exactly the deposit.
    let pre = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({}), token.clone()).expect("the P&L reads");
    macsuite_core::desk::payment_forfeit_impl(&mut conn, json!({ "paymentId": dep }), token.clone())
        .expect("a passed 12:00 no-show forfeits");
    assert!(macsuite_core::desk::payment_forfeit_impl(&mut conn, json!({ "paymentId": dep }), token.clone()).is_err(),
        "a deposit forfeits once");
    let pnl = macsuite_core::accounting::profit_and_loss_impl(&conn, json!({}), token.clone()).expect("the P&L reads again");
    assert_eq!(pnl["revenue"]["forfeitedKobo"].as_i64(), Some(3_000), "the forfeited deposit reads as earned revenue");
    assert_eq!(
        pnl["revenue"]["netKobo"].as_i64(),
        Some(pre["revenue"]["netKobo"].as_i64().unwrap_or(0) + 3_000),
        "net revenue carries the forfeited deposit"
    );

    // The payments list flags the forfeited row and marks what is still
    // forfeitable; a receptionist can never mark it.
    let pays = macsuite_core::desk::payments_list_impl(&conn, json!({}), token.clone()).expect("the payments list reads");
    let rows = pays["rows"].as_array().unwrap();
    let forfeited_row = rows.iter().find(|r| r["forfeited"].as_bool() == Some(true)).expect("the forfeited row shows");
    assert_eq!(forfeited_row["amountKobo"].as_i64(), Some(3_000));
    assert_eq!(forfeited_row["forfeitable"].as_bool(), Some(false));
    assert_eq!(rows.iter().filter(|r| r["forfeitable"].as_bool() == Some(true)).count(), 1,
        "only the past-arrival no-show awaiting the desk's word shows as forfeitable");
    let reception = session(&conn, "reception");
    assert!(macsuite_core::desk::payment_forfeit_impl(&mut conn, json!({ "paymentId": dep2 }), reception).is_err(),
        "only a manager or administrator forfeits a deposit");
}

// ---- Correction list #5 item 5: the payment segment opens to the service
// outlets, scoped to their own divisions; the desk keeps the full ledger. ----

#[test]
fn payments_ledger_scopes_service_roles_to_their_outlets() {
    let mut conn = db();
    seed(&conn);
    let id = make_booking(&mut conn, "r101", &day(-1), &day(1));
    let token = session(&conn, "manager");
    booking_check_in_impl(&mut conn, id.clone(), token.clone()).expect("check in");
    // A folio dinner the desk posted for the guest, plus a plain deposit.
    charge_add_impl(&mut conn, json!({
        "bookingId": id, "category": "restaurant", "description": "dinner",
        "amountKobo": 20000
    }), token.clone()).expect("the folio charge posts");
    payment_record_impl(&mut conn, json!({
        "bookingId": id, "category": "deposit", "method": "cash",
        "amountKobo": 155_000i64, "details": "night one", "paidAt": "2026-12-15T16:16:00Z"
    }), token.clone()).expect("deposit records");
    // The outlets' POS collections: one restaurant, one bar.
    let bar = pos_docket_create_impl(&mut conn, json!({
        "division": "bar", "customerType": "walk_in", "orderType": "dine_in", "guestName": ""
    }), token.clone()).expect("bar docket");
    pos_docket_item_add_impl(&mut conn, json!({
        "docketId": bar["id"].as_str().unwrap(), "name": "Beer bottle", "unitKobo": 60000, "quantity": 1
    }), token.clone()).expect("bar item adds");
    pos_payment_add_impl(&mut conn, json!({
        "docketId": bar["id"].as_str().unwrap(), "method": "cash", "amountKobo": 50000
    }), token.clone()).expect("bar payment");
    let rest = pos_docket_create_impl(&mut conn, json!({
        "division": "restaurant", "customerType": "walk_in", "orderType": "dine_in", "guestName": "Ada Obi"
    }), token.clone()).expect("restaurant docket");
    pos_docket_item_add_impl(&mut conn, json!({
        "docketId": rest["id"].as_str().unwrap(), "name": "Jollof plate", "unitKobo": 350000, "quantity": 1
    }), token.clone()).expect("restaurant item adds");
    pos_payment_add_impl(&mut conn, json!({
        "docketId": rest["id"].as_str().unwrap(), "method": "cash", "amountKobo": 12000
    }), token.clone()).expect("restaurant payment");
    // A waiter signs in and reads the payment segment.
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('sw1','Waiter One','waiter1','Waiter','x','2026-12-14T00:00:00Z')", []).unwrap();
    let waiter = issue_session(&conn, "waiter1", 1).expect("waiter session");

    let led = macsuite_core::desk::payments_list_impl(&conn, json!({}), waiter)
        .expect("the waiter reads the payment segment");
    let rows = led["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "the waiter sees the restaurant folio charge and the restaurant POS payment: {:?}", rows);
    assert!(
        rows.iter().all(|r| r["category"].as_str() == Some("restaurant")),
        "no row leaks from another outlet"
    );
    assert_eq!(led["summary"]["balanceKobo"].as_i64(), Some(32000), "the outlet tile totals its own collections");
    assert_eq!(led["outlet"].as_bool(), Some(true), "the ledger reports its outlet scope so the screen swaps the tiles");
    assert_eq!(led["outlets"].as_array().unwrap().len(), 1);
    assert_eq!(led["outlets"].as_array().unwrap()[0].as_str(), Some("restaurant"));

    let all = macsuite_core::desk::payments_list_impl(&conn, json!({}), token)
        .expect("the desk reads the full ledger");
    let rows = all["rows"].as_array().unwrap();
    assert!(
        rows.len() >= 4,
        "the desk sees the deposit, the folio charge and both POS payments"
    );
    assert!(rows.iter().any(|r| r["category"].as_str() == Some("deposit")));
    assert!(all["outlet"].is_null(), "the desk ledger is not outlet-scoped");
}
