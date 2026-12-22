//! The bridge to the desktop shell: one function per command, plus events and `kesteral://` URLs.

use std::cell::RefCell;
use std::rc::Rc;

use kesteral_core::models::*;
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
    js_sys::Reflect::get(&js_sys::global(), &"__TAURI__".into()).is_ok_and(|v| !v.is_undefined())
}

const NOT_IN_APP: &str = "Open Kesteral from its app window to load your data.";

fn js_error(e: JsValue) -> String {
    e.as_string().unwrap_or_else(|| "Something went wrong.".into())
}

async fn call<T: DeserializeOwned>(cmd: &str, args: &impl Serialize) -> Result<T, String> {
    if !in_app_window() {
        return Err(NOT_IN_APP.into());
    }
    let args = args.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| e.to_string())?;
    let out = tauri_invoke(cmd, args).await.map_err(js_error)?;
    serde_wasm_bindgen::from_value(out).map_err(|e| e.to_string())
}

/// Each function calls the shell command of the same name with the same arguments.
macro_rules! commands {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $out:ty;)*) => { $(
        pub async fn $name($($arg: $ty),*) -> Result<$out, String> {
            #[derive(Serialize)]
            #[serde(rename_all = "camelCase")]
            struct Args { $($arg: $ty),* }
            call(stringify!($name), &Args { $($arg),* }).await
        }
    )* };
}

commands! {
    get_dashboard() -> Dashboard;
    map_pins() -> Vec<MapPin>;
    get_profile(id: i64) -> Profile;
    change_log(before: i64, limit: i64) -> Vec<ActivityItem>;
    person_history(id: i64) -> Vec<ActivityItem>;
    list_people() -> Vec<PersonSummary>;
    all_tags() -> Vec<String>;
    create_person(input: PersonInput) -> Person;
    update_person(id: i64, input: PersonInput) -> Person;
    delete_people(ids: Vec<i64>) -> Vec<i64>;
    set_pinned(ids: Vec<i64>, pinned: bool) -> ();
    set_tags(id: i64, tags: Vec<String>) -> Vec<String>;
    add_tag(ids: Vec<i64>, tag: String) -> ();
    not_sure() -> Vec<OwnedPoint>;
    add_points(person_id: i64, inputs: Vec<PointInput>) -> Vec<DataPoint>;
    update_point(id: i64, input: PointInput) -> DataPoint;
    rate_point(id: i64, confidence: Confidence) -> DataPoint;
    delete_point(id: i64) -> i64;
    create_note(person_id: i64, body: String) -> Note;
    update_note(id: i64, body: String) -> Note;
    delete_note(id: i64) -> Option<i64>;
    get_graph() -> GraphData;
    relations() -> Vec<String>;
    are_connected(a: i64, b: i64) -> bool;
    add_connection(person_id: i64, input: ConnectionInput) -> Vec<Link>;
    update_connection(person_id: i64, id: i64, input: ConnectionInput) -> Vec<Link>;
    delete_connection(id: i64) -> i64;
    connect_from_note(from: i64, to: i64) -> bool;
    list_files() -> Vec<FileRow>;
    file_info(file_id: i64, person_id: Option<i64>) -> FileInfo;
    update_file_link(person_id: i64, file_id: i64, link: LinkInput) -> ();
    set_avatar(person_id: i64, file_id: Option<i64>) -> ();
    set_file_voice(person_id: i64, file_id: i64, voice: bool) -> ();
    remove_files(person_id: i64, file_ids: Vec<i64>) -> Vec<i64>;
    search(query: String, limit: i64) -> Vec<SearchHit>;
    saved_searches() -> Vec<SavedSearch>;
    save_search(name: String, query: String) -> Vec<SavedSearch>;
    forget_search(id: i64) -> Vec<SavedSearch>;
    find_doubles() -> Vec<DoublePair>;
    not_a_double(a: i64, b: i64) -> ();
    combine(input: CombineInput) -> ();
    list_trash() -> Vec<TrashItem>;
    restore_trash(ids: Vec<i64>) -> ();
    empty_trash(only: Option<i64>) -> ();
    get_settings() -> Settings;
    save_settings(settings: Settings) -> ();
    add_files_from_paths(person_id: i64, paths: Vec<String>, voice: bool) -> AddFilesResult;
    convert_to_mp3(person_id: i64, file_id: i64) -> ();
    read_text_file(sha: String) -> TextPreview;
    open_file_externally(file_id: i64) -> ();
    save_file_copy(file_id: i64) -> bool;
    data_folder() -> ();
    open_link(url: String) -> ();
    list_backups() -> Vec<BackupInfo>;
    create_backup(elsewhere: bool) -> bool;
    restore_backup(path: Option<String>) -> bool;
    export_people(format: ExportFormat, ids: Vec<i64>) -> bool;
    import_people() -> Option<ImportResult>;
    user_search(run: u32, usernames: Vec<String>) -> usize;
    stop_user_search() -> ();
}

/// Where a picked or pasted file goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UploadAs {
    File,
    Voice,
    ProfilePhoto,
}

/// Sends a file's bytes as they are, so nothing is converted to JSON.
pub async fn upload_file(person_id: i64, file: &web_sys::File, name: &str, to: UploadAs) -> Result<AddFilesResult, String> {
    if !in_app_window() {
        return Err(NOT_IN_APP.into());
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await.map_err(js_error)?;
    let headers = js_sys::Object::new();
    let set = |k: &str, v: &str| js_sys::Reflect::set(&headers, &k.into(), &v.into()).map_err(js_error);
    set("x-person-id", &person_id.to_string())?;
    set("x-file-name", &String::from(js_sys::encode_uri_component(name)))?;
    match to {
        UploadAs::File => {}
        UploadAs::Voice => drop(set("x-voice", "1")?),
        UploadAs::ProfilePhoto => drop(set("x-avatar", "1")?),
    }
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"headers".into(), &headers).map_err(js_error)?;
    let out = tauri_invoke_with("upload_file", js_sys::Uint8Array::new(&buffer).into(), options.into()).await.map_err(js_error)?;
    serde_wasm_bindgen::from_value(out).map_err(|e| e.to_string())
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

/// Listens for the shell's events by name. The handler gets the event name and its payload.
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

/// Each answer from a User search as it arrives. Call the returned function to stop listening.
pub fn on_user_search(handler: impl Fn(Hit) + 'static) -> impl FnOnce() {
    listen(&["user-search"], move |_, payload| {
        if let Ok(hit) = serde_wasm_bindgen::from_value::<Hit>(payload) {
            handler(hit)
        }
    })
}

#[cfg(test)]
mod tests {
    /// A typo in a command name or argument would only show up at run time, so compare both sides here.
    #[test]
    fn every_command_exists_in_the_shell_with_the_same_arguments() {
        let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let shell = squash(include_str!("../../kesteral-tauri/src/commands.rs"));
        let registered = include_str!("../../kesteral-tauri/src/main.rs");
        let mine = include_str!("api.rs");
        let list = mine.split("\ncommands! {").nth(1).unwrap().split("\n}").next().unwrap();
        let mut n = 0;
        for line in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (name, rest) = line.split_once('(').unwrap();
            assert!(registered.contains(&format!("commands::{name},")), "{name} isn't registered");
            let start = shell.find(&format!(" {name}(")).unwrap_or_else(|| panic!("{name} doesn't exist"));
            let theirs = &shell[start..start + shell[start..].find("->").or(shell[start..].find('{')).unwrap()];
            for arg in rest.split(')').next().unwrap().split(", ").filter(|a| !a.is_empty()) {
                let arg_name = arg.split(':').next().unwrap();
                assert!(theirs.contains(&format!("{arg_name}: ")), "{name} has no {arg_name}: {theirs}");
            }
            n += 1;
        }
        // Everything registered is used, too (upload_file is called on its own).
        assert_eq!(registered.matches("commands::").count(), n + 1 + registered.matches("commands::clean_up").count() + registered.matches("commands::scheduled_backup").count());
    }
}
