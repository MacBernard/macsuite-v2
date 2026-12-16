//! Accounting (proposal 3.4): the money the hotel spends and the monthly
//! profit-and-loss statement, exactly as v1's Accounting screens worked.
//! Every amount is integer kobo; every subtotal is server arithmetic, never
//! float (Benedict's financial standard). A month is a Lagos calendar month,
//! matching how the desk lives.

use crate::db::{audit, lagos_today, node_id, now_utc, require_session, uuid_v7};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// The desk can read the books; only a manager posts to them.
const VIEW_ROLES: [&str; 2] = ["Manager", "Reception"];
const POST_ROLES: [&str; 1] = ["Manager"];

/// v1's departments, carried over verbatim so the books read the same way.
pub const DEPARTMENTS: [&str; 8] = [
    "Food & Beverage",
    "Front Desk",
    "Housekeeping",
    "Maintenance",
    "Management",
    "Security",
    "Accounting",
    "Electricity/Water",
];

/// v1's expenditure categories, carried over verbatim.
pub const CATEGORIES: [&str; 10] = [
    "Fuel Expense",
    "Building Expense",
    "Utilities (Water/Electricity)",
    "Staff Salaries",
    "Other Expense",
    "Internet Expense",
    "Cleaning Materials",
    "Security",
    "Refunds",
    "Taxes",
];

/// v1's units for quantities, carried over verbatim.
pub const UNITS: [&str; 11] = [
    "Litre", "Bag", "Kg", "Roll", "Pail", "Carton", "Cyl", "Crate", "Basket", "Bucket", "Box",
];

/// The month a timestamp belongs to, in Lagos. Payments and charges are
/// stored as UTC ISO instants; a 00:30 Lagos payment is 23:30 UTC the day
/// before, so the day (and therefore the month) must shift to Lagos.
fn lagos_month_of(instant: &str) -> String {
    let lagos = chrono::FixedOffset::east_opt(3600).expect("Lagos is UTC+1");
    chrono::DateTime::parse_from_rfc3339(instant)
        .map(|dt| dt.with_timezone(&lagos).format("%Y-%m").to_string())
        .unwrap_or_else(|_| instant.chars().take(7).collect())
}

fn month_param(payload: &Value) -> String {
    let m = payload["month"].as_str().unwrap_or("").trim().to_string();
    if !m.is_empty() {
        if chrono::NaiveDate::parse_from_str(&format!("{}-01", m), "%Y-%m-%d").is_err() {
            return String::new(); // caller turns this into the error below
        }
        return m;
    }
    lagos_today().chars().take(7).collect()
}

/// Post one expenditure entry with its line items. The subtotal of every
/// line and the entry total are computed here, in integer kobo, so the
/// client can never post an arithmetic that disagrees with the books.

pub fn expenditure_add_impl(conn: &mut Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let actor = require_session(&conn, &token, &POST_ROLES)?;
    let day = {
        let d = payload["day"].as_str().unwrap_or("").trim().to_string();
        let d = if d.is_empty() { lagos_today() } else { d };
        chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
            .map_err(|_| "Date posted must be YYYY-MM-DD".to_string())?;
        d
    };
    let month = month_param(&json!({ "month": payload["month"].as_str().unwrap_or("") }));
    let _ = month; // the day is authoritative; months are derived from it
    let department = payload["department"].as_str().unwrap_or("").trim().to_string();
    if !DEPARTMENTS.contains(&department.as_str()) {
        return Err(format!("Department must be one of: {}", DEPARTMENTS.join(", ")));
    }
    let category = payload["category"].as_str().unwrap_or("").trim().to_string();
    if !CATEGORIES.contains(&category.as_str()) {
        return Err(format!("Category must be one of: {}", CATEGORIES.join(", ")));
    }
    let description = payload["description"].as_str().unwrap_or("").trim().to_string();
    let approved_by = payload["approvedBy"].as_str().unwrap_or("").trim().to_string();
    let empty = Vec::new();
    let items = payload["items"].as_array().unwrap_or(&empty);
    if items.is_empty() {
        return Err("At least one line item is required".into());
    }
    let mut lines: Vec<Value> = Vec::new();
    let mut total_kobo: i64 = 0;
    for it in items {
        let line_desc = it["description"].as_str().unwrap_or("").trim().to_string();
        if line_desc.is_empty() {
            return Err("Every line item needs a description".into());
        }
        let unit = it["unit"].as_str().unwrap_or("").trim().to_string();
        if !UNITS.contains(&unit.as_str()) {
            return Err(format!("Unit must be one of: {}", UNITS.join(", ")));
        }
        let qty = it["qty"].as_i64().unwrap_or(0);
        if qty <= 0 {
            return Err("Quantity must be a whole number greater than zero".into());
        }
        let unit_cost = it["unitCostKobo"].as_i64().unwrap_or(-1);
        if unit_cost < 0 {
            return Err("Unit cost must be zero or more".into());
        }
        let subtotal = qty
            .checked_mul(unit_cost)
            .ok_or_else(|| "Amount is too large".to_string())?;
        total_kobo = total_kobo
            .checked_add(subtotal)
            .ok_or_else(|| "Amount is too large".to_string())?;
        lines.push(json!({
            "description": line_desc, "unit": unit, "qty": qty,
            "unitCostKobo": unit_cost, "subtotalKobo": subtotal
        }));
    }
    if total_kobo <= 0 {
        return Err("The expenditure total must be greater than zero".into());
    }

    let id = uuid_v7();
    let posted_by = actor;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO expenditures (id, day, department, category, description, items, total_kobo, posted_by, approved_by, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,?11)",
        params![
            id, day, department, category, description,
            serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into()),
            total_kobo, posted_by, approved_by, now_utc(), node_id(&tx)
        ],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &posted_by,
        "expenditure.add",
        "expenditure",
        &id,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id, "totalKobo": total_kobo }))
}

/// The month's expenditure ledger, with its totals by category and
/// department (v1's Monthly Expenditure screen).

pub fn expenditure_list_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let _actor = require_session(&conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    if month.is_empty() {
        return Err("Month must be YYYY-MM".into());
    }
    let like = format!("{}-%", month);
    let mut stmt = conn
        .prepare(
            "SELECT id, day, department, category, description, items, total_kobo, posted_by, approved_by, created_at
             FROM expenditures WHERE deleted_at IS NULL AND day LIKE ?1
             ORDER BY day DESC, created_at DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![like], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let mut total_kobo: i64 = 0;
    let mut by_category: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut by_department: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for row in mapped {
        let (id, day, department, category, description, items_raw, kobo, posted_by, approved_by, created_at) =
            row.map_err(|e| e.to_string())?;
        total_kobo += kobo;
        *by_category.entry(category.clone()).or_insert(0) += kobo;
        *by_department.entry(department.clone()).or_insert(0) += kobo;
        let items: Value = serde_json::from_str(&items_raw).unwrap_or_else(|_| json!([]));
        entries.push(json!({
            "id": id, "day": day, "department": department, "category": category,
            "description": description, "items": items, "totalKobo": kobo,
            "postedBy": posted_by, "approvedBy": approved_by, "createdAt": created_at
        }));
    }
    let cats: Vec<Value> = by_category
        .into_iter()
        .map(|(c, k)| json!({ "category": c, "kobo": k }))
        .collect();
    let deps: Vec<Value> = by_department
        .into_iter()
        .map(|(d, k)| json!({ "department": d, "kobo": k }))
        .collect();
    Ok(json!({
        "month": month, "entries": entries, "totalKobo": total_kobo,
        "byCategory": cats, "byDepartment": deps
    }))
}

/// The month's profit-and-loss statement (v1's P&L screen): revenue by
/// division from the booking calendar and the posted charges, departmental
/// expenses from the expenditure ledger, deposits by method from the
/// payments ledger, and the profit the month left.

pub fn profit_and_loss_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let _actor = require_session(&conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    if month.is_empty() {
        return Err("Month must be YYYY-MM".into());
    }
    let like = format!("{}-%", month);

    // Room revenue: every night a paying stay held a room this month,
   // at that stay's nightly rate less its nightly discount. Counting
    // nights from the booking calendar keeps extended and moved stays
    // in the month they were actually sold.
    let (room_kobo, nights_sold): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(br.rate_kobo - b.discount_per_night_kobo), 0), COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1",
            params![like],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;

    // The other divisions post through charges; each belongs to the Lagos
    // month it was posted in.
    let mut charges: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut cstmt = conn
        .prepare(
            "SELECT c.category, c.amount_kobo, COALESCE(NULLIF(c.created_at, ''), c.updated_at)
             FROM charges c
             JOIN bookings b ON b.id = c.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             WHERE c.deleted_at IS NULL",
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
            *charges.entry(category).or_insert(0) += amount;
        }
    }
    let restaurant = *charges.get("restaurant").unwrap_or(&0);
    let bar = *charges.get("bar").unwrap_or(&0);
    let laundry = *charges.get("laundry").unwrap_or(&0);
    let other_charges = *charges.get("other").unwrap_or(&0);

    // Income from other sources and credit sales are not tracked in v2
    // yet: the statement shows them as an honest zero, never a guess.
    let other_income: i64 = 0;
    let credit_sales: i64 = 0;
    let net_revenue = room_kobo + restaurant + bar + laundry + other_charges + other_income - credit_sales;

    // Departmental expenses from the expenditure ledger.
    let mut by_department: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut estmt = conn
        .prepare(
            "SELECT department, total_kobo FROM expenditures
             WHERE deleted_at IS NULL AND day LIKE ?1",
        )
        .map_err(|e| e.to_string())?;
    let emapped = estmt
        .query_map(params![like], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    for row in emapped {
        let (department, kobo) = row.map_err(|e| e.to_string())?;
        *by_department.entry(department).or_insert(0) += kobo;
    }
    let total_expenditure: i64 = by_department.values().sum();
    let departments: Vec<Value> = by_department
        .into_iter()
        .map(|(d, k)| json!({ "department": d, "kobo": k }))
        .collect();

    // Money the desk handled this month, by method, Lagos days.
    let mut deposits: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut payouts_kobo: i64 = 0;
    let mut pstmt = conn
        .prepare("SELECT category, method, amount_kobo, paid_at FROM payments")
        .map_err(|e| e.to_string())?;
    let pmapped = pstmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in pmapped {
        let (category, method, amount, paid_at) = row.map_err(|e| e.to_string())?;
        if lagos_month_of(&paid_at) != month {
            continue;
        }
        if category == "deposit" {
            *deposits.entry(method).or_insert(0) += amount;
        } else if category == "payout" {
            payouts_kobo += amount;
        }
    }
    let cash = *deposits.get("cash").unwrap_or(&0);
    let pos = *deposits.get("pos").unwrap_or(&0);
    let transfer = *deposits.get("transfer").unwrap_or(&0);
    let deposits_total = cash + pos + transfer;

    let profit = net_revenue - total_expenditure;
    Ok(json!({
        "month": month,
        "revenue": {
            "roomKobo": room_kobo, "restaurantKobo": restaurant, "barKobo": bar,
            "laundryKobo": laundry, "otherChargesKobo": other_charges,
            "otherIncomeKobo": other_income, "creditSalesKobo": credit_sales,
            "netKobo": net_revenue
        },
        "nightsSold": nights_sold,
        "adrKobo": if nights_sold > 0 { room_kobo / nights_sold } else { 0 },
        "expenses": { "byDepartment": departments, "totalKobo": total_expenditure },
        "profitKobo": profit,
        "deposits": { "cashKobo": cash, "posKobo": pos, "transferKobo": transfer, "totalKobo": deposits_total },
        "payoutsKobo": payouts_kobo
    }))
}

/// v1's Daily, Monthly and Yearly reports: every deposit the desk received
/// and every payout it paid back, grouped the way v1's report cards were.
/// Daily groups the anchor month's Lagos days (newest first), Monthly is the
/// anchor month itself, Yearly the anchor year. Each group carries its own
/// Deposit, Payout and Balance totals (Balance = Deposit - Payout, as v1's
/// reports carried them), and every subtotal is integer kobo computed here,
/// never in the client. The grouping runs in Lagos time, matching how the
/// desk lives.

pub fn reports_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let _actor = require_session(&conn, &token, &VIEW_ROLES)?;
    let period = payload["period"].as_str().unwrap_or("daily").trim().to_string();
    if !matches!(period.as_str(), "daily" | "monthly" | "yearly") {
        return Err("Period must be daily, monthly or yearly".into());
    }
    let anchor = month_param(&payload);

    let lagos = chrono::FixedOffset::east_opt(3600).expect("Lagos is UTC+1");
    let lagos_day = |paid_at: &str| -> String {
        chrono::DateTime::parse_from_rfc3339(paid_at)
            .map(|dt| dt.with_timezone(&lagos).format("%Y-%m-%d").to_string())
            .unwrap_or_else(|_| paid_at.chars().take(10).collect())
    };

    let mut stmt = conn
        .prepare(
            "SELECT p.category, p.method, p.amount_kobo, p.details, p.paid_at, p.recorded_by,
                    g.full_name, b.code
             FROM payments p
             JOIN bookings b ON b.id = p.booking_id AND b.deleted_at IS NULL
             JOIN guests g ON g.id = b.guest_id
             ORDER BY p.paid_at, p.id",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
                r.get::<_, String>(6)?, r.get::<_, String>(7)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    // One group per Lagos day, month or year, keys sorted ascending; the
    // frontend renders them newest first, as v1's report lists did.
    let mut groups: std::collections::BTreeMap<String, (Vec<Value>, i64, i64)> =
        std::collections::BTreeMap::new();
    for row in mapped {
        let (category, method, amount, details, paid_at, recorded_by, guest, code) =
            row.map_err(|e| e.to_string())?;
        let day = lagos_day(&paid_at);
        let (key, in_scope): (String, bool) = match period.as_str() {
            "daily" => (day.clone(), day[..7] == anchor),
            "monthly" => (lagos_month_of(&paid_at), lagos_month_of(&paid_at) == anchor),
            _ => {
                let year = day.chars().take(4).collect::<String>();
                let anchor_year = anchor.chars().take(4).collect::<String>();
                (year.clone(), year == anchor_year)
            }
        };
        if !in_scope {
            continue;
        }
        let entry = groups.entry(key).or_insert_with(|| (Vec::new(), 0, 0));
        match category.as_str() {
            "deposit" => entry.1 += amount,
            "payout" => entry.2 += amount,
            _ => {}
        }
        entry.0.push(json!({
            "paidAt": paid_at, "day": day, "guest": guest, "code": code,
            "category": category, "method": method, "details": details,
            "amountKobo": amount, "receivedBy": recorded_by
        }));
    }

    let mut out = Vec::new();
    let mut total_deposit: i64 = 0;
    let mut total_payout: i64 = 0;
    for (key, (rows, deposit, payout)) in groups.into_iter().rev() {
        total_deposit += deposit;
        total_payout += payout;
        out.push(json!({
            "key": key, "rows": rows,
            "depositKobo": deposit, "payoutKobo": payout, "balanceKobo": deposit - payout
        }));
    }
    Ok(json!({
        "period": period, "anchor": anchor, "groups": out,
        "totalDepositKobo": total_deposit, "totalPayoutKobo": total_payout,
        "totalBalanceKobo": total_deposit - total_payout
    }))
}
