//! App frame: sidebar, top bar and global shortcuts.

use std::collections::HashSet;

use kesteral_core::models::Theme;
use leptos::ev;
use leptos::prelude::*;
use leptos_router::hooks::use_location;

use crate::app::{use_app, ToastHost};
use crate::dom;
use crate::icons::{Icon, IconName, Logo};
use crate::nav::{Page, GROUPS};
use crate::palette::Palette;
use crate::prefs::use_prefs;
use crate::ui::{IconButton, Switch};

#[component]
pub fn Shell(children: Children) -> impl IntoView {
    let app = use_app();
    let prefs = use_prefs();
    let keys = window_event_listener(ev::keydown, move |e| {
        let mod_key = e.ctrl_key() || e.meta_key();
        match e.key().to_lowercase().as_str() {
            "k" if mod_key => {
                e.prevent_default();
                app.palette.update(|p| *p = !*p);
            }
            "b" if mod_key => {
                e.prevent_default();
                prefs.toggle_sidebar();
            }
            "l" if mod_key && e.shift_key() => {
                e.prevent_default();
                prefs.toggle_theme();
            }
            "/" if !mod_key && !dom::typing() => {
                e.prevent_default();
                app.palette.set(true);
            }
            _ => {}
        }
    });
    on_cleanup(move || keys.remove());

    // A new page starts at the top.
    let location = use_location();
    let content = NodeRef::<leptos::html::Main>::new();
    Effect::new(move |_| {
        location.pathname.track();
        if let Some(el) = content.get() {
            el.set_scroll_top(0);
        }
    });

    view! {
        <div class="shell" class:rail=move || prefs.with(|s| s.sidebar_collapsed)>
            <Sidebar />
            <div class="main">
                <TopBar />
                <main class="content" node_ref=content>
                    <div class="content-inner">{children()}</div>
                </main>
            </div>
            <Show when=move || app.palette.get()><Palette /></Show>
            <ToastHost />
        </div>
    }
}

#[component]
fn Sidebar() -> impl IntoView {
    let prefs = use_prefs();
    let location = use_location();
    let current = Memo::new(move |_| Page::from_path(&location.pathname.get()));
    let closed = RwSignal::new(HashSet::<&'static str>::new());
    let rail = move || prefs.with(|s| s.sidebar_collapsed);

    // On the narrow rail the words are hidden, so each icon names itself in a tooltip.
    let item = move |page: Page| view! {
        <a
            class="nav-item"
            href=page.href()
            aria-current=move || (current.get() == page).then_some("page")
            aria-label=page.title()
            data-tip=move || rail().then(|| page.title())
            data-tip-side="right"
        >
            <Icon name=page.icon() />
            <span>{page.title()}</span>
        </a>
    };
    let groups = GROUPS.iter().map(|g| {
        let label = g.label;
        let is_closed = move || closed.with(|c| c.contains(label));
        view! {
            <div class="nav-group" class:closed=is_closed>
                <button class="nav-label" aria-expanded=move || (!is_closed()).to_string() on:click=move |_| closed.update(|c| {
                    if !c.remove(label) {
                        c.insert(label);
                    }
                })>
                    <span>{label}</span>
                    <Icon name=IconName::Chevron small=true />
                </button>
                <div class="nav-items"><div>{g.pages.iter().map(|p| item(*p)).collect_view()}</div></div>
            </div>
        }
    }).collect_view();

    view! {
        <aside class="sidebar">
            <a class="brand" href="/" aria-label="Kesteral, go to Dashboard">
                <Logo />
                <span>"Kesteral"</span>
            </a>
            <nav class="nav" aria-label="Pages">{groups}</nav>
            <div class="sidebar-foot">
                {item(Page::Settings)}
                <Switch label="Dark theme" on=Signal::derive(move || prefs.with(|s| s.theme == Theme::Dark)) on_change=move |_| prefs.toggle_theme() />
            </div>
        </aside>
    }
}

#[component]
fn TopBar() -> impl IntoView {
    let app = use_app();
    let prefs = use_prefs();
    let location = use_location();
    let page = Memo::new(move |_| Page::from_path(&location.pathname.get()));
    let tip = Signal::derive(move || {
        if prefs.with(|s| s.sidebar_collapsed) { "Show sidebar (Ctrl B)".to_string() } else { "Hide sidebar (Ctrl B)".to_string() }
    });
    view! {
        <header class="topbar">
            <IconButton icon=IconName::Sidebar label=tip on_click=move || prefs.toggle_sidebar() side="start" />
            <nav class="crumbs" aria-label="Breadcrumb">
                <span>"Kesteral"</span>
                <span class="sep" aria-hidden="true">"/"</span>
                {move || match app.crumb.get() {
                    Some(name) => view! {
                        <a href=page.get().href()>{page.get().title()}</a>
                        <span class="sep" aria-hidden="true">"/"</span>
                        <span class="here">{name}</span>
                    }.into_any(),
                    None => view! { <span class="here">{page.get().title()}</span> }.into_any(),
                }}
            </nav>
            <button class="search-pill" aria-haspopup="dialog" on:click=move |_| app.palette.set(true)>
                <Icon name=IconName::Search small=true />
                <span>"Search everything"</span>
                <kbd>"/"</kbd>
            </button>
            <a class="avatar" href="/settings" aria-label="Settings" data-tip="Settings" data-tip-side="end">
                <Icon name=IconName::User small=true />
            </a>
        </header>
    }
}
