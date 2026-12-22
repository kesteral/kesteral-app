//! Full-window viewer for photos, PDFs, text, audio and video, with arrow keys to step through.

use kesteral_core::models::{format_size, FileItem, FileKind};
use leptos::ev;
use leptos::html;
use leptos::prelude::*;

use crate::app::{load, show, use_app};
use crate::icons::{Icon, IconName};
use crate::ui::{Empty, IconButton};
use crate::{api, dom};

#[component]
pub fn Viewer(items: Vec<FileItem>, start: usize, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let app = use_app();
    let count = items.len();
    let items = StoredValue::new(items);
    let index = RwSignal::new(start.min(count.saturating_sub(1)));
    let current = Memo::new(move |_| items.with_value(|i| i.get(index.get()).cloned()));
    let step = move |by: usize| {
        if count > 1 {
            index.update(|i| *i = (*i + by) % count);
        }
    };
    let root = NodeRef::<html::Div>::new();
    dom::hold_focus(root);
    let keys = window_event_listener(ev::keydown, move |e| match e.key().as_str() {
        "Escape" => {
            e.prevent_default();
            on_close.run(());
        }
        // A focused player uses the arrows to skip.
        "ArrowLeft" | "ArrowRight" if dom::active_element().is_some_and(|a| matches!(a.tag_name().as_str(), "AUDIO" | "VIDEO")) => {}
        "ArrowLeft" => step(count.saturating_sub(1)),
        "ArrowRight" => step(1),
        _ => if let Some(el) = root.get_untracked() { dom::trap_tab(&e, &el) }
    });
    on_cleanup(move || keys.remove());

    let facts = move || current.get().map(|f| {
        let mut parts = vec![f.kind().label().to_string(), format_size(f.size)];
        if let (Some(w), Some(h)) = (f.width, f.height) {
            parts.push(format!("{w} × {h}"));
        }
        parts.extend(f.taken.map(|t| format!("Taken {t}")));
        if count > 1 {
            parts.push(format!("{} of {count}", index.get() + 1));
        }
        parts.join(" · ")
    });
    view! {
        <div class="viewer" role="dialog" aria-modal="true" aria-label="File viewer" node_ref=root>
            <header class="viewer-bar">
                <span class="viewer-name">{move || current.get().map(|f| f.original_name)}</span>
                <span class="viewer-facts">{facts}</span>
                <span class="spacer"></span>
                <IconButton icon=IconName::Save label="Save a copy" on_click=move || if let Some(f) = current.get_untracked() {
                    app.run(api::save_file_copy(f.id), move |saved| if saved { app.say("Saved a copy") });
                } />
                <IconButton icon=IconName::External label="Open in another app" on_click=move || if let Some(f) = current.get_untracked() {
                    app.run(api::open_file_externally(f.id), |()| {});
                } />
                <IconButton icon=IconName::Close label="Close (Esc)" side="end" on_click=move || on_close.run(()) />
            </header>
            <div class="viewer-body" on:click=move |e| if e.target() == e.current_target() { on_close.run(()) }>
                {move || current.get().map(|f| view! { <FileView file=f /> })}
            </div>
            {(count > 1).then(|| view! {
                <button class="viewer-nav prev" aria-label="Previous" on:click=move |_| step(count - 1)><Icon name=IconName::ArrowLeft /></button>
                <button class="viewer-nav next" aria-label="Next" on:click=move |_| step(1)><Icon name=IconName::ArrowRight /></button>
            })}
        </div>
    }
}

#[component]
fn FileView(file: FileItem) -> impl IntoView {
    let src = api::file_url(&file.sha256);
    let name = file.original_name.clone();
    match file.kind() {
        FileKind::Image => {
            let actual = RwSignal::new(false);
            view! {
                <button
                    class="viewer-photo"
                    class:actual=move || actual.get()
                    aria-label=move || if actual.get() { "Fit to window" } else { "Show at full size" }
                    on:click=move |_| actual.update(|a| *a = !*a)
                >
                    <img src=src alt=name width=file.width.map(|w| w.to_string()) height=file.height.map(|h| h.to_string()) draggable="false" />
                </button>
            }.into_any()
        }
        FileKind::Pdf => view! { <iframe class="viewer-frame" src=src title=name width="100%" height="100%"></iframe> }.into_any(),
        FileKind::Text => {
            let text = load(move || api::read_text_file(file.sha256.clone()));
            view! {
                <div class="viewer-text">
                    {show(text, |t| view! {
                        <pre>{t.text}</pre>
                        {t.cut.then(|| view! { <p class="muted">"Only the start of this file is shown. Open it in another app to see all of it."</p> })}
                    })}
                </div>
            }.into_any()
        }
        FileKind::Audio | FileKind::Video => view! { <Player file=file /> }.into_any(),
        FileKind::Other => view! { <OpenElsewhere id=file.id icon=IconName::File text="This kind of file can't be shown here." /> }.into_any(),
    }
}

/// Plays audio and video. Formats this window can't play offer to open in another app instead.
#[component]
fn Player(file: FileItem) -> impl IntoView {
    let unplayable = RwSignal::new(false);
    let video = file.kind() == FileKind::Video;
    let (id, name, src) = (file.id, StoredValue::new(file.original_name.clone()), StoredValue::new(api::file_url(&file.sha256)));
    move || {
        let label = format!("Play {}", name.get_value());
        match (unplayable.get(), video) {
            (true, true) => view! {
                <OpenElsewhere id=id icon=IconName::Video text="This video format can't play here. You can still convert its sound to MP3." />
            }.into_any(),
            (true, false) => view! { <OpenElsewhere id=id icon=IconName::Audio text="This audio format can't play here." /> }.into_any(),
            (false, true) => view! {
                <video class="viewer-video" controls autoplay preload="metadata" width="960" height="540" src=src.get_value() aria-label=label on:error=move |_| unplayable.set(true)></video>
            }.into_any(),
            (false, false) => view! {
                <div class="viewer-audio">
                    <Icon name=IconName::Audio />
                    <p>{name.get_value()}</p>
                    <audio controls autoplay preload="metadata" src=src.get_value() aria-label=label on:error=move |_| unplayable.set(true)></audio>
                </div>
            }.into_any(),
        }
    }
}

#[component]
fn OpenElsewhere(id: i64, icon: IconName, text: &'static str) -> impl IntoView {
    let app = use_app();
    view! {
        <Empty icon=icon text=text>
            <button class="btn primary" on:click=move |_| app.run(api::open_file_externally(id), |()| {})>
                <Icon name=IconName::External small=true />"Open in another app"
            </button>
        </Empty>
    }
}

/// A photo's thumbnail, or an icon with the file's extension.
#[component]
pub fn FileThumb(file: FileItem) -> impl IntoView {
    if file.has_thumb {
        return view! { <img src=api::thumb_url(&file.sha256) alt="" width="160" height="120" loading="lazy" draggable="false" /> }.into_any();
    }
    let icon = match file.kind() {
        FileKind::Image => IconName::Image,
        FileKind::Text => IconName::Text,
        FileKind::Audio => IconName::Audio,
        FileKind::Video => IconName::Video,
        _ => IconName::File,
    };
    view! { <span class="thumb-icon"><Icon name=icon /><span>{extension(&file)}</span></span> }.into_any()
}

fn extension(f: &FileItem) -> String {
    let ext = f.original_name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).filter(|e| !e.is_empty() && e.len() <= 5);
    ext.unwrap_or_else(|| f.kind().label().to_string())
}
