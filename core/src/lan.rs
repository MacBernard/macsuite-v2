//! LAN host-and-client mode, stage 1: the host (Benedict, Dec 18 2026).
//! The hotel's data lives on one machine; the other machines on the same
//! premises network reach it over HTTP instead of carrying their own copy.
//! This module is the host side: a small HTTP server that serves the SAME
//! command surface the desktop shell calls, dispatching each request to the
//! exact `*_impl` function its Tauri wrapper calls, so there is no second
//! implementation and no drift (the working standard: wrappers are thin).
//!
//! Stage 1 covers host mode only: the Settings switch (Administrator and
//! Developer) turns the server on and off, the switch survives a restart,
//! and a request over the network answers exactly what the same command
//! answers on the host machine itself, under the same session and role
//! gates. Stage 2 added the client side (Benedict, Dec 18 2026):
//! onboarding first asks offline or online, then host or client. The host
//! issues the hotel's join code and answers discovery pings with the
//! hotel's name and id; a client machine never repeats the setup: it finds
//! the host, connects with one tap, and signs in with the staff accounts
//! that already live on the host.
//! The scanner capture commands stay off the network on purpose: the
//! scanner hangs off the machine standing in front of the guest. And
//! `lan_host_set` stays off it too: a machine-local switch, since a remote
//! off switch would hand every client the power to disconnect the hotel.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::accounting::*;
use crate::db::*;
use crate::desk::*;
use crate::discipline::*;
use crate::feed;
use crate::pos::*;
use crate::reports::*;
use crate::statistics::statistics_overview_impl;
use crate::sync::{ack_pushed, apply_batch, apply_batch_relay, export_batch, export_seed, pull_since};
use crate::db::CmdResult; // explicit: db and desk both export a CmdResult glob-wide, so a bare name stays ambiguous


/// The port the host serves on. Fixed, so a client only needs the host's
/// address, never a port hunt (Benedict's spec: one tap, no questions).
pub const LAN_PORT: u16 = 5177;

const LAN_HOST_META_KEY: &str = "lan_host";
const MAX_BODY_BYTES: usize = 20 * 1024 * 1024;

/// Read the stored switch without a session: the shell's own startup uses
/// this to bring the server back up after a restart.
pub fn lan_host_enabled(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        params![LAN_HOST_META_KEY],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .map(|v| v == "1")
    .unwrap_or(false)
}

/// The Settings panel's read: the switch and the port it would serve on.
/// Administrator and Developer only: the switch decides whether other
/// machines on the network can read the hotel's data.
pub fn lan_host_get_impl(conn: &Connection, token: String) -> CmdResult<Value> {
    require_session(conn, &token, &[])?;
    let enabled = lan_host_enabled(conn);
    Ok(json!({ "ok": true, "enabled": enabled, "port": LAN_PORT }))
}

/// The Settings panel's write. Audited like every settings change.
pub fn lan_host_set_impl(conn: &Connection, on: bool, token: &str) -> CmdResult<Value> {
    let actor = require_session(conn, token, &[])?;
    let before = lan_host_enabled(conn);
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![LAN_HOST_META_KEY, if on { "1" } else { "0" }],
    )
    .map_err(|e| e.to_string())?;
    audit(
        conn,
        &actor,
        "lan.host",
        "settings",
        LAN_HOST_META_KEY,
        if on { "serve the hotel\u{2019}s data on the premises network" } else { "stop serving on the premises network" },
        Some(&json!({ "enabled": before })),
        Some(&json!({ "enabled": on })),
    )?;
    Ok(json!({ "ok": true, "enabled": on, "port": LAN_PORT }))
}

// ---- Argument readers: one shape per type, so the dispatcher reads like
// the wrappers it mirrors. ----

fn s(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|v| v.to_owned())
        .ok_or_else(|| format!("Missing argument: {key}"))
}
fn os(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|v| v.to_owned())
}
fn n(args: &Value, key: &str) -> Result<i64, String> {
    args.get(key)
        .and_then(|v| v.as_i64())
        .ok_or_else(|| format!("Missing argument: {key}"))
}
fn ob(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}
fn v(args: &Value, key: &str) -> Result<Value, String> {
    args.get(key).cloned().ok_or_else(|| format!("Missing argument: {key}"))
}
fn ov(args: &Value, key: &str) -> Value {
    args.get(key).cloned().unwrap_or(Value::Null)
}

/// The whole command surface, one arm per Tauri command, calling the exact
/// function its wrapper calls with the arguments under the wrapper's own
/// parameter names. An arm that cannot be written from this list (the
/// scanner captures, `lan_host_set`) is a deliberate gap, noted at the top
/// of the file; a command missing by accident is a bug, and the compile
/// fails on a signature drift.
pub fn dispatch(conn: &mut Connection, cmd: &str, args: &Value) -> CmdResult<Value> {
    match cmd {
        // ---- db.rs: setup, profile, rooms and menus ----
        "setup_get_state" => setup_get_state_impl(conn),
        "setup_complete" => setup_complete_impl(conn, v(args, "payload")?),
        "login" => login_impl(conn, s(args, "username")?, s(args, "password")?),
        // Over the network the profile answers in two depths: a signed-in
        // session sees the whole profile (a client machine prints the
        // hotel's invoices, which carry the bank block); a stranger asking
        // the host directly sees only what the login portal needs. The
        // host's own shell keeps the full read either way.
        "profile_get" => {
            let token = os(args, "token").unwrap_or_default();
            let authed = !token.is_empty() && session_viewer_role(conn, &token).is_ok();
            if authed {
                profile_get_impl(conn)
            } else {
                profile_public_get_impl(conn)
            }
        }
        "db_info" => db_info_impl(conn),
        "prefs_get" => prefs_get_impl(conn, s(args, "username")?),
        "prefs_set" => prefs_set_impl(conn, s(args, "username")?, s(args, "key")?, s(args, "value")?),
        "dashboard_stats" => dashboard_stats_impl(conn),
        "rooms_list" => rooms_list_impl(conn),
        "room_types_list" => room_types_list_impl(conn),
        "room_type_add" => room_type_add_impl(conn, s(args, "name")?, n(args, "rate_kobo")?, s(args, "token")?),
        "room_type_update" => room_type_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "room_add" => room_add_impl(conn, s(args, "number")?, s(args, "type_name")?, s(args, "token")?),
        "room_update" => room_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "settings_update" => settings_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "mail_config_get" => mail_config_get_impl(conn, s(args, "token")?),
        "mail_config_save" => mail_config_save_impl(conn, v(args, "payload")?, s(args, "token")?),
        "mail_send" => mail_send_impl(conn, v(args, "payload")?, s(args, "token")?),
        "menu_items_list" => menu_items_list_impl(conn, s(args, "token")?),
        "menu_item_add" => menu_item_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "menu_item_update" => menu_item_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "menu_item_delete" => menu_item_delete_impl(conn, s(args, "id")?, s(args, "token")?),
        "laundry_services_list" => laundry_services_list_impl(conn),
        "laundry_service_add" => laundry_service_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "laundry_service_update" => laundry_service_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "laundry_service_delete" => laundry_service_delete_impl(conn, s(args, "id")?, s(args, "token")?),
        "charges_summary" => charges_summary_impl(conn, ov(args, "payload"), s(args, "token")?),
        "license_generate" => license_generate_impl(conn, v(args, "payload")?, s(args, "token")?),
        "license_accept" => license_accept_impl(conn, v(args, "payload")?, s(args, "token")?),
        "licenses_list" => licenses_list_impl(conn, s(args, "token")?),
        "license_expiry_check" => license_expiry_check_impl(conn, s(args, "token")?),
        "deployment_get" => deployment_get_impl(conn, os(args, "token").unwrap_or_default()),
        "deployment_unlock" => deployment_unlock_impl(conn, s(args, "password")?),
        "deployment_set" => deployment_set_impl(conn, v(args, "payload")?, os(args, "token").unwrap_or_default()),
        "sync_status" => sync_status_impl(conn, s(args, "token")?),
        "staff_list" => {
            let token = s(args, "token")?;
            let viewer_role = session_viewer_role(conn, &token)?;
            staff_list_impl(conn, &viewer_role)
        }
        "staff_add" => staff_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "staff_update" => staff_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "org_list" => org_list_impl(conn),
        "org_add" => org_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "org_update" => org_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "memo_add" => memo_add_impl(conn, s(args, "body")?, s(args, "author")?),
        "memo_list" => memo_list_impl(conn),
        "memo_save" => memo_save_impl(conn, s(args, "token")?, s(args, "body")?),
        // ---- reports.rs: stock and sales ----
        "stock_entry_add" => stock_entry_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "stock_movements_list" => stock_movements_list_impl(conn, ov(args, "payload"), s(args, "token")?),
        "stock_quantities" => stock_quantities_list_impl(conn, s(args, "token")?),
        "stock_analysis" => stock_analysis_impl(conn, ov(args, "payload"), s(args, "token")?),
        "daily_sales_analysis" => daily_sales_analysis_impl(conn, ov(args, "payload"), s(args, "token")?),
        // ---- discipline.rs, statistics.rs ----
        "discipline_add" => discipline_add_impl(conn, ov(args, "payload"), s(args, "token")?),
        "discipline_resolve" => discipline_resolve_impl(conn, ov(args, "payload"), s(args, "token")?),
        "discipline_list" => discipline_list_impl(conn, s(args, "token")?),
        "staff_activity" => staff_activity_impl(conn, ov(args, "payload"), s(args, "token")?),
        "statistics_overview" => statistics_overview_impl(conn, ov(args, "payload"), s(args, "token")?),
        // ---- desk.rs: the front desk ----
        "guests_list" => guests_list_impl(conn, s(args, "query")?),
        "guest_match" => guest_match_impl(conn, s(args, "phone")?, s(args, "id_number")?),
        "guest_add" => guest_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "guest_get" => guest_get_impl(conn, s(args, "id")?),
        "guest_update" => guest_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "guest_id_image_set" => guest_id_image_set_impl(conn, v(args, "payload")?, s(args, "token")?),
        "guest_id_image_get" => guest_id_image_get_impl(conn, s(args, "id")?, s(args, "token")?),
        "booking_create" => booking_create_impl(conn, v(args, "payload")?, s(args, "token")?),
        "bookings_list" => bookings_list_impl(conn, s(args, "status")?, s(args, "from_date")?),
        "booking_get" => booking_get_impl(conn, s(args, "id")?),
        "booking_cancel" => booking_cancel_impl(conn, s(args, "id")?, s(args, "token")?),
        "booking_check_in" => booking_check_in_impl(conn, s(args, "id")?, s(args, "token")?),
        "booking_check_out" => booking_check_out_impl(conn, s(args, "id")?, s(args, "token")?),
        "booking_no_show" => booking_no_show_impl(conn, s(args, "id")?, s(args, "token")?),
        "desk_autoclose" => desk_autoclose_impl(conn),
        "booking_extend" => booking_extend_impl(conn, s(args, "id")?, s(args, "new_check_out")?, s(args, "token")?),
        "booking_move" => booking_move_impl(
            conn,
            s(args, "id")?,
            s(args, "new_check_in")?,
            os(args, "source_room_id"),
            os(args, "new_room_id"),
            s(args, "token")?,
        ),
        "booking_line_discount" => booking_line_discount_impl(conn, v(args, "payload")?, s(args, "token")?),
        "booking_change_room" => booking_change_room_impl(
            conn,
            s(args, "id")?,
            s(args, "booking_room_id")?,
            s(args, "new_room_id")?,
            s(args, "token")?,
        ),
        "room_set_state" => room_set_state_impl(conn, s(args, "room_id")?, s(args, "state")?, s(args, "token")?),
        "rooms_board" => rooms_board_impl(conn),
        "rack_grid" => rack_grid_impl(conn, s(args, "start_date")?, n(args, "days")?),
        "keycards_list" => keycards_list_impl(conn),
        "keycard_deactivate" => keycard_deactivate_impl(conn, s(args, "id")?, s(args, "token")?),
        "chart_ledger" => chart_ledger_impl(conn),
        "payment_record" => payment_record_impl(conn, v(args, "payload")?, s(args, "token")?),
        "payment_forfeit" => payment_forfeit_impl(conn, v(args, "payload")?, s(args, "token")?),
        "payments_list" => payments_list_impl(conn, ov(args, "payload"), s(args, "token")?),
        "charge_add" => charge_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "charge_delete" => charge_delete_impl(conn, s(args, "id")?, s(args, "token")?),
        "profile_update" => profile_update_impl(conn, v(args, "payload")?, s(args, "token")?),
        "housekeeping_list" => housekeeping_list_impl(conn),
        "housekeeping_create" => housekeeping_create_impl(conn, v(args, "payload")?, s(args, "token")?),
        "housekeeping_set_status" => housekeeping_set_status_impl(conn, s(args, "id")?, s(args, "status")?, s(args, "token")?),
        "housekeeping_assign" => housekeeping_assign_impl(conn, s(args, "id")?, s(args, "staff_id")?, s(args, "token")?),
        "booking_guest_link" => booking_guest_link_impl(conn, v(args, "payload")?, s(args, "token")?),
        "booking_guest_unlink" => booking_guest_unlink_impl(conn, v(args, "payload")?, s(args, "token")?),
        // ---- desk.rs: the payment inbox. feed_poll carries the shell's own
        // demo-feed logic, moved into core so both paths run one copy. ----
        "feed_config_get" => feed_config_get_impl(conn, s(args, "token")?),
        "feed_config_save" => feed_config_save_impl(conn, v(args, "payload")?, os(args, "token").unwrap_or_default()),
        "feed_poll" => {
            let token = s(args, "token")?;
            let cfg = feed::feed_config_read(conn);
            let provider = cfg["provider"].as_str().unwrap_or("none").to_string();
            if provider == "none" {
                return Err("Configure a payment feed first: press Feed settings".into());
            }
            if provider != "mock" {
                return Err(format!(
                    "Live polling for {provider} arrives with the next stage; the demo feed is what polls today."
                ));
            }
            let rows = feed::demo_feed_rows(conn);
            feed_poll_impl(conn, token, json!({ "provider": provider, "rows": rows }))
        }
        "inbox_list" => inbox_list_impl(conn, s(args, "token")?),
        "inbox_match" => inbox_match_impl(
            conn,
            s(args, "token")?,
            json!({ "id": s(args, "id")?, "bookingId": s(args, "booking_id")? }),
        ),
        "inbox_ignore" => inbox_ignore_impl(
            conn,
            s(args, "token")?,
            json!({ "id": s(args, "id")?, "reason": s(args, "reason")?, "restore": ob(args, "restore").unwrap_or(false) }),
        ),
        // ---- pos.rs ----
        "pos_docket_create" => pos_docket_create_impl(conn, v(args, "payload")?, s(args, "token")?),
        "pos_docket_get" => pos_docket_get_impl(conn, &s(args, "id")?, s(args, "token")?),
        "pos_dockets_list" => pos_dockets_list_impl(conn, ov(args, "payload"), s(args, "token")?),
        "pos_docket_item_add" => pos_docket_item_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "pos_docket_item_set_qty" => pos_docket_item_set_qty_impl(conn, v(args, "payload")?, s(args, "token")?),
        "pos_docket_item_remove" => pos_docket_item_remove_impl(conn, v(args, "payload")?, s(args, "token")?),
        "pos_docket_set_discount" => pos_docket_set_discount_impl(conn, v(args, "payload")?, s(args, "token")?),
        "pos_docket_save" => pos_docket_save_impl(conn, s(args, "id")?, s(args, "token")?),
        "pos_docket_void" => pos_docket_void_impl(conn, s(args, "id")?, s(args, "reason")?, s(args, "token")?),
        "pos_payment_add" => pos_payment_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "pos_payment_delete" => pos_payment_delete_impl(conn, s(args, "id")?, s(args, "token")?),
        "pos_service_points" => pos_service_points_impl(conn),
        "pos_payments_list" => pos_payments_list_impl(conn, ov(args, "payload"), s(args, "token")?),
        // ---- accounting.rs ----
        "expenditure_add" => expenditure_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "expenditure_list" => expenditure_list_impl(conn, ov(args, "payload"), s(args, "token")?),
        "credit_sale_add" => credit_sale_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "credit_sale_list" => credit_sale_list_impl(conn, ov(args, "payload"), s(args, "token")?),
        "credit_collection_add" => credit_collection_add_impl(conn, v(args, "payload")?, s(args, "token")?),
        "profit_and_loss" => profit_and_loss_impl(conn, ov(args, "payload"), s(args, "token")?),
        "profit_and_loss_year" => profit_and_loss_year_impl(conn, ov(args, "payload"), s(args, "token")?),
        "accounting_kpis" => accounting_kpis_impl(conn, ov(args, "payload"), s(args, "token")?),
        "accounting_kpis_occupancy_days" => accounting_kpis_occupancy_days_impl(conn, ov(args, "payload"), s(args, "token")?),
        "accounting_reports" => reports_impl(conn, ov(args, "payload"), s(args, "token")?),
        "sales_analysis" => sales_analysis_impl(conn, ov(args, "payload"), s(args, "token")?),
        "accounting_gate" => accounting_gate_impl(conn, ov(args, "payload"), s(args, "token")?),
        "accounting_reconciliation" => accounting_reconciliation_impl(conn, ov(args, "payload"), s(args, "token")?),
        // ---- lan: the switch read-only over the network; the switch itself
        // stays machine-local (see the module head). ----
        "lan_host_get" => lan_host_get_impl(conn, s(args, "token")?),
        "lan_sync" => lan_sync_hub_impl(conn, args),
        other => Err(format!("Unknown command: {other}")),
    }
}

// ---- Stage 2: onboarding's choice, the join code and the client
// (Benedict, Dec 18 2026). Onboarding first asks offline or online, then
// host or client. The host runs the full setup once; the client machine
// never repeats it. The join code is the pairing key for the
// address-by-hand path, shown on the host's own screens only: it never
// travels in a discovery reply or a hello answer. ----

pub const LAN_DISCOVERY_PORT: u16 = 5178;
const DISCOVERY_MAGIC: &[u8] = b"MACSUITE_DISCOVER_V1";
const LAN_CLIENT_META_KEY: &str = "lan_client";
const LAN_JOIN_CODE_META_KEY: &str = "lan_join_code";

/// The hotel's public identity, as discovery and the hello carry it. The
/// join code is deliberately absent: it is typed by a person reading it
/// off the host's screen, never broadcast over the network.
pub fn lan_identity(conn: &Connection) -> Value {
    json!({
        "ok": true,
        "app": "MacSuite v2",
        "hotelName": hotel_name(conn),
        "hotelId": node_id(conn),
        "port": LAN_PORT
    })
}

/// The hotel's name for the hello and the join-code screens. A machine
/// with no completed profile (a client's own database) answers empty.
pub fn hotel_name(conn: &Connection) -> String {
    conn.query_row(
        "SELECT hotel_name FROM hotel_profile WHERE setup_complete = 1 ORDER BY created_at DESC LIMIT 1",
        [],
        |r| r.get::<_, String>(0),
    )
    .unwrap_or_default()
}

/// The code clients pair with, shown as XXXX-XXXX from an alphabet with
/// no look-alike pairs. It is derived from the hotel's node id, so it is
/// stable for the life of the installation and distinct per hotel.
const CODE_ALPHABET: &[u8] = b"ACDEFGHJKLMNPQRSTUVWXYZ23456789";

fn lan_join_code_new(node: &str) -> String {
    let mut state: u64 = 0;
    for (i, b) in node.bytes().enumerate() {
        state = state
            .wrapping_mul(31)
            .wrapping_add(b as u64)
            .wrapping_add((i as u64) * 7)
            % 0x7FFF_FFFF;
    }
    let mut code = String::with_capacity(9);
    for i in 0..8 {
        state = state
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345 + i as u64)
            % 0x7FFF_FFFF;
        code.push(CODE_ALPHABET[(state % CODE_ALPHABET.len() as u64) as usize] as char);
        if i == 3 {
            code.push('-');
        }
    }
    code
}

/// The stored code, generating it on first use.
pub fn lan_join_code(conn: &Connection) -> String {
    if let Ok(stored) = conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        params![LAN_JOIN_CODE_META_KEY],
        |r| r.get::<_, String>(0),
    ) {
        return stored;
    }
    let code = lan_join_code_new(&node_id(conn));
    let _ = conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![LAN_JOIN_CODE_META_KEY, code],
    );
    code
}

/// Codes compare without their dash and case-insensitively: a person
/// types them off a screen, and the dash is punctuation, not data.
pub fn lan_join_code_matches(stored: &str, given: &str) -> bool {
    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect()
    };
    !given.trim().is_empty() && norm(stored) == norm(given)
}

/// Read (or issue) the join code. Before anybody has signed in, the
/// onboarding wizard itself, it may be read only while setup is still
/// open; after setup only the Administrator or the Developer reads it.
pub fn lan_join_code_get_impl(conn: &Connection, token: &str) -> CmdResult<Value> {
    if token.is_empty() {
        let done: Option<i64> = conn
            .query_row("SELECT 1 FROM hotel_profile WHERE setup_complete = 1 LIMIT 1", [], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if done.is_some() {
            return Err("Sign in to read the hotel's join code.".into());
        }
    } else {
        let role = session_viewer_role(conn, token)?;
        if role != "Administrator" && role != "Developer" {
            return Err("Only the Administrator or the Developer may read the hotel's join code.".into());
        }
    }
    Ok(json!({ "ok": true, "code": lan_join_code(conn), "hotelName": hotel_name(conn), "port": LAN_PORT }))
}

/// The client record this machine stored when it joined its host.
pub fn lan_client_get_impl(conn: &Connection) -> CmdResult<Value> {
    let client = conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![LAN_CLIENT_META_KEY],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|v| serde_json::from_str::<Value>(&v).ok());
    Ok(json!({ "ok": true, "client": client }))
}

/// The smallest HTTP client the join needs: one POST, one JSON reply, std
/// only, so the core crate stays as light as stage 1 left it. HTTP/1.0
/// keeps the reply a plain, non-chunked body.
fn http_post_json(addr: &str, port: u16, path: &str, body: &Value, timeout: std::time::Duration) -> Result<Value, String> {
    http_post_json_url(&format!("http://{addr}:{port}"), path, body, timeout)
}

/// The same one-POST client against a full base URL (the mirror's
/// address, which may carry its own port or path). Plain http for now;
/// https arrives with the hosted mirror stage.
fn http_post_json_url(base: &str, path: &str, body: &Value, timeout: std::time::Duration) -> Result<Value, String> {
    use std::io::{Read as _, Write as _};
    if base.trim().starts_with("https://") {
        return Err("Secure https to the mirror arrives with the hosted mirror stage; use its http address for now.".into());
    }
    let b = base.trim().trim_end_matches('/');
    let rest = b.strip_prefix("http://").unwrap_or(b);
    let (hostport, prefix) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if hostport.is_empty() {
        return Err("The mirror's address needs a host, e.g. 192.168.1.20 or hotel.example.com:8080.".into());
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| "The port in the mirror's address is not a number.".to_string())?,
        ),
        _ => (hostport.to_string(), 80u16),
    };
    let full_path = format!("{prefix}{path}");
    let payload = body.to_string();
    let mut stream = std::net::TcpStream::connect((host.as_str(), port)).map_err(|e| {
        format!(
            "The mirror did not answer at {b} ({e}). Check the address, and that the mirror is running."
        )
    })?;
    stream.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    let request = format!(
        "POST {full_path} HTTP/1.0\r\nHost: {hostport}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        payload.len(),
        payload
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("The request could not be sent: {e}"))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("The host's reply could not be read: {e}"))?;
    let text = String::from_utf8_lossy(&raw);
    let reply_body = text.split("\r\n\r\n").nth(1).unwrap_or("").trim();
    serde_json::from_str(reply_body).map_err(|_| "The host's reply was not readable".to_string())
}

/// The client's one-tap join: ask the host who it is, check the hotel id
/// and the join code when the caller brought one, then store the host on
/// this machine so every command from now on travels to the host. The
/// client's own database stays empty: the hotel's data lives on the host.
pub fn lan_client_connect_impl(conn: &Connection, payload: Value) -> CmdResult<Value> {
    let addr = payload["addr"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("The host address is required.")?;
    if payload["port"].as_u64().map(|p| p > 65535).unwrap_or(false) {
        return Err("The port must be between 1 and 65535.".into());
    }
    let port = payload["port"].as_u64().unwrap_or(LAN_PORT as u64) as u16;
    let code = payload["joinCode"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut hello_args = json!({});
    if let Some(code) = &code {
        hello_args["joinCode"] = json!(code);
    }
    let hello = http_post_json(
        &addr,
        port,
        "/lan/hello",
        &json!({ "cmd": "lan_hello", "args": hello_args }),
        std::time::Duration::from_secs(6),
    )?;
    if hello["ok"] != json!(true) {
        return Err(hello["error"].as_str().unwrap_or("The host refused the connection").to_string());
    }
    if let Some(expected) = payload["hotelId"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        if let Some(found) = hello["hotelId"].as_str() {
            if expected != found {
                return Err(format!(
                    "That address is serving a different hotel ({}).",
                    hello["hotelName"].as_str().unwrap_or("unknown")
                ));
            }
        }
    }
    let record = json!({
        "hotelName": hello["hotelName"].as_str().unwrap_or(""),
        "hotelId": hello["hotelId"].as_str().unwrap_or(""),
        "addr": addr,
        "port": port
    });
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![LAN_CLIENT_META_KEY, record.to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true, "hotelName": record["hotelName"], "hotelId": record["hotelId"], "addr": addr, "port": port }))
}

/// The client's scan: one broadcast question, every host on the network
/// answers with its identity. Runs for about `timeout_ms` and de-duplicates
/// the answers per hotel and address.
pub fn lan_discover(timeout_ms: u64) -> Vec<Value> {
    let socket = match std::net::UdpSocket::bind(("0.0.0.0", 0)) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(std::time::Duration::from_millis(400)));
    for target in ["255.255.255.255:5178", "127.0.0.1:5178"] {
        let _ = socket.send_to(DISCOVERY_MAGIC, target);
    }
    let mut found: Vec<Value> = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms.clamp(300, 4000));
    while std::time::Instant::now() < deadline {
        let mut buf = [0u8; 1024];
        match socket.recv_from(&mut buf) {
            Ok((n, src)) => {
                let Ok(text) = std::str::from_utf8(&buf[..n]) else { continue };
                let Ok(reply) = serde_json::from_str::<Value>(text) else { continue };
                if reply["ok"] != json!(true) || reply["hotelId"].as_str().is_none() {
                    continue;
                }
                let mut item = reply;
                item["addr"] = json!(src.ip().to_string());
                let dupe = found
                    .iter()
                    .any(|f| f["hotelId"] == item["hotelId"] && f["addr"] == item["addr"]);
                if !dupe {
                    found.push(item);
                }
            }
            Err(_) => continue,
        }
    }
    found
}

// ---- Stage 3: online replication over the same transport (Benedict,
// Dec 18 2026). The change engine in crate::sync already turns every
// business change into outbox entries and applies a peer's batch with
// last-writer-wins. This stage is the transport and the onboarding's
// online path: a machine joins the hotel's mirror by address, seeds a
// full copy from a snapshot, then pushes and pulls changes in one round
// trip, working offline between syncs. ----

const LAN_CLOUD_META_KEY: &str = "lan_cloud";
const SYNC_SEEDED_KEY: &str = "sync_seeded";

/// This machine's replication target, or none: where its changes go and
/// where its copy of the hotel comes from.
pub fn lan_cloud_read(conn: &Connection) -> Value {
    conn.query_row(
        "SELECT value FROM meta WHERE key = ?1",
        params![LAN_CLOUD_META_KEY],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|v| serde_json::from_str::<Value>(&v).ok())
    .unwrap_or(Value::Null)
}

fn lan_cloud_write(conn: &Connection, record: &Value) -> Result<(), String> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![LAN_CLOUD_META_KEY, record.to_string()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn normalize_base(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.contains("://") {
        u.to_string()
    } else {
        format!("http://{u}")
    }
}

/// Read the sync target's presence for the shell: before setup the wizard
/// may ask; afterwards any signed-in role (every machine in an online
/// hotel syncs, whatever the staff member's role). The join code itself
/// never leaves the machine.
pub fn lan_sync_target_get_impl(conn: &Connection, token: &str) -> CmdResult<Value> {
    if !token.is_empty() {
        session_viewer_role(conn, token)?;
    } else {
        let done: Option<i64> = conn
            .query_row("SELECT 1 FROM hotel_profile WHERE setup_complete = 1 LIMIT 1", [], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if done.is_some() {
            return Err("Sign in to see this machine's sync target.".into());
        }
    }
    let cloud = lan_cloud_read(conn);
    if cloud.is_null() {
        return Ok(json!({ "ok": true, "configured": false }));
    }
    Ok(json!({
        "ok": true,
        "configured": true,
        "url": cloud["url"].as_str().unwrap_or(""),
        "hasCode": !cloud["code"].as_str().unwrap_or("").is_empty(),
        "joined": cloud["joined"].as_bool().unwrap_or(false),
        "hotelName": cloud["hotelName"].as_str().unwrap_or(""),
        "hotelId": cloud["hotelId"].as_str().unwrap_or("")
    }))
}

/// The Developer points this machine at the hotel's mirror, or clears it.
/// A different address starts that mirror's sync history afresh.
pub fn lan_cloud_set_impl(conn: &Connection, payload: Value, token: &str) -> CmdResult<Value> {
    let role = session_viewer_role(conn, token)?;
    if role != "Developer" {
        return Err("Only the Developer changes the cloud mirror settings.".into());
    }
    if payload.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) {
        conn.execute("DELETE FROM meta WHERE key = ?1", params![LAN_CLOUD_META_KEY])
            .map_err(|e| e.to_string())?;
        return Ok(json!({ "ok": true, "cleared": true }));
    }
    let url = payload["url"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("The mirror's address is required.")?;
    let code = payload["joinCode"].as_str().unwrap_or("").trim().to_string();
    let previous = lan_cloud_read(conn);
    let mut record = json!({ "url": normalize_base(&url), "code": code, "joined": false });
    if previous["url"].as_str() == Some(record["url"].as_str().unwrap_or("")) {
        // Same mirror: keep its identity and its saved code.
        if code.is_empty() {
            record["code"] = previous["code"].clone();
        }
        record["joined"] = previous["joined"].clone();
        record["hotelName"] = previous["hotelName"].clone();
        record["hotelId"] = previous["hotelId"].clone();
    } else {
        let _ = conn.execute("DELETE FROM meta WHERE key = 'sync_seeded'", []);
        let _ = conn.execute("DELETE FROM meta WHERE key LIKE 'sync_seen_%'", []);
    }
    lan_cloud_write(conn, &record)?;
    Ok(json!({ "ok": true, "url": record["url"] }))
}

/// The mirror side of replication: a peer pushes its outbox batch and
/// pulls everything it has not applied yet, in one request. Applied rows
/// re-enter this node's outbox (the relay gate), so a change that arrives
/// flows on to the mirror's other peers. The join code is the gate.
pub fn lan_sync_hub_impl(conn: &Connection, args: &Value) -> CmdResult<Value> {
    let given = args["joinCode"].as_str().unwrap_or("");
    if !lan_join_code_matches(&lan_join_code(conn), given) {
        return Err("That join code is not this hotel's; read it again on the host's screen.".into());
    }
    // Stage 4: the hosted mirror (Benedict, Dec 18 2026). A mirror a
    // Developer just deployed is empty: no hotel lives there yet. The
    // FIRST machine that joins hands the mirror the hotel's full copy
    // (seedPush) and the mirror adopts it; every later machine seeds from
    // the mirror as usual. The handover happens once: a mirror that
    // already holds a hotel refuses a seed, so no peer can ever overwrite
    // the hotel with its own copy.
    let mirror_empty = hotel_name(conn).is_empty();
    let seed_push = args["seedPush"].as_bool().unwrap_or(false);
    if seed_push && !mirror_empty {
        return Err("This mirror already holds a hotel; only the first machine to join hands it over.".into());
    }
    // A mirror with no hotel absorbs nothing yet: an ordinary push would
    // fill it piecemeal before the adoption handshake ever runs, and the
    // seed that follows would then find a mirror that already looks
    // populated. The spoke re-sends with its full copy on the next round
    // trip, so deferring here loses nothing.
    let defer_push = mirror_empty && !seed_push;
    let peer = args["nodeId"].as_str().unwrap_or("").to_string();
    let mut applied = json!({});
    if !defer_push {
        if let Some(batch) = args.get("push").filter(|b| b.is_object()) {
            if batch["entries"].as_array().map(|e| !e.is_empty()).unwrap_or(false) {
                applied = apply_batch_relay(conn, batch)?;
            }
        }
    }
    let acked = args["ackedUpTo"].as_i64().unwrap_or(0);
    if acked > 0 && !peer.is_empty() {
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![format!("sync_acked_{}", peer), acked.to_string()],
        )
        .map_err(|e| e.to_string())?;
    }
    let seed = args["seed"].as_bool().unwrap_or(false);
    let since = args["sinceRowid"].as_i64().unwrap_or(0);
    let mut batch = if seed {
        export_seed(conn)?
    } else {
        export_batch(conn, since, 1000)?
    };
    // Do not hand a peer back what it pushed: a relayed entry carries the
    // pushing node's id in its payload's __relay mark (the sync gate's
    // value at write time). The hub's own writes carry no mark, so its
    // later edit of a peer-created row always reaches the peer; the old
    // filter that read the row's origin_node swallowed exactly those.
    if !peer.is_empty() {
        let max_all = batch["entries"]
            .as_array()
            .map(|e| e.iter().filter_map(|x| x["rowid"].as_i64()).max().unwrap_or(0))
            .unwrap_or(0)
            .max(batch["maxRowid"].as_i64().unwrap_or(0))
            .max(since);
        batch["maxRowid"] = json!(max_all);
        if let Some(entries) = batch["entries"].as_array_mut() {
            entries.retain(|e| {
                e["payload"]["__relay"].as_str().map(|r| r != peer).unwrap_or(true)
            });
        }
    }
    // The seed's own cursor answers with the hub's real outbox end, so the
    // run after a seed asks only for what changed since it.
    let cursor = conn
        .query_row("SELECT COALESCE(MAX(rowid), 0) FROM sync_outbox", [], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "ok": true,
        "applied": applied,
        "nodeId": node_id(conn),
        "batch": batch,
        "seed": seed,
        "needsSeed": mirror_empty,
        "cursor": cursor
    }))
}

/// The spoke side: push this node's outbox to its mirror, then pull and
/// apply the mirror's batch for it, seeding the first time from a full
/// snapshot so the machine holds the hotel and works offline between
/// syncs. One round trip does both directions.
pub fn lan_sync_run_impl(conn: &Connection, args: &Value) -> CmdResult<Value> {
    // Target: an explicit address wins (the join flow and the tests pass
    // one), then the machine's stored mirror.
    let explicit_url = args["url"].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let explicit_addr = args["addr"].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (base, mut code) = if let Some(url) = explicit_url {
        (normalize_base(&url), args["joinCode"].as_str().unwrap_or("").to_string())
    } else if let Some(addr) = explicit_addr {
        (
            format!("http://{}:{}", addr, args["port"].as_u64().unwrap_or(LAN_PORT as u64)),
            args["joinCode"].as_str().unwrap_or("").to_string(),
        )
    } else {
        let cloud = lan_cloud_read(conn);
        if cloud.is_null() {
            return Err("No replication target is configured on this machine; join the hotel's host or mirror first.".into());
        }
        (cloud["url"].as_str().unwrap_or("").to_string(), cloud["code"].as_str().unwrap_or("").to_string())
    };
    if base.is_empty() {
        return Err("The mirror's address is required.".into());
    }
    if code.is_empty() {
        if let Some(cloud) = lan_cloud_read(conn).as_object() {
            code = cloud["code"].as_str().unwrap_or("").to_string();
        }
    }
    if code.is_empty() {
        return Err("The mirror's join code is required; read it on the mirror machine's screen.".into());
    }
    let seeded: bool = conn
        .query_row(
            "SELECT 1 FROM meta WHERE key = ?1",
            params![SYNC_SEEDED_KEY],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .is_some();
    let mut hub_node = args["nodeId"].as_str().unwrap_or("").to_string();
    if hub_node.is_empty() {
        // A caller joining by address carries no node id; the one this
        // machine synced with last names the peer the cursor belongs to,
        // so the second run asks only for what changed since the seed.
        hub_node = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'sync_last_hub'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
    }
    let cursor = if hub_node.is_empty() { 0 } else { pull_since(conn, &hub_node)? };
    // The first pull with a mirror seeds the full copy; after that only
    // the changes flow.
    let seed_flag = !seeded;
    let seed = seed_flag;
    let push = export_batch(conn, 0, 1000)?;
    let pushed_count = push["entries"].as_array().map(|e| e.len()).unwrap_or(0);
    let pushed_max = push["maxRowid"].as_i64().unwrap_or(0);
    let mut handed_over = false;
    let reply = http_post_json_url(
        &base,
        "/cmd",
        &json!({ "cmd": "lan_sync", "args": {
            "nodeId": node_id(conn),
            "joinCode": code,
            "push": push,
            "ackedUpTo": cursor,
            "sinceRowid": cursor,
            "seed": seed
        } }),
        std::time::Duration::from_secs(20),
    )?;
    if reply["ok"] != json!(true) {
        return Err(reply["error"].as_str().unwrap_or("The mirror refused the sync").to_string());
    }
    // Stage 4: the mirror just said it is empty (needsSeed). The first
    // machine that joins hands it the hotel's full copy and the mirror
    // adopts it; an empty machine must not seed an empty mirror with
    // nothing. The mirror now holds the complete state, pending entries
    // included, so the whole outbox retires at once afterwards.
    let reply = if reply["needsSeed"].as_bool().unwrap_or(false) {
        handed_over = true;
        let has_hotel: Option<i64> = conn
            .query_row("SELECT 1 FROM hotel_profile WHERE setup_complete = 1 LIMIT 1", [], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if has_hotel.is_none() {
            return Err(
                "The mirror is empty and this machine holds no hotel yet; run the setup on the hotel's own machine first.".into(),
            );
        }
        let seed = export_seed(conn)?;
        http_post_json_url(
            &base,
            "/cmd",
            &json!({ "cmd": "lan_sync", "args": {
                "nodeId": node_id(conn),
                "joinCode": code,
                "seedPush": true,
                "push": seed,
                "ackedUpTo": 0,
                "sinceRowid": 0,
                // Always a seed round: the reply's cursor becomes this
                // machine's fresh baseline against the mirror, even when
                // this machine had synced an older copy of it before (a
                // recreated mirror starts its outbox from rowid 1 again).
                "seed": true
            } }),
            std::time::Duration::from_secs(120),
        )?
    } else {
        reply
    };
    if reply["ok"] != json!(true) {
        return Err(reply["error"].as_str().unwrap_or("The mirror refused the sync").to_string());
    }
    // The mirror accepted the push: retire those entries locally. After a
    // handover the mirror holds the complete state, pending entries
    // included, so the whole outbox retires at once.
    if handed_over {
        ack_pushed(conn, i64::MAX)?;
    } else if pushed_max > 0 {
        ack_pushed(conn, pushed_max)?;
    }
    let hub_node = reply["nodeId"].as_str().unwrap_or("").to_string();
    let batch = reply["batch"].clone();
    let entries = batch["entries"].as_array().map(|e| e.len()).unwrap_or(0);
    if entries > 0 {
        apply_batch(conn, &batch)?;
    }
    let new_cursor = if reply["seed"].as_bool().unwrap_or(false) {
        reply["cursor"].as_i64().unwrap_or(0)
    } else if entries > 0 {
        batch["maxRowid"].as_i64().unwrap_or(cursor)
    } else {
        cursor
    };
    if !hub_node.is_empty() {
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![format!("sync_seen_{}", hub_node), new_cursor.to_string()],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('sync_last_hub', ?1) ON CONFLICT(key) DO UPDATE SET value = ?1",
            params![hub_node],
        )
        .map_err(|e| e.to_string())?;
    }
    if seed {
        conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, '1') ON CONFLICT(key) DO UPDATE SET value = '1'",
            params![SYNC_SEEDED_KEY],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(json!({
        "ok": true,
        "pushed": pushed_count,
        "pulled": entries,
        "seeded": seed,
        "handedOver": handed_over,
        "cursor": new_cursor,
        "applied": reply["applied"]
    }))
}

/// The online join: verify the hotel's mirror at an address with its join
/// code, store it as this machine's replication target, and pull the seed
/// so the machine holds the full hotel and works offline between syncs.
pub fn lan_online_join_impl(conn: &Connection, payload: Value) -> CmdResult<Value> {
    let url = payload["url"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|u| normalize_base(&u));
    let (base, addr, port) = match url {
        Some(u) => (u, String::new(), 0u16),
        None => {
            let addr = payload["addr"]
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or("The mirror's address is required.")?;
            let port = payload["port"].as_u64().unwrap_or(LAN_PORT as u64) as u16;
            (format!("http://{}:{}", addr, port), addr, port)
        }
    };
    let code = payload["joinCode"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("The mirror's join code is required; read it on the mirror machine's screen.")?;
    let hello = http_post_json_url(
        &base,
        "/lan/hello",
        &json!({ "cmd": "lan_hello", "args": { "joinCode": code } }),
        std::time::Duration::from_secs(10),
    )?;
    if hello["ok"] != json!(true) {
        return Err(hello["error"].as_str().unwrap_or("The mirror refused the connection").to_string());
    }
    let mut record = json!({
        "url": base,
        "code": code,
        "joined": true,
        "hotelName": hello["hotelName"].as_str().unwrap_or(""),
        "hotelId": hello["hotelId"].as_str().unwrap_or(""),
        "joinedAt": now_utc()
    });
    if !addr.is_empty() {
        record["addr"] = json!(addr);
        record["port"] = json!(port);
    }
    // A different mirror than before starts its sync history afresh.
    let previous = lan_cloud_read(conn);
    if previous["url"].as_str().map(|u| u != base).unwrap_or(true) {
        let _ = conn.execute("DELETE FROM meta WHERE key = 'sync_seeded'", []);
        let _ = conn.execute("DELETE FROM meta WHERE key LIKE 'sync_seen_%'", []);
    }
    lan_cloud_write(conn, &record)?;
    let sync = lan_sync_run_impl(conn, &json!({}))?;
    if record["hotelName"].as_str().unwrap_or("").is_empty() {
        // A mirror that was empty learns the hotel from the machine that
        // handed it over: read the identity again now that the handshake
        // has run, so the join result and the stored record carry the
        // hotel's real name.
        if let Ok(hello) = http_post_json_url(
            &base,
            "/lan/hello",
            &json!({ "cmd": "lan_hello", "args": { "joinCode": code } }),
            std::time::Duration::from_secs(10),
        ) {
            let name = hello["hotelName"].as_str().unwrap_or("").to_string();
            if !name.is_empty() {
                record["hotelName"] = json!(name);
                record["hotelId"] = hello["hotelId"].clone();
                lan_cloud_write(conn, &record)?;
            }
        }
    }
    Ok(json!({ "ok": true, "hotelName": record["hotelName"], "hotelId": record["hotelId"], "sync": sync }))
}

// ---- The HTTP host ----

/// One listening host. `stop` takes it down cleanly; dropping it unblocks
/// the workers without waiting for them.
pub struct LanServer {
    stop: Arc<AtomicBool>,
    server: Arc<tiny_http::Server>,
    workers: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

/// Start serving the command surface. Binds every interface (0.0.0.0):
/// the point is the other machines on the premises network. The first
/// listen may raise the operating system's firewall prompt on the host;
/// that is the network feature working, and the user allows it once.
pub fn start(db: Arc<Mutex<Connection>>, port: u16) -> std::io::Result<LanServer> {
    let server = tiny_http::Server::http(("0.0.0.0", port)).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!("could not listen on port {port}: {e}"),
        )
    })?;
    let server = Arc::new(server);
    let stop = Arc::new(AtomicBool::new(false));
    let mut workers = Vec::new();
    for _ in 0..4 {
        let server = server.clone();
        let db = db.clone();
        let stop = stop.clone();
        workers.push(std::thread::spawn(move || loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let mut request = match server.recv() {
                Ok(r) => r,
                Err(_) => break, // the server was unblocked for shutdown
            };
            serve_one(request, &db);
        }));
    }
    // The discovery listener answers "who is hosting here?" pings so a
    // client machine finds this hotel by name instead of typing an
    // address. It shares the host's lifetime: the same stop flag ends it.
    {
        let db = db.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            let socket = match std::net::UdpSocket::bind(("0.0.0.0", LAN_DISCOVERY_PORT)) {
                Ok(s) => s,
                Err(_) => return, // another instance already answers; discovery is a convenience
            };
            let _ = socket.set_read_timeout(Some(std::time::Duration::from_millis(500)));
            let mut buf = [0u8; 256];
            loop {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                match socket.recv_from(&mut buf) {
                    Ok((n, src)) if buf[..n].starts_with(DISCOVERY_MAGIC) => {
                        let reply = match db.lock() {
                            Ok(conn) => lan_identity(&conn),
                            Err(_) => continue,
                        };
                        let _ = socket.send_to(reply.to_string().as_bytes(), src);
                    }
                    _ => continue,
                }
            }
        });
    }
    Ok(LanServer { stop, server, workers: Mutex::new(workers) })
}

impl LanServer {
    /// Take the server down: the workers finish their current request and
    /// the port frees. Safe to call more than once.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // tiny_http's unblock wakes exactly ONE thread stuck in recv(); with
        // four workers waiting, each needs its own wake or the joins below
        // never return (found by the stage-2 suite hanging in stop, Benedict,
        // Dec 18 2026).
        for _ in 0..4 {
            self.server.unblock();
        }
        if let Ok(mut guard) = self.workers.lock() {
            for worker in guard.drain(..) {
                let _ = worker.join();
            }
        }
    }
}

impl Drop for LanServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for _ in 0..4 {
            self.server.unblock();
        }
    }
}

fn dispatch_locked(db: &Mutex<Connection>, cmd: &str, args: &Value) -> CmdResult<Value> {
    let mut conn = db
        .lock()
        .map_err(|_| "The host\u{2019}s database is busy; try again in a moment".to_string())?;
    // The network is not the shell: a request without a session reaches
    // only what must work before anybody has signed in (the login itself,
    // the wizard's reads, the sync handshake, which carries the join code
    // instead). Everything else needs a real session token, so a stranger
    // on the network cannot list the hotel's rooms or read its books.
    let open = matches!(cmd, "login" | "prefs_get" | "profile_get" | "lan_sync") // audit Dec 19 2026: the dead "get_state" entry is gone, no dispatch arm serves it
        || cmd.starts_with("setup");
    let token = os(args, "token").unwrap_or_default();
    let authed = !token.is_empty() && session_viewer_role(&conn, &token).is_ok();
    if !open && !authed {
        return Ok(json!({ "ok": false, "error": "Sign in to use this host." }));
    }
    dispatch(&mut conn, cmd, args)
}

/// One request in, one JSON envelope out. The envelope is the app's own:
/// the `*_impl` functions already answer `{ ok: true, ... }` and an Err
/// string, so the network carries exactly what the shell would show.
fn serve_one(mut request: tiny_http::Request, db: &Mutex<Connection>) {
    let path = request.url().split('?').next().unwrap_or("").to_string();
    let method = request.method().clone();
    let (status, reply) = if method == tiny_http::Method::Options {
        // The client's browser context asks before its first cross-origin
        // command; the preflight gets the same open answer.
        (200, json!({ "ok": true }))
    } else if path == "/lan/hello" || path == "lan/hello" {
        read_and_hello(&mut request, db)
    } else if method != tiny_http::Method::Post || (path != "/cmd" && path != "cmd") {
        (
            404,
            json!({ "ok": false, "error": "Unknown endpoint; POST /cmd with { cmd, args }" }),
        )
    } else {
        let mut body = Vec::new();
        let read = {
            let mut reader = request.as_reader().take((MAX_BODY_BYTES + 1) as u64);
            reader.read_to_end(&mut body)
        };
        match read {
            Err(_) => (400, json!({ "ok": false, "error": "The request body could not be read" })),
            Ok(_) if body.len() > MAX_BODY_BYTES => {
                (413, json!({ "ok": false, "error": "The request is too large" }))
            }
            Ok(_) => match serde_json::from_slice::<Value>(&body) {
                Err(_) => (400, json!({ "ok": false, "error": "The request body is not valid JSON" })),
                Ok(req) => {
                    let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let args = req.get("args").cloned().unwrap_or_else(|| json!({}));
                    if cmd.is_empty() {
                        (400, json!({ "ok": false, "error": "The request names no command" }))
                    } else {
                        match dispatch_locked(db, &cmd, &args) {
                            Ok(value) => {
                                // The network envelope is uniform: a reply
                                // that already carries ok passes through
                                // (login, the sync handshake); a bare
                                // result, a list for example, is wrapped so
                                // a LAN client can always read ok/error.
                                // A command result that is an object
                                // already answers in the app's own shape
                                // (the profile, login, the sync
                                // handshake); a bare list is wrapped so a
                                // LAN client can always read ok/error.
                                let reply = if value.is_object() {
                                    value
                                } else {
                                    json!({ "ok": true, "data": value })
                                };
                                (200, reply)
                            }
                            Err(e) => (200, json!({ "ok": false, "error": e })),
                        }
                    }
                }
            },
        }
    };
    let mut response = tiny_http::Response::from_string(reply.to_string()).with_status_code(status);
    // The client's commands come from the webview's own origin, so the
    // host answers cross-origin on purpose: the session and role gates
    // guard the data, not the browser's same-origin rule.
    for (name, value) in [
        ("Access-Control-Allow-Origin", "*"),
        ("Access-Control-Allow-Headers", "Content-Type"),
        ("Access-Control-Allow-Methods", "POST, OPTIONS"),
    ] {
        if let Ok(header) = tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            response.add_header(header);
        }
    }
    let _ = request.respond(response);
}

/// The hello the client's first contact answers: who this hotel is, and
/// whether the join code the caller brought is this hotel's. The reply
/// never carries the code itself.
fn read_and_hello(request: &mut tiny_http::Request, db: &Mutex<Connection>) -> (u16, Value) {
    let mut body = Vec::new();
    let read = {
        let mut reader = request.as_reader().take((MAX_BODY_BYTES + 1) as u64);
        reader.read_to_end(&mut body)
    };
    let req = read
        .ok()
        .and_then(|_| serde_json::from_slice::<Value>(&body).ok())
        .unwrap_or_else(|| json!({}));
    let given = req
        .get("joinCode")
        .and_then(|v| v.as_str())
        .or_else(|| req.get("args").and_then(|a| a.get("joinCode")).and_then(|v| v.as_str()))
        .map(|s| s.to_string());
    let conn = match db.lock() {
        Ok(c) => c,
        Err(_) => {
            return (
                200,
                json!({ "ok": false, "error": "The host's database is busy; try again in a moment" }),
            )
        }
    };
    if let Some(code) = given {
        if !lan_join_code_matches(&lan_join_code(&conn), &code) {
            return (
                200,
                json!({ "ok": false, "error": "That join code is not this hotel's; read it again on the host's screen" }),
            );
        }
    }
    (200, lan_identity(&conn))
}
