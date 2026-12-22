mod api;
mod app;
mod canvas;
mod dom;
mod graph;
mod icons;
mod layout;
#[cfg(test)]
mod look;
mod nav;
mod pages;
mod palette;
mod prefs;
mod ui;
mod viewer;

use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;

use crate::icons::IconName;
use crate::layout::Shell;
use crate::pages::*;
use crate::ui::Empty;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(Root);
}

#[component]
fn Root() -> impl IntoView {
    app::provide_app();
    prefs::provide();
    view! {
        <Router>
            <Shell>
                <Routes fallback=|| view! { <Empty icon=IconName::Search text="There's nothing here. Pick a page from the sidebar." /> }>
                    <Route path=path!("/") view=Dashboard />
                    <Route path=path!("/people") view=People />
                    <Route path=path!("/people/:id") view=ProfilePage />
                    <Route path=path!("/user-search") view=UserSearch />
                    <Route path=path!("/connections") view=Connections />
                    <Route path=path!("/map") view=MapPage />
                    <Route path=path!("/files") view=Files />
                    <Route path=path!("/double-check") view=DoubleCheck />
                    <Route path=path!("/doubles") view=Doubles />
                    <Route path=path!("/changes") view=ChangeLog />
                    <Route path=path!("/search") view=SearchPage />
                    <Route path=path!("/settings") view=SettingsPage />
                </Routes>
            </Shell>
        </Router>
    }
}
