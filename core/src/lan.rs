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
//! gates. Client mode (discovery, one-tap connect) arrives in stage 2.
//! The scanner capture commands stay off the network on purpose: the
//! scanner hangs off the machine standing in front of the guest. And
//! `lan_host_set` stays off it too: a machine-local switch, since a remote
//! off switch would hand every client the power to disconnect the hotel.

use rusqlite::{params, Connection};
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
        "profile_get" => profile_get_impl(conn),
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
        other => Err(format!("Unknown command: {other}")),
    }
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
            serve_one(&mut request, &db);
        }));
    }
    Ok(LanServer { stop, server, workers: Mutex::new(workers) })
}

impl LanServer {
    /// Take the server down: the workers finish their current request and
    /// the port frees. Safe to call more than once.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.server.unblock();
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
        self.server.unblock();
    }
}

fn dispatch_locked(db: &Mutex<Connection>, cmd: &str, args: &Value) -> CmdResult<Value> {
    let mut conn = db
        .lock()
        .map_err(|_| "The host\u{2019}s database is busy; try again in a moment".to_string())?;
    dispatch(&mut conn, cmd, args)
}

/// One request in, one JSON envelope out. The envelope is the app's own:
/// the `*_impl` functions already answer `{ ok: true, ... }` and an Err
/// string, so the network carries exactly what the shell would show.
fn serve_one(request: &mut tiny_http::Request, db: &Mutex<Connection>) {
    let path = request.url().split('?').next().unwrap_or("").to_string();
    let is_post = *request.method() == tiny_http::Method::Post;
    let (status, reply) = if !is_post || (path != "/cmd" && path != "cmd") {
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
                            Ok(value) => (200, value),
                            Err(e) => (200, json!({ "ok": false, "error": e })),
                        }
                    }
                }
            },
        }
    };
    let mut response = tiny_http::Response::from_string(reply.to_string()).with_status_code(status);
    if let Ok(header) =
        tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
    {
        response.add_header(header);
    }
    let _ = request.respond(response);
}
