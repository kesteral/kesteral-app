//! What every page shares: messages, undo, loading data and refreshing it.

use std::future::Future;
use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{ErrorNote, Loading};

#[derive(Clone, Debug, PartialEq)]
struct Toast {
    id: u64,
    text: String,
    error: bool,
    /// Recently deleted items the Undo button puts back.
    undo: Vec<i64>,
}

#[derive(Clone, Copy)]
pub struct App {
    toasts: RwSignal<Vec<Toast>>,
    next: StoredValue<u64>,
    refresh: RwSignal<u32>,
    /// Extra breadcrumb text set by the current page, e.g. a person's name.
    pub crumb: RwSignal<Option<String>>,
    pub palette: RwSignal<bool>,
}

pub fn provide_app() {
    provide_context(App {
        toasts: RwSignal::new(Vec::new()),
        next: StoredValue::new(0),
        refresh: RwSignal::new(0),
        crumb: RwSignal::new(None),
        palette: RwSignal::new(false),
    });
}

pub fn use_app() -> App {
    expect_context::<App>()
}

impl App {
    pub fn say(self, text: impl Into<String>) {
        self.push(text.into(), false, Vec::new());
    }

    pub fn error(self, text: impl Into<String>) {
        self.push(text.into(), true, Vec::new());
    }

    /// Says something was deleted and offers Undo. `trash` is what the delete command returned.
    pub fn deleted(self, text: impl Into<String>, trash: Vec<i64>) {
        self.push(text.into(), false, trash);
    }

    fn push(self, text: String, error: bool, undo: Vec<i64>) {
        let id = self.next.get_value();
        self.next.set_value(id + 1);
        let stay = match (error, undo.is_empty()) {
            (_, false) => 8000,
            (true, _) => 6000,
            _ => 3500,
        };
        self.toasts.update(|l| {
            l.push(Toast { id, text, error, undo });
            if l.len() > 4 {
                l.remove(0);
            }
        });
        set_timeout(move || self.close(id), Duration::from_millis(stay));
    }

    fn close(self, id: u64) {
        self.toasts.update(|l| l.retain(|t| t.id != id));
    }

    /// Runs a command, then `then` with its answer. Problems show as a message.
    pub fn run<T: 'static>(self, job: impl Future<Output = Result<T, String>> + 'static, then: impl FnOnce(T) + 'static) {
        spawn_local(async move {
            match job.await {
                Ok(v) => then(v),
                Err(e) => self.error(e),
            }
        });
    }

    /// Makes every open page load its data again.
    pub fn refresh(self) {
        self.refresh.update(|n| *n += 1);
    }

    pub fn track_refresh(self) {
        self.refresh.track();
    }

    pub fn open_link(self, url: String) {
        self.run(api::open_link(url), |()| {});
    }

    pub fn copy(self, text: &str, what: &str) {
        let Some(nav) = web_sys::window().map(|w| w.navigator()) else { return };
        let write = js_sys::Reflect::get(&nav, &"clipboard".into()).ok().and_then(|c| {
            let f = js_sys::Reflect::get(&c, &"writeText".into()).ok()?;
            js_sys::Function::from(f).call1(&c, &text.into()).ok()
        });
        match write {
            Some(_) => self.say(format!("Copied {what}")),
            None => self.error("Couldn't copy."),
        }
    }
}

#[component]
pub fn ToastHost() -> impl IntoView {
    let app = use_app();
    view! {
        <div class="toasts" role="status" aria-live="polite">
            <For each=move || app.toasts.get() key=|t| t.id let:t>
                <div class="toast" class:error=t.error>
                    <Icon name=if t.error { IconName::Alert } else { IconName::Check } small=true />
                    <span>{t.text}</span>
                    {(!t.undo.is_empty()).then(|| {
                        let (ids, id) = (t.undo.clone(), t.id);
                        view! {
                            <button class="link-btn" on:click=move |_| {
                                app.close(id);
                                app.run(api::restore_trash(ids.clone()), move |()| app.refresh());
                            }>"Undo"</button>
                        }
                    })}
                </div>
            </For>
        </div>
    }
}

/// Data from the shell: `None` while loading for the first time.
pub type Loaded<T> = RwSignal<Option<Result<T, String>>>;

/// Loads data now, and again when anything `fetch` reads changes or the app refreshes. The old data stays
/// on screen until the new data is there, and a slow old answer never replaces a newer one.
pub fn load<T, Fut>(fetch: impl Fn() -> Fut + 'static) -> Loaded<T>
where
    T: Send + Sync + 'static,
    Fut: Future<Output = Result<T, String>> + 'static,
{
    let app = use_app();
    let data: Loaded<T> = RwSignal::new(None);
    let latest = StoredValue::new(0u32);
    Effect::new(move |_| {
        app.track_refresh();
        let turn = latest.get_value() + 1;
        latest.set_value(turn);
        let job = fetch();
        spawn_local(async move {
            let answer = job.await;
            if latest.try_get_value() == Some(turn) {
                data.set(Some(answer));
            }
        });
    });
    data
}

/// Shows loaded data, or a loading or error state meanwhile.
pub fn show<T, V>(data: Loaded<T>, render: impl Fn(T) -> V + Send + 'static) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
    V: IntoView + 'static,
{
    move || match data.get() {
        None => view! { <Loading /> }.into_any(),
        Some(Err(e)) => view! { <ErrorNote text=e /> }.into_any(),
        Some(Ok(v)) => render(v).into_any(),
    }
}
