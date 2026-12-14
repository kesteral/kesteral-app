//! People list and the Add person dialog.

use kesteral_core::models::{PersonInput, PersonSummary};
use kesteral_core::time;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;

use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{opt, use_toasts, Empty, ErrorNote, Loading, Modal, PersonAvatar};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Changed,
}

/// Matches name, nickname or tag, ignoring case.
fn matches(p: &PersonSummary, needle: &str) -> bool {
    needle.is_empty()
        || p.name.to_lowercase().contains(needle)
        || p.aka.as_deref().is_some_and(|a| a.to_lowercase().contains(needle))
        || p.tags.iter().any(|t| t.to_lowercase().contains(needle))
}

#[component]
pub fn People() -> impl IntoView {
    let toasts = use_toasts();
    let navigate = use_navigate();
    let query = use_query_map();

    let data = RwSignal::new(None::<Result<Vec<PersonSummary>, String>>);
    let load = move || spawn_local(async move { data.set(Some(api::list_people().await)) });
    load();

    let adding = RwSignal::new(false);
    Effect::new(move |_| {
        if query.read().get("new").is_some() {
            adding.set(true);
        }
    });
    let filter = RwSignal::new(String::new());
    // The top bar search lands here as `?q=`.
    Effect::new(move |_| {
        if let Some(q) = query.read().get("q") {
            filter.set(q);
        }
    });
    let tag = RwSignal::new(String::new());
    let sort = RwSignal::new(Sort::Name);

    let all = move || data.with(|d| d.as_ref().and_then(|r| r.as_ref().ok()).cloned()).unwrap_or_default();
    let all_tags = Memo::new(move |_| {
        let mut tags: Vec<String> = all().into_iter().flat_map(|p| p.tags).collect();
        tags.sort_by_key(|t| t.to_lowercase());
        tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        tags
    });
    let shown = Memo::new(move |_| {
        let needle = filter.get().trim().to_lowercase();
        let tag = tag.get();
        let mut list: Vec<PersonSummary> = all()
            .into_iter()
            .filter(|p| matches(p, &needle))
            .filter(|p| tag.is_empty() || p.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)))
            .collect();
        if sort.get() == Sort::Changed {
            list.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        }
        list
    });

    let toggle_pin = move |id: i64, pinned: bool| {
        spawn_local(async move {
            match api::set_pinned(id, pinned).await {
                Ok(()) => data.update(|d| {
                    if let Some(Ok(list)) = d {
                        if let Some(p) = list.iter_mut().find(|p| p.id == id) {
                            p.pinned = pinned;
                        }
                    }
                }),
                Err(e) => toasts.error(e),
            }
        });
    };

    let close_add = {
        let navigate = navigate.clone();
        move || {
            adding.set(false);
            navigate("/people", NavigateOptions { replace: true, ..Default::default() });
        }
    };

    view! {
        <div class="page-head">
            <h1 class="page-title">"People"</h1>
            <div class="page-actions">
                <button class="btn primary" on:click=move |_| adding.set(true)>
                    <Icon name=IconName::Plus small=true />
                    "Add person"
                </button>
            </div>
        </div>
        {move || data.with(|d| match d {
            Some(Err(e)) => Some(view! { <ErrorNote text=e.clone() /> }),
            _ => None,
        })}
        <div class="toolbar">
            <label class="field-inline grow">
                <Icon name=IconName::Search small=true />
                <input
                    class="bare"
                    type="text"
                    placeholder="Filter by name, nickname or tag"
                    aria-label="Filter people"
                    prop:value=move || filter.get()
                    on:input=move |e| filter.set(event_target_value(&e))
                />
            </label>
            <select class="select" aria-label="Tag" on:change=move |e| tag.set(event_target_value(&e))>
                <option value="" selected=move || tag.with(String::is_empty)>"All tags"</option>
                {move || all_tags.get().into_iter().map(|t| {
                    let sel = t.clone();
                    view! { <option value=t.clone() selected=move || tag.get() == sel>{t.clone()}</option> }
                }).collect_view()}
            </select>
            <select
                class="select"
                aria-label="Sort"
                on:change=move |e| sort.set(if event_target_value(&e) == "changed" { Sort::Changed } else { Sort::Name })
            >
                <option value="name">"Sort by name"</option>
                <option value="changed">"Recently changed"</option>
            </select>
        </div>
        <section class="panel">
            {move || {
                if data.with(Option::is_none) {
                    return view! { <Loading rows=6 /> }.into_any();
                }
                let list = shown.get();
                if list.is_empty() {
                    let text = if all().is_empty() {
                        "No people yet. Choose Add person to start a profile."
                    } else {
                        "Nobody matches. Try a different name or tag."
                    };
                    return view! { <Empty icon=IconName::People text=text /> }.into_any();
                }
                let now = js_sys::Date::now() as i64;
                view! {
                    <div class="table">
                        <div class="thead">
                            <span>"Name"</span>
                            <span>"Tags"</span>
                            <span class="num">"Details"</span>
                            <span class="num">"Files"</span>
                            <span>"Changed"</span>
                            <span></span>
                        </div>
                        {list.into_iter().map(|p| view! { <PersonRow p=p now=now on_pin=toggle_pin /> }).collect_view()}
                    </div>
                }.into_any()
            }}
        </section>
        <Show when=move || adding.get()>
            <AddPersonDialog on_close=close_add.clone() />
        </Show>
    }
}

#[component]
fn PersonRow(p: PersonSummary, now: i64, on_pin: impl Fn(i64, bool) + Copy + Send + Sync + 'static) -> impl IntoView {
    let navigate = use_navigate();
    let href = format!("/people/{}", p.id);
    let open = {
        let href = href.clone();
        move || navigate(&href, Default::default())
    };
    let open_key = open.clone();
    let id = p.id;
    let pinned = p.pinned;
    let sub = if p.is_empty { Some("Empty profile".to_string()) } else { p.aka.clone() };
    let pin_tip = if pinned { "Unpin" } else { "Pin" };
    view! {
        <div
            class="trow"
            role="link"
            tabindex="0"
            on:click=move |_| open()
            on:keydown=move |e| if e.key() == "Enter" { open_key() }
        >
            <span class="cell-person">
                <PersonAvatar name=p.name.clone() photo=p.avatar_sha.clone() />
                <span class="row-main">
                    <div class="row-title">{p.name.clone()}</div>
                    {sub.map(|s| view! { <div class="row-sub">{s}</div> })}
                </span>
            </span>
            <span class="cell-tags">
                {p.tags.into_iter().map(|t| view! { <span class="tag">{t}</span> }).collect_view()}
            </span>
            <span class="num muted">{p.details}</span>
            <span class="num muted">{p.files}</span>
            <span class="muted small">{time::relative(now, p.updated_at)}</span>
            <span class="cell-end">
                <button
                    class="btn icon-only pin"
                    class:on=pinned
                    aria-label=pin_tip
                    data-tip=pin_tip
                    on:click=move |e| {
                        e.stop_propagation();
                        on_pin(id, !pinned);
                    }
                >
                    <Icon name=IconName::Pin small=true />
                </button>
            </span>
        </div>
    }
}

#[component]
pub fn AddPersonDialog(#[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let toasts = use_toasts();
    let navigate = use_navigate();
    let name = RwSignal::new(String::new());
    let aka = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        if busy.get_untracked() || name.with_untracked(|n| n.trim().is_empty()) {
            return;
        }
        busy.set(true);
        let input = PersonInput {
            name: name.get_untracked(),
            aka: opt(aka.get_untracked()),
            summary: String::new(),
        };
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::create_person(&input).await {
                Ok(p) => {
                    toasts.show(format!("Added {}", p.name));
                    navigate(&format!("/people/{}", p.id), Default::default());
                }
                Err(e) => {
                    toasts.error(e);
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Modal title="Add person".to_string() on_close=on_close>
            <form on:submit=submit>
                <div class="modal-body form">
                    <label class="field">
                        <span class="field-label">"Name"</span>
                        <input
                            class="input"
                            type="text"
                            autofocus
                            required
                            placeholder="Full name or best guess"
                            prop:value=move || name.get()
                            on:input=move |e| name.set(event_target_value(&e))
                        />
                    </label>
                    <label class="field">
                        <span class="field-label">"Also known as"</span>
                        <input
                            class="input"
                            type="text"
                            placeholder="Nicknames, other spellings"
                            prop:value=move || aka.get()
                            on:input=move |e| aka.set(event_target_value(&e))
                        />
                    </label>
                </div>
                <footer class="modal-foot">
                    <button type="button" class="btn" on:click=move |_| on_close.run(())>"Cancel"</button>
                    <button
                        type="submit"
                        class="btn primary"
                        disabled=move || busy.get() || name.with(|n| n.trim().is_empty())
                    >
                        "Add person"
                    </button>
                </footer>
            </form>
        </Modal>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, aka: Option<&str>, tags: &[&str]) -> PersonSummary {
        PersonSummary {
            id: 1,
            name: name.into(),
            aka: aka.map(Into::into),
            is_empty: false,
            pinned: false,
            avatar_sha: None,
            tags: tags.iter().map(|t| t.to_string()).collect(),
            details: 0,
            files: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn filter_matches_name_nickname_and_tags() {
        let p = person("Mara Lind", Some("ml_88"), &["Oslo"]);
        assert!(matches(&p, ""));
        assert!(matches(&p, "lind"));
        assert!(matches(&p, "ml_"));
        assert!(matches(&p, "oslo"));
        assert!(!matches(&p, "bergen"));
    }
}
