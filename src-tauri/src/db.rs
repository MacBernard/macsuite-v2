use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

pub struct Db(pub Mutex<Connection>);

fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn hash_password(password: &str, salt: &str) -> String {
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update(b":");
    h.update(password.as_bytes());
    hex::encode(h.finalize())
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS hotel_profile (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  hotel_name TEXT NOT NULL,
  tagline TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  theme_primary TEXT NOT NULL DEFAULT '#1F3B2C',
  theme_accent TEXT NOT NULL DEFAULT '#D10A5F',
  theme_cream TEXT NOT NULL DEFAULT '#F7F4EB',
  vat_rate REAL NOT NULL DEFAULT 0.075,
  discount_basis TEXT NOT NULL DEFAULT 'per_night',
  currency TEXT NOT NULL DEFAULT 'NGN',
  features TEXT NOT NULL DEFAULT '{}',
  lock_vendor TEXT NOT NULL DEFAULT '',
  terminal_ceiling INTEGER NOT NULL DEFAULT 40,
  version TEXT NOT NULL DEFAULT 'v2.0.0 Foundation',
  setup_complete INTEGER NOT NULL DEFAULT 0,
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS room_types (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  rate REAL NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS rooms (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  number TEXT NOT NULL UNIQUE,
  type_id INTEGER NOT NULL REFERENCES room_types(id),
  state TEXT NOT NULL DEFAULT 'available'
);
CREATE TABLE IF NOT EXISTS staff (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  full_name TEXT NOT NULL,
  username TEXT NOT NULL UNIQUE,
  role TEXT NOT NULL DEFAULT 'Reception',
  password_hash TEXT NOT NULL,
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS laundry_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  service TEXT NOT NULL DEFAULT '',
  price REAL NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS memos (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  body TEXT NOT NULL,
  author TEXT NOT NULL DEFAULT '',
  created_at TEXT
);
";

impl Db {
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        crate::desk::ensure_schema(&conn)?;
        Ok(Db(Mutex::new(conn)))
    }
}

type CmdResult<T> = Result<T, String>;

#[tauri::command]
pub fn setup_get_state(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let row = conn.query_row(
        "SELECT hotel_name, setup_complete FROM hotel_profile WHERE id = 1",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    );
    match row {
        Ok((name, done)) => Ok(json!({ "setup_complete": done == 1, "hotel_name": name })),
        Err(_) => Ok(json!({ "setup_complete": false, "hotel_name": "" })),
    }
}

#[tauri::command]
pub fn setup_complete(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let profile = &payload["profile"];
    let name = profile["hotelName"].as_str().unwrap_or("Hotel");
    let tagline = profile["tagline"].as_str().unwrap_or("");
    let address = profile["address"].as_str().unwrap_or("");
    let phone = profile["phone"].as_str().unwrap_or("");
    let email = profile["email"].as_str().unwrap_or("");
    let features = payload["features"].clone();
    let lock_vendor = payload["lockVendor"].as_str().unwrap_or("");

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO hotel_profile (id, hotel_name, tagline, address, phone, email, features, lock_vendor, setup_complete, created_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)
         ON CONFLICT(id) DO UPDATE SET hotel_name=?1, tagline=?2, address=?3, phone=?4, email=?5, features=?6, lock_vendor=?7, setup_complete=1",
        params![name, tagline, address, phone, email, features.to_string(), lock_vendor, now_str()],
    )
    .map_err(|e| e.to_string())?;

    tx.execute("DELETE FROM rooms", []).map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM room_types", []).map_err(|e| e.to_string())?;

    let mut type_ids: HashMap<String, i64> = HashMap::new();
    if let Some(types) = payload["roomTypes"].as_array() {
        for t in types {
            let tname = t["name"].as_str().unwrap_or("Standard");
            let trate = t["rate"].as_f64().unwrap_or(0.0);
            tx.execute(
                "INSERT OR IGNORE INTO room_types (name, rate) VALUES (?1, ?2)",
                params![tname, trate],
            )
            .map_err(|e| e.to_string())?;
            let id = tx
                .query_row("SELECT id FROM room_types WHERE name = ?1", params![tname], |r| {
                    r.get::<_, i64>(0)
                })
                .map_err(|e| e.to_string())?;
            type_ids.insert(tname.to_string(), id);
        }
    }
    if let Some(rooms) = payload["rooms"].as_array() {
        for r in rooms {
            let num = r["number"].as_str().unwrap_or("");
            if num.is_empty() {
                continue;
            }
            let tname = r["typeName"].as_str().unwrap_or("Standard");
            let tid = *type_ids.get(tname).unwrap_or(&1);
            tx.execute(
                "INSERT OR IGNORE INTO rooms (number, type_id) VALUES (?1, ?2)",
                params![num, tid],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if let Some(staff) = payload["staff"].as_array() {
        for s in staff {
            let full = s["fullName"].as_str().unwrap_or("Manager");
            let user = s["username"].as_str().unwrap_or("");
            if user.is_empty() {
                continue;
            }
            let role = s["role"].as_str().unwrap_or("Developer");
            let pw = s["password"].as_str().unwrap_or("");
            tx.execute(
                "INSERT OR REPLACE INTO staff (full_name, username, role, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![full, user, role, hash_password(pw, user), now_str()],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if features["laundry"].as_bool().unwrap_or(false) {
        tx.execute("DELETE FROM laundry_items", []).map_err(|e| e.to_string())?;
        if let Some(items) = payload["laundryItems"].as_array() {
            for it in items {
                tx.execute(
                    "INSERT INTO laundry_items (name, service, price) VALUES (?1, ?2, ?3)",
                    params![
                        it["name"].as_str().unwrap_or(""),
                        it["service"].as_str().unwrap_or(""),
                        it["price"].as_f64().unwrap_or(0.0)
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn login(db: tauri::State<Db>, username: String, password: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let row = conn.query_row(
        "SELECT s.role, s.password_hash, p.hotel_name FROM staff s, hotel_profile p WHERE s.username = ?1 AND p.id = 1",
        params![username],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    );
    match row {
        Ok((role, hash, hotel)) => {
            if hash_password(&password, &username) == hash {
                Ok(json!({ "ok": true, "role": role, "hotel_name": hotel }))
            } else {
                Ok(json!({ "ok": false, "error": "Incorrect username or password" }))
            }
        }
        Err(_) => Ok(json!({ "ok": false, "error": "Incorrect username or password" })),
    }
}

#[tauri::command]
pub fn profile_get(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let row = conn.query_row("SELECT hotel_name, tagline, theme_primary, theme_accent, theme_cream, features, version FROM hotel_profile WHERE id = 1", [], |r| {
        Ok(json!({
            "hotelName": r.get::<_, String>(0)?,
            "tagline": r.get::<_, String>(1)?,
            "themePrimary": r.get::<_, String>(2)?,
            "themeAccent": r.get::<_, String>(3)?,
            "themeCream": r.get::<_, String>(4)?,
            "features": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(json!({})),
            "version": r.get::<_, String>(6)?
        }))
    });
    row.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dashboard_stats(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let today = chrono::Local::now().date_naive().to_string();
    let (checking_out, arrival): (i64, i64) = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM bookings WHERE status='checked_in' AND check_out = ?1),
                    (SELECT COUNT(*) FROM bookings WHERE status='reserved' AND check_in = ?1)",
            params![today],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let (total, occupied, available, ooo) = conn
        .query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN state='occupied' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN state='available' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN state='out_of_order' THEN 1 ELSE 0 END), 0)
             FROM rooms",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?;
    let mut by_type = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT t.name, t.rate, COUNT(r.id),
                    COALESCE(SUM(CASE WHEN r.state='occupied' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.state='available' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.state='out_of_order' THEN 1 ELSE 0 END), 0),
                    (SELECT COUNT(*) FROM booking_rooms br
                       JOIN bookings b ON b.id = br.booking_id
                       JOIN rooms r2 ON r2.id = br.room_id
                       WHERE r2.type_id = t.id AND b.status = 'checked_in' AND b.check_out = ?1)
             FROM room_types t LEFT JOIN rooms r ON r.type_id = t.id
             GROUP BY t.id ORDER BY t.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![today], |r| {
            Ok(json!({
                "name": r.get::<_, String>(0)?,
                "rate": r.get::<_, f64>(1)?,
                "total": r.get::<_, i64>(2)?,
                "occupied": r.get::<_, i64>(3)?,
                "available": r.get::<_, i64>(4)?,
                "outOfOrder": r.get::<_, i64>(5)?,
                "checkingOut": r.get::<_, i64>(6)?
            }))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        by_type.push(row.map_err(|e| e.to_string())?);
    }
    Ok(json!({
        "totalRooms": total, "occupied": occupied, "available": available,
        "checkingOut": checking_out, "arrival": arrival, "outOfOrder": ooo,
        "byType": by_type
    }))
}

#[tauri::command]
pub fn rooms_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, t.name, t.rate, r.state FROM rooms r JOIN room_types t ON t.id = r.type_id ORDER BY r.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "number": r.get::<_, String>(1)?,
                "typeName": r.get::<_, String>(2)?,
                "rate": r.get::<_, f64>(3)?,
                "state": r.get::<_, String>(4)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn room_types_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT id, name, rate FROM room_types ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "rate": r.get::<_, f64>(2)? }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn room_type_add(db: tauri::State<Db>, name: String, rate: f64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO room_types (name, rate) VALUES (?1, ?2)",
        params![name, rate],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn room_add(db: tauri::State<Db>, number: String, type_name: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let tid: i64 = conn
        .query_row(
            "SELECT id FROM room_types WHERE name = ?1",
            params![type_name],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR IGNORE INTO rooms (number, type_id) VALUES (?1, ?2)",
        params![number, tid],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn staff_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT id, full_name, username, role FROM staff ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "fullName": r.get::<_, String>(1)?,
                "username": r.get::<_, String>(2)?,
                "role": r.get::<_, String>(3)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn memo_add(db: tauri::State<Db>, body: String, author: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "INSERT INTO memos (body, author, created_at) VALUES (?1, ?2, ?3)",
        params![body, author, now_str()],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn memo_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare("SELECT id, body, author, created_at FROM memos ORDER BY id DESC LIMIT 20")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "body": r.get::<_, String>(1)?,
                "author": r.get::<_, String>(2)?,
                "createdAt": r.get::<_, String>(3)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}
