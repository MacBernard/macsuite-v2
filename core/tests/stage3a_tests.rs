//! Stage 3a (Benedict, Dec 16-17 2026): the Developer master login auto-seeded
//! on every fresh install, the deployment mode chosen at onboarding, and
//! online replication as a licensed module. The real master password is only
//! ever supplied through MACSUITE_MASTER_PASSWORD; it is never in this
//! repository, the docs or any other machine.

use macsuite_core::db::{
    deployment_get_impl, deployment_set_impl, deployment_unlock_impl, license_accept_impl,
    license_generate_impl, login_impl, sync_allowed, sync_status_impl, DEVELOPER_USERNAME,
};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn manager_session(conn: &Connection) -> String {
    conn.execute(
        "INSERT OR IGNORE INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('m9','Manager Nine','manager9','Manager','x','2026-12-17T00:00:00Z')",
        [],
    )
    .unwrap();
    issue_session(conn, "manager9", 1).expect("session issues")
}

#[test]
fn fresh_install_seeds_the_developer_and_never_promotes_it() {
    let conn = db();
    let (role, name): (String, String) = conn
        .query_row(
            "SELECT role, full_name FROM staff WHERE username = ?1",
            [DEVELOPER_USERNAME],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("the developer account is seeded on every fresh install");
    assert_eq!(role, "Developer", "the seeded account is a Developer");
    assert_eq!(name, "Benedict Bernard");
    let managers: i64 = conn
        .query_row("SELECT COUNT(*) FROM staff WHERE role = 'Manager'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(managers, 0, "the Developer seed must never be promoted to the fallback Manager");
}

#[test]
fn the_master_password_refuses_a_wrong_guess_and_unlocks_the_true_one() {
    let conn = db();
    let wrong = deployment_unlock_impl(&conn, "MS2-not-the-password".to_string()).unwrap();
    assert_eq!(wrong["ok"], json!(false), "a wrong master password does not unlock");

    let Ok(pw) = std::env::var("MACSUITE_MASTER_PASSWORD") else {
        eprintln!("skipping the true-password path: MACSUITE_MASTER_PASSWORD is not set");
        return;
    };
    let ok = deployment_unlock_impl(&conn, pw.clone()).unwrap();
    assert_eq!(ok["ok"], json!(true), "the real master password unlocks: {ok}");

    // The login itself needs a completed setup: complete it the way the
    // wizard would leave it, then sign in as the seeded developer.
    let done = conn.execute("UPDATE hotel_profile SET setup_complete = 1", []).unwrap();
    if done == 0 {
        conn.execute(
            "INSERT INTO hotel_profile (id, hotel_name, setup_complete) VALUES ('h1', 'Test Hotel', 1)",
            [],
        )
        .unwrap();
    }
    let res = login_impl(&conn, DEVELOPER_USERNAME.to_string(), pw).unwrap();
    assert_eq!(res["ok"], json!(true), "the master password signs in as the seeded developer: {res}");
}

#[test]
fn deployment_defaults_offline_and_only_the_developer_sets_it() {
    let mut conn = db();
    let info = deployment_get_impl(&conn, String::new()).unwrap();
    assert_eq!(info["mode"], json!("offline"), "an install starts 100% offline");
    assert_eq!(info["hosting"], json!("vps"));
    assert_eq!(info["onlineLicensed"], json!(false));
    assert_eq!(info["hostUrl"], json!(""));

    let mgr = manager_session(&conn);
    let err = deployment_set_impl(&mut conn, json!({ "mode": "online" }), mgr.clone()).unwrap_err();
    assert!(err.contains("Only the Developer"), "a non-developer session is refused: {err}");
    let err = deployment_set_impl(&mut conn, json!({ "mode": "online" }), String::new()).unwrap_err();
    assert!(err.contains("Only the Developer"), "no key at all is refused: {err}");
    let dev = issue_session(&conn, DEVELOPER_USERNAME, 1).expect("the seeded developer issues a session");
    let err = deployment_set_impl(&mut conn, json!({ "mode": "sideways" }), dev.clone()).unwrap_err();
    assert!(err.contains("Pick a deployment mode"), "an unknown mode is refused: {err}");
    deployment_set_impl(
        &mut conn,
        json!({ "mode": "online", "hosting": "vps", "hostUrl": "https://sync.macsuite.test" }),
        dev.clone(),
    )
    .unwrap();
    let info = deployment_get_impl(&conn, dev).unwrap();
    assert_eq!(info["mode"], json!("online"));
    assert_eq!(info["hostUrl"], json!("https://sync.macsuite.test"));

    let info = deployment_get_impl(&conn, mgr).unwrap();
    assert_eq!(info["hostUrl"], json!(""), "the sync server address stays Developer-only");
}

#[test]
fn the_sync_gate_needs_online_mode_and_an_online_subscription() {
    let mut conn = db();
    let err = sync_allowed(&conn).unwrap_err();
    assert!(err.contains("offline"), "an offline install refuses the online side: {err}");

    let dev = issue_session(&conn, DEVELOPER_USERNAME, 1).unwrap();
    deployment_set_impl(
        &mut conn,
        json!({ "mode": "online", "hosting": "vps", "hostUrl": "https://sync.macsuite.test" }),
        dev.clone(),
    )
    .unwrap();
    let err = sync_allowed(&conn).unwrap_err();
    assert!(
        err.contains("subscribes"),
        "online without the online-service subscription is refused with the subscribe message: {err}"
    );

    // The Developer mints the online license, the Manager accepts it.
    let accept = manager_session(&conn);
    let minted = license_generate_impl(
        &conn,
        json!({ "modules": ["online"], "expiresAt": "" }),
        issue_session(&conn, DEVELOPER_USERNAME, 1).unwrap(),
    )
    .unwrap();
    license_accept_impl(
        &mut conn,
        json!({ "code": minted["code"].as_str().unwrap() }),
        accept,
    )
    .unwrap();
    assert!(sync_allowed(&conn).is_ok(), "online mode + subscribed online service lets the sync side through");
    let status = sync_status_impl(&conn, manager_session(&conn)).unwrap();
    assert_eq!(status["allowed"], json!(true));
    assert_eq!(status["onlineLicensed"], json!(true));
}

#[test]
fn an_expired_online_license_no_longer_opens_the_gate() {
    let mut conn = db();
    let dev = issue_session(&conn, DEVELOPER_USERNAME, 1).unwrap();
    deployment_set_impl(
        &mut conn,
        json!({ "mode": "online", "hosting": "vps", "hostUrl": "https://sync.macsuite.test" }),
        dev.clone(),
    )
    .unwrap();
    let accept = manager_session(&conn);
    let minted = license_generate_impl(
        &conn,
        json!({ "modules": ["online"], "expiresAt": "2027-06-30" }),
        dev,
    )
    .unwrap();
    license_accept_impl(&mut conn, json!({ "code": minted["code"].as_str().unwrap() }), accept).unwrap();
    assert!(sync_allowed(&conn).is_ok(), "a live online subscription opens the gate");
    // The subscription lapses: the gate closes without any other change.
    conn.execute("UPDATE licenses SET expires_at = '2026-12-01'", []).unwrap();
    let err = sync_allowed(&conn).unwrap_err();
    assert!(err.contains("subscribes"), "an expired online license is refused: {err}");
}
