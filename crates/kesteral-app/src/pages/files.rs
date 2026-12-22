//! Files: everything stored, across all people.

use kesteral_core::fuzzy;
use kesteral_core::models::{format_size, FileKind, FileRow};
use leptos::prelude::*;

use super::PageHead;
use crate::api;
use crate::app::{load, show};
use crate::icons::IconName;
use crate::ui::{Choice, Empty, FilterBox, VirtualList};
use crate::viewer::{FileThumb, Viewer};

const KINDS: [(Option<FileKind>, &str); 7] = [
    (None, "All"),
    (Some(FileKind::Image), "Photos"),
    (Some(FileKind::Pdf), "PDF"),
    (Some(FileKind::Text), "Text"),
    (Some(FileKind::Audio), "Audio"),
    (Some(FileKind::Video), "Video"),
    (Some(FileKind::Other), "Other"),
];

fn pick(all: &[FileRow], q: &str, kind: Option<FileKind>) -> Vec<FileRow> {
    let list: Vec<FileRow> = all.iter().filter(|r| kind.is_none_or(|k| r.file.kind() == k)).cloned().collect();
    if q.trim().is_empty() {
        return list;
    }
    fuzzy::rank(q, list, |r| std::iter::once(r.file.original_name.as_str()).chain(r.people.iter().map(|p| p.name.as_str())).collect())
}

#[component]
pub fn Files() -> impl IntoView {
    let data = load(api::list_files);
    let filter = RwSignal::new(String::new());
    let kind = RwSignal::new(None::<FileKind>);
    let viewing = RwSignal::new(None::<usize>);
    let all = Memo::new(move |_| data.get().and_then(Result::ok).unwrap_or_default());
    let shown = Memo::new(move |_| all.with(|a| pick(a, &filter.read(), kind.get())));
    let open = move |id: i64| viewing.set(shown.with_untracked(|s| s.iter().position(|r| r.file.id == id)));
    let total = move || all.with(|a| format_size(a.iter().map(|r| r.file.size).sum()));
    view! {
        <PageHead title="Files">
            <span class="muted">{total}</span>
            <FilterBox value=filter hint="Filter by file or person" />
        </PageHead>
        <div class="toolbar">
            <Choice label="Kind of file" options={KINDS.iter().map(|k| (k.0, k.1.to_string())).collect::<Vec<_>>()} value=kind on_pick=move |k| kind.set(k) />
        </div>
        {show(data, move |list: Vec<FileRow>| {
            if list.is_empty() {
                return view! {
                    <section class="panel"><Empty icon=IconName::Folder text="No files yet. Open someone's profile and drop files on it." /></section>
                }.into_any();
            }
            view! {
                <Show when=move || !shown.with(Vec::is_empty) fallback=|| view! {
                    <section class="panel"><Empty icon=IconName::Search text="Nothing matches. Try another name or kind." /></section>
                }>
                    <VirtualList items=shown height=196.0 min_width=168.0 render=move |r: FileRow| {
                        let id = r.file.id;
                        let name = r.file.original_name.clone();
                        let more = r.people.len().saturating_sub(1);
                        view! {
                            <div class="tile">
                                <button class="tile-open" title=name.clone() aria-label=format!("Open {name}") on:click=move |_| open(id)>
                                    <span class="tile-thumb"><FileThumb file=r.file /></span>
                                    <span class="tile-name">{name.clone()}</span>
                                </button>
                                {match r.people.into_iter().next() {
                                    Some(p) => view! {
                                        <a class="tile-sub" href=format!("/people/{}?tab=files&at={id}", p.id)>
                                            {if more > 0 { format!("{} and {more} more", p.name) } else { p.name }}
                                        </a>
                                    }.into_any(),
                                    None => view! { <span class="tile-sub">"Not on a profile"</span> }.into_any(),
                                }}
                            </div>
                        }
                    } />
                </Show>
            }.into_any()
        })}
        {move || viewing.get().map(|i| {
            let files = shown.with_untracked(|s| s.iter().map(|r| r.file.clone()).collect());
            view! { <Viewer items=files start=i on_close=move || viewing.set(None) /> }
        })}
    }
}
