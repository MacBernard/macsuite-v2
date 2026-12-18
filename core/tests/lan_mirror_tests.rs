//! LAN stage 4 (Benedict, Dec 18 2026): the hosted mirror. A mirror a
//! Developer deploys is empty; the FIRST machine that joins with the join
//! code hands it the hotel's full copy and the mirror adopts it, every
//! later machine seeds from the mirror, peers converge through it, an
//! empty machine must not seed an empty mirror, and a mirror that
//! already holds a hotel refuses a second seed.

use macsuite_core::db::{node_id, open_in_memory};
use macsuite_core::lan::{lan_identity, lan_join_code, lan_online_join_impl, lan_sync_run_impl, start};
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
        "INSERT INTO hotel_profile (id, hotel_name, features, setup_complete, created_at, updated_at, origin_node) VALUES ('hp1','Cactus Hotel','{\"accommodation\":true}', 1, '2026-12-18T00:00:00Z', '2026-12-18T00:00:00Z', 'local')",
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

fn staff_only() -> rusqlite::Connection {
    // Staff accounts but no completed hotel profile: an empty machine.
    let conn = open_in_memory().expect("test database opens");
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','CI Admin','admin','Administrator','x','2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    conn
}

fn count(conn: &rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn staff_name(conn: &rusqlite::Connection, id: &str) -> String {
    conn.query_row("SELECT full_name FROM staff WHERE id = ?1", [id], |r| r.get(0))
        .unwrap()
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

/// A fresh mirror serving on its own port, with its join code read out.
fn mirror() -> (Arc<Mutex<rusqlite::Connection>>, u16, String) {
    let conn = open_in_memory().expect("mirror database opens");
    let db = Arc::new(Mutex::new(conn));
    let code = { let c = db.lock().unwrap(); lan_join_code(&c) };
    let port = free_port();
    let server = start(db.clone(), port).unwrap();
    std::mem::forget(server); // the process owns the port until the test ends
    (db, port, code)
}

fn add_staff(conn: &rusqlite::Connection, id: &str, name: &str) {
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, rev, origin_node) VALUES (?1, ?2, ?3, 'Reception', 'x', '2026-12-18T09:00:00Z', '2026-12-18T09:00:00Z', 1, 'local')",
        [id, name, name],
    )
    .unwrap();
}

#[test]
fn an_empty_mirror_adopts_the_first_machine() {
    let (mirror_db, port, code) = mirror();
    let url = format!("http://127.0.0.1:{port}");
    let a = with_data();
    let joined = lan_online_join_impl(&a, json!({ "url": url, "joinCode": code }))
        .expect("the first machine hands the mirror the hotel");
    assert_eq!(joined["hotelName"], json!("Cactus Hotel"));
    assert_eq!(joined["sync"]["handedOver"], json!(true));
    let m = mirror_db.lock().unwrap();
    // The mirror adopted the hotel and its data.
    assert_eq!(count(&m, "SELECT COUNT(*) FROM hotel_profile WHERE setup_complete = 1"), 1);
    assert_eq!(staff_name(&m, "s3"), "Ada Obi");
    assert_eq!(lan_identity(&m)["hotelName"], json!("Cactus Hotel"));
    // The relay keeps the adoption flowing to the mirror's other peers.
    assert!(count(&m, "SELECT COUNT(*) FROM sync_outbox") > 0);
    // The handing machine is settled: its whole outbox retired, its seed
    // marked, its target stored with the hotel's name.
    assert_eq!(count(&a, "SELECT COUNT(*) FROM sync_outbox"), 0);
    assert!(a
        .query_row("SELECT 1 FROM meta WHERE key = 'sync_seeded'", [], |r| r.get::<_, i64>(0))
        .is_ok());
}

#[test]
fn peers_converge_through_the_mirror() {
    let (mirror_db, port, code) = mirror();
    let url = format!("http://127.0.0.1:{port}");
    let a = with_data();
    lan_online_join_impl(&a, json!({ "url": url.clone(), "joinCode": code.clone() }))
        .expect("the first machine hands the mirror the hotel");
    // A change on A flows to the mirror.
    add_staff(&a, "s4", "Bola Ade");
    let run = lan_sync_run_impl(&a, &json!({})).expect("a's change syncs");
    assert_eq!(run["pushed"], json!(1));
    {
        let m = mirror_db.lock().unwrap();
        assert_eq!(staff_name(&m, "s4"), "Bola Ade");
    }
    // A machine that joins later seeds its full copy from the mirror.
    let mut b = seeded();
    let joined = lan_online_join_impl(&b, json!({ "url": url.clone(), "joinCode": code }))
        .expect("b joins the populated mirror");
    assert_eq!(joined["sync"]["handedOver"], json!(false));
    assert_eq!(staff_name(&b, "s4"), "Bola Ade");
    // A change on B flows back to A through the mirror.
    add_staff(&b, "s5", "Chika Eze");
    lan_sync_run_impl(&b, &json!({})).expect("b's change syncs");
    lan_sync_run_impl(&a, &json!({})).expect("a pulls b's change");
    assert_eq!(staff_name(&a, "s5"), "Chika Eze");
}

#[test]
fn an_empty_machine_must_not_seed_an_empty_mirror() {
    let (_mirror_db, port, code) = mirror();
    let url = format!("http://127.0.0.1:{port}");
    let a = staff_only();
    let err = lan_online_join_impl(&a, json!({ "url": url, "joinCode": code }))
        .expect_err("an empty machine cannot hand over nothing");
    assert!(
        err.contains("holds no hotel"),
        "the error should say the machine holds no hotel, got: {err}"
    );
}

#[test]
fn a_seed_cannot_overwrite_a_populated_mirror() {
    let (mirror_db, port, code) = mirror();
    let url = format!("http://127.0.0.1:{port}");
    let a = with_data();
    lan_online_join_impl(&a, json!({ "url": url.clone(), "joinCode": code.clone() }))
        .expect("the first machine hands the mirror the hotel");
    // A second seed push through the raw surface is refused: the hotel on
    // the mirror is never overwritten by a peer's copy.
    let body = json!({
        "cmd": "lan_sync",
        "args": {
            "nodeId": node_id(&a),
            "joinCode": code,
            "seedPush": true,
            "push": { "nodeId": "x", "sinceRowid": 0, "maxRowid": 1, "entries": [] },
            "seed": false,
            "sinceRowid": 0
        }
    })
    .to_string();
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let request = format!(
        "POST /cmd HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let json_at = raw.find("\r\n\r\n").expect("a response body") + 4;
    let reply: Value = serde_json::from_str(raw[json_at..].trim()).unwrap();
    assert_eq!(reply["ok"], json!(false));
    assert!(
        reply["error"].as_str().unwrap_or("").contains("already holds a hotel"),
        "the error should refuse the second seed, got: {reply}"
    );
    let m = mirror_db.lock().unwrap();
    assert_eq!(count(&m, "SELECT COUNT(*) FROM staff WHERE id = 's3'"), 1);
}
