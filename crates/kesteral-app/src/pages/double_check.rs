//! Every detail rated Not sure, newest first.

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::dashboard::DoubleCheckRow;
use crate::api;
use crate::icons::IconName;
use crate::ui::{Empty, ErrorNote, Loading};

#[component]
pub fn DoubleCheck() -> impl IntoView {
    let data = RwSignal::new(None::<Result<Vec<kesteral_core::models::DoubleCheckItem>, String>>);
    spawn_local(async move { data.set(Some(api::double_check().await)) });

    view! {
        <div class="page-head">
            <h1 class="page-title">"Double-check these"</h1>
        </div>
        <section class="panel">
            {move || match data.get() {
                None => view! { <Loading rows=5 /> }.into_any(),
                Some(Err(e)) => view! { <ErrorNote text=e /> }.into_any(),
                Some(Ok(list)) if list.is_empty() => view! {
                    <Empty icon=IconName::Alert text="All clear. Rate a detail Not sure and it waits here for a second look." />
                }
                    .into_any(),
                Some(Ok(list)) => view! {
                    <ul class="list">
                        {list.into_iter().map(|item| view! { <DoubleCheckRow item=item /> }).collect_view()}
                    </ul>
                }
                    .into_any(),
            }}
        </section>
    }
}
