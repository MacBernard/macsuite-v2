//! LAN stage 2 (Benedict, Dec 18 2026): onboarding's offline/online and
//! host/client choice. The host issues the hotel's join code, answers the
//! hello with its identity, and a client machine joins with one tap and
//! stores the host; a stranger on the network never sees the hotel's bank
//! details in the profile.

use macsuite_core::db::{issue_session, open_in_memory};
use macsuite_core::lan::{
    lan_client_connect_impl, lan_client_get_impl, lan_identity, lan_join_code,
    lan_join_code_get_impl, lan_join_code_matches, start,
};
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

fn seeded_with_bank() -> rusqlite::Connection {
    let conn = seeded();
    conn.execute(
        "UPDATE hotel_profile SET bank_name = 'Zenith Bank', bank_account_name = 'Cactus Hotels Ltd', bank_account_number = '0123456789' WHERE id = 'hp1'",
        [],
    )
    .unwrap();
    conn
}

fn post_path(port: u16, path: &str, body: &str) -> (u16, Value) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("the host is listening");
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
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

fn post(port: u16, body: &str) -> (u16, Value) {
    post_path(port, "/cmd", body)
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

#[test]
fn the_join_code_is_stable_formatted_and_gated() {
    let conn = seeded();
    let admin = issue_session(&conn, "admin", 1).unwrap();
    let manager = issue_session(&conn, "manager", 1).unwrap();
    let first = lan_join_code_get_impl(&conn, &admin).unwrap();
    let code = first["code"].as_str().expect("a join code").to_string();
    assert_eq!(code.len(), 9, "{code}");
    assert_eq!(&code[4..5], "-", "{code}");
    for (i, c) in code.chars().enumerate() {
        if i == 4 {
            continue;
        }
        assert!("ACDEFGHJKLMNPQRSTUVWXYZ23456789".contains(c), "{code}");
    }
    // Stable: the second read returns the same code, never a new one.
    let again = lan_join_code_get_impl(&conn, &admin).unwrap();
    assert_eq!(again["code"].as_str(), Some(code.as_str()));
    // A manager cannot read it: the code decides which machines may pair
    // with the hotel, and that stays with the Administrator.
    assert!(lan_join_code_get_impl(&conn, &manager).is_err());
    // After setup, a reader without a session is refused too.
    assert!(lan_join_code_get_impl(&conn, "").is_err());
}

#[test]
fn the_code_still_issues_during_onboarding_without_a_session() {
    // A fresh database: setup is not complete, so the wizard may read the
    // code before anybody has signed in.
    let conn = open_in_memory().unwrap();
    let res = lan_join_code_get_impl(&conn, "").unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true), "{res}");
    assert!(res["code"].as_str().unwrap().contains('-'));
}

#[test]
fn matching_ignores_the_dash_and_the_case() {
    assert!(lan_join_code_matches("ABCD-EFGH", "abcd efgh"));
    assert!(lan_join_code_matches("ABCD-EFGH", "ABCDEFGH"));
    assert!(!lan_join_code_matches("ABCD-EFGH", "ABCD-EFGJ"));
    assert!(!lan_join_code_matches("ABCD-EFGH", "   "));
}

#[test]
fn the_discovery_identity_carries_no_join_code() {
    let conn = seeded();
    let id = lan_identity(&conn);
    assert_eq!(id["app"].as_str(), Some("MacSuite v2"), "{id}");
    assert_eq!(id["hotelName"].as_str(), Some("Cactus Hotel"), "{id}");
    assert!(id["hotelId"].as_str().is_some(), "{id}");
    assert!(id.get("code").is_none(), "the identity never carries the join code");
}

#[test]
fn the_client_joins_the_host_with_one_tap() {
    let mut host_conn = seeded();
    let _admin = issue_session(&host_conn, "admin", 1).unwrap();
    let host_db = Arc::new(Mutex::new(host_conn));
    let port = free_port();
    let server = start(host_db.clone(), port).unwrap();

    // The hello answers who the hotel is, with no join code needed.
    let (status, hello) = post_path(port, "/lan/hello", "{}");
    assert_eq!(status, 200);
    assert_eq!(hello["ok"].as_bool(), Some(true), "{hello}");
    assert_eq!(hello["hotelName"].as_str(), Some("Cactus Hotel"), "{hello}");
    assert!(hello["hotelId"].as_str().is_some(), "{hello}");
    assert!(hello.get("code").is_none(), "the hello never carries the join code");

    // One tap: the client connects and stores the host.
    let client = open_in_memory().unwrap();
    let res = lan_client_connect_impl(&client, json!({ "addr": "127.0.0.1", "port": port })).unwrap();
    assert_eq!(res["ok"].as_bool(), Some(true), "{res}");
    assert_eq!(res["hotelName"].as_str(), Some("Cactus Hotel"), "{res}");
    let got = lan_client_get_impl(&client).unwrap();
    assert_eq!(got["client"]["hotelName"].as_str(), Some("Cactus Hotel"), "{got}");
    assert_eq!(got["client"]["port"].as_u64(), Some(port as u64), "{got}");

    // The address-by-hand path verifies the join code when one is given.
    let wrong = open_in_memory().unwrap();
    let err = lan_client_connect_impl(&wrong, json!({ "addr": "127.0.0.1", "port": port, "joinCode": "AAAA-BBBB" }));
    assert!(err.is_err(), "{err:?}");
    let host_code = {
        let c = host_db.lock().unwrap();
        lan_join_code(&c)
    };
    let right = open_in_memory().unwrap();
    let res2 = lan_client_connect_impl(&right, json!({ "addr": "127.0.0.1", "port": port, "joinCode": host_code })).unwrap();
    assert_eq!(res2["hotelName"].as_str(), Some("Cactus Hotel"), "{res2}");

    // An address nothing answers on fails in plain language.
    let unreachable = open_in_memory().unwrap();
    let err2 = lan_client_connect_impl(&unreachable, json!({ "addr": "127.0.0.1", "port": 1 }));
    assert!(err2.is_err(), "{err2:?}");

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

#[test]
fn a_stranger_on_the_network_sees_no_bank_details() {
    let mut host_conn = seeded_with_bank();
    let admin = issue_session(&host_conn, "admin", 1).unwrap();
    let port = free_port();
    let server = start(Arc::new(Mutex::new(host_conn)), port).unwrap();
    // No token: the public shape. The bank stays on the host.
    let (_, public_profile) = post(port, r#"{"cmd":"profile_get","args":{}}"#);
    assert_eq!(public_profile["hotelName"].as_str(), Some("Cactus Hotel"), "{public_profile}");
    assert_eq!(public_profile["bankAccountNumber"], Value::Null, "{public_profile}");
    assert_eq!(public_profile["bankName"], Value::Null, "{public_profile}");
    // Signed in: the full profile, because a client machine prints the
    // hotel's invoices, which carry the bank block.
    let (_, full) = post(port, &format!(r#"{{"cmd":"profile_get","args":{{"token":"{admin}"}}}}"#));
    assert_eq!(full["bankAccountNumber"].as_str(), Some("0123456789"), "{full}");
    server.stop();
}
