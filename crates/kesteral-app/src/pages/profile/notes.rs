//! Notes tab: list of notes and a Markdown editor with a live preview. Saves while you type.

use std::time::Duration;

use kesteral_core::markdown;
use kesteral_core::models::Note;
use kesteral_core::time;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use super::use_profile;
use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{now_ms, use_toasts, ConfirmDialog, Empty, Toasts};

const SAVE_DELAY: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveState {
    Saved,
    Pending,
    Saving,
}

/// Opens web links from a rendered note in the browser instead of inside the app window.
pub fn intercept_links(e: leptos::ev::MouseEvent, toasts: Toasts) {
    let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
    let Ok(Some(a)) = el.closest("a") else { return };
    e.prevent_default();
    let Some(href) = a.get_attribute("href") else { return };
    if href.starts_with('#') {
        return;
    }
    spawn_local(async move {
        if let Err(err) = api::open_link(&href).await {
            toasts.error(err);
        }
    });
}

#[component]
pub fn NotesTab() -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let selected = RwSignal::new(profile.notes.with_untracked(|n| n.first().map(|n| n.id)));
    let draft = RwSignal::new(profile.notes.with_untracked(|n| n.first().map(|n| n.body.clone()).unwrap_or_default()));
    let state = RwSignal::new(SaveState::Saved);
    let timer = StoredValue::new(None::<TimeoutHandle>);
    let deleting = RwSignal::new(false);

    let save_now = move || {
        if let Some(h) = timer.try_get_value().flatten() {
            h.clear();
            timer.set_value(None);
        }
        let (Some(id), Some(body)) = (selected.try_get_untracked().flatten(), draft.try_get_untracked()) else { return };
        if state.try_get_untracked() != Some(SaveState::Pending) {
            return;
        }
        state.set(SaveState::Saving);
        spawn_local(async move {
            match api::update_note(id, &body).await {
                Ok(n) => {
                    profile.notes.update(|list| {
                        if let Some(x) = list.iter_mut().find(|x| x.id == id) {
                            *x = n;
                        }
                        list.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
                    });
                    if state.try_get_untracked() == Some(SaveState::Saving) {
                        state.set(SaveState::Saved);
                    }
                }
                Err(e) => {
                    state.set(SaveState::Pending);
                    toasts.error(e);
                }
            }
        });
    };
    on_cleanup(save_now);

    let on_type = move |text: String| {
        draft.set(text);
        state.set(SaveState::Pending);
        if let Some(h) = timer.get_value() {
            h.clear();
        }
        timer.set_value(set_timeout_with_handle(save_now, SAVE_DELAY).ok());
    };

    let select = move |n: &Note| {
        save_now();
        selected.set(Some(n.id));
        draft.set(n.body.clone());
        state.set(SaveState::Saved);
    };

    let add = move |_| {
        save_now();
        spawn_local(async move {
            match api::create_note(profile.id, "").await {
                Ok(n) => {
                    selected.set(Some(n.id));
                    draft.set(String::new());
                    state.set(SaveState::Saved);
                    profile.notes.update(|l| l.insert(0, n));
                }
                Err(e) => toasts.error(e),
            }
        });
    };

    let confirm_delete = Callback::new(move |_| {
        deleting.set(false);
        let Some(id) = selected.get_untracked() else { return };
        if let Some(h) = timer.get_value() {
            h.clear();
        }
        state.set(SaveState::Saved);
        spawn_local(async move {
            match api::delete_note(id).await {
                Ok(()) => {
                    profile.notes.update(|l| l.retain(|n| n.id != id));
                    let next = profile.notes.with_untracked(|l| l.first().cloned());
                    selected.set(next.as_ref().map(|n| n.id));
                    draft.set(next.map(|n| n.body).unwrap_or_default());
                }
                Err(e) => toasts.error(e),
            }
        });
    });

    let preview = Memo::new(move |_| markdown::to_html(&draft.get()));
    let status = move || match state.get() {
        SaveState::Saved => "Saved",
        SaveState::Pending | SaveState::Saving => "Saving…",
    };

    view! {
        <Show
            when=move || profile.notes.with(|n| !n.is_empty())
            fallback=move || view! {
                <section class="panel">
                    <Empty icon=IconName::Note text="No notes yet. Write down what you know, in Markdown.">
                        <button class="btn primary" on:click=add>
                            <Icon name=IconName::Plus small=true />
                            "Add note"
                        </button>
                    </Empty>
                </section>
            }
        >
            <div class="notes">
                <section class="panel notes-list">
                    <header class="panel-head">
                        <h2 class="panel-title">"Notes"</h2>
                        <button class="btn icon-only" aria-label="Add note" data-tip="Add note" on:click=add>
                            <Icon name=IconName::Plus small=true />
                        </button>
                    </header>
                    <ul class="list">
                        {move || {
                            let now = now_ms();
                            profile.notes.get().into_iter().map(|n| {
                                let id = n.id;
                                let title = Memo::new(move |_| {
                                    let body = if selected.get() == Some(id) {
                                        draft.get()
                                    } else {
                                        profile.notes.with(|l| l.iter().find(|x| x.id == id).map(|x| x.body.clone()).unwrap_or_default())
                                    };
                                    let t = markdown::first_line(&body);
                                    if t.is_empty() { "Untitled note".to_string() } else { t }
                                });
                                let when = time::relative(now, n.updated_at);
                                view! {
                                    <li>
                                        <button
                                            class="row note-item"
                                            aria-current=move || (selected.get() == Some(id)).then_some("true")
                                            on:click=move |_| select(&n)
                                        >
                                            <span class="row-main">
                                                <div class="row-title">{title}</div>
                                                <div class="row-sub">{when}</div>
                                            </span>
                                        </button>
                                    </li>
                                }
                            }).collect_view()
                        }}
                    </ul>
                </section>
                <section class="panel note-editor">
                    <header class="panel-head">
                        <span class="panel-meta">{status}</span>
                        <button
                            class="btn icon-only"
                            aria-label="Delete note"
                            data-tip="Delete note"
                            data-tip-side="end"
                            on:click=move |_| deleting.set(true)
                        >
                            <Icon name=IconName::Trash small=true />
                        </button>
                    </header>
                    <div class="split">
                        <textarea
                            class="note-input"
                            aria-label="Note"
                            spellcheck="true"
                            placeholder="Write in Markdown: # heading, **bold**, - list, [link](https://...)"
                            prop:value=move || draft.get()
                            on:input=move |e| on_type(event_target_value(&e))
                            on:blur=move |_| save_now()
                            on:keydown=move |e| {
                                if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("s") {
                                    e.prevent_default();
                                    save_now();
                                }
                            }
                        ></textarea>
                        <div class="markdown" on:click=move |e| intercept_links(e, toasts) inner_html=move || preview.get()></div>
                    </div>
                </section>
            </div>
        </Show>
        <Show when=move || deleting.get()>
            <ConfirmDialog
                title="Delete this note?".to_string()
                text="The note will be gone for good.".to_string()
                confirm="Delete note"
                on_confirm=confirm_delete
                on_cancel=move || deleting.set(false)
            />
        </Show>
    }
}
