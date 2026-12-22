//! Save as PDF: a printable version of the profile, only on screen while the print dialog is open.
//! Passwords are left out.

use kesteral_core::markdown;
use kesteral_core::models::{PointKind, Section};
use leptos::portal::Portal;
use leptos::prelude::*;

use super::details::describe;
use super::use_open;
use crate::app::use_app;
use crate::{api, dom};

#[component]
pub fn Report(#[prop(into)] on_done: Callback<()>) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let p = open.person.get_untracked();
    let today = dom::today();
    let points = open.points.get_untracked();
    let sections = Section::DETAILS.into_iter().chain([Section::Accounts]).filter_map(|s| {
        let mut mine: Vec<_> = points.iter().filter(|d| d.kind.section() == s).collect();
        mine.sort_by_key(|d| PointKind::ALL.iter().position(|k| *k == d.kind));
        (!mine.is_empty()).then(|| view! {
            <section>
                <h2>{s.label()}</h2>
                <table>
                    {mine.into_iter().map(|d| {
                        let (main, lines) = describe(d, today);
                        view! {
                            <tr>
                                <th scope="row">{d.title().to_string()}</th>
                                <td>{main}{lines.into_iter().map(|l| view! { <small>{l}</small> }).collect_view()}</td>
                                <td class="report-rating">{d.confidence.label()}</td>
                            </tr>
                        }
                    }).collect_view()}
                </table>
            </section>
        })
    }).collect_view();
    let links = open.links.get_untracked();
    let links = (!links.is_empty()).then(|| view! {
        <section>
            <h2>"Connections"</h2>
            <table>{links.into_iter().map(|l| view! {
                <tr>
                    <th scope="row">{l.other_name}</th>
                    <td>{if l.relation.is_empty() { "Connected".into() } else { l.relation }}{(!l.note.is_empty()).then(|| view! { <small>{l.note}</small> })}</td>
                    <td class="report-rating">{l.confidence.label()}</td>
                </tr>
            }).collect_view()}</table>
        </section>
    });
    let notes = open.notes.get_untracked();
    let notes = (!notes.is_empty()).then(|| view! {
        <section>
            <h2>"Notes"</h2>
            {notes.into_iter().map(|n| view! { <div class="markdown" inner_html=markdown::to_html(&n.body)></div> }).collect_view()}
        </section>
    });
    // Two frames give the photo time to draw; printing then waits until the dialog closes.
    request_animation_frame(move || {
        set_timeout(
            move || {
                if window().print().is_err() {
                    app.error("Couldn't open the print window.");
                }
                on_done.run(());
            },
            std::time::Duration::from_millis(250),
        );
    });
    let article = view! {
        <article class="report">
            <header>
                {p.avatar_sha.map(|s| view! { <img src=api::thumb_url(&s) alt="" width="96" height="96" /> })}
                <div>
                    <h1>{p.name}</h1>
                    {p.aka.map(|a| view! { <p>{format!("Also known as {a}")}</p> })}
                </div>
            </header>
            {(!p.summary.is_empty()).then(|| view! { <p class="report-summary">{p.summary}</p> })}
            {sections}
            {links}
            {notes}
            <footer>{format!("Saved from Kesteral on {}", dom::fmt_date(dom::now_ms()))}</footer>
        </article>
    };
    // The portal wants something it could draw again; the report is only ever drawn once.
    let article = StoredValue::new_local(Some(article.into_any()));
    view! { <Portal>{article.try_update_value(Option::take).flatten()}</Portal> }
}
