//! App settings in the UI: one signal, mirrored to settings.json through the shell.

use kesteral_core::models::{Settings, Theme};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;

#[derive(Clone, Copy)]
pub struct Prefs(RwSignal<Settings>);

impl Prefs {
    pub fn theme(self) -> Theme {
        self.0.with(|s| s.theme)
    }

    pub fn sidebar_collapsed(self) -> bool {
        self.0.with(|s| s.sidebar_collapsed)
    }

    pub fn online_agreed(self) -> bool {
        self.0.with(|s| s.online_agreed)
    }

    pub fn agree_to_go_online(self) {
        self.update(|s| s.online_agreed = true);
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

    fn update(self, f: impl FnOnce(&mut Settings)) {
        self.0.update(f);
        let snapshot = self.0.get_untracked();
        spawn_local(async move {
            if let Err(e) = api::save_settings(&snapshot).await {
                web_sys::console::warn_1(&format!("Could not save settings: {e}").into());
            }
        });
    }
}

pub fn use_prefs() -> Prefs {
    expect_context::<Prefs>()
}

/// Seeds from what the shell injected before first paint, then confirms with the saved file.
pub fn provide() {
    let signal = RwSignal::new(injected().unwrap_or_default());
    provide_context(Prefs(signal));

    spawn_local(async move {
        if let Ok(saved) = api::settings().await {
            signal.set(saved);
        }
    });

    Effect::new(move |_| {
        let theme = signal.with(|s| s.theme);
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("data-theme", theme.as_str());
        }
    });
}

fn injected() -> Option<Settings> {
    let value = js_sys::Reflect::get(&window(), &"__KESTERAL_SETTINGS__".into()).ok()?;
    serde_wasm_bindgen::from_value(value).ok()
}
