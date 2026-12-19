//! Accounting (proposal 3.4): the money the hotel spends and the monthly
//! profit-and-loss statement, exactly as v1's Accounting screens worked.
//! Every amount is integer kobo; every subtotal is server arithmetic, never
//! float (Benedict's financial standard). A month is a Lagos calendar month,
//! matching how the desk lives.

use crate::db::{audit, lagos_today, node_id, now_utc, require_session, uuid_v7};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// Benedict's privilege map (Dec 16 2026): the desk stops at the payment
/// records; the accountant reads the books and posts to them, beside the
/// manager. A receptionist reads no ledger.
const VIEW_ROLES: [&str; 2] = ["Manager", "Accountant"];
const POST_ROLES: [&str; 2] = ["Manager", "Accountant"];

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


/// The Lagos day a timestamp belongs to. Payments, charges and check-ins are
/// stored as UTC ISO instants; a 00:30 Lagos event is 23:30 UTC the day
/// before, so the daily reports must shift to Lagos.
fn lagos_day_of(instant: &str) -> String {
    let lagos = chrono::FixedOffset::east_opt(3600).expect("Lagos is UTC+1");
    chrono::DateTime::parse_from_rfc3339(instant)
        .map(|dt| dt.with_timezone(&lagos).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| instant.chars().take(10).collect())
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


/// ---- The accounting subscription gate (Benedict's correction item 2,
/// Dec 16 2026): month-level licensing, aligned to v1's ModSubscription
/// (Benedict's VBA, read Dec 16 2026). A license's period runs from the
/// day it was accepted (Lagos) to its expiry, empty meaning perpetual.
/// The section gate follows v1's IsModuleActive: only the current active
/// subscription opens Accounting. Month coverage follows v1's
/// IsMonthCovered: ANY accepted license naming `accounting` whose period
/// overlaps the month covers it, so a month an older license paid for
/// stays open after a newer one begins. ----

/// The accounting subscription as (start day, expiry or empty), read off
/// the newest accepted license whose modules name `accounting`. None when
/// the hotel has never accepted one.
fn accounting_subscription(conn: &Connection) -> Option<(String, String)> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT accepted_at, expires_at FROM licenses WHERE active = 1 AND (',' || modules || ',') LIKE '%,accounting,%' ORDER BY accepted_at DESC, id DESC LIMIT 1",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .optional()
    .ok()
    .flatten()
    .map(|(accepted_at, expires_at)| (lagos_day_of(&accepted_at), expires_at))
}

/// Is the subscription active today: accepted on or before today and not
/// past its expiry.
pub fn accounting_subscription_active(conn: &Connection) -> bool {
    let Some((start, expiry)) = accounting_subscription(conn) else { return false; };
    let Ok(start) = chrono::NaiveDate::parse_from_str(&start, "%Y-%m-%d") else { return false; };
    let Ok(today) = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d") else { return false; };
    if start > today {
        return false;
    }
    if expiry.is_empty() {
        return true;
    }
    chrono::NaiveDate::parse_from_str(&expiry, "%Y-%m-%d")
        .map(|e| e >= today)
        .unwrap_or(false)
}

/// Is a YYYY-MM month covered: ANY accepted accounting license's period
/// overlaps that month (v1's IsMonthCovered reads every subscription row,
/// past and current, not just the newest). Correction Dec 17 (item 6):
/// licensing is softened to month-level, so there is no subscription-active
/// precheck here: a month an expired license once covered stays covered,
/// and only adding new records and uncovered months still check the
/// current subscription (accounting_subscription_active).
pub fn accounting_month_covered(conn: &Connection, month: &str) -> bool {
    let Ok(first) = chrono::NaiveDate::parse_from_str(&format!("{}-01", month), "%Y-%m-%d") else { return false; };
    let (y, m) = (chrono::Datelike::year(&first), chrono::Datelike::month(&first));
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let Some(last) = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).and_then(|d| d.pred_opt()) else { return false; };
    let Ok(mut stmt) = conn.prepare(
        "SELECT accepted_at, expires_at FROM licenses WHERE (',' || modules || ',') LIKE '%,accounting,%'",
    ) else { return false; };
    let Ok(rows) = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    }) else { return false; };
    for row in rows {
        let Ok((accepted_at, expiry)) = row else { continue };
        let Ok(start) = chrono::NaiveDate::parse_from_str(&lagos_day_of(&accepted_at), "%Y-%m-%d") else { continue };
        if start > last {
            continue;
        }
        if expiry.is_empty() {
            return true;
        }
        if let Ok(e) = chrono::NaiveDate::parse_from_str(&expiry, "%Y-%m-%d") {
            if e >= first {
                return true;
            }
        }
    }
    false
}

/// v1's GetLastAccessibleDate: the sales analysis opens the last covered
/// month at or before the requested one when the requested month is not
/// covered. Walks back month by month (bounded at 48) for the first month
/// the subscription covers; empty when nothing is covered.
pub fn accounting_last_covered_month(conn: &Connection, month: &str) -> String {
    let Ok(mut first) = chrono::NaiveDate::parse_from_str(&format!("{}-01", month), "%Y-%m-%d") else { return String::new(); };
    for _ in 0..48 {
        let m = format!("{}-{:02}", chrono::Datelike::year(&first), chrono::Datelike::month(&first));
        if accounting_month_covered(conn, &m) {
            return m;
        }
        let (y, mo) = (chrono::Datelike::year(&first), chrono::Datelike::month(&first));
        first = if mo == 1 {
            match chrono::NaiveDate::from_ymd_opt(y - 1, 12, 1) { Some(d) => d, None => return String::new() }
        } else {
            match chrono::NaiveDate::from_ymd_opt(y, mo - 1, 1) { Some(d) => d, None => return String::new() }
        };
    }
    String::new()
}

/// v1's ShowGracePeriodNotice: the last-day renewal warning. True only
/// while the active accounting subscription expires today (Lagos) and the
/// subscription is not perpetual.
pub fn accounting_grace_today(conn: &Connection) -> bool {
    if !accounting_subscription_active(conn) {
        return false;
    }
    match accounting_subscription(conn) {
        Some((_, expiry)) => !expiry.is_empty() && expiry == lagos_today(),
        None => false,
    }
}

/// The gate read the frontend works from: whether the accounting
/// subscription is active, which months of the month's year it covers, and
/// whether the current month is covered (the New expenditure rule).
pub fn accounting_gate_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    require_session(conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    if month.is_empty() {
        return Err("Month must be YYYY-MM".into());
    }
    let year: String = month.chars().take(4).collect();
    let active = accounting_subscription_active(conn);
    let mut months: Vec<String> = Vec::new();
    if active {
        for m in 1..=12 {
            let mm = format!("{}-{:02}", year, m);
            if accounting_month_covered(conn, &mm) {
                months.push(mm);
            }
        }
    }
    let current = lagos_today().chars().take(7).collect::<String>();
    // v1's GetLastAccessibleDate: the month the sales analysis opens, the
    // requested month itself when covered, otherwise the last covered
    // month at or before it (empty when nothing is covered).
    let sales_month = if months.contains(&month) {
        month.clone()
    } else {
        accounting_last_covered_month(conn, &month)
    };
    // v1's ShowGracePeriodNotice: the last-day renewal warning fires only
    // on the day the active subscription expires.
    let grace_today = accounting_grace_today(conn);
    Ok(json!({
        "active": active,
        "month": month,
        "covered": months.contains(&month),
        "year": year,
        "months": months,
        "currentMonth": current,
        "currentCovered": accounting_month_covered(conn, &current),
        "salesMonth": sales_month,
        "graceToday": grace_today
    }))
}

/// The refusal every gated command carries, Benedict's own warning wording.
fn subscription_error() -> String {
    "The subscription does not cover that month.".to_string()
}

/// The refusal for adding new records without a current subscription
/// (correction Dec 17, item 6): a month an expired license once covered
/// stays viewable, but nothing new posts into the books until renewal.
fn subscription_inactive_error() -> String {
    "The subscription is not active. Renew it to add new records.".to_string()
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
    // Correction Dec 17 (item 6): adding a new record needs a CURRENT
    // subscription, even into a month an expired license once covered.
    if !accounting_subscription_active(conn) {
        return Err(subscription_inactive_error());
    }
    // Correction item 2: a new expenditure posts only into a month the
    // subscription covers.
    let day_month: String = day.chars().take(7).collect();
    if !accounting_month_covered(conn, &day_month) {
        return Err(subscription_error());
    }
    // The incurred date (audit stage 5, Benedict's decision Dec 16 2026):
    // the month the cost belongs to. Empty means incurred the day it was
    // posted, which is v1's behaviour, so existing screens keep working.
    let incurred_date = {
        let d = payload["incurredDate"].as_str().unwrap_or("").trim().to_string();
        if d.is_empty() {
            day.clone()
        } else {
            chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                .map_err(|_| "Incurred date must be YYYY-MM-DD".to_string())?;
            d
        }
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
        "INSERT INTO expenditures (id, day, incurred_date, department, category, description, items, total_kobo, posted_by, approved_by, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11,?12)",
        params![
            id, day, incurred_date, department, category, description,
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
            "SELECT id, day, incurred_date, department, category, description, items, total_kobo, posted_by, approved_by, created_at
             FROM expenditures WHERE deleted_at IS NULL AND day LIKE ?1
             ORDER BY day DESC, created_at DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![like], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
                r.get::<_, String>(6)?, r.get::<_, i64>(7)?, r.get::<_, String>(8)?,
                r.get::<_, String>(9)?, r.get::<_, String>(10)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let mut total_kobo: i64 = 0;
    let mut by_category: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut by_department: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for row in mapped {
        let (id, day, incurred_date, department, category, description, items_raw, kobo, posted_by, approved_by, created_at) =
            row.map_err(|e| e.to_string())?;
        total_kobo += kobo;
        *by_category.entry(category.clone()).or_insert(0) += kobo;
        *by_department.entry(department.clone()).or_insert(0) += kobo;
        let items: Value = serde_json::from_str(&items_raw).unwrap_or_else(|_| json!([]));
        entries.push(json!({
            "id": id, "day": day, "incurredDate": incurred_date,
            "department": department, "category": category,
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


/// Credit sales (audit stage 6, Fo's design under Benedict's Dec 16 2026
/// decision): a sale posted on credit to an organisation, settled later
/// through collections. The books stay report-level like v1: no journals;
/// the statement reads these ledgers directly. A credit sale reduces the
/// month's earned revenue, and a collection is money the desk actually
/// received.

pub fn credit_sale_add_impl(conn: &mut Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let actor = require_session(&conn, &token, &POST_ROLES)?;
    let organisation = payload["organisation"].as_str().unwrap_or("").trim().to_string();
    if organisation.is_empty() {
        return Err("Organisation is required".into());
    }
    let description = payload["description"].as_str().unwrap_or("").trim().to_string();
    let amount = payload["amountKobo"].as_i64().unwrap_or(0);
    if amount <= 0 {
        return Err("Amount must be greater than zero".into());
    }
    let day = {
        let d = payload["day"].as_str().unwrap_or("").trim().to_string();
        let d = if d.is_empty() { lagos_today() } else { d };
        chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
            .map_err(|_| "Date must be YYYY-MM-DD".to_string())?;
        d
    };
    // Correction Dec 17 (item 6): adding a new record needs a CURRENT
    // subscription, even into a month an expired license once covered.
    if !accounting_subscription_active(conn) {
        return Err(subscription_inactive_error());
    }
    // Correction item 2: a credit sale posts only into a month the
    // subscription covers.
    let day_month: String = day.chars().take(7).collect();
    if !accounting_month_covered(conn, &day_month) {
        return Err(subscription_error());
    }
    let id = uuid_v7();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO credit_sales (id, organisation, description, amount_kobo, day, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?6,?7)",
        params![id, organisation, description, amount, day, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "credit_sale.add",
        "credit_sale",
        &id,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id }))
}

pub fn credit_sale_list_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let _actor = require_session(&conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    if month.is_empty() {
        return Err("Month must be YYYY-MM".into());
    }
    let like = format!("{}-%", month);
    let mut stmt = conn
        .prepare(
            "SELECT s.id, s.organisation, s.description, s.amount_kobo, s.day,
                    COALESCE((SELECT SUM(c.amount_kobo) FROM credit_collections c WHERE c.sale_id = s.id AND c.deleted_at IS NULL), 0)
             FROM credit_sales s
             WHERE s.deleted_at IS NULL AND s.day LIKE ?1
             ORDER BY s.day DESC, s.created_at DESC, s.id DESC",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![like], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let mut sales_kobo: i64 = 0;
    let mut collected_kobo: i64 = 0;
    for row in mapped {
        let (id, organisation, description, amount, day, collected) = row.map_err(|e| e.to_string())?;
        sales_kobo += amount;
        collected_kobo += collected;
        entries.push(json!({
            "id": id, "organisation": organisation, "description": description,
            "amountKobo": amount, "day": day, "collectedKobo": collected,
            "outstandingKobo": amount - collected
        }));
    }
    Ok(json!({
        "month": month, "entries": entries,
        "salesKobo": sales_kobo, "collectedKobo": collected_kobo,
        "outstandingKobo": sales_kobo - collected_kobo
    }))
}

pub fn credit_collection_add_impl(conn: &mut Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let actor = require_session(&conn, &token, &POST_ROLES)?;
    let sale_id = payload["saleId"].as_str().unwrap_or("").trim().to_string();
    if sale_id.is_empty() {
        return Err("A credit sale is required".into());
    }
    let amount = payload["amountKobo"].as_i64().unwrap_or(0);
    if amount <= 0 {
        return Err("Amount must be greater than zero".into());
    }
    let method = payload["method"].as_str().unwrap_or("cash").trim().to_string();
    if !["cash", "pos", "transfer"].contains(&method.as_str()) {
        return Err("Method must be cash, pos or transfer".into());
    }
    let day = {
        let d = payload["day"].as_str().unwrap_or("").trim().to_string();
        let d = if d.is_empty() { lagos_today() } else { d };
        chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
            .map_err(|_| "Date must be YYYY-MM-DD".to_string())?;
        d
    };
    let total: i64 = conn
        .query_row(
            "SELECT amount_kobo FROM credit_sales WHERE id = ?1 AND deleted_at IS NULL",
            params![sale_id],
            |r| r.get(0),
        )
        .map_err(|_| "Credit sale not found".to_string())?;
    let collected: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM credit_collections WHERE sale_id = ?1 AND deleted_at IS NULL",
            params![sale_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if amount > total - collected {
        return Err("Collection is more than the sale's outstanding balance".into());
    }
    let id = uuid_v7();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO credit_collections (id, sale_id, amount_kobo, method, day, created_at, updated_at, origin_node)
         VALUES (?1,?2,?3,?4,?5,?6,?6,?7)",
        params![id, sale_id, amount, method, day, now_utc(), node_id(&tx)],
    )
    .map_err(|e| e.to_string())?;
    audit(
        &tx,
        &actor,
        "credit_collection.add",
        "credit_collection",
        &id,
        payload["reason"].as_str().unwrap_or(""),
        None,
        Some(&payload),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "id": id }))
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
    // Correction item 2: the statement opens only for months the
    // subscription covers; an uncovered month shows the warning instead.
    if !accounting_month_covered(conn, &month) {
        return Err(subscription_error());
    }
    pnl_statement_impl(conn, &month)
}

/// The statement body without the subscription gate: the year view builds
/// every month's card from it, so the gate lives on the public command
/// only.
fn pnl_statement_impl(conn: &Connection, month: &str) -> crate::db::CmdResult<Value> {
    let like = format!("{}-%", month);

    // Room revenue: every night a paying stay held a room this month,
   // at that stay's nightly rate less its nightly discount. Counting
    // nights from the booking calendar keeps extended and moved stays
    // in the month they were actually sold.
    // VAT-exempt nights charge the net (billing rule 7), so the month's
    // room revenue splits: the gross the guests pay, and the non-exempt
    // part that actually carries VAT for the extraction below.
    let mut room_kobo: i64 = 0;
    let mut room_exempt_kobo: i64 = 0;
    let mut nights_sold: i64 = 0;
    let mut rstmt = conn
        .prepare(
            "SELECT br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt, COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1
             GROUP BY br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt",
        )
        .map_err(|e| e.to_string())?;
    for row in rstmt
        .query_map(params![like], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(|e| e.to_string())?
    {
        let (rate, discount, exempt, count) = row.map_err(|e| e.to_string())?;
        let charge = count * crate::billing::room_night_charge_kobo(rate, discount, exempt != 0);
        nights_sold += count;
        room_kobo += charge;
        if exempt != 0 {
            room_exempt_kobo += charge;
        }
    }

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

    // Income from other sources is not tracked in v2 yet: the statement
    // shows it as an honest zero, never a guess.
    let other_income: i64 = 0;
    // Credit sales (audit stage 6): posted credit sales reduce the month's
    // earned revenue, exactly as v1's statement read them.
    let credit_sales: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM credit_sales WHERE deleted_at IS NULL AND day LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // Collections (audit stage 6): money the desk actually received on
    // credit sales this month, beside the deposits.
    let collections_kobo: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM credit_collections WHERE deleted_at IS NULL AND day LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // Forfeited deposits (audit stage 7): money kept when a booked guest
    // never arrived by the arrival date's 12:00 checkout. The desk decided
    // it, so it is the hotel's earned revenue.
    let forfeited_kobo: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM payments WHERE category = 'deposit' AND forfeited_day != '' AND deleted_at IS NULL AND forfeited_day LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // VAT-out (audit stage 4, Benedict's decision Dec 16 2026): room rates
    // are VAT-inclusive, so the tax inside the room revenue is not
    // earnings. The taxable total follows the billing module's rule (room
    // charges only, pending owner question 8.3(1)), and VAT is extracted
    // by the same integer division the folio uses, never a fresh guess.
    // Only the non-exempt part of the room revenue carries VAT; the exempt
    // nights are already net and pass through whole.
    let taxable = crate::billing::taxable_total_kobo(room_kobo - room_exempt_kobo, restaurant, laundry, other_charges);
    let (vat_kobo, non_exempt_net) = crate::billing::vat_extract_kobo(taxable.max(0));
    let room_net = non_exempt_net + room_exempt_kobo;
    let net_revenue = room_net + restaurant + bar + laundry + other_charges + other_income + forfeited_kobo - credit_sales;

    // Departmental expenses from the expenditure ledger.
    let mut by_department: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut estmt = conn
        .prepare(
            "SELECT department, total_kobo FROM expenditures
             WHERE deleted_at IS NULL AND COALESCE(NULLIF(incurred_date, ''), day) LIKE ?1",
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
        .prepare("SELECT category, method, amount_kobo, paid_at FROM payments WHERE deleted_at IS NULL")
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
            "otherIncomeKobo": other_income, "creditSalesKobo": credit_sales, "forfeitedKobo": forfeited_kobo,
            "vatKobo": vat_kobo,
            "netKobo": net_revenue
        },
        "nightsSold": nights_sold,
        "adrKobo": if nights_sold > 0 { room_kobo / nights_sold } else { 0 },
        "expenses": { "byDepartment": departments, "totalKobo": total_expenditure },
        "profitKobo": profit,
        "deposits": { "cashKobo": cash, "posKobo": pos, "transferKobo": transfer, "totalKobo": deposits_total, "collectionsKobo": collections_kobo },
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


/// The year's profit-and-loss in v1's shape: one summary card per Lagos
/// month, each carrying the nights sold, the month's revenue (gross),
/// expenditure, profit, and the money the desk received net of refunds.
/// Every card reads the same books as its monthly statement, so a card and
/// the statement it opens can never disagree. Total received is deposits
/// less refunds, the same arithmetic the daily sales analysis uses.

pub fn profit_and_loss_year_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    require_session(&conn, &token, &VIEW_ROLES)?;
    let year = payload["year"].as_str().map(|s| s.trim().to_string()).unwrap_or_default();
    let year = if year.is_empty() {
        lagos_today().chars().take(4).collect::<String>()
    } else {
        year
    };
    if chrono::NaiveDate::parse_from_str(&format!("{}-01-01", year), "%Y-%m-%d").is_err() {
        return Err("Year must be YYYY".into());
    }
    let mut months: Vec<Value> = Vec::new();
    for m in 1..=12 {
        let month = format!("{}-{:02}", year, m);
        let statement = pnl_statement_impl(conn, &month)?;
        let deposits_total = statement["deposits"]["totalKobo"].as_i64().unwrap_or(0);
        let payouts = statement["payoutsKobo"].as_i64().unwrap_or(0);
        months.push(json!({
            "month": month,
            "nightsSold": statement["nightsSold"].as_i64().unwrap_or(0),
            "revenueKobo": statement["revenue"]["netKobo"].as_i64().unwrap_or(0),
            "vatKobo": statement["revenue"]["vatKobo"].as_i64().unwrap_or(0),
            "expenditureKobo": statement["expenses"]["totalKobo"].as_i64().unwrap_or(0),
            "profitKobo": statement["profitKobo"].as_i64().unwrap_or(0),
            "depositsKobo": deposits_total,
            "collectionsKobo": statement["deposits"]["collectionsKobo"].as_i64().unwrap_or(0),
            "refundsKobo": payouts,
            "totalReceivedKobo": deposits_total - payouts + statement["deposits"]["collectionsKobo"].as_i64().unwrap_or(0),
            "adrKobo": statement["adrKobo"].as_i64().unwrap_or(0)
        }));
    }
    Ok(json!({ "year": year, "months": months }))
}


/// The reconciliation panel (new in v2, beyond v1): the ledgers re-counted
/// beside the figures the reports show, so one wrong posting cannot sail
/// through the books unnoticed. The ledger sums are computed here straight
/// from the tables, never copied from another report, so if a report's
/// window logic ever drifts from how the desk actually books things, the
/// panel shows the gap instead of two screens quietly disagreeing. The
/// earned-against-cash bridge explains, per month, why money received and
/// revenue earned are different numbers by design: deposits for future
/// stays and folios not yet settled sit between them.
pub fn accounting_reconciliation_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    require_session(&conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    let month = if month.is_empty() {
        lagos_today().chars().take(7).collect::<String>()
    } else {
        month
    };
    if month.len() != 7 || month.as_bytes()[4] != b'-' {
        return Err("Month must be YYYY-MM".into());
    }
    let like = format!("{}-%", month);

    // Ledger 1: the expenditure ledger, exactly as it is written down.
    let exp_ledger: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_kobo), 0) FROM expenditures
             WHERE deleted_at IS NULL AND day LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    // Ledger 2: the payments ledger, every kobo the desk took in and paid
    // back in the month, with no join that could quietly drop a row. A
    // deleted payment is gone money: it counts in no figure, the rule the
    // charges, expenditure and collections ledgers here already follow
    // (audit fix 4, Benedict, Dec 19 2026).
    let mut deposits_ledger: i64 = 0;
    let mut payouts_ledger: i64 = 0;
    let mut pstmt = conn
        .prepare("SELECT category, amount_kobo, paid_at FROM payments WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    let pmapped = pstmt
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?;
    for row in pmapped {
        let (category, amount, paid_at) = row.map_err(|e| e.to_string())?;
        if lagos_month_of(&paid_at) != month {
            continue;
        }
        if category == "deposit" {
            deposits_ledger += amount;
        } else if category == "payout" {
            payouts_ledger += amount;
        }
    }
    let cash_ledger = deposits_ledger - payouts_ledger;

    // Ledger 3: the charges ledger, the non-room revenue the folios posted
    // this month on stays that were not cancelled.
    let mut charges_ledger: i64 = 0;
    let mut cstmt = conn
        .prepare(
            "SELECT c.amount_kobo, COALESCE(NULLIF(c.created_at, ''), c.updated_at)
             FROM charges c
             JOIN bookings b ON b.id = c.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             WHERE c.deleted_at IS NULL",
        )
        .map_err(|e| e.to_string())?;
    let cmapped = cstmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    for row in cmapped {
        let (amount, when) = row.map_err(|e| e.to_string())?;
        if lagos_month_of(&when) == month {
            charges_ledger += amount;
        }
    }

    // Ledger 4: the nights ledger, every night a paying stay held a room.
    let nights_ledger: i64 = conn
        .query_row(
            "SELECT COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    // The collections ledger: money received on credit sales this month.
    let coll_ledger: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM credit_collections WHERE deleted_at IS NULL AND day LIKE ?1",
            params![like],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    // The reports to check against, read through the reports themselves.
    let statement = profit_and_loss_impl(conn, json!({ "month": month }), token.clone())?;
    let exp_report = statement["expenses"]["totalKobo"].as_i64().unwrap_or(0);
    let dep_report = statement["deposits"]["totalKobo"].as_i64().unwrap_or(0);
    let payouts_report = statement["payoutsKobo"].as_i64().unwrap_or(0);
    let received_report = dep_report - payouts_report;
    let rev_report = statement["revenue"]["netKobo"].as_i64().unwrap_or(0);
    let nonroom_report = statement["revenue"]["restaurantKobo"].as_i64().unwrap_or(0)
        + statement["revenue"]["barKobo"].as_i64().unwrap_or(0)
        + statement["revenue"]["laundryKobo"].as_i64().unwrap_or(0)
        + statement["revenue"]["otherChargesKobo"].as_i64().unwrap_or(0);
    let nights_report = statement["nightsSold"].as_i64().unwrap_or(0);
    let coll_report = statement["deposits"]["collectionsKobo"].as_i64().unwrap_or(0);
    let report_book = reports_impl(conn, json!({ "period": "monthly", "month": month }), token.clone())?;
    let book_report = report_book["totalBalanceKobo"].as_i64().unwrap_or(0);

    let check = |name: &str, kind: &str, ledger: i64, report: i64| {
        json!({
            "name": name, "kind": kind,
            "ledger": ledger, "report": report,
            "gap": ledger - report, "ok": ledger == report
        })
    };

    Ok(json!({
        "month": month,
        "checks": [
            check("Expenditure ledger vs the profit card", "kobo", exp_ledger, exp_report),
            check("Payments ledger vs money received", "kobo", cash_ledger, received_report),
            check("Payments ledger vs the deposit report", "kobo", cash_ledger, book_report),
            check("Charges ledger vs non-room revenue", "kobo", charges_ledger, nonroom_report),
            check("Nights ledger vs nights sold", "count", nights_ledger, nights_report),
            check("Collections ledger vs money received on credit", "kobo", coll_ledger, coll_report)
        ],
        "bridge": {
            "revenueKobo": rev_report,
            "creditSalesKobo": statement["revenue"]["creditSalesKobo"].as_i64().unwrap_or(0),
            "cashReceivedKobo": received_report + coll_report,
            "differenceKobo": received_report + coll_report - rev_report,
            "note": "Earned revenue counts the nights sold and the charges posted in the month, net of credit sales. Cash received counts what the desk actually collected: deposits less refunds, plus collections on credit sales. Deposits taken for future stays and folios not yet settled make the two differ by design; a difference here is normal, but it should always be explainable."
        }
    }))
}

/// The Accounting tab's KPIs (v1's KPIs screen) in one read: the house
/// tonight as room statuses for the occupancy bar and the room-status pie,
/// the month's bookings by source with the average per day, the month's
/// transactions and posted orders, and the ADR line month by month across
/// the year. Every figure comes from the same ledgers the reports read;
/// nothing here is estimated.

// Benedict's correction item 7 (Dec 16 2026): the KPIs occupancy bar becomes
// a vertical column chart of the DAILY occupancy rate over the last 30 days.
// Each day reads the same definition the Occupancy tonight tile uses: a room
// is occupied that night when a checked-in stay holds it, over the hotel's
// rooms, in integer basis points. Nothing is estimated: a day with no stays
// reads 0, and today's column equals the tile.
pub fn accounting_kpis_occupancy_days_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let _ = payload;
    require_session(&conn, &token, &VIEW_ROLES)?;
    let total_rooms: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM rooms WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let today = chrono::NaiveDate::parse_from_str(&crate::db::lagos_today(), "%Y-%m-%d")
        .map_err(|e| e.to_string())?;
    let mut days: Vec<Value> = Vec::new();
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
        days.push(json!({ "day": day, "occupied": occupied, "totalRooms": total_rooms, "rateBp": rate_bp }));
    }
    Ok(json!({ "days": days }))
}

pub fn accounting_kpis_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    require_session(&conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    if month.is_empty() {
        return Err("Month must be YYYY-MM".into());
    }
    let like = format!("{}-%", month);
    let dash = crate::db::dashboard_stats_impl(conn)?;
    let total_rooms = dash["totalRooms"].as_i64().unwrap_or(0);
    let occupied = dash["occupied"].as_i64().unwrap_or(0);
    let out_of_order = dash["outOfOrder"].as_i64().unwrap_or(0);
    let vacant = (total_rooms - occupied - out_of_order).max(0);

    // Bookings by source, counted by the nights a booking sold in the
    // month, the same definition the P&L uses for room revenue.
    let mut by_source: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut bstmt = conn
        .prepare(
            "SELECT b.source, COUNT(DISTINCT b.id)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1
             GROUP BY b.source",
        )
        .map_err(|e| e.to_string())?;
    let bmapped = bstmt
        .query_map(params![like], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    for row in bmapped {
        let (source, count) = row.map_err(|e| e.to_string())?;
        by_source.insert(source, count);
    }
    let bookings_total: i64 = by_source.values().sum();

    // The month's length, for the average-per-day figure.
    let (y, m) = month.split_once('-').map(|(a, b)| (a.parse::<i32>().unwrap_or(0), b.parse::<u32>().unwrap_or(1))).unwrap_or((0, 1));
    let days: i64 = match (chrono::NaiveDate::from_ymd_opt(y, m, 1), if m == 12 {
        chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1)
    } else {
        chrono::NaiveDate::from_ymd_opt(y, m + 1, 1)
    }) {
        (Some(first), Some(next)) => (next - first).num_days() as i64,
        _ => 30,
    };
    let per_day_bp = if days > 0 { bookings_total * 10_000 / days } else { 0 };
    let sources: Vec<Value> = by_source
        .into_iter()
        .map(|(src, count)| json!({ "source": src, "count": count }))
        .collect();

    // Transactions: every payment the desk handled this month, deposits
    // against refunds. Orders: every charge posted to a stay this month.
    let mut txn_count: i64 = 0;
    let mut received: i64 = 0;
    let mut refunded: i64 = 0;
    let mut pstmt = conn
        .prepare("SELECT category, amount_kobo, paid_at FROM payments WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    let pmapped = pstmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    for row in pmapped {
        let (category, amount, paid_at) = row.map_err(|e| e.to_string())?;
        if lagos_month_of(&paid_at) != month {
            continue;
        }
        txn_count += 1;
        if category == "payout" {
            refunded += amount;
        } else {
            received += amount;
        }
    }
    let mut order_count: i64 = 0;
    let mut charges_kobo: i64 = 0;
    let mut cstmt = conn
        .prepare(
            "SELECT amount_kobo, COALESCE(NULLIF(created_at, ''), updated_at) FROM charges",
        )
        .map_err(|e| e.to_string())?;
    let cmapped = cstmt
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    for row in cmapped {
        let (amount, when) = row.map_err(|e| e.to_string())?;
        if lagos_month_of(&when) == month {
            order_count += 1;
            charges_kobo += amount;
        }
    }

    // The ADR line across the year, straight off the P&L's month cards.
    let year: String = month.chars().take(4).collect();
    let pnl_year = profit_and_loss_year_impl(conn, json!({ "year": year }), token.clone())?;
    let adr_by_month: Vec<Value> = pnl_year["months"]
        .as_array()
        .map(|cards| {
            cards
                .iter()
                .map(|c| json!({ "month": c["month"].clone(), "adrKobo": c["adrKobo"].as_i64().unwrap_or(0) }))
                .collect()
        })
        .unwrap_or_default();

    Ok(json!({
        "month": month,
        "rooms": { "totalRooms": total_rooms, "occupied": occupied, "vacant": vacant, "outOfOrder": out_of_order },
        "bookings": { "total": bookings_total, "days": days, "perDayBp": per_day_bp, "bySource": sources },
        "transactions": { "count": txn_count, "receivedKobo": received, "refundedKobo": refunded },
        "orders": { "count": order_count, "chargesKobo": charges_kobo },
        "adrByMonth": adr_by_month
    }))
}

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
             WHERE p.deleted_at IS NULL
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

/// v1's Daily Sales Analysis: one day's business on a single document. The
/// guest rows carry each stay holding a room that day (rooms, rate,
/// discount, room charges, the restaurant, bar, laundry and other charges,
/// the deposits received, what the stay has utilised and its outstanding
/// balance); the occupancy block counts the house that day; the revenue
/// block totals the day's takings less the day's expenditure; and the
/// payments reconciliation splits the day's money by method, received
/// against refunded. Hall revenue and credit sales are not tracked in v2
/// yet, so they read as an honest zero, never a guess. Every figure is
/// integer kobo computed here, never in the client, and the day is a Lagos
/// day: money and check-ins recorded just before Lagos midnight belong to
/// the day the desk lived.

pub fn sales_analysis_impl(conn: &Connection, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let _actor = require_session(&conn, &token, &VIEW_ROLES)?;
    let month = month_param(&payload);
    let day = payload["day"].as_str().unwrap_or("").trim().to_string();
    if !day.is_empty() && chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").is_err() {
        return Err("Day must be YYYY-MM-DD".into());
    }
    // Correction item 2: the sales analysis opens, posts and reviews only
    // for months the subscription covers.
    if !accounting_month_covered(conn, &month) {
        return Err(subscription_error());
    }
    let month_like = format!("{}-%", month);

    // ---- The month's active days for the day list: every day that sold a
    // night, took a payment, posted a charge or carried an expenditure.
    let mut active: std::collections::BTreeMap<String, ()> = std::collections::BTreeMap::new();
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT bn.date FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1",
        )
        .map_err(|e| e.to_string())?;
    for row in stmt.query_map(params![month_like], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())? {
        active.insert(row.map_err(|e| e.to_string())?, ());
    }
    let mut pstmt = conn.prepare("SELECT paid_at FROM payments").map_err(|e| e.to_string())?;
    for row in pstmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())? {
        let d = lagos_day_of(&row.map_err(|e| e.to_string())?);
        if d[..7] == month {
            active.insert(d, ());
        }
    }
    let mut cstmt = conn.prepare("SELECT created_at FROM charges WHERE deleted_at IS NULL").map_err(|e| e.to_string())?;
    for row in cstmt.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())? {
        let d = lagos_day_of(&row.map_err(|e| e.to_string())?);
        if d[..7] == month {
            active.insert(d, ());
        }
    }
    let mut estmt = conn
        .prepare("SELECT DISTINCT day FROM expenditures WHERE deleted_at IS NULL AND day LIKE ?1")
        .map_err(|e| e.to_string())?;
    for row in estmt.query_map(params![month_like], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())? {
        active.insert(row.map_err(|e| e.to_string())?, ());
    }
    let days: Vec<String> = active.keys().rev().cloned().collect();
    // The desk opens the analysis on today, not on the newest day with
    // business: a payment recorded just before Lagos midnight makes tomorrow
    // active, and the report the desk wants is the day it is living.
    let day = if day.is_empty() { lagos_today() } else { day };

    // ---- The guest rows: every stay holding a room on this day, one row per
    // booked room, the way the nights were sold. ----
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.code, g.full_name, b.check_in, b.check_out, b.nights, b.discount_per_night_kobo,
                    bn.room_id, r.number, t.name, br.rate_kobo, b.vat_exempt
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN guests g ON g.id = b.guest_id
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             JOIN rooms r ON r.id = bn.room_id
             JOIN room_types t ON t.id = r.type_id
             WHERE bn.deleted_at IS NULL AND bn.date = ?1
             ORDER BY g.full_name, r.number",
        )
        .map_err(|e| e.to_string())?;
    let mapped = stmt
        .query_map(params![day], |r| {
            Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?,
                r.get::<_, String>(9)?, r.get::<_, i64>(10)?, r.get::<_, i64>(11)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut stays: Vec<(String, String, String, String, String, i64, i64, String, String, String, i64, i64)> = Vec::new();
    for row in mapped {
        stays.push(row.map_err(|e| e.to_string())?);
    }

    // Per-booking money, read once and reused across the stay's rows.
    let mut booking_money: std::collections::BTreeMap<String, (i64, i64, i64, i64, i64, i64)> =
        std::collections::BTreeMap::new(); // deposit, payout, restaurant, bar, laundry, other
    let mut mstmt = conn
        .prepare("SELECT booking_id, category, amount_kobo FROM payments WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    for row in mstmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
    }).map_err(|e| e.to_string())? {
        let (booking_id, category, amount) = row.map_err(|e| e.to_string())?;
        let e = booking_money.entry(booking_id).or_insert((0, 0, 0, 0, 0, 0));
        match category.as_str() {
            "deposit" => e.0 += amount,
            "payout" => e.1 += amount,
            _ => {}
        }
    }
    let mut chargestmt = conn
        .prepare("SELECT booking_id, category, amount_kobo FROM charges WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    for row in chargestmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
    }).map_err(|e| e.to_string())? {
        let (booking_id, category, amount) = row.map_err(|e| e.to_string())?;
        let e = booking_money.entry(booking_id).or_insert((0, 0, 0, 0, 0, 0));
        match category.as_str() {
            "restaurant" => e.2 += amount,
            "bar" => e.3 += amount,
            "laundry" => e.4 += amount,
            _ => e.5 += amount,
        }
    }

    // The stay's room charges come from its own nights (rate less the
    // nightly discount), so extensions and room moves stay exact.
    // Each night is the unit of sale: the charge is the billing module's
    // per-night figure (gross, or the exempt net), summed over the stay's
    // own nights, so extensions and room moves stay exact and VAT-exempt
    // bookings carry the net the guest actually pays (audit rule 4).
    let mut night_rates: std::collections::BTreeMap<(String, String), i64> = std::collections::BTreeMap::new();
    let mut nstmt = conn
        .prepare(
            "SELECT bn.booking_id, bn.room_id, br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt, COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL
             GROUP BY bn.booking_id, bn.room_id, br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt",
        )
        .map_err(|e| e.to_string())?;
    for row in nstmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))
    }).map_err(|e| e.to_string())? {
        let (booking_id, room_id, rate, discount, exempt, count) = row.map_err(|e| e.to_string())?;
        *night_rates.entry((booking_id, room_id)).or_insert(0) += count * crate::billing::room_night_charge_kobo(rate, discount, exempt != 0);
    }

    let mut guests: Vec<Value> = Vec::new();
    let mut sn: i64 = 0;
    for (booking_id, code, guest, check_in, check_out, nights, discount_per_night, room_id, room_number, type_name, rate, vat_flag) in &stays {
        sn += 1;
        let money = booking_money.entry(booking_id.clone()).or_insert((0, 0, 0, 0, 0, 0));
        let room_charges = *night_rates.get(&(booking_id.clone(), room_id.clone())).unwrap_or(&0);
        let discount_kobo = discount_per_night * nights;
        let total_bills = room_charges + money.2 + money.3 + money.4 + money.5;
        guests.push(json!({
            "sn": sn, "bookingId": booking_id, "code": code, "guest": guest,
            "room": format!("{} {}", room_number, type_name), "roomId": room_id,
            "rateKobo": rate, "checkIn": check_in, "checkOut": check_out, "nights": nights,
            "discountKobo": discount_kobo, "roomChargesKobo": room_charges,
            "restaurantKobo": money.2, "barKobo": money.3, "laundryKobo": money.4,
            "otherKobo": money.5, "totalBillsKobo": total_bills,
            "depositKobo": money.0, "payoutKobo": money.1, "balanceKobo": total_bills - money.0 + money.1,
            "receivedBy": "", "vatExempt": *vat_flag != 0
        }));
    }

    // ---- Occupancy: the house as this day found it. ----
    let total_rooms: i64 = conn
        .query_row("SELECT COUNT(*) FROM rooms", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let occupied: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT bn.room_id) FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             WHERE bn.deleted_at IS NULL AND bn.date = ?1",
            params![day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let check_ins: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bookings WHERE deleted_at IS NULL AND status != 'cancelled' AND check_in = ?1",
            params![day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let check_outs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bookings WHERE deleted_at IS NULL AND status != 'cancelled' AND check_out = ?1",
            params![day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let stay_over: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bookings b
             WHERE b.deleted_at IS NULL AND b.status != 'cancelled' AND b.check_in < ?1 AND b.check_out > ?1
             AND EXISTS (SELECT 1 FROM booking_nights bn WHERE bn.booking_id = b.id AND bn.deleted_at IS NULL AND bn.date = ?1)",
            params![day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    // ---- Revenue: the day's takings, less the day's expenditure. ----
    // The day's room revenue is the gross charge the guests pay (item 4),
    // with the exempt part tracked apart so the VAT extraction below only
    // touches money that actually carries the tax.
    let mut room_revenue: i64 = 0;
    let mut room_exempt_revenue: i64 = 0;
    let mut rrstmt = conn
        .prepare(
            "SELECT br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt, COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date = ?1
             GROUP BY br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt",
        )
        .map_err(|e| e.to_string())?;
    for row in rrstmt
        .query_map(params![day], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(|e| e.to_string())?
    {
        let (rate, discount, exempt, count) = row.map_err(|e| e.to_string())?;
        let charge = count * crate::billing::room_night_charge_kobo(rate, discount, exempt != 0);
        room_revenue += charge;
        if exempt != 0 {
            room_exempt_revenue += charge;
        }
    }
    let mut day_charges: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut cstmt = conn
        .prepare("SELECT category, amount_kobo, created_at FROM charges WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    for row in cstmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
    }).map_err(|e| e.to_string())? {
        let (category, amount, created_at) = row.map_err(|e| e.to_string())?;
        if lagos_day_of(&created_at) == day {
            *day_charges.entry(category).or_insert(0) += amount;
        }
    }
    let restaurant = *day_charges.get("restaurant").unwrap_or(&0);
    let bar = *day_charges.get("bar").unwrap_or(&0);
    let laundry = *day_charges.get("laundry").unwrap_or(&0);
    let other = *day_charges.get("other").unwrap_or(&0);
    let hall: i64 = 0; // no hall module in v2 yet: an honest zero
    // VAT-out (audit stage 4): the tax inside the room revenue is not
    // earnings; the day's net income is computed after VAT is extracted,
    // by the billing module's division.
    // Only the non-exempt part of the room revenue carries VAT; exempt
    // nights are already net and pass through whole (audit rule 4).
    let taxable = crate::billing::taxable_total_kobo(room_revenue - room_exempt_revenue, restaurant, laundry, other);
    let (vat_kobo, non_exempt_net) = crate::billing::vat_extract_kobo(taxable.max(0));
    let room_net = non_exempt_net + room_exempt_revenue;
    let total_revenue = room_revenue + restaurant + bar + laundry + hall;
    let expenses: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_kobo), 0) FROM expenditures WHERE deleted_at IS NULL AND day = ?1",
            params![day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    // Credit sales (audit stage 6): the day's posted credit sales reduce
    // the day's net income, as the statement reads them.
    let credit_sales: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_kobo), 0) FROM credit_sales WHERE deleted_at IS NULL AND day = ?1",
            params![day],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let net_income = room_net + restaurant + bar + laundry + hall - expenses - credit_sales;

    // ---- Payments reconciliation: the day's money by method, received
    // against refunded. ----
    let mut received: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut refunded: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut pstmt = conn
        .prepare("SELECT category, method, amount_kobo, paid_at FROM payments WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    for row in pstmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
    }).map_err(|e| e.to_string())? {
        let (category, method, amount, paid_at) = row.map_err(|e| e.to_string())?;
        if lagos_day_of(&paid_at) != day {
            continue;
        }
        match category.as_str() {
            "deposit" => *received.entry(method).or_insert(0) += amount,
            "payout" => *refunded.entry(method).or_insert(0) += amount,
            _ => {}
        }
    }
    // Rule 3: money received today against older credit arrives here as
    // payments, never netted into the day's revenue.
    let mut collstmt = conn
        .prepare("SELECT method, amount_kobo FROM credit_collections WHERE deleted_at IS NULL AND day = ?1")
        .map_err(|e| e.to_string())?;
    for row in collstmt.query_map(params![day], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    }).map_err(|e| e.to_string())? {
        let (method, amount) = row.map_err(|e| e.to_string())?;
        *received.entry(method).or_insert(0) += amount;
    }
    let methods = ["cash", "pos", "transfer"];
    let method_label = |m: &str| match m {
        "cash" => "Cash",
        "pos" => "Point of Sales",
        _ => "Transfer",
    };
    let recon: Vec<Value> = methods
        .iter()
        .map(|m| {
            json!({
                "method": m, "methodLabel": method_label(m),
                "receivedKobo": received.get(*m).copied().unwrap_or(0),
                "refundedKobo": refunded.get(*m).copied().unwrap_or(0)
            })
        })
        .collect();
    let total_received: i64 = received.values().sum();
    let total_refunded: i64 = refunded.values().sum();

    // ---- The day list summaries: guests, takings and deposits per day. ----
    let mut list: Vec<Value> = Vec::new();
    let mut nstmt = conn
        .prepare(
            "SELECT bn.date, br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt, COUNT(*)
             FROM booking_nights bn
             JOIN bookings b ON b.id = bn.booking_id AND b.deleted_at IS NULL AND b.status != 'cancelled'
             JOIN booking_rooms br ON br.booking_id = bn.booking_id AND br.room_id = bn.room_id AND br.deleted_at IS NULL
             WHERE bn.deleted_at IS NULL AND bn.date LIKE ?1
             GROUP BY bn.date, br.rate_kobo, b.discount_per_night_kobo, b.vat_exempt",
        )
        .map_err(|e| e.to_string())?;
    let mut by_day: std::collections::BTreeMap<String, (i64, i64)> = std::collections::BTreeMap::new();
    for row in nstmt.query_map(params![month_like], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?))
    }).map_err(|e| e.to_string())? {
        let (d, rate, discount, exempt, count) = row.map_err(|e| e.to_string())?;
        let e = by_day.entry(d).or_insert((0, 0));
        e.0 += count;
        e.1 += count * crate::billing::room_night_charge_kobo(rate, discount, exempt != 0);
    }
    let mut day_dep: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut pstmt = conn.prepare("SELECT category, amount_kobo, paid_at FROM payments WHERE deleted_at IS NULL").map_err(|e| e.to_string())?;
    for row in pstmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
    }).map_err(|e| e.to_string())? {
        let (category, amount, paid_at) = row.map_err(|e| e.to_string())?;
        if category == "deposit" {
            *day_dep.entry(lagos_day_of(&paid_at)).or_insert(0) += amount;
        }
    }
    let mut day_exp: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut estmt = conn
        .prepare("SELECT day, SUM(total_kobo) FROM expenditures WHERE deleted_at IS NULL AND day LIKE ?1 GROUP BY day")
        .map_err(|e| e.to_string())?;
    for row in estmt.query_map(params![month_like], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    }).map_err(|e| e.to_string())? {
        let (d, kobo) = row.map_err(|e| e.to_string())?;
        day_exp.insert(d, kobo);
    }
    for d in &days {
        let (guests_count, room_kobo) = by_day.get(d).copied().unwrap_or((0, 0));
        let charge_kobo: i64 = day_charges_month(conn, &month, d).unwrap_or(0);
        let revenue = room_kobo + charge_kobo;
        list.push(json!({
            "date": d, "guests": guests_count, "revenueKobo": revenue,
            "depositsKobo": day_dep.get(d).copied().unwrap_or(0),
            "expensesKobo": day_exp.get(d).copied().unwrap_or(0)
        }));
    }

    Ok(json!({
        "month": month, "day": day, "days": list,
        "guests": guests,
        "occupancy": {
            "totalRooms": total_rooms, "occupied": occupied, "vacant": total_rooms - occupied,
            "occupancyRateBp": if total_rooms > 0 { occupied * 10_000 / total_rooms } else { 0 },
            "checkInsToday": check_ins, "checkOutsToday": check_outs, "stayOver": stay_over
        },
        "revenue": {
            "roomKobo": room_revenue, "restaurantKobo": restaurant, "barKobo": bar,
            "laundryKobo": laundry, "hallKobo": hall, "totalKobo": total_revenue,
            "vatKobo": vat_kobo,
            "expensesKobo": expenses, "creditSalesKobo": credit_sales, "netKobo": net_income
        },
        "payments": {
            "rows": recon, "totalReceivedKobo": total_received, "totalRefundedKobo": total_refunded,
            "totalKobo": total_received - total_refunded
        }
    }))
}

/// The month-day's other-charge takings, bucketed by Lagos day. A small
/// helper for the day-list summaries.
fn day_charges_month(conn: &Connection, _month: &str, day: &str) -> Result<i64, String> {
    let mut cstmt = conn
        .prepare("SELECT amount_kobo, created_at FROM charges WHERE deleted_at IS NULL")
        .map_err(|e| e.to_string())?;
    let mapped = cstmt.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    }).map_err(|e| e.to_string())?;
    let mut total: i64 = 0;
    for row in mapped {
        let (amount, created_at) = row.map_err(|e| e.to_string())?;
        if lagos_day_of(&created_at) == day {
            total += amount;
        }
    }
    Ok(total)
}

#[cfg(test)]
mod subscription_tests {
    use super::*;
    use crate::db::open_in_memory;

    /// A Manager session the tests can call the gated commands through.
    fn manager_session(conn: &Connection) -> String {
        conn.execute(
            "INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('st-sub', 'Subscription Manager', 'sub-manager', 'Manager', 'x', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        let token = "sub-test-token".to_string();
        conn.execute(
            "INSERT INTO sessions (token, username, created_at, expires_at) VALUES (?1, 'sub-manager', '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
            params![token],
        )
        .unwrap();
        token
    }

    /// A license accepted right now, so its period starts today (Lagos).
    fn add_license(conn: &Connection, modules: &str, expires_at: &str) {
        conn.execute(
            "INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-sub', 'MS2:test', ?1, ?2, ?3, 'sub-manager', ?3, 1)",
            params![modules, expires_at, now_utc()],
        )
        .unwrap();
    }

    fn current_month() -> String {
        lagos_today().chars().take(7).collect()
    }

    fn prev_month() -> String {
        use chrono::Datelike;
        let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
        let (y, m) = (today.year(), today.month());
        let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        format!("{}-{:02}", py, pm)
    }

    #[test]
    fn no_license_locks_the_books() {
        let mut conn = open_in_memory().unwrap();
        let token = manager_session(&conn);
        let gate = accounting_gate_impl(&conn, json!({}), token.clone()).unwrap();
        assert_eq!(gate["active"], json!(false));
        assert_eq!(gate["months"], json!([]));
        assert_eq!(gate["currentCovered"], json!(false));
        let err = sales_analysis_impl(&conn, json!({ "month": current_month() }), token.clone()).unwrap_err();
        assert_eq!(err, "The subscription does not cover that month.");
        // A license for the other modules does not open accounting either.
        add_license(&conn, "restaurant,bar", "2099-12-31");
        let gate = accounting_gate_impl(&conn, json!({}), token).unwrap();
        assert_eq!(gate["active"], json!(false));
        let _ = &mut conn;
    }

    #[test]
    fn active_license_covers_from_acceptance_on() {
        let mut conn = open_in_memory().unwrap();
        let token = manager_session(&conn);
        add_license(&conn, "accounting", "2099-12-31");
        let gate = accounting_gate_impl(&conn, json!({}), token.clone()).unwrap();
        assert_eq!(gate["active"], json!(true));
        assert_eq!(gate["covered"], json!(true));
        assert!(gate["months"].as_array().unwrap().contains(&json!(current_month())));
        assert!(!gate["months"].as_array().unwrap().contains(&json!(prev_month())));
        // The current month opens; the month before the subscription does not.
        assert!(sales_analysis_impl(&conn, json!({ "month": current_month() }), token.clone()).is_ok());
        let err = sales_analysis_impl(&conn, json!({ "month": prev_month() }), token.clone()).unwrap_err();
        assert_eq!(err, "The subscription does not cover that month.");
        let err = profit_and_loss_impl(&conn, json!({ "month": prev_month() }), token.clone()).unwrap_err();
        assert_eq!(err, "The subscription does not cover that month.");
        // The year view still builds every month's card: the gate sits on
        // opening a month's statement, not on the year summary.
        let year = profit_and_loss_year_impl(
            &conn,
            json!({ "year": current_month()[..4].to_string() }),
            token.clone(),
        )
        .unwrap();
        assert_eq!(year["months"].as_array().map(|a| a.len()), Some(12));
        // Posting into an uncovered month is refused; posting today goes through.
        let exp = json!({
            "day": format!("{}-15", prev_month()),
            "department": "Maintenance",
            "category": "Fuel Expense",
            "description": "test",
            "items": [{ "description": "Fuel", "unit": "Litre", "qty": 2, "unitCostKobo": 1000 }]
        });
        let err = expenditure_add_impl(&mut conn, exp, token.clone()).unwrap_err();
        assert_eq!(err, "The subscription does not cover that month.");
        let ok = expenditure_add_impl(
            &mut conn,
            json!({
                "department": "Maintenance",
                "category": "Fuel Expense",
                "description": "test",
                "items": [{ "description": "Fuel", "unit": "Litre", "qty": 2, "unitCostKobo": 1000 }]
            }),
            token.clone(),
        )
        .unwrap();
        assert_eq!(ok["ok"], json!(true));
        let err = credit_sale_add_impl(
            &mut conn,
            json!({ "organisation": "Sunny Motors", "amountKobo": 5000, "day": format!("{}-15", prev_month()) }),
            token.clone(),
        )
        .unwrap_err();
        assert_eq!(err, "The subscription does not cover that month.");
        let ok = credit_sale_add_impl(
            &mut conn,
            json!({ "organisation": "Sunny Motors", "amountKobo": 5000 }),
            token,
        )
        .unwrap();
        assert_eq!(ok["ok"], json!(true));
    }

    #[test]
    fn expired_license_keeps_its_covered_month_viewable() {
        let conn = open_in_memory().unwrap();
        let token = manager_session(&conn);
        let yesterday = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d")
            .unwrap()
            .pred_opt()
            .unwrap()
            .to_string();
        add_license(&conn, "accounting", &yesterday);
        let gate = accounting_gate_impl(&conn, json!({}), token).unwrap();
        // Correction Dec 17 (item 6): an expired license leaves the
        // subscription inactive, but the month its period overlaps stays
        // covered, so its documents stay viewable; only adding new records
        // and uncovered months stay blocked.
        assert_eq!(gate["active"], json!(false));
        assert_eq!(gate["currentCovered"], json!(true));
    }

    #[test]
    fn perpetual_license_covers_forward_only() {
        let conn = open_in_memory().unwrap();
        let token = manager_session(&conn);
        add_license(&conn, "accounting", "");
        let gate = accounting_gate_impl(&conn, json!({}), token).unwrap();
        assert_eq!(gate["active"], json!(true));
        assert!(gate["months"].as_array().unwrap().contains(&json!(current_month())));
        assert!(!gate["months"].as_array().unwrap().contains(&json!(prev_month())));
    }
}


#[cfg(test)]
mod sales_vat_tests {
    use super::*;
    use crate::db::open_in_memory;

    fn next_day(offset: i64) -> String {
        let today = chrono::NaiveDate::parse_from_str(&lagos_today(), "%Y-%m-%d").unwrap();
        (today + chrono::Duration::days(offset)).format("%Y-%m-%d").to_string()
    }

    fn seed_house(conn: &Connection) -> String {
        conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('st-sales', 'Sales Tester', 'sales-tester', 'Manager', 'x', '2026-01-01T00:00:00Z')", []).unwrap();
        let token = "sales-test-token".to_string();
        conn.execute("INSERT INTO sessions (token, username, created_at, expires_at) VALUES (?1, 'sales-tester', '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')", params![token]).unwrap();
        conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-sales', 'MS2:test', 'accounting', '2099-12-31', ?1, 'sales-tester', ?1, 1)", params![now_utc()]).unwrap();
        conn.execute("INSERT INTO room_types (id, name, rate_kobo) VALUES ('rt-1', 'Standard', 20000)", []).unwrap();
        conn.execute("INSERT INTO rooms (id, number, type_id, state) VALUES ('r-101', '101', 'rt-1', 'ready')", []).unwrap();
        conn.execute("INSERT INTO rooms (id, number, type_id, state) VALUES ('r-102', '102', 'rt-1', 'ready')", []).unwrap();
        conn.execute("INSERT INTO guests (id, full_name) VALUES ('g-1', 'Imrana')", []).unwrap();
        conn.execute("INSERT INTO guests (id, full_name) VALUES ('g-2', 'Musa')", []).unwrap();
        // Imrana: VAT-exempt, two nights from today, 20,000 kobo -> 18,605 per night.
        conn.execute(
            "INSERT INTO bookings (id, code, guest_id, status, check_in, check_out, nights, discount_per_night_kobo, vat_exempt, created_at)
             VALUES ('b-1', 'BK-EXEMPT', 'g-1', 'checked_in', ?1, ?2, 2, 0, 1, '2026-01-01T00:00:00Z')",
            params![lagos_today(), next_day(2)],
        ).unwrap();
        conn.execute("INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo) VALUES ('br-1', 'b-1', 'r-101', 20000)", []).unwrap();
        for i in 0..2 {
            conn.execute(
                "INSERT INTO booking_nights (id, booking_id, room_id, date) VALUES (?1, 'b-1', 'r-101', ?2)",
                params![format!("bn-1-{}", i), next_day(i)],
            ).unwrap();
        }
        // Musa: ordinary, one night tonight, 10,000 kobo, 40,000 deposit.
        conn.execute(
            "INSERT INTO bookings (id, code, guest_id, status, check_in, check_out, nights, discount_per_night_kobo, vat_exempt, created_at)
             VALUES ('b-2', 'BK-NORMAL', 'g-2', 'checked_in', ?1, ?2, 1, 0, 0, '2026-01-01T00:00:00Z')",
            params![lagos_today(), next_day(1)],
        ).unwrap();
        conn.execute("INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo) VALUES ('br-2', 'b-2', 'r-102', 10000)", []).unwrap();
        conn.execute("INSERT INTO booking_nights (id, booking_id, room_id, date) VALUES ('bn-2-0', 'b-2', 'r-102', ?1)", params![lagos_today()]).unwrap();
        conn.execute(
            "INSERT INTO payments (id, booking_id, category, method, amount_kobo, paid_at) VALUES ('pay-1', 'b-2', 'deposit', 'cash', 40000, ?1)",
            params![format!("{}T10:00:00Z", lagos_today())],
        ).unwrap();
        // A credit collection today: money received, never revenue (rule 3).
        conn.execute("INSERT INTO credit_sales (id, organisation, amount_kobo, day) VALUES ('cs-1', 'Test Corp', 30000, ?1)", params![lagos_today()]).unwrap();
        conn.execute("INSERT INTO credit_collections (id, sale_id, amount_kobo, method, day) VALUES ('cc-1', 'cs-1', 5000, 'cash', ?1)", params![lagos_today()]).unwrap();
        token
    }

    #[test]
    fn exempt_guests_pay_the_net_and_revenue_stays_gross() {
        let conn = open_in_memory().unwrap();
        let token = seed_house(&conn);
        let month: String = lagos_today().chars().take(7).collect();
        let out = sales_analysis_impl(&conn, json!({ "month": month, "day": lagos_today() }), token).unwrap();
        // Room revenue is what the guests pay: today's exempt night at 18,605
        // plus Musa's ordinary night at 10,000.
        assert_eq!(out["revenue"]["roomKobo"], json!(18_605 + 10_000));
        // The VAT line counts only the tax inside the non-exempt charges.
        assert_eq!(out["revenue"]["vatKobo"], json!(crate::billing::vat_extract_kobo(10_000).0));
        // Net income keeps the exempt charge whole, then the month's credit
        // sales come off it: money the hotel has not yet received is not net
        // income (the reviewed "net of credit sales" line).
        assert_eq!(
            out["revenue"]["netKobo"],
            json!(10_000 - crate::billing::vat_extract_kobo(10_000).0 + 18_605 - 30_000)
        );
        let guests = out["guests"].as_array().unwrap();
        let imrana = guests.iter().find(|g| g["guest"] == json!("Imrana")).unwrap();
        assert_eq!(imrana["roomChargesKobo"], json!(2 * 18_605));
        assert_eq!(imrana["vatExempt"], json!(true));
        let musa = guests.iter().find(|g| g["guest"] == json!("Musa")).unwrap();
        assert_eq!(musa["roomChargesKobo"], json!(10_000));
        // Rule 2: charges subtract from the balance. Musa owes 10,000 against
        // a 40,000 deposit: a 30,000 credit on the folio.
        assert_eq!(musa["balanceKobo"], json!(-30_000));
        assert_eq!(imrana["balanceKobo"], json!(2 * 18_605));
        // Rule 3: the day's credit collection lands in the payments block.
        assert_eq!(out["payments"]["rows"][0]["receivedKobo"], json!(40_000 + 5_000));
    }

    #[test]
    fn daily_occupancy_reads_the_tonight_rule_per_day() {
        let conn = open_in_memory().unwrap();
        let token = seed_house(&conn);
        // A third stay that checked out this morning: its checkout day is not
        // an occupied night, but yesterday was.
        conn.execute(
            "INSERT INTO bookings (id, code, guest_id, status, check_in, check_out, nights, discount_per_night_kobo, vat_exempt, created_at)
             VALUES ('b-3', 'BK-LEFT', 'g-1', 'checked_in', ?1, ?2, 1, 0, 0, '2026-01-01T00:00:00Z')",
            params![next_day(-1), lagos_today()],
        ).unwrap();
        conn.execute("INSERT INTO booking_rooms (id, booking_id, room_id, rate_kobo) VALUES ('br-3', 'b-3', 'r-101', 15000)", []).unwrap();
        let out = accounting_kpis_occupancy_days_impl(&conn, json!({}), token).unwrap();
        let days = out["days"].as_array().unwrap();
        assert_eq!(days.len(), 30, "the chart reads the last 30 days, oldest first");
        // seed_house holds two rooms; both current stays checked in tonight.
        assert_eq!(days.last().unwrap()["day"], json!(lagos_today()));
        assert_eq!(days.last().unwrap()["occupied"], json!(2));
        assert_eq!(days.last().unwrap()["rateBp"], json!(10_000));
        // Yesterday the house held only the stay that has since checked out.
        let yesterday_out = days.iter().rev().find(|d| d["day"] == json!(next_day(-1))).unwrap();
        assert_eq!(yesterday_out["occupied"], json!(1));
        // Before any stay began, the house read empty.
        assert_eq!(days.first().unwrap()["occupied"], json!(0));
    }
}
