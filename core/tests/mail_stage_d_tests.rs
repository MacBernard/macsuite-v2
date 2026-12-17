//! Correction list #6 items 2, 3 (Benedict, Dec 17 2026): mail. The SMTP
//! settings live with the Administrator (the Developer passes every gate) and
//! every signed-in staff role may send; the password never reaches a response
//! or an audit row, and every send is validated before the network is touched.

use macsuite_core::db::{mail_config_get_impl, mail_config_save_impl, mail_send_impl};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::{json, Value};

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Admin One','admin','Administrator','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Manager One','manager','Manager','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Reception One','reception','Reception','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s4','Developer One','dev','Developer','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s5','Housekeeper One','hk','Housekeeping','x','2026-12-17T00:00:00Z')", []).unwrap();
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true,\"bar\":true,\"restaurant\":true,\"laundry\":true,\"smartDoors\":true}', 1, '2026-12-17T00:00:00Z', '2026-12-17T00:00:00Z', 'local')",
        [],
    )
    .unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn full() -> Value {
    json!({
        "host": "smtp.gmail.com", "port": 587,
        "username": "front.desk@cactushotel.com", "password": "app-pass-1",
        "fromName": "Cactus Hotel Gombe", "secure": "starttls"
    })
}

#[test]
fn the_administrator_saves_the_mail_server_and_the_password_stays_hidden() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");
    let res = mail_config_save_impl(&mut conn, full(), admin.clone()).unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let got = mail_config_get_impl(&conn, admin).unwrap();
    assert_eq!(got["configured"].as_bool(), Some(true));
    assert_eq!(got["host"].as_str(), Some("smtp.gmail.com"));
    assert_eq!(got["port"].as_u64(), Some(587));
    assert_eq!(got["hasPassword"].as_bool(), Some(true));
    assert!(got.get("password").is_none(), "the password must never leave the database");
    let after: String = conn
        .query_row(
            "SELECT after_json FROM audit_log WHERE action = 'mail.config' ORDER BY at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(after.contains("smtp.gmail.com"));
    assert!(!after.contains("app-pass-1"), "the password must never reach the audit trail");
}

#[test]
fn the_developer_passes_the_mail_gate_and_the_desk_does_not() {
    let mut conn = db();
    seed(&conn);
    let dev = session(&conn, "dev");
    let res = mail_config_save_impl(&mut conn, full(), dev).unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let dev = session(&conn, "dev");
    let got = mail_config_get_impl(&conn, dev).unwrap();
    assert_eq!(got["configured"].as_bool(), Some(true));
    let manager = session(&conn, "manager");
    assert!(mail_config_save_impl(&mut conn, full(), manager).is_err());
    let manager = session(&conn, "manager");
    assert!(mail_config_get_impl(&conn, manager).is_err());
    let reception = session(&conn, "reception");
    assert!(mail_config_save_impl(&mut conn, full(), reception).is_err());
}

#[test]
fn an_empty_password_keeps_the_saved_secret() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");
    mail_config_save_impl(&mut conn, full(), admin.clone()).unwrap();
    let mut changed = full();
    changed["host"] = json!("mail.cactushotel.com");
    changed["password"] = json!("");
    let res = mail_config_save_impl(&mut conn, changed, admin).unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    let got = mail_config_get_impl(&conn, session(&conn, "admin")).unwrap();
    assert_eq!(got["host"].as_str(), Some("mail.cactushotel.com"));
    assert_eq!(got["hasPassword"].as_bool(), Some(true));
}

#[test]
fn broken_settings_are_refused_before_they_are_saved() {
    let mut conn = db();
    seed(&conn);
    let admin = session(&conn, "admin");
    let mut bad = full();
    bad["host"] = json!("");
    assert!(mail_config_save_impl(&mut conn, bad, admin.clone()).is_err());
    let mut bad = full();
    bad["port"] = json!(0);
    assert!(mail_config_save_impl(&mut conn, bad, admin.clone()).is_err());
    let mut bad = full();
    bad["port"] = json!(70000);
    assert!(mail_config_save_impl(&mut conn, bad, admin.clone()).is_err());
    let mut bad = full();
    bad["username"] = json!("reception");
    assert!(mail_config_save_impl(&mut conn, bad, admin.clone()).is_err());
    let mut bad = full();
    bad["secure"] = json!("ssl");
    assert!(mail_config_save_impl(&mut conn, bad, admin.clone()).is_err());
    let mut bad = full();
    bad["password"] = json!("");
    let err = mail_config_save_impl(&mut conn, bad, admin).unwrap_err();
    assert!(err.contains("password"), "first save without a password says so, got: {}", err);
}

#[test]
fn mail_send_validates_before_it_touches_the_network_and_reports_an_unset_server() {
    let mut conn = db();
    seed(&conn);
    // Reception passes the send gate; with nothing configured the error is
    // the unset server, never a role refusal.
    let reception = session(&conn, "reception");
    let err = mail_send_impl(
        &mut conn,
        json!({"to": "guest@example.com", "subject": "Hello", "bodyHtml": "<p>Hi</p>"}),
        reception,
    )
    .unwrap_err();
    assert!(err.contains("not set up"), "the desk may send; the error must be the unset server, got: {}", err);
    let admin = session(&conn, "admin");
    mail_config_save_impl(&mut conn, full(), admin).unwrap();
    // From here every failure is a validation failure that fires before any
    // network attempt, so the tests stay offline.
    let reception = session(&conn, "reception");
    let err = mail_send_impl(
        &mut conn,
        json!({"to": "not-an-address", "subject": "Hi", "bodyHtml": "<p>Hi</p>"}),
        reception,
    )
    .unwrap_err();
    assert!(err.contains("not a valid email"), "got: {}", err);
    let reception = session(&conn, "reception");
    let err = mail_send_impl(
        &mut conn,
        json!({"to": "guest@example.com", "subject": "", "bodyHtml": "<p>Hi</p>"}),
        reception,
    )
    .unwrap_err();
    assert!(err.contains("subject"), "got: {}", err);
    let hk = session(&conn, "hk");
    let err = mail_send_impl(
        &mut conn,
        json!({"to": "guest@example.com", "subject": "Hi", "bodyHtml": "   "}),
        hk,
    )
    .unwrap_err();
    assert!(err.contains("body"), "got: {}", err);
}
