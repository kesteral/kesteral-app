//! Accounts tab: accounts grouped by site. Groups fold away and stay folded while the app runs.

use std::cell::RefCell;
use std::collections::HashSet;

use kesteral_core::models::{DataPoint, PointInput, PointKind};
use kesteral_core::{fuzzy, sites};
use leptos::prelude::*;

use super::details::{add, PointItem};
use super::form::{already_there, PointForm};
use super::{reveal, target, use_open};
use crate::app::use_app;
use crate::icons::{Icon, IconName};
use crate::ui::{Empty, FilterBox, IconButton};

thread_local! {
    static FOLDED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Accounts split into one group per site, in the order given. Case doesn't matter.
fn by_site(list: Vec<DataPoint>) -> Vec<(String, Vec<DataPoint>)> {
    let mut groups: Vec<(String, Vec<DataPoint>)> = Vec::new();
    for d in list {
        let name = d.label.as_deref().map(str::trim).filter(|l| !l.is_empty()).unwrap_or(sites::OTHER.name).to_string();
        match groups.iter_mut().find(|g| g.0.eq_ignore_ascii_case(&name)) {
            Some(g) => g.1.push(d),
            None => groups.push((name, vec![d])),
        }
    }
    groups
}

#[component]
pub fn Accounts() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let filter = RwSignal::new(String::new());
    // The site a new account is for; empty for any.
    let adding = RwSignal::new(None::<String>);
    let editing = RwSignal::new(None::<i64>);
    if let Some(id) = target() {
        reveal(format!("point-{id}"));
    }
    let any = Memo::new(move |_| open.points.with(|p| p.iter().any(|d| d.kind == PointKind::Account)));
    let groups = Memo::new(move |_| {
        let mut list: Vec<DataPoint> = open.points.with(|p| p.iter().filter(|d| d.kind == PointKind::Account).cloned().collect());
        let q = filter.get();
        if q.trim().is_empty() {
            list.sort_by_key(|d| d.label.clone().unwrap_or_default().to_lowercase());
        } else {
            list = fuzzy::rank(&q, list, |d| std::iter::once(d.value.as_str()).chain(d.label.as_deref()).chain(d.extra.get("display_name").map(String::as_str)).collect());
        }
        by_site(list)
    });
    view! {
        <div class="stack">
            <div class="toolbar">
                <Show when=move || any.get()><FilterBox value=filter hint="Filter accounts" /></Show>
                <span class="spacer"></span>
                <button class="btn primary" on:click=move |_| adding.set(Some(String::new()))><Icon name=IconName::Plus small=true />"Add account"</button>
            </div>
            {move || adding.get().map(|site| view! {
                <section class="panel">
                    <PointForm kind=PointKind::Account site=site on_cancel=move || adding.set(None) on_save=Callback::new(move |i: PointInput| {
                        if open.points.with_untracked(|p| already_there(p, &i)) {
                            app.error("That account is already on this profile.");
                            return;
                        }
                        add(app, open, vec![i], move || adding.set(None))
                    }) />
                </section>
            })}
            {move || {
                let list = groups.get();
                if list.is_empty() {
                    let (icon, text) = if any.get() { (IconName::Search, "Nothing matches. Try another word.") } else { (IconName::Globe, "No accounts yet. Add one, or find them with User search.") };
                    return view! { <section class="panel"><Empty icon=icon text=text /></section> }.into_any();
                }
                list.into_iter().map(|(name, mine)| {
                    let key = name.to_lowercase();
                    let folded = RwSignal::new(FOLDED.with_borrow(|f| f.contains(&key)));
                    let toggle = move |_| {
                        folded.update(|f| *f = !*f);
                        FOLDED.with_borrow_mut(|f| if folded.get_untracked() { f.insert(key.clone()); } else { f.remove(&key); });
                    };
                    let (n, site) = (mine.len(), name.clone());
                    view! {
                        <section class="panel">
                            <header class="panel-head">
                                <button class="fold" aria-expanded=move || (!folded.get()).to_string() on:click=toggle>
                                    <Icon name=IconName::Chevron small=true /><h2>{name.clone()}</h2><span class="n">{n}</span>
                                </button>
                                <IconButton icon=IconName::Plus label=format!("Add {name} account") side="end" on_click=move || adding.set(Some(site.clone())) />
                            </header>
                            <div hidden=move || folded.get()>{mine.into_iter().map(|d| view! { <PointItem d=d editing=editing /> }).collect_view()}</div>
                        </section>
                    }
                }).collect_view().into_any()
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::point;
    use super::*;

    #[test]
    fn groups_ignore_case_and_name_the_unknown() {
        let on = |id, site: Option<&str>| DataPoint { label: site.map(str::to_string), ..point(id, PointKind::Account, "u") };
        let g = by_site(vec![on(1, Some("Discord")), on(2, Some("Steam")), on(3, Some("discord ")), on(4, None), on(5, Some(" "))]);
        let ids: Vec<(String, Vec<i64>)> = g.into_iter().map(|(n, l)| (n, l.iter().map(|d| d.id).collect())).collect();
        assert_eq!(ids, [("Discord".into(), vec![1, 3]), ("Steam".into(), vec![2]), (sites::OTHER.name.into(), vec![4, 5])]);
    }
}
