//! The letterhead template system (Benedict, Dec 18 2026): the client's
//! chosen design, its accent line colour and the watermark switch live on
//! the hotel profile, and every printable and emailed document renders from
//! that one choice. A default design is set already; the choice belongs to
//! the manager and above in Settings (the Developer passes every gate); the
//! accent colour may be read off the client's logo or picked by hand.

use macsuite_core::db::{profile_get_impl, settings_update_impl};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::{params, Connection};
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    for (id, name, username, role) in [
        ("s1", "Manager One", "manager", "Manager"),
        ("s2", "Admin One", "admin1", "Administrator"),
        ("s3", "Waiter One", "waiter1", "Waiter"),
    ] {
        conn.execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, 'x', '2026-12-18T00:00:00Z')",
            params![id, name, username, role],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO hotel_profile (id, hotel_name, setup_complete, created_at, updated_at, origin_node) VALUES ('p1','Test Hotel',1,'2026-12-18T00:00:00Z','2026-12-18T00:00:00Z','node1')",
        [],
    )
    .unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

/// A fresh install already carries the default design, the watermark on and
/// no accent of its own, so an upgrade changes nothing a client sees.
#[test]
fn a_fresh_profile_starts_on_the_default_design() {
    let conn = db();
    seed(&conn);
    let p = profile_get_impl(&conn).expect("profile reads");
    assert_eq!(p["lhTemplate"], json!("classic"));
    assert_eq!(p["lhAccent"], json!(""));
    assert_eq!(p["lhAccentManual"], json!(0));
    assert_eq!(p["lhWatermark"], json!(1));
}

/// The desk staff cannot rewrite the client's letterhead choice.
#[test]
fn a_non_manager_cannot_choose_the_design() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "waiter1");
    assert!(
        settings_update_impl(&mut conn, json!({"letterheadTemplate": "mirror-right"}), tok).is_err(),
        "the waiter must not choose the letterhead design"
    );
}

/// The manager chooses the design and it lands on the profile.
#[test]
fn the_manager_chooses_the_design() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    settings_update_impl(&mut conn, json!({"letterheadTemplate": "mirror-right"}), tok.clone())
        .expect("the manager chooses the design");
    let p = profile_get_impl(&conn).expect("profile reads");
    assert_eq!(p["lhTemplate"], json!("mirror-right"));
}

/// A template id outside the gallery is refused, however it arrives.
#[test]
fn an_unknown_template_id_is_refused() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    for bad in ["Mirror Right!", "MIRROR", "classic;drop", "way-too-long-a-template-identifier-for-the-registry-xx"] {
        assert!(
            settings_update_impl(&mut conn, json!({"letterheadTemplate": bad}), tok.clone()).is_err(),
            "{bad} must be refused"
        );
    }
    let p = profile_get_impl(&conn).expect("profile reads");
    assert_eq!(p["lhTemplate"], json!("classic"), "a refused choice changes nothing");
}

/// The accent colour takes a hex value only, and a hand-picked colour marks
/// itself as manual so a later logo change does not silently replace it.
#[test]
fn the_accent_colour_is_hex_only_and_manual() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    assert!(
        settings_update_impl(&mut conn, json!({"letterheadAccent": "green"}), tok.clone()).is_err(),
        "a non-hex accent is refused"
    );
    settings_update_impl(&mut conn, json!({"letterheadAccent": "#1F3B2C"}), tok.clone())
        .expect("a hex accent saves");
    let p = profile_get_impl(&conn).expect("profile reads");
    assert_eq!(p["lhAccent"], json!("#1F3B2C"));
    assert_eq!(p["lhAccentManual"], json!(1));
}

/// The watermark switch is on or off, nothing between.
#[test]
fn the_watermark_switch_holds_only_on_or_off() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    assert!(
        settings_update_impl(&mut conn, json!({"letterheadWatermark": 2}), tok.clone()).is_err(),
        "a watermark value other than 0 or 1 is refused"
    );
    settings_update_impl(&mut conn, json!({"letterheadWatermark": 0}), tok.clone())
        .expect("the watermark switches off");
    let p = profile_get_impl(&conn).expect("profile reads");
    assert_eq!(p["lhWatermark"], json!(0));
}

/// The branding palette path keeps working beside the letterhead keys.
#[test]
fn the_palette_path_still_works() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    settings_update_impl(&mut conn, json!({"paletteBrand": "#1F3B2C", "paletteAccent": "#F7F4EB"}), tok)
        .expect("the manager saves the palette");
    let p = profile_get_impl(&conn).expect("profile reads");
    assert_eq!(p["paletteBrand"], json!("#1F3B2C"));
    assert_eq!(p["lhTemplate"], json!("classic"), "the palette save leaves the design alone");
}
