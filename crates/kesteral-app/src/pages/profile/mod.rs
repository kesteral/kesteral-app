//! A person's profile: header with photo, name, tags and pin, then the Details / Accounts / Notes / Files tabs.

mod details;
mod files;
mod notes;

use kesteral_core::models::{DataPoint, FileItem, Note, Person, PointKind};
use wasm_bindgen::JsCast;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use leptos_router::NavigateOptions;

use crate::api::{self, DragDrop};
use files::Shelf;
use crate::icons::{Icon, IconName};
use crate::ui::{use_crumb, use_toasts, ConfirmDialog, Empty, ErrorNote, Loading, PersonAvatar};

/// Everything loaded for the open profile, shared by its tabs.
#[derive(Clone, Copy)]
pub struct Profile {
    pub id: i64,
    pub person: RwSignal<Option<Person>>,
    pub points: RwSignal<Vec<DataPoint>>,
    pub notes: RwSignal<Vec<Note>>,
    pub files: RwSignal<Vec<FileItem>>,
    pub loaded: RwSignal<bool>,
}

impl Profile {
    fn new(id: i64) -> Self {
        Self {
            id,
            person: RwSignal::new(None),
            points: RwSignal::new(Vec::new()),
            notes: RwSignal::new(Vec::new()),
            files: RwSignal::new(Vec::new()),
            loaded: RwSignal::new(false),
        }
    }

    pub fn reload_person(self) {
        spawn_local(async move {
            if let Ok(p) = api::get_person(self.id).await {
                self.person.set(Some(p));
            }
        });
    }

    pub fn reload_files(self) {
        spawn_local(async move {
            if let Ok(f) = api::list_person_files(self.id).await {
                self.files.set(f);
            }
        });
    }

    pub fn name(self) -> String {
        self.person.with(|p| p.as_ref().map(|p| p.name.clone()).unwrap_or_default())
    }
}

pub fn use_profile() -> Profile {
    expect_context::<Profile>()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Details,
    Accounts,
    Pictures,
    Notes,
    Files,
    Voice,
}

impl Tab {
    const ALL: [Tab; 6] = [Tab::Details, Tab::Accounts, Tab::Pictures, Tab::Notes, Tab::Files, Tab::Voice];

    fn key(self) -> &'static str {
        match self {
            Tab::Details => "details",
            Tab::Accounts => "accounts",
            Tab::Pictures => "pictures",
            Tab::Notes => "notes",
            Tab::Files => "files",
            Tab::Voice => "voice",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tab::Details => "Details",
            Tab::Accounts => "Accounts",
            Tab::Pictures => "Pictures",
            Tab::Notes => "Notes",
            Tab::Files => "Files",
            Tab::Voice => "Voice messages",
        }
    }

    fn from_key(key: &str) -> Tab {
        Tab::ALL.into_iter().find(|t| t.key() == key).unwrap_or(Tab::Details)
    }
}

/// Whether a text box has focus, so a paste shouldn't switch tabs under the cursor.
fn typing() -> bool {
    let active = web_sys::window().and_then(|w| w.document()).and_then(|d| d.active_element());
    active.is_some_and(|el| matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA"))
}

/// Screenshots arrive as "image.png": name them by the time they were pasted instead.
fn pasted_name(name: &str, mime: &str) -> String {
    let generic = name.is_empty() || name.rsplit_once('.').is_some_and(|(stem, _)| stem == "image");
    if !generic {
        return name.to_string();
    }
    let ext = match mime {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        _ => "png",
    };
    let d = js_sys::Date::new_0();
    format!(
        "Screenshot {}-{:02}-{:02} {:02}.{:02}.{:02}.{ext}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds()
    )
}

/// `/people/:id`. Rebuilt whenever the id changes so no state leaks between profiles.
#[component]
pub fn ProfilePage() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.read().get("id").and_then(|s| s.parse::<i64>().ok()));
    move || match id.get() {
        Some(id) => view! { <ProfileView id=id /> }.into_any(),
        None => view! { <Empty icon=IconName::People text="This person doesn't exist. Pick someone from People." /> }
            .into_any(),
    }
}

#[component]
fn ProfileView(id: i64) -> impl IntoView {
    let toasts = use_toasts();
    let crumb = use_crumb();
    let navigate = use_navigate();
    let query = use_query_map();

    let profile = Profile::new(id);
    provide_context(profile);
    let error = RwSignal::new(None::<String>);

    spawn_local(async move {
        let (person, points, notes, files) = futures_join(id).await;
        match person {
            Ok(p) => {
                crumb.0.set(Some(p.name.clone()));
                profile.person.set(Some(p));
            }
            Err(e) => error.set(Some(e)),
        }
        profile.points.set(points.unwrap_or_default());
        profile.notes.set(notes.unwrap_or_default());
        profile.files.set(files.unwrap_or_default());
        profile.loaded.set(true);
    });
    Effect::new(move |_| {
        if let Some(name) = profile.person.with(|p| p.as_ref().map(|p| p.name.clone())) {
            crumb.0.set(Some(name));
        }
    });
    on_cleanup(move || crumb.0.set(None));

    let tab = RwSignal::new(Tab::from_key(&query.read_untracked().get("tab").unwrap_or_default()));
    let set_tab = {
        let navigate = navigate.clone();
        move |t: Tab| {
            tab.set(t);
            let url = if t == Tab::Details { format!("/people/{id}") } else { format!("/people/{id}?tab={}", t.key()) };
            navigate(&url, NavigateOptions { replace: true, scroll: false, ..Default::default() });
        }
    };

    // Files dropped anywhere on the window land on this profile.
    let dragging = RwSignal::new(false);
    let stop = api::on_drag_drop({
        let set_tab = set_tab.clone();
        move |ev| match ev {
            DragDrop::Enter => dragging.set(true),
            DragDrop::Leave => dragging.set(false),
            DragDrop::Drop(paths) => {
                dragging.set(false);
                if paths.is_empty() {
                    return;
                }
                // Dropped on Voice messages, they stay there.
                let voice = tab.get_untracked() == Tab::Voice;
                if !voice {
                    set_tab(if paths.iter().all(|p| looks_like_photo(p)) { Tab::Pictures } else { Tab::Files });
                }
                spawn_local(async move {
                    let result = api::add_files_from_paths(id, &paths, voice).await;
                    files::report(toasts, result);
                    profile.reload_files();
                    profile.reload_person();
                });
            }
        }
    });
    let stop = send_wrapper::SendWrapper::new(stop);
    on_cleanup(move || (stop.take())());

    // Ctrl+V with a screenshot or copied files adds them here. Pasting text works as usual.
    let paste = window_event_listener(leptos::ev::paste, {
        let set_tab = set_tab.clone();
        move |e: web_sys::Event| {
            let Some(e) = e.dyn_ref::<web_sys::ClipboardEvent>() else { return };
            let Some(list) = e.clipboard_data().and_then(|d| d.files()) else { return };
            let files: Vec<web_sys::File> = (0..list.length()).filter_map(|i| list.get(i)).collect();
            if files.is_empty() {
                return;
            }
            e.prevent_default();
            let voice = tab.get_untracked() == Tab::Voice;
            if !voice && !typing() {
                let photos = files.iter().all(|f| f.type_().starts_with("image/"));
                set_tab(if photos { Tab::Pictures } else { Tab::Files });
            }
            spawn_local(async move {
                let mut total = kesteral_core::models::AddFilesResult::default();
                let mut error = None;
                for f in &files {
                    let name = pasted_name(&f.name(), &f.type_());
                    match api::upload_file_named(id, f, &name, voice).await {
                        Ok(r) => {
                            total.added += r.added;
                            total.already += r.already;
                            total.failed.extend(r.failed);
                        }
                        Err(err) => {
                            total.failed.push(name);
                            error = Some(err);
                        }
                    }
                }
                match error {
                    Some(err) if total.added == 0 => toasts.error(err),
                    _ => files::report(toasts, Ok(total)),
                }
                profile.reload_files();
                profile.reload_person();
            });
        }
    });
    on_cleanup(move || paste.remove());

    let counts = move |t: Tab| -> usize {
        match t {
            Tab::Details => profile.points.with(|p| p.iter().filter(|d| d.kind != PointKind::Account).count()),
            Tab::Accounts => profile.points.with(|p| p.iter().filter(|d| d.kind == PointKind::Account).count()),
            Tab::Notes => profile.notes.with(Vec::len),
            Tab::Pictures => profile.files.with(|f| f.iter().filter(|x| Shelf::Pictures.holds(x)).count()),
            Tab::Files => profile.files.with(|f| f.iter().filter(|x| Shelf::Files.holds(x)).count()),
            Tab::Voice => profile.files.with(|f| f.iter().filter(|x| Shelf::Voice.holds(x)).count()),
        }
    };

    view! {
        {move || error.get().map(|e| view! { <ErrorNote text=e /> })}
        <Show
            when=move || profile.person.with(Option::is_some)
            fallback=move || view! { <Show when=move || error.with(Option::is_none)><Loading rows=4 /></Show> }
        >
            <Header />
            <div class="tabs" role="tablist">
                {Tab::ALL
                    .into_iter()
                    .map(|t| {
                        let set_tab = set_tab.clone();
                        view! {
                            <button
                                class="tab"
                                role="tab"
                                aria-selected=move || (tab.get() == t).to_string()
                                on:click=move |_| set_tab(t)
                            >
                                {t.label()}
                                <span class="tab-count">{move || counts(t)}</span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <div class="tab-panel" role="tabpanel">
                {move || match tab.get() {
                    Tab::Details => view! { <details::DetailsTab /> }.into_any(),
                    Tab::Accounts => view! { <details::AccountsTab /> }.into_any(),
                    Tab::Notes => view! { <notes::NotesTab /> }.into_any(),
                    Tab::Pictures => view! { <files::FilesTab shelf=Shelf::Pictures /> }.into_any(),
                    Tab::Files => view! { <files::FilesTab shelf=Shelf::Files /> }.into_any(),
                    Tab::Voice => view! { <files::FilesTab shelf=Shelf::Voice /> }.into_any(),
                }}
            </div>
        </Show>
        <Show when=move || dragging.get()>
            <div class="drop-overlay" aria-hidden="true">
                <div class="drop-card">
                    <Icon name=IconName::Upload />
                    <span>{move || format!("Drop to add to {}", profile.name())}</span>
                </div>
            </div>
        </Show>
    }
}

/// Guess from the file name, before the bytes are read.
fn looks_like_photo(path: &str) -> bool {
    let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp")
}

async fn futures_join(
    id: i64,
) -> (
    Result<Person, String>,
    Result<Vec<DataPoint>, String>,
    Result<Vec<Note>, String>,
    Result<Vec<FileItem>, String>,
) {
    // Each call is a quick local query; running them back to back keeps the code simple.
    let person = api::get_person(id).await;
    let points = api::list_points(id).await;
    let notes = api::list_notes(id).await;
    let files = api::list_person_files(id).await;
    (person, points, notes, files)
}

#[component]
fn Header() -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let navigate = use_navigate();
    let confirming = RwSignal::new(false);

    let field = move |f: fn(&Person) -> Option<String>| move || profile.person.with(|p| p.as_ref().and_then(f));
    let name = Signal::derive(move || profile.name());
    let photo = Signal::derive(field(|p| p.avatar_sha.clone()));
    let pinned = move || profile.person.with(|p| p.as_ref().is_some_and(|p| p.pinned));
    let is_empty = move || profile.person.with(|p| p.as_ref().is_some_and(|p| p.is_empty));

    let toggle_pin = move |_| {
        let next = !pinned();
        spawn_local(async move {
            match api::set_pinned(profile.id, next).await {
                Ok(()) => profile.person.update(|p| {
                    if let Some(p) = p {
                        p.pinned = next;
                    }
                }),
                Err(e) => toasts.error(e),
            }
        });
    };
    let delete = Callback::new(move |_| {
        let navigate = navigate.clone();
        let name = profile.name();
        spawn_local(async move {
            match api::delete_person(profile.id).await {
                Ok(()) => {
                    toasts.show(format!("Deleted {name}"));
                    navigate("/people", Default::default());
                }
                Err(e) => toasts.error(e),
            }
        });
    });

    let pick_photo = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(file) = input.files().and_then(|l| l.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            match api::upload_avatar(profile.id, &file).await {
                Ok(_) => {
                    toasts.show("Profile photo changed");
                    profile.reload_person();
                    profile.reload_files();
                }
                Err(e) => toasts.error(e),
            }
        });
    };

    view! {
        <div class="profile-head">
            <label class="avatar-edit" data-tip="Change profile photo" data-tip-side="start">
                <PersonAvatar name=name photo=photo large=true />
                <span class="avatar-overlay" aria-hidden="true"><Icon name=IconName::Image small=true /></span>
                <input type="file" accept="image/png,image/jpeg,image/gif,image/webp,image/bmp" class="visually-hidden"
                    aria-label="Change profile photo" on:change=pick_photo />
            </label>
            <div class="profile-main">
                <h1 class="page-title">{name}</h1>
                <div class="profile-meta">
                    <Show when=is_empty>
                        <span class="tag warn">"Empty profile"</span>
                    </Show>
                    {move || field(|p| p.aka.clone())().map(|a| view! { <span class="aka">{format!("aka {a}")}</span> })}
                    <TagEditor />
                </div>
            </div>
            <div class="page-actions">
                <button
                    class="btn icon-only pin"
                    class:on=pinned
                    aria-label=move || if pinned() { "Unpin" } else { "Pin" }
                    data-tip=move || if pinned() { "Unpin" } else { "Pin to Dashboard" }
                    on:click=toggle_pin
                >
                    <Icon name=IconName::Pin />
                </button>
                <button
                    class="btn icon-only"
                    aria-label="Delete person"
                    data-tip="Delete person"
                    data-tip-side="end"
                    on:click=move |_| confirming.set(true)
                >
                    <Icon name=IconName::Trash />
                </button>
            </div>
        </div>
        <Show when=move || confirming.get()>
            <ConfirmDialog
                title=format!("Delete {}?", profile.name())
                text="Their details, notes and files go too. Files that other people also have are kept.".to_string()
                confirm="Delete person"
                on_confirm=delete
                on_cancel=move || confirming.set(false)
            />
        </Show>
    }
}

/// Tags as removable chips plus a small input with suggestions.
#[component]
fn TagEditor() -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let draft = RwSignal::new(String::new());
    let known = RwSignal::new(Vec::<String>::new());
    spawn_local(async move {
        if let Ok(t) = api::all_tags().await {
            known.set(t);
        }
    });
    let tags = move || profile.person.with(|p| p.as_ref().map(|p| p.tags.clone()).unwrap_or_default());

    let save = move |next: Vec<String>| {
        spawn_local(async move {
            match api::set_tags(profile.id, &next).await {
                Ok(saved) => {
                    known.update(|k| {
                        for t in &saved {
                            if !k.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                                k.push(t.clone());
                            }
                        }
                    });
                    profile.person.update(|p| {
                        if let Some(p) = p {
                            p.tags = saved;
                        }
                    });
                }
                Err(e) => toasts.error(e),
            }
        });
    };
    let add = move || {
        let text = draft.get_untracked();
        let new: Vec<String> = text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        if new.is_empty() {
            return;
        }
        draft.set(String::new());
        let mut next = tags();
        next.extend(new);
        save(next);
    };
    let list_id = format!("tags-{}", profile.id);

    view! {
        <div class="tag-editor">
            {move || tags()
                .into_iter()
                .map(|t| {
                    let remove = t.clone();
                    view! {
                        <span class="tag chip">
                            {t.clone()}
                            <button
                                class="chip-x"
                                aria-label=format!("Remove tag {t}")
                                on:click=move |_| save(tags().into_iter().filter(|x| *x != remove).collect())
                            >
                                <Icon name=IconName::Close small=true />
                            </button>
                        </span>
                    }
                })
                .collect_view()}
            <label class="tag-add">
                <Icon name=IconName::Tag small=true />
                <input
                    type="text"
                    placeholder="Add tag"
                    aria-label="Add tag"
                    list=list_id.clone()
                    prop:value=move || draft.get()
                    on:input=move |e| {
                        let v = event_target_value(&e);
                        draft.set(v.clone());
                        if v.ends_with(',') {
                            add();
                        }
                    }
                    on:keydown=move |e| match e.key().as_str() {
                        "Enter" => {
                            e.prevent_default();
                            add();
                        }
                        "Backspace" if draft.with_untracked(String::is_empty) => {
                            let mut next = tags();
                            if next.pop().is_some() {
                                save(next);
                            }
                        }
                        "Escape" => draft.set(String::new()),
                        _ => {}
                    }
                    on:blur=move |_| add()
                />
            </label>
            <datalist id=list_id>
                {move || known.get().into_iter().filter(|k| !tags().iter().any(|t| t.eq_ignore_ascii_case(k)))
                    .map(|k| view! { <option value=k></option> }).collect_view()}
            </datalist>
        </div>
    }
}
