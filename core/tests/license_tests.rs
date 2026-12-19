//! Correction item 7 (Benedict, Dec 16 2026): per-module licensing. Only
//! the Developer generates a license code; the Administrator or the Manager
//! accepts one by typing it in, activating each licensed module. Codes are
//! HMAC-signed and verified offline; forged, tampered and expired codes are
//! refused.

use macsuite_core::accounting::{accounting_grace_today, accounting_last_covered_month, accounting_month_covered, credit_sale_add_impl, expenditure_add_impl, profit_and_loss_impl, sales_analysis_impl};
use macsuite_core::db::{license_accept_impl, license_generate_impl, licenses_list_impl};
use macsuite_core::desk::booking_create_impl;
use macsuite_core::pos::{pos_docket_create_impl, pos_docket_item_add_impl, pos_payment_add_impl};
use macsuite_core::{issue_session, open_in_memory};
use rusqlite::Connection;
use serde_json::json;

fn db() -> Connection {
    open_in_memory().expect("test database opens")
}

fn seed(conn: &Connection) {
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s1','Manager One','manager','Manager','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s2','Reception One','reception','Reception','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s3','Admin One','admin','Administrator','x','2026-12-14T00:00:00Z')", []).unwrap();
    conn.execute("INSERT INTO staff (id, full_name, username, role, password_hash, created_at) VALUES ('s4','Developer One','developer','Developer','x','2026-12-14T00:00:00Z')", []).unwrap();
}

fn session(conn: &Connection, username: &str) -> String {
    issue_session(conn, username, 1).expect("session issues")
}

#[test]
fn only_the_developer_generates() {
    let conn = db();
    seed(&conn);

    // The Administrator reaches the licensing gate and is refused with the
    // Developer-only message; the Manager and Reception are refused by the
    // session gate itself, before licensing is even considered.
    let err = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "" }), session(&conn, "admin"))
        .unwrap_err();
    assert!(err.contains("Only the Developer"), "the Administrator must be refused: {err}");
    for username in ["manager", "reception"] {
        let err = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "" }), session(&conn, username))
            .unwrap_err();
        assert!(err.contains("not allowed"), "{username} must be refused: {err}");
    }

    // The Developer generates; note the Administrator's every-gate pass
    // stops here on purpose.
    let res = license_generate_impl(&conn, json!({ "modules": ["restaurant", "bar"], "expiresAt": "2027-12-31" }), session(&conn, "developer"))
        .expect("the developer generates");
    assert!(res["code"].as_str().unwrap().starts_with("MS2:restaurant,bar:2027-12-31:"));
}

#[test]
fn accept_activates_and_reaccepting_does_not_duplicate() {
    let mut conn = db();
    seed(&conn);
    let dev = session(&conn, "developer");
    let gen = license_generate_impl(&conn, json!({ "modules": ["restaurant", "bar", "laundry"], "expiresAt": "2027-12-31" }), dev)
        .expect("generate");
    let code = gen["code"].as_str().unwrap().to_string();

    let tok = session(&conn, "manager");
    let accepted = license_accept_impl(&mut conn, json!({ "code": code }), tok.clone()).expect("the manager accepts");
    assert_eq!(accepted["modules"].as_array().unwrap().len(), 3);

    let rows = licenses_list_impl(&conn, tok.clone()).expect("list");
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 1, "one accepted license, one row");
    assert_eq!(rows[0]["modules"], "restaurant,bar,laundry");
    assert_eq!(rows[0]["active"], true);
    assert_eq!(rows[0]["acceptedBy"], "manager");
    assert_eq!(rows[0]["expiresAt"], "2027-12-31");

    // Re-accepting the same code re-records the acceptance instead of
    // duplicating the row.
    license_accept_impl(&mut conn, json!({ "code": code }), tok).expect("re-accept");
    assert_eq!(licenses_list_impl(&conn, session(&conn, "manager")).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn forged_tampered_and_expired_codes_are_refused() {
    let mut conn = db();
    seed(&conn);
    let dev = session(&conn, "developer");
    let gen = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "2027-12-31" }), dev)
        .expect("generate");
    let code = gen["code"].as_str().unwrap().to_string();
    let tok = session(&conn, "manager");

    // A hand-typed look-alike: same shape, wrong signature.
    let forged = "MS2:restaurant:2027-12-31:00000000000000000000000000000000";
    let err = license_accept_impl(&mut conn, json!({ "code": forged }), tok.clone()).unwrap_err();
    assert!(err.contains("not genuine"), "a forged code must be refused: {err}");

    // Tampering with the modules invalidates the signature.
    let tampered = code.replace("restaurant", "restauranx");
    let err = license_accept_impl(&mut conn, json!({ "code": tampered }), tok.clone()).unwrap_err();
    assert!(err.contains("not genuine") || err.contains("does not know"), "a tampered code must be refused: {err}");

    // An expired license.
    let expired = license_generate_impl(&conn, json!({ "modules": ["restaurant"], "expiresAt": "2020-01-01" }), session(&conn, "developer"))
        .expect("generate (the Developer may issue a past date, the hotel refuses it)");
    let err = license_accept_impl(&mut conn, json!({ "code": expired["code"].as_str().unwrap() }), tok.clone()).unwrap_err();
    assert!(err.contains("expired"), "an expired code must be refused: {err}");

    // Not a MacSuite code at all.
    let err = license_accept_impl(&mut conn, json!({ "code": "HELLO-WORLD" }), tok).unwrap_err();
    assert!(err.contains("not a MacSuite license code"), "garbage must be refused: {err}");
}

#[test]
fn desk_roles_cannot_accept() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "reception");
    let err = license_accept_impl(&mut conn, json!({ "code": "MS2:restaurant::x" }), tok).unwrap_err();
    assert!(err.contains("not allowed"), "reception must be refused: {err}");
}

#[test]
fn perpetual_license_accepts_with_no_expiry() {
    let mut conn = db();
    seed(&conn);
    let gen = license_generate_impl(&conn, json!({ "modules": ["smartDoors"], "expiresAt": "" }), session(&conn, "developer"))
        .expect("generate");
    let tok = session(&conn, "manager");
    let accepted = license_accept_impl(&mut conn, json!({ "code": gen["code"].as_str().unwrap() }), tok)
        .expect("the manager accepts a perpetual license");
    assert_eq!(accepted["expiresAt"], "");
}

#[test]
fn a_month_an_older_license_covered_stays_covered() {
    let conn = db();
    seed(&conn);
    // v1 parity (Benedict's ModSubscription IsMonthCovered): every
    // subscription row counts, so a month an older license paid for stays
    // open after a newer license begins, and months before any license
    // stay shut.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-old', 'MS2:accounting:2026-11-30:old', 'accounting', '2026-11-30', '2026-10-31T00:00:00Z', 'manager', '2026-11-01T09:00:00Z', 0)", []).unwrap();
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-new', 'MS2:restaurant,accounting:2027-12-31:new', 'restaurant,accounting', '2027-12-31', '2026-11-30T00:00:00Z', 'manager', '2026-12-01T09:00:00Z', 1)", []).unwrap();
    assert!(accounting_month_covered(&conn, "2026-11"), "November is covered by the older license");
    assert!(accounting_month_covered(&conn, "2026-12"), "December is covered by the current license");
    assert!(!accounting_month_covered(&conn, "2026-10"), "October predates every license");
}

fn lagos_today_date() -> chrono::NaiveDate {
    let lagos = chrono::FixedOffset::east_opt(3600).expect("Lagos is UTC+1");
    chrono::Utc::now().with_timezone(&lagos).date_naive()
}

fn month_of(d: chrono::NaiveDate) -> String {
    format!("{}-{:02}", chrono::Datelike::year(&d), chrono::Datelike::month(&d))
}

fn next_month_of(m: &str) -> String {
    let first = chrono::NaiveDate::parse_from_str(&format!("{}-01", m), "%Y-%m-%d").unwrap();
    let (y, mo) = (chrono::Datelike::year(&first), chrono::Datelike::month(&first));
    month_of(if mo == 12 { chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1).unwrap() } else { chrono::NaiveDate::from_ymd_opt(y, mo + 1, 1).unwrap() })
}

// v1's GetLastAccessibleDate: the sales analysis falls back to the last
// covered month at or before the requested one, and to nothing when no
// month is covered at all.
#[test]
fn sales_falls_back_to_the_last_covered_month() {
    let conn = db();
    seed(&conn);
    // A license covering this month and the one before it: accepted on the
    // first of last month, expiring on the last day of this month.
    let today = lagos_today_date();
    let this_month = month_of(today);
    let prev_first = {
        let (y, mo) = (chrono::Datelike::year(&today), chrono::Datelike::month(&today));
        if mo == 1 { chrono::NaiveDate::from_ymd_opt(y - 1, 12, 1).unwrap() } else { chrono::NaiveDate::from_ymd_opt(y, mo - 1, 1).unwrap() }
    };
    let this_last = (if chrono::Datelike::month(&today) == 12 {
        chrono::NaiveDate::from_ymd_opt(chrono::Datelike::year(&today) + 1, 1, 1)
    } else {
        chrono::NaiveDate::from_ymd_opt(chrono::Datelike::year(&today), chrono::Datelike::month(&today) + 1, 1)
    }).unwrap().pred_opt().unwrap();
    conn.execute(
        &format!(
            "INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-range', 'MS2:accounting:{}:range', 'accounting', '{}', '2026-01-01T00:00:00Z', 'manager', '{}T09:00:00Z', 1)",
            this_last, this_last, prev_first
        ),
        [],
    ).unwrap();
    assert!(accounting_month_covered(&conn, &this_month));
    assert_eq!(accounting_last_covered_month(&conn, &this_month), this_month, "a covered month opens itself");
    assert_eq!(accounting_last_covered_month(&conn, &next_month_of(&this_month)), this_month, "the month after falls back to the last covered month");
    // With no license at all there is nothing to fall back to.
    let bare = db();
    assert_eq!(accounting_last_covered_month(&bare, &this_month), "");
}

// v1's ShowGracePeriodNotice: the last-day renewal warning fires only on
// the day the active subscription expires.
#[test]
fn the_grace_notice_fires_only_on_the_last_day() {
    let conn = db();
    seed(&conn);
    let today = lagos_today_date().to_string();
    conn.execute(
        &format!(
            "INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-grace', 'MS2:accounting:{}:grace', 'accounting', '{}', '2026-01-01T00:00:00Z', 'manager', '{}T09:00:00Z', 1)",
            today, today, today
        ),
        [],
    ).unwrap();
    assert!(accounting_grace_today(&conn), "the warning fires on the expiry day");
    let tomorrow = chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap().succ_opt().unwrap().to_string();
    conn.execute("UPDATE licenses SET expires_at = ?1 WHERE id = 'lic-grace'", [tomorrow]).unwrap();
    assert!(!accounting_grace_today(&conn), "the warning holds until the last day");
}

// Benedict, Dec 17 (item 6): licensing softened to month-level. A month
// an expired license once covered keeps its documents viewable; only
// adding new records and uncovered months still need a current
// subscription.
#[test]
fn an_expired_license_keeps_its_months_viewable_but_blocks_new_records() {
    let mut conn = db();
    seed(&conn);
    // Accepted inside November, expired at November's end: the month is
    // covered forever, the subscription is not active today.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-exp', 'MS2:accounting:2026-11-30:old', 'accounting', '2026-11-30', '2026-10-31T00:00:00Z', 'manager', '2026-11-05T09:00:00Z', 1)", []).unwrap();
    assert!(accounting_month_covered(&conn, "2026-11"), "November stays covered after the license expired");
    assert!(!accounting_month_covered(&conn, "2026-12"), "December was never covered");
    // The covered month's documents open after the expiry...
    let tok = session(&conn, "manager");
    assert!(profit_and_loss_impl(&conn, json!({ "month": "2026-11" }), tok.clone()).is_ok(), "the covered month's profit and loss opens");
    assert!(sales_analysis_impl(&conn, json!({ "month": "2026-11" }), tok.clone()).is_ok(), "the covered month's sales analysis opens");
    // ...but nothing new posts into the books without a current subscription.
    let err = expenditure_add_impl(&mut conn, json!({ "day": "2026-11-20" }), tok.clone()).unwrap_err();
    assert!(err.contains("not active"), "the expenditure is refused with the renewal warning, got: {err}");
    let err = credit_sale_add_impl(&mut conn, json!({ "organisation": "Test Corp", "day": "2026-11-20", "amountKobo": 5000 }), tok).unwrap_err();
    assert!(err.contains("not active"), "the credit sale is refused with the renewal warning, got: {err}");
}

// Benedict, Dec 17 (item 7): the license gates bookings. No active
// subscription, no new booking or reservation. Benedict, Dec 19 2026
// (~4 AM WAT): the gate is the accommodation module specifically — one
// accommodation license covers bookings and reservations; another
// module's license does not reopen the desk.
#[test]
fn no_active_subscription_no_new_booking() {
    let mut conn = db();
    seed(&conn);
    conn.execute("INSERT INTO room_types (id, name, rate_kobo) VALUES ('rt','Standard',20000)", []).unwrap();
    conn.execute("INSERT INTO rooms (id, number, type_id, state) VALUES ('r1','101','rt','ready')", []).unwrap();
    let today = lagos_today_date();
    // Date discipline (Benedict, Dec 19 2026): a reservation sits strictly
    // ahead of today, so the gate walk books tomorrow.
    let payload = json!({
        "checkIn": (today + chrono::Duration::days(1)).to_string(),
        "checkOut": (today + chrono::Duration::days(2)).to_string(),
        "rooms": [{ "roomId": "r1" }],
        "guest": { "fullName": "Gate Guest" }
    });
    let tok = session(&conn, "manager");
    let err = booking_create_impl(&mut conn, payload.clone(), tok.clone()).unwrap_err();
    assert!(err.contains("accommodation license is not active"), "the booking is refused without an accommodation license, got: {err}");
    // Another module's license does not reopen the desk.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-rest', 'MS2:restaurant:', 'restaurant', '', '2026-01-01T00:00:00Z', 'manager', '2026-01-01T00:00:00Z', 1)", []).unwrap();
    let err = booking_create_impl(&mut conn, payload.clone(), tok.clone()).unwrap_err();
    assert!(err.contains("accommodation license is not active"), "a restaurant license must not open the front desk, got: {err}");
    // The accommodation license reopens the desk (empty expiry is perpetual).
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-live', 'MS2:accommodation:', 'accommodation', '', '2026-01-01T00:00:00Z', 'manager', '2026-01-01T00:00:00Z', 1)", []).unwrap();
    let ok = booking_create_impl(&mut conn, payload, tok).expect("the booking saves with an active accommodation license");
    assert!(ok.is_object());
}

// Tamusa onboarding review, item 2 (Benedict, Dec 19 2026): a docket was
// opened, took orders and collected payment with zero licenses accepted.
// Each outlet now sits behind its own module license — a restaurant docket
// needs the restaurant license, a bar docket the bar license — for
// opening the docket, adding to the order and taking payment alike.
#[test]
fn pos_dockets_need_the_outlets_license() {
    let mut conn = db();
    seed(&conn);
    let tok = session(&conn, "manager");
    let err = pos_docket_create_impl(&mut conn, json!({ "division": "restaurant", "customerType": "walk_in", "orderType": "dine_in" }), tok.clone()).unwrap_err();
    assert!(err.contains("restaurant license is not active"), "a docket is refused without the restaurant license, got: {err}");
    // The restaurant license does not open the bar.
    conn.execute("INSERT INTO licenses (id, code, modules, expires_at, issued_at, accepted_by, accepted_at, active) VALUES ('lic-rest', 'MS2:restaurant:', 'restaurant', '', '2026-01-01T00:00:00Z', 'manager', '2026-01-01T00:00:00Z', 1)", []).unwrap();
    let err = pos_docket_create_impl(&mut conn, json!({ "division": "bar", "customerType": "walk_in", "orderType": "dine_in" }), tok.clone()).unwrap_err();
    assert!(err.contains("bar license is not active"), "a bar docket needs the bar license, got: {err}");
    // With the outlet's own license the docket opens, takes the order and the payment.
    let ok = pos_docket_create_impl(&mut conn, json!({ "division": "restaurant", "customerType": "walk_in", "orderType": "dine_in" }), tok.clone()).expect("the docket opens with the restaurant license");
    let docket_id = ok["id"].as_str().expect("the docket id").to_string();
    let ok = pos_docket_item_add_impl(&mut conn, json!({ "docketId": docket_id, "name": "Jollof rice", "unitKobo": 250000, "qty": 2 }), tok.clone()).expect("the order adds");
    let total = ok["totalKobo"].as_i64().expect("the docket total");
    assert_eq!(total, 500000);
    let ok = pos_payment_add_impl(&mut conn, json!({ "docketId": docket_id, "method": "cash", "amountKobo": total }), tok).expect("the payment lands");
    assert_eq!(ok["status"].as_str().unwrap(), "paid");
}

// The Developer passes every license gate on purpose (Benedict, Dec 19
// 2026): he has to walk a fresh install before any license is accepted.
// The Administrator stays gated.
#[test]
fn the_developer_passes_the_license_gates() {
    let mut conn = db();
    seed(&conn);
    // No license accepted yet: the booking and the docket still open for
    // the Developer, while the Administrator stays refused.
    let today = lagos_today_date();
    conn.execute("INSERT INTO room_types (id, name, rate_kobo) VALUES ('rt','Standard',20000)", []).unwrap();
    conn.execute("INSERT INTO rooms (id, number, type_id, state) VALUES ('r1','101','rt','ready')", []).unwrap();
    let booking = json!({
        "checkIn": (today + chrono::Duration::days(1)).to_string(),
        "checkOut": (today + chrono::Duration::days(2)).to_string(),
        "rooms": [{ "roomId": "r1" }],
        "guest": { "fullName": "Developer Walkthrough" }
    });
    let admin_tok = session(&conn, "admin");
    let err = booking_create_impl(&mut conn, booking.clone(), admin_tok).unwrap_err();
    assert!(err.contains("accommodation license is not active"), "the Administrator stays gated: {err}");
    let dev_tok = session(&conn, "developer");
    let ok = booking_create_impl(&mut conn, booking, dev_tok.clone()).expect("the Developer books without a license");
    assert!(ok.is_object());
    let ok = pos_docket_create_impl(&mut conn, json!({ "division": "restaurant", "customerType": "walk_in", "orderType": "dine_in" }), dev_tok.clone()).expect("the Developer opens a docket without a license");
    let docket_id = ok["id"].as_str().expect("the docket id").to_string();
    let ok = pos_docket_item_add_impl(&mut conn, json!({ "docketId": docket_id, "name": "Jollof rice", "unitKobo": 250000, "qty": 1 }), dev_tok).expect("the Developer adds to the order without a license");
    assert_eq!(ok["totalKobo"].as_i64().unwrap(), 250000);
}
