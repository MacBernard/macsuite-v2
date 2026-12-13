use crate::db::Db;
use crate::locks;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Mutex;

pub const DESK_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS guests (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  full_name TEXT NOT NULL,
  phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  id_type TEXT NOT NULL DEFAULT '',
  id_number TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS bookings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  code TEXT NOT NULL UNIQUE,
  guest_id INTEGER NOT NULL REFERENCES guests(id),
  source TEXT NOT NULL DEFAULT 'walk_in',
  status TEXT NOT NULL DEFAULT 'reserved',
  check_in TEXT NOT NULL,
  check_out TEXT NOT NULL,
  nights INTEGER NOT NULL,
  discount_per_night REAL NOT NULL DEFAULT 0,
  notes TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '',
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS booking_rooms (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  booking_id INTEGER NOT NULL REFERENCES bookings(id),
  room_id INTEGER NOT NULL REFERENCES rooms(id),
  rate REAL NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS keycards (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  booking_id INTEGER NOT NULL,
  room_id INTEGER NOT NULL,
  card_code TEXT NOT NULL,
  vendor TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active',
  issued_at TEXT,
  deactivated_at TEXT
);
";

type CmdResult<T> = Result<T, String>;

fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn nights_between(check_in: &str, check_out: &str) -> Result<i64, String> {
    let ci = chrono::NaiveDate::parse_from_str(check_in, "%Y-%m-%d")
        .map_err(|_| "check-in date must be YYYY-MM-DD".to_string())?;
    let co = chrono::NaiveDate::parse_from_str(check_out, "%Y-%m-%d")
        .map_err(|_| "check-out date must be YYYY-MM-DD".to_string())?;
    let n = (co - ci).num_days();
    if n < 1 {
        return Err("Check-out must be at least one night after check-in".into());
    }
    Ok(n)
}

const VAT_DIVISOR: f64 = 1.075;

fn money(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(DESK_SCHEMA).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn guests_list(db: tauri::State<Db>, query: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let like = format!("%{}%", query.trim());
    let mut stmt = conn
        .prepare(
            "SELECT id, full_name, phone, email, address, id_type, id_number, notes FROM guests
             WHERE (?1 = '%%' OR full_name LIKE ?1 OR phone LIKE ?1 OR email LIKE ?1)
             ORDER BY id DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![like], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "fullName": r.get::<_, String>(1)?,
                "phone": r.get::<_, String>(2)?, "email": r.get::<_, String>(3)?,
                "address": r.get::<_, String>(4)?, "idType": r.get::<_, String>(5)?,
                "idNumber": r.get::<_, String>(6)?, "notes": r.get::<_, String>(7)?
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
pub fn guest_add(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let name = payload["fullName"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return Err("Guest name is required".into());
    }
    conn.execute(
        "INSERT INTO guests (full_name, phone, email, address, id_type, id_number, notes, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            name,
            payload["phone"].as_str().unwrap_or(""),
            payload["email"].as_str().unwrap_or(""),
            payload["address"].as_str().unwrap_or(""),
            payload["idType"].as_str().unwrap_or(""),
            payload["idNumber"].as_str().unwrap_or(""),
            payload["notes"].as_str().unwrap_or(""),
            now_str()
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": conn.last_insert_rowid() }))
}

fn booking_row(conn: &rusqlite::Connection, id: i64) -> Result<Value, String> {
    conn.query_row(
        "SELECT b.id, b.code, b.status, b.source, b.check_in, b.check_out, b.nights, b.discount_per_night, b.notes, b.created_by, b.created_at,
                g.full_name, g.phone, g.email
         FROM bookings b JOIN guests g ON g.id = b.guest_id WHERE b.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "checkIn": r.get::<_, String>(4)?, "checkOut": r.get::<_, String>(5)?,
                "nights": r.get::<_, i64>(6)?, "discountPerNight": r.get::<_, f64>(7)?,
                "notes": r.get::<_, String>(8)?, "createdBy": r.get::<_, String>(9)?,
                "createdAt": r.get::<_, String>(10)?,
                "guestName": r.get::<_, String>(11)?, "guestPhone": r.get::<_, String>(12)?,
                "guestEmail": r.get::<_, String>(13)?
            }))
        },
    )
    .map_err(|e| e.to_string())
}

fn bill_for(conn: &rusqlite::Connection, id: i64, nights: i64, discount: f64) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT r.number, t.name, br.rate FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id JOIN room_types t ON t.id = r.type_id
             WHERE br.booking_id = ?1 ORDER BY br.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    let mut trc = 0.0;
    for row in rows {
        let (number, tname, rate) = row.map_err(|e| e.to_string())?;
        let per_night_gross = money((rate - discount).max(0.0));
        let net = money(per_night_gross / VAT_DIVISOR);
        let vat = money(per_night_gross - net);
        let line_total = money(per_night_gross * nights as f64);
        trc += line_total;
        lines.push(json!({
            "room": number, "type": tname, "nights": nights,
            "perNightGross": per_night_gross, "perNightNet": net, "perNightVat": vat,
            "lineTotal": line_total
        }));
    }
    Ok(json!({ "trc": money(trc), "lines": lines, "discountPerNight": discount }))
}

fn cards_for(conn: &rusqlite::Connection, booking_id: i64) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT k.id, k.room_id, r.number, k.card_code, k.vendor, k.status, k.issued_at, k.deactivated_at
             FROM keycards k JOIN rooms r ON r.id = k.room_id WHERE k.booking_id = ?1 ORDER BY k.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "roomId": r.get::<_, i64>(1)?,
                "room": r.get::<_, String>(2)?, "cardCode": r.get::<_, String>(3)?,
                "vendor": r.get::<_, String>(4)?, "status": r.get::<_, String>(5)?,
                "issuedAt": r.get::<_, String>(6)?, "deactivatedAt": r.get::<_, String>(7)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

fn rooms_of(conn: &rusqlite::Connection, booking_id: i64) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT br.room_id, r.number, t.name, br.rate FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id JOIN room_types t ON t.id = r.type_id
             WHERE br.booking_id = ?1 ORDER BY br.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "roomId": r.get::<_, i64>(0)?, "room": r.get::<_, String>(1)?,
                "type": r.get::<_, String>(2)?, "rate": r.get::<_, f64>(3)?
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
pub fn booking_create(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let check_in = payload["checkIn"].as_str().unwrap_or("").to_string();
    let check_out = payload["checkOut"].as_str().unwrap_or("").to_string();
    let nights = nights_between(&check_in, &check_out)?;
    let source = payload["source"].as_str().unwrap_or("walk_in");
    let discount = payload["discountPerNight"].as_f64().unwrap_or(0.0);
    let check_in_now = payload["checkInNow"].as_bool().unwrap_or(false);

    let rooms = payload["rooms"]
        .as_array()
        .ok_or("Pick at least one room")?;
    if rooms.is_empty() {
        return Err("Pick at least one room".into());
    }

    // Guest: existing id or a new record
    let guest_id = if let Some(gid) = payload["guestId"].as_i64() {
        gid
    } else {
        let g = &payload["guest"];
        let name = g["fullName"].as_str().unwrap_or("").trim();
        if name.is_empty() {
            return Err("Guest name is required".into());
        }
        conn.execute(
            "INSERT INTO guests (full_name, phone, email, address, id_type, id_number, notes, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![name, g["phone"].as_str().unwrap_or(""), g["email"].as_str().unwrap_or(""),
                    g["address"].as_str().unwrap_or(""), g["idType"].as_str().unwrap_or(""),
                    g["idNumber"].as_str().unwrap_or(""), g["notes"].as_str().unwrap_or(""), now_str()],
        )
        .map_err(|e| e.to_string())?;
        conn.last_insert_rowid()
    };

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO bookings (code, guest_id, source, status, check_in, check_out, nights, discount_per_night, notes, created_by, created_at)
         VALUES ('', ?1, ?2, 'reserved', ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![guest_id, source, check_in, check_out, nights, discount,
                payload["notes"].as_str().unwrap_or(""), payload["createdBy"].as_str().unwrap_or(""), now_str()],
    )
    .map_err(|e| e.to_string())?;
    let bid = tx.last_insert_rowid();
    let code = format!("MS-{:05}", bid);
    tx.execute("UPDATE bookings SET code = ?1 WHERE id = ?2", params![code, bid])
        .map_err(|e| e.to_string())?;

    for r in rooms {
        let room_id = r["roomId"].as_i64().ok_or("A selected room is missing")?;
        let rate: f64 = match r["rate"].as_f64() {
            Some(v) => v,
            None => tx
                .query_row(
                    "SELECT t.rate FROM rooms ro JOIN room_types t ON t.id = ro.type_id WHERE ro.id = ?1",
                    params![room_id],
                    |x| x.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or("A selected room no longer exists")?,
        };
        let clash: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM booking_rooms br JOIN bookings b2 ON b2.id = br.booking_id
                 WHERE br.room_id = ?1 AND b2.status IN ('reserved','checked_in')
                   AND b2.check_in < ?3 AND b2.check_out > ?2",
                params![room_id, check_in, check_out],
                |x| x.get(0),
            )
            .map_err(|e| e.to_string())?;
        if clash > 0 {
            return Err(format!("Room is already booked for those dates"));
        }
        tx.execute(
            "INSERT INTO booking_rooms (booking_id, room_id, rate) VALUES (?1, ?2, ?3)",
            params![bid, room_id, rate],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE rooms SET state = 'reserved' WHERE id = ?1",
            params![room_id],
        )
        .map_err(|e| e.to_string())?;
    }

    if check_in_now {
        tx.execute("UPDATE bookings SET status = 'checked_in' WHERE id = ?1", params![bid])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE rooms SET state = 'occupied' WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id = ?1)",
            params![bid],
        )
        .map_err(|e| e.to_string())?;
        issue_cards(&tx, bid)?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": bid, "code": code }))
}

fn issue_cards(tx: &rusqlite::Transaction, booking_id: i64) -> Result<(), String> {
    let vendor: String = tx
        .query_row("SELECT lock_vendor FROM hotel_profile WHERE id = 1", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if locks::is_manual(&vendor) {
        return Ok(());
    }
    let mut seq = 0;
    let mut stmt = tx
        .prepare("SELECT room_id FROM booking_rooms WHERE booking_id = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let room_ids: Vec<i64> = stmt
        .query_map(params![booking_id], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    for room_id in room_ids {
        seq += 1;
        tx.execute(
            "INSERT INTO keycards (booking_id, room_id, card_code, vendor, status, issued_at) VALUES (?1, ?2, ?3, ?4, 'active', ?5)",
            params![booking_id, room_id, locks::issue_code(&vendor, booking_id, room_id, seq), vendor, now_str()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn bookings_list(db: tauri::State<Db>, status: String, from_date: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, b.status, b.source, b.check_in, b.check_out, b.nights, b.discount_per_night,
                    g.full_name, (SELECT COUNT(*) FROM booking_rooms br WHERE br.booking_id = b.id) AS room_count
             FROM bookings b JOIN guests g ON g.id = b.guest_id
             WHERE (?1 = '' OR b.status = ?1) AND (?2 = '' OR b.check_out >= ?2)
             ORDER BY b.check_in, b.id DESC LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![status, from_date], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "checkIn": r.get::<_, String>(4)?, "checkOut": r.get::<_, String>(5)?,
                "nights": r.get::<_, i64>(6)?, "discountPerNight": r.get::<_, f64>(7)?,
                "guestName": r.get::<_, String>(8)?, "roomCount": r.get::<_, i64>(9)?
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
pub fn booking_get(db: tauri::State<Db>, id: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut b = booking_row(&conn, id)?;
    let rooms = rooms_of(&conn, id)?;
    let bill = bill_for(&conn, id, b["nights"].as_i64().unwrap_or(1), b["discountPerNight"].as_f64().unwrap_or(0.0))?;
    let cards = cards_for(&conn, id)?;
    b["rooms"] = rooms;
    b["bill"] = bill;
    b["keycards"] = cards;
    Ok(b)
}

#[tauri::command]
pub fn booking_cancel(db: tauri::State<Db>, id: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status == "checked_in" {
        return Err("This guest is already checked in; use Check out instead".into());
    }
    if status == "checked_out" {
        return Err("A completed stay cannot be cancelled".into());
    }
    conn.execute("UPDATE bookings SET status = 'cancelled' WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE rooms SET state = 'available' WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id = ?1)",
        params![id],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn booking_check_in(db: tauri::State<Db>, id: i64) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" {
        return Err("Only a reserved booking can be checked in".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("UPDATE bookings SET status = 'checked_in' WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE rooms SET state = 'occupied' WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id = ?1)",
        params![id],
    )
    .map_err(|e| e.to_string())?;
    issue_cards(&tx, id)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn booking_check_out(db: tauri::State<Db>, id: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status != "checked_in" {
        return Err("Only a checked-in guest can be checked out".into());
    }
    let now = now_str();
    conn.execute("UPDATE bookings SET status = 'checked_out' WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE rooms SET state = 'dirty' WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id = ?1)",
        params![id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE keycards SET status = 'inactive', deactivated_at = ?2 WHERE booking_id = ?1 AND status = 'active'",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn room_set_state(db: tauri::State<Db>, room_id: i64, state: String) -> CmdResult<Value> {
    let allowed = ["available", "dirty", "out_of_order", "out_of_service"];
    if !allowed.contains(&state.as_str()) {
        return Err("Unsupported room state".into());
    }
    let conn = db.0.lock().unwrap();
    conn.execute("UPDATE rooms SET state = ?2 WHERE id = ?1", params![room_id, state])
        .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn rooms_board(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, r.state, t.name, t.rate,
                    (SELECT g.full_name FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id
                     JOIN guests g ON g.id = b.guest_id
                     WHERE br.room_id = r.id AND b.status IN ('reserved','checked_in')
                     ORDER BY b.check_in LIMIT 1) AS next_guest
             FROM rooms r JOIN room_types t ON t.id = r.type_id ORDER BY r.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?,
                "state": r.get::<_, String>(2)?, "type": r.get::<_, String>(3)?,
                "rate": r.get::<_, f64>(4)?, "nextGuest": r.get::<_, Option<String>>(5)?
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
pub fn chart_grid(db: tauri::State<Db>, start_date: String, days: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let start = chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .map_err(|_| "start date must be YYYY-MM-DD".to_string())?;
    let days = days.clamp(1, 31);
    let mut dates = Vec::new();
    for i in 0..days {
        dates.push((start + chrono::Duration::days(i)).format("%Y-%m-%d").to_string());
    }
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, t.name FROM rooms r JOIN room_types t ON t.id = r.type_id ORDER BY r.id",
        )
        .map_err(|e| e.to_string())?;
    let room_rows: Vec<(i64, String, String)> = stmt
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();

    let mut stmt = conn
        .prepare(
            "SELECT br.room_id, b.check_in, b.check_out FROM booking_rooms br
             JOIN bookings b ON b.id = br.booking_id
             WHERE b.status IN ('reserved','checked_in','checked_out')
               AND b.check_in < ?1 AND b.check_out > ?2",
        )
        .map_err(|e| e.to_string())?;
    let last = dates[dates.len() - 1].clone();
    let spans: Vec<(i64, String, String)> = stmt
        .query_map(params![last, start_date], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();

    let mut out = Vec::new();
    for (room_id, number, tname) in room_rows {
        let mut cells = Vec::new();
        for d in &dates {
            let occupied = spans
                .iter()
                .any(|(rid, ci, co)| *rid == room_id && ci.as_str() <= d.as_str() && co.as_str() > d.as_str());
            cells.push(occupied);
        }
        out.push(json!({ "room": number, "type": tname, "cells": cells }));
    }
    Ok(json!({ "dates": dates, "rows": out }))
}

#[tauri::command]
pub fn keycards_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT k.id, k.booking_id, b.code, r.number, k.card_code, k.vendor, k.status, k.issued_at, k.deactivated_at
             FROM keycards k JOIN bookings b ON b.id = k.booking_id JOIN rooms r ON r.id = k.room_id
             ORDER BY k.id DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "bookingId": r.get::<_, i64>(1)?,
                "bookingCode": r.get::<_, String>(2)?, "room": r.get::<_, String>(3)?,
                "cardCode": r.get::<_, String>(4)?, "vendor": r.get::<_, String>(5)?,
                "status": r.get::<_, String>(6)?, "issuedAt": r.get::<_, String>(7)?,
                "deactivatedAt": r.get::<_, String>(8)?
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
pub fn keycard_deactivate(db: tauri::State<Db>, id: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE keycards SET status = 'inactive', deactivated_at = ?2 WHERE id = ?1",
        params![id, now_str()],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}
