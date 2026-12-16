//! Thin Tauri command wrappers for the accounting module. All of this
//! module's logic lives in the `macsuite-core` crate (core/).
pub use macsuite_core::accounting::*;
use macsuite_core::db::Db;
use serde_json::Value;

#[tauri::command]
pub fn expenditure_add(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    expenditure_add_impl(&mut conn, payload, token)
}

#[tauri::command]
pub fn expenditure_list(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    expenditure_list_impl(&conn, payload, token)
}

#[tauri::command]
pub fn credit_sale_add(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    credit_sale_add_impl(&mut conn, payload, token)
}

#[tauri::command]
pub fn credit_sale_list(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    credit_sale_list_impl(&conn, payload, token)
}

#[tauri::command]
pub fn credit_collection_add(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let mut conn = db.0.lock().unwrap();
    credit_collection_add_impl(&mut conn, payload, token)
}

#[tauri::command]
pub fn profit_and_loss(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    profit_and_loss_impl(&conn, payload, token)
}

#[tauri::command]
pub fn accounting_kpis(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    accounting_kpis_impl(&conn, payload, token)
}

#[tauri::command]
pub fn accounting_kpis_occupancy_days(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    accounting_kpis_occupancy_days_impl(&conn, payload, token)
}

#[tauri::command]
pub fn profit_and_loss_year(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    profit_and_loss_year_impl(&conn, payload, token)
}
#[tauri::command]
pub fn accounting_reconciliation(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    accounting_reconciliation_impl(&conn, payload, token)
}

#[tauri::command]
pub fn accounting_reports(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    reports_impl(&conn, payload, token)
}

#[tauri::command]
pub fn sales_analysis(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    sales_analysis_impl(&conn, payload, token)
}

#[tauri::command]
pub fn accounting_gate(db: tauri::State<Db>, payload: Value, token: String) -> crate::db::CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    accounting_gate_impl(&conn, payload, token)
}
