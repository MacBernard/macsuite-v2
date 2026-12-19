//! Automatic rolling backups of the SQLite database file (Benedict's
//! backup plan, Dec 19 2026): a daily or weekly schedule, `VACUUM INTO`
//! snapshots in a rotating folder, an optional second folder (an external
//! drive), and a manual "Back up now". A snapshot is a complete, consistent
//! copy of the live database taken even while the desk works; the restore
//! side (upload a previous snapshot after a crash or a re-onboarding)
//! comes with the next stage.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::db::{audit, require_session, CmdResult};

const META_CONFIG: &str = "backups.config";
const META_LAST: &str = "backups.last_run";
const META_LAST_EPOCH: &str = "backups.last_run_epoch";
const META_LAST_ERROR: &str = "backups.last_error";
const FILE_PREFIX: &str = "macsuite-backup-";
const DAILY_SECS: u64 = 86_400;
const WEEKLY_SECS: u64 = 604_800;

fn meta_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn interval_secs(interval: &str) -> u64 {
    match interval {
        "weekly" => WEEKLY_SECS,
        "daily" => DAILY_SECS,
        _ => 0,
    }
}

/// The stored configuration merged over the defaults. Only well-typed
/// values replace a default, so a hand-edited meta row can never crash
/// the scheduler thread.
fn read_config(conn: &Connection) -> Value {
    let mut cfg = json!({
        "enabled": true,
        "interval": "daily",
        "keep": 14,
        "folder": "",
        "secondFolder": ""
    });
    if let Some(raw) = meta_get(conn, META_CONFIG) {
        if let Ok(stored) = serde_json::from_str::<Value>(&raw) {
            for key in ["enabled", "interval", "keep", "folder", "secondFolder"] {
                if let Some(v) = stored.get(key) {
                    let well_typed = match key {
                        "enabled" => v.is_boolean(),
                        "interval" => v.as_str().map(|s| interval_secs(s) > 0).unwrap_or(false),
                        "keep" => v.is_u64(),
                        _ => v.is_string(),
                    };
                    if well_typed {
                        cfg[key] = v.clone();
                    }
                }
            }
        }
    }
    cfg
}

fn resolve_primary(cfg: &Value, default_dir: &Path) -> PathBuf {
    let custom = cfg["folder"].as_str().unwrap_or("").trim().to_string();
    if custom.is_empty() {
        default_dir.join("backups")
    } else {
        PathBuf::from(custom)
    }
}

/// "2026-12-19T03:31:59Z" -> "20261219-033159".
fn stamp_from_utc(now_utc: &str) -> String {
    let digits: String = now_utc.chars().filter(|c| c.is_ascii_digit()).collect();
    let split = 8.min(digits.len());
    let (date, rest) = digits.split_at(split);
    let time = &rest[..(14.min(digits.len()) - split)];
    format!("{}-{}", date, time)
}

fn unique_target(dir: &Path, stem: &str) -> PathBuf {
    let mut n = 0u32;
    loop {
        let name = if n == 0 { format!("{}.db", stem) } else { format!("{}-{}.db", stem, n) };
        let target = dir.join(&name);
        if !target.exists() {
            return target;
        }
        n += 1;
    }
}

/// The snapshot files in one folder, newest name first. The name carries
/// the timestamp, so name order is time order.
fn list_backups(dir: &Path) -> Vec<(String, u64, i64)> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(FILE_PREFIX) || !name.ends_with(".db") {
                continue;
            }
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            out.push((name, md.len(), modified));
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

fn rotate(dir: &Path, keep: usize) {
    for (name, _, _) in list_backups(dir).into_iter().skip(keep) {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// Take one snapshot: VACUUM INTO writes a complete, transactionally
/// consistent copy of the live database (the desk keeps working during
/// it), the copy lands in the primary folder and, when one is set, in the
/// second folder; then both folders rotate down to the configured count.
fn run_backup(conn: &Connection, default_dir: &Path, cfg: &Value, actor: &str, reason: &str) -> Result<Value, String> {
    let primary = resolve_primary(cfg, default_dir);
    fs::create_dir_all(&primary)
        .map_err(|e| format!("Cannot create the backup folder {}: {}", primary.display(), e))?;
    let second_raw = cfg["secondFolder"].as_str().unwrap_or("").trim().to_string();
    let second = if second_raw.is_empty() {
        None
    } else {
        let p = PathBuf::from(&second_raw);
        fs::create_dir_all(&p)
            .map_err(|e| format!("Cannot create the second backup folder {}: {}", p.display(), e))?;
        Some(p)
    };
    // Where the live database file lives; an in-memory database (some dev
    // runs) has no file to copy.
    let db_file: Option<String> = conn
        .query_row("SELECT file FROM pragma_database_list WHERE name = 'main'", [], |r| {
            r.get::<_, String>(0)
        })
        .optional()
        .map_err(|e| e.to_string())?
        .filter(|f| !f.is_empty());
    let db_file = db_file
        .ok_or_else(|| "The database is running in memory, so there is no file to back up.".to_string())?;
    let _ = db_file;
    let stamp = stamp_from_utc(&crate::db::now_utc());
    let target = unique_target(&primary, &format!("{}{}", FILE_PREFIX, stamp));
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()])
        .map_err(|e| format!("The backup could not be written: {}", e))?;
    let bytes = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    let mut copied_second = false;
    let mut second_error = String::new();
    if let Some(second) = &second {
        if let Some(name) = target.file_name() {
            match fs::copy(&target, second.join(name)) {
                Ok(_) => copied_second = true,
                Err(e) => {
                    second_error = format!(
                        "the second copy to {} failed: {}",
                        second.display(),
                        e
                    );
                }
            }
        }
    }
    let keep = cfg["keep"].as_u64().unwrap_or(14).max(1) as usize;
    rotate(&primary, keep);
    if let Some(second) = &second {
        rotate(second, keep);
    }
    meta_set(conn, META_LAST, &crate::db::now_utc())?;
    meta_set(conn, META_LAST_EPOCH, &now_secs().to_string())?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let after = json!({
        "file": name,
        "bytes": bytes,
        "primaryFolder": primary.to_string_lossy(),
        "secondFolder": copied_second,
        "secondError": second_error,
    });
    audit(conn, actor, "backups.run", "database", &name, reason, None, Some(&after))?;
    Ok(after)
}

pub fn backups_config_get_impl(conn: &Connection, token: String, default_dir: &Path) -> CmdResult<Value> {
    require_session(conn, &token, &[])?;
    let cfg = read_config(conn);
    let primary = resolve_primary(&cfg, default_dir);
    let last = meta_get(conn, META_LAST).unwrap_or_default();
    let last_epoch: u64 = meta_get(conn, META_LAST_EPOCH).and_then(|v| v.parse().ok()).unwrap_or(0);
    let enabled = cfg["enabled"].as_bool().unwrap_or(true);
    let due = enabled
        && now_secs() >= last_epoch.saturating_add(interval_secs(cfg["interval"].as_str().unwrap_or("daily")));
    Ok(json!({
        "enabled": enabled,
        "interval": cfg["interval"],
        "keep": cfg["keep"],
        "folder": cfg["folder"],
        "secondFolder": cfg["secondFolder"],
        "primaryFolder": primary.to_string_lossy(),
        "lastRun": last,
        "lastError": meta_get(conn, META_LAST_ERROR).unwrap_or_default(),
        "due": due,
    }))
}

pub fn backups_config_save_impl(conn: &Connection, payload: Value, token: String, default_dir: &Path) -> CmdResult<Value> {
    // The Administrator holds backups like every other system-wide
    // setting; the Developer passes every gate.
    let actor = require_session(conn, &token, &[])?;
    let before = read_config(conn);
    let enabled = payload.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let interval = payload["interval"].as_str().unwrap_or("").trim().to_string();
    if interval_secs(&interval) == 0 {
        return Err("Backups run daily or weekly.".into());
    }
    let keep = payload["keep"].as_u64().unwrap_or(0);
    if !(1..=365).contains(&keep) {
        return Err("Keep between 1 and 365 backups.".into());
    }
    let folder = payload["folder"].as_str().unwrap_or("").trim().to_string();
    let second = payload["secondFolder"].as_str().unwrap_or("").trim().to_string();
    // Both folders must be usable now, not fail silently on the night.
    if !folder.is_empty() {
        fs::create_dir_all(&folder)
            .map_err(|e| format!("Cannot use {} as the backup folder: {}", folder, e))?;
    }
    if !second.is_empty() {
        fs::create_dir_all(&second)
            .map_err(|e| format!("Cannot use {} as the second backup folder: {}", second, e))?;
    }
    let cfg = json!({"enabled": enabled, "interval": interval, "keep": keep, "folder": folder, "secondFolder": second});
    meta_set(conn, META_CONFIG, &cfg.to_string())?;
    audit(conn, &actor, "backups.config", "settings", "backups", "backup schedule updated", Some(&before), Some(&cfg))?;
    backups_config_get_impl(conn, token, default_dir)
}

/// One backup attempt with its outcome surfaced either way: a success
/// clears the recorded error, a failure records it with a timestamp and
/// writes an audit row, so a failed night shows in Settings and the log
/// instead of vanishing with the tick (audit fix 3, Benedict, Dec 19 2026).
fn run_backup_recorded(
    conn: &Connection,
    default_dir: &Path,
    cfg: &Value,
    actor: &str,
    reason: &str,
) -> Result<Value, String> {
    match run_backup(conn, default_dir, cfg, actor, reason) {
        Ok(result) => {
            let _ = meta_set(conn, META_LAST_ERROR, "");
            Ok(result)
        }
        Err(e) => {
            let record = json!({ "at": crate::db::now_utc(), "error": e });
            let _ = meta_set(conn, META_LAST_ERROR, &record.to_string());
            let _ = audit(
                conn,
                actor,
                "backups.failed",
                "database",
                "backups",
                &e,
                None,
                Some(&record),
            );
            Err(e)
        }
    }
}

pub fn backups_run_now_impl(conn: &Connection, token: String, default_dir: &Path) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &[])?;
    let cfg = read_config(conn);
    run_backup_recorded(conn, default_dir, &cfg, &actor, "manual backup from Settings")
}

pub fn backups_list_impl(conn: &Connection, token: String, default_dir: &Path) -> CmdResult<Value> {
    require_session(conn, &token, &[])?;
    let cfg = read_config(conn);
    let primary = resolve_primary(&cfg, default_dir);
    let second_raw = cfg["secondFolder"].as_str().unwrap_or("").trim().to_string();
    let mut items: Vec<Value> = Vec::new();
    for (name, bytes, modified) in list_backups(&primary) {
        items.push(json!({"folder": "primary", "name": name, "bytes": bytes, "modified": modified}));
    }
    if !second_raw.is_empty() {
        for (name, bytes, modified) in list_backups(Path::new(&second_raw)) {
            items.push(json!({"folder": "second", "name": name, "bytes": bytes, "modified": modified}));
        }
    }
    items.sort_by(|a, b| {
        b["modified"].as_i64().cmp(&a["modified"].as_i64()).then_with(|| {
            b["name"].as_str().unwrap_or("").cmp(a["name"].as_str().unwrap_or(""))
        })
    });
    Ok(json!({
        "items": items,
        "primaryFolder": primary.to_string_lossy(),
        "secondFolder": second_raw,
    }))
}

/// The scheduler's tick, called by the app's background thread with no
/// session: when the schedule is on and the last snapshot is older than
/// the interval (or there has never been one), take the snapshot. A first
/// run right after install gives every hotel day one backup from the
/// start; a hotel that stayed closed for a week gets caught up on the
/// next opening. A failed tick records its error with a timestamp and an
/// audit row, shows as a badge in Settings, and retries on the next wake;
/// a manual run surfaces errors in the Settings panel directly.
pub fn backups_autorun_if_due(conn: &Connection, default_dir: &Path) -> Option<Value> {
    let cfg = read_config(conn);
    if !cfg["enabled"].as_bool().unwrap_or(true) {
        return None;
    }
    let last_epoch: u64 = meta_get(conn, META_LAST_EPOCH).and_then(|v| v.parse().ok()).unwrap_or(0);
    if last_epoch != 0
        && now_secs() < last_epoch.saturating_add(interval_secs(cfg["interval"].as_str().unwrap_or("daily")))
    {
        return None;
    }
    run_backup_recorded(conn, default_dir, &cfg, "system", "automatic rolling backup").ok()
}
