//! Audit cleanup (Benedict, Dec 19 2026): a guest update that sends blank
//! fields must not wipe the saved details. Only values with content are
//! written, so a form saved with an empty phone or email keeps what the
//! desk recorded before.

use macsuite_core::desk::guest_update_impl;
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1', 'Manager One', 'manager', 'Manager', 'x', '2026-12-14T00:00:00Z')",
        [],
    )
    .unwrap();
}

fn guest(conn: &Connection) {
    conn.execute(
        "INSERT INTO guests (id, full_name, phone, email, address, notes, created_at) VALUES ('g1', 'Ada Obi', '+2348030000001', 'ada@example.com', '12 Kano Road', 'Late checkin', '2026-12-14T00:00:00Z')",
        [],
    )
    .unwrap();
}

fn field(conn: &Connection, column: &str) -> String {
    conn.query_row(&format!("SELECT {} FROM guests WHERE id = 'g1'", column), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn a_blank_field_in_a_guest_update_wipes_nothing() {
    let mut conn = db();
    seed(&conn);
    guest(&conn);
    let tok = issue_session(&conn, "manager", 1).expect("session issues");
    guest_update_impl(
        &mut conn,
        json!({ "id": "g1", "fullName": "Ada Obi Eze", "phone": "", "email": "   ", "address": "" }),
        tok,
    )
    .expect("the update runs");

    assert_eq!(field(&conn, "full_name"), "Ada Obi Eze");
    assert_eq!(field(&conn, "phone"), "+2348030000001");
    assert_eq!(field(&conn, "email"), "ada@example.com");
    assert_eq!(field(&conn, "address"), "12 Kano Road");
    assert_eq!(field(&conn, "notes"), "Late checkin");
}

#[test]
fn a_real_value_still_writes_through() {
    let mut conn = db();
    seed(&conn);
    guest(&conn);
    let tok = issue_session(&conn, "manager", 1).expect("session issues");
    guest_update_impl(&mut conn, json!({ "id": "g1", "email": "new@example.com" }), tok)
        .expect("the update runs");

    assert_eq!(field(&conn, "email"), "new@example.com");
    assert_eq!(field(&conn, "phone"), "+2348030000001");
}
