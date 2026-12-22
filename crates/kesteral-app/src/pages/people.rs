//! People: a list or cards, filtered and sorted, with actions for several people at once.

use std::collections::BTreeSet;

use kesteral_core::models::{count, ExportFormat, PeopleView, PersonInput, PersonSummary};
use kesteral_core::{fuzzy, time};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};

use super::dashboard::contents;
use super::PageHead;
use crate::app::{load, show, use_app};
use crate::icons::{Icon, IconName};
use crate::prefs::use_prefs;
use crate::ui::{opt, ConfirmDialog, Empty, Field, FilterBox, IconButton, Modal, PersonAvatar, VirtualList};
use crate::{api, dom};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Name,
    Changed,
    Connected,
    Fullest,
}

const SORTS: [(Sort, &str); 4] =
    [(Sort::Name, "Name"), (Sort::Changed, "Last changed"), (Sort::Connected, "Most connections"), (Sort::Fullest, "Most details")];

/// The people to show, in order. Typing ranks by match; otherwise the chosen order applies.
fn arrange(all: &[PersonSummary], q: &str, tag: Option<&str>, sort: Sort) -> Vec<PersonSummary> {
    let mut list: Vec<PersonSummary> = all.iter().filter(|p| tag.is_none_or(|t| p.tags.iter().any(|x| x == t))).cloned().collect();
    if !q.trim().is_empty() {
        return fuzzy::rank(q, list, |p| {
            std::iter::once(p.name.as_str()).chain(p.aka.as_deref()).chain(p.tags.iter().map(String::as_str)).collect()
        });
    }
    match sort {
        // Already sorted by name.
        Sort::Name => {}
        Sort::Changed => list.sort_by_key(|p| std::cmp::Reverse(p.updated_at)),
        Sort::Connected => list.sort_by_key(|p| std::cmp::Reverse(p.connections)),
        Sort::Fullest => list.sort_by_key(|p| std::cmp::Reverse(p.details)),
    }
    list
}

#[component]
pub fn People() -> impl IntoView {
    let prefs = use_prefs();
    let query = use_query_map();
    let navigate = use_navigate();
    let people = load(api::list_people);
    let filter = RwSignal::new(query.with_untracked(|q| q.get("q")).unwrap_or_default());
    let tag = RwSignal::new(None::<String>);
    let sort = RwSignal::new(Sort::Name);
    let picked = RwSignal::new(BTreeSet::<i64>::new());
    let adding = move || query.with(|q| q.get("new").is_some());
    let first_name = move || query.with_untracked(|q| q.get("name")).unwrap_or_default();
    let close_add = Callback::new(move |()| navigate("/people", leptos_router::NavigateOptions { replace: true, ..Default::default() }));
    let cards = move || prefs.with(|s| s.people_view == PeopleView::Cards);

    let all = Memo::new(move |_| people.get().and_then(Result::ok).unwrap_or_default());
    let shown = Memo::new(move |_| all.with(|a| arrange(a, &filter.read(), tag.read().as_deref(), sort.get())));
    let tags = Memo::new(move |_| {
        let mut n = std::collections::BTreeMap::<String, usize>::new();
        all.with(|a| a.iter().flat_map(|p| p.tags.iter()).for_each(|t| *n.entry(t.clone()).or_default() += 1));
        n.into_iter().collect::<Vec<_>>()
    });

    view! {
        <PageHead title="People">
            <FilterBox value=filter hint="Filter by name or tag" />
            <label class="select">
                <span class="visually-hidden">"Sort by"</span>
                <select on:change=move |e| { if let Ok(i) = event_target_value(&e).parse::<usize>() { sort.set(SORTS[i].0) } }>
                    {SORTS.iter().enumerate().map(|(i, s)| view! { <option value=i.to_string()>{s.1}</option> }).collect_view()}
                </select>
                <Icon name=IconName::Chevron small=true />
            </label>
            <div class="btn-pair">
                <IconButton icon=IconName::List label="Show as a list" pressed=Signal::derive(move || !cards()) on_click=move || prefs.update(|s| s.people_view = PeopleView::List) />
                <IconButton icon=IconName::Grid label="Show as cards" pressed=Signal::derive(cards) on_click=move || prefs.update(|s| s.people_view = PeopleView::Cards) />
            </div>
            <a class="btn primary" href="/people?new=1"><Icon name=IconName::Plus small=true />"Add person"</a>
        </PageHead>
        <Show when=move || !tags.with(Vec::is_empty)>
            <div class="chips" role="group" aria-label="Filter by tag">
                {move || tags.get().into_iter().map(|(t, n)| {
                    let (a, b) = (t.clone(), t.clone());
                    view! {
                        <button class="tag" aria-pressed=move || (tag.read().as_deref() == Some(a.as_str())).to_string() on:click=move |_| {
                            tag.update(|x| *x = if x.as_deref() == Some(b.as_str()) { None } else { Some(b.clone()) });
                        }>{t}<span class="n">{n}</span></button>
                    }
                }).collect_view()}
            </div>
        </Show>
        {show(people, move |list: Vec<PersonSummary>| {
            if list.is_empty() {
                return view! {
                    <section class="panel">
                        <Empty icon=IconName::People text="No one here yet. Add the first person you're researching.">
                            <a class="btn primary" href="/people?new=1"><Icon name=IconName::Plus small=true />"Add person"</a>
                        </Empty>
                    </section>
                }.into_any();
            }
            view! {
                <Show when=move || !shown.with(Vec::is_empty) fallback=|| view! {
                    <section class="panel"><Empty icon=IconName::Search text="No one matches. Try another name or clear the tag." /></section>
                }>
                    {move || if cards() {
                        view! { <VirtualList items=shown height=176.0 min_width=210.0 render=move |p| view! { <Card p=p picked=picked /> } /> }.into_any()
                    } else {
                        view! {
                            <section class="panel">
                                <VirtualList items=shown height=53.0 render=move |p| view! { <Line p=p picked=picked /> } />
                            </section>
                        }.into_any()
                    }}
                </Show>
            }.into_any()
        })}
        <Show when=move || !picked.with(BTreeSet::is_empty)>
            <Several picked=picked shown=shown />
        </Show>
        <Show when=adding>
            <AddPerson name=first_name() everyone=all on_close=close_add />
        </Show>
    }
}

#[component]
fn Pick(id: i64, name: String, picked: RwSignal<BTreeSet<i64>>) -> impl IntoView {
    view! {
        <label class="pick">
            <input type="checkbox" aria-label=format!("Select {name}") prop:checked=move || picked.with(|p| p.contains(&id))
                on:change=move |_| picked.update(|p| if !p.remove(&id) { p.insert(id); }) />
        </label>
    }
}

#[component]
fn Line(p: PersonSummary, picked: RwSignal<BTreeSet<i64>>) -> impl IntoView {
    let id = p.id;
    let facts = contents(&p);
    view! {
        <div class="row person" class:picked=move || picked.with(|s| s.contains(&id))>
            <Pick id=id name=p.name.clone() picked=picked />
            <a class="person-link" href=format!("/people/{id}")>
                <PersonAvatar name=p.name.clone() photo=p.avatar_sha />
                <span class="row-main">
                    <span class="row-title">{p.name}{p.pinned.then(|| view! { <Icon name=IconName::Pin small=true /> })}</span>
                    {p.aka.map(|a| view! { <span class="row-sub">{a}</span> })}
                </span>
                <span class="tags">{p.tags.into_iter().take(3).map(|t| view! { <span class="tag">{t}</span> }).collect_view()}</span>
                <span class="person-facts">{facts}</span>
                <span class="person-when">{time::relative(dom::now_ms(), p.updated_at)}</span>
            </a>
        </div>
    }
}

#[component]
fn Card(p: PersonSummary, picked: RwSignal<BTreeSet<i64>>) -> impl IntoView {
    let id = p.id;
    let facts = contents(&p);
    view! {
        <div class="card" class:picked=move || picked.with(|s| s.contains(&id))>
            <Pick id=id name=p.name.clone() picked=picked />
            <a href=format!("/people/{id}")>
                <PersonAvatar name=p.name.clone() photo=p.avatar_sha size="lg" />
                <span class="row-title">{p.name}{p.pinned.then(|| view! { <Icon name=IconName::Pin small=true /> })}</span>
                <span class="row-sub">{facts}</span>
                <span class="tags">{p.tags.into_iter().take(2).map(|t| view! { <span class="tag">{t}</span> }).collect_view()}</span>
            </a>
        </div>
    }
}

/// The bar for acting on everyone selected.
#[component]
fn Several(picked: RwSignal<BTreeSet<i64>>, shown: Memo<Vec<PersonSummary>>) -> impl IntoView {
    let app = use_app();
    let tag = RwSignal::new(String::new());
    let deleting = RwSignal::new(false);
    let ids = move || picked.with_untracked(|p| p.iter().copied().collect::<Vec<i64>>());
    let people = move || count(picked.with(BTreeSet::len) as i64, "person", "people");
    let done = move |text: String| {
        app.say(text);
        picked.set(BTreeSet::new());
        app.refresh();
    };
    view! {
        <div class="several" role="toolbar" aria-label="Selected people">
            <strong>{move || format!("{} selected", people())}</strong>
            <button class="link-btn" on:click=move |_| picked.set(shown.with_untracked(|s| s.iter().map(|p| p.id).collect()))>"Select all shown"</button>
            <span class="spacer"></span>
            <form on:submit=move |e| {
                e.prevent_default();
                let t = tag.get_untracked();
                let text = format!("Tagged {}", people());
                app.run(api::add_tag(ids(), t), move |()| done(text));
            }>
                <input class="input" type="text" placeholder="Tag to add" aria-label="Tag to add" prop:value=move || tag.get() on:input=move |e| tag.set(event_target_value(&e)) />
                <button class="btn"><Icon name=IconName::Tag small=true />"Add tag"</button>
            </form>
            <button class="btn" on:click=move |_| { let text = format!("Pinned {}", people()); app.run(api::set_pinned(ids(), true), move |()| done(text)) }>
                <Icon name=IconName::Pin small=true />"Pin"
            </button>
            <button class="btn" on:click=move |_| app.run(api::export_people(ExportFormat::Csv, ids()), move |saved| if saved { app.say("Exported") })>
                <Icon name=IconName::Save small=true />"Export"
            </button>
            <button class="btn" on:click=move |_| deleting.set(true)><Icon name=IconName::Trash small=true />"Delete"</button>
            <IconButton icon=IconName::Close label="Clear selection" on_click=move || picked.set(BTreeSet::new()) side="end" />
        </div>
        <Show when=move || deleting.get()>
            <ConfirmDialog
                title=format!("Delete {}?", people())
                text="Their details, notes, files and connections go too. You can get them back from Recently deleted for 30 days."
                confirm="Delete"
                on_cancel=move || deleting.set(false)
                on_confirm=move || {
                    deleting.set(false);
                    let text = format!("Deleted {}", people());
                    app.run(api::delete_people(ids()), move |trash| {
                        app.deleted(text, trash);
                        picked.set(BTreeSet::new());
                        app.refresh();
                    });
                }
            />
        </Show>
    }
}

/// Adds someone, and points out if they might be here already.
#[component]
fn AddPerson(name: String, everyone: Memo<Vec<PersonSummary>>, on_close: Callback<()>) -> impl IntoView {
    let app = use_app();
    let navigate = use_navigate();
    let name = RwSignal::new(name);
    let aka = RwSignal::new(String::new());
    let summary = RwSignal::new(String::new());
    let alike = move || {
        let q = fuzzy::norm(&name.read());
        everyone.with(|e| e.iter().find(|p| q.len() >= 3 && fuzzy::norm(&p.name) == q).cloned())
    };
    view! {
        <Modal title="Add person" on_close=on_close>
            <form on:submit=move |e| {
                e.prevent_default();
                let navigate = navigate.clone();
                let input = PersonInput { name: name.get_untracked(), aka: opt(aka.get_untracked()), summary: summary.get_untracked() };
                app.run(api::create_person(input), move |p| navigate(&format!("/people/{}", p.id), leptos_router::NavigateOptions { replace: true, ..Default::default() }));
            }>
                <div class="modal-body form">
                    <Field label="Name".to_string() value=name focus=true />
                    {move || alike().map(|p| view! {
                        <a class="notice" href=format!("/people/{}", p.id)>
                            <PersonAvatar name=p.name.clone() photo=p.avatar_sha size="xs" />
                            {format!("{} is already here. Open their profile?", p.name)}
                        </a>
                    })}
                    <Field label="Also known as".to_string() value=aka hint="Nicknames, other spellings".to_string() />
                    <label class="field">
                        <span class="field-label">"Summary"</span>
                        <textarea class="input" rows="3" placeholder="Who they are, in a few lines" prop:value=move || summary.get() on:input=move |e| summary.set(event_target_value(&e))></textarea>
                    </label>
                </div>
                <footer class="modal-foot">
                    <button type="button" class="btn" on:click=move |_| on_close.run(())>"Cancel"</button>
                    <button class="btn primary" disabled=move || name.read().trim().is_empty()>"Add person"</button>
                </footer>
            </form>
        </Modal>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_sorts() {
        let p = |id, name: &str, tags: &[&str], connections| PersonSummary {
            id,
            name: name.into(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            connections,
            updated_at: 10 - id,
            ..Default::default()
        };
        let all = [p(1, "Ana", &["oslo"], 1), p(2, "Bo", &[], 5), p(3, "Cy", &["oslo"], 9)];
        let ids = |q: &str, tag, sort| arrange(&all, q, tag, sort).iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids("", None, Sort::Name), [1, 2, 3]);
        assert_eq!(ids("", None, Sort::Connected), [3, 2, 1]);
        assert_eq!(ids("", Some("oslo"), Sort::Changed), [1, 3]);
        assert_eq!(ids("bo", None, Sort::Name), [2]);
        assert_eq!(ids("oslo", None, Sort::Name), [1, 3], "tags count too");
    }
}
