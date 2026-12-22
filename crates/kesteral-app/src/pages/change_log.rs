//! Change log: everything that happened, grouped by day.

use kesteral_core::models::ActivityItem;
use kesteral_core::time;
use leptos::prelude::*;

use super::PageHead;
use crate::app::use_app;
use crate::icons::{Icon, IconName};
use crate::ui::{Empty, ErrorNote, Loading};
use crate::{api, dom};

const PAGE: i64 = 100;

#[component]
pub fn ChangeLog() -> impl IntoView {
    let app = use_app();
    let items = RwSignal::new(None::<Vec<ActivityItem>>);
    let error = RwSignal::new(None::<String>);
    let more = RwSignal::new(true);
    let busy = RwSignal::new(false);
    let next = move || {
        let last = items.with_untracked(|i| i.as_ref().and_then(|i| i.last()).map_or(0, |a| a.id));
        busy.set(true);
        leptos::task::spawn_local(async move {
            match api::change_log(last, PAGE).await {
                Ok(new) => {
                    more.set(new.len() as i64 == PAGE);
                    items.update(|i| i.get_or_insert_default().extend(new));
                }
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    };
    Effect::new(move |_| {
        app.track_refresh();
        items.set(None);
        next();
    });
    view! {
        <PageHead title="Change log" />
        <section class="panel">
            {move || match (error.get(), items.get()) {
                (Some(e), _) => view! { <ErrorNote text=e /> }.into_any(),
                (_, None) => view! { <Loading rows=8 /> }.into_any(),
                (_, Some(list)) => view! { <ActivityList items=list /> }.into_any(),
            }}
            <Show when=move || more.get() && items.with(Option::is_some)>
                <div class="panel-foot">
                    <button class="btn" disabled=move || busy.get() on:click=move |_| next()>"Show older changes"</button>
                </div>
            </Show>
        </section>
    }
}

pub fn day_name(day: &str) -> String {
    let today = dom::today_iso();
    let yesterday = dom::local_day(dom::now_ms() - 24 * 60 * 60 * 1000);
    match day {
        d if d == today => "Today".into(),
        d if d == yesterday => "Yesterday".into(),
        d => time::friendly_date(d),
    }
}

fn icon(a: &ActivityItem) -> IconName {
    match (a.action.as_str(), a.target_kind.as_str()) {
        ("deleted" | "removed", _) => IconName::Trash,
        ("restored", _) => IconName::Restore,
        ("combined", _) => IconName::Doubles,
        ("pinned" | "unpinned", _) => IconName::Pin,
        (_, "note") => IconName::Note,
        (_, "file") => IconName::File,
        (_, "connection") => IconName::Connections,
        ("edited", _) => IconName::Pencil,
        (_, "person") => IconName::User,
        _ => IconName::Plus,
    }
}

/// Changes under day headings. `compact` leaves the headings out and shows how long ago instead.
#[component]
pub fn ActivityList(items: Vec<ActivityItem>, #[prop(optional)] compact: bool) -> impl IntoView {
    if items.is_empty() {
        return view! { <Empty icon=IconName::History text="Nothing yet. Every change you make shows up here." /> }.into_any();
    }
    let now = dom::now_ms();
    let mut last = String::new();
    view! {
        <ul>
            {items.into_iter().map(|a| {
                let day = dom::local_day(a.at);
                let head = (!compact && day != last).then(|| view! { <li class="log-day"><h2 class="label">{day_name(&day)}</h2></li> });
                last = day;
                let line = view! {
                    <Icon name=icon(&a) small=true />
                    <span class="log-text">{a.summary.clone()}</span>
                    <span class="muted">{if compact { time::relative(now, a.at) } else { dom::clock(a.at) }}</span>
                };
                view! {
                    {head}
                    <li>
                        {match a.person_id {
                            Some(p) => view! { <a class="log-row" href=format!("/people/{p}")>{line}</a> }.into_any(),
                            None => view! { <div class="log-row">{line}</div> }.into_any(),
                        }}
                    </li>
                }
            }).collect_view()}
        </ul>
    }.into_any()
}
