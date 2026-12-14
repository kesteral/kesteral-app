//! App frame: sidebar, top bar and global shortcuts.

use std::collections::HashSet;

use kesteral_core::models::Theme;
use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate};

use crate::icons::{Icon, IconName, Logo};
use crate::nav::{Page, GROUPS};
use crate::prefs::use_prefs;
use crate::ui::{use_crumb, ToastHost};

#[component]
pub fn Shell(children: Children) -> impl IntoView {
    let prefs = use_prefs();
    let search = NodeRef::<html::Input>::new();

    let _keys = window_event_listener(ev::keydown, move |e| {
        let typing = e
            .target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
            .is_some_and(|el| {
                matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA") || el.has_attribute("contenteditable")
            });
        let ctrl = e.ctrl_key() || e.meta_key();
        let key = e.key().to_lowercase();
        let focus_search = || {
            if let Some(input) = search.get_untracked() {
                let _ = input.focus();
                input.select();
            }
        };
        match (ctrl, e.shift_key(), key.as_str()) {
            (false, _, "/") if !typing => {
                e.prevent_default();
                focus_search();
            }
            (true, false, "k") => {
                e.prevent_default();
                focus_search();
            }
            (true, false, "b") => {
                e.prevent_default();
                prefs.toggle_sidebar();
            }
            (true, true, "l") => {
                e.prevent_default();
                prefs.toggle_theme();
            }
            (false, _, "escape") if typing => {
                if let Some(input) = search.get_untracked() {
                    let _ = input.blur();
                }
            }
            _ => {}
        }
    });

    view! {
        <div class="shell" class:collapsed=move || prefs.sidebar_collapsed()>
            <Sidebar />
            <div class="main">
                <TopBar search=search />
                <main class="content">
                    <div class="content-inner">{children()}</div>
                </main>
            </div>
            <ToastHost />
        </div>
    }
}

#[component]
fn Sidebar() -> impl IntoView {
    let prefs = use_prefs();
    let location = use_location();
    let current = Memo::new(move |_| location.pathname.with(|p| Page::from_path(p)));
    let closed = RwSignal::new(HashSet::<&'static str>::new());
    let dark = move || prefs.theme() == Theme::Dark;

    let groups = GROUPS
        .iter()
        .filter(|group| group.pages.iter().any(|p| p.is_built()))
        .map(|group| {
            let label = group.label;
            let is_closed = move || closed.with(|c| c.contains(label));
            let toggle = move |_| {
                closed.update(|c| {
                    if !c.remove(label) {
                        c.insert(label);
                    }
                })
            };
            let items = group
                .pages
                .iter()
                .filter(|p| p.is_built())
                .map(|&page| {
                    view! {
                        <a
                            class="nav-item"
                            href=page.href()
                            aria-current=move || (current.get() == page).then_some("page")
                        >
                            <Icon name=page.icon() />
                            <span>{page.title()}</span>
                        </a>
                    }
                })
                .collect_view();
            view! {
                <div class="nav-group" class:closed=is_closed>
                    <button class="nav-label" on:click=toggle aria-expanded=move || (!is_closed()).to_string()>
                        <span>{label}</span>
                        <Icon name=IconName::Chevron small=true />
                    </button>
                    <div class="nav-items">
                        <div>{items}</div>
                    </div>
                </div>
            }
        })
        .collect_view();

    view! {
        <aside class="sidebar" aria-hidden=move || prefs.sidebar_collapsed().to_string()>
            <div class="sidebar-inner">
                <a class="brand" href="/">
                    <Logo />
                    <span>"Kesteral"</span>
                </a>
                <nav class="nav">{groups}</nav>
                <div class="sidebar-foot">
                    <button class="foot-link" on:click=move |_| open_data_folder()>
                        <Icon name=IconName::Folder small=true />
                        <span>"Open data folder"</span>
                    </button>
                    <label class="switch-row">
                        <span>"Dark theme"</span>
                        <button
                            class="switch"
                            role="switch"
                            aria-label="Dark theme"
                            aria-checked=move || dark().to_string()
                            on:click=move |_| prefs.toggle_theme()
                        ></button>
                    </label>
                </div>
            </div>
        </aside>
    }
}

fn open_data_folder() {
    leptos::task::spawn_local(async {
        if let Err(e) = crate::api::open_data_folder().await {
            web_sys::console::warn_1(&e.into());
        }
    });
}

#[component]
fn TopBar(search: NodeRef<html::Input>) -> impl IntoView {
    let prefs = use_prefs();
    let location = use_location();
    let page = Memo::new(move |_| location.pathname.with(|p| Page::from_path(p)));
    let crumb = use_crumb();
    let navigate = use_navigate();
    let tip = move || {
        if prefs.sidebar_collapsed() {
            "Show sidebar (Ctrl B)"
        } else {
            "Hide sidebar (Ctrl B)"
        }
    };

    view! {
        <header class="topbar">
            <button
                class="btn icon-only"
                data-tip=tip
                data-tip-side="start"
                aria-label=tip
                on:click=move |_| prefs.toggle_sidebar()
            >
                <Icon name=IconName::Sidebar />
            </button>
            <nav class="crumbs" aria-label="Breadcrumb">
                <span>"Kesteral"</span>
                <span class="sep">"/"</span>
                {move || match crumb.0.get() {
                    Some(extra) => view! {
                        <a href=page.get().href()>{page.get().title()}</a>
                        <span class="sep">"/"</span>
                        <span class="here">{extra}</span>
                    }.into_any(),
                    None => view! { <span class="here">{page.get().title()}</span> }.into_any(),
                }}
            </nav>
            <div class="topbar-right">
                <label class="search">
                    <Icon name=IconName::Search small=true />
                    <input
                        node_ref=search
                        type="search"
                        placeholder="Search people"
                        aria-label="Search people"
                        spellcheck="false"
                        on:keydown=move |e| {
                            if e.key() == "Enter" {
                                let input = event_target::<web_sys::HtmlInputElement>(&e);
                                let text = input.value().trim().to_string();
                                input.set_value("");
                                let _ = input.blur();
                                let q = String::from(js_sys::encode_uri_component(&text));
                                navigate(&format!("/people?q={q}"), Default::default());
                            }
                        }
                    />
                    <span class="kbd">"/"</span>
                </label>
                <span class="avatar" aria-hidden="true">
                    <Icon name=IconName::User />
                </span>
            </div>
        </header>
    }
}
