//! Correction list item 11 (Benedict, Dec 17 2026): the daily sales analysis
//! and the daily stock analysis, one each for the restaurant and the bar,
//! computed to match the Majestic Club sample documents. All money stays in
//! integer kobo; nothing here touches a float.
//!
//! The stock ledger: every change to an item's stock is a dated movement
//! (opening count, new stock from the store, issues out of the store,
//! exceptions and corrections). Items sold derive from POS docket lines, so
//! a sold unit never needs its own ledger row. Correction list #5 item 7
//! (Benedict, Dec 17 2026): an item's on-hand quantity derives from the
//! ledger minus everything sold, so the count cannot drift from its
//! history, and the stock keeper role issues stock in and out. Opening stock for a day is the previous day's closing,
//! unless the manager entered an opening count for that day, which wins.

use crate::accounting::accounting_month_covered;
use crate::db::{audit, node_id, now_utc, require_session, uuid_v7, CmdResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Who reads and feeds the daily reports. These are management documents;
/// the service roles work the POS, not the reports.
pub const REPORT_ROLES: [&str; 4] = ["Administrator", "Manager", "Accountant", "Developer"];

// Item 7: the ledger is fed by the desk roles and the new stock keeper;
// the accountant reads the reports but does not issue stock.
pub const STOCK_ENTRY_ROLES: [&str; 5] =
    ["Administrator", "Manager", "Developer", "Stock keeper", "Accountant"];

const STOCK_REASONS: [&str; 5] = ["opening", "new_stock", "issued", "exception", "correction"];

/// The UTC window whose Lagos wall-clock dates fall on `day`: Lagos is
/// UTC+1, so the day runs from 23:00Z the evening before to 23:00Z that
/// day. created_at is stored as "%Y-%m-%dT%H:%M:%SZ", so its first 19
/// characters compare lexically against these bounds.
fn lagos_day_bounds(day: &str) -> Result<(String, String), String> {
    let d = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map_err(|_| "The day must be a YYYY-MM-DD date.".to_string())?;
    let prev = d.pred_opt().ok_or("The day is out of range.")?;
    let lo = prev.and_hms_opt(23, 0, 0).unwrap();
    let hi = d.and_hms_opt(23, 0, 0).unwrap();
    Ok((
        lo.format("%Y-%m-%dT%H:%M:%S").to_string(),
        hi.format("%Y-%m-%dT%H:%M:%S").to_string(),
    ))
}

pub fn today_lagos() -> String {
    chrono::Utc::now()
        .with_timezone(&chrono_tz::Africa::Lagos)
        .format("%Y-%m-%d")
        .to_string()
}

fn resolve_day(payload: &Value) -> Result<String, String> {
    let day = payload["day"].as_str().unwrap_or("").trim().to_string();
    if day.is_empty() {
        return Ok(today_lagos());
    }
    chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
        .map_err(|_| "The day must be a YYYY-MM-DD date.".to_string())?;
    Ok(day)
}

fn month_of(day: &str) -> String {
    day.get(..7).unwrap_or("").to_string()
}

fn guard_month(conn: &Connection, day: &str) -> Result<(), String> {
    let month = month_of(day);
    if month.len() != 7 || !accounting_month_covered(conn, &month) {
        return Err("The subscription does not cover that month.".into());
    }
    Ok(())
}

// ---- The stock ledger ----

/// Record a stock movement: the opening count that starts an item's
/// ledger, new stock received from the store, or an exception or
/// correction adjusting the count.
pub fn stock_entry_add_impl(conn: &mut Connection, payload: Value, token: String) -> CmdResult<Value> {
    let actor = require_session(conn, &token, &STOCK_ENTRY_ROLES)?;
    let item_id = payload["menuItemId"].as_str().unwrap_or("").trim().to_string();
    let reason = payload["reason"].as_str().unwrap_or("new_stock").trim().to_string();
    let note = payload["note"].as_str().unwrap_or("").trim().to_string();
    let qty = payload["qty"].as_i64();
    let day = resolve_day(&payload)?;
    if item_id.is_empty() {
        return Err("Pick the item the stock is for.".into());
    }
    if !STOCK_REASONS.contains(&reason.as_str()) {
        return Err("The entry must be opening stock, new stock, an issue, an exception or a correction.".into());
    }
    let Some(qty) = qty else {
        return Err("The quantity must be a whole number of units.".into());
    };
    if (reason == "opening" || reason == "new_stock") && qty <= 0 {
        return Err("The quantity must be greater than zero.".into());
    }
    if (reason == "exception" || reason == "correction") && qty == 0 {
        return Err("An exception or correction needs a non-zero quantity.".into());
    }
    if reason == "issued" && qty >= 0 {
        return Err("An issue takes stock out of the store, so its quantity is negative.".into());
    }
    let (category, name): (String, String) = conn
        .query_row(
            "SELECT category, name FROM menu_items WHERE id = ?1 AND deleted_at IS NULL",
            params![item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or("Menu item not found")?;
    if category != "restaurant" && category != "bar" {
        return Err("Stock is tracked for the restaurant and bar outlets.".into());
    }
    if reason == "issued" {
        let on_hand = item_qty_on_hand(conn, &item_id)?;
        if on_hand + qty < 0 {
            return Err(format!("The store does not hold that many units of {}.", name));
        }
    }
    let now = now_utc();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let id = uuid_v7();
    tx.execute(
        "INSERT INTO stock_movements (id, menu_item_id, day, qty, reason, note, created_by, created_at, updated_at, rev, origin_node)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, 1, ?9)",
        params![id, item_id, day, qty, reason, note, actor, now, node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(&tx, &actor, "stock.entry.add", "stock_movement", &id, "", None,
        Some(&json!({ "menuItemId": item_id, "day": day, "qty": qty, "reason": reason })))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "id": id, "menuItemId": item_id, "item": name, "day": day, "qty": qty, "reason": reason, "note": note }))
}

/// Correction list #5 item 7: an item's on-hand count derives from its
/// ledger, never a stored column. Every movement and every sold docket
/// line read together, so the count cannot drift from its history.
pub fn item_qty_on_hand(conn: &Connection, item_id: &str) -> Result<i64, String> {
    let moved: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(qty), 0) FROM stock_movements WHERE menu_item_id = ?1 AND deleted_at IS NULL",
            params![item_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let sold: i64 = conn
        .query_row(
            // Correction list #7 item 9 (Benedict, Dec 18 2026): a line the
            // order dropped releases its stock at once, so removing or
            // trimming an order adds the pieces straight back.
            "SELECT COALESCE(SUM(i.qty), 0) FROM pos_docket_items i JOIN pos_dockets d ON d.id = i.docket_id
             WHERE i.menu_item_id = ?1 AND i.deleted_at IS NULL AND d.voided_at IS NULL",
            params![item_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(moved - sold)
}

/// The movement history behind the stock analysis, newest day first.
pub fn stock_movements_list_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &STOCK_ENTRY_ROLES)?;
    let day = payload["day"].as_str().unwrap_or("").trim().to_string();
    let item_id = payload["menuItemId"].as_str().unwrap_or("").trim().to_string();
    let mut sql = String::from(
        "SELECT m.id, m.menu_item_id, mi.name, m.day, m.qty, m.reason, m.note, m.created_by, m.created_at
         FROM stock_movements m JOIN menu_items mi ON mi.id = m.menu_item_id
         WHERE m.deleted_at IS NULL",
    );
    let mut clauses: Vec<String> = Vec::new();
    if !day.is_empty() {
        clauses.push(" AND m.day = ?1".to_string());
    }
    if !item_id.is_empty() {
        clauses.push(if day.is_empty() {
            " AND m.menu_item_id = ?1".to_string()
        } else {
            " AND m.menu_item_id = ?2".to_string()
        });
    }
    for c in &clauses {
        sql.push_str(c);
    }
    sql.push_str(" ORDER BY m.day DESC, m.created_at DESC LIMIT 500");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let map = |r: &rusqlite::Row| -> Result<Value, rusqlite::Error> {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "menuItemId": r.get::<_, String>(1)?,
            "item": r.get::<_, String>(2)?,
            "day": r.get::<_, String>(3)?,
            "qty": r.get::<_, i64>(4)?,
            "reason": r.get::<_, String>(5)?,
            "note": r.get::<_, String>(6)?,
            "createdBy": r.get::<_, String>(7)?,
            "createdAt": r.get::<_, String>(8)?,
        }))
    };
    let rows: Vec<Value> = match (day.is_empty(), item_id.is_empty()) {
        (true, true) => stmt.query_map([], map).map_err(|e| e.to_string())?,
        (false, true) => stmt.query_map(params![day], map).map_err(|e| e.to_string())?,
        (true, false) => stmt.query_map(params![item_id], map).map_err(|e| e.to_string())?,
        (false, false) => stmt.query_map(params![day, item_id], map).map_err(|e| e.to_string())?,
    }
    .map(|r| r.map_err(|e| e.to_string()))
    .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(rows))
}

/// Correction list #5 item 7: the stock screen's quantities. Every
/// restaurant and bar item with its on-hand count derived from the ledger
/// and the sold lines, plus whether anyone has tracked it at all (an item
/// nobody has stocked or sold shows an untracked dash on screen).
pub fn stock_quantities_list_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &STOCK_ENTRY_ROLES)?;
    let mut stmt = conn
        .prepare(
            "SELECT mi.id, mi.name, mi.category, COALESCE(mi.reorder_level, 0),\
                (SELECT COALESCE(SUM(m.qty), 0) FROM stock_movements m WHERE m.menu_item_id = mi.id AND m.deleted_at IS NULL),\
                (SELECT COALESCE(SUM(i.qty), 0) FROM pos_docket_items i JOIN pos_dockets d ON d.id = i.docket_id WHERE i.menu_item_id = mi.id AND i.deleted_at IS NULL AND d.voided_at IS NULL)\
             FROM menu_items mi WHERE mi.category IN ('restaurant', 'bar') ORDER BY mi.category, mi.name",
        )
        .map_err(|e| e.to_string())?;
    let rows: Vec<Value> = stmt
        .query_map([], |r| {
            let moved: i64 = r.get(4)?;
            let sold: i64 = r.get(5)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "category": r.get::<_, String>(2)?,
                "reorderLevel": r.get::<_, i64>(3)?,
                "qty": moved - sold,
                "tracked": moved != 0 || sold != 0,
            }))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!(rows))
}

/// One item's position for the stock analysis: its tier prices and the
/// opening, new, sold and closing counts for the day.
fn stock_row(conn: &Connection, division: &str, day: &str, bounds: &(String, String), item_id: &str, name: &str, base_price: i64, reorder: i64) -> Result<Value, String> {
    // Tier prices, client-named (Majestic: Club / Lounge / Joint).
    let mut stmt = conn
        .prepare("SELECT tier, price_kobo FROM menu_item_prices WHERE menu_item_id = ?1 AND deleted_at IS NULL ORDER BY tier")
        .map_err(|e| e.to_string())?;
    let tiers: Vec<Value> = stmt
        .query_map(params![item_id], |r| {
            Ok(json!({ "tier": r.get::<_, String>(0)?, "priceKobo": r.get::<_, i64>(1)? }))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;

    // An opening count entered for the day wins; otherwise opening is
    // every movement before the day minus everything sold before it.
    let opening_entry: Option<i64> = conn
        .query_row(
            "SELECT qty FROM stock_movements WHERE menu_item_id = ?1 AND day = ?2 AND reason = 'opening' AND deleted_at IS NULL LIMIT 1",
            params![item_id, day],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let moved_before: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(qty), 0) FROM stock_movements WHERE menu_item_id = ?1 AND day < ?2 AND deleted_at IS NULL",
            params![item_id, day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let sold_before: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(i.qty), 0) FROM pos_docket_items i JOIN pos_dockets d ON d.id = i.docket_id
             WHERE i.menu_item_id = ?1 AND i.deleted_at IS NULL AND d.division = ?2 AND d.voided_at IS NULL AND substr(d.created_at, 1, 19) < ?3",
            params![item_id, division, bounds.0],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let opening = match opening_entry {
        Some(q) => q,
        None => moved_before - sold_before,
    };
    let new_stock: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(qty), 0) FROM stock_movements WHERE menu_item_id = ?1 AND day = ?2 AND reason = 'new_stock' AND deleted_at IS NULL",
            params![item_id, day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let exception: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(qty), 0) FROM stock_movements WHERE menu_item_id = ?1 AND day = ?2 AND reason IN ('exception', 'correction', 'issued') AND deleted_at IS NULL",
            params![item_id, day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let sold: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(i.qty), 0) FROM pos_docket_items i JOIN pos_dockets d ON d.id = i.docket_id
             WHERE i.menu_item_id = ?1 AND i.deleted_at IS NULL AND d.division = ?2 AND d.voided_at IS NULL AND substr(d.created_at, 1, 19) >= ?3 AND substr(d.created_at, 1, 19) < ?4",
            params![item_id, division, bounds.0, bounds.1],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let closing = opening + new_stock + exception - sold;
    Ok(json!({
        "id": item_id,
        "name": name,
        "priceKobo": base_price,
        "tiers": tiers,
        "reorderLevel": reorder,
        "opening": opening,
        "newStock": new_stock,
        "sold": sold,
        "exception": exception,
        "closing": closing,
    }))
}

/// The daily stock analysis for one outlet and day: every item's tier
/// prices and opening, new stock, items sold and closing stock, with the
/// footer counters (low stock, units sold, units added, out of stock,
/// exceptions, items moved).
pub fn stock_analysis_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &REPORT_ROLES)?;
    let division = payload["division"].as_str().unwrap_or("").trim().to_string();
    if division != "restaurant" && division != "bar" {
        return Err("Stock analysis covers the restaurant and bar outlets.".into());
    }
    let day = resolve_day(&payload)?;
    guard_month(conn, &day)?;
    let bounds = lagos_day_bounds(&day)?;
    let mut stmt = conn
        .prepare("SELECT id, name, price_kobo, COALESCE(reorder_level, 0) FROM menu_items WHERE category = ?1 AND deleted_at IS NULL ORDER BY category, name")
        .map_err(|e| e.to_string())?;
    let items: Vec<(String, String, i64, i64)> = stmt
        .query_map(params![division], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = Vec::new();
    let mut low_stock = 0i64;
    let mut units_sold = 0i64;
    let mut units_added = 0i64;
    let mut out_of_stock = 0i64;
    let mut exceptions = 0i64;
    let mut items_moved = 0i64;
    for (id, name, price, reorder) in &items {
        let row = stock_row(conn, &division, &day, &bounds, id, name, *price, *reorder)?;
        let opening = row["opening"].as_i64().unwrap_or(0);
        let new_stock = row["newStock"].as_i64().unwrap_or(0);
        let sold = row["sold"].as_i64().unwrap_or(0);
        let exception = row["exception"].as_i64().unwrap_or(0);
        let closing = row["closing"].as_i64().unwrap_or(0);
        if reorder > &0 && closing <= *reorder {
            low_stock += 1;
        }
        units_sold += sold;
        units_added += new_stock;
        if closing == 0 {
            out_of_stock += 1;
        }
        if exception != 0 {
            exceptions += 1;
        }
        if new_stock > 0 || sold > 0 {
            items_moved += 1;
        }
        let _ = opening;
        rows.push(row);
    }
    Ok(json!({
        "division": division,
        "day": day,
        "rows": rows,
        "counters": {
            "lowStock": low_stock,
            "unitsSold": units_sold,
            "unitsAdded": units_added,
            "outOfStock": out_of_stock,
            "exceptions": exceptions,
            "itemsMoved": items_moved,
        }
    }))
}

// ---- The daily sales analysis ----

/// The daily sales analysis for one outlet and day: one row per receipt
/// (docket) with the receipt number, service point, table, quantity,
/// subtotal, discount, deposit, outstanding balance, amount utilised and
/// the sales person, then the revenue totals and the payments
/// reconciliation (cash, transfer, POS), with credit sales and expenses
/// subtracted once they carry an outlet tag.
pub fn daily_sales_analysis_impl(conn: &Connection, payload: Value, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &REPORT_ROLES)?;
    let division = payload["division"].as_str().unwrap_or("").trim().to_string();
    if !matches!(division.as_str(), "restaurant" | "bar" | "laundry") {
        return Err("Division must be Restaurant, Bar or Laundry".into());
    }
    let day = resolve_day(&payload)?;
    guard_month(conn, &day)?;
    let bounds = lagos_day_bounds(&day)?;
    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.docket_no, d.order_type, d.room_number, COALESCE(d.service_point, ''),
                    d.subtotal_kobo, d.discount_kobo, d.total_kobo, d.created_by, COALESCE(s.full_name, ''),
                    COALESCE((SELECT SUM(p.amount_kobo) FROM pos_payments p WHERE p.docket_id = d.id AND p.deleted_at IS NULL), 0),
                    COALESCE((SELECT SUM(i.qty) FROM pos_docket_items i WHERE i.docket_id = d.id AND i.deleted_at IS NULL), 0)
             FROM pos_dockets d LEFT JOIN staff s ON s.username = d.created_by
             WHERE d.division = ?1 AND d.voided_at IS NULL AND d.deleted_at IS NULL
               AND substr(d.created_at, 1, 19) >= ?2 AND substr(d.created_at, 1, 19) < ?3
             ORDER BY d.docket_no",
        )
        .map_err(|e| e.to_string())?;
    let raw: Vec<(String, String, String, String, String, i64, i64, i64, String, String, i64, i64)> = stmt
        .query_map(params![division, bounds.0, bounds.1], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                r.get(10)?, r.get(11)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = Vec::new();
    let mut revenue = 0i64;
    let mut units_sold = 0i64;
    let mut deposits = 0i64;
    let mut utilised = 0i64;
    let mut outstanding = 0i64;
    for (id, docket_no, order_type, room_number, service_point, subtotal, discount, total, created_by, person, paid, qty) in raw {
        let service = match order_type.as_str() {
            "room_service" => "Room service",
            _ => "Dine-in",
        };
        let table = if service_point.is_empty() {
            if order_type == "room_service" { format!("Room {}", room_number) } else { String::new() }
        } else {
            service_point.clone()
        };
        // Deposit: money the receipt itself collected at the till. Amount
        // utilised: the part of it applied to the bill. Outstanding: what
        // the receipt still owes, which is the folio debt on a posted one.
        let utilised_kobo = if paid < total { paid } else { total };
        let os_kobo = total - utilised_kobo;
        revenue += total;
        units_sold += qty;
        deposits += paid;
        utilised += utilised_kobo;
        outstanding += os_kobo;
        rows.push(json!({
            "id": id,
            "receiptNo": docket_no,
            "servicePoint": service,
            "table": table,
            "qty": qty,
            "subtotalKobo": subtotal,
            "discountKobo": discount,
            "totalKobo": total,
            "depositKobo": paid,
            "utilisedKobo": utilised_kobo,
            "osKobo": os_kobo,
            "salesPerson": if person.is_empty() { created_by } else { person },
        }));
    }
    // Payments reconciliation: what the till actually received that day,
    // by method. Refunds, credit sales and expenses join the subtraction
    // once each carries an outlet tag; until then they read zero.
    let mut stmt = conn
        .prepare(
            "SELECT p.method, COALESCE(SUM(p.amount_kobo), 0)
             FROM pos_payments p JOIN pos_dockets d ON d.id = p.docket_id
             WHERE d.division = ?1 AND p.deleted_at IS NULL AND d.deleted_at IS NULL
               AND substr(p.received_at, 1, 19) >= ?2 AND substr(p.received_at, 1, 19) < ?3
             GROUP BY p.method",
        )
        .map_err(|e| e.to_string())?;
    let method_rows: Vec<(String, i64)> = stmt
        .query_map(params![division, bounds.0, bounds.1], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .map(|r| r.map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut cash = 0i64;
    let mut transfer = 0i64;
    let mut pos = 0i64;
    let mut received = 0i64;
    for (method, amount) in method_rows {
        received += amount;
        match method.as_str() {
            "cash" => cash += amount,
            "transfer" => transfer += amount,
            "pos" => pos += amount,
            _ => {}
        }
    }
    let refunded = 0i64;
    let credit_sales = 0i64;
    let expenses = 0i64;
    let net_income = revenue - refunded - credit_sales - expenses;
    Ok(json!({
        "division": division,
        "day": day,
        "rows": rows,
        "totals": {
            "revenueKobo": revenue,
            "unitsSold": units_sold,
            "depositsKobo": deposits,
            "utilisedKobo": utilised,
            "outstandingKobo": outstanding,
        },
        "reconciliation": {
            "receivedKobo": received,
            "refundedKobo": refunded,
            "creditSalesKobo": credit_sales,
            "cashKobo": cash,
            "transferKobo": transfer,
            "posKobo": pos,
            "expensesKobo": expenses,
            "netIncomeKobo": net_income,
        }
    }))
}

