//! Files page: every stored file across all people.

use kesteral_core::models::{format_size, FileItem, FileKind, FileRow};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{Empty, ErrorNote, Loading};
use crate::viewer::{FileThumb, Viewer};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Photos,
    Audio,
    Video,
    Documents,
}

impl Filter {
    fn keeps(self, f: &FileItem) -> bool {
        match self {
            Filter::All => true,
            Filter::Photos => f.kind() == FileKind::Image,
            Filter::Audio => f.kind() == FileKind::Audio,
            Filter::Video => f.kind() == FileKind::Video,
            Filter::Documents => !matches!(f.kind(), FileKind::Image | FileKind::Audio | FileKind::Video),
        }
    }
}

fn matches(row: &FileRow, needle: &str) -> bool {
    needle.is_empty()
        || row.file.original_name.to_lowercase().contains(needle)
        || row.people.iter().any(|p| p.name.to_lowercase().contains(needle))
}

#[component]
pub fn Files() -> impl IntoView {
    let data = RwSignal::new(None::<Result<Vec<FileRow>, String>>);
    spawn_local(async move { data.set(Some(api::list_files().await)) });

    let text = RwSignal::new(String::new());
    let filter = RwSignal::new(Filter::All);
    let viewing = RwSignal::new(None::<usize>);

    let all = move || data.with(|d| d.as_ref().and_then(|r| r.as_ref().ok()).cloned()).unwrap_or_default();
    let shown = Memo::new(move |_| {
        let needle = text.get().trim().to_lowercase();
        let f = filter.get();
        all().into_iter().filter(|r| f.keeps(&r.file) && matches(r, &needle)).collect::<Vec<_>>()
    });

    view! {
        <div class="page-head">
            <h1 class="page-title">"Files"</h1>
        </div>
        {move || data.with(|d| match d {
            Some(Err(e)) => Some(view! { <ErrorNote text=e.clone() /> }),
            _ => None,
        })}
        <div class="toolbar">
            <label class="field-inline grow">
                <Icon name=IconName::Search small=true />
                <input
                    class="bare"
                    type="text"
                    placeholder="Filter by file name or person"
                    aria-label="Filter files"
                    prop:value=move || text.get()
                    on:input=move |e| text.set(event_target_value(&e))
                />
            </label>
            <div class="seg" role="radiogroup" aria-label="Show">
                {[(Filter::All, "All"), (Filter::Photos, "Photos"), (Filter::Audio, "Audio"), (Filter::Video, "Videos"), (Filter::Documents, "Documents")]
                    .into_iter()
                    .map(|(f, label)| view! {
                        <button
                            type="button"
                            role="radio"
                            class="seg-item"
                            aria-checked=move || (filter.get() == f).to_string()
                            on:click=move |_| filter.set(f)
                        >
                            {label}
                        </button>
                    })
                    .collect_view()}
            </div>
        </div>
        <section class="panel">
            {move || {
                if data.with(Option::is_none) {
                    return view! { <Loading rows=4 /> }.into_any();
                }
                let rows = shown.get();
                if rows.is_empty() {
                    let msg = if all().is_empty() {
                        "No files yet. Open someone's profile and drop photos or documents onto the window."
                    } else {
                        "No files match. Try another name."
                    };
                    return view! { <Empty icon=IconName::File text=msg /> }.into_any();
                }
                view! {
                    <div class="file-grid wide">
                        {rows.into_iter().enumerate().map(|(i, row)| {
                            let name = row.file.original_name.clone();
                            let meta = format_size(row.file.size);
                            view! {
                                <div class="tile static">
                                    <button class="tile-thumb" aria-label=format!("Open {name}") on:click=move |_| viewing.set(Some(i))>
                                        <FileThumb file=row.file.clone() />
                                    </button>
                                    <span class="tile-name" title=name.clone()>{name.clone()}</span>
                                    <span class="tile-meta">{meta}</span>
                                    <span class="tile-people">
                                        {row.people.into_iter().map(|p| view! {
                                            <a class="tag link" href=format!("/people/{}", p.id)>{p.name}</a>
                                        }).collect_view()}
                                    </span>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            }}
        </section>
        {move || viewing.get().map(|start| view! {
            <Viewer
                items=shown.get_untracked().into_iter().map(|r| r.file).collect()
                start=start
                on_close=move || viewing.set(None)
            />
        })}
    }
}
