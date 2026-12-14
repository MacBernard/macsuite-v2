use crate::billing;
use crate::db::{audit, node_id, now_utc, outbox, profile_smart_cards, uuid_v7, Db};
use crate::locks::{self, KeyIssueRequest};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

const DESK_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS guests (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '', address TEXT NOT NULL DEFAULT '',
  id_type TEXT NOT NULL DEFAULT '', id_number TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '', created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS bookings (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, guest_id TEXT NOT NULL REFERENCES guests(id),
  source TEXT NOT NULL DEFAULT 'walk_in', status TEXT NOT NULL DEFAULT 'reserved',
  check_in TEXT NOT NULL, check_out TEXT NOT NULL, nights INTEGER NOT NULL,
  adults INTEGER NOT NULL DEFAULT 1,
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0, notes TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '', created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS booking_rooms (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), rate_kobo INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS booking_nights (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), date TEXT NOT NULL,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_desk_booking_nights_live ON booking_nights(room_id, date) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS ix_desk_booking_nights_booking ON booking_nights(booking_id);
CREATE TABLE IF NOT EXISTS keycards (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), card_code TEXT NOT NULL, vendor TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active', expires_at TEXT NOT NULL DEFAULT '',
  issued_at TEXT, deactivated_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
";

type CmdResult<T> = Result<T, String>;

pub fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(DESK_SCHEMA).map_err(|e| e.to_string())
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


// ---- Guests -----------------------------------------------------------------

#[tauri::command]
pub fn guests_list(db: tauri::State<Db>, query: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let like = format!("%{}%", query.trim());
    let mut stmt = conn
        .prepare(
            "SELECT id, full_name, phone, email, address, id_type, id_number, notes FROM guests
             WHERE deleted_at IS NULL AND (?1 = '%%' OR full_name LIKE ?1 OR phone LIKE ?1 OR email LIKE ?1)
             ORDER BY created_at DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![like], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "fullName": r.get::<_, String>(1)?,
                "phone": r.get::<_, String>(2)?, "email": r.get::<_, String>(3)?,
                "address": r.get::<_, String>(4)?, "idType": r.get::<_, String>(5)?,
                "idNumber": r.get::<_, String>(6)?, "notes": r.get::<_, String>(7)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn guest_add(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let name = payload["fullName"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() { return Err("Guest name is required".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let id = uuid_v7();
    tx.execute(
        "INSERT INTO guests (id, full_name, phone, email, address, id_type, id_number, notes, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10)",
        params![id, name, payload["phone"].as_str().unwrap_or(""), payload["email"].as_str().unwrap_or(""),
                payload["address"].as_str().unwrap_or(""), payload["idType"].as_str().unwrap_or(""),
                payload["idNumber"].as_str().unwrap_or(""), payload["notes"].as_str().unwrap_or(""),
                now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    outbox(&tx, "guests", &id, "create", &payload)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id }))
}

// ---- Booking helpers --------------------------------------------------------

fn booking_row(conn: &rusqlite::Connection, id: &str) -> Result<Value, String> {
    conn.query_row(
        "SELECT b.id, b.code, b.status, b.source, b.check_in, b.check_out, b.nights, b.discount_per_night_kobo, b.notes, b.created_by, b.created_at,
                g.full_name, g.phone, g.email
         FROM bookings b JOIN guests g ON g.id = b.guest_id WHERE b.id = ?1 AND b.deleted_at IS NULL",
        params![id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "checkIn": r.get::<_, String>(4)?, "checkOut": r.get::<_, String>(5)?,
                "nights": r.get::<_, i64>(6)?, "discountPerNight": r.get::<_, i64>(7)?,
                "notes": r.get::<_, String>(8)?, "createdBy": r.get::<_, String>(9)?,
                "createdAt": r.get::<_, String>(10)?,
                "guestName": r.get::<_, String>(11)?, "guestPhone": r.get::<_, String>(12)?,
                "guestEmail": r.get::<_, String>(13)?
            }))
        },
    )
    .map_err(|_| "Booking not found".to_string())
}

fn bill_for(conn: &rusqlite::Connection, id: &str, nights: i64, discount_kobo: i64) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT r.number, t.name, br.rate_kobo FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id JOIN room_types t ON t.id = r.type_id
             WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
        })
        .map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    let mut trc: i64 = 0;
    for row in rows {
        let (number, tname, rate) = row.map_err(|e| e.to_string())?;
        let line_total = billing::room_line_total_kobo(rate, discount_kobo, nights);
        trc += line_total;
        let per_night_gross = line_total / nights.max(1);
        lines.push(json!({
            "room": number, "type": tname, "nights": nights,
            "perNightGross": per_night_gross, "lineTotal": line_total
        }));
    }
    // VAT is computed ONCE on the folio total, never per night or per line.
    let taxable = billing::taxable_total_kobo(trc, 0, 0, 0);
    let (vat, net) = billing::vat_extract_kobo(taxable);
    Ok(json!({ "trc": trc, "vat": vat, "net": net, "lines": lines, "discountPerNight": discount_kobo }))
}

fn cards_for(conn: &rusqlite::Connection, booking_id: &str) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT k.id, k.room_id, r.number, k.card_code, k.vendor, k.status, k.issued_at, k.expires_at, k.deactivated_at
             FROM keycards k JOIN rooms r ON r.id = k.room_id WHERE k.booking_id = ?1 AND k.deleted_at IS NULL ORDER BY k.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "roomId": r.get::<_, String>(1)?,
                "room": r.get::<_, String>(2)?, "cardCode": r.get::<_, String>(3)?,
                "vendor": r.get::<_, String>(4)?, "status": r.get::<_, String>(5)?,
                "issuedAt": r.get::<_, String>(6)?, "expiresAt": r.get::<_, String>(7)?,
                "deactivatedAt": r.get::<_, String>(8)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

fn rooms_of(conn: &rusqlite::Connection, booking_id: &str) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT br.room_id, r.number, t.name, br.rate_kobo FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id JOIN room_types t ON t.id = r.type_id
             WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "roomId": r.get::<_, String>(0)?, "room": r.get::<_, String>(1)?,
                "type": r.get::<_, String>(2)?, "rate": r.get::<_, i64>(3)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

/// Issue smart keys for every room on a booking. Called inside the check-in
/// transaction: a failure aborts the whole check-in, which is what "smart key
/// required for check-in" means. Manual-key hotels never reach this path.
fn issue_cards(tx: &rusqlite::Transaction, booking_id: &str) -> Result<(), String> {
    let (vendor, checkout_time): (String, String) = tx
        .query_row("SELECT lock_vendor, checkout_time FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    if locks::is_manual(&vendor) {
        return Err("Smart cards are enabled but this hotel is configured for manual keys; fix the lock vendor in Administration".into());
    }
    let provider = locks::provider_for(&vendor);
    let (check_out, guest_name): (String, String) = tx
        .query_row(
            "SELECT b.check_out, g.full_name FROM bookings b JOIN guests g ON g.id = b.guest_id WHERE b.id = ?1",
            params![booking_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .map_err(|e| e.to_string())?;
    // The expiry is encoded into the card at issue: an offline lock cannot be
    // told later to stop working, so the deadline rides on the card itself.
    let expires_at = format!("{} {}", check_out, checkout_time);
    let mut seq = 0;
    let mut stmt = tx
        .prepare("SELECT br.room_id, r.number FROM booking_rooms br JOIN rooms r ON r.id = br.room_id WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id")
        .map_err(|e| e.to_string())?;
    let room_rows: Vec<(String, String)> = stmt
        .query_map(params![booking_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    for (room_id, room_number) in room_rows {
        seq += 1;
        let req = KeyIssueRequest {
            booking_id: booking_id.to_string(),
            room_id: room_id.clone(),
            seq,
            expires_at: expires_at.clone(),
            guest_name: guest_name.clone(),
            room_number: room_number.clone(),
        };
        let cred = provider.issue(&req)?;
        let kid = uuid_v7();
        tx.execute(
            "INSERT INTO keycards (id, booking_id, room_id, card_code, vendor, status, expires_at, issued_at, origin_node)
             VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?7, ?8)",
            params![kid, booking_id, room_id, cred.code, cred.vendor, cred.expires_at, now_utc(), node_id(tx)],
        )
        .map_err(|e| e.to_string())?;
        outbox(tx, "keycards", &kid, "create", &cred.payload)?;
    }
    Ok(())
}

// ---- Bookings ---------------------------------------------------------------

#[tauri::command]
pub fn booking_create(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let check_in = payload["checkIn"].as_str().unwrap_or("").to_string();
    let check_out = payload["checkOut"].as_str().unwrap_or("").to_string();
    let nights = nights_between(&check_in, &check_out)?;
    let source = payload["source"].as_str().unwrap_or("walk_in");
    let discount_kobo = payload["discountPerNight"].as_i64().unwrap_or(0);
    let check_in_now = payload["checkInNow"].as_bool().unwrap_or(false);

    let rooms = payload["rooms"].as_array().ok_or("Pick at least one room")?;
    if rooms.is_empty() { return Err("Pick at least one room".into()); }

    let node = node_id(&conn);
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let guest_id: String = if let Some(gid) = payload["guestId"].as_str() {
        gid.to_string()
    } else {
        let g = &payload["guest"];
        let name = g["fullName"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() { return Err("Guest name is required".into()); }
        let gid = uuid_v7();
        tx.execute(
            "INSERT INTO guests (id, full_name, phone, email, address, id_type, id_number, notes, created_at, updated_at, origin_node)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10)",
            params![gid, name, g["phone"].as_str().unwrap_or(""), g["email"].as_str().unwrap_or(""),
                    g["address"].as_str().unwrap_or(""), g["idType"].as_str().unwrap_or(""),
                    g["idNumber"].as_str().unwrap_or(""), g["notes"].as_str().unwrap_or(""),
                    now_utc(), node],
        )
        .map_err(|e| e.to_string())?;
        gid
    };
    let bid = uuid_v7();
    let now = now_utc();
    let adults = payload["adults"].as_i64().unwrap_or(1).max(1);
    tx.execute(
        "INSERT INTO bookings (id, code, guest_id, source, status, check_in, check_out, nights, adults, discount_per_night_kobo, notes, created_by, created_at, updated_at, origin_node)
         VALUES (?1, '', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13)",
        params![bid, guest_id, source, if check_in_now { "checked_in" } else { "reserved" },
                check_in, check_out, nights, adults, discount_kobo,
                payload["notes"].as_str().unwrap_or(""), payload["createdBy"].as_str().unwrap_or(""),
                now, node],
    )
    .map_err(|e| e.to_string())?;

    for r in rooms {
        let room_id = r["roomId"].as_str().ok_or("A selected room is missing")?.to_string();
        let rate_kobo: i64 = match r["rate"].as_i64() {
            Some(v) => v,
            None => tx
                .query_row(
                    "SELECT t.rate_kobo FROM rooms ro JOIN room_types t ON t.id = ro.type_id WHERE ro.id = ?1",
                    params![room_id],
                    |x| x.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or("A selected room no longer exists")?,
        };
        let room_number: String = tx
            .query_row("SELECT number FROM rooms WHERE id = ?1", params![room_id], |x| x.get(0))
            .map_err(|_| "A selected room no longer exists".to_string())?;
        // Availability is enforced by booking_nights: one live row per room per
        // night. Any existing live row for the same room and date is a clash.
        let clash: Option<String> = tx
            .query_row(
                "SELECT b.code FROM booking_nights n JOIN bookings b ON b.id = n.booking_id
                 WHERE n.room_id = ?1 AND n.deleted_at IS NULL AND b.status IN ('reserved','checked_in')
                   AND n.date >= ?2 AND n.date < ?3 LIMIT 1",
                params![room_id, check_in, check_out],
                |x| x.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(other) = clash {
            return Err(format!("Room {} is already booked for those dates ({})", room_number, other));
        }
        let brid = uuid_v7();
        tx.execute(
            "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![brid, bid, room_id, rate_kobo, now, node],
        )
        .map_err(|e| e.to_string())?;
        for i in 0..nights {
            let date = (chrono::NaiveDate::parse_from_str(&check_in, "%Y-%m-%d").unwrap()
                + chrono::Duration::days(i))
                .format("%Y-%m-%d")
                .to_string();
            let nid = uuid_v7();
            if tx.execute(
                "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![nid, bid, room_id, date, now, node],
            )
            .is_err()
            {
                return Err(format!("Room {} is already booked for {}", room_number, date));
            }
        }
        tx.execute(
            "UPDATE rooms SET state = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
            params![room_id, if check_in_now { "occupied" } else { "reserved" }, now],
        )
        .map_err(|e| e.to_string())?;
    }

    if check_in_now {
        // Smart-key hotels: the keys ARE the check-in. A failed issue rolls
        // the whole booking back, so no guest is marked in-house without a
        // working key. Manual-key hotels skip this entirely.
        if profile_smart_cards(&tx) {
            issue_cards(&tx, &bid)?;
        }
    }
    let code = format!("MS-{:05}", tx.query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get::<_, i64>(0)).unwrap_or(1) + 10000);
    tx.execute("UPDATE bookings SET code = ?1 WHERE id = ?2", params![code, bid]).map_err(|e| e.to_string())?;
    outbox(&tx, "bookings", &bid, "create", &payload)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": bid, "code": code }))
}

#[tauri::command]
pub fn bookings_list(db: tauri::State<Db>, status: String, from_date: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, b.status, b.source, b.check_in, b.check_out, b.nights, b.discount_per_night_kobo,
                    g.full_name, (SELECT COUNT(*) FROM booking_rooms br WHERE br.booking_id = b.id AND br.deleted_at IS NULL) AS room_count
             FROM bookings b JOIN guests g ON g.id = b.guest_id
             WHERE b.deleted_at IS NULL AND (?1 = '' OR b.status = ?1) AND (?2 = '' OR b.check_out >= ?2)
             ORDER BY b.check_in, b.created_at DESC LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![status, from_date], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "checkIn": r.get::<_, String>(4)?, "checkOut": r.get::<_, String>(5)?,
                "nights": r.get::<_, i64>(6)?, "discountPerNight": r.get::<_, i64>(7)?,
                "guestName": r.get::<_, String>(8)?, "roomCount": r.get::<_, i64>(9)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn booking_get(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut b = booking_row(&conn, &id)?;
    let rooms = rooms_of(&conn, &id)?;
    let bill = bill_for(&conn, &id, b["nights"].as_i64().unwrap_or(1), b["discountPerNight"].as_i64().unwrap_or(0))?;
    let cards = cards_for(&conn, &id)?;
    b["rooms"] = rooms;
    b["bill"] = bill;
    b["keycards"] = cards;
    Ok(b)
}

#[tauri::command]
pub fn booking_cancel(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status == "checked_in" { return Err("This guest is already checked in; use Check out instead".into()); }
    if status == "checked_out" { return Err("A completed stay cannot be cancelled".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute("UPDATE bookings SET status='cancelled', updated_at=?2, rev=rev+1 WHERE id=?1", params![id, now])
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE booking_rooms SET deleted_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND deleted_at IS NULL", params![id, now])
        .map_err(|e| e.to_string())?;
    // Nights tombstone out of the live index, freeing the rooms' calendar.
    tx.execute("UPDATE booking_nights SET deleted_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND deleted_at IS NULL", params![id, now])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE rooms SET state='available', updated_at=?2, rev=rev+1 WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id=?1) AND state='reserved'",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    outbox(&tx, "bookings", &id, "cancel", &json!({ "status": "cancelled" }))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn booking_check_in(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" { return Err("Only a reserved booking can be checked in".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute("UPDATE bookings SET status='checked_in', updated_at=?2, rev=rev+1 WHERE id=?1", params![id, now])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE rooms SET state='occupied', updated_at=?2, rev=rev+1 WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id=?1 AND deleted_at IS NULL)",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    if profile_smart_cards(&tx) {
        issue_cards(&tx, &id)?;
    }
    outbox(&tx, "bookings", &id, "check_in", &json!({ "status": "checked_in" }))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn booking_check_out(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status != "checked_in" { return Err("Only a checked-in guest can be checked out".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute("UPDATE bookings SET status='checked_out', updated_at=?2, rev=rev+1 WHERE id=?1", params![id, now])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE rooms SET state='dirty', updated_at=?2, rev=rev+1 WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id=?1 AND deleted_at IS NULL)",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE keycards SET status='inactive', deactivated_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND status='active' AND deleted_at IS NULL",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    outbox(&tx, "bookings", &id, "check_out", &json!({ "status": "checked_out" }))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

// ---- Rooms & rack -----------------------------------------------------------

#[tauri::command]
pub fn room_set_state(db: tauri::State<Db>, room_id: String, state: String) -> CmdResult<Value> {
    let allowed = ["available", "dirty", "out_of_order", "out_of_service"];
    if !allowed.contains(&state.as_str()) { return Err("Unsupported room state".into()); }
    let mut conn = db.0.lock().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE rooms SET state=?2, updated_at=?3, rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
        params![room_id, state, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    outbox(&tx, "rooms", &room_id, "update", &json!({ "state": state }))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

#[tauri::command]
pub fn rooms_board(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, r.state, t.name, t.rate_kobo,
                    (SELECT g.full_name FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id
                     JOIN guests g ON g.id = b.guest_id
                     WHERE br.room_id = r.id AND br.deleted_at IS NULL AND b.deleted_at IS NULL
                       AND b.status IN ('reserved','checked_in')
                     ORDER BY b.check_in LIMIT 1) AS next_guest
             FROM rooms r JOIN room_types t ON t.id = r.type_id WHERE r.deleted_at IS NULL ORDER BY r.number",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "number": r.get::<_, String>(1)?,
                "state": r.get::<_, String>(2)?, "type": r.get::<_, String>(3)?,
                "rate": r.get::<_, i64>(4)?, "nextGuest": r.get::<_, Option<String>>(5)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

/// The room rack: rooms as rows, nights as columns, spans carrying the guest
/// name so the front desk reads the whole hotel at a glance.
#[tauri::command]
pub fn rack_grid(db: tauri::State<Db>, start_date: String, days: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let start = chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .map_err(|_| "start date must be YYYY-MM-DD".to_string())?;
    let days = days.clamp(1, 31);
    let mut dates = Vec::new();
    for i in 0..days {
        dates.push((start + chrono::Duration::days(i)).format("%Y-%m-%d").to_string());
    }
    let last = dates[dates.len() - 1].clone();

    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, r.state, t.name FROM rooms r JOIN room_types t ON t.id = r.type_id WHERE r.deleted_at IS NULL ORDER BY r.number",
        )
        .map_err(|e| e.to_string())?;
    let room_rows: Vec<(String, String, String, String)> = stmt
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();

    let mut stmt = conn
        .prepare(
            "SELECT br.room_id, b.check_in, b.check_out, b.status, b.code, g.full_name
             FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id JOIN guests g ON g.id = b.guest_id
             WHERE br.deleted_at IS NULL AND b.deleted_at IS NULL
               AND b.status IN ('reserved','checked_in','checked_out')
               AND b.check_in < ?1 AND b.check_out > ?2",
        )
        .map_err(|e| e.to_string())?;
    let spans: Vec<(String, String, String, String, String, String)> = stmt
        .query_map(params![last, start_date], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?
            ))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();

    let mut out = Vec::new();
    for (room_id, number, state, tname) in room_rows {
        let mut row_spans = Vec::new();
        for (rid, ci, co, status, code, guest) in &spans {
            if rid != &room_id { continue; }
            row_spans.push(json!({
                "bookingId": code, "code": code, "guestName": guest,
                "status": status, "checkIn": ci, "checkOut": co
            }));
        }
        out.push(json!({
            "roomId": room_id, "room": number, "state": state, "type": tname, "spans": row_spans
        }));
    }
    Ok(json!({ "dates": dates, "today": chrono::Local::now().date_naive().to_string(), "rows": out }))
}

// ---- Keycards ---------------------------------------------------------------

#[tauri::command]
pub fn keycards_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT k.id, k.booking_id, b.code, r.number, k.card_code, k.vendor, k.status, k.issued_at, k.expires_at, k.deactivated_at
             FROM keycards k JOIN bookings b ON b.id = k.booking_id JOIN rooms r ON r.id = k.room_id
             WHERE k.deleted_at IS NULL ORDER BY k.issued_at DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "bookingId": r.get::<_, String>(1)?,
                "bookingCode": r.get::<_, String>(2)?, "room": r.get::<_, String>(3)?,
                "cardCode": r.get::<_, String>(4)?, "vendor": r.get::<_, String>(5)?,
                "status": r.get::<_, String>(6)?, "issuedAt": r.get::<_, String>(7)?,
                "expiresAt": r.get::<_, String>(8)?, "deactivatedAt": r.get::<_, String>(9)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

#[tauri::command]
pub fn keycard_deactivate(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute(
        "UPDATE keycards SET status='inactive', deactivated_at=?2, updated_at=?2, rev=rev+1 WHERE id=?1",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    outbox(&tx, "keycards", &id, "revoke", &json!({ "status": "inactive" }))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// Guest Chart (addendum 3.3 / section 1): the in-stay ledger. One row per
/// live, non-cancelled booking: guest, room(s), check-in, check-out, adults,
/// nights, discount, total dues and outstanding balance. Dues and balance are
/// computed here through the billing module, never in a screen.
#[tauri::command]
pub fn chart_ledger(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, g.full_name, b.status, b.check_in, b.check_out, b.adults, b.nights, b.discount_per_night_kobo
             FROM bookings b JOIN guests g ON g.id = b.guest_id
             WHERE b.deleted_at IS NULL AND b.status IN ('reserved','checked_in')
             ORDER BY b.check_in, b.code",
        )
        .map_err(|e| e.to_string())?;
    let bookings = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, i64>(8)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for b in bookings {
        let (id, code, guest, status, check_in, check_out, adults, nights, discount) =
            b.map_err(|e| e.to_string())?;
        let mut rooms: Vec<String> = Vec::new();
        let mut dues: i64 = 0;
        let mut br = conn
            .prepare(
                "SELECT r.number, br.rate_kobo FROM booking_rooms br
                 JOIN rooms r ON r.id = br.room_id
                 WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY r.number",
            )
            .map_err(|e| e.to_string())?;
        let rows = br
            .query_map(params![id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (number, rate) = row.map_err(|e| e.to_string())?;
            dues += billing::room_line_total_kobo(rate, discount, nights);
            rooms.push(number);
        }
        let (deposits, payouts): (i64, i64) = conn
            .query_row(
                "SELECT
                    COALESCE(SUM(CASE WHEN category = 'deposit' THEN amount_kobo ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN category = 'payout' THEN amount_kobo ELSE 0 END), 0)
                 FROM payments WHERE booking_id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        let (_, balance) = billing::folio_totals_kobo(dues, 0, 0, 0, deposits, payouts);
        out.push(json!({
            "id": id, "code": code, "guest": guest, "status": status,
            "checkIn": check_in, "checkOut": check_out,
            "adults": adults, "nights": nights,
            "discountPerNight": discount, "rooms": rooms.join(", "),
            "totalDues": dues, "balance": balance
        }));
    }
    Ok(Value::Array(out))
}

/// Record one payment (addendum 4.1 rules 11 and 12). Append-only: a
/// correction is a new reversing entry with a reason, never an edit.
#[tauri::command]
pub fn payment_record(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let booking_id = payload["bookingId"].as_str().ok_or("Booking is required")?.to_string();
    let category = payload["category"].as_str().unwrap_or("");
    if !matches!(category, "deposit" | "payout") {
        return Err("Category must be Deposit or Payout".into());
    }
    let method = payload["method"].as_str().unwrap_or("");
    if !matches!(method, "cash" | "pos" | "transfer") {
        return Err("Method must be Cash, Point of Sale or Transfer".into());
    }
    let amount = payload["amountKobo"].as_i64().unwrap_or(0);
    if amount <= 0 {
        return Err("Amount must be greater than zero".into());
    }
    let exists: Option<String> = conn
        .query_row(
            "SELECT id FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![booking_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_none() {
        return Err("Booking not found".into());
    }
    let pid = uuid_v7();
    let paid_at = payload["paidAt"].as_str().unwrap_or("").to_string();
    let details = payload["details"].as_str().unwrap_or("").to_string();
    let recorded_by = payload["recordedBy"].as_str().unwrap_or("").to_string();
    conn.execute(
        "INSERT INTO payments (id, booking_id, category, method, amount_kobo, details, paid_at, recorded_by, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![pid, booking_id, category, method, amount, details, paid_at, recorded_by, now_utc(), node_id(&conn)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &conn,
        &recorded_by,
        "payment.record",
        "payment",
        &pid,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": pid }))
}
