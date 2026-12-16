//! Thin Tauri command wrappers for the point of sale. All of the logic
//! lives in the `macsuite-core` crate (core/src/pos.rs), which compiles and
//! tests without Tauri anywhere (Benedict's standard, Dec 15 2026).
pub use macsuite_core::pos::*;
use macsuite_core::db::Db;
use macsuite_core::CmdResult;
use serde_json::Value;

#[tauri::command]
pub fn pos_docket_create(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_create_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn pos_docket_get(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    pos_docket_get_impl(&conn, &id, token)
}
#[tauri::command]
pub fn pos_dockets_list(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    pos_dockets_list_impl(&conn, payload, token)
}
#[tauri::command]
pub fn pos_docket_item_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_item_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn pos_docket_item_set_qty(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_item_set_qty_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn pos_docket_item_remove(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_item_remove_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn pos_docket_set_discount(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_set_discount_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn pos_docket_save(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_save_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn pos_docket_void(db: tauri::State<Db>, id: String, reason: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_docket_void_impl(&mut conn, id, reason, token)
}
#[tauri::command]
pub fn pos_payment_add(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_payment_add_impl(&mut conn, payload, token)
}
#[tauri::command]
pub fn pos_payment_delete(db: tauri::State<Db>, id: String, token: String) -> CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    pos_payment_delete_impl(&mut conn, id, token)
}
#[tauri::command]
pub fn pos_service_points(db: tauri::State<Db>, _token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    pos_service_points_impl(&conn)
}
#[tauri::command]
pub fn pos_payments_list(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    pos_payments_list_impl(&conn, payload, token)
}
