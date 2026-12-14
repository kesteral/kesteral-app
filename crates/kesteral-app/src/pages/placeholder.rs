//! Pages that are not built yet: title plus an honest note.

use leptos::prelude::*;

use crate::icons::Icon;
use crate::nav::Page;

#[component]
pub fn Placeholder(page: Page) -> impl IntoView {
    let message = match page {
        Page::Dashboard => "This page doesn't exist. Pick a page from the sidebar.",
        Page::Projects => "Projects come in a later update.",
        Page::Connections => "Connections come in a later update.",
        Page::Doubles => "Find doubles comes in a later update.",
        Page::ChangeLog => "The change log comes in a later update. Recent changes are on the Dashboard.",
        Page::People | Page::Files | Page::DoubleCheck => "Pick a page from the sidebar.",
    };
    view! {
        <div class="page-head">
            <h1 class="page-title">{page.title()}</h1>
        </div>
        <section class="panel">
            <div class="empty">
                <Icon name=page.icon() />
                <p>{message}</p>
            </div>
        </section>
    }
}
