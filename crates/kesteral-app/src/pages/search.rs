//! Every result for a search, and saved searches.

use kesteral_core::models::{SavedSearch, SearchHit};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};

use super::PageHead;
use crate::api;
use crate::app::{load, show, use_app};
use crate::icons::{Icon, IconName};
use crate::palette::{encode, hit_group, hit_icon, hit_url};
use crate::ui::{Empty, FilterBox, IconButton, Marked, PersonAvatar};

#[component]
pub fn SearchPage() -> impl IntoView {
    let app = use_app();
    let params = use_query_map();
    let navigate = use_navigate();
    let q = Memo::new(move |_| params.with(|p| p.get("q")).unwrap_or_default());
    let typed = RwSignal::new(q.get_untracked());
    Effect::new(move |_| typed.set(q.get()));
    // The address follows what's typed, so Back returns to the same results.
    Effect::new(move |before: Option<String>| {
        let t = typed.get();
        if before.is_some_and(|b| b != t) && t != q.get_untracked() {
            navigate(&format!("/search?q={}", encode(&t)), leptos_router::NavigateOptions { replace: true, scroll: false, ..Default::default() });
        }
        t
    });
    let hits = load(move || api::search(q.get(), 200));
    let saved = load(api::saved_searches);
    let is_saved = move || saved.with(|s| matches!(s, Some(Ok(l)) if l.iter().any(|s| s.query == q.get().trim())));
    view! {
        <PageHead title="Search">
            <FilterBox value=typed hint="Find a name, email, note or file" />
            <button class="btn" disabled=move || q.with(|q| q.trim().is_empty()) || is_saved() on:click=move |_| {
                app.run(api::save_search(String::new(), q.get_untracked()), move |list| { saved.set(Some(Ok(list))); app.say("Search saved") });
            }>
                <Icon name=IconName::Pin small=true />
                {move || if is_saved() { "Saved" } else { "Save search" }}
            </button>
        </PageHead>
        {move || saved.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! { <SavedList list=l on_change=move |l| saved.set(Some(Ok(l))) /> })}
        {show(hits, move |list: Vec<SearchHit>| {
            if list.is_empty() {
                let text = if q.get_untracked().trim().is_empty() { "Type something above to search people, details, notes and files." } else { "Nothing matches. Try fewer letters or another spelling." };
                return view! { <section class="panel"><Empty icon=IconName::Search text=text /></section> }.into_any();
            }
            let mut groups: Vec<(&'static str, Vec<SearchHit>)> = Vec::new();
            for h in list {
                match groups.last_mut() {
                    Some(g) if g.0 == hit_group(h.kind) => g.1.push(h),
                    _ => groups.push((hit_group(h.kind), vec![h])),
                }
            }
            groups.into_iter().map(|(name, hits)| view! {
                <section class="panel">
                    <header class="panel-head"><h2>{name}</h2><span class="muted">{hits.len()}</span></header>
                    <ul class="list">{hits.into_iter().map(|h| view! { <li><HitRow h=h /></li> }).collect_view()}</ul>
                </section>
            }).collect_view().into_any()
        })}
    }
}

#[component]
fn HitRow(h: SearchHit) -> impl IntoView {
    let url = hit_url(&h);
    let person = h.text == h.person_name;
    let sub = if person || h.label.is_empty() { h.label.clone() } else { format!("{} of {}", h.label, h.person_name) };
    view! {
        <a class="row" href=url>
            {if person {
                view! { <PersonAvatar name=h.person_name.clone() photo=h.avatar_sha /> }.into_any()
            } else {
                view! { <span class="row-icon"><Icon name=hit_icon(h.kind) small=true /></span> }.into_any()
            }}
            <span class="row-main">
                <span class="row-title"><Marked text=h.text /></span>
                {(!sub.is_empty()).then(|| view! { <span class="row-sub">{sub}</span> })}
            </span>
        </a>
    }
}

#[component]
fn SavedList(list: Vec<SavedSearch>, on_change: impl Fn(Vec<SavedSearch>) + Send + Sync + 'static) -> impl IntoView {
    let app = use_app();
    let on_change = Callback::new(on_change);
    view! {
        <div class="chips" aria-label="Saved searches">
            {list.into_iter().map(|s| view! {
                <span class="chip">
                    <a href=format!("/search?q={}", encode(&s.query))>{s.name.clone()}</a>
                    <IconButton icon=IconName::Close label=format!("Forget {}", s.name) on_click=move || app.run(api::forget_search(s.id), move |l| on_change.run(l)) />
                </span>
            }).collect_view()}
        </div>
    }
}
