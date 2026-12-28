#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod dataset;
mod model;
mod recent;
mod review;
mod session;

/// The command list; debug builds add the UI evidence writer.
macro_rules! handlers {
    ($($extra:path),*) => {
        tauri::generate_handler![
            commands::start_scan,
            commands::pause_scan,
            commands::resume_scan,
            commands::cancel_scan,
            commands::review,
            commands::set_stays,
            commands::swap,
            commands::apply,
            commands::undo,
            commands::last_move,
            commands::model,
            commands::open_dataset,
            commands::recent,
            commands::forget,
            commands::check_dest,
            commands::open_path,
            $($extra),*
        ]
    };
}

fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(session::Session::default());
    #[cfg(debug_assertions)]
    let builder = builder.invoke_handler(handlers!(commands::save_evidence));
    #[cfg(not(debug_assertions))]
    let builder = builder.invoke_handler(handlers!());
    builder.run(tauri::generate_context!()).expect("error while running Tampi");
}
