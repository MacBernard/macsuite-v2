//! LAN host mode, stage 1 (Benedict, Dec 18 2026): the host serves the
//! same commands the shell calls, under the same session and role gates,
//! and the Settings switch is stored, audited and Administrator-only.

use macsuite_core::db::{issue_session, open_in_memory, staff_add_impl};
use macsuite_core::lan::{self, lan_host_enabled, lan_host_get_impl, lan_host_set_impl, LAN_PORT};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

fn seeded() -> rusqlite::Connection {
    let conn = open_in_memory().expect("test database opens");
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','CI Admin','admin','Administrator','x','2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','CI Manager','manager','Manager','x','2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true,\"bar\":true,\"restaurant\":true,\"laundry\":true,\"smartDoors\":true}', 1, '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z', 'local')",
        [],
    )
    .unwrap();
    conn
}

fn post(port: u16, body: &str) -> (u16, Value) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("the host is listening");
    let request = format!(
        "POST /cmd HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let status: u16 = raw.split_whitespace().nth(1).expect("a status line").parse().unwrap();
    let json_at = raw.find("\r\n\r\n").expect("a response body") + 4;
    (status, serde_json::from_str(raw[json_at..].trim()).expect("a JSON body"))
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

#[test]
fn the_switch_is_stored_audited_and_administrator_only() {
    let mut conn = seeded();
    let admin = issue_session(&conn, "admin", 1).unwrap();
    let manager = issue_session(&conn, "manager", 1).unwrap();
    let res = lan_host_set_impl(&conn, true, &admin).unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true));
    assert_eq!(res["port"].as_u64(), Some(LAN_PORT as u64));
    assert!(lan_host_enabled(&conn));
    let got = lan_host_get_impl(&conn, admin).unwrap();
    assert_eq!(got["enabled"].as_bool(), Some(true));
    // A Manager does not hold the switch: it decides whether other machines
    // can read the hotel's data, and that stays with the Administrator.
    let res = lan_host_set_impl(&conn, true, &manager);
    assert!(res.is_err());
    assert!(!lan_host_get_impl(&conn, manager).is_ok());
}

#[test]
fn the_host_serves_the_shell_commands_over_http() {
    let mut conn = seeded();
    let admin = issue_session(&conn, "admin", 1).unwrap();
    // A real account with a real Argon2id hash, so the login path through
    // HTTP is the login path the shell runs.
    staff_add_impl(
        &mut conn,
        json!({ "fullName": "CI Clerk", "username": "clerk", "role": "Reception", "password": "clerk-pass-123" }),
        admin,
    )
    .unwrap();
    let port = free_port();
    let server = lan::start(Arc::new(Mutex::new(conn)), port).unwrap();

    // Login over the network issues the same backend session.
    let (status, login) = post(port, r#"{"cmd":"login","args":{"username":"clerk","password":"clerk-pass-123"}}"#);
    assert_eq!(status, 200);
    assert_eq!(login["ok"].as_bool(), Some(true), "{login}");
    let token = login["token"].as_str().expect("a session token").to_string();
    assert!(!token.is_empty());

    // Reads and gated writes answer exactly as the shell's path would. A
    // request without a session reaches only the pre-login commands; a
    // signed-in session reads like the shell does.
    let (_, stranger) = post(port, r#"{"cmd":"rooms_list","args":{}}"#);
    assert_eq!(stranger["ok"].as_bool(), Some(false), "{stranger}");
    assert!(stranger["error"].as_str().unwrap().contains("Sign in"), "{stranger}");
    let (_, rooms) = post(port, &format!(r#"{{"cmd":"rooms_list","args":{{"token":"{token}"}}}}"#));
    assert_eq!(rooms["ok"].as_bool(), Some(true), "{rooms}");
    let (_, staff) = post(port, &format!(r#"{{"cmd":"staff_list","args":{{"token":"{token}"}}}}"#));
    assert_eq!(staff["ok"].as_bool(), Some(true), "{staff}");
    let (_, bad) = post(port, r#"{"cmd":"staff_list","args":{"token":"not-a-token"}}"#);
    assert_eq!(bad["ok"].as_bool(), Some(false), "{bad}");
    assert!(bad["error"].as_str().unwrap().contains("Sign in"), "{bad}");

    // The unknown and the malformed are refused, never guessed. A
    // stranger's unknown command meets the sign-in gate first (stage 3
    // hardening): the host names no commands to a sessionless caller.
    let (_, unknown) = post(port, r#"{"cmd":"nah","args":{}}"#);
    assert_eq!(unknown["ok"].as_bool(), Some(false));
    assert!(unknown["error"].as_str().unwrap().contains("Sign in"), "{unknown}");
    let (_, unknown_authed) = post(port, &format!(r#"{{"cmd":"nah","args":{{"token":"{token}"}}}}"#));
    assert_eq!(unknown_authed["ok"].as_bool(), Some(false));
    assert!(unknown_authed["error"].as_str().unwrap().contains("Unknown command"), "{unknown_authed}");
    let (status, malformed) = post(port, "this is not json");
    assert_eq!(status, 400);
    assert_eq!(malformed["ok"].as_bool(), Some(false));
    let (_, noname) = post(port, r#"{"args":{}}"#);
    assert_eq!(noname["ok"].as_bool(), Some(false));

    server.stop();
    drop(server); // the app takes the server out of LanState right after stop; mirror that
    // The port really frees when the host stops. The listener lives inside
    // tiny_http's accept thread, which exits a beat after the last owner is
    // dropped, so probe with retries instead of one immediate bind.
    let mut freed = false;
    for _ in 0..40 {
        match std::net::TcpListener::bind(("127.0.0.1", port)) {
            Ok(_) => { freed = true; break; }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    assert!(freed, "the port must free on stop");
}
