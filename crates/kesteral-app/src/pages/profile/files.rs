//! Pictures, Files and Voice messages tabs: a grid, a panel about the selected file, a right-click menu
//! and the viewer.

use kesteral_core::models::*;
use kesteral_core::{fields, time};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use super::{target, use_open, Open};
use crate::api::{self, UploadAs};
use crate::app::{load, show, use_app, App};
use crate::dom;
use crate::icons::{Icon, IconName};
use crate::ui::{menu_spot, opt, ConfidencePicker, Empty, Field, IconButton, Menu, MenuItem};
use crate::viewer::{FileThumb, Viewer};

/// One friendly line about what happened to added files, and whether it's bad news.
fn summary(r: &AddFilesResult) -> (String, bool) {
    let mut parts = Vec::new();
    if r.added > 0 {
        parts.push(format!("Added {}", count(r.added as i64, "file", "files")));
    }
    if r.already > 0 {
        parts.push(format!("{} already here", count(r.already as i64, "was", "were")));
    }
    if !r.failed.is_empty() {
        parts.push(format!("Couldn't add {}", r.failed.join(", ")));
    }
    if parts.is_empty() {
        parts.push("Nothing to add".into());
    }
    (parts.join(". "), !r.failed.is_empty() && r.added == 0)
}

pub fn report(app: App, result: Result<AddFilesResult, String>) {
    match result.map(|r| summary(&r)) {
        Ok((text, false)) => app.say(text),
        Ok((text, true)) | Err(text) => app.error(text),
    }
}

/// Adds picked or pasted files one after the other, then says how it went.
pub async fn upload(app: App, person: i64, files: Vec<(String, web_sys::File)>, to: UploadAs) {
    let mut total = AddFilesResult::default();
    let mut problem = None;
    for (name, f) in files {
        match api::upload_file(person, &f, &name, to).await {
            Ok(r) => total.merge(r),
            Err(e) => {
                total.failed.push(name);
                problem = Some(e);
            }
        }
    }
    report(app, match problem {
        Some(e) if total.added == 0 => Err(e),
        _ => Ok(total),
    });
    app.refresh();
}

/// Which tab a file shows in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shelf {
    Pictures,
    Files,
    Voice,
}

impl Shelf {
    pub fn holds(self, f: &FileItem) -> bool {
        match self {
            Shelf::Voice => f.voice,
            Shelf::Pictures => !f.voice && f.kind() == FileKind::Image,
            Shelf::Files => !f.voice && f.kind() != FileKind::Image,
        }
    }
}

/// What can be done with a file here.
#[derive(Clone, Copy)]
struct Actions {
    app: App,
    open: Open,
    converting: RwSignal<Option<i64>>,
}

impl Actions {
    /// Makes an MP3 from the file's sound and puts it in Voice messages.
    fn convert(self, id: i64) {
        if self.converting.get_untracked().is_some() {
            self.app.say("One file is still being converted.");
            return;
        }
        self.converting.set(Some(id));
        self.app.say("Converting to MP3…");
        spawn_local(async move {
            let result = api::convert_to_mp3(self.open.id, id).await;
            self.converting.try_set(None);
            match result {
                Ok(()) => { self.app.say("Converted. It's in Voice messages."); self.app.refresh() }
                Err(e) => self.app.error(e),
            }
        });
    }

    fn move_to(self, id: i64, voice: bool) {
        self.app.run(api::set_file_voice(self.open.id, id, voice), move |()| {
            self.open.files.update(|l| l.iter_mut().filter(|f| f.id == id).for_each(|f| f.voice = voice));
            self.app.say(if voice { "Moved to Voice messages" } else { "Moved to Files" });
        });
    }

    fn save_copy(self, id: i64) {
        self.app.run(api::save_file_copy(id), move |saved| if saved { self.app.say("Saved a copy") });
    }

    fn remove(self, id: i64) {
        self.app.run(api::remove_files(self.open.id, vec![id]), move |trash| {
            self.open.files.update(|l| l.retain(|f| f.id != id));
            self.app.deleted("Removed the file", trash);
        });
    }

    fn use_as_photo(self, file: Option<&FileItem>) {
        let sha = file.map(|f| f.sha256.clone());
        self.app.run(api::set_avatar(self.open.id, file.map(|f| f.id)), move |()| {
            self.app.say(if sha.is_some() { "Profile photo changed" } else { "Profile photo removed" });
            self.open.person.update(|p| p.avatar_sha = sha);
        });
    }

    fn is_photo(self, f: &FileItem) -> bool {
        self.open.person.with(|p| p.avatar_sha.as_deref() == Some(&f.sha256))
    }

    fn menu(self, f: &FileItem, view: impl Fn() + Send + Sync + 'static) -> Vec<MenuItem> {
        let (id, voice, file) = (f.id, f.voice, f.clone());
        let mut m = vec![
            MenuItem::new(IconName::Zoom, "Open", view),
            MenuItem::new(IconName::External, "Open in another app", move || self.app.run(api::open_file_externally(id), |()| {})),
        ];
        if f.kind() == FileKind::Image {
            m.push(MenuItem::new(IconName::User, "Use as profile photo", move || self.use_as_photo(Some(&file))));
        }
        if f.can_convert() {
            m.push(MenuItem::new(IconName::Audio, "Convert to MP3", move || self.convert(id)));
        }
        if voice || f.kind() == FileKind::Audio {
            let label = if voice { "Move to Files" } else { "Move to Voice messages" };
            m.push(MenuItem::new(if voice { IconName::File } else { IconName::Audio }, label, move || self.move_to(id, !voice)));
        }
        m.push(MenuItem::new(IconName::Save, "Save a copy", move || self.save_copy(id)));
        m.push(MenuItem::new(IconName::Trash, "Remove from profile", move || self.remove(id)).danger());
        m
    }
}

#[component]
pub fn Files(shelf: Shelf) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let act = Actions { app, open, converting: RwSignal::new(None) };
    let shown = Memo::new(move |_| open.files.with(|f| f.iter().filter(|x| shelf.holds(x)).cloned().collect::<Vec<_>>()));
    let selected = RwSignal::new(target().filter(|id| shown.with_untracked(|s| s.iter().any(|f| f.id == *id))));
    let viewing = RwSignal::new(None::<usize>);
    let busy = RwSignal::new(false);
    let menu = RwSignal::new(None::<(i64, (i32, i32))>);
    let view_file = move |id: i64| viewing.set(shown.with_untracked(|f| f.iter().position(|x| x.id == id)));
    let find = move |id: i64| shown.with(|l| l.iter().find(|f| f.id == id).cloned());

    let pick = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(list) = input.files() else { return };
        let files: Vec<_> = (0..list.length()).filter_map(|i| list.get(i)).map(|f| (f.name(), f)).collect();
        input.set_value("");
        if files.is_empty() {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            upload(app, open.id, files, if shelf == Shelf::Voice { UploadAs::Voice } else { UploadAs::File }).await;
            busy.try_set(false);
        });
    };
    let (add_label, accept, icon, empty) = match shelf {
        Shelf::Pictures => ("Add pictures", "image/*", IconName::Image, "Drop photos anywhere on this window, paste a screenshot, or choose Add pictures."),
        Shelf::Files => ("Add files", "", IconName::Upload, "Drop documents, videos or audio anywhere on this window, or choose Add files."),
        Shelf::Voice => (
            "Add voice messages",
            "audio/*,video/*",
            IconName::Audio,
            "Drop recordings here, or choose Add voice messages. To get one from a video, right-click it in Files and choose Convert to MP3.",
        ),
    };
    view! {
        <div class="stack">
            <div class="toolbar">
                <span class="muted">{move || shown.with(|s| if s.is_empty() { String::new() } else { format_size(s.iter().map(|f| f.size).sum()) })}</span>
                <span class="spacer"></span>
                <label class="btn primary" class:busy=move || busy.get()>
                    <Icon name=IconName::Upload small=true />
                    {move || if busy.get() { "Adding…" } else { add_label }}
                    <input type="file" multiple accept=accept class="visually-hidden" on:change=pick />
                </label>
            </div>
            <Show when=move || !shown.with(Vec::is_empty) fallback=move || view! { <section class="panel"><Empty icon=icon text=empty /></section> }>
                <div class="shelf" class:with-info=move || selected.get().is_some()>
                    <div class="tile-grid" class:photos=shelf == Shelf::Pictures>
                        <For each=move || shown.get() key=|f| (f.id, f.has_thumb) let:f>
                            {
                                let id = f.id;
                                let name = f.original_name.clone();
                                let size = format_size(f.size);
                                view! {
                                    <button
                                        class="tile"
                                        title=name.clone()
                                        aria-pressed=move || (selected.get() == Some(id)).to_string()
                                        on:click=move |_| selected.set(Some(id))
                                        on:dblclick=move |_| view_file(id)
                                        on:keydown=move |e| if e.key() == "Enter" { e.prevent_default(); view_file(id) }
                                        on:contextmenu=move |e| { e.prevent_default(); selected.set(Some(id)); menu.set(Some((id, menu_spot(&e)))) }
                                    >
                                        <span class="tile-thumb"><FileThumb file=f /></span>
                                        <span class="tile-name">{name.clone()}</span>
                                        <span class="tile-sub">{size}</span>
                                    </button>
                                }
                            }
                        </For>
                    </div>
                    {move || selected.get().map(|id| view! { <Info id=id act=act on_view=move || view_file(id) on_close=move || selected.set(None) /> })}
                </div>
            </Show>
        </div>
        {move || menu.get().and_then(|(id, at)| {
            let f = find(id)?;
            Some(view! { <Menu items=act.menu(&f, move || view_file(id)) at=at label=f.original_name on_close=move || menu.set(None) /> })
        })}
        {move || viewing.get().map(|i| view! { <Viewer items=shown.get_untracked() start=i on_close=move || viewing.set(None) /> })}
    }
}

#[component]
fn Info(id: i64, act: Actions, #[prop(into)] on_view: Callback<()>, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let info = load(move || api::file_info(id, Some(act.open.id)));
    // Removed from this profile, or moved to another tab.
    Effect::new(move |_| {
        if act.open.files.with(|l| !l.iter().any(|f| f.id == id)) {
            on_close.run(());
        }
    });
    view! {
        <aside class="panel info">
            <header class="panel-head"><h2>"File info"</h2><IconButton icon=IconName::Close label="Close" side="end" on_click=move || on_close.run(()) /></header>
            {show(info, move |i: FileInfo| view! { <InfoBody i=i act=act on_view=on_view /> })}
        </aside>
    }
}

#[component]
fn InfoBody(i: FileInfo, act: Actions, on_view: Callback<()>) -> impl IntoView {
    let f = i.file;
    let id = f.id;
    let source = RwSignal::new(f.source.clone().unwrap_or_default());
    let found_on = RwSignal::new(f.found_on.clone().unwrap_or_default());
    let confidence = RwSignal::new(f.confidence);
    let save = move || {
        let link = LinkInput { source: opt(source.get_untracked()), found_on: opt(found_on.get_untracked()), confidence: confidence.get_untracked() };
        act.app.run(api::update_file_link(act.open.id, id, link.clone()), move |()| {
            act.open.files.update(|l| l.iter_mut().filter(|f| f.id == id).for_each(|f| {
                (f.source, f.found_on, f.confidence) = (link.source.clone(), link.found_on.clone(), link.confidence);
            }));
        });
    };
    let mut facts = vec![("Type".to_string(), f.kind().label().to_string()), ("Size".into(), format_size(f.size))];
    if let (Some(w), Some(h)) = (f.width, f.height) {
        facts.push(("Dimensions".into(), format!("{w} × {h}")));
    }
    facts.push(("Added".into(), dom::fmt_date(f.added_at)));
    let place = i.exif.iter().find_map(|(_, v)| fields::parse_coords(v)).map(|(lat, lon)| format!("/map?at={lat},{lon}"));
    let facts = facts.into_iter().chain(i.exif).map(|(k, v)| {
        // Dates in photo details read like the rest of the app.
        let v = v.get(..10).filter(|d| k == "Taken" && d.len() == 10).map(|d| format!("{}{}", time::friendly_date(d), &v[10..])).unwrap_or(v);
        view! { <dt>{k}</dt><dd>{v}</dd> }
    }).collect_view();
    let others: Vec<_> = i.people.into_iter().filter(|p| p.id != act.open.id).collect();
    let file = f.clone();
    let photo = (f.kind() == FileKind::Image).then(|| view! {
        <button class="btn small" on:click=move |_| if untrack(|| act.is_photo(&file)) { act.use_as_photo(None) } else { act.use_as_photo(Some(&file)) }>
            {let f = f.clone(); move || if act.is_photo(&f) { "Remove profile photo" } else { "Use as profile photo" }}
        </button>
    });
    view! {
        <button class="info-thumb" aria-label="Open" on:click=move |_| on_view.run(())><FileThumb file=f.clone() /></button>
        <div class="panel-body form">
            <strong class="info-name">{f.original_name.clone()}</strong>
            <div class="row-buttons">
                <button class="btn small primary" on:click=move |_| on_view.run(())>"Open"</button>
                {photo}
                {f.can_convert().then(|| view! {
                    <button class="btn small" disabled=move || act.converting.get().is_some() on:click=move |_| act.convert(id)>
                        {move || if act.converting.get() == Some(id) { "Converting…" } else { "Convert to MP3" }}
                    </button>
                })}
                {place.map(|href| view! { <a class="btn small" href=href>"Show on map"</a> })}
            </div>
            <Field label="Where I found it".to_string() value=source hint="Site, link or person".to_string() on_leave=save />
            <Field label="Found on".to_string() value=found_on kind="date" on_leave=save />
            <div class="field"><span class="field-label">"How sure are you?"</span><ConfidencePicker value=confidence on_pick=move |c| { confidence.set(c); save() } /></div>
            <dl class="facts">{facts}</dl>
            {(!others.is_empty()).then(|| view! {
                <div class="field"><span class="field-label">"Also on"</span>
                    <div class="chips">{others.into_iter().map(|p| view! { <a class="tag" href=format!("/people/{}", p.id)>{p.name}</a> }).collect_view()}</div>
                </div>
            })}
            <button class="link-btn" on:click=move |_| act.remove(id)><Icon name=IconName::Trash small=true />"Remove from profile"</button>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries_read_naturally() {
        let r = |added, already, failed: &[&str]| AddFilesResult { added, already, failed: failed.iter().map(|s| s.to_string()).collect() };
        assert_eq!(summary(&r(1, 0, &[])).0, "Added 1 file");
        assert_eq!(summary(&r(3, 1, &[])).0, "Added 3 files. 1 was already here");
        assert_eq!(summary(&r(0, 2, &[])).0, "2 were already here");
        assert_eq!(summary(&r(0, 0, &["a.zip"])), ("Couldn't add a.zip".to_string(), true));
    }
}
