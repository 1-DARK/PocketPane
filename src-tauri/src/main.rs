mod hotspot;

fn main() {
    tauri::Builder::default()
        .manage(hotspot::Connection::default())
        .invoke_handler(tauri::generate_handler![
            hotspot::connect_phone,
            hotspot::session_status,
            hotspot::disconnect_phone,
        ])
        .run(tauri::generate_context!())
        .expect("could not start PocketPane");
}
