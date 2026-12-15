//! Typed wrappers around Tauri's `invoke`, window drag-and-drop events and `kesteral://` URLs.

use std::cell::RefCell;
use std::rc::Rc;

use kesteral_core::models::{
    AddFilesResult, Dashboard, DataPoint, DoubleCheckItem, FileInfo, FileItem, FileRow, LinkInput, Note, Person, PersonInput,
    PersonSummary, PointInput, Settings,
};
use kesteral_core::usersearch::Hit;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"], js_name = invoke)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"], js_name = invoke)]
    async fn tauri_invoke_with(cmd: &str, args: JsValue, options: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    async fn tauri_listen(event: &str, handler: &Closure<dyn FnMut(JsValue)>) -> Result<JsValue, JsValue>;
}

fn in_app_window() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    js_sys::Reflect::get(&win, &"__TAURI__".into()).is_ok_and(|v| !v.is_undefined())
}

const NOT_IN_APP: &str = "Open Kesteral from its app window to load your data.";

fn js_error(e: JsValue) -> String {
    e.as_string().unwrap_or_else(|| "Something went wrong.".into())
}

async fn call<A: Serialize, T: DeserializeOwned>(cmd: &str, args: &A) -> Result<T, String> {
    if !in_app_window() {
        return Err(NOT_IN_APP.into());
    }
    let args = args
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    let out = tauri_invoke(cmd, args).await.map_err(js_error)?;
    serde_wasm_bindgen::from_value(out).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct NoArgs {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Id {
    id: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonId {
    person_id: i64,
}

// ---------- Dashboard and settings ----------

pub async fn dashboard() -> Result<Dashboard, String> {
    call("get_dashboard", &NoArgs {}).await
}

pub async fn double_check() -> Result<Vec<DoubleCheckItem>, String> {
    call("get_double_check", &NoArgs {}).await
}

pub async fn settings() -> Result<Settings, String> {
    call("get_settings", &NoArgs {}).await
}

pub async fn save_settings(settings: &Settings) -> Result<(), String> {
    #[derive(Serialize)]
    struct Args<'a> {
        settings: &'a Settings,
    }
    call("save_settings", &Args { settings }).await
}

// ---------- People ----------

pub async fn list_people() -> Result<Vec<PersonSummary>, String> {
    call("list_people", &NoArgs {}).await
}

pub async fn get_person(id: i64) -> Result<Person, String> {
    call("get_person", &Id { id }).await
}

#[derive(Serialize)]
struct WithInput<'a, T> {
    id: i64,
    input: &'a T,
}

pub async fn create_person(input: &PersonInput) -> Result<Person, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        input: &'a PersonInput,
    }
    call("create_person", &Args { input }).await
}

pub async fn update_person(id: i64, input: &PersonInput) -> Result<Person, String> {
    call("update_person", &WithInput { id, input }).await
}

pub async fn delete_person(id: i64) -> Result<(), String> {
    call("delete_person", &Id { id }).await
}

pub async fn set_pinned(id: i64, pinned: bool) -> Result<(), String> {
    #[derive(Serialize)]
    struct Args {
        id: i64,
        pinned: bool,
    }
    call("set_pinned", &Args { id, pinned }).await
}

pub async fn set_tags(id: i64, tags: &[String]) -> Result<Vec<String>, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        id: i64,
        tags: &'a [String],
    }
    call("set_tags", &Args { id, tags }).await
}

pub async fn all_tags() -> Result<Vec<String>, String> {
    call("all_tags", &NoArgs {}).await
}

// ---------- Details ----------

pub async fn list_points(person_id: i64) -> Result<Vec<DataPoint>, String> {
    call("list_points", &PersonId { person_id }).await
}

pub async fn add_point(person_id: i64, input: &PointInput) -> Result<DataPoint, String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args<'a> {
        person_id: i64,
        input: &'a PointInput,
    }
    call("add_point", &Args { person_id, input }).await
}

pub async fn update_point(id: i64, input: &PointInput) -> Result<DataPoint, String> {
    call("update_point", &WithInput { id, input }).await
}

pub async fn delete_point(id: i64) -> Result<(), String> {
    call("delete_point", &Id { id }).await
}

// ---------- Notes ----------

pub async fn list_notes(person_id: i64) -> Result<Vec<Note>, String> {
    call("list_notes", &PersonId { person_id }).await
}

pub async fn create_note(person_id: i64, body: &str) -> Result<Note, String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args<'a> {
        person_id: i64,
        body: &'a str,
    }
    call("create_note", &Args { person_id, body }).await
}

pub async fn update_note(id: i64, body: &str) -> Result<Note, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        id: i64,
        body: &'a str,
    }
    call("update_note", &Args { id, body }).await
}

pub async fn delete_note(id: i64) -> Result<(), String> {
    call("delete_note", &Id { id }).await
}

// ---------- Files ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileRef {
    person_id: i64,
    file_id: i64,
}

pub async fn list_person_files(person_id: i64) -> Result<Vec<FileItem>, String> {
    call("list_person_files", &PersonId { person_id }).await
}

pub async fn list_files() -> Result<Vec<FileRow>, String> {
    call("list_files", &NoArgs {}).await
}

pub async fn file_info(file_id: i64, person_id: Option<i64>) -> Result<FileInfo, String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        file_id: i64,
        person_id: Option<i64>,
    }
    call("file_info", &Args { file_id, person_id }).await
}

pub async fn update_file_link(person_id: i64, file_id: i64, link: &LinkInput) -> Result<(), String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args<'a> {
        person_id: i64,
        file_id: i64,
        link: &'a LinkInput,
    }
    call("update_file_link", &Args { person_id, file_id, link }).await
}

pub async fn set_avatar(person_id: i64, file_id: Option<i64>) -> Result<(), String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        person_id: i64,
        file_id: Option<i64>,
    }
    call("set_avatar", &Args { person_id, file_id }).await
}

pub async fn remove_file(person_id: i64, file_id: i64) -> Result<(), String> {
    call("remove_file", &FileRef { person_id, file_id }).await
}

#[derive(Debug, Clone, Deserialize)]
pub struct TextPreview {
    pub text: String,
    pub cut: bool,
}

pub async fn read_text_file(sha: &str) -> Result<TextPreview, String> {
    #[derive(Serialize)]
    struct Args<'a> {
        sha: &'a str,
    }
    call("read_text_file", &Args { sha }).await
}

/// `voice` puts the files in Voice messages instead of Files.
pub async fn add_files_from_paths(person_id: i64, paths: &[String], voice: bool) -> Result<AddFilesResult, String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args<'a> {
        person_id: i64,
        paths: &'a [String],
        voice: bool,
    }
    call("add_files_from_paths", &Args { person_id, paths, voice }).await
}

// ---------- Connections ----------

#[derive(Serialize)]
struct Pair {
    a: i64,
    b: i64,
}

pub async fn are_connected(a: i64, b: i64) -> Result<bool, String> {
    call("are_connected", &Pair { a, b }).await
}

/// Adds a Not sure connection with "Note" as Where I found it. False if they were already connected.
pub async fn connect_from_note(from: i64, to: i64) -> Result<bool, String> {
    #[derive(Serialize)]
    struct Args {
        from: i64,
        to: i64,
    }
    call("connect_from_note", &Args { from, to }).await
}

/// Sends a picked file's bytes as the raw request body, so nothing is converted to JSON.
pub async fn upload_file(person_id: i64, file: &web_sys::File, voice: bool) -> Result<AddFilesResult, String> {
    upload(person_id, file, None, false, voice).await
}

/// Like `upload_file`, but stored under `name`, e.g. for a pasted screenshot that has no real name.
pub async fn upload_file_named(person_id: i64, file: &web_sys::File, name: &str, voice: bool) -> Result<AddFilesResult, String> {
    upload(person_id, file, Some(name), false, voice).await
}

/// Makes an MP3 from a video's or recording's sound; it lands in Voice messages.
pub async fn convert_to_mp3(person_id: i64, file_id: i64) -> Result<(), String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        person_id: i64,
        file_id: i64,
    }
    call("convert_to_mp3", &Args { person_id, file_id }).await
}

pub async fn set_file_voice(person_id: i64, file_id: i64, voice: bool) -> Result<(), String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        person_id: i64,
        file_id: i64,
        voice: bool,
    }
    call("set_file_voice", &Args { person_id, file_id, voice }).await
}

/// Adds a photo to the person and makes it their profile photo.
pub async fn upload_avatar(person_id: i64, file: &web_sys::File) -> Result<AddFilesResult, String> {
    upload(person_id, file, None, true, false).await
}

async fn upload(person_id: i64, file: &web_sys::File, name: Option<&str>, as_photo: bool, voice: bool) -> Result<AddFilesResult, String> {
    if !in_app_window() {
        return Err(NOT_IN_APP.into());
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await.map_err(js_error)?;
    let bytes = js_sys::Uint8Array::new(&buffer);
    let headers = js_sys::Object::new();
    let set = |k: &str, v: &str| js_sys::Reflect::set(&headers, &k.into(), &v.into());
    set("x-person-id", &person_id.to_string()).map_err(js_error)?;
    set("x-file-name", &String::from(js_sys::encode_uri_component(&name.map_or_else(|| file.name(), str::to_string)))).map_err(js_error)?;
    if as_photo {
        set("x-avatar", "1").map_err(js_error)?;
    }
    if voice {
        set("x-voice", "1").map_err(js_error)?;
    }
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"headers".into(), &headers).map_err(js_error)?;
    let out = tauri_invoke_with("upload_file", bytes.into(), options.into()).await.map_err(js_error)?;
    serde_wasm_bindgen::from_value(out).map_err(|e| e.to_string())
}

pub async fn open_data_folder() -> Result<(), String> {
    call("data_folder", &NoArgs {}).await
}

pub async fn open_link(url: &str) -> Result<(), String> {
    #[derive(Serialize)]
    struct Args<'a> {
        url: &'a str,
    }
    call("open_link", &Args { url }).await
}

pub async fn open_file_externally(file_id: i64) -> Result<(), String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        file_id: i64,
    }
    call("open_file_externally", &Args { file_id }).await
}

// ---------- kesteral:// URLs ----------

fn protocol_base() -> &'static str {
    let windows = web_sys::window()
        .and_then(|w| w.navigator().user_agent().ok())
        .is_some_and(|ua| ua.contains("Windows"));
    // WebView2 can't load custom schemes directly; Tauri maps them to http://<scheme>.localhost.
    if windows {
        "http://kesteral.localhost/"
    } else {
        "kesteral://localhost/"
    }
}

pub fn file_url(sha: &str) -> String {
    format!("{}vault/{sha}", protocol_base())
}

pub fn thumb_url(sha: &str) -> String {
    format!("{}thumb/{sha}", protocol_base())
}

// ---------- Drag and drop ----------

/// Files dragged over the app window. The window gets real paths from Tauri, not browser drop events.
#[derive(Debug, Clone, PartialEq)]
pub enum DragDrop {
    Enter,
    Leave,
    Drop(Vec<String>),
}

#[derive(Deserialize)]
struct DropPayload {
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Default)]
struct Listeners {
    stopped: bool,
    unlisten: Vec<js_sys::Function>,
    closures: Vec<Closure<dyn FnMut(JsValue)>>,
}

/// Listens for files dragged onto the window. Call the returned function to stop.
pub fn on_drag_drop(handler: impl Fn(DragDrop) + 'static) -> impl FnOnce() {
    listen(&["tauri://drag-enter", "tauri://drag-leave", "tauri://drag-drop"], move |event, payload| {
        match event {
            "tauri://drag-enter" => handler(DragDrop::Enter),
            "tauri://drag-leave" => handler(DragDrop::Leave),
            _ => handler(DragDrop::Drop(
                serde_wasm_bindgen::from_value::<DropPayload>(payload).map(|p| p.paths).unwrap_or_default(),
            )),
        }
    })
}

/// Listens for Tauri events by name. The handler gets the event name and its payload.
/// Call the returned function to stop.
fn listen(events: &[&'static str], handler: impl Fn(&'static str, JsValue) + 'static) -> impl FnOnce() {
    let shared = Rc::new(RefCell::new(Listeners::default()));
    if in_app_window() {
        let handler = Rc::new(handler);
        for &event in events {
            let h = handler.clone();
            let closure = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| {
                h(event, js_sys::Reflect::get(&e, &"payload".into()).unwrap_or(JsValue::NULL));
            });
            let shared = shared.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = tauri_listen(event, &closure).await;
                let mut s = shared.borrow_mut();
                if let Ok(f) = result.map(js_sys::Function::from) {
                    if s.stopped {
                        let _ = f.call0(&JsValue::NULL);
                    } else {
                        s.unlisten.push(f);
                    }
                }
                s.closures.push(closure);
            });
        }
    }
    move || {
        let mut s = shared.borrow_mut();
        s.stopped = true;
        for f in s.unlisten.drain(..) {
            let _ = f.call0(&JsValue::NULL);
        }
    }
}

// ---------- User search ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UserSearchArgs<'a> {
    run: u32,
    usernames: &'a [String],
}

/// Starts a User search. Results arrive through [`on_user_search`]; this
/// resolves with how many checks were made once they are all done.
pub async fn user_search(run: u32, usernames: &[String]) -> Result<usize, String> {
    call("user_search", &UserSearchArgs { run, usernames }).await
}

pub async fn stop_user_search() -> Result<(), String> {
    call("stop_user_search", &NoArgs {}).await
}

/// Each answer from a User search as it arrives. Call the returned function to stop listening.
pub fn on_user_search(handler: impl Fn(Hit) + 'static) -> impl FnOnce() {
    listen(&["user-search"], move |_, payload| {
        if let Ok(hit) = serde_wasm_bindgen::from_value::<Hit>(payload) {
            handler(hit)
        }
    })
}
