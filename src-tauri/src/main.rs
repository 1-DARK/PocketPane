mod controls;
mod hotspot;
mod pairing;
mod updates;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(hotspot::Connection::default())
        .invoke_handler(tauri::generate_handler![
            updates::check_update,
            updates::install_update,
            hotspot::listen,
            hotspot::pair_phone,
            hotspot::cancel_pairing,
            hotspot::forget_phone,
            hotspot::connect_phone,
            hotspot::session_status,
            hotspot::phone_input,
            hotspot::disconnect_phone,
        ])
        .run(tauri::generate_context!())
        .expect("could not start PocketPane");
}
