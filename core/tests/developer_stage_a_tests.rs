//! Stage A of correction list #7 (Benedict, Dec 18 2026): the Developer's
//! master account is invisible to every other role (staff management and
//! activity tracking alike), and every open of a database ensures the
//! account exists, is active and opens with the master key, so Benedict's
//! master login works on a machine whose database predates the seeding.

use macsuite_core::db::{
    issue_session, session_viewer_role, staff_add_impl, staff_list_impl, staff_role,
    staff_update_impl, Db, DEVELOPER_SEED_HASH, DEVELOPER_USERNAME,
};
use macsuite_core::discipline::staff_activity_impl;
use macsuite_core::open_in_memory;
use rusqlite::params;
use serde_json::{json, Value};

type C = rusqlite::Connection;

fn staff_row(conn: &C, username: &str, role: &str) {
    conn.execute(
        "INSERT INTO staff (id, full_name, username, role, password_hash, created_at, updated_at, origin_node) \
         VALUES (?1, ?2, ?3, ?4, 'not-a-real-hash', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'n1')",
        params![format!("st-{}", username), username, username, role],
    )
    .unwrap();
}

fn developer_visible(view: &Value) -> bool {
    view.as_array()
        .unwrap()
        .iter()
        .any(|r| r["username"].as_str() == Some(DEVELOPER_USERNAME))
}

#[test]
fn staff_list_shows_the_developer_account_only_to_the_developer() {
    let conn = open_in_memory().unwrap();
    staff_row(&conn, "admin1", "Administrator");
    staff_row(&conn, "mgr1", "Manager");

    assert!(developer_visible(&staff_list_impl(&conn, "Developer").unwrap()));
    for viewer in ["Administrator", "Manager", "Accountant", "Reception"] {
        let view = staff_list_impl(&conn, viewer).unwrap();
        assert!(
            !developer_visible(&view),
            "a {} sign-in must not see the master account",
            viewer
        );
        assert_eq!(view.as_array().unwrap().len(), 2);
    }

    // The wrapper path resolves the viewer's role from the session token.
    let admin = issue_session(&conn, "admin1", 24).unwrap();
    assert_eq!(session_viewer_role(&conn, &admin).unwrap(), "Administrator");
    let dev = issue_session(&conn, DEVELOPER_USERNAME, 24).unwrap();
    assert_eq!(session_viewer_role(&conn, &dev).unwrap(), "Developer");
    assert!(session_viewer_role(&conn, "not-a-token").is_err());
}

#[test]
fn nothing_below_the_developer_manages_the_master_account() {
    let mut conn = open_in_memory().unwrap();
    staff_row(&conn, "admin1", "Administrator");
    let master = staff_list_impl(&conn, "Developer")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["username"].as_str() == Some(DEVELOPER_USERNAME))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let admin = issue_session(&conn, "admin1", 24).unwrap();

    let edit = staff_update_impl(&mut conn, json!({ "id": master, "fullName": "Impostor" }), admin.clone())
        .unwrap_err();
    assert!(edit.contains("privilege"), "editing the master account is refused: {edit}");
    let mint = staff_add_impl(
        &mut conn,
        json!({ "fullName": "Second Master", "username": "impostor", "role": "Developer", "password": "secret1" }),
        admin,
    )
    .unwrap_err();
    assert!(mint.contains("privilege"), "minting a Developer is refused: {mint}");
}

#[test]
fn a_stale_or_foreign_hash_heals_back_to_the_master_key_on_open() {
    let mut conn = open_in_memory().unwrap();
    conn.execute(
        "UPDATE staff SET password_hash = 'stale-hash-from-an-old-seed' WHERE username = ?1",
        params![DEVELOPER_USERNAME],
    )
    .unwrap();
    Db::prepare(&mut conn).unwrap();
    let hash: String = conn
        .query_row(
            "SELECT password_hash FROM staff WHERE username = ?1 AND deleted_at IS NULL",
            params![DEVELOPER_USERNAME],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hash, DEVELOPER_SEED_HASH, "the stale hash is reset to the master key");
    assert_eq!(staff_role(&conn, DEVELOPER_USERNAME).as_deref(), Some("Developer"));
    let outbox: i64 = conn
        .query_row("SELECT COALESCE(MAX(rowid), 0) FROM sync_outbox", [], |r| r.get(0))
        .unwrap();
    assert_eq!(outbox, 0, "the heal is install-local system config, never replicated");
}

#[test]
fn a_soft_deleted_developer_account_is_restored_on_open() {
    let mut conn = open_in_memory().unwrap();
    conn.execute(
        "UPDATE staff SET deleted_at = '2026-12-17T00:00:00Z' WHERE username = ?1",
        params![DEVELOPER_USERNAME],
    )
    .unwrap();
    assert!(staff_role(&conn, DEVELOPER_USERNAME).is_none());
    Db::prepare(&mut conn).unwrap();
    let (hash, role): (String, String) = conn
        .query_row(
            "SELECT password_hash, role FROM staff WHERE username = ?1 AND deleted_at IS NULL",
            params![DEVELOPER_USERNAME],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(hash, DEVELOPER_SEED_HASH);
    assert_eq!(role, "Developer");
}

#[test]
fn a_database_from_before_the_seeding_gets_the_account_on_open() {
    let mut conn = open_in_memory().unwrap();
    conn.execute(
        "DELETE FROM staff WHERE username = ?1",
        params![DEVELOPER_USERNAME],
    )
    .unwrap();
    Db::prepare(&mut conn).unwrap();
    let (name, hash, role): (String, String, String) = conn
        .query_row(
            "SELECT full_name, password_hash, role FROM staff WHERE username = ?1 AND deleted_at IS NULL",
            params![DEVELOPER_USERNAME],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(name, "Benedict Bernard");
    assert_eq!(hash, DEVELOPER_SEED_HASH);
    assert_eq!(role, "Developer");
}

#[test]
fn activity_tracking_hides_the_developer_from_other_roles() {
    let conn = open_in_memory().unwrap();
    staff_row(&conn, "mgr1", "Manager");
    conn.execute(
        "INSERT INTO audit_log (id, actor, action, entity, entity_id, reason, before_json, after_json, at) \
         VALUES ('a1', 'macbernard', 'settings.update', 'settings', 's1', '', '', '', '2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO audit_log (id, actor, action, entity, entity_id, reason, before_json, after_json, at) \
         VALUES ('a2', 'mgr1', 'staff.add', 'staff', 'st-x', '', '', '', '2026-12-18T00:00:00Z')",
        [],
    )
    .unwrap();

    let manager = issue_session(&conn, "mgr1", 24).unwrap();
    let act = staff_activity_impl(&conn, json!({ "days": 30 }), manager).unwrap();
    let rows = act["staff"].as_array().unwrap();
    assert!(
        !rows.iter().any(|r| r["username"].as_str() == Some(DEVELOPER_USERNAME)),
        "the manager must not see the master account in tracking"
    );
    assert!(rows.iter().any(|r| r["username"].as_str() == Some("mgr1")));

    let dev = issue_session(&conn, DEVELOPER_USERNAME, 24).unwrap();
    let dev_act = staff_activity_impl(&conn, json!({ "days": 30 }), dev).unwrap();
    let dev_rows = dev_act["staff"].as_array().unwrap();
    assert!(dev_rows
        .iter()
        .any(|r| r["username"].as_str() == Some(DEVELOPER_USERNAME)));
}
