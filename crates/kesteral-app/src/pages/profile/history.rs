//! History tab: their life in order, and what I changed on this profile.

use kesteral_core::models::ActivityItem;
use kesteral_core::time;
use kesteral_core::timeline::{self, Moment};
use leptos::prelude::*;

use super::use_open;
use crate::api;
use crate::app::{load, show};
use crate::icons::{Icon, IconName};
use crate::pages::ActivityList;
use crate::ui::{Choice, Empty};

#[component]
pub fn History() -> impl IntoView {
    let mine = RwSignal::new(false);
    view! {
        <div class="stack">
            <div class="toolbar">
                <Choice label="Which history" options={vec![(false, "Their life".to_string()), (true, "My changes".to_string())]} value=mine on_pick=move |v| mine.set(v) />
            </div>
            <section class="panel">
                {move || if mine.get() { view! { <Changes /> }.into_any() } else { view! { <Life /> }.into_any() }}
            </section>
        </div>
    }
}

#[component]
fn Changes() -> impl IntoView {
    let open = use_open();
    let data = load(move || api::person_history(open.id));
    show(data, |l: Vec<ActivityItem>| view! { <ActivityList items=l /> })
}

#[component]
fn Life() -> impl IntoView {
    let open = use_open();
    move || {
        let entries = open.points.with(|p| open.files.with(|f| timeline::build(p, f)));
        if entries.is_empty() {
            return view! {
                <Empty icon=IconName::History text="Nothing with a date yet. Birthdays, past locations, events and photos with a date line up here." />
            }.into_any();
        }
        let mut year = String::new();
        view! {
            <ol class="life">
                {entries.into_iter().map(|e| {
                    let y = e.date.get(..4).unwrap_or(&e.date).to_string();
                    let head = (y != year).then(|| view! { <span class="life-year">{y.clone()}</span> });
                    year = y;
                    let icon = match e.moment {
                        Moment::Born => IconName::Cake,
                        Moment::Moved => IconName::Map,
                        Moment::Left => IconName::ArrowRight,
                        Moment::Event => IconName::Pin,
                        Moment::Photos => IconName::Image,
                    };
                    view! {
                        <li>
                            <span class="life-when">{head}</span>
                            <Icon name=icon small=true />
                            <div class="row-main">
                                <span class="row-title">{e.text}</span>
                                {(e.date.len() > 4).then(|| view! { <span class="row-sub">{time::friendly_date(&e.date)}</span> })}
                                {(!e.photos.is_empty()).then(|| view! {
                                    <span class="life-photos">{e.photos.iter().take(8).map(|s| view! { <img src=api::thumb_url(s) alt="" width="72" height="72" loading="lazy" /> }).collect_view()}</span>
                                })}
                            </div>
                        </li>
                    }
                }).collect_view()}
            </ol>
        }.into_any()
    }
}
