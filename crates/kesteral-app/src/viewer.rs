//! Full-window viewer: photos (lightbox), PDFs and text files, with arrow keys to step through.

use kesteral_core::models::{format_size, FileItem, FileKind};
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{use_toasts, Empty};

#[component]
pub fn Viewer(items: Vec<FileItem>, start: usize, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let toasts = use_toasts();
    let count = items.len();
    let items = StoredValue::new(items);
    let index = RwSignal::new(start.min(count.saturating_sub(1)));
    let current = Memo::new(move |_| items.with_value(|i| i.get(index.get()).cloned()));
    let step = move |delta: isize| {
        if count > 1 {
            index.update(|i| *i = (*i as isize + delta).rem_euclid(count as isize) as usize);
        }
    };

    let keys = window_event_listener(ev::keydown, move |e| match e.key().as_str() {
        "Escape" => {
            e.prevent_default();
            on_close.run(());
        }
        "ArrowLeft" => step(-1),
        "ArrowRight" => step(1),
        _ => {}
    });
    on_cleanup(move || keys.remove());

    view! {
        <div class="viewer" role="dialog" aria-modal="true" aria-label="File viewer">
            <header class="viewer-bar">
                <span class="viewer-name">{move || current.get().map(|f| f.original_name)}</span>
                <span class="viewer-meta">
                    {move || current.get().map(|f| {
                        let mut parts = vec![f.kind().label().to_string(), format_size(f.size)];
                        if let (Some(w), Some(h)) = (f.width, f.height) {
                            parts.push(format!("{w} × {h}"));
                        }
                        if count > 1 {
                            parts.push(format!("{} of {count}", index.get() + 1));
                        }
                        parts.join(" · ")
                    })}
                </span>
                <span class="spacer"></span>
                <button
                    class="btn icon-only"
                    aria-label="Open in another app"
                    data-tip="Open in another app"
                    on:click=move |_| if let Some(f) = current.get_untracked() {
                        let id = f.id;
                        spawn_local(async move { if let Err(e) = api::open_file_externally(id).await { toasts.error(e) } });
                    }
                >
                    <Icon name=IconName::External />
                </button>
                <button class="btn icon-only" aria-label="Close" data-tip="Close (Esc)" data-tip-side="end" on:click=move |_| on_close.run(())>
                    <Icon name=IconName::Close />
                </button>
            </header>
            <div class="viewer-body" on:click=move |e| if e.target() == e.current_target() { on_close.run(()) }>
                {move || current.get().map(|f| view! { <FileView file=f /> })}
                <Show when=move || { count > 1 }>
                    <button class="viewer-nav prev" aria-label="Previous" data-tip="Previous (←)" on:click=move |_| step(-1)>
                        <Icon name=IconName::ArrowLeft />
                    </button>
                    <button class="viewer-nav next" aria-label="Next" data-tip="Next (→)" data-tip-side="end" on:click=move |_| step(1)>
                        <Icon name=IconName::ArrowRight />
                    </button>
                </Show>
            </div>
        </div>
    }
}

#[component]
fn FileView(file: FileItem) -> impl IntoView {
    let toasts = use_toasts();
    match file.kind() {
        FileKind::Image => view! {
            <img class="viewer-image" src=api::file_url(&file.sha256) alt=file.original_name.clone() draggable="false" />
        }
        .into_any(),
        FileKind::Pdf => view! {
            <iframe class="viewer-frame" src=api::file_url(&file.sha256) title=file.original_name.clone()></iframe>
        }
        .into_any(),
        FileKind::Text => {
            let text = RwSignal::new(None::<Result<api::TextPreview, String>>);
            let sha = file.sha256.clone();
            spawn_local(async move { text.set(Some(api::read_text_file(&sha).await)) });
            view! {
                <div class="viewer-text">
                    {move || match text.get() {
                        None => view! { <p class="muted">"Loading…"</p> }.into_any(),
                        Some(Err(e)) => view! { <p class="muted">{e}</p> }.into_any(),
                        Some(Ok(t)) => view! {
                            <pre class="selectable">{t.text}</pre>
                            {t.cut.then(|| view! { <p class="muted small">"Only the start of this file is shown. Open it in another app to see all of it."</p> })}
                        }.into_any(),
                    }}
                </div>
            }
            .into_any()
        }
        FileKind::Audio => view! { <AudioView file=file /> }.into_any(),
        FileKind::Video => view! { <VideoView file=file /> }.into_any(),
        FileKind::Other => {
            let id = file.id;
            view! {
                <div class="viewer-other">
                    <Empty icon=IconName::File text="This kind of file can't be shown here.">
                        <button class="btn primary" on:click=move |_| {
                            spawn_local(async move { if let Err(e) = api::open_file_externally(id).await { toasts.error(e) } });
                        }>
                            <Icon name=IconName::External small=true />
                            "Open in another app"
                        </button>
                    </Empty>
                </div>
            }
            .into_any()
        }
    }
}

/// Player for audio. Formats the window can't play (WMA, AIFF, AMR, MIDI)
/// offer to open in another app instead.
#[component]
fn AudioView(file: FileItem) -> impl IntoView {
    let toasts = use_toasts();
    let unplayable = RwSignal::new(false);
    let id = file.id;
    let open_elsewhere = move |_| {
        spawn_local(async move {
            if let Err(e) = api::open_file_externally(id).await {
                toasts.error(e)
            }
        })
    };
    view! {
        <div class="viewer-audio">
            <span class="viewer-audio-icon"><Icon name=IconName::Audio /></span>
            <p class="viewer-audio-name selectable">{file.original_name.clone()}</p>
            <Show
                when=move || !unplayable.get()
                fallback=move || view! {
                    <p class="muted">"This audio format can't play here."</p>
                    <button class="btn primary" on:click=open_elsewhere>
                        <Icon name=IconName::External small=true />
                        "Open in another app"
                    </button>
                }
            >
                <audio
                    class="viewer-audio-player"
                    controls
                    autoplay
                    preload="metadata"
                    src=api::file_url(&file.sha256)
                    aria-label=format!("Play {}", file.original_name)
                    on:error=move |_| unplayable.set(true)
                ></audio>
            </Show>
        </div>
    }
}

/// Player for videos. Ones the window can't play (some phone formats, WMV,
/// AVI) offer to open in another app instead.
#[component]
fn VideoView(file: FileItem) -> impl IntoView {
    let toasts = use_toasts();
    let unplayable = RwSignal::new(false);
    let id = file.id;
    let open_elsewhere = move |_| {
        spawn_local(async move {
            if let Err(e) = api::open_file_externally(id).await {
                toasts.error(e)
            }
        })
    };
    view! {
        <Show
            when=move || !unplayable.get()
            fallback=move || view! {
                <div class="viewer-audio">
                    <span class="viewer-audio-icon"><Icon name=IconName::Video /></span>
                    <p class="muted">"This video format can't play here. Its sound can still be converted to MP3."</p>
                    <button class="btn primary" on:click=open_elsewhere>
                        <Icon name=IconName::External small=true />
                        "Open in another app"
                    </button>
                </div>
            }
        >
            <video
                class="viewer-video"
                controls
                autoplay
                preload="metadata"
                src=api::file_url(&file.sha256)
                aria-label=format!("Play {}", file.original_name)
                on:error=move |_| unplayable.set(true)
            ></video>
        </Show>
    }
}

/// Square preview: the photo's thumbnail, or an icon with the file extension.
#[component]
pub fn FileThumb(file: FileItem) -> impl IntoView {
    if file.has_thumb {
        view! { <img class="thumb-img" src=api::thumb_url(&file.sha256) alt="" loading="lazy" draggable="false" /> }.into_any()
    } else {
        let ext = file
            .original_name
            .rsplit_once('.')
            .map(|(_, e)| e.to_uppercase())
            .filter(|e| e.len() <= 5)
            .unwrap_or_else(|| file.kind().label().to_uppercase());
        let icon = match file.kind() {
            FileKind::Image => IconName::Image,
            FileKind::Text => IconName::Note,
            FileKind::Audio => IconName::Audio,
            FileKind::Video => IconName::Video,
            _ => IconName::File,
        };
        view! {
            <span class="thumb-icon">
                <Icon name=icon />
                <span>{ext}</span>
            </span>
        }
        .into_any()
    }
}
