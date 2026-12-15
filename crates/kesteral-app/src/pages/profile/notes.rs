//! Notes tab: list of notes and a Markdown editor with a live preview. Saves while you type.
//! Typing `@` offers people to link; picking one can also add them as a connection.

use std::time::Duration;

use kesteral_core::markdown;
use kesteral_core::models::{Note, PersonSummary};
use kesteral_core::time;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::JsCast;

use super::use_profile;
use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{now_ms, use_toasts, ConfirmDialog, Empty, Toasts};

const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How many people the `@` list shows.
const MENTION_ROWS: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveState {
    Saved,
    Pending,
    Saving,
}

/// Opens web links from a rendered note in the browser instead of inside the app window,
/// and links to people as their profile.
pub fn intercept_links(e: leptos::ev::MouseEvent, toasts: Toasts, open_person: impl Fn(i64)) {
    let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
    let Ok(Some(a)) = el.closest("a") else { return };
    e.prevent_default();
    let Some(href) = a.get_attribute("href") else { return };
    if let Some(id) = markdown::person_link_id(&href) {
        open_person(id);
        return;
    }
    if href.starts_with('#') {
        return;
    }
    spawn_local(async move {
        if let Err(err) = api::open_link(&href).await {
            toasts.error(err);
        }
    });
}

/// A textarea's caret as a byte index into `text` (the browser counts UTF-16 units).
fn caret_byte(text: &str, el: &web_sys::HtmlTextAreaElement) -> usize {
    let units = el.selection_start().ok().flatten().unwrap_or(0) as usize;
    let mut seen = 0;
    for (i, c) in text.char_indices() {
        if seen >= units {
            return i;
        }
        seen += c.len_utf16();
    }
    text.len()
}

fn utf16_len(text: &str) -> u32 {
    text.encode_utf16().count() as u32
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
    let navigate = use_navigate();
    let open_person = Callback::new(move |id: i64| navigate(&format!("/people/{id}"), Default::default()));

    // `@` mentions: everyone else, what is being typed, and the highlighted row.
    let people = RwSignal::new(Vec::<PersonSummary>::new());
    spawn_local(async move {
        if let Ok(list) = api::list_people().await {
            people.set(list.into_iter().filter(|p| p.id != profile.id).collect());
        }
    });
    let mention = RwSignal::new(None::<(usize, String)>);
    let active = RwSignal::new(0usize);
    let input = NodeRef::<leptos::html::Textarea>::new();
    // A person just linked who isn't a connection yet.
    let offer = RwSignal::new(None::<(i64, String)>);
    let matches = Memo::new(move |_| {
        let Some((_, q)) = mention.get() else { return Vec::new() };
        people.with(|all| {
            let mut found = kesteral_core::fuzzy::rank(&q, all.clone(), |p| {
                std::iter::once(p.name.as_str()).chain(p.aka.as_deref()).collect()
            });
            found.truncate(MENTION_ROWS);
            found
        })
    });
    let find_mention = move || {
        let Some(el) = input.get_untracked() else { return };
        let text = el.value();
        mention.set(markdown::mention_query(&text, caret_byte(&text, &el)));
        active.set(0);
    };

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

    let link_person = move |p: PersonSummary| {
        let (Some(el), Some((at, query))) = (input.get_untracked(), mention.get_untracked()) else { return };
        mention.set(None);
        let text = el.value();
        let end = (at + 1 + query.len()).min(text.len());
        let link = markdown::mention(&p.name, p.id);
        let new_text = format!("{}{link} {}", &text[..at], &text[end..]);
        let caret = utf16_len(&text[..at]) + utf16_len(&link) + 1;
        el.set_value(&new_text);
        let _ = el.set_selection_range(caret, caret);
        on_type(new_text);
        let (me, other, name) = (profile.id, p.id, p.name);
        spawn_local(async move {
            if let Ok(false) = api::are_connected(me, other).await {
                offer.set(Some((other, name)));
            }
        });
    };

    let connect = move |_| {
        let Some((other, name)) = offer.get_untracked() else { return };
        offer.set(None);
        spawn_local(async move {
            match api::connect_from_note(profile.id, other).await {
                Ok(_) => toasts.show(format!("Added {name} as a connection")),
                Err(e) => toasts.error(e),
            }
        });
    };

    let select = move |n: &Note| {
        save_now();
        mention.set(None);
        offer.set(None);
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
                        <div class="note-edit">
                            <textarea
                                node_ref=input
                                class="note-input"
                                aria-label="Note"
                                aria-autocomplete="list"
                                aria-controls="mention-list"
                                aria-expanded=move || (!matches.with(Vec::is_empty)).to_string()
                                spellcheck="true"
                                placeholder="Write in Markdown: # heading, **bold**, - list. Type @ to link a person."
                                prop:value=move || draft.get()
                                on:input=move |e| {
                                    on_type(event_target_value(&e));
                                    find_mention();
                                }
                                on:click=move |_| find_mention()
                                on:blur=move |_| {
                                    mention.set(None);
                                    save_now();
                                }
                                on:keydown=move |e| {
                                    if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("s") {
                                        e.prevent_default();
                                        save_now();
                                        return;
                                    }
                                    let n = matches.with_untracked(Vec::len);
                                    if n == 0 {
                                        return;
                                    }
                                    match e.key().as_str() {
                                        "ArrowDown" => {
                                            e.prevent_default();
                                            active.update(|a| *a = (*a + 1) % n);
                                        }
                                        "ArrowUp" => {
                                            e.prevent_default();
                                            active.update(|a| *a = (*a + n - 1) % n);
                                        }
                                        "Enter" | "Tab" => {
                                            e.prevent_default();
                                            if let Some(p) = matches.with_untracked(|m| m.get(active.get_untracked()).cloned()) {
                                                link_person(p);
                                            }
                                        }
                                        "Escape" => {
                                            e.prevent_default();
                                            e.stop_propagation();
                                            mention.set(None);
                                        }
                                        _ => {}
                                    }
                                }
                                on:keyup=move |e| {
                                    if matches!(e.key().as_str(), "ArrowLeft" | "ArrowRight" | "Home" | "End") {
                                        find_mention();
                                    }
                                }
                            ></textarea>
                            <Show when=move || mention.with(Option::is_some)>
                                <ul class="picker-list mention-list" id="mention-list" role="listbox" aria-label="People">
                                    {move || {
                                        let list = matches.get();
                                        if list.is_empty() {
                                            return view! { <li class="picker-empty">"No one by that name"</li> }.into_any();
                                        }
                                        list.into_iter().enumerate().map(|(i, p)| {
                                            let hint = p.aka.clone();
                                            let name = p.name.clone();
                                            view! {
                                                <li
                                                    class="picker-item"
                                                    role="option"
                                                    aria-selected=move || (active.get() == i).to_string()
                                                    on:mousedown=move |e| {
                                                        e.prevent_default();
                                                        link_person(p.clone());
                                                    }
                                                    on:mouseenter=move |_| active.set(i)
                                                >
                                                    <span>{name}</span>
                                                    {hint.map(|h| view! { <span class="picker-hint">{h}</span> })}
                                                </li>
                                            }
                                        }).collect_view().into_any()
                                    }}
                                </ul>
                            </Show>
                        </div>
                        <div
                            class="markdown"
                            on:click=move |e| intercept_links(e, toasts, move |id| open_person.run(id))
                            inner_html=move || preview.get()
                        ></div>
                    </div>
                    {move || offer.get().map(|(_, name)| view! {
                        <div class="note-offer">
                            <span>{format!("Add {name} as a connection?")}</span>
                            <button class="btn small primary" on:click=connect>"Add connection"</button>
                            <button class="btn small" on:click=move |_| offer.set(None)>"Not now"</button>
                        </div>
                    })}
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
