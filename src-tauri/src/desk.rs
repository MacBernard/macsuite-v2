//! Thin Tauri command wrappers. All of this module's logic lives in the
//! `macsuite-core` crate (core/), which compiles and tests without Tauri
//! anywhere (Benedict's standard, Dec 15 2026).
pub use macsuite_core::desk::*;
use macsuite_core::db::Db;
use serde_json::Value;

#[tauri::command]
pub fn guests_list(db: tauri::State<Db>, query: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    guests_list_impl(&conn, query)
}
#[tauri::command]
pub fn guest_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    guest_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn booking_create(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_create_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn bookings_list(db: tauri::State<Db>, status: String, from_date: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    bookings_list_impl(&conn, status, from_date)
}
#[tauri::command]
pub fn booking_get(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    booking_get_impl(&conn, id)
}
#[tauri::command]
pub fn booking_cancel(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_cancel_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn booking_check_in(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_check_in_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn booking_check_out(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_check_out_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn booking_no_show(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_no_show_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn desk_autoclose(db: tauri::State<Db>) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    desk_autoclose_impl(&mut conn)
}
#[tauri::command]
pub fn booking_extend(db: tauri::State<Db>, id: String, new_check_out: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_extend_impl(&mut conn, id, new_check_out, token)
}
#[tauri::command]
pub fn booking_move(db: tauri::State<Db>, id: String, new_check_in: String, source_room_id: Option<String>, new_room_id: Option<String>, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_move_impl(&mut conn, id, new_check_in, source_room_id, new_room_id, token)
}
#[tauri::command]
pub fn booking_change_room(db: tauri::State<Db>, id: String, booking_room_id: String, new_room_id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_change_room_impl(&mut conn, id, booking_room_id, new_room_id, token)
}
#[tauri::command]
pub fn room_set_state(db: tauri::State<Db>, room_id: String, state: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    room_set_state_impl(&mut conn, room_id, state, token)
}
#[tauri::command]
pub fn rooms_board(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    rooms_board_impl(&conn)
}
#[tauri::command]
pub fn rack_grid(db: tauri::State<Db>, start_date: String, days: i64) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    rack_grid_impl(&conn, start_date, days)
}
#[tauri::command]
pub fn keycards_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    keycards_list_impl(&conn)
}
#[tauri::command]
pub fn keycard_deactivate(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    keycard_deactivate_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn chart_ledger(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    chart_ledger_impl(&conn)
}
#[tauri::command]
pub fn payment_record(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    payment_record_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn payment_forfeit(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    payment_forfeit_impl(&mut conn, payload, token)
}

#[tauri::command]
pub fn payments_list(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    payments_list_impl(&conn, payload, token)
}
#[tauri::command]
pub fn charge_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    charge_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn charge_delete(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    charge_delete_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn profile_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    profile_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn housekeeping_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    housekeeping_list_impl(&conn)
}
#[tauri::command]
pub fn housekeeping_create(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    housekeeping_create_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn housekeeping_set_status(db: tauri::State<Db>, id: String, status: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    housekeeping_set_status_impl(&mut conn, id, status, token)
}
#[tauri::command]
pub fn housekeeping_assign(db: tauri::State<Db>, id: String, staff_id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    housekeeping_assign_impl(&mut conn, id, staff_id, token)
}
#[tauri::command]
pub fn guest_get(db: tauri::State<Db>, id: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    guest_get_impl(&conn, id)
}
#[tauri::command]
pub fn guest_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    guest_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn guest_id_image_set(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    guest_id_image_set_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn guest_id_image_get(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    guest_id_image_get_impl(&conn, id, token)
}
#[tauri::command]
pub fn guest_match(db: tauri::State<Db>, phone: String, id_number: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    guest_match_impl(&conn, phone, id_number)
}
#[tauri::command]
pub fn booking_guest_link(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_guest_link_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn booking_guest_unlink(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    booking_guest_unlink_impl(&mut conn, payload, token)
}
// ---- The payment inbox (Benedict, Dec 17 2026) ---------------------------
#[tauri::command]
pub fn feed_config_get(db: tauri::State<Db>, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    feed_config_get_impl(&conn, token)
}
#[tauri::command]
pub fn feed_config_save(db: tauri::State<Db>, payload: Value, token: Option<String>) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    feed_config_save_impl(&mut conn, payload, token.unwrap_or_default())
}
/// The shell's poll: it reads the stored feed, gathers the rows (today the
/// demo feed generates its own rows; the live providers arrive with the
/// next stage) and hands them to the core poll, which normalizes, dedupes
/// and auto-suggests but never posts.
#[tauri::command]
pub fn feed_poll(db: tauri::State<Db>, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    let cfg = macsuite_core::feed::feed_config_read(&conn);
    let provider = cfg["provider"].as_str().unwrap_or("none").to_string();
    if provider == "none" {
        return Err("Configure a payment feed first: press Feed settings".into());
    }
    if provider != "mock" {
        return Err(format!("Live polling for {provider} arrives with the next stage; the demo feed is what polls today."));
    }
    let rows = demo_feed_rows(&conn);
    feed_poll_impl(&mut conn, token, serde_json::json!({ "provider": provider, "rows": rows }))
}
/// One demo credit per poll. Its narration carries the newest open booking's
/// code when there is one, so the auto-suggest and match flow can be walked
/// end to end on any install; a fresh transaction id keeps the dedupe from
/// swallowing the next poll.
fn demo_feed_rows(conn: &rusqlite::Connection) -> Vec<Value> {
    let code: Option<String> = conn
        .query_row(
            "SELECT b.code FROM bookings b WHERE b.deleted_at IS NULL AND b.status != 'cancelled'
             ORDER BY b.created_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    let narration = match &code {
        Some(c) => format!("Demo credit - {c}"),
        None => "Demo credit".to_string(),
    };
    vec![serde_json::json!({
        "txnId": format!("demo-{}", uuid::Uuid::now_v7()),
        "source": "transfer",
        "amountKobo": 250_000i64,
        "occurredAt": macsuite_core::db::now_utc(),
        "narration": narration,
    })]
}
#[tauri::command]
pub fn inbox_list(db: tauri::State<Db>, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    inbox_list_impl(&conn, token)
}
#[tauri::command]
pub fn inbox_match(db: tauri::State<Db>, id: String, booking_id: String, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    inbox_match_impl(&mut conn, token, serde_json::json!({ "id": id, "bookingId": booking_id }))
}
#[tauri::command]
pub fn inbox_ignore(db: tauri::State<Db>, id: String, reason: String, restore: Option<bool>, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    inbox_ignore_impl(&mut conn, token, serde_json::json!({ "id": id, "reason": reason, "restore": restore.unwrap_or(false) }))
}
