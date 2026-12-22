mod change_log;
mod connections;
mod dashboard;
mod double_check;
mod doubles;
mod files;
mod map;
mod people;
mod profile;
mod search;
mod settings;
mod user_search;

pub use change_log::{ActivityList, ChangeLog};
pub use connections::Connections;
pub use dashboard::Dashboard;
pub use double_check::DoubleCheck;
pub use doubles::Doubles;
pub use files::Files;
pub use map::MapPage;
pub use people::People;
pub use profile::ProfilePage;
pub use search::SearchPage;
pub use settings::SettingsPage;
pub use user_search::UserSearch;

use leptos::prelude::*;

/// A page's title with its main actions beside it.
#[component]
pub fn PageHead(#[prop(into)] title: String, #[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <div class="page-head">
            <h1 class="page-title">{title}</h1>
            {children.map(|c| view! { <div class="page-actions">{c()}</div> })}
        </div>
    }
}
