use crate::billing;
use crate::db::{audit, node_id, now_utc, profile_smart_cards, require_session, staff_role, terminal_code, uuid_v7, Db, MENU_READ_ROLES};
use crate::locks::{self, KeyIssueRequest};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

const DESK_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS guests (
  id TEXT PRIMARY KEY, full_name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '', address TEXT NOT NULL DEFAULT '',
  id_type TEXT NOT NULL DEFAULT '', id_number TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '', vip INTEGER NOT NULL DEFAULT 0, preferences TEXT NOT NULL DEFAULT '',
  created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS bookings (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, guest_id TEXT NOT NULL REFERENCES guests(id),
  source TEXT NOT NULL DEFAULT 'walk_in', status TEXT NOT NULL DEFAULT 'reserved',
  check_in TEXT NOT NULL, check_out TEXT NOT NULL, nights INTEGER NOT NULL,
  adults INTEGER NOT NULL DEFAULT 1,
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0, vat_exempt INTEGER NOT NULL DEFAULT 0, organisation_id TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '', created_at TEXT,
  updated_at TEXT, deleted_at TEXT, rev INTEGER NOT NULL DEFAULT 1, origin_node TEXT
);
CREATE TABLE IF NOT EXISTS booking_rooms (
  id TEXT PRIMARY KEY, booking_id TEXT NOT NULL REFERENCES bookings(id),
  room_id TEXT NOT NULL REFERENCES rooms(id), rate_kobo INTEGER NOT NULL DEFAULT 0,
  discount_per_night_kobo INTEGER NOT NULL DEFAULT 0,
  __SYNC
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

pub type CmdResult<T> = Result<T, String>;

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


// ---- Server-side roles and audit --------------------------------------------
// Every state-changing command carries the signed-in user from the UI, and the
// server checks the role itself: a button the frontend hides is not a
// permission. Developer always passes; the Administrator stands above the
// manager and everybody (Benedict, Dec 16 2026); the desk roles cover
// front-desk work, the accountant's included.
const DESK_ROLES: [&str; 4] = ["Administrator", "Manager", "Accountant", "Reception"];
// The Housekeeping role's only write rights (correction list #4 item 1):
// the housekeeping task status and the room status marks. Everything else it
// can see stays view-only, and every other write command refuses it because
// its role list never names Housekeeping.
const HOUSEKEEPING_STATE_ROLES: [&str; 5] = ["Administrator", "Manager", "Accountant", "Reception", "Housekeeping"];
// Forfeiting a deposit is a management decision: the desk decides, the
// receptionist never keeps a guest's money on their own word.
const FORFEIT_ROLES: [&str; 2] = ["Administrator", "Manager"];
/// Who may hold the hotel's information (letterhead, bank details): the
/// Administrator and the Manager; rooms and rates stay the Administrator's.
const ADMIN_ROLES: [&str; 2] = ["Administrator", "Manager"];

fn naira_str(kobo: i64) -> String {
    let sign = if kobo < 0 { "-" } else { "" };
    let k = kobo.abs();
    format!("{}\u{20a6}{}.{:02}", sign, k / 100, k % 100)
}

/// Find an existing guest by phone number or ID number so the same person is
/// never entered twice. Blank values never match.
fn match_guest(tx: &rusqlite::Transaction, phone: &str, id_number: &str) -> Result<Option<String>, String> {
    let phone = phone.trim();
    let id_number = id_number.trim();
    if phone.is_empty() && id_number.is_empty() {
        return Ok(None);
    }
    tx.query_row(
        "SELECT id FROM guests WHERE deleted_at IS NULL
           AND ((?1 <> '' AND phone = ?1) OR (?2 <> '' AND id_number = ?2))
         ORDER BY created_at LIMIT 1",
        params![phone, id_number],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// The three check-in guards: the arrival day has come, every room on the
/// stay is in service (clean), and the previous guest has checked out. Shared
/// by the desk's check-in button and the walk-in path that checks in on save.
fn checkin_guards(tx: &rusqlite::Transaction, booking_id: &str, today: &str) -> Result<(), String> {
    let check_in_date: String = tx
        .query_row("SELECT check_in FROM bookings WHERE id = ?1 AND deleted_at IS NULL", params![booking_id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if check_in_date.as_str() > today {
        return Err(format!("This reservation starts on {}; check-in opens on the arrival day", check_in_date));
    }
    let room_rows: Vec<(String, String)> = {
        let mut stmt = tx
            .prepare("SELECT br.room_id, r.number FROM booking_rooms br JOIN rooms r ON r.id = br.room_id WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id")
            .map_err(|e| e.to_string())?;
        let rows: Vec<(String, String)> = stmt
            .query_map(params![booking_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect();
        rows
    };
    for (room_id, number) in &room_rows {
        let state: String = tx
            .query_row("SELECT state FROM rooms WHERE id = ?1", params![room_id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if state == "out_of_order" {
            return Err(format!("Room {} is marked Out of order; it cannot take a guest until it is back in service", number));
        }
        if state == "dirty" {
            return Err(format!("Room {} is marked Dirty (needs cleaning); housekeeping must clear it before check-in", number));
        }
        let other: Option<String> = tx
            .query_row(
                "SELECT b.code FROM booking_nights n JOIN bookings b ON b.id = n.booking_id
                 WHERE n.room_id = ?1 AND n.deleted_at IS NULL AND b.id != ?2 AND b.deleted_at IS NULL
                   AND b.status IN ('reserved','checked_in') AND n.date = ?3 LIMIT 1",
                params![room_id, booking_id, today],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(other) = other {
            return Err(format!("Room {} still holds stay {}, which has not checked out", number, other));
        }
    }
    Ok(())
}

/// The single check-out path, used by the desk button and by the 12:00
/// auto-close. Checking out releases every night the guest has not used: the
/// check-out date moves to today, the nights are recomputed and the bill is
/// rebuilt from the nights actually stayed. Returns the released-night count.
pub fn checkout_in_tx(
    tx: &rusqlite::Transaction,
    id: &str,
    actor: &str,
    today: &str,
    reason: &str,
) -> Result<i64, String> {
    let (check_in, old_check_out, old_nights, _code): (String, String, i64, String) = tx
        .query_row(
            "SELECT check_in, check_out, nights, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    let now = now_utc();
    let (new_check_out, released) = if old_check_out.as_str() > today {
        // Early check-out: the unused nights leave the live calendar, so the
        // room's future dates open up for new bookings at once.
        let n = tx
            .execute(
                "UPDATE booking_nights SET deleted_at = ?2, updated_at = ?2, rev = rev + 1
                 WHERE booking_id = ?1 AND deleted_at IS NULL AND date >= ?3",
                params![id, now, today],
            )
            .map_err(|e| e.to_string())?;
        (today.to_string(), n)
    } else {
        (old_check_out.clone(), 0)
    };
    // Date discipline (Benedict, Dec 19 2026): with the check-in locked to
    // today, a guest who arrives and leaves the same day is a day-use stay:
    // it checks out with zero nights instead of being refused.
    let nights = if new_check_out == check_in {
        0
    } else {
        nights_between(&check_in, &new_check_out)?
    };
    tx.execute(
        "UPDATE bookings SET status='checked_out', check_out = ?2, nights = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
        params![id, new_check_out, nights, now],
    )
    .map_err(|e| e.to_string())?;
    status_history_add(tx, id, "checked_out", actor)?;
    tx.execute(
        "UPDATE rooms SET state='dirty', updated_at=?2, rev=rev+1 WHERE id IN (SELECT room_id FROM booking_rooms WHERE booking_id=?1 AND deleted_at IS NULL) AND state != 'out_of_order'",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE keycards SET status='inactive', deactivated_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND status='active' AND deleted_at IS NULL",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    // Every room the guest slept in comes back dirty and opens a clean task,
    // so housekeeping always has the day's work without anyone remembering.
    {
        let mut stmt = tx
            .prepare("SELECT room_id FROM booking_rooms WHERE booking_id = ?1 AND deleted_at IS NULL")
            .map_err(|e| e.to_string())?;
        let room_ids = stmt
            .query_map(params![id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<String>, _>>()
            .map_err(|e| e.to_string())?;
        for room_id in room_ids {
            let tid = uuid_v7();
            let note = if reason.is_empty() { "Auto-opened at check-out".to_string() } else { format!("Auto-opened at {} check-out", reason) };
            tx.execute(
                "INSERT INTO housekeeping_tasks (id, room_id, task, status, notes, created_at, updated_at, origin_node)
                 VALUES (?1, ?2, 'clean', 'pending', ?3, ?4, ?4, ?5)",
                params![tid, room_id, note, now, node_id(tx)],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    audit(
        tx,
        actor,
        "booking.check_out",
        "booking",
        id,
        reason,
        Some(&json!({ "checkOut": old_check_out, "nights": old_nights })),
        Some(&json!({ "checkOut": new_check_out, "nights": nights, "releasedNights": released })),
    )?;
    Ok(released as i64)
}

// ---- Guests -----------------------------------------------------------------


pub fn guests_list_impl(conn: &Connection, query: String) -> CmdResult<Value> {
    let like = format!("%{}%", query.trim());
    let mut stmt = conn
        .prepare(
            "SELECT id, full_name, phone, email, address, id_type, id_number, notes, gender, state, country FROM guests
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
                "idNumber": r.get::<_, String>(6)?, "notes": r.get::<_, String>(7)?,
                "gender": r.get::<_, String>(8)?, "state": r.get::<_, String>(9)?,
                "country": r.get::<_, String>(10)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

pub fn guest_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let name = payload["fullName"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() { return Err("Guest name is required".into()); }
    let phone = payload["phone"].as_str().unwrap_or("").trim().to_string();
    let id_number = payload["idNumber"].as_str().unwrap_or("").trim().to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // One person, one record: a returning guest matches on phone number or ID
    // number, and the desk tops their record up instead of duplicating it.
    let matched = match_guest(&tx, &phone, &id_number)?;
    let was_matched = matched.is_some();
    let id = match matched {
        Some(gid) => {
            tx.execute(
                "UPDATE guests SET
                   full_name = CASE WHEN full_name = '' THEN ?1 ELSE full_name END,
                   email = CASE WHEN email = '' AND ?2 <> '' THEN ?2 ELSE email END,
                   address = CASE WHEN address = '' AND ?3 <> '' THEN ?3 ELSE address END,
                   id_type = CASE WHEN id_type = '' AND ?4 <> '' THEN ?4 ELSE id_type END,
                   id_number = CASE WHEN id_number = '' AND ?5 <> '' THEN ?5 ELSE id_number END,
                   gender = CASE WHEN gender = '' AND ?6 <> '' THEN ?6 ELSE gender END,
                   state = CASE WHEN state = '' AND ?7 <> '' THEN ?7 ELSE state END,
                   country = CASE WHEN country = '' AND ?8 <> '' THEN ?8 ELSE country END,
                   date_of_birth = CASE WHEN date_of_birth = '' AND ?9 <> '' THEN ?9 ELSE date_of_birth END,
                   id_expiry = CASE WHEN id_expiry = '' AND ?10 <> '' THEN ?10 ELSE id_expiry END,
                   updated_at = ?11, rev = rev + 1
                 WHERE id = ?12",
                params![name, payload["email"].as_str().unwrap_or(""), payload["address"].as_str().unwrap_or(""),
                        payload["idType"].as_str().unwrap_or(""), id_number, payload["gender"].as_str().unwrap_or(""),
                        payload["state"].as_str().unwrap_or(""), payload["country"].as_str().unwrap_or(""),
                        payload["dateOfBirth"].as_str().unwrap_or(""), payload["idExpiry"].as_str().unwrap_or(""),
                        now_utc(), gid],
            )
            .map_err(|e| e.to_string())?;
            if !phone.is_empty() {
                tx.execute("UPDATE guests SET phone = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1 AND phone = ''",
                    params![gid, phone, now_utc()]).map_err(|e| e.to_string())?;
            }
            gid
        }
        None => {
            let nid = uuid_v7();
            tx.execute(
                "INSERT INTO guests (id, full_name, phone, email, address, id_type, id_number, notes, gender, state, country, date_of_birth, id_expiry, created_at, updated_at, origin_node)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14,?15)",
                params![nid, name, phone, payload["email"].as_str().unwrap_or(""),
                        payload["address"].as_str().unwrap_or(""), payload["idType"].as_str().unwrap_or(""),
                        id_number, payload["notes"].as_str().unwrap_or(""), payload["gender"].as_str().unwrap_or(""),
                        payload["state"].as_str().unwrap_or(""), payload["country"].as_str().unwrap_or(""),
                        payload["dateOfBirth"].as_str().unwrap_or(""), payload["idExpiry"].as_str().unwrap_or(""),
                        now_utc(), node_id(&tx)],
            )
            .map_err(|e| e.to_string())?;
            nid
        }
    };
    audit(
        &tx,
        &actor,
        if was_matched { "guest.update" } else { "guest.create" },
        "guest",
        &id,
        if was_matched { "matched by phone or ID" } else { "" },
        None,
        Some(&payload),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "matched": was_matched }))
}
// ---- Booking helpers --------------------------------------------------------

pub fn booking_row(conn: &rusqlite::Connection, id: &str) -> Result<Value, String> {
    conn.query_row(
        "SELECT b.id, b.code, b.status, b.source, b.check_in, b.check_out, b.nights, b.discount_per_night_kobo, b.notes, b.created_by, b.created_at, b.guest_id,
                g.full_name, g.phone, g.email, g.address, g.id_type, g.id_number, g.gender, g.state, g.country, b.adults, b.organisation_id, o.name, b.vat_exempt
         FROM bookings b LEFT JOIN guests g ON g.id = b.guest_id
                LEFT JOIN orgs o ON o.id = b.organisation_id
         WHERE (b.id = ?1 OR b.code = ?1) AND b.deleted_at IS NULL",
        params![id],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "checkIn": r.get::<_, String>(4)?, "checkOut": r.get::<_, String>(5)?,
                "nights": r.get::<_, Option<i64>>(6)?.unwrap_or(1), "discountPerNight": r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                "notes": r.get::<_, Option<String>>(8)?.unwrap_or_default(), "createdBy": r.get::<_, Option<String>>(9)?.unwrap_or_default(),
                "createdAt": r.get::<_, Option<String>>(10)?.unwrap_or_default(), "guestId": r.get::<_, Option<String>>(11)?.unwrap_or_default(),
                "guestName": r.get::<_, Option<String>>(12)?.unwrap_or_default(), "guestPhone": r.get::<_, Option<String>>(13)?.unwrap_or_default(),
                "guestEmail": r.get::<_, Option<String>>(14)?.unwrap_or_default(),
                "guestAddress": r.get::<_, Option<String>>(15)?.unwrap_or_default(),
                "guestIdType": r.get::<_, Option<String>>(16)?.unwrap_or_default(), "guestIdNumber": r.get::<_, Option<String>>(17)?.unwrap_or_default(),
                "guestGender": r.get::<_, Option<String>>(18)?.unwrap_or_default(), "guestState": r.get::<_, Option<String>>(19)?.unwrap_or_default(),
                "guestCountry": r.get::<_, Option<String>>(20)?.unwrap_or_default(),
                "adults": r.get::<_, Option<i64>>(21)?.unwrap_or(1),
                "organisationId": r.get::<_, Option<String>>(22)?.unwrap_or_default(),
                "organisationName": r.get::<_, Option<String>>(23)?.unwrap_or_default(),
                "vatExempt": r.get::<_, i64>(24)? != 0
            }))
        },
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "Booking not found".to_string(),
        other => other.to_string(),
    })
}

fn bill_for(conn: &rusqlite::Connection, id: &str, nights: i64) -> Result<Value, String> {
    let (vat_exempt, booking_discount): (i64, i64) = conn
        .query_row(
            "SELECT vat_exempt, discount_per_night_kobo FROM bookings WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));
    let mut stmt = conn
        .prepare(
            "SELECT br.id, r.number, t.name, br.rate_kobo, br.discount_per_night_kobo FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id JOIN room_types t ON t.id = r.type_id
             WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    let mut trc: i64 = 0;
    let mut exempt_part: i64 = 0;
    for row in rows {
        let (line_id, number, tname, rate, line_discount) = row.map_err(|e| e.to_string())?;
        let line_total = nights.max(0) * billing::room_night_charge_kobo(rate, line_discount, vat_exempt != 0);
        trc += line_total;
        if vat_exempt != 0 {
            exempt_part += line_total;
        }
        let per_night_gross = line_total / nights.max(1);
        lines.push(json!({
            "id": line_id, "room": number, "type": tname, "nights": nights,
            "discountPerNight": line_discount,
            "perNightGross": per_night_gross, "lineTotal": line_total
        }));
    }
    // VAT is computed ONCE on the folio total, never per night or per line.
    // VAT-exempt nights carry no VAT inside, so only the non-exempt part of
    // the total feeds the extraction; the exempt part is already net.
    let taxable = billing::taxable_total_kobo(trc - exempt_part, 0, 0, 0);
    let (vat, _) = billing::vat_extract_kobo(taxable.max(0));
    Ok(json!({ "trc": trc, "vat": vat, "net": trc - vat, "lines": lines, "discountPerNight": booking_discount, "vatExempt": vat_exempt != 0 }))
}

// The stay's payment history, oldest first. Deposits and payouts as recorded,
// append-only; the prints and the booking card both read from this one view.
fn payments_for(conn: &rusqlite::Connection, booking_id: &str) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.category, p.method, p.amount_kobo, p.details, p.paid_at, p.recorded_by
             FROM payments p WHERE p.booking_id = ?1 ORDER BY p.paid_at, p.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "category": r.get::<_, String>(1)?,
                "method": r.get::<_, String>(2)?, "amountKobo": r.get::<_, i64>(3)?,
                "details": r.get::<_, String>(4)?, "paidAt": r.get::<_, String>(5)?,
                "recordedBy": r.get::<_, String>(6)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

/// The stay's other-charge lines: restaurant, bar, laundry, telephone,
/// misc. Everything the guest incurs outside the room rate, posted by the
/// desk (and later by the POS and laundry modules). Oldest first; the folio,
/// invoice, receipt and the booking card all read this one view.
fn charges_for(conn: &rusqlite::Connection, booking_id: &str) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.category, c.description, c.amount_kobo, c.recorded_by, c.created_at
             FROM charges c WHERE c.booking_id = ?1 AND c.deleted_at IS NULL ORDER BY c.created_at, c.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "category": r.get::<_, String>(1)?,
                "description": r.get::<_, String>(2)?, "amountKobo": r.get::<_, i64>(3)?,
                "recordedBy": r.get::<_, String>(4)?, "createdAt": r.get::<_, String>(5)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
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
            "SELECT br.id, br.room_id, r.number, t.name, br.rate_kobo FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id JOIN room_types t ON t.id = r.type_id
             WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "bookingRoomId": r.get::<_, String>(0)?, "roomId": r.get::<_, String>(1)?, "room": r.get::<_, String>(2)?,
                "type": r.get::<_, String>(3)?, "rate": r.get::<_, i64>(4)?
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
    }
    Ok(())
}

// ---- Bookings ---------------------------------------------------------------


/// Correction list #5 item 3 (Benedict, Dec 17 2026 ~11:47 AM WAT): every
/// status a reservation passes through is recorded on the reservation itself.
/// Booked, checked in, cancelled, no-show and checked out each land as one
/// row, so the booking record can replay the stay without touching the bill.
fn status_history_add(
    tx: &rusqlite::Transaction,
    booking_id: &str,
    status: &str,
    actor: &str,
) -> Result<(), String> {
    tx.execute(
        "INSERT INTO booking_status_history (id, booking_id, status, recorded_by, created_at, updated_at, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)",
        params![uuid_v7(), booking_id, status, actor, now_utc(), node_id(tx)],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}


pub fn booking_create_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    // Correction Dec 17 (item 7): the license gates bookings too. No
    // active subscription, no new booking or reservation, however it is
    // raised: the rack's quick book and every New booking button land
    // here. Benedict, Dec 19 2026 (~4 AM WAT): the gate is the
    // accommodation module specifically — one accommodation license
    // covers both bookings and reservations; an unrelated module's
    // license no longer opens the front desk.
    // The Developer passes every license gate on purpose (Benedict, Dec 19
    // 2026): he has to be able to walk a fresh install before any license
    // is accepted. The Administrator stays gated.
    let developer = staff_role(&conn, &actor).unwrap_or_default() == "Developer";
    if !developer && !crate::db::license_covers_module(&conn, "accommodation") {
        return Err("The accommodation license is not active. Renew it to add bookings.".into());
    }
    let today = crate::db::lagos_today();
    let check_in = payload["checkIn"].as_str().unwrap_or("").to_string();
    let check_out = payload["checkOut"].as_str().unwrap_or("").to_string();
    let nights = nights_between(&check_in, &check_out)?;
    let source = payload["source"].as_str().unwrap_or("walk_in");
    let mut discount_kobo = payload["discountPerNight"].as_i64().unwrap_or(0);
    let check_in_now = payload["checkInNow"].as_bool().unwrap_or(false);

    // Date discipline (Benedict, Dec 19 2026): a check-in is dated today,
    // strictly, and a reservation sits strictly ahead of today. The desk
    // cannot backdate an arrival, and a guest arriving today is checked in,
    // not reserved.
    if check_in_now {
        if check_in != today {
            return Err(format!(
                "A check-in must be dated today ({}); pick today's date or make it a reservation",
                today
            ));
        }
    } else if check_in <= today {
        return Err(
            "A reservation must start on a date ahead of today; use Check-in for a guest arriving today".into(),
        );
    }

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
        let gphone = g["phone"].as_str().unwrap_or("").to_string();
        let gidnum = g["idNumber"].as_str().unwrap_or("").to_string();
        // One person, one record: a returning guest matches on phone or ID.
        if let Some(existing) = match_guest(&tx, &gphone, &gidnum)? {
            tx.execute(
                "UPDATE guests SET
                   full_name = CASE WHEN full_name = '' THEN ?1 ELSE full_name END,
                   email = CASE WHEN email = '' AND ?2 <> '' THEN ?2 ELSE email END,
                   address = CASE WHEN address = '' AND ?3 <> '' THEN ?3 ELSE address END,
                   id_type = CASE WHEN id_type = '' AND ?4 <> '' THEN ?4 ELSE id_type END,
                   id_number = CASE WHEN id_number = '' AND ?5 <> '' THEN ?5 ELSE id_number END,
                   gender = CASE WHEN gender = '' AND ?6 <> '' THEN ?6 ELSE gender END,
                   state = CASE WHEN state = '' AND ?7 <> '' THEN ?7 ELSE state END,
                   country = CASE WHEN country = '' AND ?8 <> '' THEN ?8 ELSE country END,
                   updated_at = ?9, rev = rev + 1
                 WHERE id = ?10",
                params![name, g["email"].as_str().unwrap_or(""), g["address"].as_str().unwrap_or(""),
                        g["idType"].as_str().unwrap_or(""), gidnum, g["gender"].as_str().unwrap_or(""),
                        g["state"].as_str().unwrap_or(""), g["country"].as_str().unwrap_or(""),
                        now_utc(), existing],
            )
            .map_err(|e| e.to_string())?;
            if !gphone.is_empty() {
                tx.execute("UPDATE guests SET phone = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1 AND phone = ''",
                    params![existing, gphone, now_utc()]).map_err(|e| e.to_string())?;
            }
            existing
        } else {
            let gid = uuid_v7();
            tx.execute(
                "INSERT INTO guests (id, full_name, phone, email, address, id_type, id_number, notes, gender, state, country, created_at, updated_at, origin_node)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?12,?13)",
                params![gid, name, gphone, g["email"].as_str().unwrap_or(""),
                        g["address"].as_str().unwrap_or(""), g["idType"].as_str().unwrap_or(""),
                        gidnum, g["notes"].as_str().unwrap_or(""), g["gender"].as_str().unwrap_or(""),
                        g["state"].as_str().unwrap_or(""), g["country"].as_str().unwrap_or(""),
                        now_utc(), node],
            )
            .map_err(|e| e.to_string())?;
            gid
        }
    };
    let organisation_id = payload["organisationId"].as_str().unwrap_or("").to_string();
    // The rate is the server's room-type rate, snapshotted onto the booking:
    // the desk cannot price a stay by editing the client, and a later rate
    // change never rewrites an existing booking's bill.
    let mut room_rows: Vec<(String, String, i64)> = Vec::new(); // (id, number, rate)
    for r in rooms {
        let room_id = r["roomId"].as_str().ok_or("A selected room is missing")?.to_string();
        let (number, rate_kobo): (String, i64) = tx
            .query_row(
                "SELECT ro.number, t.rate_kobo FROM rooms ro JOIN room_types t ON t.id = ro.type_id WHERE ro.id = ?1",
                params![room_id],
                |x| Ok((x.get::<_, String>(0)?, x.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or("A selected room no longer exists")?;
        room_rows.push((room_id, number, rate_kobo));
    }
    // Per-room discounts (Benedict, Dec 19 2026): each room line carries its
    // own discount per night. A corporate rate still prices the whole booking
    // the way the folio always did; manual per-room discounts are honoured
    // only when no corporate rate covers the stay.
    let mut line_discounts: Vec<i64> = rooms
        .iter()
        .map(|r| r["discountKobo"].as_i64().unwrap_or(0))
        .collect();

    // A corporate account on the booking applies its discount rate to the
    // average nightly rate across the booking's rooms, floored to the kobo;
    // the existing per-night discount then prices every room line the way
    // the folio already does. No organisation picked, no discount.
    if !organisation_id.is_empty() {
        let (_org_name, discount_bps): (String, i64) = tx
            .query_row(
                "SELECT name, discount_bps FROM orgs WHERE id = ?1 AND deleted_at IS NULL",
                params![organisation_id],
                |x| Ok((x.get::<_, String>(0)?, x.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .ok_or("The selected organisation no longer exists")?;
        if discount_bps > 0 {
            let avg_rate = room_rows.iter().map(|x| x.2).sum::<i64>() / room_rows.len().max(1) as i64;
            discount_kobo = avg_rate * discount_bps / 10000;
        }
    }
    if discount_kobo < 0 {
        return Err("Discount per night cannot be negative".into());
    }
    let min_rate = room_rows.iter().map(|x| x.2).min().unwrap_or(0);
    if discount_kobo >= min_rate {
        return Err(format!(
            "Discount per night {} cannot be equal to or above the room rate {} per night",
            naira_str(discount_kobo),
            naira_str(min_rate)
        ));
    }
    if discount_kobo > 0 {
        // A booking-level discount (corporate or the legacy single field)
        // prices every line, exactly as the folio always did.
        line_discounts = room_rows.iter().map(|_| discount_kobo).collect();
    } else {
        // Manual per-room discounts: each must sit below its own room's rate.
        for ((_room_id, room_number, rate_kobo), line_discount) in room_rows.iter().zip(line_discounts.iter()) {
            if *line_discount < 0 {
                return Err("A room discount cannot be negative".into());
            }
            if *line_discount >= *rate_kobo {
                return Err(format!(
                    "Room {}'s discount {} cannot be equal to or above its rate {} per night",
                    room_number,
                    naira_str(*line_discount),
                    naira_str(*rate_kobo)
                ));
            }
        }
    }
    let bid = uuid_v7();
    let now = now_utc();
    let adults = payload["adults"].as_i64().unwrap_or(1).max(1);
    let vat_exempt: i64 = if payload["vatExempt"].as_bool().unwrap_or(false) { 1 } else { 0 };
    tx.execute(
        "INSERT INTO bookings (id, code, guest_id, source, status, check_in, check_out, nights, adults, discount_per_night_kobo, organisation_id, notes, created_by, created_at, updated_at, origin_node, vat_exempt)
         VALUES (?1, '', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?14, ?15)",
        params![bid, guest_id, source, if check_in_now { "checked_in" } else { "reserved" },
                check_in, check_out, nights, adults, discount_kobo, organisation_id,
                payload["notes"].as_str().unwrap_or(""), &actor,
                now, node, vat_exempt],
    )
    .map_err(|e| e.to_string())?;

    // A walk-in that checks in on save passes the same three guards as the
    // desk's check-in button: arrival day, clean rooms, previous guest gone.
    if check_in_now {
        checkin_guards(&tx, &bid, &today)?;
    }
    for (idx, (room_id, room_number, rate_kobo)) in room_rows.iter().enumerate() {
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
            "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo, discount_per_night_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![brid, bid, room_id, rate_kobo, line_discounts[idx], now, node],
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
    }

    if check_in_now {
        // Smart-key hotels: the keys ARE the check-in. A failed issue rolls
        // the whole booking back, so no guest is marked in-house without a
        // working key. Manual-key hotels skip this entirely.
        if profile_smart_cards(&tx) {
            issue_cards(&tx, &bid)?;
        }
    }
    // Booking codes carry the terminal that issued them, so two front-desk
    // terminals on one LAN server can never mint the same code.
    let seq: i64 = tx.query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get::<_, i64>(0)).unwrap_or(1);
    let code = format!("MS-{}-{:05}", terminal_code(&tx), seq + 10000);
    tx.execute("UPDATE bookings SET code = ?1, updated_at = ?3, rev = rev + 1 WHERE id = ?2", params![code, bid, now_utc()]).map_err(|e| e.to_string())?;
    // The history opens with the birth status; a walk-in that checks in on
    // save records its check-in as its first entry.
    status_history_add(&tx, &bid, if check_in_now { "checked_in" } else { "reserved" }, &actor)?;
    let room_numbers: Vec<String> = room_rows.iter().map(|x| x.1.clone()).collect();
    audit(
        &tx,
        &actor,
        "booking.create",
        "booking",
        &bid,
        "",
        None,
        Some(&json!({ "code": code, "source": source, "checkIn": check_in, "checkOut": check_out,
                      "rooms": room_numbers, "discountPerNight": discount_kobo, "lineDiscountsKobo": line_discounts,
                      "status": if check_in_now { "checked_in" } else { "reserved" } })),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": bid, "code": code }))
}


pub fn bookings_list_impl(conn: &Connection, status: String, from_date: String) -> CmdResult<Value> {
    // Benedict's rule for the bookings screen: strictly current-date activity
    // only, in-house stays, arrivals today and departures today; history
    // lives in the guest chart. A caller that passes a from_date still gets
    // the wide window that date opens.
    let today = crate::db::lagos_today();
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, b.status, b.source, b.check_in, b.check_out, b.nights, b.discount_per_night_kobo,
                    g.full_name, (SELECT COUNT(*) FROM booking_rooms br WHERE br.booking_id = b.id AND br.deleted_at IS NULL) AS room_count, b.vat_exempt
             FROM bookings b JOIN guests g ON g.id = b.guest_id
             WHERE b.deleted_at IS NULL AND (?1 = '' OR b.status = ?1)
               AND (b.status = 'checked_in' OR b.check_in = ?3 OR b.check_out = ?3 OR ?2 != '')
               AND (?2 = '' OR b.check_out >= ?2)
             ORDER BY b.check_in, b.created_at DESC LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![status, from_date, today], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?,
                "checkIn": r.get::<_, String>(4)?, "checkOut": r.get::<_, String>(5)?,
                "nights": r.get::<_, i64>(6)?, "discountPerNight": r.get::<_, i64>(7)?,
                "guestName": r.get::<_, String>(8)?, "roomCount": r.get::<_, i64>(9)?,
                "vatExempt": r.get::<_, i64>(10)? != 0
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

pub fn booking_get_impl(conn: &Connection, id: String) -> CmdResult<Value> {
    let mut b = booking_row(&conn, &id)?;
    let rooms = rooms_of(&conn, &id)?;
    let bill = bill_for(&conn, &id, b["nights"].as_i64().unwrap_or(1))?;
    let cards = cards_for(&conn, &id)?;
    let pays = payments_for(&conn, &id)?;
    let charges = charges_for(&conn, &id)?;
    // Total bills = room charges (TRC) plus every other division the guest
    // was billed for: restaurant, bar, laundry, misc. VAT stays on the room
    // division until owner question 8.3(1) settles the rest.
    let mut bill = bill;
    let trc = bill["trc"].as_i64().unwrap_or(0);
    let other_total: i64 = charges
        .as_array()
        .map(|a| a.iter().filter_map(|c| c["amountKobo"].as_i64()).sum())
        .unwrap_or(0);
    bill["otherTotal"] = json!(other_total);
    bill["totalBills"] = json!(trc + other_total);
    b["rooms"] = rooms;
    b["bill"] = bill;
    b["keycards"] = cards;
    b["payments"] = pays;
    b["charges"] = charges;
    b["companions"] = companions_for(&conn, &id)?;
    // Correction list #5 item 3: the reservation's status history, newest
    // first, so the booking record replays the stay.
    let mut stmt = conn
        .prepare("SELECT status, recorded_by, created_at FROM booking_status_history WHERE booking_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 100")
        .map_err(|e| e.to_string())?;
    let history: Vec<Value> = stmt
        .query_map(params![id], |r| {
            Ok(json!({ "status": r.get::<_, String>(0)?, "recordedBy": r.get::<_, String>(1)?, "createdAt": r.get::<_, String>(2)? }))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<Value>, _>>()
        .map_err(|e| e.to_string())?;
    b["history"] = Value::Array(history);
    Ok(b)
}

pub fn booking_cancel_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let (status, code): (String, String) = conn
        .query_row(
            "SELECT status, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status == "checked_in" { return Err("This guest is already checked in; use Check out instead".into()); }
    if status == "checked_out" { return Err("A completed stay cannot be cancelled".into()); }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute("UPDATE bookings SET status='cancelled', updated_at=?2, rev=rev+1 WHERE id=?1", params![id, now])
        .map_err(|e| e.to_string())?;
    status_history_add(&tx, &id, "cancelled", &actor)?;
    tx.execute("UPDATE booking_rooms SET deleted_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND deleted_at IS NULL", params![id, now])
        .map_err(|e| e.to_string())?;
    // Nights tombstone out of the live index, freeing the rooms' calendar.
    tx.execute("UPDATE booking_nights SET deleted_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND deleted_at IS NULL", params![id, now])
        .map_err(|e| e.to_string())?;
    // Room state is derived from the booking calendar; cancelling frees the
    // nights themselves, which is what reopens the dates.
    audit(&tx, &actor, "booking.cancel", "booking", &id, &code,
        Some(&json!({ "status": status })), Some(&json!({ "status": "cancelled" })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// Correction list #5 item 3: a reserved guest who did not turn up is marked
/// a no-show. The stay's nights leave the live calendar exactly like a
/// cancellation, which frees the rooms, and the reservation history records
/// it like every other status change. Only a reserved booking whose arrival
/// date has arrived can be marked: the guest may yet show up before then.
pub fn booking_no_show_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let (status, check_in, code): (String, String, String) = conn
        .query_row(
            "SELECT status, check_in, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" {
        return Err("Only a reserved booking can be marked as a no-show".into());
    }
    let today = crate::db::lagos_today();
    if today < check_in {
        return Err("The stay has not started yet; mark a no-show on or after the arrival date".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute("UPDATE bookings SET status='no_show', updated_at=?2, rev=rev+1 WHERE id=?1", params![id, now])
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE booking_rooms SET deleted_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND deleted_at IS NULL", params![id, now])
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE booking_nights SET deleted_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND deleted_at IS NULL", params![id, now])
        .map_err(|e| e.to_string())?;
    status_history_add(&tx, &id, "no_show", &actor)?;
    audit(
        &tx, &actor, "booking.no_show", "booking", &id, &code,
        Some(&json!({ "status": status })), Some(&json!({ "status": "no_show" })),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


pub fn booking_check_in_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let (status, check_in, check_out): (String, String, String) = conn
        .query_row(
            "SELECT status, check_in, check_out FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" { return Err("Only a reserved booking can be checked in".into()); }
    let today = crate::db::lagos_today();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let code: String = tx
        .query_row("SELECT code FROM bookings WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    // Date discipline (Benedict, Dec 19 2026): a check-in is dated today,
    // strictly. A guest who shows up after the reserved arrival is checked
    // in as of today: the stay's nights start from today, the nights that
    // were reserved before today leave the calendar, and the audit trail
    // records the arrival that was replaced.
    let mut arrival_moved: Option<String> = None;
    if check_in < today {
        tx.execute(
            "UPDATE booking_nights SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE booking_id = ?1 AND date < ?3 AND deleted_at IS NULL",
            params![id, now, today],
        )
        .map_err(|e| e.to_string())?;
        let nights = if check_out > today {
            nights_between(&today, &check_out)?
        } else {
            0
        };
        tx.execute(
            "UPDATE bookings SET check_in = ?2, nights = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
            params![id, today, nights, now],
        )
        .map_err(|e| e.to_string())?;
        arrival_moved = Some(check_in.clone());
    }
    // The three guards: arrival day, clean rooms, previous guest gone.
    checkin_guards(&tx, &id, &today)?;
    tx.execute("UPDATE bookings SET status='checked_in', updated_at=?2, rev=rev+1 WHERE id=?1", params![id, now])
        .map_err(|e| e.to_string())?;
    status_history_add(&tx, &id, "checked_in", &actor)?;
    // Room state is derived from the booking calendar; nothing to write here.
    if profile_smart_cards(&tx) {
        issue_cards(&tx, &id)?;
    }
    let after = if let Some(old_arrival) = &arrival_moved {
        json!({ "status": "checked_in", "checkedInOn": today, "arrivalMovedFrom": old_arrival })
    } else {
        json!({ "status": "checked_in", "checkedInOn": today })
    };
    audit(&tx, &actor, "booking.check_in", "booking", &id, &code,
        Some(&json!({ "status": "reserved" })), Some(&after))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}


pub fn booking_check_out_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let status: String = conn
        .query_row("SELECT status FROM bookings WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .map_err(|_| "Booking not found".to_string())?;
    if status != "checked_in" { return Err("Only a checked-in guest can be checked out".into()); }
    let today = crate::db::lagos_today();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let released = checkout_in_tx(&tx, &id, &actor, &today, "")?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "releasedNights": released }))
}


/// The 12:00 auto-close (addendum 4.2): a stay whose check-out date has
/// arrived closes itself once the hotel's checkout time has passed in Lagos
/// time, and a stay left open from an earlier day closes immediately. Each
/// closing releases the nights not used, exactly like a desk check-out, and
/// the rooms come back dirty for housekeeping.

pub fn desk_autoclose_impl(conn: &mut Connection) -> CmdResult<Value> {
    let today = crate::db::lagos_today();
    let lagos_time = chrono::Utc::now()
        .with_timezone(&chrono_tz::Africa::Lagos)
        .format("%H:%M")
        .to_string();
    let checkout_time: String = conn
        .query_row(
            "SELECT checkout_time FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "12:00".to_string());
    let cutoff = checkout_time.chars().take(5).collect::<String>();
    let mut stmt = conn
        .prepare(
            "SELECT id, check_out FROM bookings WHERE deleted_at IS NULL AND status = 'checked_in' AND check_out <= ?1",
        )
        .map_err(|e| e.to_string())?;
    let candidates: Vec<(String, String)> = stmt
        .query_map(params![today], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<(String, String)>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);
    let mut closed: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for (id, check_out) in candidates {
        // Today's stays wait for the hotel's checkout time; earlier dates go now.
        if check_out == today && lagos_time.as_str() < cutoff.as_str() {
            continue;
        }
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        match checkout_in_tx(&tx, &id, "system", &today, "auto-close") {
            Ok(_) => {
                tx.commit().map_err(|e| e.to_string())?;
                closed.push(id);
            }
            Err(_) => {
                failed.push(id);
            }
        }
    }
    Ok(json!({ "ok": true, "closed": closed.len(), "failed": failed.len() }))
}
/// Extend a stay: push the check-out date later and add the new nights to the
/// live calendar. Each added night re-uses the same availability guard as
/// booking_create, so a clash names the exact date instead of corrupting the
/// stay. Active smart keys pick up the later expiry on the record.

pub fn booking_extend_impl(conn: &mut Connection, id: String, new_check_out: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let (status, check_in, old_check_out, code): (String, String, String, String) = conn
        .query_row(
            "SELECT status, check_in, check_out, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status == "checked_out" { return Err("A completed stay cannot be extended".into()); }
    if status == "cancelled" { return Err("A cancelled booking cannot be extended".into()); }
    let old_date = chrono::NaiveDate::parse_from_str(&old_check_out, "%Y-%m-%d")
        .map_err(|_| "The booking's current check-out date is invalid".to_string())?;
    let new_date = chrono::NaiveDate::parse_from_str(&new_check_out, "%Y-%m-%d")
        .map_err(|_| "The new check-out date must be YYYY-MM-DD".to_string())?;
    // The rack edge drag shortens a stay as well as growing it, so the
    // check-out may move either way: the floor is one remaining night, and
    // an in-house guest's check-out never lands in the past.
    let check_in_date = chrono::NaiveDate::parse_from_str(&check_in, "%Y-%m-%d")
        .map_err(|_| "The booking's check-in date is invalid".to_string())?;
    if new_date <= check_in_date {
        return Err("A stay must keep at least one night: pick a check-out after the check-in".into());
    }
    if status == "checked_in" {
        let today = chrono::NaiveDate::parse_from_str(&crate::db::lagos_today(), "%Y-%m-%d")
            .map_err(|_| "Could not read today's date".to_string())?;
        if new_date < today {
            return Err("An in-house stay's check-out cannot be moved into the past".into());
        }
    }
    let nights = nights_between(&check_in, &new_check_out)?;
    let added = (new_date - old_date).num_days();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let room_rows: Vec<(String, String)> = {
        let mut stmt = tx
            .prepare("SELECT br.room_id, r.number FROM booking_rooms br JOIN rooms r ON r.id = br.room_id WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id")
            .map_err(|e| e.to_string())?;
        let rows: Vec<(String, String)> = stmt
            .query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect();
        rows
    };
    if added > 0 {
        for (room_id, number) in &room_rows {
            let state: String = tx
                .query_row("SELECT state FROM rooms WHERE id = ?1", params![room_id], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if state == "out_of_order" {
                return Err(format!("Room {} is out of order and cannot take the extra nights", number));
            }
            for i in 0..added {
                let date = (old_date + chrono::Duration::days(i)).format("%Y-%m-%d").to_string();
                let nid = uuid_v7();
                if tx.execute(
                    "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![nid, id, room_id, date, now, node_id(&tx)],
                )
                .is_err()
                {
                    return Err(format!("Room {} is already booked for {}", number, date));
                }
            }
        }
    }
    if added < 0 {
        tx.execute(
            "UPDATE booking_nights SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE booking_id = ?1 AND date >= ?3 AND deleted_at IS NULL",
            params![id, now, new_check_out],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.execute(
        "UPDATE bookings SET check_out = ?2, nights = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
        params![id, new_check_out, nights, now],
    )
    .map_err(|e| e.to_string())?;
    let checkout_time: String = tx
        .query_row("SELECT checkout_time FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "12:00".to_string());
    tx.execute(
        "UPDATE keycards SET expires_at = ?2, updated_at = ?3, rev = rev + 1 WHERE booking_id = ?1 AND status = 'active' AND deleted_at IS NULL",
        params![id, format!("{} {}", new_check_out, checkout_time), now],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "booking.extend", "booking", &id, &format!("{} extended to {}", code, new_check_out), None, Some(&json!({ "newCheckOut": new_check_out })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "nights": nights }))
}


/// Moving a reservation: the guest shifted their arrival, so the desk drags
/// the stay to its new date on the rack. Only a reservation moves (an
/// in-house stay is extended instead); the whole stay shifts by the same
/// number of nights, every room's calendar is checked for the new span, and
/// the old nights leave the calendar at once. A drag may also land the
/// reservation on another room: the assignment moves and is re-priced at
/// the target room's own rate, and only a single-room booking moves this
/// way from the rack.

pub fn booking_move_impl(conn: &mut Connection, id: String, new_check_in: String, source_room_id: Option<String>, new_room_id: Option<String>, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let (status, check_in, check_out, code): (String, String, String, String) = conn
        .query_row(
            "SELECT status, check_in, check_out, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" {
        return Err("Only a reservation can be moved to a new date; an in-house stay is extended instead".into());
    }
    let old_in = chrono::NaiveDate::parse_from_str(&check_in, "%Y-%m-%d")
        .map_err(|_| "The booking's check-in date is invalid".to_string())?;
    let new_in = chrono::NaiveDate::parse_from_str(&new_check_in, "%Y-%m-%d")
        .map_err(|_| "The new check-in date must be YYYY-MM-DD".to_string())?;
    // Date discipline (Benedict, Dec 19 2026): the rack selection is fine;
    // a drag may pull a reservation onto or past today. The guest card is
    // where backdating is barred.
    let delta = (new_in - old_in).num_days();
    if delta == 0 {
        return Ok(json!({ "ok": true, "moved": false }));
    }
    let old_out = chrono::NaiveDate::parse_from_str(&check_out, "%Y-%m-%d")
        .map_err(|_| "The booking's check-out date is invalid".to_string())?;
    // The new span is the stay's own length from the new check-in: the
    // calendar must hold exactly [new_in, new_out), never the old check-out.
    let new_out = old_out + chrono::Duration::days(delta);
    let new_check_out = new_out.format("%Y-%m-%d").to_string();
    // A drag can land the reservation on another room as well as another
    // date: the old room's assignment leaves, a new one is written at the
    // target room's own rate, and only that room's nights move. Only a
    // single-room booking moves this way from the rack; a multi-room stay
    // is rearranged from the booking card.
    let changing_room = match (source_room_id.as_deref(), new_room_id.as_deref()) {
        (Some(src), Some(dst)) if src != dst => Some((src.to_string(), dst.to_string())),
        _ => None,
    };
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    let room_rows: Vec<(String, String)> = {
        let mut stmt = tx
            .prepare("SELECT br.room_id, r.number FROM booking_rooms br JOIN rooms r ON r.id = br.room_id WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY br.id")
            .map_err(|e| e.to_string())?;
        let rows: Vec<(String, String)> = stmt
            .query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(|x| x.ok())
            .collect();
        rows
    };
    if changing_room.is_some() && room_rows.len() > 1 {
        return Err("This booking holds several rooms; move it from the booking card".into());
    }
    let target_room: Option<(String, String)> = match &changing_room {
        Some((_, dst)) => {
            let row: (String, String) = tx
                .query_row("SELECT state, number FROM rooms WHERE id = ?1", params![dst], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|_| "The target room was not found".to_string())?;
            if row.0 == "out_of_order" {
                return Err(format!("Room {} is out of order and cannot take a guest", row.1));
            }
            Some((dst.clone(), row.1))
        }
        None => None,
    };
    // The stay's own old nights leave the calendar first, so a shift that
    // keeps any of the same nights does not collide with itself. A room
    // change frees only that room's nights; the booking's other rooms keep
    // theirs.
    if let Some((src, _)) = &changing_room {
        tx.execute(
            "UPDATE booking_nights SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE booking_id = ?1 AND room_id = ?3 AND deleted_at IS NULL",
            params![id, now, src],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "UPDATE booking_nights SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE booking_id = ?1 AND deleted_at IS NULL",
            params![id, now],
        )
        .map_err(|e| e.to_string())?;
    }
    let insert_rooms: Vec<(String, String)> = match &target_room {
        Some((dst, number)) => vec![(dst.clone(), number.clone())],
        None => room_rows,
    };
    let mut date = new_in;
    while date < new_out {
        let day = date.format("%Y-%m-%d").to_string();
        for (room_id, number) in &insert_rooms {
            let nid = uuid_v7();
            if tx.execute(
                "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![nid, id, room_id, day, now, node_id(&tx)],
            )
            .is_err()
            {
                return Err(format!("Room {} is already booked for {}", number, day));
            }
        }
        date = date + chrono::Duration::days(1);
    }
    tx.execute(
        "UPDATE bookings SET check_in = ?2, check_out = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
        params![id, new_check_in, new_check_out, now],
    )
    .map_err(|e| e.to_string())?;
    if let Some((src, dst)) = &changing_room {
        tx.execute(
            "UPDATE booking_rooms SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE booking_id = ?1 AND room_id = ?3 AND deleted_at IS NULL",
            params![id, now, src],
        )
        .map_err(|e| e.to_string())?;
        let rate: i64 = tx
            .query_row(
                "SELECT rt.rate_kobo FROM rooms r JOIN room_types rt ON rt.id = r.type_id WHERE r.id = ?1",
                params![dst],
                |r| r.get(0),
            )
            .map_err(|_| "The target room's rate was not found".to_string())?;
        tx.execute(
            "INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![uuid_v7(), id, dst, rate, now, node_id(&tx)],
        )
        .map_err(|e| e.to_string())?;
    }
    let moved_note = match &target_room {
        Some((_, number)) => format!("{} moved to room {} ({} - {})", code, number, new_check_in, new_check_out),
        None => format!("{} moved to {} - {}", code, new_check_in, new_check_out),
    };
    audit(&tx, &actor, "booking.move", "booking", &id, &moved_note, None, Some(&json!({ "newCheckIn": new_check_in, "newCheckOut": new_check_out, "newRoomId": target_room.as_ref().map(|(d, _)| d.clone()) })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "checkIn": new_check_in, "checkOut": new_check_out }))
}


/// Moving a guest to another room. Only a reservation or an in-house stay
/// can change rooms; the target must not be out of order and must be free
/// for every night of the stay; the calendar move, the rate re-snapshot and
/// the audit land in one transaction, so a refused move leaves nothing
/// behind.

pub fn booking_change_room_impl(conn: &mut Connection, id: String, booking_room_id: String, new_room_id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let (status, check_in, check_out, code): (String, String, String, String) = conn
        .query_row(
            "SELECT status, check_in, check_out, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" && status != "checked_in" {
        return Err("Only a reservation or an in-house stay can change rooms".into());
    }
    let (new_number, new_rate): (String, i64) = conn
        .query_row(
            "SELECT r.number, t.rate_kobo FROM rooms r JOIN room_types t ON t.id = r.type_id WHERE r.id = ?1 AND r.deleted_at IS NULL",
            params![new_room_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .map_err(|_| "The new room was not found".to_string())?;
    let new_state: String = conn
        .query_row("SELECT state FROM rooms WHERE id = ?1", params![new_room_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if new_state == "out_of_order" {
        return Err(format!("Room {} is out of order and cannot take a guest", new_number));
    }
    let (old_room_id, old_number, line_discount): (String, String, i64) = conn
        .query_row(
            "SELECT br.room_id, r.number, br.discount_per_night_kobo FROM booking_rooms br JOIN rooms r ON r.id = br.room_id
             WHERE br.id = ?1 AND br.booking_id = ?2 AND br.deleted_at IS NULL",
            params![booking_room_id, id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
        )
        .map_err(|_| "That room assignment was not found on this booking".to_string())?;
    if line_discount >= new_rate {
        return Err(format!(
            "Room {}'s discount {} cannot follow it to room {}: the discount would have to equal or exceed the new room's rate {} per night",
            old_number,
            naira_str(line_discount),
            new_number,
            naira_str(new_rate)
        ));
    }
    if old_room_id == new_room_id {
        return Ok(json!({ "ok": true, "changed": false, "room": new_number }));
    }
    let dup: Option<String> = conn
        .query_row(
            "SELECT id FROM booking_rooms WHERE booking_id = ?1 AND room_id = ?2 AND deleted_at IS NULL",
            params![id, new_room_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if dup.is_some() {
        return Err(format!("Room {} is already on this booking", new_number));
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    // The old room's nights leave the calendar first, then the new room's
    // nights go in: the partial unique index refuses a night another stay
    // already holds, and the error names the room and the exact date.
    tx.execute(
        "UPDATE booking_nights SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE booking_id = ?1 AND room_id = ?3 AND deleted_at IS NULL",
        params![id, now, old_room_id],
    )
    .map_err(|e| e.to_string())?;
    let start = chrono::NaiveDate::parse_from_str(&check_in, "%Y-%m-%d")
        .map_err(|_| "The booking's check-in date is invalid".to_string())?;
    let end = chrono::NaiveDate::parse_from_str(&check_out, "%Y-%m-%d")
        .map_err(|_| "The booking's check-out date is invalid".to_string())?;
    let mut date = start;
    while date < end {
        let day = date.format("%Y-%m-%d").to_string();
        let nid = uuid_v7();
        if tx.execute(
            "INSERT INTO booking_nights (id, booking_id, room_id, date, updated_at, origin_node) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![nid, id, new_room_id, day, now, node_id(&tx)],
        )
        .is_err()
        {
            return Err(format!("Room {} is already booked for {}", new_number, day));
        }
        date = date + chrono::Duration::days(1);
    }
    // The rate is snapshotted from the new room's type, the same rule a new
    // booking follows; the old snapshot leaves with the old room.
    tx.execute(
        "UPDATE booking_rooms SET room_id = ?2, rate_kobo = ?3, discount_per_night_kobo = ?4, updated_at = ?5, rev = rev + 1 WHERE id = ?1",
        params![booking_room_id, new_room_id, new_rate, line_discount, now],
    )
    .map_err(|e| e.to_string())?;
    // An in-house move hands the key over: the old room's cards end, and a
    // smart-card hotel issues the new room's card in the same transaction.
    if status == "checked_in" {
        tx.execute(
            "UPDATE keycards SET status='inactive', deactivated_at=?2, updated_at=?2, rev=rev+1 WHERE booking_id=?1 AND room_id=?3 AND status='active' AND deleted_at IS NULL",
            params![id, now, old_room_id],
        )
        .map_err(|e| e.to_string())?;
        if profile_smart_cards(&tx) {
            issue_cards_for_room(&tx, &id, &new_room_id)?;
        }
    }
    audit(
        &tx, &actor, "booking.room_change", "booking", &id,
        &format!("{}: room {} changed to {}", code, old_number, new_number),
        Some(&json!({ "room": old_number })),
        Some(&json!({ "room": new_number, "rateKobo": new_rate, "discountKobo": line_discount })),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "room": new_number, "rateKobo": new_rate }))
}

/// Per-room discount edit (Benedict, Dec 19 2026): the desk sets or clears
/// one line's discount per night on a live booking. The discount must stay
/// below that room's own snapshotted rate, and the change is audited with
/// the before and after so the folio's history stays readable.
pub fn booking_line_discount_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &DESK_ROLES)?;
    let id = payload["id"].as_str().ok_or("The booking is missing")?.to_string();
    let booking_room_id = payload["bookingRoomId"].as_str().ok_or("The room line is missing")?.to_string();
    let discount = payload["discountKobo"].as_i64().unwrap_or(-1);
    if discount < 0 {
        return Err("A room discount cannot be negative".into());
    }
    let (status, code): (String, String) = conn
        .query_row(
            "SELECT status, code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "Booking not found".to_string())?;
    if status != "reserved" && status != "checked_in" {
        return Err("Only a reservation or an in-house stay can take a discount change".into());
    }
    let (room_number, rate_kobo, old_discount): (String, i64, i64) = conn
        .query_row(
            "SELECT r.number, br.rate_kobo, br.discount_per_night_kobo FROM booking_rooms br
             JOIN rooms r ON r.id = br.room_id
             WHERE br.id = ?1 AND br.booking_id = ?2 AND br.deleted_at IS NULL",
            params![booking_room_id, id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
        )
        .map_err(|_| "That room line was not found on this booking".to_string())?;
    if discount >= rate_kobo {
        return Err(format!(
            "Room {}'s discount {} cannot be equal to or above its rate {} per night",
            room_number,
            naira_str(discount),
            naira_str(rate_kobo)
        ));
    }
    conn.execute(
        "UPDATE booking_rooms SET discount_per_night_kobo = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
        params![booking_room_id, discount, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(
        conn,
        &actor,
        "booking.line_discount",
        "booking",
        &id,
        &format!("{}: room {} discount set to {} per night", code, room_number, naira_str(discount)),
        Some(&json!({ "room": room_number, "discountKobo": old_discount })),
        Some(&json!({ "room": room_number, "discountKobo": discount })),
    )?;
    Ok(json!({ "ok": true, "discountKobo": discount }))
}

/// Issue a keycard for one room of a booking (a room move hands the key
/// over without touching the other rooms' cards).
fn issue_cards_for_room(tx: &rusqlite::Transaction, booking_id: &str, room_id: &str) -> Result<(), String> {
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
    let room_number: String = tx
        .query_row("SELECT number FROM rooms WHERE id = ?1", params![room_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let expires_at = format!("{} {}", check_out, checkout_time);
    let req = KeyIssueRequest {
        booking_id: booking_id.to_string(),
        room_id: room_id.to_string(),
        seq: 1,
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
    Ok(())
}

// ---- Rooms & rack -----------------------------------------------------------


pub fn room_set_state_impl(conn: &mut Connection, room_id: String, state: String, token: String) -> CmdResult<Value> {
    // Only the housekeeping states live on the room now: occupied and
    // reserved are derived from the booking calendar, never stored here.
    if !matches!(state.as_str(), "ready" | "dirty" | "out_of_order") {
        return Err("Room state must be Ready (clean), Dirty or Out of order".into());
    }
    let actor = require_session(&conn, &token, &HOUSEKEEPING_STATE_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let before: String = tx
        .query_row("SELECT state FROM rooms WHERE id = ?1 AND deleted_at IS NULL", params![room_id], |r| r.get(0))
        .map_err(|_| "Room not found".to_string())?;
    tx.execute(
        "UPDATE rooms SET state=?2, updated_at=?3, rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
        params![room_id, state, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "room.state", "room", &room_id, "",
        Some(&json!({ "state": before })), Some(&json!({ "state": state })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// The status a room card shows, derived from the database so the UI can
/// never invent availability: out_of_order first (a broken room is out no
/// matter what the calendar says), then an in-house guest (occupied), then
/// a room held by a reservation covering today (reserved), otherwise
/// available. A future arrival does NOT turn the room reserved: until its
/// day comes the room is still sellable (Benedict's rack review,
/// correction 5), and the next guest still shows on the card.
/// Housekeeping stays on the room's own state field, shown beside the
/// status, never instead of it.
pub fn rooms_board_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.number, r.state, t.name, t.rate_kobo,
                    (SELECT CASE b.status WHEN 'checked_in' THEN 'occupied' ELSE 'reserved' END
                     FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id
                     WHERE br.room_id = r.id AND br.deleted_at IS NULL AND b.deleted_at IS NULL
                       AND b.status IN ('reserved','checked_in')
                       AND b.check_in <= ?1 AND b.check_out > ?1
                     ORDER BY CASE b.status WHEN 'checked_in' THEN 0 ELSE 1 END, b.check_in LIMIT 1) AS today_occupancy,
                    (SELECT g.full_name FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id
                     JOIN guests g ON g.id = b.guest_id
                     WHERE br.room_id = r.id AND br.deleted_at IS NULL AND b.deleted_at IS NULL
                       AND b.status IN ('reserved','checked_in')
                       AND b.check_in <= ?1 AND b.check_out > ?1
                     ORDER BY CASE b.status WHEN 'checked_in' THEN 0 ELSE 1 END, b.check_in LIMIT 1) AS today_guest,
                    (SELECT g.full_name FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id
                     JOIN guests g ON g.id = b.guest_id
                     WHERE br.room_id = r.id AND br.deleted_at IS NULL AND b.deleted_at IS NULL
                       AND b.status = 'reserved' AND b.check_in > ?1
                     ORDER BY b.check_in LIMIT 1) AS next_guest
             FROM rooms r JOIN room_types t ON t.id = r.type_id WHERE r.deleted_at IS NULL ORDER BY r.number",
        )
        .map_err(|e| e.to_string())?;
    let today = crate::db::lagos_today();
    let rows = stmt
        .query_map(params![today], |r| {
            let state: String = r.get(2)?;
            let occ: Option<String> = r.get(5)?;
            let next: Option<String> = r.get(7)?;
            let status = if state == "out_of_order" {
                "out_of_order"
            } else if occ.as_deref() == Some("occupied") {
                "occupied"
            } else if occ.as_deref() == Some("reserved") {
                "reserved"
            } else {
                "available"
            };
            Ok(json!({
                "id": r.get::<_, String>(0)?, "number": r.get::<_, String>(1)?,
                "state": state, "type": r.get::<_, String>(3)?,
                "rate": r.get::<_, i64>(4)?,
                "status": status,
                "occupancy": occ.unwrap_or_else(|| "free".to_string()),
                "currentGuest": r.get::<_, Option<String>>(6)?,
                "nextGuest": next
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows { out.push(row.map_err(|e| e.to_string())?); }
    Ok(Value::Array(out))
}

/// The room rack: rooms as rows, nights as columns, spans carrying the guest
/// name so the front desk reads the whole hotel at a glance.

pub fn rack_grid_impl(conn: &Connection, start_date: String, days: i64) -> CmdResult<Value> {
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
            "SELECT br.room_id, b.id, b.check_in, b.check_out, b.status, b.code, g.full_name
             FROM booking_rooms br JOIN bookings b ON b.id = br.booking_id JOIN guests g ON g.id = b.guest_id
             WHERE br.deleted_at IS NULL AND b.deleted_at IS NULL
               AND b.status IN ('reserved','checked_in','checked_out')
               AND b.check_in < ?1 AND b.check_out >= ?2",
        )
        .map_err(|e| e.to_string())?;
    let spans: Vec<(String, String, String, String, String, String, String)> = stmt
        .query_map(params![last, start_date], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
                r.get::<_, String>(6)?
            ))
        })
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();

    let mut out = Vec::new();
    for (room_id, number, state, tname) in room_rows {
        let mut row_spans = Vec::new();
        for (rid, bid, ci, co, status, code, guest) in &spans {
            if rid != &room_id { continue; }
            row_spans.push(json!({
                "bookingId": bid, "code": code, "guestName": guest,
                "status": status, "checkIn": ci, "checkOut": co
            }));
        }
        out.push(json!({
            "roomId": room_id, "room": number, "state": state, "type": tname, "spans": row_spans
        }));
    }
    Ok(json!({ "dates": dates, "today": crate::db::lagos_today(), "rows": out }))
}
// ---- Keycards ---------------------------------------------------------------


pub fn keycards_list_impl(conn: &Connection) -> CmdResult<Value> {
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

pub fn keycard_deactivate_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = now_utc();
    tx.execute(
        "UPDATE keycards SET status='inactive', deactivated_at=?2, updated_at=?2, rev=rev+1 WHERE id=?1",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "keycard.revoke", "keycard", &id, "",
        None, Some(&json!({ "status": "inactive" })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}
/// Guest Chart (addendum 3.3 / section 1): the in-stay ledger. One row per
/// live, non-cancelled booking: guest, room(s), check-in, check-out, adults,
/// nights, discount, total dues and outstanding balance. Dues and balance are
/// computed here through the billing module, never in a screen.

pub fn chart_ledger_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, b.guest_id, g.full_name, b.status, b.check_in, b.check_out, b.adults, b.nights, b.discount_per_night_kobo, b.vat_exempt,
                    g.phone, g.id_type, g.id_number, g.vip, g.preferences
             FROM bookings b JOIN guests g ON g.id = b.guest_id
             WHERE b.deleted_at IS NULL AND b.status IN ('checked_in','checked_out')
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
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, i64>(9)?,
                r.get::<_, i64>(10)?,
                r.get::<_, String>(11)?,
                r.get::<_, String>(12)?,
                r.get::<_, String>(13)?,
                r.get::<_, i64>(14)?,
                r.get::<_, String>(15)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for b in bookings {
        let (id, code, guest_id, guest, status, check_in, check_out, adults, nights, discount, vat_exempt, phone, id_type, id_number, vip, preferences) =
            b.map_err(|e| e.to_string())?;
        let mut rooms: Vec<String> = Vec::new();
        let mut dues: i64 = 0;
        let mut br = conn
            .prepare(
                "SELECT r.number, br.rate_kobo, br.discount_per_night_kobo FROM booking_rooms br
                 JOIN rooms r ON r.id = br.room_id
                 WHERE br.booking_id = ?1 AND br.deleted_at IS NULL ORDER BY r.number",
            )
            .map_err(|e| e.to_string())?;
        let rows = br
            .query_map(params![id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (number, rate, line_discount) = row.map_err(|e| e.to_string())?;
            dues += nights.max(0) * billing::room_night_charge_kobo(rate, line_discount, vat_exempt != 0);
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
        // Item 8: everyone linked onto the stay besides the primary guest,
        // each with their own guest record so their ID and contact travel with it.
        let mut lg = conn
            .prepare(
                "SELECT bg.guest_id, g.full_name, bg.relationship FROM booking_guests bg
                 JOIN guests g ON g.id = bg.guest_id
                 WHERE bg.booking_id = ?1 AND bg.deleted_at IS NULL AND g.deleted_at IS NULL
                 ORDER BY g.full_name",
            )
            .map_err(|e| e.to_string())?;
        let party_rows = lg
            .query_map(params![id], |r| {
                Ok(json!({
                    "guestId": r.get::<_, String>(0)?,
                    "fullName": r.get::<_, String>(1)?,
                    "relationship": r.get::<_, String>(2)?
                }))
            })
            .map_err(|e| e.to_string())?;
        let mut party = Vec::new();
        for row in party_rows {
            party.push(row.map_err(|e| e.to_string())?);
        }
        out.push(json!({
            "id": id, "code": code, "guestId": guest_id, "guest": guest, "status": status,
            "checkIn": check_in, "checkOut": check_out,
            "adults": adults, "nights": nights,
            "discountPerNight": discount, "rooms": rooms.join(", "), "vatExempt": vat_exempt != 0,
            "phone": phone, "idType": id_type, "idNumber": id_number, "vip": vip != 0,
            "preferences": preferences, "party": party,
            "totalDues": dues, "balance": balance
        }));
    }
    Ok(Value::Array(out))
}
/// Record one payment (addendum 4.1 rules 11 and 12). Append-only: a
/// correction is a new reversing entry with a reason, never an edit.

pub fn payment_record_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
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
    // The signed-in user is recorded by the server, not by the client.
    let recorded_by = actor;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO payments (id, booking_id, category, method, amount_kobo, details, paid_at, recorded_by, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![pid, booking_id, category, method, amount, details, paid_at, recorded_by, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &recorded_by,
        "payment.record",
        "payment",
        &pid,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": pid }))
}


/// Post an extra charge to a stay's folio: restaurant, bar, laundry or
/// another division the guest incurred. Everything the guest runs up outside
/// the room rate lands here and flows onto the folio, invoice, receipt and
/// the guest card totals automatically.

pub fn charge_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let booking_id = payload["bookingId"].as_str().ok_or("Booking is required")?.to_string();
    let category = payload["category"].as_str().unwrap_or("");
    if !matches!(category, "restaurant" | "bar" | "laundry" | "other") {
        return Err("Category must be Restaurant, Bar, Laundry or Other".into());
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
    let cid = uuid_v7();
    let description = payload["description"].as_str().unwrap_or("").to_string();
    let recorded_by = actor;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO charges (id, booking_id, category, description, amount_kobo, recorded_by, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![cid, booking_id, category, description, amount, recorded_by, now_utc(), now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &recorded_by,
        "charge.post",
        "charge",
        &cid,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": cid }))
}


/// Reverse a posted charge (soft delete). The line leaves the folio and the
/// totals; the reversal is logged, never a silent edit.

pub fn charge_delete_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let now = now_utc();
    let booking_id: Option<String> = conn
        .query_row("SELECT booking_id FROM charges WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let booking_id = booking_id.ok_or("Charge not found")?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE charges SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE id = ?1",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "charge.reverse",
        "charge",
        &id,
        "",
        None,
        None,
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "bookingId": booking_id }))
}


/// Edit the hotel profile after setup: the letterhead fields and the bank
/// details the invoice prints. The brand palette and modules stay where they
/// were set at setup; this is the standing way to correct address, phone,
/// email and bank details without re-running the wizard.

pub fn profile_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &ADMIN_ROLES)?;
    let now = now_utc();
    let changed = conn
        .execute(
            "UPDATE hotel_profile SET
                hotel_name = ?2, tagline = ?3, address = ?4, phone = ?5, email = ?6,
                bank_name = ?7, bank_account_name = ?8, bank_account_number = ?9,
                rc_number = ?10, director_email = ?11, manager_signature = ?12, hotel_stamp = ?13,
                updated_at = ?14, rev = rev + 1
             WHERE id = (SELECT id FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1)",
            params![
                now,
                payload["hotelName"].as_str().unwrap_or(""),
                payload["tagline"].as_str().unwrap_or(""),
                payload["address"].as_str().unwrap_or(""),
                payload["phone"].as_str().unwrap_or(""),
                payload["email"].as_str().unwrap_or(""),
                payload["bankName"].as_str().unwrap_or(""),
                payload["bankAccountName"].as_str().unwrap_or(""),
                payload["bankAccountNumber"].as_str().unwrap_or(""),
                payload["rcNumber"].as_str().unwrap_or(""),
                payload["directorEmail"].as_str().unwrap_or(""),
                payload["managerSignatureDataUrl"].as_str().unwrap_or(""),
                payload["hotelStampDataUrl"].as_str().unwrap_or(""),
                now
            ],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 { return Err("No hotel profile to update".into()); }
    let pid: String = conn
        .query_row("SELECT id FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1", [], |r| r.get(0))
        .unwrap_or_default();
    audit(&conn, &actor, "profile.update", "profile", &pid, "letterhead, RC number or bank details edited", None, Some(&payload))?;
    Ok(json!({ "ok": true }))
}


// ---- Housekeeping (proposal 3.6) -------------------------------------------
// Room servicing tasks: a check-out marks the room dirty and opens a clean
// task; housekeeping works the list, and completing a clean or maintenance
// task returns the room to service. Timing is recorded on the task so
// management can read servicing speed and staff performance.

const HOUSEKEEPING_TASKS: [&str; 3] = ["clean", "maintenance", "inspection"];


pub fn housekeeping_list_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare(
            "SELECT h.id, h.room_id, r.number, t.name, h.task, h.status, h.assigned_to,
                    s.full_name, h.notes, h.started_at, h.completed_at, h.created_at
             FROM housekeeping_tasks h
             JOIN rooms r ON r.id = h.room_id
             JOIN room_types t ON t.id = r.type_id
             LEFT JOIN staff s ON s.id = h.assigned_to
             WHERE h.deleted_at IS NULL
             ORDER BY CASE h.status WHEN 'pending' THEN 0 WHEN 'in_progress' THEN 1 ELSE 2 END,
                      h.created_at DESC
             LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "roomId": r.get::<_, String>(1)?,
                "room": r.get::<_, String>(2)?,
                "type": r.get::<_, String>(3)?,
                "task": r.get::<_, String>(4)?,
                "status": r.get::<_, String>(5)?,
                "assignedTo": r.get::<_, String>(6)?,
                "assignee": r.get::<_, Option<String>>(7)?.unwrap_or_default(),
                "notes": r.get::<_, String>(8)?,
                "startedAt": r.get::<_, Option<String>>(9)?,
                "completedAt": r.get::<_, Option<String>>(10)?,
                "createdAt": r.get::<_, Option<String>>(11)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

pub fn housekeeping_create_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let room_id = payload["roomId"].as_str().ok_or("Room is required")?.to_string();
    let task = payload["task"].as_str().unwrap_or("clean").to_string();
    if !HOUSEKEEPING_TASKS.contains(&task.as_str()) {
        return Err("Task must be Clean, Maintenance or Inspection".into());
    }
    let notes = payload["notes"].as_str().unwrap_or("").to_string();
    let exists: Option<String> = conn
        .query_row(
            "SELECT id FROM rooms WHERE id = ?1 AND deleted_at IS NULL",
            params![room_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_none() {
        return Err("Room not found".into());
    }
    let tid = uuid_v7();
    let now = now_utc();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO housekeeping_tasks (id, room_id, task, status, notes, created_at, updated_at, origin_node)
         VALUES (?1, ?2, ?3, 'pending', ?4, ?5, ?5, ?6)",
        params![tid, room_id, task, notes, now, node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "housekeeping.create", "housekeeping_task", &tid, "",
        None, Some(&json!({ "room": room_id, "task": task })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": tid }))
}

pub fn housekeeping_set_status_impl(conn: &mut Connection, id: String, status: String, token: String) -> CmdResult<Value> {
    if !matches!(status.as_str(), "pending" | "in_progress" | "done") {
        return Err("Status must be Pending, In Progress or Done".into());
    }
    let actor = require_session(&conn, &token, &HOUSEKEEPING_STATE_ROLES)?;
    let (room_id, task, current): (String, String, String) = conn
        .query_row(
            "SELECT room_id, task, status FROM housekeeping_tasks WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "Task not found".to_string())?;
    let now = now_utc();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    match status.as_str() {
        "in_progress" => {
            tx.execute(
                "UPDATE housekeeping_tasks SET status='in_progress',
                        started_at = COALESCE(started_at, ?2), updated_at=?2, rev=rev+1
                 WHERE id=?1",
                params![id, now],
            )
            .map_err(|e| e.to_string())?;
        }
        "done" => {
            tx.execute(
                "UPDATE housekeeping_tasks SET status='done',
                        started_at = COALESCE(started_at, ?2), completed_at=?2, updated_at=?2, rev=rev+1
                 WHERE id=?1",
                params![id, now],
            )
            .map_err(|e| e.to_string())?;
            // A completed clean or maintenance task puts the room back in
            // service; occupied rooms are never touched.
            if task != "inspection" {
                tx.execute(
                    "UPDATE rooms SET state='ready', updated_at=?2, rev=rev+1
                     WHERE id=?1 AND state IN ('dirty','out_of_order')",
                    params![room_id, now],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        _ => {
            tx.execute(
                "UPDATE housekeeping_tasks SET status='pending', completed_at=NULL, updated_at=?2, rev=rev+1 WHERE id=?1",
                params![id, now],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    audit(
        &tx,
        &actor,
        "housekeeping.status",
        "housekeeping_task",
        &id,
        "",
        Some(&json!({ "from": current })),
        Some(&json!({ "to": status, "room": room_id })),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

pub fn housekeeping_assign_impl(conn: &mut Connection, id: String, staff_id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    // Item 9 (Benedict, Dec 17 2026): the manager assigns tasks to
    // housekeepers; other roles are not on the servicing roster.
    let role: String = conn
        .query_row("SELECT role FROM staff WHERE id = ?1", params![staff_id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Staff member not found".to_string())?;
    if role != "Housekeeping" {
        return Err("Tasks are assigned to housekeeping staff".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE housekeeping_tasks SET assigned_to=?2, updated_at=?3, rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
        params![id, staff_id, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "housekeeping.assign", "housekeeping_task", &id, "",
        None, Some(&json!({ "assignedTo": staff_id })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}
// ---- Guest CRM (proposal 3.5) ----------------------------------------------
// A guest profile is their registry record plus their history: past visits,
// what they paid across those visits, stay patterns, VIP flag and preferences.


pub fn guest_get_impl(conn: &Connection, id: String) -> CmdResult<Value> {
    let guest = conn
        .query_row(
            "SELECT full_name, phone, email, address, id_type, id_number, notes, vip, preferences, created_at, gender, state, country,
                    date_of_birth, id_expiry, (id_image_b64 <> '') AS has_id_image, id_image_mime
             FROM guests WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| {
                Ok(json!({
                    "id": id,
                    "fullName": r.get::<_, String>(0)?,
                    "phone": r.get::<_, String>(1)?,
                    "email": r.get::<_, String>(2)?,
                    "address": r.get::<_, String>(3)?,
                    "idType": r.get::<_, String>(4)?,
                    "idNumber": r.get::<_, String>(5)?,
                    "notes": r.get::<_, String>(6)?,
                    "vip": r.get::<_, i64>(7)? != 0,
                    "preferences": r.get::<_, String>(8)?,
                    "createdAt": r.get::<_, Option<String>>(9)?,
                    "gender": r.get::<_, String>(10)?,
                    "state": r.get::<_, String>(11)?,
                    "country": r.get::<_, String>(12)?,
                    "dateOfBirth": r.get::<_, String>(13)?,
                    "idExpiry": r.get::<_, String>(14)?,
                    "hasIdImage": r.get::<_, i64>(15)? != 0,
                    "idImageMime": r.get::<_, String>(16)?
                }))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(guest) = guest else {
        return Err("Guest not found".into());
    };
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, b.status, b.check_in, b.check_out, b.nights, b.adults, b.discount_per_night_kobo,
                    COALESCE((SELECT GROUP_CONCAT(r.number) FROM booking_rooms br
                              JOIN rooms r ON r.id = br.room_id
                              WHERE br.booking_id = b.id AND br.deleted_at IS NULL), '') AS rooms,
                    COALESCE((SELECT SUM(CASE WHEN p.category = 'deposit' THEN p.amount_kobo ELSE -p.amount_kobo END)
                              FROM payments p WHERE p.booking_id = b.id), 0) AS paid
             FROM bookings b
             WHERE b.guest_id = ?1 AND b.deleted_at IS NULL
             ORDER BY b.check_in DESC
             LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "code": r.get::<_, String>(1)?,
                "status": r.get::<_, String>(2)?,
                "checkIn": r.get::<_, String>(3)?,
                "checkOut": r.get::<_, String>(4)?,
                "nights": r.get::<_, i64>(5)?,
                "adults": r.get::<_, i64>(6)?,
                "discountPerNight": r.get::<_, i64>(7)?,
                "rooms": r.get::<_, String>(8)?,
                "paid": r.get::<_, i64>(9)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut visits = Vec::new();
    let mut total_nights = 0i64;
    let mut total_paid = 0i64;
    let mut total_bills = 0i64;
    let mut visit_rows: Vec<Value> = Vec::new();
    for row in rows {
        visit_rows.push(row.map_err(|e| e.to_string())?);
    }
    for mut visit in visit_rows {
        // The same bill rules the booking card uses: the stay's rooms at
        // their snapshotted rates, VAT extracted once from the room total,
        // plus every other charge the guest was billed for.
        let bid = visit["id"].as_str().unwrap_or_default().to_string();
        let nights = visit["nights"].as_i64().unwrap_or(1);
        let discount = visit["discountPerNight"].as_i64().unwrap_or(0);
        let bill = bill_for(&conn, &bid, nights)?;
        let trc = bill["trc"].as_i64().unwrap_or(0);
        let charges = charges_for(&conn, &bid)?;
        let other_total: i64 = charges
            .as_array()
            .map(|a| a.iter().filter_map(|c| c["amountKobo"].as_i64()).sum())
            .unwrap_or(0);
        let stay_total = trc + other_total;
        let paid = visit["paid"].as_i64().unwrap_or(0);
        visit["totalBills"] = json!(stay_total);
        visit["balance"] = json!(stay_total - paid);
        total_nights += nights;
        total_paid += paid;
        total_bills += stay_total;
        visits.push(visit);
    }
    Ok(json!({
        "guest": guest,
        "visits": visits,
        "totalVisits": visits.len(),
        "totalNights": total_nights,
        "totalPaid": total_paid,
        "totalBills": total_bills,
        "totalBalance": total_bills - total_paid
    }))
}

pub fn guest_update_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let id = payload["id"].as_str().ok_or("Guest is required")?.to_string();
    let exists: Option<String> = conn
        .query_row("SELECT id FROM guests WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_none() {
        return Err("Guest not found".into());
    }
    let mut sets: Vec<String> = Vec::new();
    let mut values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
    let map: [(&str, &str); 14] = [
        ("fullName", "full_name"),
        ("phone", "phone"),
        ("email", "email"),
        ("address", "address"),
        ("idType", "id_type"),
        ("idNumber", "id_number"),
        ("notes", "notes"),
        ("preferences", "preferences"),
        ("vip", "vip"),
        ("gender", "gender"),
        ("state", "state"),
        ("country", "country"),
        ("dateOfBirth", "date_of_birth"),
        ("idExpiry", "id_expiry"),
    ];
    for (key, column) in map {
        if let Some(v) = payload.get(key) {
            match key {
                "vip" => {
                    sets.push(format!("{} = ?", column));
                    values.push(Box::new(if v.as_bool().unwrap_or(false) { 1i64 } else { 0i64 }));
                }
                _ => {
                    if let Some(s) = v.as_str() {
                        // Audit (Benedict, Dec 19 2026): a blank field in an
                        // update form must not wipe the saved detail; only a
                        // value with content is written.
                        if !s.trim().is_empty() {
                            sets.push(format!("{} = ?", column));
                            values.push(Box::new(s.to_string()));
                        }
                    }
                }
            }
        }
    }
    if sets.is_empty() {
        return Err("Nothing to update".into());
    }
    let mut sql = format!("UPDATE guests SET {}", sets.join(", "));
    sql.push_str(", updated_at = ?XXX, rev = rev + 1 WHERE id = ?YYY AND deleted_at IS NULL");
    // Replace the ordered placeholders with numbered ones.
    let base = values.len();
    sql = sql.replace("?XXX", &format!("?{}", base + 1));
    sql = sql.replace("?YYY", &format!("?{}", base + 2));
    values.push(Box::new(now_utc()));
    values.push(Box::new(id.clone()));
    let refs: Vec<&dyn rusqlite::types::ToSql> = values.iter().map(|v| v.as_ref()).collect();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt = tx.prepare(&sql).map_err(|e| e.to_string())?;
        stmt.execute(refs.as_slice()).map_err(|e| e.to_string())?;
    }
    audit(&tx, &actor, "guest.update", "guest", &id, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}
// Scan ID stage A (Benedict, Dec 17 2026): the guest's ID document travels
// with the guest record. The document stores base64 in the row so it
// replicates through the same sync rows as every other guest column; a
// webcam capture, a file or a scanner page all arrive here the same way.
pub const ID_IMAGE_MIMES: [&str; 4] = ["image/jpeg", "image/png", "image/webp", "application/pdf"];
/// About 3 MB of binary; base64 inflates by a third.
pub const ID_IMAGE_MAX_B64: usize = 4_000_000;

pub fn guest_id_image_set_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let id = payload["id"].as_str().ok_or("Guest is required")?.to_string();
    let mime = payload["mime"].as_str().unwrap_or("").trim().to_lowercase();
    let b64 = payload["b64"].as_str().unwrap_or("");
    if !b64.is_empty() {
        if !ID_IMAGE_MIMES.contains(&mime.as_str()) {
            return Err("The ID document must be a JPEG, PNG or WebP image, or a PDF".into());
        }
        if b64.len() > ID_IMAGE_MAX_B64 {
            return Err("The ID document is too large: keep it under 3 MB".into());
        }
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| "The ID document payload is not valid image data".to_string())?;
    }
    let exists: Option<String> = conn
        .query_row("SELECT id FROM guests WHERE id = ?1 AND deleted_at IS NULL", params![id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if exists.is_none() {
        return Err("Guest not found".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE guests SET id_image_b64 = ?1, id_image_mime = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?4 AND deleted_at IS NULL",
        params![b64, if b64.is_empty() { "" } else { &mime }, now_utc(), id],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        if b64.is_empty() { "guest.id_image.remove" } else { "guest.id_image.set" },
        "guest",
        &id,
        if b64.is_empty() { "" } else { &mime },
        None,
        // The audit line names the kind and size, never the document bytes.
        Some(&json!({ "mime": mime, "b64Chars": b64.len() })),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

pub fn guest_id_image_get_impl(conn: &Connection, id: String, token: String) -> CmdResult<Value> {
    let _ = require_session(&conn, &token, &DESK_ROLES)?;
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT id_image_mime, id_image_b64 FROM guests WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((mime, b64)) = row else {
        return Err("Guest not found".into());
    };
    Ok(json!({ "mime": mime, "b64": b64 }))
}

/// The desk looks a guest up by phone or ID before typing a fresh record, so
/// a returning guest's details and history are found instead of duplicated.

// Item 8 (Benedict, Dec 17 2026): the party on a stay. The primary guest
// stays bookings.guest_id; everyone else on the stay is linked here, each
// with their own guest record so their ID and contact travel with them.
fn companions_for(conn: &Connection, booking_id: &str) -> Result<Value, String> {
    let mut stmt = conn
        .prepare(
            "SELECT bg.id, bg.guest_id, g.full_name, g.phone, g.id_type, g.id_number, bg.relationship
             FROM booking_guests bg JOIN guests g ON g.id = bg.guest_id
             WHERE bg.booking_id = ?1 AND bg.deleted_at IS NULL AND g.deleted_at IS NULL
             ORDER BY g.full_name",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![booking_id], |r| {
            Ok(json!({
                "linkId": r.get::<_, String>(0)?,
                "guestId": r.get::<_, String>(1)?,
                "fullName": r.get::<_, String>(2)?,
                "phone": r.get::<_, String>(3)?,
                "idType": r.get::<_, String>(4)?,
                "idNumber": r.get::<_, String>(5)?,
                "relationship": r.get::<_, String>(6)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(json!(out))
}

pub fn booking_guest_link_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let booking_id = payload["bookingId"].as_str().ok_or("Booking is required")?.to_string();
    let guest_id = payload["guestId"].as_str().ok_or("Guest is required")?.to_string();
    let relationship = payload["relationship"].as_str().unwrap_or("").trim().to_string();
    let booking: Option<String> = conn
        .query_row(
            "SELECT code FROM bookings WHERE id = ?1 AND deleted_at IS NULL",
            params![booking_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(code) = booking else {
        return Err("Booking not found".into());
    };
    let guest_name: String = conn
        .query_row(
            "SELECT full_name FROM guests WHERE id = ?1 AND deleted_at IS NULL",
            params![guest_id],
            |r| r.get(0),
        )
        .map_err(|_| "Guest not found".to_string())?;
    let primary: Option<String> = conn
        .query_row("SELECT guest_id FROM bookings WHERE id = ?1", params![booking_id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if primary.as_deref() == Some(guest_id.as_str()) {
        return Err("That guest is already the booking's primary guest".into());
    }
    let dup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM booking_guests WHERE booking_id = ?1 AND guest_id = ?2 AND deleted_at IS NULL",
            params![booking_id, guest_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err("That guest is already linked to this stay".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let lid = uuid_v7();
    tx.execute(
        "INSERT INTO booking_guests (id, booking_id, guest_id, relationship, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?5,?6)",
        params![lid, booking_id, guest_id, relationship, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "booking_guest.link",
        "booking",
        &booking_id,
        &code,
        None,
        Some(&json!({ "guestId": guest_id, "guest": guest_name, "relationship": relationship })),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "linkId": lid }))
}

pub fn booking_guest_unlink_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let booking_id = payload["bookingId"].as_str().ok_or("Booking is required")?.to_string();
    let guest_id = payload["guestId"].as_str().ok_or("Guest is required")?.to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let n = tx
        .execute(
            "UPDATE booking_guests SET deleted_at = ?3, updated_at = ?3, rev = rev + 1
             WHERE booking_id = ?1 AND guest_id = ?2 AND deleted_at IS NULL",
            params![booking_id, guest_id, now_utc()],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("That guest is not linked to this stay".into());
    }
    audit(
        &tx,
        &actor,
        "booking_guest.unlink",
        "booking",
        &booking_id,
        "",
        None,
        Some(&json!({ "guestId": guest_id })),
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

pub fn guest_match_impl(conn: &Connection, phone: String, id_number: String) -> CmdResult<Value> {
    let phone = phone.trim();
    let id_number = id_number.trim();
    if phone.is_empty() && id_number.is_empty() {
        return Ok(Value::Null);
    }
    let guest: Option<Value> = conn
        .query_row(
            "SELECT id, full_name, phone, email, address, id_type, id_number, gender, state, country
             FROM guests WHERE deleted_at IS NULL
               AND ((?1 <> '' AND phone = ?1) OR (?2 <> '' AND id_number = ?2))
             ORDER BY created_at LIMIT 1",
            params![phone, id_number],
            |r| {
                Ok(json!({
                    "id": r.get::<_, String>(0)?, "fullName": r.get::<_, String>(1)?,
                    "phone": r.get::<_, String>(2)?, "email": r.get::<_, String>(3)?,
                    "address": r.get::<_, String>(4)?, "idType": r.get::<_, String>(5)?,
                    "idNumber": r.get::<_, String>(6)?, "gender": r.get::<_, String>(7)?,
                    "state": r.get::<_, String>(8)?, "country": r.get::<_, String>(9)?
                }))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(guest.unwrap_or(Value::Null))
}

/// The Payments tab: every payment the desk recorded, across all bookings,
/// with the running totals (v1's Transactions screen). Balance = Deposit +
/// Payout, as v1 showed it: both categories are money that passed the desk.
/// The day a payment belongs to is its Lagos calendar day, matching how the
/// desk works, and the search matches the guest's name or the booking code.


/// A deposit forfeits (audit stage 7, Fo's design under Benedict's Dec 16
/// 2026 decision) only when the arrival date's 12:00 checkout passes
/// without check-in or cancellation: the desk decides with one action,
/// never automatic. The kept money is the hotel's earned revenue and the
/// statement reads it as such.

pub fn payment_forfeit_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &FORFEIT_ROLES)?;
    let payment_id = payload["paymentId"].as_str().unwrap_or("").trim().to_string();
    if payment_id.is_empty() {
        return Err("Payment is required".into());
    }
    let row = conn
        .query_row(
            "SELECT p.category, p.forfeited_day, p.deleted_at, b.status, b.check_in
             FROM payments p JOIN bookings b ON b.id = p.booking_id AND b.deleted_at IS NULL
             WHERE p.id = ?1",
            params![payment_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Payment not found")?;
    let (category, forfeited_day, deleted_at, status, check_in) = row;
    if deleted_at.is_some() {
        return Err("This payment no longer exists".into());
    }
    if category != "deposit" {
        return Err("Only a deposit can be forfeited".into());
    }
    if !forfeited_day.is_empty() {
        return Err("This deposit is already forfeited".into());
    }
    if status != "reserved" {
        return Err(match status.as_str() {
            "checked_in" | "checked_out" => "The guest checked in; a deposit cannot be forfeited".to_string(),
            "cancelled" => "The booking was cancelled; refund the deposit instead of forfeiting it".to_string(),
            _ => "This booking is not awaiting arrival".to_string(),
        });
    }
    let lagos_now = chrono::Utc::now().with_timezone(&chrono_tz::Africa::Lagos);
    let today = lagos_now.date_naive().to_string();
    let clock = lagos_now.format("%H:%M").to_string();
    // The 12:00 checkout on the arrival date must have passed: either the
    // arrival day is over, or it is today and noon has gone.
    let passed = today.as_str() > check_in.as_str()
        || (today == check_in && clock.as_str() >= "12:00");
    if !passed {
        return Err(format!("The arrival's 12:00 checkout has not passed yet ({})", check_in));
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE payments SET forfeited_day = ?1, updated_at = ?2, rev = rev + 1 WHERE id = ?3",
        params![today, crate::db::now_utc(), payment_id],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "payment.forfeit",
        "payment",
        &payment_id,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

pub fn payments_list_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    // Correction list #5 item 5 (Benedict, Dec 17 2026): the payment segment
    // opens to the service outlets too, since they collect money through the
    // POS. A service role reads only its own outlets: folio payments
    // categorized restaurant, bar or laundry, plus its outlets' POS
    // collections. The desk roles keep the full ledger.
    let actor = require_session(&conn, &token, &MENU_READ_ROLES)?;
    let role = staff_role(conn, &actor).unwrap_or_default();
    let (cat_a, cat_b) = match role.as_str() {
        "Waiter" => ("restaurant".to_string(), String::new()),
        "Cashier" => ("restaurant".to_string(), "bar".to_string()),
        "Bartender" => ("bar".to_string(), String::new()),
        "Laundry attendant" => ("laundry".to_string(), String::new()),
        _ => (String::new(), String::new()),
    };
    let scoped = !cat_a.is_empty();
    let outlets: Vec<String> = [cat_a.clone(), cat_b.clone()].iter().filter(|c| !c.is_empty()).cloned().collect();
    let search = payload["search"].as_str().unwrap_or("").trim().to_string();
    let date = payload["date"].as_str().unwrap_or("").trim().to_string();
    let lagos = chrono_tz::Africa::Lagos;
    let lagos_day = |paid_at: &str| -> String {
        chrono::DateTime::parse_from_rfc3339(paid_at)
            .map(|dt| dt.with_timezone(&lagos).format("%Y-%m-%d").to_string())
            .unwrap_or_else(|_| paid_at.chars().take(10).collect())
    };
    let lagos_now = chrono::Utc::now().with_timezone(&chrono_tz::Africa::Lagos);
    let lagos_today_str = lagos_now.date_naive().to_string();
    let lagos_clock = lagos_now.format("%H:%M").to_string();

    let mut stmt = conn
        .prepare(
            "SELECT p.id, g.full_name, b.code, p.category, p.method, p.amount_kobo, p.details, p.paid_at, p.recorded_by, b.check_in, b.status, p.forfeited_day
             FROM payments p
             JOIN bookings b ON b.id = p.booking_id AND b.deleted_at IS NULL
             JOIN guests g ON g.id = b.guest_id
             WHERE (?1 = '' OR g.full_name LIKE '%' || ?1 || '%' OR b.code LIKE '%' || ?1 || '%')
               AND (?2 = '' OR p.category = ?2 OR p.category = ?3)
             ORDER BY p.paid_at DESC, p.id DESC",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![search, cat_a, cat_b], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?,
                r.get::<_, String>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?,
                r.get::<_, String>(9)?, r.get::<_, String>(10)?, r.get::<_, String>(11)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut raw: Vec<(String, String, String, String, String, i64, String, String, String, String, String, String)> = Vec::new();
    for row in mapped {
        raw.push(row.map_err(|e| e.to_string())?);
    }
    // The outlet's own POS collections read on the same ledger view: each
    // payment lands as a row the reader recognizes, the docket number in
    // the booking column and the guest (or the room, or "Walk-in") in
    // the guest column. The desk reads every outlet; a service role reads
    // only its own, so the predicates stay empty for the desk.
    {
        let mut pos_stmt = conn
            .prepare(
                "SELECT pm.id, d.docket_no, d.division, d.guest_name, d.room_number, pm.method, pm.amount_kobo, pm.details, pm.received_by, pm.received_at
                 FROM pos_payments pm
                 JOIN pos_dockets d ON d.id = pm.docket_id
                 WHERE d.voided_at IS NULL AND pm.deleted_at IS NULL AND ((?1 = '' OR d.division = ?1) AND (?2 = '' OR d.division = ?2))
                 ORDER BY pm.received_at DESC, pm.id DESC",
            )
            .map_err(|e| e.to_string())?;
        let pos_mapped = pos_stmt
            .query_map(params![cat_a, cat_b], |r| {
                Ok((
                    r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in pos_mapped {
            let (pm_id, docket_no, division, guest_name, room_number, method, amount, details, received_by, received_at) =
                row.map_err(|e| e.to_string())?;
            let guest = if !guest_name.is_empty() {
                guest_name
            } else if !room_number.is_empty() {
                format!("Room {}", room_number)
            } else {
                "Walk-in".to_string()
            };
            if !search.is_empty() && !guest.contains(&search) && !docket_no.contains(&search) {
                continue;
            }
            raw.push((pm_id, guest, docket_no, division, method, amount, details, received_at, received_by,
                      String::new(), String::new(), String::new()));
        }
        // The outlet's folio charges read too: a dinner or a laundry run the
        // desk posted on a guest's bill, in the outlet's own category.
        let mut ch_stmt = conn
            .prepare(
                "SELECT c.id, g.full_name, b.code, c.category, c.description, c.amount_kobo, c.recorded_by, c.created_at
                 FROM charges c
                 JOIN bookings b ON b.id = c.booking_id AND b.deleted_at IS NULL
                 JOIN guests g ON g.id = b.guest_id
                 WHERE c.deleted_at IS NULL AND ((?1 = '' OR c.category = ?1) AND (?2 = '' OR c.category = ?2))
                 ORDER BY c.created_at DESC, c.id DESC",
            )
            .map_err(|e| e.to_string())?;
        let ch_mapped = ch_stmt
            .query_map(params![cat_a, cat_b], |r| {
                Ok((
                    r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?, r.get::<_, String>(7)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in ch_mapped {
            let (c_id, guest, code, category, description, amount, recorded_by, created_at) =
                row.map_err(|e| e.to_string())?;
            if !search.is_empty() && !guest.contains(&search) && !code.contains(&search) {
                continue;
            }
            raw.push((c_id, guest, code, category, "charge".to_string(), amount, description, created_at, recorded_by,
                      String::new(), String::new(), String::new()));
        }
    }

    let mut rows = Vec::new();
    let mut deposit_kobo: i64 = 0;
    let mut payout_kobo: i64 = 0;
    let mut outlet_kobo: i64 = 0;
    let mut day_counts: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for (id, guest, code, category, method, amount, details, paid_at, recorded_by, check_in, status, forfeited_day) in raw {
        let day = lagos_day(&paid_at);
        *day_counts.entry(day.clone()).or_insert(0) += 1;
        if !date.is_empty() && date != day {
            continue;
        }
        match category.as_str() {
            "deposit" => deposit_kobo += amount,
            "payout" => payout_kobo += amount,
            _ => {}
        }
        if scoped {
            outlet_kobo += amount;
        }
        // The forfeit flags (audit stage 7): a deposit forfeits only once
        // the arrival date's 12:00 checkout has passed without check-in or
        // cancellation, and only a manager or administrator may mark it.
        let forfeited = !forfeited_day.is_empty();
        let past_arrival = lagos_today_str.as_str() > check_in.as_str()
            || (lagos_today_str == check_in && lagos_clock.as_str() >= "12:00");
        let forfeitable = category == "deposit" && !forfeited && status == "reserved" && past_arrival;
        rows.push(json!({
            "id": id, "guest": guest, "code": code, "category": category,
            "method": method, "amountKobo": amount, "details": details,
            "paidAt": paid_at, "day": day, "receivedBy": recorded_by,
            "forfeited": forfeited, "forfeitable": forfeitable
        }));
    }

    // The date dropdown: every day a payment was recorded, newest first,
    // with its count, exactly as v1 listed them.
    let dates: Vec<Value> = day_counts
        .into_iter()
        .rev()
        .map(|(d, n)| json!({ "date": d, "count": n }))
        .collect();

    let summary = if scoped {
        json!({ "depositKobo": outlet_kobo, "payoutKobo": 0, "balanceKobo": outlet_kobo })
    } else {
        json!({ "depositKobo": deposit_kobo, "payoutKobo": payout_kobo, "balanceKobo": deposit_kobo + payout_kobo })
    };
    let mut out = json!({
        "rows": rows,
        "summary": summary,
        "dates": dates
    });
    if scoped {
        out["outlet"] = json!(true);
        out["outlets"] = json!(outlets);
    }
    Ok(out)
}


// ---- The payment inbox (Benedict, Dec 17 2026) ------------------------------
// Credits a bank or provider reports that no desk hand recorded: transfers
// to the hotel's account and POS settlements. A poll normalizes the
// provider's rows, dedupes on the provider's own transaction id, and
// auto-suggests the booking whose code the narration carries. Nothing
// posts to a folio until a person confirms: the inbox suggests, the desk
// decides.

/// Who saves the feed configuration: the Developer (every install's own
/// superuser), the Administrator, or the Manager. require_session already
/// waves the Developer and the Administrator through every list.
const FEED_SAVE_ROLES: [&str; 1] = ["Manager"];

/// Save the feed configuration. Two keys open this door, like the
/// deployment settings: a Manager-or-above session (Administration after
/// setup), or the Developer master password (the setup wizard, which runs
/// before any account signs in).
pub fn feed_config_save_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = if !token.trim().is_empty() {
        require_session(&conn, &token, &FEED_SAVE_ROLES)?
    } else {
        crate::feed::wizard_actor(&conn, payload["masterPassword"].as_str().unwrap_or(""))?
    };
    let cfg = crate::feed::feed_config_normalize(&payload)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('feed_config', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1",
        params![cfg.to_string()],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "feed.config",
        "feed",
        "feed_config",
        &format!("payment feed provider set to {}", cfg["provider"].as_str().unwrap_or("")),
        None,
        Some(&cfg),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "config": cfg }))
}

/// Read the feed configuration and the last poll's outcome.
pub fn feed_config_get_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &FEED_SAVE_ROLES)?;
    let cfg = crate::feed::feed_config_read(conn);
    let last: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'feed_last_poll'", [], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let last_poll = last.and_then(|v| serde_json::from_str::<Value>(&v).ok()).unwrap_or(Value::Null);
    Ok(json!({ "ok": true, "config": cfg, "lastPoll": last_poll }))
}

/// Store one poll's rows. The shell fetches from the provider (or the demo
/// generator) and hands the raw rows over; the inbox normalizes, dedupes,
/// and auto-suggests bookings whose code a narration carries. The poll
/// never posts: every credit waits for a person.
pub fn feed_poll_impl(conn: &mut Connection, token: String, payload: Value) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &FEED_SAVE_ROLES)?;
    let provider = payload["provider"].as_str().unwrap_or("").to_string();
    if provider.is_empty() {
        return Err("Feed provider is required".into());
    }
    let rows = payload["rows"]
        .as_array()
        .ok_or("Feed rows are required")?;
    let unit = crate::feed::feed_amount_unit(&crate::feed::feed_config_read(conn));
    let mut tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut fresh = 0usize;
    let mut duplicates = 0usize;
    let mut auto_matched = 0usize;
    let mut skipped = 0usize;
    for row in rows {
        let norm = match crate::feed::normalize_row(&provider, row, &unit) {
            Ok(Some(n)) => n,
            Ok(None) => {
                skipped += 1;
                continue;
            }
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let txn = norm["txnId"].as_str().unwrap_or("").to_string();
        if txn.is_empty() {
            skipped += 1;
            continue;
        }
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO inbox_payments
                   (id, provider, source, provider_txn_id, amount_kobo, occurred_at, narration, raw_json, status, updated_at, origin_node)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'new', ?9, ?10)",
                params![
                    uuid_v7(),
                    provider,
                    norm["source"].as_str().unwrap_or("transfer"),
                    txn,
                    norm["amountKobo"].as_i64().unwrap_or(0),
                    norm["occurredAt"].as_str().unwrap_or(""),
                    norm["narration"].as_str().unwrap_or(""),
                    norm["raw"].to_string(),
                    now_utc(),
                    node_id(&tx)
                ],
            )
            .map_err(|e| e.to_string())?;
        if inserted == 0 {
            duplicates += 1;
            continue;
        }
        fresh += 1;
        // A narration that carries a booking code suggests that booking;
        // the desk still confirms the post.
        if let Some(code) = crate::feed::booking_code_in(norm["narration"].as_str().unwrap_or("")) {
            let bid: Option<String> = tx
                .query_row(
                    "SELECT id FROM bookings WHERE code = ?1 AND deleted_at IS NULL",
                    params![code],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(bid) = bid {
                let changed = tx
                    .execute(
                        "UPDATE inbox_payments SET status = 'matched', matched_booking_id = ?1, matched_by = 'auto', updated_at = ?2, rev = rev + 1
                         WHERE provider_txn_id = ?3 AND provider = ?4 AND status = 'new'",
                        params![bid, now_utc(), txn, provider],
                    )
                    .map_err(|e| e.to_string())?;
                if changed == 1 {
                    auto_matched += 1;
                }
            }
        }
    }
    let summary = json!({
        "provider": provider,
        "new": fresh,
        "duplicates": duplicates,
        "autoMatched": auto_matched,
        "skipped": skipped
    });
    audit(&tx, &actor, "feed.poll", "inbox", "feed", "", None, Some(&summary))
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('feed_last_poll', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1",
        params![json!({ "at": now_utc(), "by": actor, "result": summary }).to_string()],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({
        "ok": true,
        "provider": provider,
        "new": fresh,
        "duplicates": duplicates,
        "autoMatched": auto_matched,
        "skipped": skipped
    }))
}

/// The inbox the desk works: every credit line with its booking suggestion
/// resolved to a code and a guest name, and the working totals.
pub fn inbox_list_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &DESK_ROLES)?;
    let mut stmt = conn
        .prepare(
            "SELECT i.id, i.provider, i.source, i.provider_txn_id, i.amount_kobo, i.occurred_at, i.narration,
                    i.status, i.matched_booking_id, i.matched_by, i.posted_payment_id, i.ignored_reason,
                    i.updated_at, b.code, g.full_name
             FROM inbox_payments i
             LEFT JOIN bookings b ON b.id = i.matched_booking_id
             LEFT JOIN guests g ON g.id = b.guest_id
             WHERE i.deleted_at IS NULL
             ORDER BY i.occurred_at DESC, i.updated_at DESC
             LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let mut rows: Vec<Value> = Vec::new();
    let mut names = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "provider": r.get::<_, String>(1)?,
                "source": r.get::<_, String>(2)?,
                "txnId": r.get::<_, String>(3)?,
                "amountKobo": r.get::<_, i64>(4)?,
                "occurredAt": r.get::<_, String>(5)?,
                "narration": r.get::<_, String>(6)?,
                "status": r.get::<_, String>(7)?,
                "matchedBookingId": r.get::<_, String>(8)?,
                "matchedBy": r.get::<_, String>(9)?,
                "postedPaymentId": r.get::<_, String>(10)?,
                "ignoredReason": r.get::<_, String>(11)?,
                "updatedAt": r.get::<_, String>(12)?,
                "bookingCode": r.get::<_, Option<String>>(13)?.unwrap_or_default(),
                "guestName": r.get::<_, Option<String>>(14)?.unwrap_or_default()
            }))
        })
        .map_err(|e| e.to_string())?;
    while let Some(row) = names.next() {
        rows.push(row.map_err(|e| e.to_string())?);
    }
    let mut counts = json!({ "new": 0, "matched": 0, "posted": 0, "ignored": 0 });
    let mut pending_kobo = 0i64;
    for row in &rows {
        let status = row["status"].as_str().unwrap_or("");
        if let Some(c) = counts.get_mut(status) {
            if let Some(n) = c.as_i64() {
                *c = json!(n + 1);
            }
        }
        if status == "new" || status == "matched" {
            pending_kobo += row["amountKobo"].as_i64().unwrap_or(0);
        }
    }
    Ok(json!({
        "ok": true,
        "rows": rows,
        "summary": { "counts": counts, "pendingKobo": pending_kobo },
        "config": crate::feed::feed_config_read(conn),
        "lastPoll": conn.query_row("SELECT value FROM meta WHERE key = 'feed_last_poll'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|v| serde_json::from_str::<Value>(&v).ok())
            .unwrap_or(Value::Null)
    }))
}

/// Post an inbox credit to a stay's folio. This is the one place the inbox
/// writes money, and it walks the same payments row the desk's own
/// "record payment" writes, so the folio, invoice and reports read one
/// ledger. paid_at carries the bank's own timestamp, not the posting time.
pub fn inbox_match_impl(conn: &mut Connection, token: String, payload: Value) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &DESK_ROLES)?;
    let inbox_id = payload["id"].as_str().ok_or("Inbox payment is required")?.to_string();
    let booking_id = payload["bookingId"].as_str().ok_or("Booking is required")?.to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let (provider, source, txn_id, amount, occurred_at, narration, status): (String, String, String, i64, String, String, String) = tx
        .query_row(
            "SELECT provider, source, provider_txn_id, amount_kobo, occurred_at, narration, status
             FROM inbox_payments WHERE id = ?1 AND deleted_at IS NULL",
            params![inbox_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Inbox payment not found")?;
    if status == "posted" {
        return Err("This credit is already posted to a folio".into());
    }
    if status == "ignored" {
        return Err("Restore this credit before posting it; it sits in the ignored list".into());
    }
    if amount <= 0 {
        return Err("This credit carries no readable amount".into());
    }
    let exists: Option<String> = tx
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
    let method = if source == "pos" { "pos" } else { "transfer" };
    let details = if narration.is_empty() {
        format!("Payment inbox: {provider} {txn_id}")
    } else {
        format!("Payment inbox: {provider} {txn_id} ({narration})")
    };
    let pid = uuid_v7();
    tx.execute(
        "INSERT INTO payments (id, booking_id, category, method, amount_kobo, details, paid_at, recorded_by, updated_at, origin_node)
         VALUES (?1, ?2, 'deposit', ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![pid, booking_id, method, amount, details, occurred_at, actor, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "payment.record",
        "payment",
        &pid,
        "Posted from the payment inbox",
        None,
        Some(&json!({
            "bookingId": booking_id,
            "category": "deposit",
            "method": method,
            "amountKobo": amount,
            "details": details,
            "paidAt": occurred_at,
            "inboxId": inbox_id
        })),
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE inbox_payments SET status = 'posted', matched_booking_id = ?2, matched_by = ?3, posted_payment_id = ?4, updated_at = ?5, rev = rev + 1
         WHERE id = ?1",
        params![inbox_id, booking_id, actor, pid, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "inbox.post",
        "inbox",
        &inbox_id,
        "",
        Some(&json!({ "status": status })),
        Some(&json!({ "status": "posted", "bookingId": booking_id, "paymentId": pid })),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "paymentId": pid }))
}

/// Ignore a credit (or restore one ignored by mistake). Ignoring is a
/// judgment call that hides money from the working list, so it stays with
/// the manager and above; restoring is the same door back.
pub fn inbox_ignore_impl(conn: &mut Connection, token: String, payload: Value) -> CmdResult<Value> {
    let actor = require_session(&conn, &token, &FEED_SAVE_ROLES)?;
    let inbox_id = payload["id"].as_str().ok_or("Inbox payment is required")?.to_string();
    let restore = payload["restore"].as_bool().unwrap_or(false);
    let reason = payload["reason"].as_str().unwrap_or("").trim().to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let status: String = tx
        .query_row(
            "SELECT status FROM inbox_payments WHERE id = ?1 AND deleted_at IS NULL",
            params![inbox_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Inbox payment not found")?;
    if restore {
        if status != "ignored" {
            return Err("Only an ignored credit can be restored".into());
        }
        tx.execute(
            "UPDATE inbox_payments SET status = 'new', ignored_reason = '', matched_booking_id = '', matched_by = '', updated_at = ?2, rev = rev + 1 WHERE id = ?1",
            params![inbox_id, now_utc()],
        )
        .map_err(|e| e.to_string())?;
        audit(&tx, &actor, "inbox.restore", "inbox", &inbox_id, "", Some(&json!({ "status": status })), Some(&json!({ "status": "new" })))
            .map_err(|e| e.to_string())?;
    } else {
        if status == "posted" {
            return Err("A posted credit cannot be ignored; reverse it from the stay's folio".into());
        }
        if status == "ignored" {
            return Err("This credit is already ignored".into());
        }
        if reason.is_empty() {
            return Err("Say why this credit is being ignored".into());
        }
        tx.execute(
            "UPDATE inbox_payments SET status = 'ignored', ignored_reason = ?2, matched_booking_id = '', matched_by = '', updated_at = ?3, rev = rev + 1 WHERE id = ?1",
            params![inbox_id, reason, now_utc()],
        )
        .map_err(|e| e.to_string())?;
        audit(&tx, &actor, "inbox.ignore", "inbox", &inbox_id, &reason, Some(&json!({ "status": status })), Some(&json!({ "status": "ignored" })))
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}
