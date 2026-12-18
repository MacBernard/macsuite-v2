//! LAN host mode's shell side (stage 1, Benedict, Dec 18 2026): the running
//! server's lifetime and the Settings switch that starts and stops it. The
//! serving and the dispatching live in macsuite-core (core/src/lan.rs);
//! this module only owns the switch.
use crate::db::{CmdResult, Db};
use macsuite_core::lan::{
    lan_client_connect_impl, lan_client_get_impl, lan_cloud_set_impl, lan_discover, lan_host_get_impl,
    lan_host_set_impl, lan_join_code_get_impl, lan_online_join_impl, lan_sync_run_impl,
    lan_sync_target_get_impl, start, LanServer, LAN_PORT,
};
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

// ---- Stage 2 (Benedict, Dec 18 2026): discovery, the one-tap client
// join, and the join code. The offline/online and host/client choice lives
// in the onboarding wizard; these are the commands its screens call. ----

/// The client's scan: who is hosting on this network. A few seconds, then
/// the wizard lists what answered.
#[tauri::command]
pub fn lan_discover(timeout_ms: Option<u64>) -> Result<Vec<Value>, String> {
    Ok(macsuite_core::lan::lan_discover(timeout_ms.unwrap_or(2000)))
}

/// The one-tap join: verify the host, then store it on this machine so
/// every command from now on travels to the host. The client's own
/// database stays empty; the hotel's data lives on the host.
#[tauri::command]
pub fn lan_client_connect(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_client_connect_impl(&conn, payload)
}

/// The stored host, or none: the shell reads this at startup to decide
/// whether this machine is a client.
#[tauri::command]
pub fn lan_client_get(db: tauri::State<Db>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_client_get_impl(&conn)
}

/// The hotel's join code: readable by the wizard before setup (nobody has
/// a session yet) and by the Administrator or the Developer afterwards.
#[tauri::command]
pub fn lan_join_code_get(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_join_code_get_impl(&conn, &token)
}

// ---- Stage 3 (Benedict, Dec 18 2026): online replication over the same
// transport. A machine joined to the hotel's mirror keeps a full local
// copy and pushes and pulls changes; the thin LAN client from stage 2
// keeps routing its commands instead. ----

/// One push-and-pull with this machine's replication target (or the one
/// given). Automatic while the app is open; the button in Settings runs it
/// by hand.
#[tauri::command]
pub fn lan_sync_run(db: tauri::State<Db>, payload: Option<Value>) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_sync_run_impl(&conn, &payload.unwrap_or_else(|| json!({})))
}

/// The online join: verify the hotel's mirror at an address with its join
/// code, store it as this machine's target, and pull the seed.
#[tauri::command]
pub fn lan_online_join(db: tauri::State<Db>, payload: Value) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_online_join_impl(&conn, payload)
}

/// This machine's sync target, or none. Readable by the wizard before
/// setup and by any signed-in role afterwards; the join code never leaves
/// the machine.
#[tauri::command]
pub fn lan_cloud_get(db: tauri::State<Db>, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_sync_target_get_impl(&conn, &token)
}

/// The Developer points this machine at the hotel's mirror, or clears it.
#[tauri::command]
pub fn lan_cloud_set(db: tauri::State<Db>, payload: Value, token: String) -> CmdResult<Value> {
    let conn = db.0.lock().unwrap();
    lan_cloud_set_impl(&conn, payload, &token)
}
