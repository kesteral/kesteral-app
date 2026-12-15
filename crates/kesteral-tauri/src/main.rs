#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod protocol;
mod state;
mod usersearch;

use kesteral_core::models::{Settings, Theme};
use kesteral_core::paths::DataPaths;
use kesteral_core::{db, files, settings};
use tauri::window::Color;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;

fn main() {
    let app = tauri::Builder::default()
        // Must come first: a second launch just brings the open window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| focus_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("kesteral", protocol::handle)
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard,
            commands::get_double_check,
            commands::get_settings,
            commands::save_settings,
            commands::list_people,
            commands::get_person,
            commands::create_person,
            commands::update_person,
            commands::delete_person,
            commands::set_pinned,
            commands::set_tags,
            commands::all_tags,
            commands::list_points,
            commands::add_point,
            commands::update_point,
            commands::delete_point,
            commands::list_notes,
            commands::create_note,
            commands::update_note,
            commands::delete_note,
            commands::are_connected,
            commands::connect_from_note,
            commands::list_person_files,
            commands::list_files,
            commands::file_info,
            commands::update_file_link,
            commands::set_avatar,
            commands::remove_file,
            commands::set_file_voice,
            commands::convert_to_mp3,
            commands::read_text_file,
            commands::add_files_from_paths,
            commands::upload_file,
            commands::open_link,
            commands::open_file_externally,
            commands::user_search,
            commands::stop_user_search,
            commands::data_folder,
        ])
        .setup(|app| {
            let paths = data_paths(app.handle())?;
            paths.ensure()?;
            let conn = db::open(&paths.db(), &paths.backups())?;
            // Older files of a type the app now understands (such as audio) get recognised.
            let _ = files::refresh_unknown_types(&conn, &paths);
            let saved = settings::load(&paths.settings());

            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Kesteral")
                .inner_size(1360.0, 860.0)
                .min_inner_size(900.0, 600.0)
                .center()
                .background_color(background(saved.theme))
                .initialization_script(boot_script(&saved))
                .build()?;

            app.manage(AppState::new(paths, conn, saved));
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

fn data_paths(app: &AppHandle) -> Result<DataPaths, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or("The program folder can't be found.")?;
    let user_data = app.path().data_dir()?;
    Ok(DataPaths::choose(exe_dir, &user_data, cfg!(debug_assertions)))
}

/// Writes everything to the database file before the process ends.
fn flush(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(conn) = state.db.lock() {
            let _ = db::checkpoint(&conn);
        }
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

/// Matches `--bg` in tokens.css so the window never flashes the wrong color.
fn background(theme: Theme) -> Color {
    match theme {
        Theme::Dark => Color(0x0A, 0x0A, 0x0B, 0xFF),
        Theme::Light => Color(0xFA, 0xFA, 0xFB, 0xFF),
    }
}

/// Applies the saved theme before first paint and hands the settings to the UI.
/// Release builds also turn off the browser's own menu and reload/print keys, which don't belong in an app.
fn boot_script(s: &Settings) -> String {
    let json = serde_json::to_string(s).unwrap_or_else(|_| "{}".into());
    let lockdown = if cfg!(debug_assertions) {
        ""
    } else {
        "document.addEventListener('contextmenu', function (e) {
           var t = e.target;
           var editable = t && (t.closest('input, textarea, [contenteditable]') || (window.getSelection() + '').length);
           if (!editable) e.preventDefault();
         });
         document.addEventListener('keydown', function (e) {
           var k = (e.key || '').toLowerCase();
           var mod = e.ctrlKey || e.metaKey;
           if (k === 'f5' || (mod && (k === 'r' || k === 'p' || k === 'u' || k === 'j')) || (mod && e.shiftKey && k === 'i')) {
             e.preventDefault();
           }
         }, true);"
    };
    format!(
        "window.__KESTERAL_SETTINGS__ = {json};
         (function () {{
           var set = function () {{
             var el = document.documentElement;
             if (el && !el.dataset.theme) el.dataset.theme = {theme:?};
           }};
           set();
           document.addEventListener('readystatechange', set);
           {lockdown}
         }})();",
        theme = s.theme.as_str()
    )
}
