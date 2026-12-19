//! Audit fix 4 (Benedict, Dec 19 2026 "let's start fixing it one by one"):
//! a deleted payment counts in no money figure. The reconciliation's
//! payments ledger and every payment sum behind the reports now filter
//! deleted_at, the rule the charges, expenditure and collections ledgers
//! already followed, so the checks stay clean instead of drifting.

use macsuite_core::accounting::{accounting_reconciliation_impl, profit_and_loss_impl};
use macsuite_core::db::{license_accept_impl, license_generate_impl};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::{json, Value};

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    for (id, name, username, role) in [
        ("s1", "Manager One", "manager", "Manager"),
        ("s2", "Developer One", "developer", "Developer"),
    ] {
        conn.execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, 'x', '2026-12-14T00:00:00Z')",
            rusqlite::params![id, name, username, role],
        )
        .unwrap();
    }
}

fn license(conn: &mut Connection) {
    seed(conn);
    let dev = issue_session(conn, "developer", 1).unwrap();
    let gen = license_generate_impl(conn, json!({ "modules": ["restaurant", "bar", "accounting"], "expiresAt": "2027-12-31" }), dev)
        .expect("the developer generates");
    let code = gen["code"].as_str().unwrap().to_string();
    let mgr = issue_session(conn, "manager", 1).unwrap();
    license_accept_impl(conn, json!({ "code": code }), mgr).expect("the manager accepts");
}

fn payment(conn: &Connection, id: &str, amount: i64) {
    conn.execute(
        "INSERT INTO payments (id, booking_id, category, method, amount_kobo, details, paid_at)
         VALUES (?1, 'b1', 'deposit', 'cash', ?2, '', '2026-12-10T10:00:00Z')",
        rusqlite::params![id, amount],
    )
    .unwrap();
}

#[test]
fn a_deleted_payment_counts_in_no_money_figure() {
    let mut conn = db();
    license(&mut conn);
    conn.execute("INSERT INTO guests (id, full_name, created_at) VALUES ('g1','Test Guest','2026-12-14T00:00:00Z')", [])
        .unwrap();
    conn.execute(
        "INSERT INTO bookings (id, code, guest_id, check_in, check_out, nights, created_at) VALUES ('b1','BK-T4','g1','2026-12-14','2026-12-16',2,'2026-12-14T00:00:00Z')",
        [],
    )
    .unwrap();
    payment(&conn, "p1", 500_000);
    payment(&conn, "p2", 300_000);
    conn.execute("UPDATE payments SET deleted_at = '2026-12-11T00:00:00Z' WHERE id = 'p2'", [])
        .unwrap();
    let mgr = issue_session(&conn, "manager", 1).unwrap();
    let st = profit_and_loss_impl(&conn, json!({ "month": "2026-12" }), mgr.clone()).expect("statement");
    assert_eq!(st["deposits"]["totalKobo"], 500_000, "the P&L counts only live payments");
    let rec = accounting_reconciliation_impl(&conn, json!({ "month": "2026-12" }), mgr).expect("reconciliation");
    let mut seen = 0;
    for check in rec["checks"].as_array().unwrap() {
        let name = check["name"].as_str().unwrap_or("");
        if name.starts_with("Payments ledger") {
            seen += 1;
            assert_eq!(check["ledger"], 500_000, "the ledger counts only live payments");
            assert_eq!(check["gap"], 0, "the check stays clean: {check}");
        }
    }
    assert_eq!(seen, 2, "both payments checks ran");
}
