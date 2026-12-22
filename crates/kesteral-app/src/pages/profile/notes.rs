//! Notes tab: Markdown notes with a live preview. Saves while you type.
//! Typing `@` offers people to link; picking one can also add them as a connection.

use std::time::Duration;

use kesteral_core::models::{Note, PersonSummary};
use kesteral_core::{fuzzy, markdown, time};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::JsCast;

use super::{target, use_open};
use crate::app::{load, use_app, App};
use crate::icons::{Icon, IconName};
use crate::ui::{Empty, IconButton, PickItem, PickList};
use crate::{api, dom};

const SAVE_DELAY: Duration = Duration::from_millis(500);
/// How many people the `@` list shows.
const MENTIONS: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Saving {
    Done,
    Waiting,
    Busy,
}

/// Opens web links from a note in the browser instead of the app window, and links to people as their profile.
fn follow(e: leptos::ev::MouseEvent, app: App, open_person: impl Fn(i64)) {
    let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
    let Ok(Some(a)) = el.closest("a") else { return };
    e.prevent_default();
    let Some(href) = a.get_attribute("href") else { return };
    match markdown::person_link_id(&href) {
        Some(id) => open_person(id),
        None if href.starts_with('#') => {}
        None => app.open_link(href),
    }
}

/// A caret position as a byte index into `text`. The browser counts UTF-16 units.
fn caret_byte(text: &str, units: usize) -> usize {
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

fn title(body: &str) -> String {
    let t = markdown::first_line(body);
    if t.is_empty() { "Untitled note".into() } else { t }
}

#[component]
pub fn Notes() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let first = open.notes.with_untracked(|l| {
        let wanted = target();
        l.iter().find(|n| Some(n.id) == wanted).or(l.first()).cloned()
    });
    let selected = RwSignal::new(first.as_ref().map(|n| n.id));
    let draft = RwSignal::new(first.map(|n| n.body).unwrap_or_default());
    let state = RwSignal::new(Saving::Done);
    let timer = StoredValue::new(None::<TimeoutHandle>);

    let save_now = move || {
        if let Some(t) = timer.try_update_value(Option::take).flatten() {
            t.clear();
        }
        let (Some(Some(id)), Some(body), Some(Saving::Waiting)) = (selected.try_get_untracked(), draft.try_get_untracked(), state.try_get_untracked()) else { return };
        state.set(Saving::Busy);
        spawn_local(async move {
            match api::update_note(id, body).await {
                Ok(n) => {
                    open.notes.try_update(|l| {
                        if let Some(x) = l.iter_mut().find(|x| x.id == id) {
                            *x = n;
                        }
                        l.sort_by_key(|n| std::cmp::Reverse(n.updated_at));
                    });
                    if state.try_get_untracked() == Some(Saving::Busy) {
                        state.set(Saving::Done);
                    }
                }
                Err(e) => {
                    // Kept as unsaved, so leaving the box or typing tries again.
                    state.try_set(Saving::Waiting);
                    app.error(e);
                }
            }
        });
    };
    on_cleanup(save_now);
    let on_type = Callback::new(move |text: String| {
        draft.set(text);
        state.set(Saving::Waiting);
        if let Some(t) = timer.try_update_value(Option::take).flatten() {
            t.clear();
        }
        timer.set_value(set_timeout_with_handle(save_now, SAVE_DELAY).ok());
    });
    let select = move |n: Option<Note>| {
        save_now();
        state.set(Saving::Done);
        selected.set(n.as_ref().map(|n| n.id));
        draft.set(n.map(|n| n.body).unwrap_or_default());
    };
    let add = move || {
        save_now();
        app.run(api::create_note(open.id, String::new()), move |n| {
            open.notes.update(|l| l.insert(0, n.clone()));
            select(Some(n));
        });
    };
    let delete = move || {
        save_now();
        let Some(id) = selected.get_untracked() else { return };
        app.run(api::delete_note(id), move |trash| {
            open.notes.update(|l| l.retain(|n| n.id != id));
            state.set(Saving::Done);
            select(open.notes.with_untracked(|l| l.first().cloned()));
            // An empty note leaves nothing to bring back.
            if let Some(t) = trash {
                app.deleted("Deleted the note", vec![t]);
            }
        });
    };
    // After an undo, or when the open note is gone, show one that exists.
    Effect::new(move |_| {
        let missing = open.notes.with(|l| !l.is_empty() && !l.iter().any(|n| Some(n.id) == selected.get_untracked()));
        if missing {
            state.set(Saving::Done);
            select(open.notes.with_untracked(|l| l.first().cloned()));
        }
    });

    view! {
        <Show
            when=move || !open.notes.with(Vec::is_empty)
            fallback=move || view! {
                <section class="panel">
                    <Empty icon=IconName::Note text="No notes yet. Write down what you know. Type @ to link people.">
                        <button class="btn primary" on:click=move |_| add()><Icon name=IconName::Plus small=true />"Add note"</button>
                    </Empty>
                </section>
            }
        >
            <div class="notes">
                <section class="panel notes-list">
                    <header class="panel-head"><h2>"Notes"</h2><IconButton icon=IconName::Plus label="Add note" side="end" on_click=add /></header>
                    <ul class="list">
                        {move || {
                            let now = dom::now_ms();
                            open.notes.get().into_iter().map(|n| {
                                let id = n.id;
                                let (saved, when) = (title(&n.body), time::relative(now, n.updated_at));
                                view! {
                                    <li>
                                        <button class="row note-item" aria-current=move || (selected.get() == Some(id)).then_some("true") on:click=move |_| select(Some(n.clone()))>
                                            <span class="row-main">
                                                <span class="row-title">{move || if selected.get() == Some(id) { title(&draft.read()) } else { saved.clone() }}</span>
                                                <span class="row-sub">{when}</span>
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
                        <span class="muted" role="status">{move || if state.get() == Saving::Done { "Saved" } else { "Saving…" }}</span>
                        <IconButton icon=IconName::Trash label="Delete note" side="end" on_click=delete />
                    </header>
                    <Editor draft=draft on_type=on_type on_save=save_now />
                </section>
            </div>
        </Show>
    }
}

/// The text on the left, how it looks on the right.
#[component]
fn Editor(draft: RwSignal<String>, on_type: Callback<String>, #[prop(into)] on_save: Callback<()>) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let navigate = use_navigate();
    let people = load(api::list_people);
    let input = NodeRef::<leptos::html::Textarea>::new();
    let active = RwSignal::new(0usize);
    // Where the `@` is, and what's typed after it.
    let mention = RwSignal::new(None::<(usize, String)>);
    // Someone just linked who isn't a connection yet.
    let offer = RwSignal::new(None::<(i64, String)>);
    let matches = Memo::new(move |_| {
        let Some((_, q)) = mention.get() else { return Vec::new() };
        let all: Vec<PersonSummary> = people.with(|p| p.as_ref().and_then(|p| p.as_ref().ok()).map(|l| l.iter().filter(|p| p.id != open.id).cloned().collect()).unwrap_or_default());
        let mut found = fuzzy::rank(&q, all, |p| std::iter::once(p.name.as_str()).chain(p.aka.as_deref()).collect());
        found.truncate(MENTIONS);
        crate::ui::person_items(&found)
    });
    let look = move || {
        let Some(el) = input.get_untracked() else { return };
        let text = el.value();
        let caret = el.selection_start().ok().flatten().unwrap_or(0) as usize;
        mention.set(markdown::mention_query(&text, caret_byte(&text, caret)));
        active.set(0);
    };
    let link = move |p: PickItem| {
        let (Some(el), Some((at, q)), Ok(id)) = (input.get_untracked(), mention.get_untracked(), p.key.parse::<i64>()) else { return };
        mention.set(None);
        let text = el.value();
        let end = (at + 1 + q.len()).min(text.len());
        let link = markdown::mention(&p.label, id);
        let new = format!("{}{link} {}", &text[..at], &text[end..]);
        let caret = utf16_len(&text[..at]) + utf16_len(&link) + 1;
        el.set_value(&new);
        let _ = el.set_selection_range(caret, caret);
        on_type.run(new);
        app.run(api::are_connected(open.id, id), move |yes| if !yes { offer.set(Some((id, p.label))) });
    };
    let connect = move |_| {
        let Some((id, name)) = offer.get_untracked() else { return };
        offer.set(None);
        app.run(api::connect_from_note(open.id, id), move |_| {
            app.say(format!("Added {name} as a connection"));
            app.refresh();
        });
    };
    let on_key = move |e: web_sys::KeyboardEvent| {
        if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("s") {
            e.prevent_default();
            on_save.run(());
            return;
        }
        let n = matches.with_untracked(Vec::len);
        if n == 0 {
            return;
        }
        match e.key().as_str() {
            "ArrowDown" => { e.prevent_default(); active.update(|a| *a = (*a + 1) % n) }
            "ArrowUp" => { e.prevent_default(); active.update(|a| *a = (*a + n - 1) % n) }
            "Enter" | "Tab" => {
                e.prevent_default();
                if let Some(p) = matches.with_untracked(|m| m.get(active.get_untracked()).cloned()) {
                    link(p);
                }
            }
            "Escape" => { e.prevent_default(); mention.set(None) }
            _ => {}
        }
    };
    let preview = Memo::new(move |_| markdown::to_html(&draft.read()));
    view! {
        {move || offer.get().map(|(_, name)| view! {
            <div class="note-offer">
                <span>{format!("Add {name} as a connection?")}</span>
                <button class="btn small primary" on:click=connect>"Add connection"</button>
                <button class="btn small" on:click=move |_| offer.set(None)>"Not now"</button>
            </div>
        })}
        <div class="note-split">
            <div class="note-edit">
                <textarea
                    node_ref=input
                    aria-label="Note"
                    aria-autocomplete="list"
                    aria-controls="mention-list"
                    spellcheck="true"
                    placeholder="# Heading, **bold**, - list. Type @ to link a person."
                    prop:value=move || draft.get()
                    on:input=move |e| { on_type.run(event_target_value(&e)); look() }
                    on:click=move |_| look()
                    on:blur=move |_| { mention.set(None); on_save.run(()) }
                    on:keydown=on_key
                    on:keyup=move |e| if matches!(e.key().as_str(), "ArrowLeft" | "ArrowRight" | "Home" | "End") { look() }
                ></textarea>
                <Show when=move || mention.with(Option::is_some)>
                    <PickList id="mention-list".to_string() matches=matches active=active on_pick=link />
                </Show>
            </div>
            <div class="markdown" on:click=move |e| follow(e, app, |id| navigate(&format!("/people/{id}"), Default::default())) inner_html=move || preview.get()></div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carets_count_like_the_browser() {
        let t = "a😀é@x";
        assert_eq!(caret_byte(t, 0), 0);
        assert_eq!(caret_byte(t, 3), 5, "the emoji is two units but four bytes");
        assert_eq!(caret_byte(t, 99), t.len());
        assert_eq!(utf16_len("a😀"), 3);
    }
}
