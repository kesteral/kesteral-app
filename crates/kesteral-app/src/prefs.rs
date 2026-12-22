//! App settings in the UI: one signal, saved to settings.json through the shell.

use kesteral_core::models::{Settings, Theme};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;
use crate::app::use_app;

#[derive(Clone, Copy)]
pub struct Prefs(RwSignal<Settings>);

impl Prefs {
    pub fn get(self) -> Settings {
        self.0.get()
    }

    pub fn with<T>(self, f: impl FnOnce(&Settings) -> T) -> T {
        self.0.with(f)
    }

    pub fn update(self, f: impl FnOnce(&mut Settings)) {
        self.0.update(f);
        let snapshot = self.0.get_untracked();
        spawn_local(async move {
            if let Err(e) = api::save_settings(snapshot).await {
                web_sys::console::warn_1(&format!("Couldn't save settings: {e}").into());
            }
        });
    }

    pub fn toggle_theme(self) {
        self.update(|s| {
            s.theme = match s.theme {
                Theme::Dark => Theme::Light,
                Theme::Light => Theme::Dark,
            }
        });
    }

    pub fn toggle_sidebar(self) {
        self.update(|s| s.sidebar_collapsed = !s.sidebar_collapsed);
    }
}

pub fn use_prefs() -> Prefs {
    expect_context::<Prefs>()
}

/// Starts from what the shell handed over before the first paint, then confirms with the saved file.
pub fn provide() {
    let signal = RwSignal::new(handed_over().unwrap_or_default());
    provide_context(Prefs(signal));
    let app = use_app();
    Effect::new(move |_| {
        app.track_refresh();
        spawn_local(async move {
            if let Ok(saved) = api::get_settings().await {
                signal.set(saved);
            }
        });
    });
    Effect::new(move |_| {
        let theme = signal.with(|s| s.theme);
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("data-theme", theme.as_db());
        }
    });
}

fn handed_over() -> Option<Settings> {
    let value = js_sys::Reflect::get(&window(), &"__KESTERAL_SETTINGS__".into()).ok()?;
    serde_wasm_bindgen::from_value(value).ok()
}
