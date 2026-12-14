mod api;
mod icons;
mod layout;
mod nav;
mod pages;
mod prefs;
mod ui;
mod viewer;

use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;

use crate::layout::Shell;
use crate::nav::Page;
use crate::pages::{Dashboard, DoubleCheck, Files, People, Placeholder, ProfilePage};

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    prefs::provide();
    ui::provide_toasts();
    ui::provide_crumb();
    view! {
        <Router>
            <Shell>
                <Routes fallback=|| view! { <Placeholder page=Page::Dashboard /> }>
                    <Route path=path!("/") view=Dashboard />
                    <Route path=path!("/people") view=People />
                    <Route path=path!("/people/:id") view=ProfilePage />
                    <Route path=path!("/projects") view=|| view! { <Placeholder page=Page::Projects /> } />
                    <Route path=path!("/connections") view=|| view! { <Placeholder page=Page::Connections /> } />
                    <Route path=path!("/files") view=Files />
                    <Route path=path!("/double-check") view=DoubleCheck />
                    <Route path=path!("/doubles") view=|| view! { <Placeholder page=Page::Doubles /> } />
                    <Route path=path!("/changes") view=|| view! { <Placeholder page=Page::ChangeLog /> } />
                </Routes>
            </Shell>
        </Router>
    }
}
