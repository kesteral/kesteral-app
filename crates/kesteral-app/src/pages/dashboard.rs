use kesteral_core::models::{ActivityItem, Dashboard as Data, DoubleCheckItem, PersonCard, Stats};
use kesteral_core::time;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api;
use crate::icons::{Icon, IconName};
use crate::nav::Page;
use crate::ui::{initials, Empty, ErrorNote, Loading};

#[component]
pub fn Dashboard() -> impl IntoView {
    let data = RwSignal::new(None::<Result<Data, String>>);
    spawn_local(async move { data.set(Some(api::dashboard().await)) });

    let loaded = move || {
        data.with(|d| d.as_ref().and_then(|r| r.as_ref().ok()).cloned())
            .unwrap_or_default()
    };
    let ready = move || data.with(Option::is_some);
    let error = move || data.with(|d| d.as_ref().and_then(|r| r.as_ref().err()).cloned());

    view! {
        <div class="page-head">
            <h1 class="page-title">"Dashboard"</h1>
            <div class="page-actions">
                <a class="btn primary" href="/people?new=1">
                    <Icon name=IconName::Plus small=true />
                    "Add person"
                </a>
            </div>
        </div>
        {move || error().map(|e| view! { <ErrorNote text=e /> })}
        <StatCards stats=Signal::derive(move || loaded().stats) />
        <div class="grid even">
            <div class="col">
                <RecentActivity items=Signal::derive(move || loaded().recent) ready=Signal::derive(ready) />
                <DoubleCheckList
                    items=Signal::derive(move || loaded().double_check)
                    total=Signal::derive(move || loaded().stats.to_double_check)
                    ready=Signal::derive(ready)
                />
            </div>
            <div class="col">
                <PinnedPeople items=Signal::derive(move || loaded().pinned) ready=Signal::derive(ready) />
                <Shortcuts />
            </div>
        </div>
    }
}

/// Share as a CSS width, e.g. `40%`. Empty totals give an empty bar.
fn percent(part: i64, total: i64) -> String {
    let pct = if total > 0 {
        (part as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    format!("{pct:.1}%")
}

fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[component]
fn StatCards(stats: Signal<Stats>) -> impl IntoView {
    let s = move || stats.get();
    view! {
        <section class="stats">
            <StatCard
                page=Page::People
                label="People"
                value=Signal::derive(move || s().people)
                caption=Signal::derive(move || format!("{} pinned", s().pinned))
            />
            <StatCard
                page=Page::Projects
                label="Projects"
                value=Signal::derive(move || s().projects)
                caption=Signal::derive(move || format!("{} open", s().open_projects))
                bar=Signal::derive(move || Some(percent(s().open_projects, s().projects)))
            />
            <StatCard
                page=Page::Connections
                label="Connections"
                value=Signal::derive(move || s().connections)
                caption=Signal::derive(|| "Between people".to_string())
            />
            <StatCard
                page=Page::Files
                label="Files"
                value=Signal::derive(move || s().files)
                caption=Signal::derive(|| "Photos and documents".to_string())
            />
            <StatCard
                page=Page::DoubleCheck
                label="Double-check these"
                value=Signal::derive(move || s().to_double_check)
                caption=Signal::derive(move || format!("of {}", count(s().data_points, "detail", "details")))
                bar=Signal::derive(move || Some(percent(s().to_double_check, s().data_points)))
            />
        </section>
    }
}

#[component]
fn StatCard(
    page: Page,
    label: &'static str,
    value: Signal<i64>,
    caption: Signal<String>,
    #[prop(optional)] bar: Option<Signal<Option<String>>>,
) -> impl IntoView {
    let body = view! {
        <span class="stat-label">{label}</span>
        <span class="stat-value">{move || value.get()}</span>
        <span class="stat-caption">{move || caption.get()}</span>
        {bar.map(|b| view! {
            <div class="bar" aria-hidden="true">
                <span style:width=move || b.get().unwrap_or_default()></span>
            </div>
        })}
    };
    // Cards for pages that aren't built yet show their count but don't link anywhere.
    if page.is_built() {
        view! { <a class="stat" href=page.href()>{body}</a> }.into_any()
    } else {
        view! { <div class="stat">{body}</div> }.into_any()
    }
}

fn activity_icon(item: &ActivityItem) -> IconName {
    match item.action.as_str() {
        "created" | "added" => IconName::Plus,
        "deleted" | "removed" => IconName::Trash,
        "pinned" => IconName::Pin,
        _ => match item.target_kind.as_str() {
            "file" => IconName::File,
            "connection" => IconName::Connections,
            "project" => IconName::Folder,
            _ => IconName::Pencil,
        },
    }
}

#[component]
fn RecentActivity(items: Signal<Vec<ActivityItem>>, ready: Signal<bool>) -> impl IntoView {
    view! {
        <section class="panel">
            <header class="panel-head">
                <h2 class="panel-title">"Recent activity"</h2>
                {Page::ChangeLog.is_built().then(|| view! {
                    <a class="panel-link" href=Page::ChangeLog.href()>"See change log"</a>
                })}
            </header>
            {move || {
                let list = items.get();
                if !ready.get() {
                    view! { <Loading /> }.into_any()
                } else if list.is_empty() {
                    view! {
                        <Empty icon=IconName::History text="Nothing here yet. Add a person and your changes will show up here." compact=true />
                    }
                        .into_any()
                } else {
                    let now = js_sys::Date::now() as i64;
                    view! {
                        <ul class="list">
                            {list
                                .into_iter()
                                .map(|item| {
                                    let icon = activity_icon(&item);
                                    view! {
                                        <li class="row">
                                            <span class="row-icon"><Icon name=icon small=true /></span>
                                            <span class="row-main row-title">{item.summary}</span>
                                            <time class="row-end">{time::relative(now, item.at)}</time>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

#[component]
fn DoubleCheckList(
    items: Signal<Vec<DoubleCheckItem>>,
    total: Signal<i64>,
    ready: Signal<bool>,
) -> impl IntoView {
    view! {
        <section class="panel">
            <header class="panel-head">
                <h2 class="panel-title">"Double-check these"</h2>
                {move || (total.get() > 0).then(|| view! {
                    <a class="panel-link" href=Page::DoubleCheck.href()>{format!("See all {}", total.get())}</a>
                })}
            </header>
            {move || {
                let list = items.get();
                if !ready.get() {
                    view! { <Loading /> }.into_any()
                } else if list.is_empty() {
                    view! {
                        <Empty icon=IconName::Alert text="All clear. Anything you rate Not sure will wait here for a second look." compact=true />
                    }
                        .into_any()
                } else {
                    view! {
                        <ul class="list">
                            {list.into_iter().map(|item| view! { <DoubleCheckRow item=item /> }).collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

#[component]
pub(crate) fn DoubleCheckRow(item: DoubleCheckItem) -> impl IntoView {
    let kind = item
        .label
        .clone()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| item.kind.label().to_string());
    let mut sub = vec![item.person_name.clone()];
    if let Some(src) = item.source.filter(|s| !s.is_empty()) {
        sub.push(format!("Where I found it: {src}"));
    }
    if let Some(date) = item.found_on.filter(|s| !s.is_empty()) {
        sub.push(format!("Found on {date}"));
    }
    view! {
        <li>
            <a class="row" href=format!("/people/{}", item.person_id)>
                <span class="tag">{kind}</span>
                <span class="row-main">
                    <div class="row-title mono">{item.value}</div>
                    <div class="row-sub">{sub.join(" · ")}</div>
                </span>
                <span class="tag warn">{kesteral_core::models::Confidence::Unverified.label()}</span>
            </a>
        </li>
    }
}

#[component]
fn PinnedPeople(items: Signal<Vec<PersonCard>>, ready: Signal<bool>) -> impl IntoView {
    view! {
        <section class="panel">
            <header class="panel-head">
                <h2 class="panel-title">"Pinned people"</h2>
                <a class="panel-link" href=Page::People.href()>"See all"</a>
            </header>
            {move || {
                let list = items.get();
                if !ready.get() {
                    view! { <Loading /> }.into_any()
                } else if list.is_empty() {
                    view! {
                        <Empty icon=IconName::Pin text="Pin people from their profile to keep them close at hand." compact=true />
                    }
                        .into_any()
                } else {
                    view! {
                        <ul class="list">
                            {list
                                .into_iter()
                                .map(|p| {
                                    let sub = if p.is_empty {
                                        Some("Empty profile".to_string())
                                    } else {
                                        p.aka.filter(|a| !a.is_empty())
                                    };
                                    view! {
                                        <li>
                                            <a class="row" href=format!("/people/{}", p.id)>
                                                <span class="avatar initials">{initials(&p.name)}</span>
                                                <span class="row-main">
                                                    <div class="row-title">{p.name}</div>
                                                    {sub.map(|s| view! { <div class="row-sub">{s}</div> })}
                                                </span>
                                            </a>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Shortcuts() -> impl IntoView {
    const KEYS: &[(&str, &[&str])] = &[
        ("Search people", &["/"]),
        ("Search people from anywhere", &["Ctrl", "K"]),
        ("Show or hide sidebar", &["Ctrl", "B"]),
        ("Switch theme", &["Ctrl", "Shift", "L"]),
    ];
    view! {
        <section class="panel">
            <header class="panel-head">
                <h2 class="panel-title">"Shortcuts"</h2>
                <Icon name=IconName::Keyboard small=true />
            </header>
            <ul class="list">
                {KEYS
                    .iter()
                    .map(|(label, keys)| {
                        view! {
                            <li class="row shortcut">
                                <span class="row-title">{*label}</span>
                                <span>{keys.iter().map(|k| view! { <kbd class="kbd">{*k}</kbd> }).collect_view()}</span>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn percent_is_clamped_and_safe_on_zero() {
        assert_eq!(percent(1, 4), "25.0%");
        assert_eq!(percent(3, 0), "0.0%");
        assert_eq!(percent(9, 3), "100.0%");
    }
}
