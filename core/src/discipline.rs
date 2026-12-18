//! Correction list #4 item 10 (Benedict, Dec 17 2026): discipline and
//! tracking. The manager and above record commendations, queries, warnings
//! and suspensions against a member of staff, and resolve a record when the
//! matter closes. The tracking half is the staff activity summary, computed
//! from the real audit trail: what each member of staff has done and when
//! they were last on the system. Nothing here is invented: an empty register
//! means no discipline was recorded, and a quiet member of staff reads zero.
//! The actor always resolves from the signed-in session, never from a name
//! the client claims, and every write is audited.

use crate::db::{audit, lagos_today, now_utc, require_session, staff_role, uuid_v7, CmdResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Recording and reading discipline is management work. The Developer and
/// the Administrator pass every gate inside require_session.
pub const DISCIPLINE_MANAGE_ROLES: [&str; 1] = ["Manager"];

const KINDS: [&str; 4] = ["commendation", "query", "warning", "suspension"];

fn staff_name(conn: &Connection, username: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT full_name FROM staff WHERE username = ?1 AND deleted_at IS NULL",
        params![username],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn discipline_add_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &DISCIPLINE_MANAGE_ROLES)?;
    let username = payload["staffUsername"].as_str().unwrap_or("").trim().to_string();
    let kind = payload["kind"].as_str().unwrap_or("").trim().to_string();
    let issued_on = payload["issuedOn"].as_str().unwrap_or("").trim().to_string();
    let description = payload["description"].as_str().unwrap_or("").trim().to_string();
    if username.is_empty() {
        return Err("Choose the staff member the record is about.".into());
    }
    let staff = staff_name(conn, &username)?
        .ok_or_else(|| "That staff member does not exist or is not active.".to_string())?;
    if !KINDS.contains(&kind.as_str()) {
        return Err("Kind must be commendation, query, warning or suspension.".into());
    }
    chrono::NaiveDate::parse_from_str(&issued_on, "%Y-%m-%d")
        .map_err(|_| "The date must be a YYYY-MM-DD date.".to_string())?;
    if description.is_empty() {
        return Err("Write what happened: a discipline record needs a description.".into());
    }
    if description.len() > 2000 {
        return Err("Keep the description under 2000 characters.".into());
    }
    let actor_name: String = conn
        .query_row(
            "SELECT full_name FROM staff WHERE username = ?1",
            params![actor],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| actor.clone());
    let id = uuid_v7();
    conn.execute(
        "INSERT INTO staff_discipline (id, staff_username, staff_name, kind, issued_on, recorded_by, recorded_by_name, description, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'open', ?9)",
        params![id, username, staff, kind, issued_on, actor, actor_name, description, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(conn, &actor, "discipline.add", "staff_discipline", &id, "", None, Some(&payload))
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "ok": true, "id": id, "staffUsername": username, "staffName": staff,
        "kind": kind, "issuedOn": issued_on, "description": description, "status": "open"
    }))
}

pub fn discipline_resolve_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &DISCIPLINE_MANAGE_ROLES)?;
    let id = payload["id"].as_str().unwrap_or("").trim().to_string();
    if id.is_empty() {
        return Err("No record was chosen to resolve.".into());
    }
    let status: Option<String> = conn
        .query_row("SELECT status FROM staff_discipline WHERE id = ?1", params![id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    match status.as_deref() {
        None => return Err("That discipline record does not exist.".into()),
        Some("open") => {}
        Some(_) => return Err("That record is already resolved.".into()),
    }
    let note = payload["resolutionNote"].as_str().unwrap_or("").trim().to_string();
    let today = lagos_today();
    conn.execute(
        "UPDATE staff_discipline SET status = 'resolved', resolved_on = ?2, resolution_note = ?3 WHERE id = ?1",
        params![id, today, note],
    )
    .map_err(|e| e.to_string())?;
    audit(conn, &actor, "discipline.resolve", "staff_discipline", &id, &note, None,
        Some(&json!({ "status": "resolved" })))
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "status": "resolved", "resolvedOn": today }))
}

pub fn discipline_list_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &DISCIPLINE_MANAGE_ROLES)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, staff_username, staff_name, kind, issued_on, recorded_by, recorded_by_name,
                    description, status, resolved_on, resolution_note, created_at
             FROM staff_discipline ORDER BY issued_on DESC, created_at DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "staffUsername": r.get::<_, String>(1)?,
                "staffName": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?,
                "issuedOn": r.get::<_, String>(4)?, "recordedBy": r.get::<_, String>(5)?,
                "recordedByName": r.get::<_, String>(6)?, "description": r.get::<_, String>(7)?,
                "status": r.get::<_, String>(8)?, "resolvedOn": r.get::<_, String>(9)?,
                "resolutionNote": r.get::<_, String>(10)?, "createdAt": r.get::<_, String>(11)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let mut open_count = 0i64;
    for row in mapped {
        let v = row.map_err(|e| e.to_string())?;
        if v["status"] == "open" {
            open_count += 1;
        }
        rows.push(v);
    }
    Ok(json!({ "rows": rows, "openCount": open_count }))
}

/// The tracking half: per-staff activity from the audit trail over the last
/// `days` days (default 30), each member's open discipline entries, and
/// their last recorded action. Computed live from audit_log, never stored,
/// so it can never disagree with the trail.
pub fn staff_activity_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &DISCIPLINE_MANAGE_ROLES)?;
    let actor_role = staff_role(conn, &actor).unwrap_or_default();
    let days = payload["days"].as_i64().unwrap_or(30).clamp(1, 365);
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let mut stmt = conn
        .prepare("SELECT full_name, username, role FROM staff WHERE deleted_at IS NULL ORDER BY full_name")
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?;
    let mut staff: Vec<(String, String, String)> = Vec::new();
    for row in mapped {
        staff.push(row.map_err(|e| e.to_string())?);
    }
    let mut out = Vec::new();
    for (full_name, username, role) in staff {
        // Correction list #7 item 1 (Benedict, Dec 18 2026): the Developer's
        // master account is invisible to every other role, activity
        // tracking included.
        if role == "Developer" && actor_role != "Developer" {
            continue;
        }
        let actions: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE actor = ?1 AND at >= ?2",
                params![username, cutoff],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let last: Option<String> = conn
            .query_row(
                "SELECT MAX(at) FROM audit_log WHERE actor = ?1",
                params![username],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .flatten();
        let open_entries: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff_discipline WHERE staff_username = ?1 AND status = 'open'",
                params![username],
                |r| r.get(0),
            )
            .unwrap_or(0);
        out.push(json!({
            "fullName": full_name, "username": username, "role": role,
            "actions": actions, "lastActionAt": last.unwrap_or_default(), "openEntries": open_entries
        }));
    }
    out.sort_by(|a, b| {
        b["actions"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["actions"].as_i64().unwrap_or(0))
            .then_with(|| {
                a["fullName"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["fullName"].as_str().unwrap_or(""))
            })
    });
    Ok(json!({ "days": days, "staff": out }))
}
