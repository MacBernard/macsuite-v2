//! Correction list #4 item 1 (Benedict, Dec 16 2026 ~11:27 PM WAT): the
//! Housekeeping role's write surface is exactly the housekeeping task status
//! and the room status marks. Everything else a housekeeper can see is
//! view-only, and the backend refuses every other write from a Housekeeping
//! sign-in. Run against a real SQLite database (in memory, full schema).

use macsuite_core::accounting::expenditure_add_impl;
use macsuite_core::desk::{
    booking_create_impl, housekeeping_assign_impl, housekeeping_create_impl,
    housekeeping_set_status_impl, payment_record_impl, room_set_state_impl,
};
use macsuite_core::{issue_session, open_in_memory, staff_add_impl};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    let conn = open_in_memory().expect("test database opens");
    conn
}

fn seed(conn: &Connection) {
    // The license gate (Benedict, Dec 19 2026) must not block these tests:
    // a license accepted long ago, covering every module.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-test', 'MS2:test', 'accommodation,restaurant,bar,laundry,accounting', '', '2000-01-01T00:00:00Z', 'manager', '2000-01-01T00:00:00Z', 1)", []).unwrap();
    conn.execute("INSERT INTO room_types (id, name, rate_kobo, updated_at, origin_node) VALUES ('t1','Standard',19250,'2026-12-14T00:00:00Z','node1')", []).unwrap();
    conn.execute("INSERT INTO rooms (id, number, type_id, state, updated_at, origin_node) VALUES ('r101','101','t1','dirty','2026-12-14T00:00:00Z','node1')", params![]).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','House One','hk','Housekeeping','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, logo_data_url, palette_brand, palette_accent, bank_name, bank_account_name, bank_account_number, rc_number, director_email, manager_signature, hotel_stamp, checkout_time, features, lock_vendor, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel','','','','','','','','','','','','','','','12:00','{}','manual',1,'2026-12-14T00:00:00Z','2026-12-14T00:00:00Z','node1')", []).unwrap();
    // One open clean task on the dirty room.
    conn.execute("INSERT INTO housekeeping_tasks (id, room_id, task, status, notes, created_at, updated_at, origin_node) VALUES ('hk1','r101','clean','pending','','2026-12-16T00:00:00Z','2026-12-16T00:00:00Z','node1')", []).unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn refuse(_conn: &mut Connection, what: &str, err: String) {
    assert!(err.contains("not allowed to do this"), "{} failed with the wrong refusal: {}", what, err);
}

#[test]
fn housekeeping_mints_through_the_rank_order() {
    let mut conn = db();
    seed(&conn);
    // The Administrator mints a Housekeeping account: the strict order allows
    // assigning a lower privilege.
    let tok = session(&conn, "manager");
    let made = staff_add_impl(&mut conn, json!({
        "fullName": "Second Attendant", "username": "hk2", "role": "Housekeeping", "password": "pass123"
    }), tok);
    assert!(made.is_ok(), "a Manager must be able to mint a Housekeeping account: {:?}", made.err());
    // The housekeeper can never mint anything: every other role outranks it.
    let tok_hk = session(&conn, "hk");
    let up = staff_add_impl(&mut conn, json!({
        "fullName": "Climber", "username": "climber", "role": "Reception", "password": "pass123"
    }), tok_hk);
    refuse(&mut conn, "staff_add from housekeeping", up.err().unwrap());
}

#[test]
fn housekeeping_marks_room_status() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "hk");
    // Out of order, then back in service: the two marks item 1 names.
    room_set_state_impl(&mut conn, "r101".into(), "out_of_order".into(), tok.clone())
        .expect("housekeeping marks a room out of order");
    let state: String = conn.query_row("SELECT state FROM rooms WHERE id='r101'", [], |r| r.get(0)).unwrap();
    assert_eq!(state, "out_of_order");
    room_set_state_impl(&mut conn, "r101".into(), "ready".into(), tok.clone())
        .expect("housekeeping brings the room back in service");
    let state: String = conn.query_row("SELECT state FROM rooms WHERE id='r101'", [], |r| r.get(0)).unwrap();
    assert_eq!(state, "ready");
    // Marking a dirty room clean is the same room status mark.
    conn.execute("UPDATE rooms SET state='dirty' WHERE id='r101'", []).unwrap();
    room_set_state_impl(&mut conn, "r101".into(), "ready".into(), tok).expect("housekeeping marks the room clean");
}

#[test]
fn housekeeping_works_the_task_list_but_not_the_management_controls() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "hk");
    // Start, complete: the housekeeper's own work.
    housekeeping_set_status_impl(&mut conn, "hk1".into(), "in_progress".into(), tok.clone())
        .expect("housekeeping starts a task");
    housekeeping_set_status_impl(&mut conn, "hk1".into(), "done".into(), tok.clone())
        .expect("housekeeping completes a task");
    // Completing the clean returns the room to service.
    let state: String = conn.query_row("SELECT state FROM rooms WHERE id='r101'", [], |r| r.get(0)).unwrap();
    assert_eq!(state, "ready", "completing a clean task must return the room to service");
    // Creating tasks and assigning staff stay with the desk.
    let made = housekeeping_create_impl(&mut conn, json!({"roomId": "r101", "task": "clean"}), tok.clone());
    refuse(&mut conn, "housekeeping_create from housekeeping", made.err().unwrap());
    let assigned = housekeeping_assign_impl(&mut conn, "hk1".into(), "s2".into(), tok.clone());
    refuse(&mut conn, "housekeeping_assign from housekeeping", assigned.err().unwrap());
}

#[test]
fn housekeeping_is_view_only_everywhere_else() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "hk");
    // Bookings: refused.
    let booking = booking_create_impl(&mut conn, json!({
        "checkIn": "2026-12-20", "checkOut": "2026-12-21", "source": "reservation",
        "rooms": [{"roomId": "r101"}],
        "guest": {"fullName": "Guest", "phone": "08000000001"},
        "checkInNow": false
    }), tok.clone());
    refuse(&mut conn, "booking_create from housekeeping", booking.err().unwrap());
    // Payments: refused.
    let pay = payment_record_impl(&mut conn, json!({"bookingId": "b1", "category": "deposit", "method": "cash", "amount": 1000}), tok.clone());
    refuse(&mut conn, "payment_record from housekeeping", pay.err().unwrap());
    // Expenditures: refused.
    let exp = expenditure_add_impl(&mut conn, json!({"department": "Restaurant", "category": "Food", "description": "x", "amount": 1000, "day": "2026-12-16"}), tok.clone());
    refuse(&mut conn, "expenditure_add from housekeeping", exp.err().unwrap());
    // Staff accounts: refused.
    let staff = staff_add_impl(&mut conn, json!({
        "fullName": "Nope", "username": "nope", "role": "Housekeeping", "password": "pass123"
    }), tok);
    refuse(&mut conn, "staff_add from housekeeping", staff.err().unwrap());
}
