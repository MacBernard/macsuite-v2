//! Stage 3a of online replication (Benedict's architecture, Dec 16 2026):
//! the change engine inside the Tauri-free core crate, so the desktop app,
//! a hotel LAN server and the hosted mirror all share one implementation.
//!
//! The local database stays the master while offline. Every local change
//! lands in sync_outbox through triggers the schema generates, and
//! `export_batch` / `apply_batch` move batches between two databases.
//! Rules: last writer wins on (updated_at, rev, origin_node); a losing
//! change is never silently dropped (it goes to sync_conflicts for the
//! Administrator to review); a row whose parent has not arrived yet is
//! parked in sync_deferred and retried on the next apply. Applied rows
//! re-enter the outbox on purpose, so a hub relays what it receives; the
//! loop ends because a peer that already holds the change skips it and
//! acknowledges it away.

use crate::db::{node_id, now_utc, uuid_v7};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The replicated tables, parents before children, so one ordered pass over
/// a batch satisfies the foreign keys. meta, sessions, audit_log,
/// sync_outbox, sync_conflicts and sync_deferred stay local: sessions are
/// per-machine logins, the audit trail is a local record, and the sync
/// tables are the machinery itself.
pub const SYNC_TABLES: &[&str] = &[
    "hotel_profile",
    "room_types",
    "rooms",
    "staff",
    "staff_discipline",
    "orgs",
    "guests",
    "bookings",
    "booking_rooms",
    "booking_nights",
    "booking_guests",
    "booking_status_history",
    "keycards",
    "housekeeping_tasks",
    "payments",
    "charges",
    "inbox_payments",
    "menu_items",
    "laundry_items",
    "memos",
    "pos_dockets",
    "pos_docket_items",
    "pos_payments",
    "licenses",
    "expenditures",
    "credit_sales",
    "credit_collections",
    "user_prefs",
];

struct Col {
    name: String,
    pk: i64,
}

struct TableSchema {
    cols: Vec<Col>,
    pk: Vec<String>,
    has_rev: bool,
    has_origin: bool,
    has_updated: bool,
}

fn columns(conn: &Connection, table: &str) -> Result<Vec<Col>, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info(\"{}\")", table))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Col {
                name: r.get(1)?,
                pk: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// The one path a fresh install and a migrated database both run: add any
/// sync column an older vintage lacks, create the review tables, and build
/// the outbox triggers. Idempotent on every open.
pub fn prepare(conn: &Connection) -> Result<(), String> {
    for t in SYNC_TABLES {
        let cols = columns(conn, t)?;
        let has = |n: &str| cols.iter().any(|c| c.name == n);
        let mut alters: Vec<String> = Vec::new();
        if !has("updated_at") {
            alters.push("ALTER TABLE \"{t}\" ADD COLUMN updated_at TEXT".to_string());
        }
        if !has("deleted_at") {
            alters.push("ALTER TABLE \"{t}\" ADD COLUMN deleted_at TEXT".to_string());
        }
        if !has("rev") {
            alters.push("ALTER TABLE \"{t}\" ADD COLUMN rev INTEGER NOT NULL DEFAULT 1".to_string());
        }
        if !has("origin_node") {
            alters.push("ALTER TABLE \"{t}\" ADD COLUMN origin_node TEXT".to_string());
        }
        for a in alters {
            conn.execute(&a.replace("{t}", t), []).ok();
        }
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sync_conflicts (
           id TEXT PRIMARY KEY, entity TEXT NOT NULL, entity_id TEXT NOT NULL,
           local_json TEXT NOT NULL, remote_json TEXT NOT NULL,
           detected_at TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS sync_deferred (
           id TEXT PRIMARY KEY, entity TEXT NOT NULL, entity_id TEXT NOT NULL,
           op TEXT NOT NULL, payload TEXT NOT NULL, arrived_at TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())?;

    // The triggers embed each table's column list, so when a later migration
    // adds a column the signature changes and they are rebuilt once here.
    let mut sig = String::new();
    for t in SYNC_TABLES {
        sig.push_str(t);
        sig.push(':');
        for c in columns(conn, t)? {
            sig.push_str(&c.name);
            sig.push(',');
        }
        sig.push(';');
    }
    let current: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'sync_trigger_sig'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let built: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name LIKE '%__sync_%'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if current.as_deref() != Some(sig.as_str()) || built == 0 {
        for t in SYNC_TABLES {
            for s in ["i", "u", "d"] {
                conn.execute_batch(&format!("DROP TRIGGER IF EXISTS \"{t}__sync_{s}\";"))
                    .ok();
            }
        }
        for t in SYNC_TABLES {
            create_triggers(conn, t)?;
        }
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('sync_trigger_sig', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1",
            params![sig],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn create_triggers(conn: &Connection, table: &str) -> Result<(), String> {
    let mut cols = columns(conn, table)?;
    cols.sort_by_key(|c| if c.pk == 0 { 99 } else { c.pk });
    let pk: Vec<&Col> = cols.iter().filter(|c| c.pk > 0).collect();
    if pk.is_empty() {
        return Ok(()); // never: every registered table declares a primary key
    }
    let has_rev = cols.iter().any(|c| c.name == "rev");
    let _ = has_rev;
    let has_updated = cols.iter().any(|c| c.name == "updated_at");
    let has_value = cols.iter().any(|c| c.name == "value");
    let pk_expr = |pfx: &str| -> String {
        if pk.len() == 1 {
            format!("{}.{}", pfx, pk[0].name)
        } else {
            pk.iter()
                .map(|c| format!("{}.{}", pfx, c.name))
                .collect::<Vec<_>>()
                .join(" || '|' || ")
        }
    };
    let json_expr = |pfx: &str| -> String {
        format!(
            "json_object('__v', 1, '__relay', (SELECT value FROM meta WHERE key = 'sync_relay_peer'), {})",
            cols.iter()
                .map(|c| format!("'{}', {}.{}", c.name, pfx, c.name))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    // While a batch from a peer is being applied the gate is shut, so the
    // applied rows do not re-enter this node's own outbox: a spoke's outbox
    // holds only what it wrote itself. The hub (or any relay) applies with
    // the gate open so what it receives flows onward to its other peers.
    let gate = "(SELECT value FROM meta WHERE key = 'sync_applying') IS NULL";
    let body = |pfx: &str, op: &str| -> String {
        format!(
            "INSERT INTO sync_outbox (id, entity, entity_id, op, payload, created_at) \
             VALUES (lower(hex(randomblob(16))), '{t}', {eid}, '{op}', {payload}, \
             strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));",
            t = table,
            eid = pk_expr(pfx),
            op = op,
            payload = json_expr(pfx),
        )
    };
    let ins = format!(
        "CREATE TRIGGER IF NOT EXISTS \"{t}__sync_i\" AFTER INSERT ON \"{t}\" FOR EACH ROW WHEN {g} BEGIN {b} END;",
        t = table,
        g = gate,
        b = body("NEW", "upsert")
    );
    // A write that leaves the stamp untouched is a schema repair (a backfill
    // or normalisation), not a business change, so it does not replicate.
    let upd_when = if has_updated {
        format!("WHEN {g} AND NEW.updated_at IS NOT OLD.updated_at", g = gate)
    } else if has_value {
        format!("WHEN {g} AND NEW.value IS NOT OLD.value", g = gate)
    } else {
        return Ok(());
    };
    let upd = format!(
        "CREATE TRIGGER IF NOT EXISTS \"{t}__sync_u\" AFTER UPDATE ON \"{t}\" FOR EACH ROW {w} BEGIN {b} END;",
        t = table,
        w = upd_when,
        b = body("NEW", "upsert")
    );
    let del = format!(
        "CREATE TRIGGER IF NOT EXISTS \"{t}__sync_d\" AFTER DELETE ON \"{t}\" FOR EACH ROW WHEN {g} BEGIN {b} END;",
        t = table,
        g = gate,
        b = body("OLD", "delete")
    );
    conn.execute_batch(&format!("{};{};{};", ins, upd, del))
        .map_err(|e| e.to_string())
}

/// Everything the node has not yet confirmed as pushed: one batch the
/// transport carries to the peer verbatim. Entries keep their outbox rowid,
/// which is the cursor both sides speak.
pub fn export_batch(conn: &Connection, since_rowid: i64, limit: i64) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT rowid, entity, entity_id, op, payload FROM sync_outbox \
             WHERE rowid > ?1 ORDER BY rowid LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let mut entries: Vec<Value> = Vec::new();
    let mut max = since_rowid;
    let rows = stmt
        .query_map(params![since_rowid, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (rowid, entity, entity_id, op, payload) = row.map_err(|e| e.to_string())?;
        max = max.max(rowid);
        entries.push(json!({
            "rowid": rowid,
            "entity": entity,
            "entityId": entity_id,
            "op": op,
            "payload": serde_json::from_str::<Value>(&payload).unwrap_or(Value::Null),
        }));
    }
    Ok(json!({
        "nodeId": node_id(conn),
        "sinceRowid": since_rowid,
        "maxRowid": max,
        "entries": entries,
    }))
}

/// Drop the outbox entries the peer has confirmed. Only ever called with a
/// rowid the peer acknowledged, never speculatively.
pub fn ack_pushed(conn: &Connection, upto_rowid: i64) -> Result<i64, String> {
    conn.execute("DELETE FROM sync_outbox WHERE rowid <= ?1", params![upto_rowid])
        .map(|n| n as i64)
        .map_err(|e| e.to_string())
}

/// The last outbox rowid this node has applied from the given peer.
pub fn pull_since(conn: &Connection, peer_node: &str) -> Result<i64, String> {
    let key = format!("sync_seen_{}", peer_node);
    Ok(conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0))
}

#[derive(Debug, Default)]
struct Stats {
    applied: i64,
    skipped: i64,
    stale: i64,
    conflicts: i64,
    deferred: i64,
}

enum Step {
    Applied,
    Skipped,
    Parked(String),
}

fn schema_for(conn: &Connection, table: &str) -> Result<TableSchema, String> {
    let mut cols = columns(conn, table)?;
    cols.sort_by_key(|c| if c.pk == 0 { 99 } else { c.pk });
    let pk: Vec<String> = cols
        .iter()
        .filter(|c| c.pk > 0)
        .map(|c| c.name.clone())
        .collect();
    Ok(TableSchema {
        has_rev: cols.iter().any(|c| c.name == "rev"),
        has_origin: cols.iter().any(|c| c.name == "origin_node"),
        has_updated: cols.iter().any(|c| c.name == "updated_at"),
        cols,
        pk,
    })
}

fn as_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => if *b { "1".into() } else { "0".into() },
        _ => String::new(),
    }
}

fn as_int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

/// The last-writer-wins key: (updated_at, rev, origin_node), compared
/// lexicographically so both sides reach the same winner without talking.
fn lww_key(s: &TableSchema, row: &Map<String, Value>) -> (String, i64, String) {
    (
        if s.has_updated { as_text(row.get("updated_at")) } else { String::new() },
        if s.has_rev { as_int(row.get("rev")) } else { 0 },
        if s.has_origin { as_text(row.get("origin_node")) } else { String::new() },
    )
}

fn to_sql(v: Option<&Value>) -> rusqlite::types::Value {
    match v {
        None | Some(Value::Null) => rusqlite::types::Value::Null,
        Some(Value::Bool(b)) => rusqlite::types::Value::Integer(if *b { 1 } else { 0 }),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                rusqlite::types::Value::Integer(i)
            } else {
                rusqlite::types::Value::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        Some(Value::String(s)) => rusqlite::types::Value::Text(s.clone()),
        Some(other) => rusqlite::types::Value::Text(other.to_string()),
    }
}

fn read_row(conn: &Connection, name: &str, s: &TableSchema, ids: &[&str]) -> Result<Option<Map<String, Value>>, String> {
    let where_sql = s
        .pk
        .iter()
        .map(|p| format!("\"{}\" = ?", p))
        .collect::<Vec<_>>()
        .join(" AND ");
    let sql = format!("SELECT * FROM \"{}\" WHERE {}", name, where_sql);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let bind: Vec<rusqlite::types::Value> = ids.iter().map(|i| rusqlite::types::Value::Text(i.to_string())).collect();
    let mut rows = stmt
        .query(rusqlite::params_from_iter(bind.iter()))
        .map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        None => Ok(None),
        Some(row) => {
            let mut m = Map::new();
            for (i, c) in s.cols.iter().enumerate() {
                let v: Value = match row.get_ref(i).map_err(|e| e.to_string())? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(x) => Value::from(x),
                    rusqlite::types::ValueRef::Real(x) => Value::from(x),
                    rusqlite::types::ValueRef::Text(t) => {
                        Value::String(String::from_utf8_lossy(t).into_owned())
                    }
                    rusqlite::types::ValueRef::Blob(_) => Value::Null,
                };
                m.insert(c.name.clone(), v);
            }
            Ok(Some(m))
        }
    }
}

fn upsert_write(conn: &Connection, name: &str, s: &TableSchema, payload: &Map<String, Value>) -> Result<(), String> {
    let collist = s
        .cols
        .iter()
        .map(|c| format!("\"{}\"", c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let marks = vec!["?"; s.cols.len()].join(", ");
    let updates: Vec<String> = s
        .cols
        .iter()
        .filter(|c| c.pk == 0)
        .map(|c| format!("\"{n}\" = excluded.\"{n}\"", n = c.name))
        .collect();
    let sql = format!(
        "INSERT INTO \"{t}\" ({c}) VALUES ({m}) ON CONFLICT({k}) DO UPDATE SET {u}",
        t = name,
        c = collist,
        m = marks,
        k = s.pk.join(", "),
        u = updates.join(", ")
    );
    let bind: Vec<rusqlite::types::Value> = s.cols.iter().map(|c| to_sql(payload.get(&c.name))).collect();
    conn.execute(&sql, rusqlite::params_from_iter(bind.iter()))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn log_conflict(
    conn: &Connection,
    entity: &str,
    entity_id: &str,
    local: &Map<String, Value>,
    remote: &Map<String, Value>,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO sync_conflicts (id, entity, entity_id, local_json, remote_json, detected_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            uuid_v7(),
            entity,
            entity_id,
            Value::Object(local.clone()).to_string(),
            Value::Object(remote.clone()).to_string(),
            now_utc(),
        ],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Apply one entry. Returns Done, or Parked with the reason when the row's
/// parent (or a unique slot it needs) is not here yet.
fn apply_entry(
    conn: &Connection,
    name: &str,
    s: &TableSchema,
    entity_id: &str,
    op: &str,
    payload: &Map<String, Value>,
    me: &str,
) -> Result<Step, String> {
    let ids: Vec<String> = if s.pk.len() == 1 {
        vec![entity_id.to_string()]
    } else {
        entity_id.split('|').map(|x| x.to_string()).collect()
    };
    let idrefs: Vec<&str> = ids.iter().map(|x| x.as_str()).collect();
    let local = read_row(conn, name, s, &idrefs)?;
    if op == "delete" {
        if local.is_none() {
            return Ok(Step::Skipped);
        }
        let stamp = match payload.get("deleted_at") {
            Some(Value::String(x)) if !x.is_empty() => x.clone(),
            _ => now_utc(),
        };
        let mut binds: Vec<rusqlite::types::Value> = vec![rusqlite::types::Value::Text(stamp.clone())];
        let mut set_sql = String::from("deleted_at = ?1");
        if s.has_updated {
            set_sql.push_str(", updated_at = ?2");
            binds.push(rusqlite::types::Value::Text(stamp.clone()));
        }
        let mut where_parts: Vec<String> = Vec::new();
        for (i, p) in s.pk.iter().enumerate() {
            where_parts.push(format!("\"{}\" = ?{}", p, binds.len() + 1 + i));
            binds.push(rusqlite::types::Value::Text(ids.get(i).cloned().unwrap_or_default()));
        }
        conn.execute(
            &format!("UPDATE \"{t}\" SET {set_sql} WHERE {w}", t = name, set_sql = set_sql, w = where_parts.join(" AND ")),
            rusqlite::params_from_iter(binds.iter()),
        )
        .map_err(|e| e.to_string())?;
        return Ok(Step::Applied);
    }
    match local {
        None => match upsert_write(conn, name, s, payload) {
            Ok(()) => Ok(Step::Applied),
            Err(e) => Ok(Step::Parked(e)),
        },
        Some(local_row) => {
            let inc = lww_key(s, payload);
            let cur = lww_key(s, &local_row);
            match inc.cmp(&cur) {
                std::cmp::Ordering::Greater => match upsert_write(conn, name, s, payload) {
                    Ok(()) => Ok(Step::Applied),
                    Err(e) => Ok(Step::Parked(e)),
                },
                std::cmp::Ordering::Equal => {
                    if payload == &local_row {
                        Ok(Step::Skipped)
                    } else {
                        log_conflict(conn, name, entity_id, &local_row, payload)?;
                        Ok(Step::Skipped)
                    }
                }
                std::cmp::Ordering::Less => {
                    // An older copy of my own row is my own write echoing
                    // back through a relay: my local state already carries or
                    // supersedes it, so it is skipped quietly. An older copy
                    // from another node is a real loss and is logged.
                    let remote_origin = if s.has_origin { as_text(payload.get("origin_node")) } else { String::new() };
                    if remote_origin == me {
                        Ok(Step::Skipped)
                    } else if payload != &local_row {
                        log_conflict(conn, name, entity_id, &local_row, payload)?;
                        Ok(Step::Skipped)
                    } else {
                        Ok(Step::Skipped)
                    }
                }
            }
        }
    }
}

fn stash(conn: &Connection, entity: &str, entity_id: &str, op: &str, payload: &Value) -> Result<(), String> {
    conn.execute(
        "INSERT INTO sync_deferred (id, entity, entity_id, op, payload, arrived_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![uuid_v7(), entity, entity_id, op, payload.to_string(), now_utc()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Apply one batch from a peer, then retry anything that was parked. The
/// spoke entry point: applied rows stay out of this node's own outbox.
pub fn apply_batch(conn: &Connection, batch: &Value) -> Result<Value, String> {
    apply_with_gate(conn, batch, false)
}

/// The hub entry point: applied rows re-enter the outbox so they relay to
/// the hub's other peers (the fan-out feed; garbage collection of the hub
/// outbox is the server stage's job).
pub fn apply_batch_relay(conn: &Connection, batch: &Value) -> Result<Value, String> {
    apply_with_gate(conn, batch, true)
}

fn apply_with_gate(conn: &Connection, batch: &Value, relay: bool) -> Result<Value, String> {
    // The gate's value marks why the row changed: '1' while this node
    // applies a pull (so the applied rows stay out of its own outbox), the
    // pushing peer's node id while a relay re-entries them for the other
    // peers. The outbox trigger copies the value into the payload's
    // __relay, which is how the hub tells an echo apart from its own edit
    // of a peer-created row.
    if relay {
        // The gate stays open (triggers must fire) while a second key
        // marks WHO the rows came from: the outbox trigger copies it into
        // the payload's __relay, which is how the hub tells an echo apart
        // from its own edit of a peer-created row.
        let peer = batch["nodeId"].as_str().unwrap_or("");
        let mark = if peer.is_empty() { "relay" } else { peer };
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('sync_relay_peer', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1",
            params![mark],
        )
        .map_err(|e| e.to_string())?;
        let out = apply_batch_inner(conn, batch);
        conn.execute("DELETE FROM meta WHERE key = 'sync_relay_peer'", []).map_err(|e| e.to_string())?;
        out
    } else {
        conn.execute("INSERT INTO meta (key, value) VALUES ('sync_applying', '1') ON CONFLICT(key) DO UPDATE SET value = '1'", [])
            .map_err(|e| e.to_string())?;
        let out = apply_batch_inner(conn, batch);
        conn.execute("DELETE FROM meta WHERE key = 'sync_applying'", []).map_err(|e| e.to_string())?;
        out
    }
}

fn apply_batch_inner(conn: &Connection, batch: &Value) -> Result<Value, String> {
    let mut schemas: BTreeMap<&'static str, TableSchema> = BTreeMap::new();
    for t in SYNC_TABLES {
        schemas.insert(t, schema_for(conn, t)?);
    }
    let peer = batch["nodeId"].as_str().unwrap_or("").to_string();
    let mut entries: Vec<(i64, String, String, String, Value)> = Vec::new();
    if let Some(list) = batch["entries"].as_array() {
        for e in list {
            entries.push((
                e["rowid"].as_i64().unwrap_or(0),
                e["entity"].as_str().unwrap_or("").to_string(),
                e["entityId"].as_str().unwrap_or("").to_string(),
                e["op"].as_str().unwrap_or("").to_string(),
                e["payload"].clone(),
            ));
        }
    }
    // Parents first, so children find their FKs already in place.
    entries.sort_by_key(|(rowid, entity, _, _, _)| {
        (
            SYNC_TABLES
                .iter()
                .position(|t| *t == entity.as_str())
                .unwrap_or(usize::MAX),
            *rowid,
        )
    });

    let me = node_id(conn);
    let mut stats = Stats::default();
    let mut parked: Vec<(String, String, String, Value)> = Vec::new();
    let mut conflicts_now = 0i64;
    let mut max_rowid = 0i64;

    // Rows parked by an earlier batch retry first: their parent may have
    // arrived since.
    let mut backlog: Vec<(String, String, String, Value)> = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT entity, entity_id, op, payload FROM sync_deferred ORDER BY rowid")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (entity, entity_id, op, payload) = row.map_err(|e| e.to_string())?;
            backlog.push((
                entity,
                entity_id,
                op,
                serde_json::from_str::<Value>(&payload).unwrap_or(Value::Null),
            ));
        }
    }

    let conflicts_before: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_conflicts", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    for (entity, entity_id, op, payload) in &backlog {
        let Some(schema) = schemas.get(entity.as_str()) else {
            continue;
        };
        let Some(obj) = payload.as_object() else {
            continue;
        };
        match apply_entry(conn, entity, schema, entity_id, op, obj, &me) {
            Ok(Step::Applied) => {
                stats.applied += 1;
                conn.execute("DELETE FROM sync_deferred WHERE entity = ?1 AND entity_id = ?2", params![entity, entity_id])
                    .map_err(|e| e.to_string())?;
            }
            Ok(Step::Skipped) => {
                stats.skipped += 1;
                conn.execute("DELETE FROM sync_deferred WHERE entity = ?1 AND entity_id = ?2", params![entity, entity_id])
                    .map_err(|e| e.to_string())?;
            }
            _ => {}
        }
    }

    for (rowid, entity, entity_id, op, payload) in &entries {
        max_rowid = (*rowid).max(max_rowid);
        let Some(schema) = schemas.get(entity.as_str()) else {
            stats.stale += 1;
            continue;
        };
        let Some(obj) = payload.as_object() else {
            stats.stale += 1;
            continue;
        };
        // Entries written before the generated triggers exist carry partial
        // payloads; they cannot be applied without corrupting a row, so they
        // are skipped here and die with the ack. Marked payloads only.
        if obj.get("__v").and_then(|v| v.as_i64()) != Some(1) {
            stats.stale += 1;
            continue;
        }
        match apply_entry(conn, entity, schema, entity_id, op, obj, &me) {
            Ok(Step::Applied) => {
                stats.applied += 1;
            }
            Ok(Step::Skipped) => {
                stats.skipped += 1;
            }
            Ok(Step::Parked(_)) => {
                stats.deferred += 1;
                parked.push((entity.clone(), entity_id.clone(), op.clone(), payload.clone()));
            }
            Err(e) => {
                let msg = e.to_lowercase();
                if msg.contains("foreign key") || msg.contains("unique constraint") {
                    stats.deferred += 1;
                    parked.push((entity.clone(), entity_id.clone(), op.clone(), payload.clone()));
                } else {
                    return Err(e);
                }
            }
        }
    }
    // Second pass: children parked behind a parent later in the batch.
    let mut still: Vec<(String, String, String, Value)> = Vec::new();
    for (entity, entity_id, op, payload) in parked {
        let Some(schema) = schemas.get(entity.as_str()) else {
            continue;
        };
        let Some(obj) = payload.as_object() else {
            continue;
        };
        match apply_entry(conn, &entity, schema, &entity_id, &op, obj, &me) {
            Ok(Step::Applied) => {
                stats.deferred -= 1;
                stats.applied += 1;
            }
            Ok(Step::Skipped) => {
                stats.deferred -= 1;
                stats.skipped += 1;
            }
            Ok(Step::Parked(_)) => still.push((entity, entity_id, op, payload)),
            Err(_) => still.push((entity, entity_id, op, payload)),
        }
    }
    for (entity, entity_id, op, payload) in &still {
        stash(conn, entity, entity_id, op, payload)?;
    }
    let conflicts_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_conflicts", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    stats.conflicts = conflicts_after - conflicts_before;
    if !peer.is_empty() {
        let key = format!("sync_seen_{}", peer);
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, max_rowid.to_string()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(json!({
        "applied": stats.applied,
        "skipped": stats.skipped,
        "stale": stats.stale,
        "deferred": stats.deferred,
        "conflicts": stats.conflicts,
        "maxRowid": max_rowid,
    }))
}

/// Rows parked for lack of a parent, waiting for the next apply.
pub fn deferred_count(conn: &Connection) -> Result<i64, String> {
    conn.query_row("SELECT COUNT(*) FROM sync_deferred", [], |r| r.get(0))
        .map_err(|e| e.to_string())
}

/// A full snapshot of every replicated table as one batch: what a fresh
/// peer applies to hold the hotel from nothing. Parents before children
/// (the same order the apply pass walks), one upsert entry per live row;
/// rows already soft-deleted do not travel. Rowids here are the seed's own
/// counting, not outbox rowids: the peer takes its pull cursor from the
/// hub's live cursor, which travels beside the batch.
pub fn export_seed(conn: &Connection) -> Result<Value, String> {
    let mut entries: Vec<Value> = Vec::new();
    let mut rowid = 0i64;
    for t in SYNC_TABLES {
        let s = schema_for(conn, t)?;
        let collist = s.cols.iter().map(|c| format!("\"{}\"", c.name)).collect::<Vec<_>>().join(", ");
        let mut stmt = conn
            .prepare(&format!("SELECT {} FROM \"{}\" WHERE deleted_at IS NULL", collist, t))
            .map_err(|e| e.to_string())?;
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let mut payload = Map::new();
            payload.insert("__v".into(), json!(1));
            for (i, c) in s.cols.iter().enumerate() {
                let v = match row.get_ref(i).map_err(|e| e.to_string())? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(x) => json!(x),
                    rusqlite::types::ValueRef::Real(x) => json!(x),
                    rusqlite::types::ValueRef::Text(txt) => {
                        Value::String(String::from_utf8_lossy(txt).into_owned())
                    }
                    rusqlite::types::ValueRef::Blob(_) => Value::Null,
                };
                payload.insert(c.name.clone(), v);
            }
            // The Developer master account is this install's own system
            // config, not hotel data: a seed must never copy one machine's
            // macbernard into another (db.rs stage 3a).
            if *t == "staff" && payload.get("role").and_then(|r| r.as_str()) == Some("Developer") {
                continue;
            }
            let ids: Vec<String> = s.pk.iter().map(|pk| as_text(payload.get(pk.as_str()))).collect();
            rowid += 1;
            entries.push(json!({
                "rowid": rowid,
                "entity": t,
                "entityId": ids.join("|"),
                "op": "upsert",
                "payload": payload
            }));
        }
    }
    Ok(json!({
        "nodeId": node_id(conn),
        "sinceRowid": 0,
        "maxRowid": rowid,
        "seed": true,
        "entries": entries
    }))
}
