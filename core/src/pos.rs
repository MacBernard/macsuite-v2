//! The Restaurant/Bar point of sale (stage 1 of the v1-parity Restaurant and
//! Bar build; Benedict's go-ahead, Dec 16 2026). A docket is one order:
//! walk-in or in-house, dine-in or room service. Items, the discount and the
//! totals live on the docket; payments settle it; the Records tab lists
//! both. An in-house docket posts its total to the guest's booking card as
//! a restaurant or bar charge when it is saved, and re-posts (the old line
//! reversed, never edited, addendum 4.1 rule 11) when the docket changes
//! before payment. Money is integer kobo throughout; every total is
//! computed server-side so the screen and the books can never disagree.
//! Stock control is deliberately out of this stage (the open question in
//! docs/pos-stage1-plan.md).

pub use crate::db::CmdResult;
use crate::db::{audit, node_id, now_utc, require_session, staff_role, uuid_v7};
use crate::reports::item_qty_on_hand;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

const DESK_ROLES: [&str; 4] = ["Administrator", "Manager", "Accountant", "Reception"];
// Every POS command (correction list #4 item 2): the desk plus the four
// service roles. A service role stays inside its own outlets through the
// outlet rule below; voiding stays desk-only.
const POS_ROLES: [&str; 9] = [
    "Administrator", "Manager", "Accountant", "Reception", "Developer",
    "Waiter", "Cashier", "Bartender", "Laundry attendant",
];
const ADMIN_ROLES: [&str; 2] = ["Administrator", "Manager"];

fn valid_division(v: &str) -> bool {
    v == "restaurant" || v == "bar" || v == "laundry"
}

/// The service-role outlet rule (correction list #4 item 2): a waiter works
/// the restaurant, the bartender the bar, the laundry attendant laundry, and
/// the cashier covers both restaurant and bar. The desk roles and the
/// Developer work every outlet.
fn outlet_ok(role: &str, division: &str) -> bool {
    match role {
        "Administrator" | "Manager" | "Accountant" | "Reception" | "Developer" => true,
        "Waiter" => division == "restaurant",
        "Cashier" => division == "restaurant" || division == "bar",
        "Bartender" => division == "bar",
        "Laundry attendant" => division == "laundry",
        _ => false,
    }
}

fn require_outlet(role: &str, division: &str) -> Result<(), String> {
    if outlet_ok(role, division) {
        Ok(())
    } else {
        Err(format!(
            "Your role does not cover the {} outlet",
            match division {
                "restaurant" => "Restaurant",
                "bar" => "Bar",
                _ => "Laundry",
            }
        ))
    }
}

/// Tamusa onboarding review, item 2 (Benedict, Dec 19 2026): a docket was
/// opened, took orders and collected payment with zero licenses accepted.
/// POS now sits behind the outlet's own module license — a restaurant
/// docket needs the restaurant license, a bar docket the bar license, a
/// laundry docket the laundry license — for opening the docket, adding to
/// the order and taking payment alike, matching the booking gate. The
/// Developer passes every license gate on purpose (Benedict, Dec 19 2026):
/// he walks fresh installs before any license is accepted. The
/// Administrator stays gated.
fn require_outlet_license(conn: &Connection, division: &str, action: &str, role: &str) -> Result<(), String> {
    if role == "Developer" {
        return Ok(());
    }
    let module = division.to_lowercase();
    if !crate::db::license_covers_module(conn, &module) {
        return Err(format!("The {} license is not active. Renew it to {}.", module, action));
    }
    Ok(())
}

/// The signed-in role behind a POS command, for the outlet rule.
fn actor_role(conn: &Connection, actor: &str) -> Result<String, String> {
    staff_role(conn, actor)
        .ok_or_else(|| "Sign in again: this account is no longer active".to_string())
}

/// The divisions whose records a role may see (correction list #4 item 4):
/// None covers every division (the desk roles); Some lists the role's own
/// outlets. A waiter sees the restaurant's dockets, payments and items, the
/// bartender the bar's, the laundry attendant laundry's, and the cashier
/// restaurant and bar together.
fn record_outlets(role: &str) -> Option<Vec<&'static str>> {
    match role {
        "Waiter" => Some(vec!["restaurant"]),
        "Cashier" => Some(vec!["restaurant", "bar"]),
        "Bartender" => Some(vec!["bar"]),
        "Laundry attendant" => Some(vec!["laundry"]),
        _ => None,
    }
}

/// The two division slots the record lists filter with
/// `(?1 = '' OR d.division = ?1 OR d.division = ?2)`. A requested division
/// outside the role's outlets is refused; with no request a service role
/// sees every outlet it covers and a desk role sees whatever was asked.
fn division_slots(
    allowed: Option<&[&'static str]>,
    requested: &str,
) -> Result<(String, String), String> {
    match allowed {
        None => Ok((requested.to_string(), String::new())),
        Some(ds) => {
            if !requested.is_empty() {
                if ds.iter().any(|d| *d == requested) {
                    Ok((requested.to_string(), String::new()))
                } else {
                    Err("Your role does not cover this outlet's records".to_string())
                }
            } else {
                let first = ds.first().copied().unwrap_or("");
                let second = ds.get(1).copied().unwrap_or("");
                Ok((first.to_string(), second.to_string()))
            }
        }
    }
}

fn docket_division(conn: &Connection, docket_id: &str) -> Result<String, String> {
    conn.query_row(
        "SELECT division FROM pos_dockets WHERE id = ?1",
        params![docket_id],
        |r| r.get(0),
    )
    .map_err(|_| "Docket not found".to_string())
}

/// Naira for error messages only; the ledger itself is always kobo.
fn naira_str(kobo: i64) -> String {
    format!("₦{}.{:02}", kobo / 100, kobo % 100)
}

/// Recompute a docket's totals from its live items: subtotal, the floored
/// percentage discount, and the total. Integer kobo throughout.
fn recompute(conn: &Connection, docket_id: &str) -> Result<(), String> {
    let subtotal: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(unit_kobo * qty), 0) FROM pos_docket_items WHERE docket_id = ?1 AND deleted_at IS NULL",
            params![docket_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let pct: i64 = conn
        .query_row("SELECT discount_pct FROM pos_dockets WHERE id = ?1", params![docket_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let discount = subtotal * pct / 100;
    let total = subtotal - discount;
    conn.execute(
        "UPDATE pos_dockets SET subtotal_kobo = ?2, discount_kobo = ?3, total_kobo = ?4, updated_at = ?5, rev = rev + 1 WHERE id = ?1",
        params![docket_id, subtotal, discount, total, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Paid when the payments cover the total; open otherwise. A voided docket
/// never changes status again.
fn refresh_status(conn: &Connection, docket_id: &str) -> Result<(), String> {
    let (total, status): (i64, String) = conn
        .query_row(
            "SELECT total_kobo, status FROM pos_dockets WHERE id = ?1",
            params![docket_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    if status == "void" {
        return Ok(());
    }
    let paid: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM pos_payments WHERE docket_id = ?1 AND deleted_at IS NULL",
            params![docket_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let new_status = if total > 0 && paid >= total { "paid" } else { "open" };
    let paid_at: Option<String> = if new_status == "paid" { Some(now_utc()) } else { None };
    conn.execute(
        "UPDATE pos_dockets SET status = ?2, paid_at = ?3, updated_at = ?4, rev = rev + 1 WHERE id = ?1",
        params![docket_id, new_status, paid_at, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn ensure_open(conn: &Connection, docket_id: &str) -> Result<(), String> {
    let status: String = conn
        .query_row(
            "SELECT status FROM pos_dockets WHERE id = ?1 AND deleted_at IS NULL",
            params![docket_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Docket not found")?;
    if status != "open" {
        return Err("Only an open docket can be changed".into());
    }
    Ok(())
}

/// Correction list #7 item 9 (Benedict, Dec 18 2026): the point of sale
/// cannot order past an item's available count. The available count is the
/// ledger's on-hand figure: stock in minus issued out, every correction
/// applied, minus every live docket line already holding pieces. Adding
/// past it is refused with Benedict's own wording so the attendant knows
/// exactly what is left. Only items the ledger tracks are gated: an item
/// nobody has ever stocked or sold keeps selling freely until its first
/// movement, exactly as v1 allowed, and laundry services are services, not
/// stock, so they never gate. Ad-hoc lines the desk types in are not stock
/// either.
fn stock_gate(tx: &rusqlite::Transaction, menu_item_id: &str, extra: i64) -> Result<(), String> {
    if menu_item_id.is_empty() {
        return Ok(());
    }
    if extra <= 0 {
        return Ok(());
    }
    let row: Option<(String,)> = tx
        .query_row(
            "SELECT category FROM menu_items WHERE id = ?1 AND deleted_at IS NULL",
            params![menu_item_id],
            |r| Ok((r.get(0)?,)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((category,)) = row else {
        return Ok(());
    };
    if category != "restaurant" && category != "bar" {
        return Ok(());
    }
    let tracked: (i64, i64) = tx
        .query_row(
            "SELECT
               (SELECT COALESCE(SUM(qty), 0) FROM stock_movements WHERE menu_item_id = ?1 AND deleted_at IS NULL),
               (SELECT COALESCE(SUM(i.qty), 0) FROM pos_docket_items i JOIN pos_dockets d ON d.id = i.docket_id
                 WHERE i.menu_item_id = ?1 AND i.deleted_at IS NULL AND d.voided_at IS NULL)",
            params![menu_item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    if tracked.0 == 0 && tracked.1 == 0 {
        return Ok(());
    }
    let available = item_qty_on_hand(tx, menu_item_id)?.max(0);
    if extra > available {
        return Err(format!(
            "This quantity is just {} pieces, so you cannot add up to this amount",
            available
        ));
    }
    Ok(())
}

/// Reverse the docket's posted folio charge, if a live one is posted.
fn reverse_charge(tx: &rusqlite::Transaction, docket_id: &str, actor: &str, reason: &str) -> Result<(), String> {
    let charge_id: String = tx
        .query_row("SELECT COALESCE(charge_id, '') FROM pos_dockets WHERE id = ?1", params![docket_id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    if charge_id.is_empty() {
        return Ok(());
    }
    let live: Option<String> = tx
        .query_row("SELECT id FROM charges WHERE id = ?1 AND deleted_at IS NULL", params![charge_id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if live.is_none() {
        return Ok(());
    }
    tx.execute(
        "UPDATE charges SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE id = ?1",
        params![charge_id, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    audit(tx, actor, "charge.reverse", "charge", &charge_id, reason, None, None)?;
    Ok(())
}

/// Post (or re-post) an in-house docket's total as a folio charge. Called on
/// save: the previous line is reversed and a fresh one inserted, so the
/// charges ledger stays append-only. Walk-in dockets never touch a folio;
/// an emptied in-house docket releases its earlier line.
fn post_charge(tx: &rusqlite::Transaction, docket_id: &str, actor: &str) -> Result<(), String> {
    let row: (String, String, i64, String, Option<String>, String) = tx
        .query_row(
            "SELECT division, docket_no, total_kobo, status, charge_id, COALESCE(booking_id, '') FROM pos_dockets WHERE id = ?1",
            params![docket_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(|e| e.to_string())?;
    let (division, docket_no, total, status, _old_charge, booking_id) = row;
    if status == "void" {
        return Ok(());
    }
    if booking_id.is_empty() || total <= 0 {
        reverse_charge(tx, docket_id, actor, "POS docket has no chargeable total")?;
        tx.execute(
            "UPDATE pos_dockets SET charge_id = '', updated_at = ?2, rev = rev + 1 WHERE id = ?1",
            params![docket_id, now_utc()],
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    }
    reverse_charge(tx, docket_id, actor, "POS docket re-saved")?;
    let items: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM pos_docket_items WHERE docket_id = ?1 AND deleted_at IS NULL",
            params![docket_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let cid = uuid_v7();
    let description = format!("POS {} ({} item{})", docket_no, items, if items == 1 { "" } else { "s" });
    tx.execute(
        "INSERT INTO charges (id, booking_id, category, description, amount_kobo, recorded_by, created_at, updated_at, rev, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9)",
        params![cid, booking_id, division, description, total, actor, now_utc(), now_utc(), node_id(tx)],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE pos_dockets SET charge_id = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
        params![docket_id, cid, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    let after = json!({ "chargeId": cid, "amountKobo": total });
    audit(tx, actor, "pos.charge.post", "pos_docket", docket_id, "", None, Some(&after))?;
    Ok(())
}

/// The full docket as the screens read it: header, items, payments and the
/// derived paid/due figures, everything from the database.
/// The full docket behind a records row (correction list #4 item 4): a
/// service role may open only the dockets of its own outlets.
pub fn pos_docket_get_impl(conn: &Connection, id: &str, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    require_outlet(&role, &docket_division(conn, id)?)?;
    docket_json(conn, id)
}

pub fn docket_json(conn: &Connection, id: &str) -> Result<Value, String> {
    let base = conn
        .query_row(
            "SELECT division, docket_no, customer_type, order_type, COALESCE(booking_id,''), COALESCE(room_id,''),
                    room_number, guest_name, status, discount_pct, subtotal_kobo, discount_kobo, total_kobo,
                    created_by, created_at, COALESCE(paid_at,''), void_reason, COALESCE(service_point,'')
             FROM pos_dockets WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| {
                Ok(json!({
                    "id": id,
                    "division": r.get::<_, String>(0)?,
                    "docketNo": r.get::<_, String>(1)?,
                    "customerType": r.get::<_, String>(2)?,
                    "orderType": r.get::<_, String>(3)?,
                    "bookingId": r.get::<_, String>(4)?,
                    "roomId": r.get::<_, String>(5)?,
                    "roomNumber": r.get::<_, String>(6)?,
                    "guestName": r.get::<_, String>(7)?,
                    "status": r.get::<_, String>(8)?,
                    "discountPct": r.get::<_, i64>(9)?,
                    "subtotalKobo": r.get::<_, i64>(10)?,
                    "discountKobo": r.get::<_, i64>(11)?,
                    "totalKobo": r.get::<_, i64>(12)?,
                    "createdBy": r.get::<_, String>(13)?,
                    "createdAt": r.get::<_, String>(14)?,
                    "paidAt": r.get::<_, String>(15)?,
                    "voidReason": r.get::<_, String>(16)?,
                    "servicePoint": r.get::<_, String>(17)?,
                }))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Docket not found")?;
    let mut base = base;
    let mut items = Vec::new();
    let mut stmt = conn
        .prepare("SELECT id, name, unit_kobo, qty FROM pos_docket_items WHERE docket_id = ?1 AND deleted_at IS NULL ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![id], |r| {
            let unit: i64 = r.get(2)?;
            let qty: i64 = r.get(3)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?,
                "unitKobo": unit, "qty": qty, "lineKobo": unit * qty,
            }))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        items.push(row.map_err(|e| e.to_string())?);
    }
    drop(stmt);
    let mut pays = Vec::new();
    let mut stmt = conn
        .prepare("SELECT id, method, amount_kobo, details, received_by, received_at FROM pos_payments WHERE docket_id = ?1 AND deleted_at IS NULL ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![id], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "method": r.get::<_, String>(1)?,
                "amountKobo": r.get::<_, i64>(2)?, "details": r.get::<_, String>(3)?,
                "receivedBy": r.get::<_, String>(4)?, "receivedAt": r.get::<_, String>(5)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        pays.push(row.map_err(|e| e.to_string())?);
    }
    drop(stmt);
    let paid: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM pos_payments WHERE docket_id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let booking_id = base["bookingId"].as_str().unwrap_or("").to_string();
    if !booking_id.is_empty() {
        let code: Option<String> = conn
            .query_row("SELECT code FROM bookings WHERE id = ?1", params![booking_id], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        base["bookingCode"] = json!(code.unwrap_or_default());
    } else {
        base["bookingCode"] = json!("");
    }
    let docket_no = base["docketNo"].as_str().unwrap_or("").to_string();
    let total = base["totalKobo"].as_i64().unwrap_or(0);
    base["receiptNo"] = json!(docket_no.replacen("POS-", "RCP-", 1));
    base["paidKobo"] = json!(paid);
    base["dueKobo"] = json!((total - paid).max(0));
    base["items"] = Value::Array(items);
    base["payments"] = Value::Array(pays);
    Ok(base)
}

/// Open a new docket. Walk-in needs nothing but the division; in-house
/// attaches to a checked-in booking, and a room-service order must name a
/// room that belongs to that booking. The docket number is automatic,
/// POS-<YYMM>-<seq> in hotel-local (Lagos) months, the receipt number rides
/// on it (RCP-…).
pub fn pos_docket_create_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let division = payload["division"].as_str().unwrap_or("").to_string();
    if !valid_division(&division) {
        return Err("Division must be Restaurant, Bar or Laundry".into());
    }
    require_outlet(&role, &division)?;
    require_outlet_license(conn, &division, "open dockets", &role)?;
    let customer = payload["customerType"].as_str().unwrap_or("").to_string();
    if customer != "walk_in" && customer != "in_house" {
        return Err("Customer type must be Walk-in or In-house".into());
    }
    let order_type = payload["orderType"].as_str().unwrap_or("").to_string();
    if order_type != "dine_in" && order_type != "room_service" {
        return Err("Order type must be Dine-in or Room service".into());
    }
    // The table or service point the receipt prints (item 11): free text
    // the desk types for a dine-in table, the room number for room service.
    let mut service_point = payload["servicePoint"].as_str().unwrap_or("").trim().to_string();
    if service_point.chars().count() > 60 {
        return Err("The table or service point is too long.".into());
    }
    let mut booking_id = payload["bookingId"].as_str().unwrap_or("").to_string();
    let mut room_id = payload["roomId"].as_str().unwrap_or("").to_string();
    let mut room_number = String::new();
    let mut guest_name = payload["guestName"].as_str().unwrap_or("").trim().to_string();
    if customer == "in_house" {
        if booking_id.is_empty() {
            return Err("An in-house order needs the guest's booking".into());
        }
        let bk: Option<(String, String, String)> = conn
            .query_row(
                "SELECT b.code, g.full_name, b.status FROM bookings b JOIN guests g ON g.id = b.guest_id
                 WHERE b.id = ?1 AND b.deleted_at IS NULL",
                params![booking_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((_code, name, status)) = bk else {
            return Err("Booking not found".into());
        };
        if status != "checked_in" {
            return Err("In-house orders attach to a checked-in guest; this booking is not checked in".into());
        }
        guest_name = name;
        if order_type == "room_service" {
            if room_id.is_empty() {
                return Err("A room-service order needs the guest's room".into());
            }
            let ok: Option<String> = conn
                .query_row(
                    "SELECT r.number FROM booking_rooms br JOIN rooms r ON r.id = br.room_id
                     WHERE br.booking_id = ?1 AND br.deleted_at IS NULL AND r.id = ?2",
                    params![booking_id, room_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some(number) = ok else {
                return Err("That room is not part of this booking".into());
            };
            if service_point.is_empty() {
                service_point = format!("Room {}", number);
            }
            room_number = number;
        }
    } else {
        // Walk-in: the booking and room fields never apply.
        booking_id.clear();
        room_id.clear();
    }
    let now = now_utc();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let yymm = chrono::Utc::now()
        .with_timezone(&chrono_tz::Africa::Lagos)
        .format("%y%m")
        .to_string();
    let mut docket_no = String::new();
    for attempt in 0..6u32 {
        let seq: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM pos_dockets WHERE division = ?1 AND docket_no LIKE ?2",
                params![division, format!("POS-{}-%", yymm)],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        docket_no = format!("POS-{}-{:03}", yymm, seq + 1 + attempt as i64);
        let clash: Option<String> = tx
            .query_row("SELECT id FROM pos_dockets WHERE docket_no = ?1", params![docket_no], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if clash.is_none() {
            break;
        }
        if attempt == 5 {
            return Err("Could not allocate a docket number; try again".into());
        }
    }
    let did = uuid_v7();
    tx.execute(
        "INSERT INTO pos_dockets (id, docket_no, division, customer_type, booking_id, order_type, room_id, room_number,
                                  guest_name, service_point, discount_pct, status, created_by, created_at, updated_at, rev, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 'open', ?11, ?12, ?12, 1, ?13)",
        params![
            did,
            docket_no,
            division,
            customer,
            if booking_id.is_empty() { None } else { Some(booking_id) },
            order_type,
            if room_id.is_empty() { None } else { Some(room_id) },
            room_number,
            guest_name,
            service_point,
            actor,
            now,
            node_id(&tx)
        ],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "pos.docket.create", "pos_docket", &did, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &did)?)
}

/// Add an item to an open docket. The same item merges into its existing
/// line rather than doubling rows. The item may be a menu item or an ad-hoc
/// line the desk types in (both v1 allowed).
pub fn pos_docket_item_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let docket_id = payload["docketId"].as_str().ok_or("Docket is required")?.to_string();
    let division = docket_division(conn, &docket_id)?;
    require_outlet(&role, &division)?;
    require_outlet_license(conn, &division, "add to the order", &role)?;
    let name = payload["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err("The item needs a name".into());
    }
    let unit = payload["unitKobo"].as_i64().unwrap_or(0);
    if unit <= 0 {
        return Err("The item needs a price above zero".into());
    }
    let qty = payload["qty"].as_i64().unwrap_or(1);
    if qty < 1 {
        return Err("Quantity must be at least one".into());
    }
    let menu_item_id = payload["menuItemId"].as_str().unwrap_or("").to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_open(&tx, &docket_id)?;
    // Item 9: the gate runs before any change, so a refused add leaves the
    // docket and the ledger exactly as they were.
    stock_gate(&tx, &menu_item_id, qty)?;
    let existing: Option<(String,)> = if menu_item_id.is_empty() {
        tx.query_row(
            "SELECT id FROM pos_docket_items WHERE docket_id = ?1 AND menu_item_id = '' AND name = ?2 AND unit_kobo = ?3 AND deleted_at IS NULL ORDER BY id DESC LIMIT 1",
            params![docket_id, name, unit],
            |r| Ok((r.get(0)?,)),
        )
        .optional()
        .map_err(|e| e.to_string())?
    } else {
        tx.query_row(
            "SELECT id FROM pos_docket_items WHERE docket_id = ?1 AND menu_item_id = ?2 AND deleted_at IS NULL LIMIT 1",
            params![docket_id, menu_item_id],
            |r| Ok((r.get(0)?,)),
        )
        .optional()
        .map_err(|e| e.to_string())?
    };
    if let Some((iid,)) = existing {
        tx.execute(
            "UPDATE pos_docket_items SET qty = qty + ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
            params![iid, qty, now_utc()],
        )
        .map_err(|e| e.to_string())?;
        iid
    } else {
        let iid = uuid_v7();
        tx.execute(
            "INSERT INTO pos_docket_items (id, docket_id, menu_item_id, name, unit_kobo, qty, updated_at, rev, origin_node)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
            params![iid, docket_id, menu_item_id, name, unit, qty, now_utc(), node_id(&tx)],
        )
        .map_err(|e| e.to_string())?;
        iid
    };
    recompute(&tx, &docket_id)?;
    refresh_status(&tx, &docket_id)?;
    audit(&tx, &actor, "pos.docket.item", "pos_docket", &docket_id, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &docket_id)?)
}

/// Set a line's quantity; zero removes the line.
pub fn pos_docket_item_set_qty_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let docket_id = payload["docketId"].as_str().ok_or("Docket is required")?.to_string();
    require_outlet(&role, &docket_division(conn, &docket_id)?)?;
    let item_id = payload["itemId"].as_str().ok_or("Item is required")?.to_string();
    let qty = payload["qty"].as_i64().unwrap_or(-1);
    if qty < 0 {
        return Err("Quantity must be zero or more".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_open(&tx, &docket_id)?;
    // Item 9: raising a line's count is an order for the extra pieces, so
    // the increase gates against what is still available. Lowering or
    // clearing a line releases its pieces straight back through the ledger.
    let line: Option<(String, i64, Option<String>)> = tx
        .query_row(
            "SELECT menu_item_id, qty, deleted_at FROM pos_docket_items WHERE id = ?1 AND docket_id = ?2",
            params![item_id, docket_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((menu_item_id, current_qty, deleted_at)) = line else {
        return Err("Item not found on this docket".into());
    };
    if qty > 0 && deleted_at.is_none() {
        stock_gate(&tx, &menu_item_id, qty - current_qty)?;
    }
    if qty == 0 {
        tx.execute(
            "UPDATE pos_docket_items SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE id = ?1 AND docket_id = ?3",
            params![item_id, now_utc(), docket_id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "UPDATE pos_docket_items SET qty = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1 AND docket_id = ?4",
            params![item_id, qty, now_utc(), docket_id],
        )
        .map_err(|e| e.to_string())?;
    }
    recompute(&tx, &docket_id)?;
    refresh_status(&tx, &docket_id)?;
    audit(&tx, &actor, "pos.docket.item", "pos_docket", &docket_id, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &docket_id)?)
}

/// Remove a line entirely (soft delete; the docket stays).
pub fn pos_docket_item_remove_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let docket_id = payload["docketId"].as_str().ok_or("Docket is required")?.to_string();
    require_outlet(&role, &docket_division(conn, &docket_id)?)?;
    let item_id = payload["itemId"].as_str().ok_or("Item is required")?.to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_open(&tx, &docket_id)?;
    tx.execute(
        "UPDATE pos_docket_items SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE id = ?1 AND docket_id = ?3",
        params![item_id, now_utc(), docket_id],
    )
    .map_err(|e| e.to_string())?;
    recompute(&tx, &docket_id)?;
    refresh_status(&tx, &docket_id)?;
    audit(&tx, &actor, "pos.docket.item", "pos_docket", &docket_id, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &docket_id)?)
}

/// Set the docket's percentage discount (whole percents, as v1's Discount
/// button did). The naira amount is derived server-side, never typed.
pub fn pos_docket_set_discount_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let docket_id = payload["docketId"].as_str().ok_or("Docket is required")?.to_string();
    require_outlet(&role, &docket_division(conn, &docket_id)?)?;
    let pct_f = payload["pct"].as_f64().unwrap_or(-1.0);
    if !(0.0..=100.0).contains(&pct_f) {
        return Err("Discount must be between 0 and 100 percent".into());
    }
    let pct = pct_f.round() as i64;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_open(&tx, &docket_id)?;
    tx.execute(
        "UPDATE pos_dockets SET discount_pct = ?2, updated_at = ?3, rev = rev + 1 WHERE id = ?1",
        params![docket_id, pct, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    recompute(&tx, &docket_id)?;
    refresh_status(&tx, &docket_id)?;
    audit(&tx, &actor, "pos.docket.discount", "pos_docket", &docket_id, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &docket_id)?)
}

/// Save the docket: totals recompute and, for in-house, the folio charge is
/// posted or re-posted. At least one item is required.
pub fn pos_docket_save_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    require_outlet(&role, &docket_division(conn, &id)?)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_open(&tx, &id)?;
    let items: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM pos_docket_items WHERE docket_id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if items == 0 {
        return Err("Add at least one item before saving".into());
    }
    recompute(&tx, &id)?;
    refresh_status(&tx, &id)?;
    post_charge(&tx, &id, &actor)?;
    audit(&tx, &actor, "pos.docket.save", "pos_docket", &id, "", None, None)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &id)?)
}

/// Void a docket (Administrator or Manager only, with a reason). Any posted
/// folio charge is reversed; payments already taken stay in the ledger for
/// the books to settle.
pub fn pos_docket_void_impl(conn: &mut Connection, id: String, reason: String, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &ADMIN_ROLES)?;
    let reason = reason.trim().to_string();
    if reason.is_empty() {
        return Err("A voided docket needs a reason".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let status: String = tx
        .query_row(
            "SELECT status FROM pos_dockets WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Docket not found")?;
    if status == "void" {
        return Err("This docket is already void".into());
    }
    reverse_charge(&tx, &id, &actor, &format!("POS docket voided: {}", reason))?;
    tx.execute(
        "UPDATE pos_dockets SET status = 'void', voided_at = ?2, voided_by = ?3, void_reason = ?4, updated_at = ?2, rev = rev + 1 WHERE id = ?1",
        params![id, now_utc(), actor, reason],
    )
    .map_err(|e| e.to_string())?;
    let after = json!({ "status": "void", "reason": reason });
    audit(&tx, &actor, "pos.docket.void", "pos_docket", &id, &reason, None, Some(&after))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &id)?)
}

/// Take a payment on an open docket: cash, point of sale or transfer. The
/// payment cannot exceed the balance due; the docket becomes paid when the
/// payments cover the total.
pub fn pos_payment_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let docket_id = payload["docketId"].as_str().ok_or("Docket is required")?.to_string();
    let division = docket_division(conn, &docket_id)?;
    require_outlet(&role, &division)?;
    require_outlet_license(conn, &division, "take payments", &role)?;
    let method = payload["method"].as_str().unwrap_or("").to_string();
    if method != "cash" && method != "pos" && method != "transfer" {
        return Err("Method must be Cash, Point of Sale or Transfer".into());
    }
    let amount = payload["amountKobo"].as_i64().unwrap_or(0);
    if amount <= 0 {
        return Err("Payment amount must be greater than zero".into());
    }
    let details = payload["details"].as_str().unwrap_or("").trim().to_string();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    ensure_open(&tx, &docket_id)?;
    let (total, already): (i64, i64) = tx
        .query_row(
            "SELECT d.total_kobo, (SELECT COALESCE(SUM(p.amount_kobo), 0) FROM pos_payments p WHERE p.docket_id = d.id AND p.deleted_at IS NULL)
             FROM pos_dockets d WHERE d.id = ?1",
            params![docket_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let due = (total - already).max(0);
    if amount > due {
        return Err(format!("Payment exceeds the balance due ({} remaining)", naira_str(due)));
    }
    let pid = uuid_v7();
    tx.execute(
        "INSERT INTO pos_payments (id, docket_id, method, amount_kobo, details, received_by, received_at, updated_at, rev, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 1, ?8)",
        params![pid, docket_id, method, amount, details, actor, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    refresh_status(&tx, &docket_id)?;
    audit(&tx, &actor, "pos.payment.add", "pos_docket", &docket_id, "", None, Some(&payload))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &docket_id)?)
}

/// Reverse a payment (Administrator or Manager only). The line is soft
/// deleted, never edited; the docket reopens when the payments no longer
/// cover the total.
pub fn pos_payment_delete_impl(conn: &mut Connection, id: String, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &ADMIN_ROLES)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let docket_id: String = tx
        .query_row(
            "SELECT docket_id FROM pos_payments WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Payment not found")?;
    tx.execute(
        "UPDATE pos_payments SET deleted_at = ?2, updated_at = ?2, rev = rev + 1 WHERE id = ?1",
        params![id, now_utc()],
    )
    .map_err(|e| e.to_string())?;
    refresh_status(&tx, &docket_id)?;
    audit(&tx, &actor, "pos.payment.reverse", "pos_payment", &id, "", None, None)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(docket_json(conn, &docket_id)?)
}

/// The dockets for the Records tab: division, status and Lagos-day filters,
/// each row carrying its item count and the money already taken.
pub fn pos_dockets_list_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    // The records stay inside the outlet (correction list #4 item 4): a
    // service role lists only its own divisions' dockets, a division
    // outside its outlets is refused, and the desk sees everything.
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let division = payload["division"].as_str().unwrap_or("");
    let (div_a, div_b) = division_slots(record_outlets(&role).as_deref(), division)?;
    let status = payload["status"].as_str().unwrap_or("");
    let from = payload["from"].as_str().unwrap_or("");
    let to = payload["to"].as_str().unwrap_or("");
    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.docket_no, d.division, d.customer_type, d.order_type, d.room_number, d.guest_name,
                    d.status, d.discount_pct, d.subtotal_kobo, d.discount_kobo, d.total_kobo, d.created_by,
                    d.created_at, COALESCE(d.paid_at, ''), d.void_reason,
                    (SELECT COUNT(*) FROM pos_docket_items i WHERE i.docket_id = d.id AND i.deleted_at IS NULL),
                    (SELECT COALESCE(SUM(p.amount_kobo), 0) FROM pos_payments p WHERE p.docket_id = d.id AND p.deleted_at IS NULL)
             FROM pos_dockets d
             WHERE d.deleted_at IS NULL AND (?1 = '' OR d.division = ?1 OR d.division = ?2) AND (?3 = '' OR d.status = ?3)
               AND (?3 = '' OR date(d.created_at, '+1 hours') >= ?4) AND (?5 = '' OR date(d.created_at, '+1 hours') <= ?5)
             ORDER BY d.created_at DESC LIMIT 500",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![div_a, div_b, status, from, to], |r| {
            let total: i64 = r.get(11)?;
            let paid: i64 = r.get(17)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?, "docketNo": r.get::<_, String>(1)?,
                "division": r.get::<_, String>(2)?, "customerType": r.get::<_, String>(3)?,
                "orderType": r.get::<_, String>(4)?, "roomNumber": r.get::<_, String>(5)?,
                "guestName": r.get::<_, String>(6)?, "status": r.get::<_, String>(7)?,
                "discountPct": r.get::<_, i64>(8)?, "subtotalKobo": r.get::<_, i64>(9)?,
                "discountKobo": r.get::<_, i64>(10)?, "totalKobo": total,
                "createdBy": r.get::<_, String>(12)?, "createdAt": r.get::<_, String>(13)?,
                "paidAt": r.get::<_, String>(14)?, "voidReason": r.get::<_, String>(15)?,
                "itemCount": r.get::<_, i64>(16)?, "paidKobo": paid,
                "dueKobo": (total - paid).max(0),
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

/// The payments for the Records tab, the same filters.
pub fn pos_payments_list_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    // The payments stay inside the outlet too (correction list #4 item 4).
    let actor = require_session(conn, &token, &POS_ROLES)?;
    let role = actor_role(conn, &actor)?;
    let division = payload["division"].as_str().unwrap_or("");
    let (div_a, div_b) = division_slots(record_outlets(&role).as_deref(), division)?;
    let from = payload["from"].as_str().unwrap_or("");
    let to = payload["to"].as_str().unwrap_or("");
    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.docket_id, d.docket_no, d.division, p.method, p.amount_kobo, p.details, p.received_by, p.received_at
             FROM pos_payments p JOIN pos_dockets d ON d.id = p.docket_id
             WHERE p.deleted_at IS NULL AND (?1 = '' OR d.division = ?1 OR d.division = ?2)
               AND (?2 = '' OR date(p.received_at, '+1 hours') >= ?3) AND (?4 = '' OR date(p.received_at, '+1 hours') <= ?4)
             ORDER BY p.received_at DESC LIMIT 500",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![div_a, div_b, from, to], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "docketId": r.get::<_, String>(1)?,
                "docketNo": r.get::<_, String>(2)?, "division": r.get::<_, String>(3)?,
                "method": r.get::<_, String>(4)?, "amountKobo": r.get::<_, i64>(5)?,
                "details": r.get::<_, String>(6)?, "receivedBy": r.get::<_, String>(7)?,
                "receivedAt": r.get::<_, String>(8)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}

/// The checked-in guests and their rooms, the service points a room-service
/// order can be attached to.
pub fn pos_service_points_impl(conn: &Connection) -> CmdResult<Value> {
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, g.full_name, r.id, r.number
             FROM bookings b JOIN guests g ON g.id = b.guest_id
             JOIN booking_rooms br ON br.booking_id = b.id AND br.deleted_at IS NULL
             JOIN rooms r ON r.id = br.room_id
             WHERE b.status = 'checked_in' AND b.deleted_at IS NULL
             ORDER BY r.number LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "bookingId": r.get::<_, String>(0)?, "code": r.get::<_, String>(1)?,
                "guestName": r.get::<_, String>(2)?, "roomId": r.get::<_, String>(3)?,
                "roomNumber": r.get::<_, String>(4)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| e.to_string())?);
    }
    Ok(Value::Array(out))
}
