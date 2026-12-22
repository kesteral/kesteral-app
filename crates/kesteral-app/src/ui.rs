//! Building blocks shared by pages.

use kesteral_core::models::{Confidence, PersonSummary};
use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::icons::{Icon, IconName};
use crate::{api, dom};

// ---------- Dialogs ----------

/// Closes on Escape and on a click outside the box. Tab stays inside.
#[component]
pub fn Modal(
    #[prop(into)] title: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(optional)] wide: bool,
    children: Children,
) -> impl IntoView {
    let root = NodeRef::<html::Div>::new();
    dom::hold_focus(root);
    let keys = window_event_listener(ev::keydown, move |e| {
        if e.key() == "Escape" && !e.default_prevented() {
            e.prevent_default();
            on_close.run(());
        } else if let Some(el) = root.get_untracked() {
            dom::trap_tab(&e, &el);
        }
    });
    on_cleanup(move || keys.remove());
    view! {
        <div class="backdrop" on:mousedown=move |e| if e.target() == e.current_target() { on_close.run(()) }>
            <div class="modal" class:wide=wide role="dialog" aria-modal="true" aria-label=title.clone() node_ref=root>
                <header class="modal-head">
                    <h2>{title.clone()}</h2>
                    <IconButton icon=IconName::Close label="Close" on_click=move || on_close.run(()) />
                </header>
                {children()}
            </div>
        </div>
    }
}

#[component]
pub fn ConfirmDialog(
    #[prop(into)] title: String,
    #[prop(into)] text: String,
    confirm: &'static str,
    #[prop(into)] on_confirm: Callback<()>,
    #[prop(into)] on_cancel: Callback<()>,
) -> impl IntoView {
    view! {
        <Modal title=title on_close=on_cancel>
            <div class="modal-body"><p>{text}</p></div>
            <footer class="modal-foot">
                <button class="btn" on:click=move |_| on_cancel.run(())>"Cancel"</button>
                <button class="btn danger" data-focus on:click=move |_| on_confirm.run(())>{confirm}</button>
            </footer>
        </Modal>
    }
}

#[component]
pub fn IconButton(
    icon: IconName,
    #[prop(into)] label: Signal<String>,
    #[prop(into)] on_click: Callback<()>,
    #[prop(optional, into)] pressed: Option<Signal<bool>>,
    #[prop(optional)] side: &'static str,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="btn icon-only"
            aria-label=label
            aria-pressed=move || pressed.map(|p| p.get().to_string())
            data-tip=label
            data-tip-side=side
            on:click=move |_| on_click.run(())
        >
            <Icon name=icon small=true />
        </button>
    }
}

// ---------- Menu ----------

#[derive(Clone)]
pub struct MenuItem {
    pub icon: IconName,
    pub label: String,
    pub run: Callback<()>,
    pub danger: bool,
}

impl MenuItem {
    pub fn new(icon: IconName, label: impl Into<String>, run: impl Fn() + Send + Sync + 'static) -> Self {
        Self { icon, label: label.into(), run: Callback::new(move |()| run()), danger: false }
    }

    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }
}

/// Where to open a menu for a right-click, or by the element when the keyboard's menu key was used.
pub fn menu_spot(e: &web_sys::MouseEvent) -> (i32, i32) {
    let by_element = || {
        let r = e.current_target()?.dyn_into::<web_sys::Element>().ok()?.get_bounding_client_rect();
        Some((r.left() as i32 + 12, r.bottom() as i32 - 12))
    };
    if e.client_x() == 0 && e.client_y() == 0 { by_element().unwrap_or((0, 0)) } else { (e.client_x(), e.client_y()) }
}

/// A right-click menu. Escape, Tab or a click elsewhere closes it.
#[component]
pub fn Menu(items: Vec<MenuItem>, at: (i32, i32), #[prop(into)] label: String, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let root = NodeRef::<html::Div>::new();
    let size = |v: Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(800.0) as i32;
    let left = at.0.min(size(window().inner_width()) - 230).max(4);
    let top = at.1.min(size(window().inner_height()) - 34 * items.len() as i32 - 16).max(4);
    Effect::new(move |_| {
        let first = root.get().and_then(|r| r.first_element_child()).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(b) = first {
            let _ = b.focus();
        }
    });
    let step = |down: bool| {
        let next = dom::active_element().and_then(|a| if down { a.next_element_sibling() } else { a.previous_element_sibling() });
        if let Some(t) = next.and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = t.focus();
        }
    };
    view! {
        <div class="menu-backdrop" on:click=move |_| on_close.run(()) on:contextmenu=move |e| { e.prevent_default(); on_close.run(()) }></div>
        <div
            class="menu"
            role="menu"
            aria-label=label
            node_ref=root
            style:left=format!("{left}px")
            style:top=format!("{top}px")
            on:keydown=move |e| match e.key().as_str() {
                "Escape" | "Tab" => { e.prevent_default(); on_close.run(()) }
                "ArrowDown" => { e.prevent_default(); step(true) }
                "ArrowUp" => { e.prevent_default(); step(false) }
                _ => {}
            }
        >
            {items.into_iter().map(|it| view! {
                <button class="menu-item" class:danger=it.danger role="menuitem" on:click=move |_| { on_close.run(()); it.run.run(()) }>
                    <Icon name=it.icon small=true />
                    {it.label}
                </button>
            }).collect_view()}
        </div>
    }
}

// ---------- Feathers: Kesteral's mark for "how much" ----------

/// Slanted bars, `filled` of `of`, after the wing feathers in the logo.
#[component]
pub fn Feathers(#[prop(into)] filled: Signal<i64>, #[prop(default = 3)] of: i64) -> impl IntoView {
    view! {
        <span class="feathers" aria-hidden="true">
            {(1..=of).map(|i| view! { <i class:on=move || i <= filled.get()></i> }).collect_view()}
        </span>
    }
}

fn level(c: Confidence) -> i64 {
    c as i64 + 1
}

/// A rating with its name: one, two or three feathers.
#[component]
pub fn Rating(#[prop(into)] value: Signal<Confidence>) -> impl IntoView {
    view! {
        <span class=move || format!("rating {}", value.get().as_db())>
            <Feathers filled=Signal::derive(move || level(value.get())) />
            {move || value.get().label()}
        </span>
    }
}

/// One choice out of a few, side by side. Arrow keys move between them.
#[component]
pub fn Choice<T: Copy + PartialEq + Send + Sync + 'static>(
    #[prop(into)] label: String,
    options: Vec<(T, String)>,
    #[prop(into)] value: Signal<T>,
    on_pick: impl Fn(T) + Send + Sync + 'static,
    /// Shows this many feathers beside each option.
    #[prop(optional)] feathers: bool,
) -> impl IntoView {
    let all: Vec<T> = options.iter().map(|o| o.0).collect();
    let all = StoredValue::new(all);
    let on_pick = Callback::new(on_pick);
    let step = move |by: usize| {
        all.with_value(|a| {
            let at = a.iter().position(|x| *x == value.get_untracked()).unwrap_or(0);
            on_pick.run(a[(at + by) % a.len()]);
        });
    };
    let root = NodeRef::<html::Div>::new();
    let follow = move || {
        let Some(el) = root.get_untracked() else { return };
        request_animation_frame(move || {
            let on = el.query_selector("[aria-checked='true']").ok().flatten().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
            if let Some(b) = on {
                let _ = b.focus();
            }
        });
    };
    view! {
        <div class="seg" role="radiogroup" aria-label=label node_ref=root on:keydown=move |e| {
            let by = match e.key().as_str() {
                "ArrowRight" | "ArrowDown" => 1,
                "ArrowLeft" | "ArrowUp" => all.with_value(Vec::len) - 1,
                _ => return,
            };
            e.prevent_default();
            step(by);
            follow();
        }>
            {options.into_iter().enumerate().map(|(i, (v, text))| view! {
                <button
                    type="button"
                    role="radio"
                    class="seg-item"
                    aria-checked=move || (value.get() == v).to_string()
                    tabindex=move || if value.get() == v { "0" } else { "-1" }
                    on:click=move |_| if value.get_untracked() != v { on_pick.run(v) }
                >
                    {feathers.then(|| view! { <Feathers filled=i as i64 + 1 /> })}
                    {text}
                </button>
            }).collect_view()}
        </div>
    }
}

/// Not sure / Probably / Sure.
#[component]
pub fn ConfidencePicker(#[prop(into)] value: Signal<Confidence>, on_pick: impl Fn(Confidence) + Send + Sync + 'static) -> impl IntoView {
    let options: Vec<_> = Confidence::ALL.iter().map(|c| (*c, c.label().to_string())).collect();
    view! { <Choice label="How sure are you?" options=options value=value on_pick=on_pick feathers=true /> }
}

#[component]
pub fn Switch(#[prop(into)] label: String, #[prop(into)] on: Signal<bool>, on_change: impl Fn(bool) + Send + Sync + 'static) -> impl IntoView {
    view! {
        <button type="button" class="switch-row" role="switch" aria-checked=move || on.get().to_string() on:click=move |_| on_change(!on.get_untracked())>
            <span>{label}</span>
            <span class="switch" aria-hidden="true"></span>
        </button>
    }
}

// ---------- Fields ----------

/// A labelled text box. `on_leave` runs when an edit is finished.
#[component]
pub fn Field(
    #[prop(into)] label: Signal<String>,
    value: RwSignal<String>,
    #[prop(into, optional)] hint: Signal<String>,
    #[prop(default = "text")] kind: &'static str,
    #[prop(optional)] grow: bool,
    #[prop(optional)] focus: bool,
    #[prop(optional, into)] on_leave: Option<Callback<()>>,
    #[prop(optional, into)] suggest: Option<Signal<Vec<String>>>,
) -> impl IntoView {
    let list_id = suggest.map(|_| format!("suggest-{}", js_sys::Math::random().to_bits()));
    let input = NodeRef::<html::Input>::new();
    if focus {
        focus_when_ready(input);
    }
    view! {
        <label class="field" class:grow=grow>
            <span class="field-label">{label}</span>
            <input
                class="input"
                node_ref=input
                type=kind
                placeholder=hint
                autocomplete="off"
                list=list_id.clone()
                prop:value=move || value.get()
                on:input=move |e| value.set(event_target_value(&e))
                on:change=move |_| if let Some(cb) = on_leave { cb.run(()) }
            />
            {suggest.map(|s| view! {
                <datalist id=list_id>{move || s.get().into_iter().map(|v| view! { <option value=v></option> }).collect_view()}</datalist>
            })}
        </label>
    }
}

pub fn focus_when_ready(input: NodeRef<html::Input>) {
    Effect::new(move |_| {
        if let Some(el) = input.get() {
            request_animation_frame(move || drop(el.focus()));
        }
    });
}

/// A box that filters what's below it as you type. Escape clears it.
#[component]
pub fn FilterBox(value: RwSignal<String>, #[prop(into)] hint: String) -> impl IntoView {
    view! {
        <label class="filter-box">
            <Icon name=IconName::Search small=true />
            <input
                type="text"
                placeholder=hint.clone()
                aria-label=hint
                spellcheck="false"
                prop:value=move || value.get()
                on:input=move |e| value.set(event_target_value(&e))
                on:keydown=move |e| if e.key() == "Escape" { value.set(String::new()) }
            />
        </label>
    }
}

/// Text from an input, `None` when blank.
pub fn opt(s: String) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

// ---------- People ----------

pub fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect()
}

/// Round profile photo, or initials when there is none.
#[component]
pub fn PersonAvatar(
    #[prop(into)] name: Signal<String>,
    #[prop(into)] photo: Signal<Option<String>>,
    #[prop(default = "")] size: &'static str,
) -> impl IntoView {
    view! {
        <span class=format!("avatar {size}") aria-hidden="true">
            {move || match photo.get() {
                Some(sha) => view! { <img src=api::thumb_url(&sha) alt="" width="32" height="32" draggable="false" /> }.into_any(),
                None => initials(&name.get()).into_any(),
            }}
        </span>
    }
}

/// People as picker options, found by name or nickname.
pub fn person_items<'a>(people: impl IntoIterator<Item = &'a PersonSummary>) -> Vec<PickItem> {
    people
        .into_iter()
        .map(|p| PickItem { key: p.id.to_string(), label: p.name.clone(), aliases: p.aka.iter().cloned().collect(), hint: p.aka.clone() })
        .collect()
}

// ---------- States ----------

#[component]
pub fn Empty(icon: IconName, #[prop(into)] text: String, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <div class="empty">
            <Icon name=icon />
            <p>{text}</p>
            {children.map(|c| c())}
        </div>
    }
}

#[component]
pub fn Loading(#[prop(default = 4)] rows: usize) -> impl IntoView {
    view! {
        <div class="loading" role="status" aria-label="Loading">
            {(0..rows).map(|_| view! { <div class="skeleton"></div> }).collect_view()}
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

/// Text with the matching part between U+0002 and U+0003 highlighted.
#[component]
pub fn Marked(text: String) -> impl IntoView {
    text.split('\u{2}')
        .enumerate()
        .map(|(i, part)| match part.split_once('\u{3}') {
            Some((hit, rest)) if i > 0 => view! { <mark>{hit.to_string()}</mark>{rest.to_string()} }.into_any(),
            _ => part.to_string().into_any(),
        })
        .collect_view()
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

/// How many options a picker draws at once. Typing narrows the rest.
const PICKER_ROWS: usize = 60;

/// A dropdown you can type into. Partial words, nicknames and small typos all work.
#[component]
pub fn Picker(
    #[prop(into)] items: Signal<Vec<PickItem>>,
    value: RwSignal<String>,
    #[prop(into)] label: String,
    #[prop(optional)] focus: bool,
    #[prop(default = "Type to search")] hint: &'static str,
    /// Offers what was typed as a new option; its key is the text after a `+`.
    #[prop(optional)] allow_new: bool,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let active = RwSignal::new(0usize);
    let input = NodeRef::<html::Input>::new();
    if focus {
        focus_when_ready(input);
    }
    let chosen = move || {
        let key = value.get();
        items.with(|i| i.iter().find(|x| x.key == key).map(|x| x.label.clone())).unwrap_or_else(|| key.trim_start_matches('+').to_string())
    };
    let matches = Memo::new(move |_| {
        if !open.get() {
            return Vec::new();
        }
        let q = query.get();
        let mut found = kesteral_core::fuzzy::rank(&q, items.get(), |it| {
            std::iter::once(it.label.as_str()).chain(it.aliases.iter().map(String::as_str)).collect()
        });
        found.truncate(PICKER_ROWS);
        let q = q.trim();
        if allow_new && !q.is_empty() && !found.iter().any(|f| f.label.eq_ignore_ascii_case(q)) {
            found.push(PickItem { key: format!("+{q}"), label: q.into(), aliases: Vec::new(), hint: Some("Add as an Empty profile".into()) });
        }
        found
    });
    let pick = move |key: String| {
        value.set(key);
        open.set(false);
        query.set(String::new());
    };
    let list_id = format!("picker-{}", js_sys::Math::random().to_bits());
    let list_id2 = list_id.clone();
    view! {
        <div class="picker" class:open=move || open.get()>
            <input
                node_ref=input
                class="input"
                type="text"
                role="combobox"
                autocomplete="off"
                spellcheck="false"
                aria-label=label
                aria-expanded=move || open.get().to_string()
                aria-controls=list_id
                placeholder=hint
                prop:value=move || if open.get() { query.get() } else { chosen() }
                on:focus=move |_| { query.set(String::new()); active.set(0); open.set(true) }
                on:click=move |_| open.set(true)
                on:blur=move |_| open.set(false)
                on:input=move |e| { query.set(event_target_value(&e)); active.set(0); open.set(true) }
                on:keydown=move |e| {
                    let n = matches.with_untracked(Vec::len);
                    match e.key().as_str() {
                        "ArrowDown" => {
                            e.prevent_default();
                            open.set(true);
                            active.update(|a| *a = (*a + 1) % n.max(1));
                        }
                        "ArrowUp" => {
                            e.prevent_default();
                            active.update(|a| *a = (*a + n.max(1) - 1) % n.max(1));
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
                <PickList id=list_id2.clone() matches=matches active=active on_pick=move |it: PickItem| {
                    pick(it.key);
                    if let Some(el) = input.get_untracked() {
                        let _ = el.blur();
                    }
                } />
            </Show>
        </div>
    }
}

/// The open list of a picker, also used for `@` in notes.
#[component]
pub fn PickList(
    id: String,
    #[prop(into)] matches: Signal<Vec<PickItem>>,
    active: RwSignal<usize>,
    on_pick: impl Fn(PickItem) + Send + Sync + 'static,
) -> impl IntoView {
    let on_pick = Callback::new(on_pick);
    let root = NodeRef::<html::Ul>::new();
    Effect::new(move |_| {
        let i = active.get();
        let Some(ul) = root.get() else { return };
        let Some(li) = ul.children().item(i as u32).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) else { return };
        let (top, bottom) = (li.offset_top(), li.offset_top() + li.offset_height());
        if top < ul.scroll_top() {
            ul.set_scroll_top(top);
        } else if bottom > ul.scroll_top() + ul.client_height() {
            ul.set_scroll_top(bottom - ul.client_height());
        }
    });
    view! {
        <ul class="pick-list" role="listbox" id=id node_ref=root>
            {move || {
                let list = matches.get();
                if list.is_empty() {
                    return view! { <li class="pick-none">"Nothing matches"</li> }.into_any();
                }
                list.into_iter().enumerate().map(|(i, it)| {
                    let (label, hint) = (it.label.clone(), it.hint.clone());
                    view! {
                        <li
                            class="pick-item"
                            role="option"
                            aria-selected=move || (active.get() == i).to_string()
                            on:mousedown=move |e| { e.prevent_default(); on_pick.run(it.clone()) }
                            on:mousemove=move |_| if active.get_untracked() != i { active.set(i) }
                        >
                            <span>{label}</span>
                            {hint.map(|h| view! { <span class="pick-hint">{h}</span> })}
                        </li>
                    }
                }).collect_view().into_any()
            }}
        </ul>
    }
}

// ---------- Long lists ----------

/// Draws only what's on screen, so lists of thousands scroll smoothly. Rows are `height` px apart;
/// with `min_width` they flow into as many columns as fit.
#[component]
pub fn VirtualList<T, V>(
    #[prop(into)] items: Signal<Vec<T>>,
    height: f64,
    #[prop(optional)] min_width: f64,
    render: impl Fn(T) -> V + Send + Sync + Clone + 'static,
) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
    V: IntoView + 'static,
{
    const EXTRA: usize = 6;
    let root = NodeRef::<html::Div>::new();
    // (columns, first row, last row)
    let shown = RwSignal::new((1usize, 0usize, 24usize));
    let measure = move || {
        let Some(el) = root.try_get_untracked().flatten() else { return };
        let r = el.get_bounding_client_rect();
        let cols = if min_width > 0.0 { ((r.width() / min_width) as usize).max(1) } else { 1 };
        let view_h = window().inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(900.0);
        let first = (-r.top() / height).max(0.0) as usize;
        let last = ((view_h - r.top()) / height).max(0.0).ceil() as usize;
        let next = (cols, first.saturating_sub(EXTRA), last + EXTRA);
        if shown.get_untracked() != next {
            shown.set(next);
        }
    };
    Effect::new(move |_| {
        let Some(el) = root.get() else { return };
        if let Ok(Some(scroller)) = el.closest(".content") {
            dom::listen::<web_sys::Event>(&scroller, "scroll", move |_| measure());
            dom::on_resize(&scroller, measure);
        }
        dom::on_resize(&el, measure);
    });
    // Rows are kept while scrolling and rebuilt when the data changes.
    let version = StoredValue::new(0u32);
    let stamp = Memo::new(move |_| {
        items.track();
        version.update_value(|v| *v += 1);
        version.get_value()
    });
    let rows = move || {
        let v = stamp.get();
        let (cols, first, last) = shown.get();
        items.with(|all| {
            let end = (last * cols).min(all.len());
            let start = (first * cols).min(end);
            all[start..end].iter().cloned().enumerate().map(|(i, t)| ((start + i, cols, v), t)).collect::<Vec<_>>()
        })
    };
    view! {
        <div class="virtual" role="list" node_ref=root style:height=move || {
            let cols = shown.get().0;
            format!("{}px", items.with(Vec::len).div_ceil(cols) as f64 * height)
        }>
            <For each=rows key=|(k, _)| *k children=move |((i, cols, _), t)| {
                let width = 100.0 / cols as f64;
                view! {
                    <div
                        class="virtual-row"
                        role="listitem"
                        style:height=format!("{height}px")
                        style:width=format!("{width}%")
                        style:left=format!("{}%", (i % cols) as f64 * width)
                        style:transform=format!("translateY({}px)", (i / cols) as f64 * height)
                    >
                        {render(t)}
                    </div>
                }
            } />
        </div>
    }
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
