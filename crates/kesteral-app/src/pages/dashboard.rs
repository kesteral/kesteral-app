//! Dashboard: carry on where you stopped, then what needs attention.

use kesteral_core::models::{count, format_size, Birthday, Dashboard as Data, PersonSummary, Stats};
use kesteral_core::{fields, time};
use leptos::prelude::*;

use super::double_check::CheckRow;
use super::{ActivityList, PageHead};
use crate::app::{load, show};
use crate::icons::{Icon, IconName};
use crate::ui::{Empty, PersonAvatar};
use crate::{api, dom};

#[component]
pub fn Dashboard() -> impl IntoView {
    let data = load(api::get_dashboard);
    view! {
        <PageHead title="Dashboard">
            <a class="btn primary" href="/people?new=1"><Icon name=IconName::Plus small=true />"Add person"</a>
        </PageHead>
        {show(data, |d: Data| if d.stats.people == 0 { view! { <FirstRun /> }.into_any() } else { view! { <Overview d=d /> }.into_any() })}
    }
}

#[component]
fn FirstRun() -> impl IntoView {
    view! {
        <section class="panel">
            <Empty icon=IconName::People text="No one here yet. Add your first person, or bring people in from a spreadsheet or an old export.">
                <div class="row-buttons">
                    <a class="btn primary" href="/people?new=1"><Icon name=IconName::Plus small=true />"Add person"</a>
                    <a class="btn" href="/settings#import"><Icon name=IconName::Upload small=true />"Import people"</a>
                </div>
            </Empty>
        </section>
    }
}

#[component]
fn Overview(d: Data) -> impl IntoView {
    let mut recent = d.recent.into_iter();
    let latest = recent.next();
    let others: Vec<PersonSummary> = recent.collect();
    let soon = upcoming(d.birthdays, dom::today());
    let to_check = d.stats.to_double_check;
    view! {
        <div class="resume">
            {latest.map(|p| view! { <Latest p=p /> })}
            {(!others.is_empty()).then(|| view! {
                <ul class="resume-rest">{others.into_iter().map(|p| view! { <li><PersonLine p=p /></li> }).collect_view()}</ul>
            })}
        </div>
        <Numbers s=d.stats />
        <div class="columns">
            <div class="stack">
                <section class="panel">
                    <header class="panel-head">
                        <h2>"Double-check these"</h2>
                        {(to_check > 0).then(|| view! { <a class="link-btn" href="/double-check">{format!("See all {to_check}")}</a> })}
                    </header>
                    {if d.double_check.is_empty() {
                        view! { <Empty icon=IconName::Check text="Nothing is rated Not sure. New finds you're unsure about show up here." /> }.into_any()
                    } else {
                        view! { <ul class="list">{d.double_check.into_iter().map(|o| view! { <li><CheckRow o=o /></li> }).collect_view()}</ul> }.into_any()
                    }}
                </section>
                {(!d.pinned.is_empty()).then(|| view! {
                    <section class="panel">
                        <header class="panel-head"><h2>"Pinned"</h2></header>
                        <ul class="list two">{d.pinned.into_iter().map(|p| view! { <li><PersonLine p=p /></li> }).collect_view()}</ul>
                    </section>
                })}
            </div>
            <div class="stack">
                {(!soon.is_empty()).then(|| view! {
                    <section class="panel">
                        <header class="panel-head"><h2>"Birthdays coming up"</h2></header>
                        <ul class="list">
                            {soon.into_iter().map(|(days, turning, b)| view! {
                                <li>
                                    <a class="row" href=format!("/people/{}", b.person.id)>
                                        <PersonAvatar name=b.person.name.clone() photo=b.avatar_sha />
                                        <span class="row-main">
                                            <span class="row-title">{b.person.name}</span>
                                            <span class="row-sub">{format!("Turns {turning}")}</span>
                                        </span>
                                        <span class="muted">{match days { 0 => "Today".into(), 1 => "Tomorrow".into(), n => format!("In {n} days") }}</span>
                                    </a>
                                </li>
                            }).collect_view()}
                        </ul>
                    </section>
                })}
                <section class="panel">
                    <header class="panel-head">
                        <h2>"Latest changes"</h2>
                        <a class="link-btn" href="/changes">"Open Change log"</a>
                    </header>
                    <ActivityList items=d.activity compact=true />
                </section>
            </div>
        </div>
    }
}

/// Birthdays in the next 30 days as (days left, age they turn, who), soonest first.
fn upcoming(all: Vec<Birthday>, today: (i32, u32, u32)) -> Vec<(i64, u32, Birthday)> {
    let mut soon: Vec<_> = all
        .into_iter()
        .filter_map(|b| {
            let days = fields::days_until(&b.date, today).filter(|d| *d <= 30)?;
            let age = fields::age(&b.date, today)?;
            Some((days, if days == 0 { age } else { age + 1 }, b))
        })
        .collect();
    soon.sort_by_key(|s| s.0);
    soon.truncate(5);
    soon
}

pub fn contents(p: &PersonSummary) -> String {
    let parts = [(p.details, "detail", "details"), (p.connections, "connection", "connections"), (p.files, "file", "files")];
    let text: Vec<String> = parts.iter().filter(|x| x.0 > 0).map(|x| count(x.0, x.1, x.2)).collect();
    if text.is_empty() { "Nothing added yet".into() } else { text.join(" · ") }
}

/// The person worked on last, large, because that's most often where you're headed.
#[component]
fn Latest(p: PersonSummary) -> impl IntoView {
    let href = format!("/people/{}", p.id);
    let when = time::relative(dom::now_ms(), p.updated_at);
    let facts = contents(&p);
    view! {
        <a class="latest" href=href>
            <PersonAvatar name=p.name.clone() photo=p.avatar_sha size="xl" />
            <span class="latest-main">
                <span class="label">"Pick up where you left off"</span>
                <span class="latest-name">{p.name}</span>
                <span class="muted">{facts}</span>
                <span class="muted">{format!("Changed {when}")}</span>
            </span>
            <Icon name=IconName::ArrowRight />
        </a>
    }
}

#[component]
fn PersonLine(p: PersonSummary) -> impl IntoView {
    let when = time::relative(dom::now_ms(), p.updated_at);
    view! {
        <a class="row" href=format!("/people/{}", p.id)>
            <PersonAvatar name=p.name.clone() photo=p.avatar_sha />
            <span class="row-main"><span class="row-title">{p.name}</span></span>
            <span class="muted">{when}</span>
        </a>
    }
}

#[component]
fn Numbers(s: Stats) -> impl IntoView {
    let checked = if s.details == 0 { 100 } else { (s.details - s.to_double_check) * 100 / s.details };
    let stat = |label: &'static str, href: &'static str, n: i64, caption: String, bar: Option<i64>| view! {
        <a class="stat" href=href>
            <span class="label">{label}</span>
            <span class="stat-n">{n}</span>
            <span class="muted">{caption}</span>
            {bar.map(|b| view! { <span class="bar" aria-hidden="true"><span style:width=format!("{b}%")></span></span> })}
        </a>
    };
    view! {
        <div class="stats">
            {stat("People", "/people", s.people, format!("{} pinned, {} empty", s.pinned, s.empty), None)}
            {stat("Connections", "/connections", s.connections, "between them".into(), None)}
            {stat("Files", "/files", s.files, format_size(s.file_bytes), None)}
            {stat("Details", "/double-check", s.details, format!("{checked}% double-checked"), Some(checked))}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kesteral_core::models::PersonRef;

    #[test]
    fn birthdays_come_soonest_first_with_the_age_they_turn() {
        let b = |id, date: &str| Birthday { person: PersonRef { id, name: String::new() }, avatar_sha: None, date: date.into() };
        let soon = upcoming(vec![b(1, "1990-01-05"), b(2, "2000-12-22"), b(3, "1980-06-01")], (2026, 12, 22));
        assert_eq!(soon.iter().map(|s| (s.0, s.1, s.2.person.id)).collect::<Vec<_>>(), [(0, 26, 2), (14, 37, 1)]);
    }
}
