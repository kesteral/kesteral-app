//! Everything the window can ask for. Errors cross over as plain sentences to show the user.
//! All commands run off the window's thread, so it never freezes.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use kesteral_core::files::{self, Prepared};
use kesteral_core::models::*;
use kesteral_core::paths::DataPaths;
use kesteral_core::{
    activity, backup, connections, convert, dashboard, db, doubles, notes, people, points, search, settings, transfer,
    trash, vault,
};
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::state::AppState;

type Reply<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Commands that are one database call: `read` for looking, `write` for changing.
macro_rules! db_commands {
    ($($how:ident $name:ident($($arg:ident: $ty:ty),*) -> $out:ty = |$conn:ident| $body:expr;)*) => { $(
        #[tauri::command(async)]
        pub fn $name(state: State<'_, AppState> $(, $arg: $ty)*) -> Reply<$out> {
            let $conn = &*state.$how();
            $body.map_err(text)
        }
    )* };
}

db_commands! {
    read get_dashboard() -> Dashboard = |c| dashboard::load(c);
    read map_pins() -> Vec<MapPin> = |c| dashboard::map_pins(c);
    read get_profile(id: i64) -> Profile = |c| dashboard::profile(c, id);
    read change_log(before: i64, limit: i64) -> Vec<ActivityItem> = |c| activity::list(c, before, limit.clamp(1, 500));
    read person_history(id: i64) -> Vec<ActivityItem> = |c| activity::for_person(c, id);

    read list_people() -> Vec<PersonSummary> = |c| people::list(c);
    read all_tags() -> Vec<String> = |c| people::all_tags(c);
    write create_person(input: PersonInput) -> Person = |c| people::create(c, &input);
    write update_person(id: i64, input: PersonInput) -> Person = |c| people::update(c, id, &input);
    write delete_people(ids: Vec<i64>) -> Vec<i64> = |c| people::delete(c, &ids);
    write set_pinned(ids: Vec<i64>, pinned: bool) -> () = |c| people::set_pinned(c, &ids, pinned);
    write set_tags(id: i64, tags: Vec<String>) -> Vec<String> = |c| people::set_tags(c, id, &tags);
    write add_tag(ids: Vec<i64>, tag: String) -> () = |c| people::add_tag(c, &ids, &tag);

    read not_sure() -> Vec<OwnedPoint> = |c| points::not_sure(c, 5000);
    write add_points(person_id: i64, inputs: Vec<PointInput>) -> Vec<DataPoint> = |c| points::add(c, person_id, &inputs);
    write update_point(id: i64, input: PointInput) -> DataPoint = |c| points::update(c, id, &input);
    write rate_point(id: i64, confidence: Confidence) -> DataPoint = |c| points::rate(c, id, confidence);
    write delete_point(id: i64) -> i64 = |c| points::delete(c, id);

    write create_note(person_id: i64, body: String) -> Note = |c| notes::create(c, person_id, &body);
    write update_note(id: i64, body: String) -> Note = |c| notes::update(c, id, &body);
    write delete_note(id: i64) -> Option<i64> = |c| notes::delete(c, id);

    read get_graph() -> GraphData = |c| connections::graph(c);
    read relations() -> Vec<String> = |c| connections::relations(c);
    read are_connected(a: i64, b: i64) -> bool = |c| connections::exists_between(c, a, b);
    write add_connection(person_id: i64, input: ConnectionInput) -> Vec<Link> = |c| connections::add(c, person_id, &input);
    write update_connection(person_id: i64, id: i64, input: ConnectionInput) -> Vec<Link> = |c| connections::update(c, person_id, id, &input);
    write delete_connection(id: i64) -> i64 = |c| connections::delete(c, id);
    write connect_from_note(from: i64, to: i64) -> bool = |c| connections::add_from_note(c, from, to);

    read list_files() -> Vec<FileRow> = |c| files::list_all(c);
    read file_info(file_id: i64, person_id: Option<i64>) -> FileInfo = |c| files::info(c, file_id, person_id);
    write update_file_link(person_id: i64, file_id: i64, link: LinkInput) -> () = |c| files::update_link(c, person_id, file_id, &link);
    write set_avatar(person_id: i64, file_id: Option<i64>) -> () = |c| files::set_avatar(c, person_id, file_id);
    write set_file_voice(person_id: i64, file_id: i64, voice: bool) -> () = |c| files::set_voice(c, person_id, file_id, voice);
    write remove_files(person_id: i64, file_ids: Vec<i64>) -> Vec<i64> = |c| files::remove(c, person_id, &file_ids);

    read search(query: String, limit: i64) -> Vec<SearchHit> = |c| search::search(c, &query, limit.clamp(1, 200));
    read saved_searches() -> Vec<SavedSearch> = |c| search::saved(c);
    write save_search(name: String, query: String) -> Vec<SavedSearch> = |c| search::save(c, &name, &query);
    write forget_search(id: i64) -> Vec<SavedSearch> = |c| search::forget(c, id);

    read find_doubles() -> Vec<DoublePair> = |c| doubles::find(c);
    write not_a_double(a: i64, b: i64) -> () = |c| doubles::dismiss(c, a, b);
    write combine(input: CombineInput) -> () = |c| doubles::combine(c, &input);

    read list_trash() -> Vec<TrashItem> = |c| trash::list(c);
    write restore_trash(ids: Vec<i64>) -> () = |c| db::atomic(c, |c| ids.iter().try_for_each(|id| trash::restore(c, *id).map(|_| ())));
}

// ---------- Settings ----------

#[tauri::command(async)]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings().clone()
}

#[tauri::command(async)]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> Reply<()> {
    let mut current = state.settings();
    settings::save(&state.paths.settings(), &settings).map_err(text)?;
    *current = settings;
    Ok(())
}

// ---------- Recently deleted ----------

/// Deletes one thing, or everything in Recently deleted, for good.
#[tauri::command(async)]
pub fn empty_trash(state: State<'_, AppState>, only: Option<i64>) -> Reply<()> {
    trash::empty(&state.write(), only).map_err(text)?;
    clean_up(&state).map_err(text)
}

/// Deletes the bytes of files nothing uses any more.
pub fn clean_up(state: &AppState) -> kesteral_core::Result<()> {
    let _alone = state.vault.write().unwrap_or_else(PoisonError::into_inner);
    files::purge_orphans(&state.write(), &state.paths).map(|_| ())
}

// ---------- Files ----------

/// Links prepared files to a person, all in one go.
fn attach_all(state: &AppState, person_id: i64, prepared: Vec<(String, kesteral_core::Result<Prepared>)>, voice: bool) -> Reply<AddFilesResult> {
    let mut result = AddFilesResult::default();
    db::atomic(&state.write(), |c| {
        for (name, p) in prepared {
            match p {
                Ok(p) if files::attach(c, person_id, &p, voice)? => result.added += 1,
                Ok(_) => result.already += 1,
                Err(_) => result.failed.push(name),
            }
        }
        Ok(())
    })
    .map_err(text)?;
    Ok(result)
}

/// Copies files into the vault on several threads at once, keeping their order.
fn prepare_many(paths: &DataPaths, sources: &[PathBuf]) -> Vec<(String, kesteral_core::Result<Prepared>)> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(sources.len()));
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(sources.len());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(path) = sources.get(i) else { break };
                let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
                let prepared = files::prepare_path(paths, path);
                done.lock().unwrap_or_else(PoisonError::into_inner).push((i, name, prepared));
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_by_key(|(i, ..)| *i);
    done.into_iter().map(|(_, name, p)| (name, p)).collect()
}

/// Files dropped onto the window arrive as paths.
#[tauri::command(async)]
pub fn add_files_from_paths(state: State<'_, AppState>, person_id: i64, paths: Vec<PathBuf>, voice: bool) -> Reply<AddFilesResult> {
    let _adding = state.vault.read().unwrap_or_else(PoisonError::into_inner);
    let prepared = prepare_many(&state.paths, &paths);
    attach_all(&state, person_id, prepared, voice)
}

/// Picked or pasted files arrive as raw bytes, with the person and name in headers.
#[tauri::command(async)]
pub fn upload_file(state: State<'_, AppState>, request: Request<'_>) -> Reply<AddFilesResult> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected file contents.".into());
    };
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    let person_id: i64 = header("x-person-id").and_then(|v| v.parse().ok()).ok_or("Missing person.")?;
    let name = header("x-file-name").map(percent_decode).unwrap_or_default();
    let _adding = state.vault.read().unwrap_or_else(PoisonError::into_inner);
    let prepared = files::prepare_bytes(&state.paths, &name, bytes);
    if header("x-avatar") == Some("1") {
        let p = prepared.map_err(text)?;
        if FileKind::from_mime(&p.mime) != FileKind::Image {
            return Err("Pick a photo (JPG, PNG, GIF, WebP or BMP).".into());
        }
        return db::atomic(&state.write(), |c| {
            let added = files::attach(c, person_id, &p, false)?;
            files::set_avatar(c, person_id, Some(files::id_of(c, &p.sha256)?))?;
            Ok(AddFilesResult { added: usize::from(added), already: usize::from(!added), failed: Vec::new() })
        })
        .map_err(text);
    }
    attach_all(&state, person_id, vec![(name, prepared)], header("x-voice") == Some("1"))
}

/// Decodes `encodeURIComponent` output.
fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let mut rest = s.as_bytes();
    while let Some((&b, tail)) = rest.split_first() {
        let hex = (b == b'%').then(|| tail.get(..2)).flatten().and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(decoded) => {
                out.push(decoded);
                rest = &tail[2..];
            }
            None => {
                out.push(b);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Makes an MP3 from a video's or recording's sound and adds it to Voice messages.
#[tauri::command(async)]
pub fn convert_to_mp3(state: State<'_, AppState>, person_id: i64, file_id: i64) -> Reply<()> {
    let (sha, name) = files::stored(&state.read(), file_id).map_err(text)?;
    let source = vault::blob_path(&state.paths.vault(), &sha).ok_or("This file no longer exists.")?;
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    let mp3 = convert::to_mp3(&source, ext.as_deref()).map_err(text)?;
    let _adding = state.vault.read().unwrap_or_else(PoisonError::into_inner);
    let prepared = files::prepare_bytes(&state.paths, &files::mp3_name(&name), &mp3).map_err(text)?;
    files::attach_converted(&state.write(), person_id, file_id, &prepared).map_err(text)
}

#[tauri::command(async)]
pub fn read_text_file(state: State<'_, AppState>, sha: String) -> Reply<TextPreview> {
    let (text, cut) = files::read_text(&state.paths, &sha).map_err(self::text)?;
    Ok(TextPreview { text, cut })
}

/// A file name Windows accepts.
fn safe_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let safe = safe.trim_matches(['.', ' ']);
    if safe.is_empty() { "file".into() } else { safe.into() }
}

/// Opens a stored file in its default app, from a temporary copy that has its original name.
#[tauri::command(async)]
pub fn open_file_externally(app: AppHandle, state: State<'_, AppState>, file_id: i64) -> Reply<()> {
    let (sha, name) = files::stored(&state.read(), file_id).map_err(text)?;
    let blob = vault::blob_path(&state.paths.vault(), &sha).ok_or("This file no longer exists.")?;
    let dir = std::env::temp_dir().join("kesteral").join(&sha[..16]);
    let target = dir.join(safe_name(&name));
    std::fs::create_dir_all(&dir).map_err(text)?;
    if !target.exists() {
        std::fs::copy(&blob, &target).map_err(text)?;
    }
    app.opener().open_path(target.to_string_lossy(), None::<&str>).map_err(text)
}

/// Saves a copy of a stored file wherever the user picks. False if they cancelled.
#[tauri::command(async)]
pub fn save_file_copy(app: AppHandle, state: State<'_, AppState>, file_id: i64) -> Reply<bool> {
    let (sha, name) = files::stored(&state.read(), file_id).map_err(text)?;
    let blob = vault::blob_path(&state.paths.vault(), &sha).ok_or("This file no longer exists.")?;
    let Some(dest) = ask_where(&app, &safe_name(&name), None) else { return Ok(false) };
    std::fs::copy(blob, dest).map_err(text)?;
    Ok(true)
}

/// Opens the folder that holds the database and files.
#[tauri::command(async)]
pub fn data_folder(app: AppHandle, state: State<'_, AppState>) -> Reply<()> {
    app.opener().open_path(state.paths.root.to_string_lossy(), None::<&str>).map_err(text)
}

/// Opens a web link in the default browser.
#[tauri::command(async)]
pub fn open_link(app: AppHandle, url: String) -> Reply<()> {
    let lower = url.to_ascii_lowercase();
    if !["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
        return Err("Only web and email links can be opened.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(text)
}

// ---------- Backups, import and export ----------

/// Shows the Save dialog. `None` if the user cancelled.
fn ask_where(app: &AppHandle, name: &str, kind: Option<(&str, &str)>) -> Option<PathBuf> {
    let mut dialog = app.dialog().file().set_file_name(name);
    if let Some((label, ext)) = kind {
        dialog = dialog.add_filter(label, &[ext]);
    }
    dialog.blocking_save_file().and_then(|p| p.into_path().ok())
}

fn ask_which(app: &AppHandle, label: &str, exts: &[&str]) -> Option<PathBuf> {
    app.dialog().file().add_filter(label, exts).blocking_pick_file().and_then(|p| p.into_path().ok())
}

#[tauri::command(async)]
pub fn list_backups(state: State<'_, AppState>) -> Reply<Vec<BackupInfo>> {
    backup::list(&state.paths).map_err(text)
}

/// Backs up through its own connection, so the app stays usable meanwhile.
fn back_up_to(state: &AppState, dest: &Path) -> Reply<()> {
    let _reading = state.vault.read().unwrap_or_else(PoisonError::into_inner);
    let conn = db::open_again(&state.paths.db()).map_err(text)?;
    backup::create(&conn, &state.paths, dest).map_err(text)
}

/// Makes a backup in the backups folder, or wherever the user picks. False if they cancelled.
#[tauri::command(async)]
pub fn create_backup(app: AppHandle, state: State<'_, AppState>, elsewhere: bool) -> Reply<bool> {
    let name = backup::suggested_name();
    let dest = if elsewhere {
        let Some(dest) = ask_where(&app, &name, Some(("Kesteral backup", "kest"))) else { return Ok(false) };
        dest
    } else {
        state.paths.backups().join(name)
    };
    back_up_to(&state, &dest)?;
    Ok(true)
}

/// Restores a backup: `path` from the list, or one the user picks. False if they cancelled.
#[tauri::command(async)]
pub fn restore_backup(app: AppHandle, state: State<'_, AppState>, path: Option<PathBuf>) -> Reply<bool> {
    let Some(path) = path.or_else(|| ask_which(&app, "Kesteral backup", &["kest"])) else { return Ok(false) };
    let _alone = state.vault.write().unwrap_or_else(PoisonError::into_inner);
    backup::restore(&mut state.write(), &state.paths, &path).map_err(text)?;
    Ok(true)
}

/// Makes the scheduled backup when it's time.
pub fn scheduled_backup(state: &AppState) -> kesteral_core::Result<bool> {
    let (every, keep) = {
        let s = state.settings();
        (s.backup_every, s.backup_keep)
    };
    let _reading = state.vault.read().unwrap_or_else(PoisonError::into_inner);
    backup::run_due(&db::open_again(&state.paths.db())?, &state.paths, every, keep)
}

/// Exports everyone, or just `ids`, to a file the user picks. False if they cancelled.
#[tauri::command(async)]
pub fn export_people(app: AppHandle, state: State<'_, AppState>, format: ExportFormat, ids: Vec<i64>) -> Reply<bool> {
    let (label, ext) = if format == ExportFormat::Csv { ("Spreadsheet (CSV)", "csv") } else { ("JSON", "json") };
    let Some(dest) = ask_where(&app, &format!("Kesteral people.{ext}"), Some((label, ext))) else { return Ok(false) };
    let out = match format {
        ExportFormat::Csv => transfer::to_csv(&state.read(), &ids),
        _ => transfer::to_json(&state.read(), &ids, format == ExportFormat::JsonWithPasswords),
    };
    std::fs::write(dest, out.map_err(text)?).map_err(text)?;
    Ok(true)
}

/// Adds people from a file the user picks. `None` if they cancelled.
#[tauri::command(async)]
pub fn import_people(app: AppHandle, state: State<'_, AppState>) -> Reply<Option<ImportResult>> {
    let Some(path) = ask_which(&app, "People (CSV or JSON)", &["csv", "json"]) else { return Ok(None) };
    transfer::import(&state.write(), &path).map(Some).map_err(text)
}

// ---------- User search ----------

/// Checks usernames on many websites. Results arrive as `user-search` events; returns how many checks were made.
#[tauri::command(async)]
pub fn user_search(app: AppHandle, state: State<'_, AppState>, run: u32, usernames: Vec<String>) -> Reply<usize> {
    if !state.settings().online_agreed {
        return Err("Agree to go online first.".into());
    }
    crate::usersearch::run(&app, run, &usernames)
}

#[tauri::command(async)]
pub fn stop_user_search() {
    crate::usersearch::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_uri_components() {
        assert_eq!(percent_decode("caf%C3%A9%20photo.jpg"), "café photo.jpg");
        assert_eq!(percent_decode("plain.txt"), "plain.txt");
        assert_eq!(percent_decode("bad%zz%4"), "bad%zz%4");
        assert_eq!(percent_decode("%é1"), "%é1");
    }

    #[test]
    fn names_windows_accepts() {
        assert_eq!(safe_name("a/b:c?.txt"), "a_b_c_.txt");
        assert_eq!(safe_name("..\\..\\x"), "_.._x");
        assert_eq!(safe_name(" . "), "file");
    }
}
