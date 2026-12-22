//! Small helpers around the browser: focus, element listeners and sizes.

use leptos::prelude::*;
use send_wrapper::SendWrapper;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const FOCUSABLE: &str = "a[href], button:not([disabled]), input:not([disabled]), textarea, select, [tabindex='0']";

pub fn active_element() -> Option<HtmlElement> {
    document().active_element()?.dyn_into().ok()
}

/// Whether a text box has focus, so single-key shortcuts and pastes should leave it alone.
pub fn typing() -> bool {
    active_element().is_some_and(|el| matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT") || el.is_content_editable())
}

fn focusable(root: &Element) -> Vec<HtmlElement> {
    let Ok(list) = root.query_selector_all(FOCUSABLE) else { return Vec::new() };
    (0..list.length()).filter_map(|i| list.get(i)?.dyn_into().ok()).collect()
}

/// Keeps Tab inside a dialog.
pub fn trap_tab(e: &web_sys::KeyboardEvent, root: &Element) {
    if e.key() != "Tab" {
        return;
    }
    let all = focusable(root);
    let (Some(first), Some(last)) = (all.first(), all.last()) else { return };
    let at = active_element();
    let outside = at.as_ref().is_none_or(|a| !root.contains(Some(a)));
    if e.shift_key() && (outside || at.as_ref() == Some(first)) {
        e.prevent_default();
        let _ = last.focus();
    } else if !e.shift_key() && (outside || at.as_ref() == Some(last)) {
        e.prevent_default();
        let _ = first.focus();
    }
}

/// Moves focus into a dialog when it opens (to `[data-focus]`, or the first control after the close
/// button) and back to where it was when it closes.
pub fn hold_focus(root: NodeRef<leptos::html::Div>) {
    let before = SendWrapper::new(active_element());
    Effect::new(move |_| {
        let Some(el) = root.get() else { return };
        request_animation_frame(move || {
            let wanted = el.query_selector("[data-focus]").ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok());
            let all = focusable(&el);
            if let Some(t) = wanted.or_else(|| all.get(1).or(all.first()).cloned()) {
                let _ = t.focus();
            }
        });
    });
    on_cleanup(move || {
        if let Some(el) = before.take() {
            let _ = el.focus();
        }
    });
}

/// Listens on one element until the current component goes away. `passive: false`, so wheel events can be stopped.
pub fn listen<E: JsCast>(el: &web_sys::EventTarget, event: &'static str, f: impl Fn(E) + 'static) {
    let closure = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| f(e.unchecked_into()));
    let options = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&options, &"passive".into(), &false.into());
    let add = js_sys::Reflect::get(el, &"addEventListener".into()).map(js_sys::Function::from);
    if let Ok(add) = add {
        let _ = add.call3(el, &event.into(), closure.as_ref(), &options);
    }
    let kept = SendWrapper::new((el.clone(), closure));
    on_cleanup(move || {
        let (el, closure) = kept.take();
        let _ = el.remove_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    });
}

/// Calls `f` now and whenever the element's size changes.
pub fn on_resize(el: &Element, f: impl Fn() + 'static) {
    let closure = Closure::<dyn Fn()>::new(f);
    let Ok(observer) = web_sys::ResizeObserver::new(closure.as_ref().unchecked_ref()) else { return };
    observer.observe(el);
    let kept = SendWrapper::new((observer, closure));
    on_cleanup(move || kept.take().0.disconnect());
}

/// The user asked the system for less motion.
pub fn calm() -> bool {
    window().match_media("(prefers-reduced-motion: reduce)").ok().flatten().is_some_and(|m| m.matches())
}

/// A design token's value, for drawing on a canvas.
pub fn token(name: &str) -> String {
    document()
        .document_element()
        .and_then(|el| window().get_computed_style(&el).ok().flatten())
        .and_then(|s| s.get_property_value(name).ok())
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

pub fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// Today as `(year, month, day)` in local time.
pub fn today() -> (i32, u32, u32) {
    let d = js_sys::Date::new_0();
    (d.get_full_year() as i32, d.get_month() + 1, d.get_date())
}

pub fn today_iso() -> String {
    let (y, m, d) = today();
    format!("{y:04}-{m:02}-{d:02}")
}

fn date(ms: i64) -> js_sys::Date {
    js_sys::Date::new(&JsValue::from_f64(ms as f64))
}

/// The local day of a moment as `YYYY-MM-DD`.
pub fn local_day(ms: i64) -> String {
    let d = date(ms);
    format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}

/// Local time like `14:05`.
pub fn clock(ms: i64) -> String {
    let d = date(ms);
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

/// Local date like `14 Dec 2026`.
pub fn fmt_date(ms: i64) -> String {
    kesteral_core::time::friendly_date(&local_day(ms))
}
