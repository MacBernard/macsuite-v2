//! Scan ID stage A (Benedict, Dec 17 2026): the guest's ID document.
//! The document stores base64 in the guests row so it replicates through
//! the same sync rows as every other guest column; date of birth and ID
//! expiry travel as plain columns. Capture sources (webcam, file, scanner)
//! converge on one backend write, so these tests cover it once.

use macsuite_core::desk::{
    guest_add_impl, guest_get_impl, guest_id_image_get_impl, guest_id_image_set_impl,
    guest_update_impl,
};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::json;

fn db() -> Connection {
    let conn = open_in_memory().expect("test database opens");
    conn
}

fn seed_staff(conn: &Connection) {
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at)
         VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at)
         VALUES ('s2','Waiter One','w1','Waiter','x','2026-12-14T00:00:00Z')",
        [],
    )
    .unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn tiny_png() -> String {
    // A 1x1 transparent PNG, enough to prove the bytes round-trip.
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==".to_string()
}

fn make_guest(conn: &mut Connection, token: &str, name: &str) -> String {
    let g = guest_add_impl(conn, json!({ "fullName": name, "phone": "08011112222" }), token.to_string()).unwrap();
    g["id"].as_str().unwrap().to_string()
}

#[test]
fn id_image_round_trips_and_replicates() {
    let mut conn = db();
    seed_staff(&conn);
    let tok = session(&conn, "manager");
    let gid = make_guest(&mut conn, &tok, "Scan Test");

    guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "image/png", "b64": tiny_png() }), tok.clone()).unwrap();

    let img = guest_id_image_get_impl(&conn, gid.clone(), tok.clone()).unwrap();
    assert_eq!(img["mime"], json!("image/png"));
    assert_eq!(img["b64"], json!(tiny_png()));

    let got = guest_get_impl(&conn, gid.clone()).unwrap();
    // The profile is a wrapper: the guest record sits under "guest".
    let g = &got["guest"];
    assert_eq!(g["hasIdImage"], json!(true));
    assert_eq!(g["idImageMime"], json!("image/png"));

    // The image rides the guests row through the outbox like every column.
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_outbox WHERE entity = 'guests'", [], |r| r.get(0))
        .unwrap();
    assert!(n >= 1, "the ID image replicates through the outbox, got {n}");
}

#[test]
fn dob_and_expiry_update_and_read_back() {
    let mut conn = db();
    seed_staff(&conn);
    let tok = session(&conn, "manager");
    let gid = make_guest(&mut conn, &tok, "Dob Test");

    guest_update_impl(
        &mut conn,
        json!({ "id": gid, "dateOfBirth": "1990-05-04", "idExpiry": "2027-03-01", "idType": "NIN" }),
        tok,
    )
    .unwrap();

    let got = guest_get_impl(&conn, gid).unwrap();
    let g = &got["guest"];
    assert_eq!(g["dateOfBirth"], json!("1990-05-04"));
    assert_eq!(g["idExpiry"], json!("2027-03-01"));
}

#[test]
fn bad_mime_oversize_and_garbage_are_refused() {
    let mut conn = db();
    seed_staff(&conn);
    let tok = session(&conn, "manager");
    let gid = make_guest(&mut conn, &tok, "Refuse Test");

    let err = guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "text/plain", "b64": tiny_png() }), tok.clone()).unwrap_err();
    assert!(err.contains("JPEG, PNG or WebP"), "wrong refusal: {err}");

    let big = "A".repeat(4_000_001);
    let err = guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "image/png", "b64": big }), tok.clone()).unwrap_err();
    assert!(err.contains("too large"), "wrong refusal: {err}");

    let err = guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "image/png", "b64": "!!!not-base64!!!" }), tok.clone()).unwrap_err();
    assert!(err.contains("valid image data"), "wrong refusal: {err}");

    // Nothing stuck: the guest still has no document.
    let got = guest_get_impl(&conn, gid).unwrap();
    assert_eq!(got["guest"]["hasIdImage"], json!(false));
}

#[test]
fn clearing_removes_the_document() {
    let mut conn = db();
    seed_staff(&conn);
    let tok = session(&conn, "manager");
    let gid = make_guest(&mut conn, &tok, "Clear Test");

    guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "image/png", "b64": tiny_png() }), tok.clone()).unwrap();
    guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "", "b64": "" }), tok.clone()).unwrap();

    let img = guest_id_image_get_impl(&conn, gid.clone(), tok).unwrap();
    assert_eq!(img["b64"], json!(""));
    let got = guest_get_impl(&conn, gid).unwrap();
    assert_eq!(got["guest"]["hasIdImage"], json!(false));
}

#[test]
fn service_role_cannot_touch_id_documents() {
    let mut conn = db();
    seed_staff(&conn);
    let tok = session(&conn, "manager");
    let gid = make_guest(&mut conn, &tok, "Gate Test");
    let wtok = session(&conn, "w1");

    let err = guest_id_image_set_impl(&mut conn, json!({ "id": gid, "mime": "image/png", "b64": tiny_png() }), wtok.clone()).unwrap_err();
    assert!(err.contains("not allowed to do this"), "wrong refusal: {err}");

    let err = guest_id_image_get_impl(&conn, gid, wtok).unwrap_err();
    assert!(err.contains("not allowed to do this"), "wrong refusal: {err}");
}
