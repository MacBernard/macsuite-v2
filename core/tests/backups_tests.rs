//! The automatic rolling backups (Benedict's backup plan, Dec 19 2026):
//! the schedule's configuration gates, the snapshot itself (a real file,
//! a real openable database), the rotation, the second folder and the
//! catch-up logic the app's background thread runs on.

use macsuite_core::backups::{
    backups_autorun_if_due, backups_config_get_impl, backups_config_save_impl, backups_list_impl,
    backups_run_now_impl,
};
use macsuite_core::db::{issue_session, Db};
use serde_json::json;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn tmp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("macsuite-backup-tests-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp root");
    dir
}

fn session(conn: &rusqlite::Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

fn fresh_db(tag: &str) -> (Db, PathBuf) {
    let root = tmp_root(tag);
    let db = Db::open(&root.join("macsuite.db")).expect("test database opens");
    {
        let conn = db.0.lock().unwrap();
        // Staff rows for the gates, with usernames no fresh-install seed
        // would ever pick, so the two never collide.
        for (id, name, user, role) in [
            ("b1", "Backup Admin", "bk-admin", "Administrator"),
            ("b2", "Backup Manager", "bk-manager", "Manager"),
        ] {
            conn.execute(
                "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, 'x', '2026-12-19T00:00:00Z')",
                rusqlite::params![id, name, user, role],
            )
            .expect("staff row");
        }
    }
    (db, root)
}

#[test]
fn config_defaults_validation_and_role_gate() {
    let (db, root) = fresh_db("cfg");
    let conn = db.0.lock().unwrap();
    let tok = session(&conn, "bk-admin");

    let cfg = backups_config_get_impl(&conn, tok.clone(), &root).expect("config reads");
    assert_eq!(cfg["enabled"], json!(true));
    assert_eq!(cfg["interval"], json!("daily"));
    assert_eq!(cfg["keep"], json!(14));
    let want_primary = root.join("backups").to_string_lossy().to_string();
    assert_eq!(cfg["primaryFolder"].as_str().unwrap(), want_primary);

    // Only the two intervals exist.
    let err = backups_config_save_impl(&conn, json!({"interval": "hourly", "keep": 14}), tok.clone(), &root).unwrap_err();
    assert!(err.contains("daily or weekly"), "interval message: {err}");
    // Rotation depth is bounded and positive.
    let err = backups_config_save_impl(&conn, json!({"interval": "daily", "keep": 0}), tok.clone(), &root).unwrap_err();
    assert!(err.contains("between 1 and 365"), "keep message: {err}");

    // A round trip: weekly, keep 8, a second folder.
    let saved = backups_config_save_impl(
        &conn,
        json!({"enabled": true, "interval": "weekly", "keep": 8, "secondFolder": root.join("second").to_string_lossy()}),
        tok.clone(),
        &root,
    )
    .expect("config saves");
    assert_eq!(saved["interval"], json!("weekly"));
    assert_eq!(saved["keep"], json!(8));
    assert_eq!(saved["secondFolder"], json!(root.join("second").to_string_lossy().to_string()));

    // The Manager is out: backups are an Administrator matter.
    let mtok = session(&conn, "bk-manager");
    let err = backups_run_now_impl(&conn, mtok, &root).unwrap_err();
    assert!(err.contains("not allowed"), "manager message: {err}");
}

#[test]
fn snapshot_opens_rotates_and_mirrors() {
    let (db, root) = fresh_db("run");
    let conn = db.0.lock().unwrap();
    let tok = session(&conn, "bk-admin");
    backups_config_save_impl(
        &conn,
        json!({"enabled": true, "interval": "daily", "keep": 2, "secondFolder": root.join("second").to_string_lossy()}),
        tok.clone(),
        &root,
    )
    .expect("config saves");

    // Three runs land inside the same wall-clock second on a fast
    // machine, which also proves same-second runs get their own names.
    let runs: Vec<serde_json::Value> = (0..3)
        .map(|_| backups_run_now_impl(&conn, tok.clone(), &root).expect("snapshot"))
        .collect();
    let names: Vec<&str> = runs.iter().map(|r| r["file"].as_str().unwrap()).collect();
    assert_ne!(names[0], names[1]);
    assert_ne!(names[1], names[2]);
    assert!(runs[2]["bytes"].as_u64().unwrap() > 0, "a snapshot is never empty");

    // Rotation kept exactly two in each folder.
    let listing = backups_list_impl(&conn, tok.clone(), &root).expect("list");
    let items = listing["items"].as_array().unwrap();
    let primary_count = items.iter().filter(|i| i["folder"] == json!("primary")).count();
    let second_count = items.iter().filter(|i| i["folder"] == json!("second")).count();
    assert_eq!(primary_count, 2, "primary rotates to keep");
    assert_eq!(second_count, 2, "the second folder rotates to keep too");

    // The newest snapshot is a real, openable database carrying the data.
    let snap_path = root.join("backups").join(names[2]);
    let snap = rusqlite::Connection::open(&snap_path).expect("snapshot opens");
    let staff: i64 = snap.query_row("SELECT COUNT(*) FROM staff", [], |r| r.get(0)).expect("staff count");
    assert!(staff >= 2, "the snapshot carries the staff table, got {staff}");
    drop(snap);

    // Every run was audited and the last-run record is set.
    let audits: i64 = conn
        .query_row("SELECT COUNT(*) FROM audit_log WHERE action = 'backups.run'", [], |r| r.get(0))
        .unwrap();
    assert!(audits >= 3, "each run is audited, got {audits}");
    let cfg = backups_config_get_impl(&conn, tok, &root).expect("config after run");
    assert!(!cfg["lastRun"].as_str().unwrap_or("").is_empty(), "lastRun recorded");
    assert_eq!(cfg["due"], json!(false), "just backed up, not due again");
}

#[test]
fn autorun_catches_up_and_honours_the_switch() {
    let (db, root) = fresh_db("auto");
    let conn = db.0.lock().unwrap();

    // A fresh schedule with no record is due: the first start backs up.
    let ran = backups_autorun_if_due(&conn, &root).expect("first start backs up");
    assert!(ran["bytes"].as_u64().unwrap() > 0);

    // Right after, it is not due again.
    assert!(backups_autorun_if_due(&conn, &root).is_none(), "not due immediately after");

    // A hotel that stayed closed for two days gets caught up on the next
    // opening: backdate the record past the daily interval.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'backups.last_run_epoch'",
        [(now - 2 * 86_400).to_string()],
    )
    .unwrap();
    assert!(backups_autorun_if_due(&conn, &root).is_some(), "overdue schedule runs");

    // Switch the schedule off and clear the record: the thread must
    // leave the database alone no matter how overdue it looks.
    let tok = session(&conn, "bk-admin");
    backups_config_save_impl(&conn, json!({"enabled": false, "interval": "daily", "keep": 5}), tok, &root)
        .expect("config saves");
    conn.execute("DELETE FROM meta WHERE key = 'backups.last_run_epoch'", []).unwrap();
    assert!(backups_autorun_if_due(&conn, &root).is_none(), "a switched-off schedule never runs");
}

#[test]
fn a_failed_autorun_records_the_error_and_an_audit_row() {
    let (db, root) = fresh_db("autorun-fails");
    let blocker = root.join("not-a-folder.txt");
    std::fs::write(&blocker, b"x").expect("blocker file");
    let conn = db.0.lock().unwrap();
    // A schedule on and due (never run), with the second folder pointing at
    // a regular file: the snapshot cannot start. The bad config arrives the
    // way a hand-edited meta row would, since a save validates its folders.
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('backups.config', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [json!({
            "enabled": true, "interval": "daily", "keep": 14,
            "folder": root.join("backups").to_string_lossy(),
            "secondFolder": blocker.to_string_lossy()
        }).to_string()],
    )
    .expect("config written");
    let cfg = backups_config_get_impl(&conn, session(&conn, "bk-admin"), &root).expect("config reads");
    assert!(
        cfg["lastError"].as_str().unwrap_or("").is_empty(),
        "no error before the first attempt: {}",
        cfg["lastError"]
    );
    let out = backups_autorun_if_due(&conn, &root);
    assert!(out.is_none(), "a failed tick returns nothing");
    let cfg = backups_config_get_impl(&conn, session(&conn, "bk-admin"), &root).expect("config reads");
    let last_error = cfg["lastError"].as_str().unwrap_or("").to_string();
    assert!(
        last_error.contains("second backup folder"),
        "records the real error: {last_error}"
    );
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'backups.failed' AND actor = 'system'",
            [],
            |r| r.get(0),
        )
        .expect("audit readable");
    assert!(n >= 1, "the failure is audited");
}

#[test]
fn a_successful_backup_clears_the_recorded_error() {
    let (db, root) = fresh_db("autorun-clears");
    let blocker = root.join("not-a-folder.txt");
    std::fs::write(&blocker, b"x").expect("blocker file");
    let conn = db.0.lock().unwrap();
    let token = session(&conn, "bk-admin");
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('backups.config', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [json!({
            "enabled": true, "interval": "daily", "keep": 14,
            "folder": root.join("backups").to_string_lossy(),
            "secondFolder": blocker.to_string_lossy()
        }).to_string()],
    )
    .expect("config written");
    assert!(
        backups_run_now_impl(&conn, token.clone(), &root).is_err(),
        "the blocked run fails"
    );
    let cfg = backups_config_get_impl(&conn, token.clone(), &root).expect("config reads");
    assert!(
        !cfg["lastError"].as_str().unwrap_or("").is_empty(),
        "the failure is recorded"
    );
    backups_config_save_impl(
        &conn,
        json!({"enabled": true, "interval": "daily", "keep": 14, "folder": root.join("backups"), "secondFolder": ""}),
        token.clone(),
        &root,
    )
    .expect("config saves");
    backups_run_now_impl(&conn, token.clone(), &root).expect("the run succeeds now");
    let cfg = backups_config_get_impl(&conn, token, &root).expect("config reads");
    assert!(
        cfg["lastError"].as_str().unwrap_or("").is_empty(),
        "the error clears: {}",
        cfg["lastError"]
    );
}
