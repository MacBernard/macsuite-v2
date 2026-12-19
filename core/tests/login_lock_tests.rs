//! Audit fix 5 (Benedict, Dec 19 2026 "let's start fixing it one by one"):
//! the login throttle and session hygiene. Five wrong passwords for one
//! username lock that username out for fifteen minutes on the hotel's own
//! machine, a correct password clears the count, and every sign-in sweeps
//! expired sessions out of the table.

use macsuite_core::db::{issue_session, login_impl};
use macsuite_core::open_in_memory;
use rusqlite::Connection;
use sha2::{Digest, Sha256};

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn ready(conn: &Connection, username: &str, password: &str) {
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, setup_complete) VALUES ('hp', 'Lock Test Hotel', 1)",
        [],
    )
    .unwrap();
    // The legacy sha256(username:password) shape, which login verifies and
    // upgrades in place, so a correct password is testable without argon2.
    let mut h = Sha256::new();
    h.update(username.as_bytes());
    h.update(b":");
    h.update(password.as_bytes());
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES (?1, 'Lock Test', ?2, 'Reception', ?3, '2026-12-19T00:00:00Z')",
        rusqlite::params![format!("s-{username}"), username, hex::encode(h.finalize())],
    )
    .unwrap();
}

fn login(conn: &Connection, username: &str, password: &str) -> serde_json::Value {
    login_impl(conn, username.to_string(), password.to_string()).expect("login answers")
}

#[test]
fn five_wrong_passwords_lock_the_username_out() {
    let conn = db();
    ready(&conn, "lockme", "welcome1");
    for _ in 0..5 {
        let r = login(&conn, "lockme", "wrongpass");
        assert_eq!(r["ok"], false, "{r}");
        assert!(r["error"].as_str().unwrap().contains("Incorrect"), "{r}");
    }
    // Even the correct password is refused while the lock stands, and the
    // message says how long, not that the password was right.
    let r = login(&conn, "lockme", "welcome1");
    assert!(
        r["error"].as_str().unwrap().contains("Too many failed attempts"),
        "{r}"
    );
    // A username that does not exist is not throttled: a stranger probing
    // random names cannot lock an account they never touched.
    let r = login(&conn, "stranger", "whatever");
    assert!(r["error"].as_str().unwrap().contains("Incorrect"), "{r}");
}

#[test]
fn a_correct_password_clears_the_count() {
    let conn = db();
    ready(&conn, "clearme", "welcome1");
    for _ in 0..4 {
        let _ = login(&conn, "clearme", "nope");
    }
    let r = login(&conn, "clearme", "welcome1");
    assert_eq!(r["ok"], true, "the legacy path verifies: {r}");
    // The count restarted, so one more failure must not lock.
    let r = login(&conn, "clearme", "nope");
    assert!(r["error"].as_str().unwrap().contains("Incorrect"), "{r}");
    let r = login(&conn, "clearme", "welcome1");
    assert_eq!(r["ok"], true, "{r}");
}

#[test]
fn sign_in_sweeps_expired_sessions() {
    let conn = db();
    ready(&conn, "sweeper", "welcome1");
    conn.execute(
        "INSERT INTO sessions (token, username, created_at, expires_at) VALUES ('old', 'sweeper', '2026-12-01T00:00:00Z', '2026-12-02T00:00:00Z')",
        [],
    )
    .unwrap();
    let live = issue_session(&conn, "sweeper", 12).expect("session issues");
    let r = login(&conn, "sweeper", "welcome1");
    assert_eq!(r["ok"], true, "{r}");
    let old: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions WHERE token = 'old'", [], |r| r.get(0))
        .unwrap();
    let kept: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions WHERE token = ?1", [&live], |r| r.get(0))
        .unwrap();
    assert_eq!(old, 0, "the expired session is gone");
    assert_eq!(kept, 1, "the live session survives");
}
