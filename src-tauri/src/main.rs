mod hotspot;
mod pairing;

fn main() {
    tauri::Builder::default()
        .manage(hotspot::Connection::default())
        .invoke_handler(tauri::generate_handler![
            hotspot::listen,
            hotspot::pair_phone,
            hotspot::cancel_pairing,
            hotspot::forget_phone,
            hotspot::connect_phone,
            hotspot::session_status,
            hotspot::disconnect_phone,
        ])
        .run(tauri::generate_context!())
        .expect("could not start PocketPane");
}
