// billing and locks live in the macsuite-core crate (core/).
mod accounting;
mod db;
pub mod lan;
mod desk;
mod pos;
mod scan;
mod winstate;

pub use db::*;

use std::sync::Mutex;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            let dir = app.path().app_data_dir().expect("no app data dir");
            std::fs::create_dir_all(&dir).expect("cannot create app data dir");
            let database = db::Db::open(&dir.join("macsuite.db")).expect("cannot open database");
            app.manage(database);
            // The backups stage (Benedict's backup plan, Dec 19 2026) needs
            // the app data folder as the default root of its snapshot folders.
            app.manage(dir.clone());
            // LAN host mode (stage 1): when the last session left the switch
            // on, the server comes back up with the app.
            app.manage(lan::LanState(Mutex::new(None)));
            {
                use tauri::State;
                let db_state = app.state::<db::Db>();
                let serving = {
                    let conn = db_state.0.lock().unwrap();
                    macsuite_core::lan::lan_host_enabled(&conn)
                };
                if serving {
                    match macsuite_core::lan::start(db_state.0.clone(), macsuite_core::lan::LAN_PORT) {
                        Ok(server) => { *app.state::<lan::LanState>().0.lock().unwrap() = Some(server); }
                        Err(_) => { /* the port is held by something else; the panel reports it */ }
                    }
                }
            }
            // Automatic rolling backups (Benedict's backup plan, Dec 19
            // 2026): a background thread wakes every ten minutes and takes
            // the snapshot when the schedule falls due, catching up a
            // missed night after the app was closed. The first wake runs
            // right away, so a fresh install gets its first snapshot at
            // once and a hotel reopening after days gets caught up.
            {
                let conn_arc = app.state::<db::Db>().0.clone();
                let bdir = dir.clone();
                std::thread::spawn(move || loop {
                    if let Ok(conn) = conn_arc.lock() {
                        let _ = macsuite_core::backups::backups_autorun_if_due(&conn, &bdir);
                    }
                    std::thread::sleep(std::time::Duration::from_secs(600));
                });
            }
            if let Some(window) = app.get_webview_window("main") {
                winstate::restore(&window, &dir);
                winstate::track(&window, dir);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            db::setup_get_state,
            db::setup_complete,
            db::login,
            db::profile_get,
            db::db_info,
            desk::profile_update,
            db::prefs_get,
            db::prefs_set,
            db::dashboard_stats,
            db::rooms_list,
            db::room_types_list,
            db::menu_items_list,
            db::menu_item_add,
            db::menu_item_update,
            db::menu_item_delete,
            db::stock_entry_add,
            db::stock_movements_list,
            db::stock_quantities,
            db::stock_analysis,
            db::daily_sales_analysis,
            db::discipline_add,
            db::discipline_resolve,
            db::discipline_list,
            db::staff_activity,
            db::statistics_overview,
            db::laundry_services_list,
            db::laundry_service_add,
            db::laundry_service_update,
            db::laundry_service_delete,
            db::charges_summary,
            db::license_generate,
            db::license_accept,
            db::licenses_list,
            db::license_expiry_check,
            db::booking_line_discount,
            db::backups_config_get,
            db::backups_config_save,
            db::backups_run_now,
            db::backups_list,
            db::deployment_get,
            db::deployment_unlock,
            db::deployment_set,
            db::sync_status,
            db::room_type_add,
            db::room_type_update,
            db::room_add,
            db::room_update,
            db::settings_update,
            db::mail_config_get,
            db::mail_config_save,
            db::mail_send,
            db::staff_list,
            db::staff_add,
            db::org_list,
            db::org_add,
            db::org_update,
            db::staff_update,
            db::memo_add,
            db::memo_list,
            db::memo_save,
            desk::guest_match,
            desk::guests_list,
            desk::guest_add,
            desk::booking_create,
            desk::bookings_list,
            desk::desk_autoclose,
            desk::booking_get,
            desk::booking_cancel,
            desk::booking_no_show,
            desk::booking_check_in,
            desk::booking_check_out,
            desk::booking_extend,
            desk::booking_move,
            desk::booking_change_room,
            desk::room_set_state,
            desk::rooms_board,
            desk::rack_grid,
            desk::keycards_list,
            desk::keycard_deactivate,
            desk::chart_ledger,
            desk::payment_record,
            desk::payment_forfeit,
            desk::feed_config_get,
            desk::feed_config_save,
            desk::feed_poll,
            desk::inbox_list,
            desk::inbox_match,
            desk::inbox_ignore,
            desk::payments_list,
            accounting::expenditure_add,
            accounting::expenditure_list,
            accounting::profit_and_loss,
            accounting::profit_and_loss_year,
            accounting::accounting_kpis,
            accounting::accounting_kpis_occupancy_days,
            accounting::accounting_reports,
            accounting::sales_analysis,
            accounting::accounting_gate,
            accounting::accounting_reconciliation,
            accounting::credit_sale_add,
            accounting::credit_sale_list,
            accounting::credit_collection_add,
            desk::charge_add,
            desk::charge_delete,
            pos::pos_docket_create,
            pos::pos_docket_get,
            pos::pos_dockets_list,
            pos::pos_docket_item_add,
            pos::pos_docket_item_set_qty,
            pos::pos_docket_item_remove,
            pos::pos_docket_set_discount,
            pos::pos_docket_save,
            pos::pos_docket_void,
            pos::pos_payment_add,
            pos::pos_payment_delete,
            pos::pos_service_points,
            pos::pos_payments_list,
            desk::housekeeping_list,
            desk::housekeeping_create,
            desk::housekeeping_set_status,
            desk::housekeeping_assign,
            desk::guest_get,
            desk::guest_update,
            desk::guest_id_image_set,
            desk::guest_id_image_get,
            desk::booking_guest_link,
            desk::booking_guest_unlink,
            scan::scan_id_scanner_list,
            scan::scan_id_scanner_capture,
            lan::lan_host_get,
            lan::lan_host_set,
            lan::lan_discover,
            lan::lan_client_connect,
            lan::lan_client_get,
            lan::lan_join_code_get,
            lan::lan_cloud_get,
            lan::lan_cloud_set,
            lan::lan_sync_run,
            lan::lan_online_join
        ])
        .run(tauri::generate_context!())
        .expect("error while running MacSuite");
}
