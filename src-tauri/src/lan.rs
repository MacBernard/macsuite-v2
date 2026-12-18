//! LAN host mode's shell side (stage 1, Benedict, Dec 18 2026): the running
//! server's lifetime and the Settings switch that starts and stops it. The
//! serving and the dispatching live in macsuite-core (core/src/lan.rs);
//! this module only owns the switch.
use crate::db::{CmdResult, Db};
use macsuite_core::lan::{lan_host_get_impl, lan_host_set_impl, start, LanServer, LAN_PORT};
use serde_json::{json, Value};
use std::sync::Mutex;

/// The server, when this machine is hosting. The Mutex lets the Settings
/// switch start and stop it while the app runs.
pub struct LanState(pub Mutex<Option<LanServer>>);

fn serve(db: &Db) -> Result<LanServer, String> {
    start(db.0.clone(), LAN_PORT)
        .map_err(|e| format!("The host could not open port {LAN_PORT}: {e}"))
}

#[tauri::command]
pub fn lan_host_get(db: tauri::State<Db>, lan: tauri::State<LanState>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    let mut res = lan_host_get_impl(&conn, token)?;
    res["running"] = Value::Bool(lan.0.lock().map(|g| g.is_some()).unwrap_or(false));
    Ok(res)
}

/// The switch: store the choice, then start or stop the server to match. A
/// start that fails (another program holds the port) reverts the stored
/// choice, so the panel never shows a lie.
#[tauri::command]
pub fn lan_host_set(db: tauri::State<Db>, lan: tauri::State<LanState>, on: bool, token: String) -> CmdResult<Value> {
    {
        let conn = db.0.lock().unwrap();
        lan_host_set_impl(&conn, on, &token)?;
    }
    let mut guard = lan.0.lock().unwrap();
    if on {
        if guard.is_none() {
            match serve(&db) {
                Ok(server) => *guard = Some(server),
                Err(e) => {
                    let conn = db.0.lock().unwrap();
                    let _ = lan_host_set_impl(&conn, false, &token);
                    return Err(e);
                }
            }
        }
    } else if let Some(server) = guard.take() {
        server.stop();
    }
    Ok(json!({ "ok": true, "enabled": on, "running": guard.is_some(), "port": LAN_PORT }))
}
