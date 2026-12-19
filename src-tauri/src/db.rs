//! Thin Tauri command wrappers. All of this module's logic lives in the
//! `macsuite-core` crate (core/), which compiles and tests without Tauri
//! anywhere (Benedict's standard, Dec 15 2026).
pub use macsuite_core::db::*;
use macsuite_core::backups::{backups_config_get_impl, backups_config_save_impl, backups_list_impl, backups_run_now_impl};
use macsuite_core::reports::{daily_sales_analysis_impl, stock_analysis_impl, stock_entry_add_impl, stock_movements_list_impl, stock_quantities_list_impl};
use serde_json::Value;

#[tauri::command]
pub fn stock_entry_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    stock_entry_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn stock_quantities(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    stock_quantities_list_impl(&conn, token)
}
#[tauri::command]
pub fn stock_movements_list(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    stock_movements_list_impl(&conn, payload, token)
}
#[tauri::command]
pub fn stock_analysis(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    stock_analysis_impl(&conn, payload, token)
}
#[tauri::command]
pub fn daily_sales_analysis(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    daily_sales_analysis_impl(&conn, payload, token)
}

#[tauri::command]
pub fn db_info(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    db_info_impl(&conn)
}
#[tauri::command]
pub fn setup_get_state(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    setup_get_state_impl(&conn)
}
#[tauri::command]
pub fn setup_complete(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    setup_complete_impl(&mut conn, payload)
}
#[tauri::command]
pub fn login(db: tauri::State<Db>, username: String, password: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    login_impl(&conn, username, password)
}
#[tauri::command]
pub fn profile_get(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    profile_get_impl(&conn)
}
#[tauri::command]
pub fn prefs_get(db: tauri::State<Db>, username: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    prefs_get_impl(&conn, username)
}
#[tauri::command]
pub fn prefs_set(db: tauri::State<Db>, username: String, key: String, value: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    prefs_set_impl(&conn, username, key, value)
}
#[tauri::command]
pub fn dashboard_stats(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    dashboard_stats_impl(&conn)
}
#[tauri::command]
pub fn rooms_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    rooms_list_impl(&conn)
}
#[tauri::command]
pub fn room_types_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    room_types_list_impl(&conn)
}
#[tauri::command]
pub fn room_type_add(db: tauri::State<Db>, name: String, rate_kobo: i64, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    room_type_add_impl(&mut conn, name, rate_kobo, token)
}

#[tauri::command]
pub fn room_type_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    room_type_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn room_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    room_update_impl(&mut conn, payload, token)
}

#[tauri::command]
pub fn discipline_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::discipline::discipline_add_impl(&conn, payload, token)
}
#[tauri::command]
pub fn discipline_resolve(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::discipline::discipline_resolve_impl(&conn, payload, token)
}
#[tauri::command]
pub fn discipline_list(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::discipline::discipline_list_impl(&conn, token)
}
#[tauri::command]
pub fn staff_activity(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::discipline::staff_activity_impl(&conn, payload, token)
}
#[tauri::command]
pub fn statistics_overview(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::statistics::statistics_overview_impl(&conn, payload, token)
}
#[tauri::command]
pub fn settings_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::db::settings_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn mail_config_get(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::db::mail_config_get_impl(&conn, token)
}
#[tauri::command]
pub fn mail_config_save(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::db::mail_config_save_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn mail_send(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().map_err(|_| "The database is busy")?;
    macsuite_core::db::mail_send_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn menu_items_list(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    menu_items_list_impl(&conn, token)
}
#[tauri::command]
pub fn menu_item_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    menu_item_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn menu_item_delete(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    menu_item_delete_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn menu_item_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    menu_item_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn laundry_services_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    laundry_services_list_impl(&conn)
}
#[tauri::command]
pub fn laundry_service_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    laundry_service_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn laundry_service_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    laundry_service_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn laundry_service_delete(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    laundry_service_delete_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn charges_summary(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    charges_summary_impl(&conn, payload, token)
}
#[tauri::command]
pub fn license_generate(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    license_generate_impl(&conn, payload, token)
}
#[tauri::command]
pub fn license_accept(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    license_accept_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn licenses_list(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    licenses_list_impl(&conn, token)
}
#[tauri::command]
pub fn booking_line_discount(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    macsuite_core::desk::booking_line_discount_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn license_expiry_check(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    license_expiry_check_impl(&conn, token)
}
#[tauri::command]
pub fn room_add(db: tauri::State<Db>, number: String, type_name: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    room_add_impl(&mut conn, number, type_name, token)
}
#[tauri::command]
pub fn staff_list(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let viewer_role = session_viewer_role(&conn, &token)?;
    staff_list_impl(&conn, &viewer_role)
}
#[tauri::command]
pub fn org_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    org_list_impl(&conn)
}
#[tauri::command]
pub fn org_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    org_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn org_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    org_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn staff_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    staff_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn staff_update(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    staff_update_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn memo_add(db: tauri::State<Db>, body: String, author: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    memo_add_impl(&conn, body, author)
}
#[tauri::command]
pub fn memo_list(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    memo_list_impl(&conn)
}
#[tauri::command]
pub fn memo_save(db: tauri::State<Db>, token: String, body: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    memo_save_impl(&conn, token, body)
}
#[tauri::command]
pub fn deployment_get(db: tauri::State<Db>, token: Option<String>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    deployment_get_impl(&conn, token.unwrap_or_default())
}
#[tauri::command]
pub fn deployment_unlock(db: tauri::State<Db>, password: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    deployment_unlock_impl(&conn, password)
}
#[tauri::command]
pub fn deployment_set(db: tauri::State<Db>, payload: Value, token: Option<String>) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    deployment_set_impl(&mut conn, payload, token.unwrap_or_default())
}
#[tauri::command]
pub fn sync_status(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    sync_status_impl(&conn, token)
}


// ---- Automatic rolling backups (Benedict's backup plan, Dec 19 2026).
// The default folder is the app's own data folder, managed at startup. ----
#[tauri::command]
pub fn backups_config_get(db: tauri::State<Db>, dir: tauri::State<std::path::PathBuf>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    backups_config_get_impl(&conn, token, &dir)
}
#[tauri::command]
pub fn backups_config_save(db: tauri::State<Db>, dir: tauri::State<std::path::PathBuf>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    backups_config_save_impl(&conn, payload, token, &dir)
}
#[tauri::command]
pub fn backups_run_now(db: tauri::State<Db>, dir: tauri::State<std::path::PathBuf>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    backups_run_now_impl(&conn, token, &dir)
}
#[tauri::command]
pub fn backups_list(db: tauri::State<Db>, dir: tauri::State<std::path::PathBuf>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    backups_list_impl(&conn, token, &dir)
}