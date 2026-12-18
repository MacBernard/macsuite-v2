//! Correction list #4 item 11 (Benedict, Dec 17 2026): the statistics half
//! of the reports and statistics module. The accounting surface already
//! carries the money documents (the transaction reports, the daily sales
//! and stock analysis, the profit and loss and the KPIs); this module is
//! the house's operational analytics: the occupancy trend, a month's room
//! performance, the revenue the divisions brought in, and the arrivals,
//! departures and nights sold. Every figure is computed here from the real
//! records, in integer kobo, never in the client; a quiet month reads as
//! zero, never a guess. Room revenue follows the P&L definition: every
//! night a paying stay held a room, at that stay's nightly rate less its
//! nightly discount, VAT-exempt stays charging the net (billing rule 7).
//! Division figures sum the charges posted to stays.

use crate::billing::room_night_charge_kobo;
use crate::db::{require_session, CmdResult};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// Reading the house's statistics is management and accounting work; the
/// Developer and the Administrator pass every gate inside require_session.
pub const STATISTICS_VIEW_ROLES: [&str; 2] = ["Manager", "Accountant"];

/// Lagos is UTC+1, so a charge's Lagos month comes off its Lagos wall
/// clock; created_at is stored as "%Y-%m-%dT%H:%M:%SZ".
fn lagos_month_of(instant: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(instant)
        .map(|dt| {
            dt.with_timezone(&chrono::FixedOffset::east_opt(3600).expect("Lagos is UTC+1"))
                .format("%Y-%m")
                .to_string()
        })
        .unwrap_or_else(|_| instant.chars().take(7).collect())
}

fn resolve_month(payload: &Value) -> Result<String, String> {
    let month = payload["month"].as_str().unwrap_or("").trim().to_string();
    if month.is_empty() {
        return Ok(crate::db::lagos_today()[..7].to_string());
    }
    let (y, m) = month
        .split_once('-')
        .ok_or_else(|| "The month must be YYYY-MM.".to_string())?;
    let y: i32 = y.parse().map_err(|_| "The month must be YYYY-MM.".to_string())?;
    let m: u32 = m.parse().map_err(|_| "The month must be YYYY-MM.".to_string())?;
    chrono::NaiveDate::from_ymd_opt(y, m, 1).ok_or_else(|| "The month is out of range.".to_string())?;
    Ok(month)
}

pub fn statistics_overview_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &STATISTICS_VIEW_ROLES)?;
    let month = resolve_month(&payload)?;
    let like = format!("{}-%", month);

    // The house summary: arrivals, departures, nights sold, unique guests.
    // A reservation that never arrived (no_show) counts as neither.
    let arrivals: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bookings WHERE deleted_at IS NULL AND status != 'cancelled'
             AND status != 'no_show' AND check_in LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let departures: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bookings WHERE deleted_at IS NULL AND status = 'checked_out' AND check_out LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let unique_guests: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT guest_id) FROM bookings WHERE deleted_at IS NULL AND status != 'cancelled'
             AND (check_in LIKE ?1 OR check_out LIKE ?1)",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let total_rooms: i64 = conn
        .query_row("SELECT COUNT(*) FROM rooms WHERE deleted_at IS NULL", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let nights_sold: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    // Room revenue for the month, the P&L's definition, with the exempt
    // portion split out the way the P&L reports it.
    let mut stmt = conn
        .prepare(
            "SELECT br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt, COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1
             GROUP BY br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![like], |r| {
            Ok((
                r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut room_kobo = 0i64;
    let mut room_exempt_kobo = 0i64;
    for row in mapped {
        let (rate, discount, exempt, count) = row.map_err(|e| e.to_string())?;
        let charge = count * room_night_charge_kobo(rate, discount, exempt != 0);
        room_kobo += charge;
        if exempt != 0 {
            room_exempt_kobo += charge;
        }
    }

    // The divisions: charges posted to stays, grouped by their Lagos month.
    let mut divisions: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut cstmt = conn
        .prepare(
            "SELECT category, amount_kobo, COALESCE(NULLIF(created_at, ''), updated_at) FROM charges WHERE deleted_at IS NULL",
        )
        .map_err(|e| e.to_string())?;
    let cmapped = cstmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in cmapped {
        let (category, amount, when) = row.map_err(|e| e.to_string())?;
        if lagos_month_of(&when) == month {
            *divisions.entry(category).or_insert(0) += amount;
        }
    }
    let restaurant = divisions.get("restaurant").copied().unwrap_or(0);
    let bar = divisions.get("bar").copied().unwrap_or(0);
    let laundry = divisions.get("laundry").copied().unwrap_or(0);
    let other = divisions.get("other").copied().unwrap_or(0);

    // Room performance: each room's nights sold and revenue for the month,
    // every room listed even when it sold nothing that month.
    let mut stmt = conn
        .prepare(
            "SELECT bn.room_id, br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt, COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1
             GROUP BY bn.room_id, br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![like], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut per_room: std::collections::BTreeMap<String, (i64, i64)> = std::collections::BTreeMap::new();
    for row in mapped {
        let (room_id, rate, discount, exempt, count) = row.map_err(|e| e.to_string())?;
        let entry = per_room.entry(room_id).or_insert((0, 0));
        entry.0 += count;
        entry.1 += count * room_night_charge_kobo(rate, discount, exempt != 0);
    }
    let mut rstmt = conn
        .prepare(
            "SELECT r.id, r.number, rt.name FROM rooms r LEFT JOIN room_types rt ON rt.id = r.type_id
             WHERE r.deleted_at IS NULL ORDER BY r.number",
        )
        .map_err(|e| e.to_string())?;
    let rmapped = rstmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut rooms: Vec<(String, String, String)> = Vec::new();
    for row in rmapped {
        let (id, number, type_name) = row.map_err(|e| e.to_string())?;
        rooms.push((id, number, type_name.unwrap_or_default()));
    }
    let mut room_rows: Vec<Value> = rooms
        .iter()
        .map(|(id, number, type_name)| {
            let (nights, revenue) = per_room.get(id).copied().unwrap_or((0, 0));
            json!({
                "number": number, "typeName": type_name, "nights": nights, "revenueKobo": revenue
            })
        })
        .collect();
    room_rows.sort_by(|a, b| {
        b["revenueKobo"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["revenueKobo"].as_i64().unwrap_or(0))
            .then_with(|| a["number"].as_str().unwrap_or("").cmp(b["number"].as_str().unwrap_or("")))
    });

    // The occupancy trend, the same 30-day definition the KPIs chart uses:
    // a day's occupied rooms are the distinct rooms of checked-in stays
    // holding them that day.
    let today = chrono::NaiveDate::parse_from_str(&crate::db::lagos_today(), "%Y-%m-%d")
        .map_err(|e| e.to_string())?;
    let mut occ_days: Vec<Value> = Vec::new();
    for offset in (0..30).rev() {
        let day = (today - chrono::Duration::days(offset)).format("%Y-%m-%d").to_string();
        let occupied: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT br.room_id) FROM booking_rooms br
                 JOIN bookings b ON b.id = br.booking_id
                 WHERE b.deleted_at IS NULL AND b.status = 'checked_in'
                   AND b.check_in <= ?1 AND b.check_out > ?1
                   AND br.deleted_at IS NULL
                   AND br.room_id IN (SELECT id FROM rooms WHERE deleted_at IS NULL)",
                params![day],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let rate_bp = if total_rooms > 0 { occupied * 10_000 / total_rooms } else { 0 };
        occ_days.push(json!({ "day": day, "occupied": occupied, "totalRooms": total_rooms, "rateBp": rate_bp }));
    }

    Ok(json!({
        "month": month,
        "house": {
            "arrivals": arrivals, "departures": departures, "nightsSold": nights_sold,
            "uniqueGuests": unique_guests, "totalRooms": total_rooms
        },
        "occupancy": { "days": occ_days },
        "roomPerformance": room_rows,
        "revenueByDepartment": {
            "roomKobo": room_kobo, "roomExemptKobo": room_exempt_kobo,
            "restaurantKobo": restaurant, "barKobo": bar, "laundryKobo": laundry,
            "otherKobo": other, "totalKobo": room_kobo + restaurant + bar + laundry + other
        }
    }))
}
