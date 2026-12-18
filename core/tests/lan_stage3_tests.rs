//! LAN stage 3 (Benedict, Dec 18 2026): online replication over the same
//! transport. A machine joins the hotel's mirror, seeds a full copy from a
//! snapshot, then pushes and pulls changes in one round trip; concurrent
//! edits settle by last-writer-wins and the losing side is logged, never
//! lost; a stranger without the join code syncs nothing, and a request
//! without a session reads nothing from the host.

use macsuite_core::db::{issue_session, node_id, open_in_memory};
use macsuite_core::lan::{lan_join_code, lan_online_join_impl, lan_sync_run_impl, lan_sync_target_get_impl, start};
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

fn with_data() -> rusqlite::Connection {
    let conn = seeded();
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, rev, origin_node) VALUES ('s3','Ada Obi','ada','Reception','x','2026-12-18T08:00:00Z','2026-12-18T08:00:00Z',1,'hub')",
        [],
    )
    .unwrap();
    conn
}

fn count(conn: &rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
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

fn staff_name(conn: &rusqlite::Connection, id: &str) -> String {
    conn.query_row("SELECT full_name FROM staff WHERE id = ?1", [id], |r| r.get(0))
        .unwrap()
}

#[test]
fn two_machines_converge_and_the_seed_happens_once() {
    let mut hub_conn = with_data();
    let port = free_port();
    let hub_db = Arc::new(Mutex::new(hub_conn));
    let server = start(hub_db.clone(), port).unwrap();
    let code = {
        let c = hub_db.lock().unwrap();
        lan_join_code(&c)
    };

    // The spoke joins by address with the join code and seeds a full copy.
    let spoke = open_in_memory().unwrap();
    let r1 = lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    assert_eq!(r1["ok"].as_bool(), Some(true), "{r1}");
    assert_eq!(r1["seeded"].as_bool(), Some(true), "{r1}");
    assert_eq!(count(&spoke, "SELECT COUNT(*) FROM staff WHERE role != 'Developer'"), 3, "the seed carried the staff");
    assert_eq!(count(&spoke, "SELECT COUNT(*) FROM hotel_profile"), 1, "the seed carried the hotel");
    assert_eq!(count(&spoke, "SELECT COUNT(*) FROM sync_outbox"), 0, "seeded rows stay out of the spoke's outbox");

    // A second run pushes nothing and pulls nothing: the seed happened once.
    let r2 = lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    assert_eq!(r2["seeded"].as_bool(), Some(false), "{r2}");
    assert_eq!(r2["pushed"].as_i64(), Some(0), "{r2}");
    assert_eq!(r2["pulled"].as_i64(), Some(0), "{r2}");

    // Both machines write at once; the next sync converges them.
    {
        let mut c = hub_db.lock().unwrap();
        c.execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, rev, origin_node) VALUES ('s4','Bala Musa','bala','Housekeeping','x','2026-12-18T11:00:00Z','2026-12-18T11:00:00Z',1,'hub')",
            [],
        )
        .unwrap();
    }
    let spoke_node = node_id(&spoke);
    spoke
        .execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, rev, origin_node) VALUES ('s5','Grace Danjuma','grace','Cashier','x','2026-12-18T11:05:00Z','2026-12-18T11:05:00Z',1,?1)",
            [spoke_node.as_str()],
        )
        .unwrap();
    let r3 = lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    assert_eq!(r3["pushed"].as_i64(), Some(1), "{r3}");
    assert_eq!(r3["pulled"].as_i64(), Some(1), "{r3}");
    assert_eq!(count(&spoke, "SELECT COUNT(*) FROM staff WHERE role != 'Developer'"), 5, "{r3}");
    {
        let c = hub_db.lock().unwrap();
        assert_eq!(count(&c, "SELECT COUNT(*) FROM staff WHERE role != 'Developer'"), 5, "the hub took the spoke's row");
    }

    // A quiet run moves nothing: the echo of the spoke's own row is
    // filtered, and the acked entries are retired.
    let r4 = lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    assert_eq!(r4["pushed"].as_i64(), Some(0), "{r4}");
    assert_eq!(r4["pulled"].as_i64(), Some(0), "{r4}");
    assert_eq!(count(&spoke, "SELECT COUNT(*) FROM sync_outbox"), 0, "{r4}");

    server.stop();
}

#[test]
fn concurrent_edits_settle_by_last_writer_and_the_loser_is_logged() {
    let mut hub_conn = with_data();
    let port = free_port();
    let hub_db = Arc::new(Mutex::new(hub_conn));
    let server = start(hub_db.clone(), port).unwrap();
    let code = {
        let c = hub_db.lock().unwrap();
        lan_join_code(&c)
    };
    let spoke = open_in_memory().unwrap();
    lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();

    // The spoke creates a row of its own and both sides level it first.
    let spoke_node = node_id(&spoke);
    spoke
        .execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, rev, origin_node) VALUES ('s6','Hauwa Ali','hauwa','Waiter','x','2026-12-18T12:00:00Z','2026-12-18T12:00:00Z',1,?1)",
            [spoke_node.as_str()],
        )
        .unwrap();
    lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    {
        let c = hub_db.lock().unwrap();
        assert_eq!(count(&c, "SELECT COUNT(*) FROM staff WHERE role != 'Developer'"), 4);
    }

    // Both edit the same row; the hub's edit is the later one.
    spoke
        .execute(
            "UPDATE staff SET full_name = 'Hauwa Ali-Spoke', updated_at = '2026-12-18T12:30:00Z' WHERE id = 's6'",
            [],
        )
        .unwrap();
    {
        let mut c = hub_db.lock().unwrap();
        c.execute(
            "UPDATE staff SET full_name = 'Hauwa Ali-Hub', updated_at = '2026-12-18T13:00:00Z' WHERE id = 's6'",
            [],
        )
        .unwrap();
    }
    let r = lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    assert_eq!(r["ok"].as_bool(), Some(true), "{r}");
    // The later write wins on both machines; the losing edit is logged for
    // the Administrator, never dropped silently.
    assert_eq!(staff_name(&spoke, "s6"), "Hauwa Ali-Hub");
    {
        let c = hub_db.lock().unwrap();
        assert_eq!(staff_name(&c, "s6"), "Hauwa Ali-Hub");
        assert!(count(&c, "SELECT COUNT(*) FROM sync_conflicts") >= 1, "the losing edit is logged");
    }
    server.stop();
}

#[test]
fn the_join_code_gates_the_sync() {
    let mut hub_conn = with_data();
    let port = free_port();
    let hub_db = Arc::new(Mutex::new(hub_conn));
    let server = start(hub_db.clone(), port).unwrap();
    let spoke = open_in_memory().unwrap();
    let err = lan_sync_run_impl(&spoke, &json!({ "addr": "127.0.0.1", "port": port, "joinCode": "AAAA-BBBB" }));
    assert!(err.is_err(), "{err:?}");
    let message = format!("{err:?}");
    assert!(message.contains("join code"), "{message}");
    // No target configured at all answers in plain language too.
    let lone = open_in_memory().unwrap();
    let err2 = lan_sync_run_impl(&lone, &json!({}));
    assert!(err2.is_err(), "{err2:?}");
    server.stop();
}

#[test]
fn the_online_join_stores_the_target_and_pulls_the_hotel() {
    let mut hub_conn = with_data();
    let port = free_port();
    let hub_db = Arc::new(Mutex::new(hub_conn));
    let server = start(hub_db.clone(), port).unwrap();
    let code = {
        let c = hub_db.lock().unwrap();
        lan_join_code(&c)
    };
    let spoke = open_in_memory().unwrap();
    let r = lan_online_join_impl(&spoke, json!({ "addr": "127.0.0.1", "port": port, "joinCode": code })).unwrap();
    assert_eq!(r["ok"].as_bool(), Some(true), "{r}");
    assert_eq!(r["hotelName"].as_str(), Some("Cactus Hotel"), "{r}");
    assert_eq!(r["sync"]["seeded"].as_bool(), Some(true), "{r}");
    assert_eq!(count(&spoke, "SELECT COUNT(*) FROM staff WHERE role != 'Developer'"), 3, "{r}");
    // The shell can see the target afterwards, under a session.
    let token = issue_session(&spoke, "admin", 1).unwrap();
    let t = lan_sync_target_get_impl(&spoke, &token).unwrap();
    assert_eq!(t["configured"].as_bool(), Some(true), "{t}");
    assert_eq!(t["joined"].as_bool(), Some(true), "{t}");
    assert_eq!(t["hotelName"].as_str(), Some("Cactus Hotel"), "{t}");
    // And the join code itself never leaves the machine.
    assert!(t.get("code").is_none(), "{t}");
    server.stop();
}

#[test]
fn a_request_without_a_session_reads_nothing_from_the_host() {
    let mut hub_conn = with_data();
    let admin = issue_session(&hub_conn, "admin", 1).unwrap();
    let port = free_port();
    let server = start(Arc::new(Mutex::new(hub_conn)), port).unwrap();
    // No token: refused before the command runs.
    let (_, stranger) = post(port, r#"{"cmd":"staff_list","args":{}}"#);
    assert_eq!(stranger["ok"].as_bool(), Some(false), "{stranger}");
    assert!(stranger["error"].as_str().unwrap().contains("Sign in"), "{stranger}");
    // A made-up token gets the same refusal.
    let (_, fake) = post(port, r#"{"cmd":"staff_list","args":{"token":"not-a-token"}}"#);
    assert_eq!(fake["ok"].as_bool(), Some(false), "{fake}");
    // A real session reads like the shell does.
    let (_, ok) = post(port, &format!(r#"{{"cmd":"staff_list","args":{{"token":"{admin}"}}}}"#));
    assert_eq!(ok["ok"].as_bool(), Some(true), "{ok}");
    server.stop();
}
