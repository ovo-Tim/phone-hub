mod commands;
mod protocol;
mod rpc_client;
mod serial;

use commands::AppState;
use serial::SerialManager;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_serialplugin::init())
        .setup(|app| {
            // Create the serial manager
            let serial = Arc::new(SerialManager::new(app.handle().clone()));

            // Create and manage the app state
            let state = AppState::new(serial);
            app.manage(state);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_ports,
            commands::connect,
            commands::disconnect,
            commands::get_connected_port,
            commands::check_connection,
            commands::i2c_write,
            commands::i2c_read,
            commands::read_aht20,
            commands::i2c_scan,
            commands::uart_write,
            commands::uart_read,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
