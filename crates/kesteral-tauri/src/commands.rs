//! Commands the UI calls through `invoke`. Errors cross the bridge as plain strings.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use kesteral_core::files::{self, Prepared};
use kesteral_core::models::{
    AddFilesResult, Dashboard, DoubleCheckItem, FileKind, DataPoint, FileInfo, FileItem, FileRow, LinkInput, Note, Person, PersonInput,
    PersonSummary, PointInput, Settings,
};
use kesteral_core::paths::DataPaths;
use kesteral_core::rusqlite::Connection;
use kesteral_core::{connections, convert, dashboard, notes, people, points, settings, vault};
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn db(state: &AppState) -> CmdResult<MutexGuard<'_, Connection>> {
    state.db.lock().map_err(err)
}

// ---------- Dashboard and settings ----------

#[tauri::command]
pub fn get_dashboard(state: State<'_, AppState>) -> CmdResult<Dashboard> {
    dashboard::load(&*db(&state)?).map_err(err)
}

#[tauri::command]
pub fn get_double_check(state: State<'_, AppState>) -> CmdResult<Vec<DoubleCheckItem>> {
    dashboard::double_check_all(&*db(&state)?).map_err(err)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    Ok(state.settings.lock().map_err(err)?.clone())
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    let mut current = state.settings.lock().map_err(err)?;
    settings::save(&state.paths.settings(), &settings).map_err(err)?;
    *current = settings;
    Ok(())
}

// ---------- People ----------

#[tauri::command]
pub fn list_people(state: State<'_, AppState>) -> CmdResult<Vec<PersonSummary>> {
    people::list(&*db(&state)?).map_err(err)
}

#[tauri::command]
pub fn get_person(state: State<'_, AppState>, id: i64) -> CmdResult<Person> {
    people::get(&*db(&state)?, id).map_err(err)
}

#[tauri::command]
pub fn create_person(state: State<'_, AppState>, input: PersonInput) -> CmdResult<Person> {
    people::create(&*db(&state)?, &input).map_err(err)
}

#[tauri::command]
pub fn update_person(state: State<'_, AppState>, id: i64, input: PersonInput) -> CmdResult<Person> {
    people::update(&*db(&state)?, id, &input).map_err(err)
}

#[tauri::command]
pub fn delete_person(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    let conn = db(&state)?;
    people::delete(&conn, id).map_err(err)?;
    files::purge_orphans(&conn, &state.paths).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub fn set_pinned(state: State<'_, AppState>, id: i64, pinned: bool) -> CmdResult<()> {
    people::set_pinned(&*db(&state)?, id, pinned).map_err(err)
}

#[tauri::command]
pub fn set_tags(state: State<'_, AppState>, id: i64, tags: Vec<String>) -> CmdResult<Vec<String>> {
    people::set_tags(&mut *db(&state)?, id, &tags).map_err(err)
}

#[tauri::command]
pub fn all_tags(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    people::all_tags(&*db(&state)?).map_err(err)
}

// ---------- Details and accounts ----------

#[tauri::command]
pub fn list_points(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<DataPoint>> {
    points::list(&*db(&state)?, person_id).map_err(err)
}

#[tauri::command]
pub fn add_point(state: State<'_, AppState>, person_id: i64, input: PointInput) -> CmdResult<DataPoint> {
    points::add(&*db(&state)?, person_id, &input).map_err(err)
}

#[tauri::command]
pub fn update_point(state: State<'_, AppState>, id: i64, input: PointInput) -> CmdResult<DataPoint> {
    points::update(&*db(&state)?, id, &input).map_err(err)
}

#[tauri::command]
pub fn delete_point(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    points::delete(&*db(&state)?, id).map_err(err)
}

// ---------- Notes ----------

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<Note>> {
    notes::list_for_person(&*db(&state)?, person_id).map_err(err)
}

#[tauri::command]
pub fn create_note(state: State<'_, AppState>, person_id: i64, body: String) -> CmdResult<Note> {
    notes::create_for_person(&*db(&state)?, person_id, &body).map_err(err)
}

#[tauri::command]
pub fn update_note(state: State<'_, AppState>, id: i64, body: String) -> CmdResult<Note> {
    notes::update(&*db(&state)?, id, &body).map_err(err)
}

#[tauri::command]
pub fn delete_note(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    notes::delete(&*db(&state)?, id).map_err(err)
}

// ---------- Connections ----------

#[tauri::command]
pub fn are_connected(state: State<'_, AppState>, a: i64, b: i64) -> CmdResult<bool> {
    connections::exists_between(&*db(&state)?, a, b).map_err(err)
}

#[tauri::command]
pub fn connect_from_note(state: State<'_, AppState>, from: i64, to: i64) -> CmdResult<bool> {
    connections::add_from_note(&*db(&state)?, from, to).map_err(err)
}

// ---------- Files ----------

#[tauri::command]
pub fn list_person_files(state: State<'_, AppState>, person_id: i64) -> CmdResult<Vec<FileItem>> {
    files::list_for_person(&*db(&state)?, person_id).map_err(err)
}

#[tauri::command]
pub fn list_files(state: State<'_, AppState>) -> CmdResult<Vec<FileRow>> {
    files::list_all(&*db(&state)?).map_err(err)
}

#[tauri::command]
pub fn file_info(state: State<'_, AppState>, file_id: i64, person_id: Option<i64>) -> CmdResult<FileInfo> {
    files::info(&*db(&state)?, file_id, person_id).map_err(err)
}

#[tauri::command]
pub fn update_file_link(
    state: State<'_, AppState>,
    person_id: i64,
    file_id: i64,
    link: LinkInput,
) -> CmdResult<()> {
    files::update_link(&*db(&state)?, person_id, file_id, &link).map_err(err)
}

#[tauri::command]
pub fn set_avatar(state: State<'_, AppState>, person_id: i64, file_id: Option<i64>) -> CmdResult<()> {
    files::set_avatar(&*db(&state)?, person_id, file_id).map_err(err)
}

#[tauri::command]
pub fn remove_file(state: State<'_, AppState>, person_id: i64, file_id: i64) -> CmdResult<()> {
    files::remove_from_person(&*db(&state)?, &state.paths, person_id, file_id).map_err(err)
}

/// Moves a file into Voice messages, or back to Files.
#[tauri::command]
pub fn set_file_voice(state: State<'_, AppState>, person_id: i64, file_id: i64, voice: bool) -> CmdResult<()> {
    files::set_voice(&*db(&state)?, person_id, file_id, voice).map_err(err)
}

/// Makes an MP3 from a video's or recording's sound and adds it to Voice messages.
#[tauri::command]
pub async fn convert_to_mp3(state: State<'_, AppState>, person_id: i64, file_id: i64) -> CmdResult<()> {
    let (sha, name) = files::stored(&*db(&state)?, file_id).map_err(err)?;
    let source = vault::blob_path(&state.paths.vault(), &sha).ok_or("This file no longer exists.")?;
    let data = state.paths.clone();
    // Decoding and encoding take a while, so the database stays free meanwhile.
    let prepared = tauri::async_runtime::spawn_blocking(move || {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        let mp3 = convert::to_mp3(&source, ext.as_deref())?;
        files::prepare_bytes(&data, &files::mp3_name(&name), &mp3)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    files::attach_converted(&*db(&state)?, person_id, file_id, &prepared).map_err(err)
}

#[derive(Serialize)]
pub struct TextPreview {
    text: String,
    cut: bool,
}

#[tauri::command]
pub async fn read_text_file(state: State<'_, AppState>, sha: String) -> CmdResult<TextPreview> {
    let paths = state.paths.clone();
    let (text, cut) = tauri::async_runtime::spawn_blocking(move || files::read_text(&paths, &sha))
        .await
        .map_err(err)?
        .map_err(err)?;
    Ok(TextPreview { text, cut })
}

/// Copies the bytes from many sources into the vault in parallel, then links them all in one go.
fn add_prepared(
    state: &AppState,
    person_id: i64,
    prepared: Vec<(String, kesteral_core::Result<Prepared>)>,
    voice: bool,
) -> CmdResult<AddFilesResult> {
    let mut result = AddFilesResult::default();
    let conn = db(state)?;
    for (name, p) in prepared {
        match p.and_then(|p| files::attach_as(&conn, person_id, &p, voice)) {
            Ok(true) => result.added += 1,
            Ok(false) => result.already += 1,
            Err(_) => result.failed.push(name),
        }
    }
    Ok(result)
}

fn prepare_many(paths: &DataPaths, sources: Vec<PathBuf>) -> Vec<(String, kesteral_core::Result<Prepared>)> {
    let queue = Mutex::new(sources.into_iter().enumerate());
    let out = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    // Taking the next item in a closure releases the queue lock before the slow work starts.
    let next = || queue.lock().ok().and_then(|mut q| q.next());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                while let Some((i, path)) = next() {
                    let name = path
                        .file_name()
                        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
                    let prepared = files::prepare_path(paths, &path);
                    if let Ok(mut o) = out.lock() {
                        o.push((i, name, prepared));
                    }
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap_or_default();
    out.sort_by_key(|(i, ..)| *i);
    out.into_iter().map(|(_, n, p)| (n, p)).collect()
}

/// Files dropped onto the window arrive as paths.
#[tauri::command]
pub async fn add_files_from_paths(
    state: State<'_, AppState>,
    person_id: i64,
    paths: Vec<String>,
    voice: Option<bool>,
) -> CmdResult<AddFilesResult> {
    let data = state.paths.clone();
    let sources = paths.into_iter().map(PathBuf::from).collect();
    let prepared = tauri::async_runtime::spawn_blocking(move || prepare_many(&data, sources))
        .await
        .map_err(err)?;
    add_prepared(&state, person_id, prepared, voice.unwrap_or(false))
}

/// Files picked with the "Add files" button arrive as raw bytes, with the person and name in headers.
#[tauri::command]
pub async fn upload_file(state: State<'_, AppState>, request: Request<'_>) -> CmdResult<AddFilesResult> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected file contents.".into());
    };
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let person_id: i64 = header("x-person-id").and_then(|v| v.parse().ok()).ok_or("Missing person.")?;
    let name = header("x-file-name").map(|n| percent_decode(&n)).unwrap_or_default();
    let as_photo = header("x-avatar").is_some_and(|v| v == "1");
    let voice = header("x-voice").is_some_and(|v| v == "1");
    let data = state.paths.clone();
    let bytes = bytes.clone();
    let label = name.clone();
    let prepared = tauri::async_runtime::spawn_blocking(move || files::prepare_bytes(&data, &name, &bytes))
        .await
        .map_err(err)?;
    if as_photo {
        let p = prepared.map_err(err)?;
        if FileKind::from_mime(&p.mime) != FileKind::Image {
            return Err("Pick a photo (JPG, PNG, GIF, WebP or BMP).".into());
        }
        let conn = db(&state)?;
        let added = files::attach(&conn, person_id, &p).map_err(err)?;
        files::set_avatar_by_sha(&conn, person_id, &p.sha256).map_err(err)?;
        return Ok(AddFilesResult {
            added: usize::from(added),
            already: usize::from(!added),
            failed: Vec::new(),
        });
    }
    add_prepared(&state, person_id, vec![(label, prepared)], voice)
}

/// Decodes `encodeURIComponent` output.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Opens the folder that holds the database and files in Explorer.
#[tauri::command]
pub fn data_folder(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    app.opener().open_path(state.paths.root.to_string_lossy(), None::<&str>).map_err(err)
}

/// Opens a web link from a note in the default browser.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> CmdResult<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")) {
        return Err("Only web and email links can be opened.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(err)
}

/// User search: checks usernames on many websites. Results arrive as
/// `user-search` events; this returns how many checks were made.
#[tauri::command]
pub async fn user_search(app: AppHandle, run: u32, usernames: Vec<String>) -> CmdResult<usize> {
    tauri::async_runtime::spawn_blocking(move || crate::usersearch::run(&app, run, &usernames))
        .await
        .map_err(err)?
}

#[tauri::command]
pub fn stop_user_search() {
    crate::usersearch::stop();
}

/// Opens a stored file in its default app, from a temporary copy that has its original name.
#[tauri::command]
pub async fn open_file_externally(app: AppHandle, state: State<'_, AppState>, file_id: i64) -> CmdResult<()> {
    let file = files::info(&*db(&state)?, file_id, None).map_err(err)?.file;
    let blob = kesteral_core::vault::blob_path(&state.paths.vault(), &file.sha256).ok_or("Bad file name.")?;
    let dir = std::env::temp_dir().join("kesteral").join(&file.sha256[..16]);
    let safe: String = file
        .original_name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let target = dir.join(safe.trim_matches(['.', ' ']));
    tauri::async_runtime::spawn_blocking(move || -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&dir)?;
        if !target.exists() {
            std::fs::copy(&blob, &target)?;
        }
        Ok(target)
    })
    .await
    .map_err(err)?
    .map_err(err)
    .and_then(|target| app.opener().open_path(target.to_string_lossy(), None::<&str>).map_err(err))
}

#[cfg(test)]
mod tests {
    use super::percent_decode;

    #[test]
    fn decodes_uri_components() {
        assert_eq!(percent_decode("caf%C3%A9%20photo.jpg"), "café photo.jpg");
        assert_eq!(percent_decode("plain.txt"), "plain.txt");
        assert_eq!(percent_decode("bad%zz%4"), "bad%zz%4");
    }
}
