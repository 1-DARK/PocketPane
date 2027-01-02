mod controls;
mod hotspot;
mod independent;
mod pairing;
mod updates;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(hotspot::Connection::default())
        .manage(independent::Desktop::default())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.state::<independent::Desktop>().close();
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    app.state::<hotspot::Connection>().stop_listening().await;
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            independent::tools::independent_setup,
            independent::independent_begin,
            independent::independent_devices,
            independent::independent_apps,
            independent::icons::independent_icons,
            independent::independent_launch,
            independent::viewer::independent_embed,
            independent::viewer::independent_tab_input,
            independent::viewer::independent_tab_resync,
            independent::independent_windows,
            independent::independent_close,
            updates::check_update,
            updates::install_update,
            hotspot::enable_mirroring,
            hotspot::disable_mirroring,
            hotspot::pair_phone,
            hotspot::cancel_pairing,
            hotspot::forget_phone,
            hotspot::connect_phone,
            hotspot::session_status,
            hotspot::phone_input,
            hotspot::disconnect_phone,
        ])
        .build(tauri::generate_context!())
        .expect("could not start PocketPane")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<independent::Desktop>().close();
            }
        });
}
