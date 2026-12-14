//! Pictures, Files and Voice messages tabs: a grid of the person's files, an
//! info panel for the selected one, a right-click menu, and the viewer.

use kesteral_core::models::{format_size, AddFilesResult, Confidence, FileInfo, FileItem, FileKind, LinkInput};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use super::use_profile;
use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{fmt_date, opt, use_toasts, ConfidencePicker, ConfirmDialog, Toasts};
use crate::viewer::{FileThumb, Viewer};

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// One friendly line about what happened to a batch of added files.
pub fn summary(r: &AddFilesResult) -> (String, bool) {
    let mut parts = Vec::new();
    if r.added > 0 {
        parts.push(format!("Added {}", plural(r.added, "file", "files")));
    }
    if r.already > 0 {
        parts.push(format!("{} already here", plural(r.already, "was", "were")));
    }
    if !r.failed.is_empty() {
        parts.push(format!("Couldn't add {}", r.failed.join(", ")));
    }
    if parts.is_empty() {
        parts.push("Nothing to add".into());
    }
    (parts.join(". "), !r.failed.is_empty() && r.added == 0)
}

pub fn report(toasts: Toasts, result: Result<AddFilesResult, String>) {
    match result {
        Ok(r) => {
            let (text, failed) = summary(&r);
            if failed {
                toasts.error(text)
            } else {
                toasts.show(text)
            }
        }
        Err(e) => toasts.error(e),
    }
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

/// Videos and recordings that aren't MP3 yet.
fn can_convert(f: &FileItem) -> bool {
    match f.kind() {
        FileKind::Video => true,
        FileKind::Audio => !f.mime.starts_with("audio/mpeg"),
        _ => false,
    }
}

/// Makes an MP3 from the file's sound and puts it in Voice messages.
fn convert(profile: super::Profile, toasts: Toasts, converting: RwSignal<Option<i64>>, file_id: i64) {
    if converting.get_untracked().is_some() {
        return;
    }
    converting.set(Some(file_id));
    toasts.show("Converting to MP3…");
    spawn_local(async move {
        let result = api::convert_to_mp3(profile.id, file_id).await;
        converting.set(None);
        match result {
            Ok(()) => {
                toasts.show("Converted. It's in Voice messages.");
                profile.reload_files();
                profile.reload_person();
            }
            Err(e) => toasts.error(e),
        }
    });
}

fn move_shelf(profile: super::Profile, toasts: Toasts, file_id: i64, voice: bool) {
    spawn_local(async move {
        match api::set_file_voice(profile.id, file_id, voice).await {
            Ok(()) => {
                profile.files.update(|l| l.iter_mut().filter(|f| f.id == file_id).for_each(|f| f.voice = voice));
                toasts.show(if voice { "Moved to Voice messages" } else { "Moved to Files" });
            }
            Err(e) => toasts.error(e),
        }
    });
}

#[component]
pub fn FilesTab(shelf: Shelf) -> impl IntoView {
    let profile = use_profile();
    let shown = Memo::new(move |_| profile.files.with(|f| f.iter().filter(|x| shelf.holds(x)).cloned().collect::<Vec<_>>()));
    let toasts = use_toasts();
    let selected = RwSignal::new(None::<i64>);
    let viewing = RwSignal::new(None::<usize>);
    let uploading = RwSignal::new(false);
    let converting = RwSignal::new(None::<i64>);
    // The right-click menu: which file, and where.
    let menu = RwSignal::new(None::<(i64, i32, i32)>);
    let voice = shelf == Shelf::Voice;

    let pick = move |e: leptos::ev::Event| {
        let Some(input) = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
        let Some(list) = input.files() else { return };
        let files: Vec<web_sys::File> = (0..list.length()).filter_map(|i| list.get(i)).collect();
        input.set_value("");
        if files.is_empty() {
            return;
        }
        uploading.set(true);
        spawn_local(async move {
            let mut total = AddFilesResult::default();
            let mut error = None;
            for f in &files {
                match api::upload_file(profile.id, f, voice).await {
                    Ok(r) => {
                        total.added += r.added;
                        total.already += r.already;
                        total.failed.extend(r.failed);
                    }
                    Err(e) => {
                        total.failed.push(f.name());
                        error = Some(e);
                    }
                }
            }
            uploading.set(false);
            match error {
                Some(e) if total.added == 0 => toasts.error(e),
                _ => report(toasts, Ok(total)),
            }
            profile.reload_files();
            profile.reload_person();
        });
    };

    let open = move |id: i64| {
        let idx = shown.with_untracked(|f| f.iter().position(|x| x.id == id));
        viewing.set(idx);
    };
    let (title, add_label, empty_text, accept, empty_icon) = match shelf {
        Shelf::Pictures => (
            "Pictures",
            "Add pictures",
            "Drop photos anywhere on this window, or choose Add pictures.",
            "image/*",
            IconName::Image,
        ),
        Shelf::Files => (
            "Files",
            "Add files",
            "Drop documents, videos or audio anywhere on this window, or choose Add files.",
            "",
            IconName::Upload,
        ),
        Shelf::Voice => (
            "Voice messages",
            "Add voice messages",
            "Drop recordings here, or choose Add voice messages. To get one from a video, right-click it in Files and choose Convert to MP3.",
            "audio/*,video/*",
            IconName::Audio,
        ),
    };
    let photos = shelf == Shelf::Pictures;

    view! {
        <div class="files-layout" class:with-info=move || selected.get().is_some()>
            <section class="panel">
                <header class="panel-head">
                    <h2 class="panel-title">{title}</h2>
                    <label class="btn small" class:busy=move || uploading.get()>
                        <Icon name=IconName::Upload small=true />
                        {move || if uploading.get() { "Adding…" } else { add_label }}
                        <input type="file" multiple accept=accept class="visually-hidden" on:change=pick />
                    </label>
                </header>
                {move || {
                    let files = shown.get();
                    if files.is_empty() {
                        return view! {
                            <div class="dropzone">
                                <Icon name=empty_icon />
                                <p>{empty_text}</p>
                            </div>
                        }.into_any();
                    }
                    view! {
                        <div class="file-grid" class:photos=photos>
                            {files.into_iter().map(|f| {
                                let id = f.id;
                                let name = f.original_name.clone();
                                let meta = format_size(f.size);
                                let tip = name.clone();
                                view! {
                                    <button
                                        class="tile"
                                        aria-pressed=move || (selected.get() == Some(id)).to_string()
                                        on:click=move |_| selected.set(Some(id))
                                        on:dblclick=move |_| open(id)
                                        on:keydown=move |e| if e.key() == "Enter" { e.prevent_default(); open(id) }
                                        on:contextmenu=move |e| {
                                            e.prevent_default();
                                            selected.set(Some(id));
                                            // The keyboard's menu key fires this at 0,0: open by the tile instead.
                                            let (x, y) = if e.client_x() == 0 && e.client_y() == 0 {
                                                e.target()
                                                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                                                    .map(|el| {
                                                        let r = el.get_bounding_client_rect();
                                                        (r.left() as i32 + 12, r.bottom() as i32 - 12)
                                                    })
                                                    .unwrap_or((0, 0))
                                            } else {
                                                (e.client_x(), e.client_y())
                                            };
                                            menu.set(Some((id, x, y)));
                                        }
                                        title=tip
                                    >
                                        <span class="tile-thumb"><FileThumb file=f /></span>
                                        <span class="tile-name">{name}</span>
                                        <span class="tile-meta">{meta}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }}
            </section>
            {move || selected.get().map(|id| view! {
                <InfoPanel file_id=id converting=converting on_open=move || open(id) on_close=move || selected.set(None) />
            })}
        </div>
        {move || menu.get().and_then(|(id, x, y)| {
            let f = shown.with_untracked(|l| l.iter().find(|f| f.id == id).cloned())?;
            Some(view! {
                <FileMenu
                    file=f
                    x=x
                    y=y
                    converting=converting
                    on_open=move || open(id)
                    on_close=move || menu.set(None)
                />
            })
        })}
        {move || viewing.get().map(|start| view! {
            <Viewer items=shown.get_untracked() start=start on_close=move || viewing.set(None) />
        })}
    }
}

/// What right-clicking a file offers. Escape or a click elsewhere closes it.
#[component]
fn FileMenu(
    file: FileItem,
    x: i32,
    y: i32,
    converting: RwSignal<Option<i64>>,
    #[prop(into)] on_open: Callback<()>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let id = file.id;
    let first = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if let Some(b) = first.get() {
            let _ = b.focus();
        }
    });
    // Keep the menu inside the window.
    let (w, h) = (window().inner_width(), window().inner_height());
    let max_x = w.ok().and_then(|v| v.as_f64()).map_or(x, |w| w as i32 - 230);
    let max_y = h.ok().and_then(|v| v.as_f64()).map_or(y, |h| h as i32 - 150);
    let (left, top) = (x.min(max_x).max(4), y.min(max_y).max(4));

    let step = |e: &leptos::ev::KeyboardEvent| {
        let next = match e.key().as_str() {
            "ArrowDown" => true,
            "ArrowUp" => false,
            _ => return,
        };
        e.prevent_default();
        let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let target = if next { el.next_element_sibling() } else { el.previous_element_sibling() };
        if let Some(t) = target.and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = t.focus();
        }
    };
    let run = move |action: Box<dyn FnOnce()>| {
        on_close.run(());
        action();
    };
    let convertible = can_convert(&file);
    let voice = file.voice;
    let audio = file.kind() == FileKind::Audio;
    view! {
        <div
            class="menu-backdrop"
            on:click=move |_| on_close.run(())
            on:contextmenu=move |e| {
                e.prevent_default();
                on_close.run(())
            }
        ></div>
        <div
            class="context-menu"
            role="menu"
            aria-label=file.original_name.clone()
            style:left=format!("{left}px")
            style:top=format!("{top}px")
            on:keydown=move |e| {
                if e.key() == "Escape" || e.key() == "Tab" {
                    e.prevent_default();
                    on_close.run(());
                } else {
                    step(&e);
                }
            }
        >
            <button class="menu-item" role="menuitem" node_ref=first on:click=move |_| run(Box::new(move || on_open.run(())))>
                <Icon name=IconName::External small=true />
                "Open"
            </button>
            {convertible.then(|| view! {
                <button
                    class="menu-item"
                    role="menuitem"
                    disabled=move || converting.get().is_some()
                    on:click=move |_| run(Box::new(move || convert(profile, toasts, converting, id)))
                >
                    <Icon name=IconName::Audio small=true />
                    "Convert to MP3"
                </button>
            })}
            {(voice || audio).then(|| view! {
                <button class="menu-item" role="menuitem" on:click=move |_| run(Box::new(move || move_shelf(profile, toasts, id, !voice)))>
                    <Icon name=if voice { IconName::File } else { IconName::Audio } small=true />
                    {if voice { "Move to Files" } else { "Move to Voice messages" }}
                </button>
            })}
        </div>
    }
}

#[component]
fn InfoPanel(
    file_id: i64,
    converting: RwSignal<Option<i64>>,
    #[prop(into)] on_open: Callback<()>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let info = RwSignal::new(None::<FileInfo>);
    let source = RwSignal::new(String::new());
    let found_on = RwSignal::new(String::new());
    let confidence = RwSignal::new(Confidence::Unverified);
    let removing = RwSignal::new(false);

    spawn_local(async move {
        match api::file_info(file_id, Some(profile.id)).await {
            Ok(i) => {
                source.set(i.file.source.clone().unwrap_or_default());
                found_on.set(i.file.found_on.clone().unwrap_or_default());
                confidence.set(i.file.confidence);
                info.set(Some(i));
            }
            Err(e) => toasts.error(e),
        }
    });

    let save = move || {
        let link = LinkInput {
            source: opt(source.get_untracked()),
            found_on: opt(found_on.get_untracked()),
            confidence: confidence.get_untracked(),
        };
        let unchanged = info.with_untracked(|i| {
            i.as_ref().is_some_and(|i| {
                i.file.source == link.source && i.file.found_on == link.found_on && i.file.confidence == link.confidence
            })
        });
        if unchanged {
            return;
        }
        spawn_local(async move {
            match api::update_file_link(profile.id, file_id, &link).await {
                Ok(()) => {
                    let apply = |f: &mut FileItem| {
                        f.source = link.source.clone();
                        f.found_on = link.found_on.clone();
                        f.confidence = link.confidence;
                    };
                    info.update(|i| {
                        if let Some(i) = i {
                            apply(&mut i.file)
                        }
                    });
                    profile.files.update(|l| l.iter_mut().filter(|f| f.id == file_id).for_each(apply));
                }
                Err(e) => toasts.error(e),
            }
        });
    };

    let is_avatar = move || {
        let sha = info.with(|i| i.as_ref().map(|i| i.file.sha256.clone()));
        profile.person.with(|p| p.as_ref().and_then(|p| p.avatar_sha.clone())) == sha && sha.is_some()
    };
    let toggle_avatar = move |_| {
        let next = if is_avatar() { None } else { Some(file_id) };
        spawn_local(async move {
            match api::set_avatar(profile.id, next).await {
                Ok(()) => {
                    toasts.show(if next.is_some() { "Profile photo changed" } else { "Profile photo removed" });
                    profile.reload_person();
                }
                Err(e) => toasts.error(e),
            }
        });
    };
    let remove = Callback::new(move |_| {
        removing.set(false);
        spawn_local(async move {
            match api::remove_file(profile.id, file_id).await {
                Ok(()) => {
                    profile.files.update(|l| l.retain(|f| f.id != file_id));
                    profile.reload_person();
                    on_close.run(());
                }
                Err(e) => toasts.error(e),
            }
        });
    });

    view! {
        <aside class="panel info-panel">
            <header class="panel-head">
                <h2 class="panel-title">"File info"</h2>
                <button class="btn icon-only" aria-label="Close" data-tip="Close" data-tip-side="end" on:click=move |_| on_close.run(())>
                    <Icon name=IconName::Close small=true />
                </button>
            </header>
            {move || info.get().map(|i| {
                let f = i.file.clone();
                let kind = f.kind();
                let mut facts = vec![("Type", kind.label().to_string()), ("Size", format_size(f.size))];
                if let (Some(w), Some(h)) = (f.width, f.height) {
                    facts.push(("Dimensions", format!("{w} × {h}")));
                }
                facts.push(("Added", fmt_date(f.added_at)));
                let others: Vec<_> = i.people.iter().filter(|p| p.id != profile.id).cloned().collect();
                view! {
                    <button class="info-preview" on:click=move |_| on_open.run(()) aria-label="Open">
                        <FileThumb file=f.clone() />
                    </button>
                    <div class="panel-body">
                        <div class="info-name selectable">{f.original_name.clone()}</div>
                        <div class="info-actions">
                            <button class="btn small primary" on:click=move |_| on_open.run(())>"Open"</button>
                            {(kind == FileKind::Image).then(|| view! {
                                <button class="btn small" on:click=toggle_avatar>
                                    {move || if is_avatar() { "Remove profile photo" } else { "Use as profile photo" }}
                                </button>
                            })}
                            {can_convert(&f).then(|| view! {
                                <button
                                    class="btn small"
                                    disabled=move || converting.get().is_some()
                                    on:click=move |_| convert(profile, toasts, converting, file_id)
                                >
                                    {move || if converting.get() == Some(file_id) { "Converting…" } else { "Convert to MP3" }}
                                </button>
                            })}
                        </div>
                        <dl class="facts">
                            {facts.into_iter().map(|(k, v)| view! { <dt>{k}</dt><dd>{v}</dd> }).collect_view()}
                        </dl>
                    </div>
                    <div class="panel-section form">
                        <label class="field">
                            <span class="field-label">"Where I found it"</span>
                            <input class="input" type="text" placeholder="Site, link or person"
                                prop:value=move || source.get()
                                on:input=move |e| source.set(event_target_value(&e))
                                on:change=move |_| save() />
                        </label>
                        <label class="field">
                            <span class="field-label">"Found on"</span>
                            <input class="input" type="date"
                                prop:value=move || found_on.get()
                                on:input=move |e| found_on.set(event_target_value(&e))
                                on:change=move |_| save() />
                        </label>
                        <div class="field">
                            <span class="field-label">"How sure are you?"</span>
                            <ConfidencePicker value=confidence on_change=Callback::new(move |_| save()) />
                        </div>
                    </div>
                    {(!i.exif.is_empty()).then(|| view! {
                        <div class="panel-section">
                            <h3 class="section-title">"Photo details"</h3>
                            <dl class="facts">
                                {i.exif.iter().map(|(k, v)| view! { <dt>{k.clone()}</dt><dd class="selectable">{v.clone()}</dd> }).collect_view()}
                            </dl>
                        </div>
                    })}
                    {(!others.is_empty()).then(|| view! {
                        <div class="panel-section">
                            <h3 class="section-title">"Also on"</h3>
                            <div class="chips">
                                {others.into_iter().map(|p| view! { <a class="tag link" href=format!("/people/{}", p.id)>{p.name}</a> }).collect_view()}
                            </div>
                        </div>
                    })}
                    <div class="panel-section">
                        <button class="btn small danger-ghost" on:click=move |_| removing.set(true)>
                            <Icon name=IconName::Trash small=true />
                            "Remove from profile"
                        </button>
                    </div>
                }
            })}
        </aside>
        <Show when=move || removing.get()>
            <ConfirmDialog
                title="Remove this file?".to_string()
                text="It comes off this profile. If no one else has it, it's deleted.".to_string()
                confirm="Remove file"
                on_confirm=remove
                on_cancel=move || removing.set(false)
            />
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(added: usize, already: usize, failed: &[&str]) -> AddFilesResult {
        AddFilesResult {
            added,
            already,
            failed: failed.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn summaries_read_naturally() {
        assert_eq!(summary(&r(1, 0, &[])).0, "Added 1 file");
        assert_eq!(summary(&r(3, 1, &[])).0, "Added 3 files. 1 was already here");
        assert_eq!(summary(&r(0, 2, &[])).0, "2 were already here");
        assert_eq!(summary(&r(0, 0, &["a.zip"])), ("Couldn't add a.zip".to_string(), true));
    }
}
