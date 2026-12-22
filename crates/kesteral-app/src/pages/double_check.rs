//! Double-check these: every detail rated Not sure, rated again right here.

use kesteral_core::models::{Confidence, OwnedPoint, PointKind};
use kesteral_core::fuzzy;
use leptos::prelude::*;

use super::PageHead;
use crate::api;
use crate::app::{load, show, use_app};
use crate::icons::IconName;
use crate::ui::{ConfidencePicker, Empty, FilterBox, VirtualList};

fn words(o: &OwnedPoint) -> Vec<&str> {
    let mut w = vec![o.person_name.as_str(), o.point.title(), o.point.value.as_str()];
    w.extend(o.point.source.as_deref());
    w
}

#[component]
pub fn DoubleCheck() -> impl IntoView {
    let data = load(api::not_sure);
    let filter = RwSignal::new(String::new());
    view! {
        <PageHead title="Double-check these">
            <FilterBox value=filter hint="Filter by person, kind or value" />
        </PageHead>
        <section class="panel">
            {show(data, move |all: Vec<OwnedPoint>| {
                if all.is_empty() {
                    return view! { <Empty icon=IconName::Check text="All done. Details you rate Not sure show up here." /> }.into_any();
                }
                let shown = Memo::new(move |_| {
                    let q = filter.get();
                    if q.trim().is_empty() { all.clone() } else { fuzzy::rank(&q, all.clone(), words) }
                });
                view! {
                    <VirtualList items=shown height=57.0 render=|o: OwnedPoint| view! { <CheckRow o=o /> } />
                    <Show when=move || shown.with(Vec::is_empty)>
                        <Empty icon=IconName::Search text="Nothing matches. Try another word." />
                    </Show>
                }.into_any()
            })}
        </section>
    }
}

/// One detail with its rating. It stays in place after rating, so a slip is easy to fix.
#[component]
pub fn CheckRow(o: OwnedPoint) -> impl IntoView {
    let app = use_app();
    let d = o.point;
    let rating = RwSignal::new(d.confidence);
    let tab = if d.kind == PointKind::Account { "accounts" } else { "details" };
    let rate = move |c: Confidence| app.run(api::rate_point(d.id, c), move |p| rating.set(p.confidence));
    let title = d.title().to_string();
    let sub = match &d.source {
        Some(s) => format!("{title} of {}, found at {s}", o.person_name),
        None => format!("{title} of {}", o.person_name),
    };
    view! {
        <div class="row check" class:done=move || rating.get() != Confidence::Unverified>
            <a class="row-main" href=format!("/people/{}?tab={tab}&at={}", d.person_id, d.id)>
                <span class="row-title">{d.value}</span>
                <span class="row-sub">{sub}</span>
            </a>
            <ConfidencePicker value=rating on_pick=rate />
        </div>
    }
}
