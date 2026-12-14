//! Files tab: grid of the person's files, an info panel for the selected one, and the viewer.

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

/// Photos (Pictures tab) or everything else (Files tab).
#[component]
pub fn FilesTab(photos: bool) -> impl IntoView {
    let profile = use_profile();
    let shown = Memo::new(move |_| {
        profile.files.with(|f| f.iter().filter(|x| (x.kind() == FileKind::Image) == photos).cloned().collect::<Vec<_>>())
    });
    let profile = use_profile();
    let toasts = use_toasts();
    let selected = RwSignal::new(None::<i64>);
    let viewing = RwSignal::new(None::<usize>);
    let uploading = RwSignal::new(false);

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
                match api::upload_file(profile.id, f).await {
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
    let (title, add_label, empty_text, accept) = if photos {
        ("Pictures", "Add pictures", "Drop photos anywhere on this window, or choose Add pictures.", "image/*")
    } else {
        ("Files", "Add files", "Drop documents or audio anywhere on this window, or choose Add files.", "")
    };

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
                                <Icon name=if photos { IconName::Image } else { IconName::Upload } />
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
                <InfoPanel file_id=id on_open=move || open(id) on_close=move || selected.set(None) />
            })}
        </div>
        {move || viewing.get().map(|start| view! {
            <Viewer items=shown.get_untracked() start=start on_close=move || viewing.set(None) />
        })}
    }
}

#[component]
fn InfoPanel(file_id: i64, #[prop(into)] on_open: Callback<()>, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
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
