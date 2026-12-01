#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod dataset;
mod model;
mod recent;
mod review;
mod session;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(session::Session::default())
        .invoke_handler(tauri::generate_handler![
            commands::start_scan,
            commands::pause_scan,
            commands::resume_scan,
            commands::cancel_scan,
            commands::review,
            commands::set_stays,
            commands::swap,
            commands::apply,
            commands::undo,
            commands::model,
            commands::open_dataset,
            commands::recent,
            commands::forget,
            commands::check_dest,
            commands::open_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tampi");
}
