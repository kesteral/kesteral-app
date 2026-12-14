//! Small building blocks shared by pages: toasts, modals, rating picker, avatars, empty and loading states.

use std::time::Duration;

use kesteral_core::models::Confidence;
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::api;
use crate::icons::{Icon, IconName};

// ---------- Toasts ----------

#[derive(Clone, Debug, PartialEq)]
struct Toast {
    id: u64,
    text: String,
    error: bool,
}

#[derive(Clone, Copy)]
pub struct Toasts {
    list: RwSignal<Vec<Toast>>,
    next: StoredValue<u64>,
}

impl Toasts {
    pub fn show(self, text: impl Into<String>) {
        self.push(text.into(), false);
    }

    pub fn error(self, text: impl Into<String>) {
        self.push(text.into(), true);
    }

    fn push(self, text: String, error: bool) {
        let id = self.next.get_value();
        self.next.set_value(id + 1);
        self.list.update(|l| {
            l.push(Toast { id, text, error });
            if l.len() > 4 {
                l.remove(0);
            }
        });
        let list = self.list;
        set_timeout(
            move || list.update(|l| l.retain(|t| t.id != id)),
            Duration::from_millis(if error { 6000 } else { 3500 }),
        );
    }
}

pub fn provide_toasts() {
    provide_context(Toasts {
        list: RwSignal::new(Vec::new()),
        next: StoredValue::new(0),
    });
}

pub fn use_toasts() -> Toasts {
    expect_context::<Toasts>()
}

#[component]
pub fn ToastHost() -> impl IntoView {
    let toasts = use_toasts();
    view! {
        <div class="toasts" role="status" aria-live="polite">
            <For each=move || toasts.list.get() key=|t| t.id let:t>
                <div class="toast" class:error=t.error>
                    <Icon name=if t.error { IconName::Alert } else { IconName::Check } small=true />
                    <span>{t.text}</span>
                </div>
            </For>
        </div>
    }
}

// ---------- Breadcrumb ----------

/// Extra breadcrumb text set by the current page, e.g. a person's name.
#[derive(Clone, Copy)]
pub struct Crumb(pub RwSignal<Option<String>>);

pub fn provide_crumb() {
    provide_context(Crumb(RwSignal::new(None)));
}

pub fn use_crumb() -> Crumb {
    expect_context::<Crumb>()
}

// ---------- Modal ----------

/// Closes on Escape and on a click outside the box.
#[component]
pub fn Modal(
    title: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(optional)] wide: bool,
    children: Children,
) -> impl IntoView {
    let keys = window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" {
            e.prevent_default();
            on_close.run(());
        }
    });
    on_cleanup(move || keys.remove());
    let label = title.clone();
    view! {
        <div class="backdrop" on:mousedown=move |e| {
            if e.target() == e.current_target() {
                on_close.run(());
            }
        }>
            <div class="modal" class:wide=wide role="dialog" aria-modal="true" aria-label=label>
                <header class="modal-head">
                    <h2 class="modal-title">{title}</h2>
                    <button class="btn icon-only" aria-label="Close" data-tip="Close (Esc)" on:click=move |_| on_close.run(())>
                        <Icon name=IconName::Close />
                    </button>
                </header>
                {children()}
            </div>
        </div>
    }
}

#[component]
pub fn ConfirmDialog(
    title: String,
    text: String,
    confirm: &'static str,
    #[prop(into)] on_confirm: Callback<()>,
    #[prop(into)] on_cancel: Callback<()>,
) -> impl IntoView {
    view! {
        <Modal title=title on_close=on_cancel>
            <div class="modal-body">
                <p class="modal-text">{text}</p>
            </div>
            <footer class="modal-foot">
                <button class="btn" on:click=move |_| on_cancel.run(())>"Cancel"</button>
                <button class="btn danger" autofocus on:click=move |_| on_confirm.run(())>{confirm}</button>
            </footer>
        </Modal>
    }
}

// ---------- Rating ----------

pub fn confidence_class(c: Confidence) -> &'static str {
    match c {
        Confidence::Unverified => "tag warn",
        Confidence::Likely => "tag",
        Confidence::Confirmed => "tag accent",
    }
}

/// Not sure / Probably / Sure as a segmented control.
#[component]
pub fn ConfidencePicker(value: RwSignal<Confidence>, #[prop(optional, into)] on_change: Option<Callback<Confidence>>) -> impl IntoView {
    view! {
        <div class="seg" role="radiogroup" aria-label="How sure are you?">
            {Confidence::ALL
                .into_iter()
                .map(|c| {
                    view! {
                        <button
                            type="button"
                            role="radio"
                            class=format!("seg-item {}", c.as_db())
                            aria-checked=move || (value.get() == c).to_string()
                            on:click=move |_| {
                                if value.get_untracked() != c {
                                    value.set(c);
                                    if let Some(cb) = on_change {
                                        cb.run(c);
                                    }
                                }
                            }
                        >
                            {c.label()}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

// ---------- People ----------

pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Round profile photo, or initials when there is none.
#[component]
pub fn PersonAvatar(
    #[prop(into)] name: Signal<String>,
    #[prop(into)] photo: Signal<Option<String>>,
    #[prop(optional)] large: bool,
) -> impl IntoView {
    let class = if large { "avatar person lg" } else { "avatar person" };
    view! {
        <span class=class aria-hidden="true">
            {move || match photo.get() {
                Some(sha) => view! { <img src=api::thumb_url(&sha) alt="" draggable="false" /> }.into_any(),
                None => view! { <span>{initials(&name.get())}</span> }.into_any(),
            }}
        </span>
    }
}

// ---------- States ----------

#[component]
pub fn Empty(icon: IconName, #[prop(into)] text: String, #[prop(optional)] compact: bool, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <div class="empty" class:compact=compact>
            <Icon name=icon />
            <p>{text}</p>
            {children.map(|c| c())}
        </div>
    }
}

#[component]
pub fn Loading(#[prop(default = 3)] rows: usize) -> impl IntoView {
    view! {
        <div class="list" aria-busy="true">
            {(0..rows).map(|_| view! { <div class="row"><div class="skeleton row-main"></div></div> }).collect_view()}
        </div>
    }
}

#[component]
pub fn ErrorNote(#[prop(into)] text: String) -> impl IntoView {
    view! {
        <div class="error-note" role="alert">
            <Icon name=IconName::Alert small=true />
            <span>{text}</span>
        </div>
    }
}

// ---------- Formatting ----------

/// Local date like `14 Dec 2026`.
pub fn fmt_date(ms: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    let opts = js_sys::Object::new();
    for (k, v) in [("day", "numeric"), ("month", "short"), ("year", "numeric")] {
        let _ = js_sys::Reflect::set(&opts, &k.into(), &v.into());
    }
    d.to_locale_date_string("en-GB", &opts).into()
}

pub fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// Text input value, `None` when blank.
pub fn opt(s: String) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::{initials, opt};

    #[test]
    fn initials_take_first_two_words() {
        assert_eq!(initials("mara lind"), "ML");
        assert_eq!(initials("Zoë"), "Z");
        assert_eq!(initials("  a b c "), "AB");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn opt_drops_blanks() {
        assert_eq!(opt("  ".into()), None);
        assert_eq!(opt(" a ".into()), Some("a".into()));
    }
}

// ---------- Searchable picker ----------

#[derive(Clone, Debug, PartialEq)]
pub struct PickItem {
    pub key: String,
    pub label: String,
    /// Other words that should find this item, e.g. "mail" for Email.
    pub aliases: Vec<String>,
    pub hint: Option<String>,
}

/// A dropdown you can type into. Matching is forgiving: partial words, nicknames and small typos all work.
#[component]
pub fn Picker(
    items: Vec<PickItem>,
    value: RwSignal<String>,
    #[prop(into)] label: String,
    #[prop(optional)] autofocus: bool,
) -> impl IntoView {
    let items = StoredValue::new(items);
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let active = RwSignal::new(0usize);
    let input = NodeRef::<leptos::html::Input>::new();

    let selected_label = move || {
        let key = value.get();
        items.with_value(|i| i.iter().find(|x| x.key == key).map(|x| x.label.clone()).unwrap_or(key))
    };
    let matches = Memo::new(move |_| {
        let q = query.get();
        items.with_value(|all| {
            kesteral_core::fuzzy::rank(&q, all.clone(), |it| {
                std::iter::once(it.label.as_str()).chain(it.aliases.iter().map(String::as_str)).collect()
            })
        })
    });
    let pick = move |key: String| {
        value.set(key);
        open.set(false);
        query.set(String::new());
    };
    let list_id = format!("picker-{}", label.to_lowercase().replace(' ', "-"));

    view! {
        <div class="picker" class:open=move || open.get()>
            <input
                node_ref=input
                class="input picker-input"
                type="text"
                role="combobox"
                autocomplete="off"
                spellcheck="false"
                autofocus=autofocus
                aria-label=label.clone()
                aria-expanded=move || open.get().to_string()
                aria-controls=list_id.clone()
                placeholder=move || if open.get() { "Type to search" } else { "" }
                prop:value=move || if open.get() { query.get() } else { selected_label() }
                on:focus=move |_| {
                    open.set(true);
                    query.set(String::new());
                    active.set(0);
                }
                on:blur=move |_| open.set(false)
                on:input=move |e| {
                    query.set(event_target_value(&e));
                    active.set(0);
                    open.set(true);
                }
                on:keydown=move |e| {
                    let n = matches.with_untracked(Vec::len);
                    match e.key().as_str() {
                        "ArrowDown" => {
                            e.prevent_default();
                            open.set(true);
                            if n > 0 {
                                active.update(|a| *a = (*a + 1) % n);
                            }
                        }
                        "ArrowUp" => {
                            e.prevent_default();
                            if n > 0 {
                                active.update(|a| *a = (*a + n - 1) % n);
                            }
                        }
                        "Enter" if open.get_untracked() => {
                            e.prevent_default();
                            if let Some(it) = matches.with_untracked(|m| m.get(active.get_untracked()).cloned()) {
                                pick(it.key);
                            }
                        }
                        "Escape" if open.get_untracked() => {
                            e.prevent_default();
                            e.stop_propagation();
                            open.set(false);
                        }
                        _ => {}
                    }
                }
            />
            <Icon name=IconName::Chevron small=true />
            <Show when=move || open.get()>
                <ul class="picker-list" role="listbox" id=list_id.clone()>
                    {move || {
                        let list = matches.get();
                        if list.is_empty() {
                            return view! { <li class="picker-empty">"Nothing matches"</li> }.into_any();
                        }
                        list.into_iter().enumerate().map(|(i, it)| {
                            let key = it.key.clone();
                            let current = value.get_untracked() == it.key;
                            view! {
                                <li
                                    class="picker-item"
                                    role="option"
                                    aria-selected=move || (active.get() == i).to_string()
                                    class:current=current
                                    on:mousedown=move |e| {
                                        e.prevent_default();
                                        pick(key.clone());
                                        if let Some(el) = input.get_untracked() {
                                            let _ = el.blur();
                                        }
                                    }
                                    on:mouseenter=move |_| active.set(i)
                                >
                                    <span>{it.label}</span>
                                    {it.hint.map(|h| view! { <span class="picker-hint">{h}</span> })}
                                    {current.then(|| view! { <Icon name=IconName::Check small=true /> })}
                                </li>
                            }
                        }).collect_view().into_any()
                    }}
                </ul>
            </Show>
        </div>
    }
}

/// Copies text to the clipboard and says so.
pub fn copy_text(text: String, toasts: Toasts, what: &'static str) {
    let Some(win) = web_sys::window() else { return };
    let clipboard = js_sys::Reflect::get(&win.navigator(), &"clipboard".into()).ok();
    let write = clipboard
        .as_ref()
        .and_then(|c| js_sys::Reflect::get(c, &"writeText".into()).ok())
        .and_then(|f| f.dyn_into::<js_sys::Function>().ok());
    match (clipboard, write) {
        (Some(c), Some(f)) if f.call1(&c, &text.into()).is_ok() => toasts.show(format!("Copied {what}")),
        _ => toasts.error("Couldn't copy."),
    }
}

/// Today as `(year, month, day)` in local time.
pub fn today() -> (i32, u32, u32) {
    let d = js_sys::Date::new_0();
    (d.get_full_year() as i32, d.get_month() + 1, d.get_date())
}
