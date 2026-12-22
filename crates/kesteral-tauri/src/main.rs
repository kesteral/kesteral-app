#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod protocol;
mod state;
mod usersearch;

use std::time::Duration;

use kesteral_core::models::{Settings, Theme};
use kesteral_core::paths::DataPaths;
use kesteral_core::{db, files, settings, trash};
use tauri::window::Color;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;

fn main() {
    let app = tauri::Builder::default()
        // Must come first: a second launch just brings the open window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| focus_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("kesteral", protocol::handle)
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard,
            commands::map_pins,
            commands::get_profile,
            commands::change_log,
            commands::person_history,
            commands::list_people,
            commands::all_tags,
            commands::create_person,
            commands::update_person,
            commands::delete_people,
            commands::set_pinned,
            commands::set_tags,
            commands::add_tag,
            commands::not_sure,
            commands::add_points,
            commands::update_point,
            commands::rate_point,
            commands::delete_point,
            commands::create_note,
            commands::update_note,
            commands::delete_note,
            commands::get_graph,
            commands::relations,
            commands::are_connected,
            commands::add_connection,
            commands::update_connection,
            commands::delete_connection,
            commands::connect_from_note,
            commands::list_files,
            commands::file_info,
            commands::update_file_link,
            commands::set_avatar,
            commands::set_file_voice,
            commands::remove_files,
            commands::search,
            commands::saved_searches,
            commands::save_search,
            commands::forget_search,
            commands::find_doubles,
            commands::not_a_double,
            commands::combine,
            commands::list_trash,
            commands::restore_trash,
            commands::empty_trash,
            commands::get_settings,
            commands::save_settings,
            commands::add_files_from_paths,
            commands::upload_file,
            commands::convert_to_mp3,
            commands::read_text_file,
            commands::open_file_externally,
            commands::save_file_copy,
            commands::data_folder,
            commands::open_link,
            commands::list_backups,
            commands::create_backup,
            commands::restore_backup,
            commands::export_people,
            commands::import_people,
            commands::user_search,
            commands::stop_user_search,
        ])
        .setup(|app| {
            let paths = data_paths(app.handle())?;
            paths.ensure()?;
            let conn = db::open(&paths.db(), &paths.backups())?;
            let saved = settings::load(&paths.settings());
            // Ready before the window exists, so its first question always gets an answer.
            app.manage(AppState::new(paths, conn, saved.clone())?);

            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Kesteral")
                .inner_size(1360.0, 860.0)
                .min_inner_size(900.0, 600.0)
                .center()
                .background_color(background(saved.theme))
                .initialization_script(boot_script(&saved))
                .build()?;

            let handle = app.handle().clone();
            std::thread::spawn(move || housekeeping(&handle));
            Ok(())
        })
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::Exit = event {
                flush(app);
            }
        }),
        Err(e) => fatal(&format!("Kesteral couldn't start.\n\n{e}")),
    }
}

/// Quiet chores once the window is up: tidying, then scheduled backups for as long as the app runs.
fn housekeeping(app: &AppHandle) {
    let state = app.state::<AppState>();
    std::thread::sleep(Duration::from_secs(5));
    let _ = files::refresh_unknown_types(&state.write(), &state.paths);
    let _ = trash::expire(&state.write());
    let _ = commands::clean_up(&state);
    loop {
        if let Err(e) = commands::scheduled_backup(&state) {
            eprintln!("The scheduled backup failed: {e}");
        }
        std::thread::sleep(Duration::from_secs(30 * 60));
    }
}

fn data_paths(app: &AppHandle) -> Result<DataPaths, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or("The program folder can't be found.")?;
    let user_data = app.path().data_dir()?;
    Ok(DataPaths::choose(exe_dir, &user_data, cfg!(debug_assertions)))
}

/// Writes everything to the database file before the process ends.
fn flush(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let _ = db::checkpoint(&state.write());
    }
}

fn focus_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Shows a startup error even though release builds have no console.
fn fatal(message: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (text, title) = (wide(message), wide("Kesteral"));
        // SAFETY: both strings are valid, NUL-terminated UTF-16 that outlive the call.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
    }
    eprintln!("{message}");
    std::process::exit(1);
}

/// Matches `--bg` in tokens.css, so the window never flashes the wrong color.
fn background(theme: Theme) -> Color {
    match theme {
        Theme::Dark => Color(0x0A, 0x0A, 0x0B, 0xFF),
        Theme::Light => Color(0xF6, 0xF6, 0xF8, 0xFF),
    }
}

/// Applies the saved theme before the first paint and hands the settings to the UI. Release builds
/// also turn off the browser's own menu and reload/print keys, which don't belong in an app.
fn boot_script(s: &Settings) -> String {
    let json = serde_json::to_string(s).unwrap_or_else(|_| "{}".into());
    let lockdown = if cfg!(debug_assertions) { "" } else { include_str!("lockdown.js") };
    format!(
        "window.__KESTERAL_SETTINGS__ = {json};
         (function () {{
           var set = function () {{
             var el = document.documentElement;
             if (el && !el.dataset.theme) el.dataset.theme = {theme:?};
           }};
           set();
           document.addEventListener('readystatechange', set);
         }})();
         {lockdown}",
        theme = s.theme.as_db()
    )
}
