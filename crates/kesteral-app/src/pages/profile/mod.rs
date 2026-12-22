//! A person's profile: who they are at a glance, then tabs for everything known about them.

mod accounts;
mod connections;
mod details;
mod files;
mod form;
mod history;
mod notes;
mod report;

use kesteral_core::fields;
use kesteral_core::models::*;
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use leptos_router::NavigateOptions;
use send_wrapper::SendWrapper;
use wasm_bindgen::JsCast;

use crate::api::{self, DragDrop, UploadAs};
use crate::app::{load, use_app};
use crate::dom;
use crate::icons::{Icon, IconName};
use crate::ui::{ConfirmDialog, Empty, ErrorNote, IconButton, Loading, PersonAvatar};
use files::Shelf;

/// The open profile, shared by its tabs.
#[derive(Clone, Copy)]
pub struct Open {
    pub id: i64,
    pub person: RwSignal<Person>,
    pub points: RwSignal<Vec<DataPoint>>,
    pub notes: RwSignal<Vec<Note>>,
    pub files: RwSignal<Vec<FileItem>>,
    pub links: RwSignal<Vec<Link>>,
    pub tab: RwSignal<Tab>,
}

pub fn use_open() -> Open {
    expect_context::<Open>()
}

impl Open {
    fn new(p: Profile, tab: Tab) -> Self {
        Self {
            id: p.person.id,
            person: RwSignal::new(p.person),
            points: RwSignal::new(p.points),
            notes: RwSignal::new(p.notes),
            files: RwSignal::new(p.files),
            links: RwSignal::new(p.connections),
            tab: RwSignal::new(tab),
        }
    }

    fn fill(self, p: Profile) {
        self.person.set(p.person);
        self.points.set(p.points);
        self.notes.set(p.notes);
        self.files.set(p.files);
        self.links.set(p.connections);
    }

    pub fn name(self) -> String {
        self.person.with(|p| p.name.clone())
    }

    fn count(self, t: Tab) -> Option<usize> {
        let shelf = |s: Shelf| self.files.with(|f| f.iter().filter(|x| s.holds(x)).count());
        Some(match t {
            Tab::Details => self.points.with(|p| p.iter().filter(|d| d.kind != PointKind::Account).count()),
            Tab::Accounts => self.points.with(|p| p.iter().filter(|d| d.kind == PointKind::Account).count()),
            Tab::Connections => self.links.with(Vec::len),
            Tab::Notes => self.notes.with(Vec::len),
            Tab::Pictures => shelf(Shelf::Pictures),
            Tab::Files => shelf(Shelf::Files),
            Tab::Voice => shelf(Shelf::Voice),
            Tab::History => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Details,
    Accounts,
    Connections,
    Notes,
    Pictures,
    Files,
    Voice,
    History,
}

impl Tab {
    const ALL: [Tab; 8] =
        [Tab::Details, Tab::Accounts, Tab::Connections, Tab::Notes, Tab::Pictures, Tab::Files, Tab::Voice, Tab::History];

    fn key(self) -> &'static str {
        match self {
            Tab::Details => "details",
            Tab::Accounts => "accounts",
            Tab::Connections => "connections",
            Tab::Notes => "notes",
            Tab::Pictures => "pictures",
            Tab::Files => "files",
            Tab::Voice => "voice",
            Tab::History => "history",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tab::Details => "Details",
            Tab::Accounts => "Accounts",
            Tab::Connections => "Connections",
            Tab::Notes => "Notes",
            Tab::Pictures => "Pictures",
            Tab::Files => "Files",
            Tab::Voice => "Voice messages",
            Tab::History => "History",
        }
    }

    fn from_key(key: &str) -> Tab {
        Tab::ALL.into_iter().find(|t| t.key() == key).unwrap_or(Tab::Details)
    }
}

/// The item a link points at, from `?at=`.
pub fn target() -> Option<i64> {
    use_query_map().with_untracked(|q| q.get("at")).and_then(|s| s.parse().ok())
}

/// Screenshots arrive as "image.png": name them by when they were pasted instead.
fn pasted_name(name: &str, mime: &str, now: &str) -> String {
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
    format!("Screenshot {now}.{ext}")
}

fn stamp_now() -> String {
    let d = js_sys::Date::new_0();
    format!("{} {:02}.{:02}.{:02}", dom::today_iso(), d.get_hours(), d.get_minutes(), d.get_seconds())
}

/// A guess from the file name, before the bytes are read.
fn looks_like_photo(path: &str) -> bool {
    let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp")
}

/// `/people/:id`, rebuilt for each person so nothing leaks from one profile into another.
#[component]
pub fn ProfilePage() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.read().get("id").and_then(|s| s.parse::<i64>().ok()));
    move || match id.get() {
        Some(id) => view! { <Loader id=id /> }.into_any(),
        None => view! { <Empty icon=IconName::People text="This person doesn't exist. Pick someone from People." /> }.into_any(),
    }
}

/// Loads the profile once, then keeps the same page and only swaps its data on a refresh.
#[component]
fn Loader(id: i64) -> impl IntoView {
    let query = use_query_map();
    let data = load(move || api::get_profile(id));
    let open = StoredValue::new(None::<Open>);
    let owner = Owner::current();
    let state = Memo::new(move |_| data.with(|d| match d {
        None => Err(None),
        Some(Err(e)) => Err(Some(e.clone())),
        Some(Ok(_)) => Ok(()),
    }));
    Effect::new(move |_| {
        if let (Some(Ok(p)), Some(o)) = (data.get(), open.get_value()) {
            o.fill(p);
        }
    });
    move || match state.get() {
        Err(None) => view! { <Loading rows=6 /> }.into_any(),
        Err(Some(e)) => view! { <ErrorNote text=e /> }.into_any(),
        Ok(()) => {
            let Some(Ok(p)) = data.get_untracked() else { return ().into_any() };
            let tab = Tab::from_key(&query.with_untracked(|q| q.get("tab")).unwrap_or_default());
            // The signals live as long as this person's page, not just this run of the closure.
            let make = move || Open::new(p, tab);
            let o = match &owner {
                Some(owner) => owner.with(make),
                None => make(),
            };
            open.set_value(Some(o));
            provide_context(o);
            view! { <View /> }.into_any()
        }
    }
}

#[component]
fn View() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let navigate = use_navigate();
    let query = use_query_map();
    let (id, tab) = (open.id, open.tab);
    Effect::new(move |_| app.crumb.set(Some(open.name())));
    on_cleanup(move || app.crumb.set(None));

    let set_tab = Callback::new(move |t: Tab| {
        tab.set(t);
        let url = if t == Tab::Details { format!("/people/{id}") } else { format!("/people/{id}?tab={}", t.key()) };
        navigate(&url, NavigateOptions { replace: true, scroll: false, ..Default::default() });
    });
    // Links to another tab of the same person.
    Effect::new(move |_| {
        let t = Tab::from_key(&query.with(|q| q.get("tab")).unwrap_or_default());
        if tab.get_untracked() != t {
            tab.set(t);
        }
    });

    // Files dropped anywhere on the window land on this profile.
    let dragging = RwSignal::new(false);
    let stop = SendWrapper::new(api::on_drag_drop(move |ev| match ev {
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
                set_tab.run(if paths.iter().all(|p| looks_like_photo(p)) { Tab::Pictures } else { Tab::Files });
            }
            spawn_local(async move {
                files::report(app, api::add_files_from_paths(id, paths, voice).await);
                app.refresh();
            });
        }
    }));
    on_cleanup(move || (stop.take())());

    // Ctrl+V with a screenshot or copied files adds them here. Pasting text works as usual.
    let paste = window_event_listener(ev::paste, move |e: web_sys::Event| {
        let Some(e) = e.dyn_ref::<web_sys::ClipboardEvent>() else { return };
        let Some(list) = e.clipboard_data().and_then(|d| d.files()) else { return };
        let picked: Vec<web_sys::File> = (0..list.length()).filter_map(|i| list.get(i)).collect();
        if picked.is_empty() {
            return;
        }
        e.prevent_default();
        let voice = tab.get_untracked() == Tab::Voice;
        if !voice && !dom::typing() {
            let photos = picked.iter().all(|f| f.type_().starts_with("image/"));
            set_tab.run(if photos { Tab::Pictures } else { Tab::Files });
        }
        let now = stamp_now();
        let named = picked.into_iter().map(|f| (pasted_name(&f.name(), &f.type_(), &now), f)).collect();
        spawn_local(async move {
            files::upload(app, id, named, if voice { UploadAs::Voice } else { UploadAs::File }).await;
        });
    });
    on_cleanup(move || paste.remove());

    let step = move |by: usize| {
        let at = Tab::ALL.iter().position(|t| *t == tab.get_untracked()).unwrap_or(0);
        let next = Tab::ALL[(at + by) % Tab::ALL.len()];
        set_tab.run(next);
        if let Some(b) = document().get_element_by_id(&format!("tab-{}", next.key())).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = b.focus();
        }
    };
    view! {
        <Header />
        <div class="tabs" role="tablist" aria-label="Profile" on:keydown=move |e| match e.key().as_str() {
            "ArrowRight" => step(1),
            "ArrowLeft" => step(Tab::ALL.len() - 1),
            _ => {}
        }>
            {Tab::ALL.into_iter().map(|t| view! {
                <button
                    class="tab"
                    role="tab"
                    id=format!("tab-{}", t.key())
                    aria-selected=move || (tab.get() == t).to_string()
                    tabindex=move || if tab.get() == t { "0" } else { "-1" }
                    on:click=move |_| set_tab.run(t)
                >
                    {t.label()}
                    {move || open.count(t).filter(|n| *n > 0).map(|n| view! { <span class="n">{n}</span> })}
                </button>
            }).collect_view()}
        </div>
        <div role="tabpanel" aria-label=move || tab.get().label()>
            {move || match tab.get() {
                Tab::Details => view! { <details::Details /> }.into_any(),
                Tab::Accounts => view! { <accounts::Accounts /> }.into_any(),
                Tab::Connections => view! { <connections::Links /> }.into_any(),
                Tab::Notes => view! { <notes::Notes /> }.into_any(),
                Tab::Pictures => view! { <files::Files shelf=Shelf::Pictures /> }.into_any(),
                Tab::Files => view! { <files::Files shelf=Shelf::Files /> }.into_any(),
                Tab::Voice => view! { <files::Files shelf=Shelf::Voice /> }.into_any(),
                Tab::History => view! { <history::History /> }.into_any(),
            }}
        </div>
        <Show when=move || dragging.get()>
            <div class="drop-over" aria-hidden="true">
                <Icon name=IconName::Upload />
                <span>{move || format!("Drop to add to {}", open.name())}</span>
            </div>
        </Show>
    }
}

/// The few things most often looked up, from the best rated detail of each kind.
fn at_a_glance(points: &[DataPoint], today: (i32, u32, u32)) -> Vec<(&'static str, String)> {
    let best = |kind: PointKind| {
        // The first of the best rated ones.
        points.iter().filter(|p| p.kind == kind).rev().max_by_key(|p| p.confidence).map(|p| p.value.clone())
    };
    let age = best(PointKind::Birthday).and_then(|b| fields::age(&b, today)).map(|a| a.to_string());
    [
        ("Age", age),
        ("Lives in", best(PointKind::Location)),
        ("Phone", best(PointKind::Phone)),
        ("Email", best(PointKind::Email)),
        ("Username", best(PointKind::Username)),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some((k, v?)))
    .collect()
}

#[component]
fn Header() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let navigate = StoredValue::new(use_navigate());
    let id = open.id;
    let deleting = RwSignal::new(false);
    let printing = RwSignal::new(false);
    let pinned = Signal::derive(move || open.person.with(|p| p.pinned));

    let pick_photo = move |e: ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(file) = input.files().and_then(|l| l.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            match api::upload_file(id, &file, &file.name(), UploadAs::ProfilePhoto).await {
                Ok(_) => { app.say("Profile photo changed"); app.refresh() }
                Err(e) => app.error(e),
            }
        });
    };
    let delete = move || {
        deleting.set(false);
        let name = open.name();
        app.run(api::delete_people(vec![id]), move |trash| {
            app.deleted(format!("Deleted {name}"), trash);
            navigate.with_value(|go| go("/people", Default::default()));
        });
    };
    let glance = Memo::new(move |_| open.points.with(|p| at_a_glance(p, dom::today())));
    view! {
        <header class="profile-head">
            <label class="avatar-edit" data-tip="Change profile photo" data-tip-side="start">
                <PersonAvatar name=Signal::derive(move || open.name()) photo=Signal::derive(move || open.person.with(|p| p.avatar_sha.clone())) size="xl" />
                <span class="avatar-over" aria-hidden="true"><Icon name=IconName::Image small=true /></span>
                <input type="file" accept="image/png,image/jpeg,image/gif,image/webp,image/bmp" class="visually-hidden" aria-label="Change profile photo" on:change=pick_photo />
            </label>
            <div class="profile-main">
                <h1 class="page-title">{move || open.name()}</h1>
                <div class="profile-sub">
                    {move || open.person.with(|p| p.aka.clone()).map(|a| view! { <span>{format!("Also known as {a}")}</span> })}
                    <Show when=move || open.person.with(|p| p.is_empty)><span>"Empty profile (fill in later)"</span></Show>
                    <TagEditor />
                </div>
            </div>
            <div class="page-actions">
                <IconButton icon=IconName::Pin label=Signal::derive(move || if pinned.get() { "Unpin".to_string() } else { "Pin to Dashboard".to_string() }) pressed=pinned
                    on_click=move || {
                        let next = !pinned.get_untracked();
                        app.run(api::set_pinned(vec![id], next), move |()| open.person.update(|p| p.pinned = next));
                    } />
                <a class="btn" href=format!("/user-search?person={id}")><Icon name=IconName::Globe small=true />"User search"</a>
                <button class="btn" on:click=move |_| printing.set(true)><Icon name=IconName::Printer small=true />"Save as PDF"</button>
                <IconButton icon=IconName::Trash label="Delete person" side="end" on_click=move || deleting.set(true) />
            </div>
        </header>
        <Show when=move || !glance.with(Vec::is_empty)>
            <dl class="glance">
                {move || glance.get().into_iter().map(|(k, v)| {
                    let copy = v.clone();
                    view! {
                        <div>
                            <dt>{k}</dt>
                            <dd><button class="plain" aria-label=format!("Copy {v}") data-tip="Copy" on:click=move |_| app.copy(&copy, "to clipboard")>{v.clone()}</button></dd>
                        </div>
                    }
                }).collect_view()}
            </dl>
        </Show>
        <Show when=move || deleting.get()>
            <ConfirmDialog
                title=format!("Delete {}?", open.name())
                text="Their details, notes, files and connections go too. You can get them back from Recently deleted for 30 days."
                confirm="Delete person"
                on_confirm=delete
                on_cancel=move || deleting.set(false)
            />
        </Show>
        <Show when=move || printing.get()><report::Report on_done=move || printing.set(false) /></Show>
    }
}

/// Tags as removable chips plus a small box with suggestions.
#[component]
fn TagEditor() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let draft = RwSignal::new(String::new());
    let known = load(api::all_tags);
    let tags = move || open.person.with(|p| p.tags.clone());
    let save = move |next: Vec<String>| app.run(api::set_tags(open.id, next), move |saved| open.person.update(|p| p.tags = saved));
    let add = move || {
        let new: Vec<String> = draft.get_untracked().split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        if !new.is_empty() {
            draft.set(String::new());
            save(open.person.with_untracked(|p| p.tags.iter().cloned().chain(new).collect()));
        }
    };
    let options = move || {
        let mine = tags();
        let all = known.get().and_then(Result::ok).unwrap_or_default();
        all.into_iter().filter(|k| !mine.iter().any(|t| t.eq_ignore_ascii_case(k))).map(|k| view! { <option value=k></option> }).collect_view()
    };
    view! {
        <span class="tag-editor">
            {move || tags().into_iter().map(|t| {
                let gone = t.clone();
                view! {
                    <span class="chip">
                        {t.clone()}
                        <IconButton icon=IconName::Close label=format!("Remove tag {t}") on_click=move || save(open.person.with_untracked(|p| p.tags.iter().filter(|x| **x != gone).cloned().collect())) />
                    </span>
                }
            }).collect_view()}
            <input
                class="input add"
                type="text"
                placeholder="Add tag"
                aria-label="Add tag"
                list="known-tags"
                prop:value=move || draft.get()
                on:input=move |e| {
                    draft.set(event_target_value(&e));
                    if draft.with_untracked(|d| d.ends_with(',')) {
                        add();
                    }
                }
                on:keydown=move |e| match e.key().as_str() {
                    "Enter" => { e.prevent_default(); add() }
                    "Backspace" if draft.with_untracked(String::is_empty) => {
                        let mut next = open.person.with_untracked(|p| p.tags.clone());
                        if next.pop().is_some() {
                            save(next);
                        }
                    }
                    "Escape" => draft.set(String::new()),
                    _ => {}
                }
                on:blur=move |_| add()
            />
            <datalist id="known-tags">{options}</datalist>
        </span>
    }
}

/// Scrolls to an item a link pointed at and marks it for a moment.
pub fn reveal(id: String) {
    set_timeout(
        move || {
            if let Some(el) = document().get_element_by_id(&id) {
                let how = js_sys::Object::new();
                let _ = js_sys::Reflect::set(&how, &"block".into(), &"center".into());
                let _ = js_sys::Reflect::get(&el, &"scrollIntoView".into()).map(|f| js_sys::Function::from(f).call1(&el, &how));
                let _ = el.class_list().add_1("found");
            }
        },
        std::time::Duration::from_millis(60),
    );
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn point(id: i64, kind: PointKind, value: &str) -> DataPoint {
        DataPoint {
            id,
            person_id: 1,
            kind,
            label: None,
            value: value.into(),
            extra: Extra::new(),
            source: None,
            found_on: None,
            confidence: Confidence::Unverified,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn pasted_screenshots_get_a_useful_name() {
        assert_eq!(pasted_name("image.png", "image/png", "2026-12-22 10.11.12"), "Screenshot 2026-12-22 10.11.12.png");
        assert_eq!(pasted_name("", "image/jpeg", "x"), "Screenshot x.jpg");
        assert_eq!(pasted_name("cat.png", "image/png", "x"), "cat.png");
    }

    #[test]
    fn glance_prefers_the_surest_detail() {
        let mut sure = point(2, PointKind::Phone, "222");
        sure.confidence = Confidence::Confirmed;
        let list = [point(1, PointKind::Phone, "111"), sure, point(3, PointKind::Birthday, "1990-01-05"), point(4, PointKind::Email, "a@b"), point(5, PointKind::Email, "c@d")];
        assert_eq!(at_a_glance(&list, (2026, 12, 22)), [("Age", "36".to_string()), ("Phone", "222".into()), ("Email", "a@b".into())]);
    }

    #[test]
    fn tabs_roundtrip() {
        for t in Tab::ALL {
            assert_eq!(Tab::from_key(t.key()), t);
        }
        assert_eq!(Tab::from_key("nope"), Tab::Details);
    }
}
