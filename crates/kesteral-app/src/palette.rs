//! Ctrl+K or `/`: search everything, jump to a page, or do something.

use std::time::Duration;

use kesteral_core::models::{HitKind, PersonSummary, SavedSearch, SearchHit};
use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

use crate::app::{load, use_app};
use crate::icons::{Icon, IconName};
use crate::nav::Page;
use crate::prefs::use_prefs;
use crate::ui::{Marked, PersonAvatar};
use crate::{api, dom};

#[derive(Clone, PartialEq)]
enum Go {
    To(String),
    ToggleTheme,
    ToggleSidebar,
    BackUp,
    SaveSearch(String),
}

#[derive(Clone, PartialEq)]
struct Row {
    group: &'static str,
    text: String,
    hint: String,
    /// A person to show with their photo; otherwise the icon.
    person: Option<(String, Option<String>)>,
    icon: IconName,
    go: Go,
}

/// Where a search result leads.
pub fn hit_url(h: &SearchHit) -> String {
    match h.kind {
        HitKind::Person => format!("/people/{}", h.person_id),
        _ => format!("/people/{}?tab={}&at={}", h.person_id, h.tab, h.id),
    }
}

pub fn hit_icon(kind: HitKind) -> IconName {
    match kind {
        HitKind::Person => IconName::User,
        HitKind::Detail => IconName::Info,
        HitKind::Note => IconName::Note,
        HitKind::File => IconName::File,
    }
}

pub fn hit_group(kind: HitKind) -> &'static str {
    match kind {
        HitKind::Person => "People",
        HitKind::Detail => "Details",
        HitKind::Note => "Notes",
        HitKind::File => "Files",
    }
}

pub fn encode(q: &str) -> String {
    js_sys::encode_uri_component(q).into()
}

fn action(text: &str, icon: IconName, go: Go) -> Row {
    Row { group: "Do something", text: text.into(), hint: String::new(), person: None, icon, go }
}

fn actions() -> Vec<Row> {
    let mut rows = vec![
        action("Add person", IconName::Plus, Go::To("/people?new=1".into())),
        action("Back up now", IconName::Save, Go::BackUp),
        Row { hint: "Ctrl Shift L".into(), ..action("Switch between dark and light", IconName::Settings, Go::ToggleTheme) },
        Row { hint: "Ctrl B".into(), ..action("Show or hide the sidebar", IconName::Sidebar, Go::ToggleSidebar) },
    ];
    rows.extend(Page::ALL.into_iter().filter(|p| *p != Page::Search).map(|p| Row {
        group: "Go to",
        ..action(p.title(), p.icon(), Go::To(p.href().into()))
    }));
    rows
}

fn build(q: &str, hits: &[SearchHit], people: &[PersonSummary], saved: &[SavedSearch]) -> Vec<Row> {
    if q.is_empty() {
        let mut recent: Vec<&PersonSummary> = people.iter().collect();
        recent.sort_by_key(|p| std::cmp::Reverse(p.updated_at));
        let recent = recent.into_iter().take(6).map(|p| Row {
            group: "Recent people",
            text: p.name.clone(),
            hint: p.aka.clone().unwrap_or_default(),
            person: Some((p.name.clone(), p.avatar_sha.clone())),
            icon: IconName::User,
            go: Go::To(format!("/people/{}", p.id)),
        });
        let saved = saved.iter().map(|s| Row {
            group: "Saved searches",
            text: s.name.clone(),
            hint: if s.name == s.query { String::new() } else { s.query.clone() },
            person: None,
            icon: IconName::Search,
            go: Go::To(format!("/search?q={}", encode(&s.query))),
        });
        return recent.chain(saved).chain(actions()).collect();
    }
    let mut rows: Vec<Row> = hits
        .iter()
        .map(|h| {
            let is_person = h.kind == HitKind::Person;
            Row {
                group: hit_group(h.kind),
                text: h.text.clone(),
                hint: match (is_person, h.label.is_empty()) {
                    (true, _) => h.label.clone(),
                    (_, true) => h.person_name.clone(),
                    _ => format!("{} · {}", h.label, h.person_name),
                },
                person: is_person.then(|| (h.person_name.clone(), h.avatar_sha.clone())),
                icon: hit_icon(h.kind),
                go: Go::To(hit_url(h)),
            }
        })
        .collect();
    rows.extend(kesteral_core::fuzzy::rank(q, actions(), |r| vec![r.text.as_str()]).into_iter().take(4));
    let more = |text: String, icon, go| Row { group: "More", ..action(&text, icon, go) };
    rows.push(more(format!("Show all results for \"{q}\""), IconName::Search, Go::To(format!("/search?q={}", encode(q)))));
    rows.push(more("Save this search".into(), IconName::Pin, Go::SaveSearch(q.into())));
    rows.push(more(format!("Add \"{q}\" as a new person"), IconName::Plus, Go::To(format!("/people?new=1&name={}", encode(q)))));
    rows
}

#[component]
pub fn Palette() -> impl IntoView {
    let app = use_app();
    let prefs = use_prefs();
    let navigate = use_navigate();
    let typed = RwSignal::new(String::new());
    let query = RwSignal::new(String::new());
    let active = RwSignal::new(0usize);
    let root = NodeRef::<html::Div>::new();
    dom::hold_focus(root);

    let people = load(api::list_people);
    let saved = load(api::saved_searches);
    let hits = load(move || {
        let q = query.get();
        async move { if q.is_empty() { Ok(Vec::new()) } else { api::search(q, 6).await } }
    });
    let rows = Memo::new(move |_| {
        let list = |d: Option<Result<Vec<SearchHit>, String>>| d.and_then(Result::ok).unwrap_or_default();
        people.with(|p| saved.with(|s| {
            let p = p.as_ref().and_then(|r| r.as_ref().ok()).map_or(&[][..], Vec::as_slice);
            let s = s.as_ref().and_then(|r| r.as_ref().ok()).map_or(&[][..], Vec::as_slice);
            build(query.read().trim(), &list(hits.get()), p, s)
        }))
    });

    // Waits for a short pause in typing before searching.
    let timer = StoredValue::new(None::<TimeoutHandle>);
    let on_type = move |v: String| {
        typed.set(v);
        if let Some(t) = timer.get_value() {
            t.clear();
        }
        let run = move || {
            if let Some(v) = typed.try_get_untracked() {
                query.set(v.trim().to_string());
                active.set(0);
            }
        };
        timer.set_value(set_timeout_with_handle(run, Duration::from_millis(70)).ok());
    };

    let close = move || app.palette.set(false);
    let go = Callback::new(move |go: Go| {
        close();
        match go {
            Go::To(url) => navigate(&url, Default::default()),
            Go::ToggleTheme => prefs.toggle_theme(),
            Go::ToggleSidebar => prefs.toggle_sidebar(),
            Go::BackUp => {
                app.say("Backing up…");
                app.run(api::create_backup(false), move |_| { app.say("Backed up"); app.refresh() });
            }
            Go::SaveSearch(q) => app.run(api::save_search(String::new(), q), move |_| { app.say("Search saved"); app.refresh() }),
        }
    });
    let on_key = move |e: web_sys::KeyboardEvent| {
        let n = rows.with_untracked(Vec::len).max(1);
        match e.key().as_str() {
            "ArrowDown" => { e.prevent_default(); active.update(|a| *a = (*a + 1) % n) }
            "ArrowUp" => { e.prevent_default(); active.update(|a| *a = (*a + n - 1) % n) }
            "Enter" => {
                e.prevent_default();
                // Enter right after typing means "show me everything for this".
                let now = typed.get_untracked().trim().to_string();
                if now != query.get_untracked() {
                    go.run(Go::To(format!("/search?q={}", encode(&now))));
                } else if let Some(r) = rows.with_untracked(|r| r.get(active.get_untracked()).cloned()) {
                    go.run(r.go);
                }
            }
            "Escape" => { e.prevent_default(); close() }
            _ => if let Some(el) = root.get_untracked() { dom::trap_tab(&e, &el) }
        }
    };
    Effect::new(move |_| {
        let i = active.get();
        let row = root.get().and_then(|r| r.query_selector(&format!("[data-i='{i}']")).ok().flatten());
        if let Some(el) = row {
            let near = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&near, &"block".into(), &"nearest".into());
            let _ = js_sys::Reflect::get(&el, &"scrollIntoView".into()).map(|f| js_sys::Function::from(f).call1(&el, &near));
        }
    });

    view! {
        <div class="backdrop top" on:mousedown=move |e| if e.target() == e.current_target() { close() }>
            <div class="palette" role="dialog" aria-modal="true" aria-label="Search everything" node_ref=root on:keydown=on_key>
                <label class="palette-input">
                    <Icon name=IconName::Search />
                    <input
                        type="text"
                        data-focus
                        role="combobox"
                        aria-expanded="true"
                        aria-controls="palette-rows"
                        aria-activedescendant=move || format!("palette-{}", active.get())
                        aria-label="Search everything"
                        placeholder="Find a name, email, note, file or action"
                        autocomplete="off"
                        spellcheck="false"
                        prop:value=move || typed.get()
                        on:input=move |e| on_type(event_target_value(&e))
                    />
                    <kbd>"Esc"</kbd>
                </label>
                <div class="palette-rows" id="palette-rows" role="listbox">
                    {move || {
                        let mut last = "";
                        rows.get().into_iter().enumerate().map(|(i, r)| {
                            let head = (r.group != last).then(|| view! { <div class="palette-group" role="presentation">{r.group}</div> });
                            last = r.group;
                            let to = r.go.clone();
                            view! {
                                {head}
                                <div
                                    class="palette-row"
                                    role="option"
                                    id=format!("palette-{i}")
                                    data-i=i.to_string()
                                    aria-selected=move || (active.get() == i).to_string()
                                    on:mousemove=move |_| if active.get_untracked() != i { active.set(i) }
                                    on:click=move |_| go.run(to.clone())
                                >
                                    {match r.person {
                                        Some((name, photo)) => view! { <PersonAvatar name=name photo=photo size="xs" /> }.into_any(),
                                        None => view! { <Icon name=r.icon small=true /> }.into_any(),
                                    }}
                                    <span class="palette-text"><Marked text=r.text /></span>
                                    <span class="palette-hint">{r.hint}</span>
                                </div>
                            }
                        }).collect_view()
                    }}
                </div>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_search_offers_recent_people_and_every_page() {
        let p = |id, at| PersonSummary { id, name: format!("P{id}"), updated_at: at, ..Default::default() };
        let rows = build("", &[], &[p(1, 5), p(2, 9)], &[]);
        assert_eq!(rows[0].text, "P2", "newest first");
        assert!(rows.iter().any(|r| r.go == Go::To("/settings".into())));
        assert!(rows.iter().any(|r| r.go == Go::To("/people?new=1".into())));
    }
}
