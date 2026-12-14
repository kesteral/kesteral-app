#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

use kesteral_installer::install::{self, Installed, Options, Places};
use kesteral_installer::payload;
use kesteral_installer::update::{self, Update};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What this copy of the setup program can do.
struct Setup {
    places: Places,
    installed: Option<Installed>,
    uninstall_mode: bool,
    /// False when this setup was itself downloaded as an update.
    check_updates: bool,
    /// The newer release found on GitHub, waiting to be downloaded.
    update: Mutex<Option<Update>>,
    /// The whole setup file, read once.
    file: Vec<u8>,
    /// Set after removal, so the uninstaller is cleaned up when the window closes.
    remove_on_exit: Mutex<Option<PathBuf>>,
}

impl Setup {
    fn parts(&self) -> Option<(&[u8], &[u8])> {
        payload::split(&self.file)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    mode: &'static str,
    version: &'static str,
    installed_version: Option<String>,
    dir: String,
    data_dir: String,
    check_updates: bool,
}

#[tauri::command]
fn info(setup: State<'_, Setup>) -> Info {
    let mode = match (&setup.installed, setup.uninstall_mode || setup.parts().is_none()) {
        (Some(_), true) => "uninstall",
        (None, true) => "missing",
        (Some(_), false) => "update",
        (None, false) => "install",
    };
    let dir = setup.installed.as_ref().map_or_else(|| setup.places.default_dir(), |i| i.dir.clone());
    Info {
        mode,
        version: VERSION,
        installed_version: setup.installed.as_ref().map(|i| i.version.clone()),
        dir: dir.display().to_string(),
        data_dir: setup.places.user_data().display().to_string(),
        check_updates: setup.check_updates && mode != "uninstall" && mode != "missing",
    }
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    let picked = app.dialog().file().set_title("Choose where to install Kesteral").blocking_pick_folder()?;
    let path = picked.into_path().ok()?;
    Some(install::normalize_dir(&path).display().to_string())
}

#[derive(Clone, Serialize)]
struct Progress {
    pct: u8,
    text: String,
}

#[tauri::command]
async fn run_install(
    app: AppHandle,
    setup: State<'_, Setup>,
    dir: String,
    desktop: bool,
    start_menu: bool,
) -> Result<String, String> {
    let step = |pct: u8, text: &str| {
        let _ = app.emit("progress", Progress { pct, text: text.into() });
    };
    let (uninstaller, packed) = setup.parts().ok_or("This setup file is incomplete. Download it again.")?;
    if dir.trim().is_empty() {
        return Err("Choose a folder first.".into());
    }
    step(10, "Unpacking");
    let packed = packed.to_vec();
    let app_bytes = tauri::async_runtime::spawn_blocking(move || payload::unpack(&packed))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "This setup file is damaged. Download it again.".to_string())?;
    let opts = Options {
        dir: PathBuf::from(dir.trim()),
        desktop,
        start_menu,
    };
    let exe = install::install(&setup.places, &opts, &app_bytes, uninstaller, VERSION, &step)?;
    Ok(exe.display().to_string())
}

/// The newer version on GitHub, or `None` when this setup is the newest
/// (or GitHub can't be reached, in which case this setup carries on).
#[tauri::command]
async fn check_update(setup: State<'_, Setup>) -> Result<Option<String>, String> {
    let found = tauri::async_runtime::spawn_blocking(|| update::check(VERSION))
        .await
        .map_err(|e| e.to_string())??;
    let version = found.as_ref().map(|u| u.version.clone());
    *setup.update.lock().map_err(|e| e.to_string())? = found;
    Ok(version)
}

/// Downloads the newer setup, starts it and closes this one.
#[tauri::command]
async fn apply_update(app: AppHandle, setup: State<'_, Setup>) -> Result<(), String> {
    let found = setup.update.lock().map_err(|e| e.to_string())?.clone().ok_or("No update to get.")?;
    let dir = std::env::temp_dir().join("kesteral-setup").join("update");
    let emitter = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        update::download(&found, &dir, &|share| {
            let pct = (share * 100.0).round() as u8;
            let _ = emitter.emit("progress", Progress { pct, text: format!("Downloading {pct}%") });
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut cmd = std::process::Command::new(&path);
    cmd.arg(update::SKIP_FLAG);
    cmd.spawn().map_err(|e| format!("Couldn't start the new setup: {e}"))?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn run_uninstall(setup: State<'_, Setup>, delete_data: bool) -> Result<(), String> {
    let dir = setup.installed.as_ref().map(|i| i.dir.clone()).ok_or("Kesteral isn't installed.")?;
    install::uninstall(&setup.places, &dir, delete_data)?;
    if let Ok(mut later) = setup.remove_on_exit.lock() {
        *later = Some(dir);
    }
    Ok(())
}

#[tauri::command]
fn launch(exe: String) -> Result<(), String> {
    install::launch(&PathBuf::from(exe)).map_err(|e| format!("Couldn't open Kesteral: {e}"))
}

#[tauri::command]
fn quit(app: AppHandle, setup: State<'_, Setup>) {
    if let Some(dir) = setup.remove_on_exit.lock().ok().and_then(|mut d| d.take()) {
        install::delete_self_later(&dir);
    }
    app.exit(0);
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![info, check_update, apply_update, pick_folder, run_install, run_uninstall, launch, quit])
        .setup(|app| {
            let path = app.path();
            let places = Places {
                roaming: path.data_dir()?,
                local: path.local_data_dir()?,
                desktop: path.desktop_dir()?,
                uninstall_key: install::UNINSTALL_KEY.into(),
            };
            let file = std::fs::read(std::env::current_exe()?)?;
            let uninstall_mode = std::env::args().any(|a| a == "--uninstall");
            let check_updates = !std::env::args().any(|a| a == update::SKIP_FLAG);
            let installed = install::installed(&places);
            app.manage(Setup {
                places,
                installed,
                uninstall_mode,
                check_updates,
                update: Mutex::new(None),
                file,
                remove_on_exit: Mutex::new(None),
            });

            WebviewWindowBuilder::new(app, "setup", WebviewUrl::default())
                .title(if uninstall_mode { "Remove Kesteral" } else { "Kesteral Setup" })
                .inner_size(520.0, 360.0)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .shadow(true)
                .center()
                .background_color(Color(0x0A, 0x0A, 0x0B, 0xFF))
                // Keep the setup's own web cache out of the user's folders.
                .data_directory(std::env::temp_dir().join("kesteral-setup"))
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start Kesteral Setup");
}
