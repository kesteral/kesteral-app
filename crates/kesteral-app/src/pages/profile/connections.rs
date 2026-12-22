//! Connections tab: who this person knows, how, and how strong it is.

use kesteral_core::models::{ConnectionInput, Link};
use leptos::prelude::*;

use super::use_open;
use crate::api;
use crate::app::{load, use_app};
use crate::graph::MiniGraph;
use crate::icons::{Icon, IconName};
use crate::ui::{opt, person_items, Choice, ConfidencePicker, Empty, Feathers, Field, IconButton, PersonAvatar, Picker, Rating};

const COMMON: [&str; 12] =
    ["Friend", "Partner", "Married", "Ex", "Parent", "Child", "Sibling", "Relative", "Coworker", "Classmate", "Neighbor", "Online friend"];

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Both,
    From,
    To,
}

#[component]
pub fn Links() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let editing = RwSignal::new(None::<i64>);
    let adding = RwSignal::new(false);
    let cards = RwSignal::new(false);
    let delete = move |l: &Link| {
        let (id, name) = (l.id, l.other_name.clone());
        app.run(api::delete_connection(id), move |trash| {
            open.links.update(|x| x.retain(|l| l.id != id));
            app.deleted(format!("Removed the connection to {name}"), vec![trash]);
        });
    };
    let save = move |id: Option<i64>, input: ConnectionInput| {
        let done = move |l: Vec<Link>| {
            open.links.set(l);
            editing.set(None);
            adding.set(false);
        };
        match id {
            Some(id) => app.run(api::update_connection(open.id, id, input), done),
            None => app.run(api::add_connection(open.id, input), done),
        }
    };
    let row = move |l: Link| {
        let id = l.id;
        let gone = l.clone();
        let mut about: Vec<String> = Vec::new();
        about.extend(opt(l.note.clone()));
        about.extend(l.source.clone().map(|s| format!("Found at {s}")));
        about.extend(l.other_is_empty.then(|| "Empty profile (fill in later)".to_string()));
        let way = (!l.two_way).then_some(if l.outgoing { "From them to the other person" } else { "From the other person to them" });
        view! {
            <div class="row link-item">
                <a class="person-link" href=format!("/people/{}", l.other_id)>
                    <PersonAvatar name=l.other_name.clone() photo=l.other_avatar.clone() />
                    <span class="row-main">
                        <span class="row-title">{l.other_name.clone()}</span>
                        {(!about.is_empty()).then(|| view! { <span class="row-sub">{about.join(" · ")}</span> })}
                    </span>
                </a>
                <span class="link-how">
                    {if l.relation.is_empty() { "Connected".to_string() } else { l.relation.clone() }}
                    {way.map(|w| view! { <span title=w><Icon name=if l.outgoing { IconName::ArrowRight } else { IconName::ArrowLeft } small=true /><span class="visually-hidden">{w}</span></span> })}
                </span>
                <span class="link-strength" title=format!("Strength {} of 5", l.strength)><Feathers filled=l.strength of=5 /></span>
                <Rating value=l.confidence />
                <span class="row-actions">
                    <IconButton icon=IconName::Pencil label="Edit" on_click=move || editing.set(Some(id)) />
                    <IconButton icon=IconName::Trash label="Remove connection" side="end" on_click=move || delete(&gone) />
                </span>
            </div>
        }
    };
    let card = |l: Link| view! {
        <a class="card" href=format!("/people/{}", l.other_id)>
            <PersonAvatar name=l.other_name.clone() photo=l.other_avatar.clone() size="lg" />
            <span class="row-title">{l.other_name.clone()}</span>
            <span class="row-sub">{if l.relation.is_empty() { "Connected".to_string() } else { l.relation.clone() }}</span>
            <Feathers filled=l.strength of=5 />
        </a>
    };
    view! {
        <div class="columns">
            <div class="stack">
                <div class="toolbar">
                    <Show when=move || !open.links.with(Vec::is_empty)>
                        <Choice label="Show as" options={vec![(false, "List".to_string()), (true, "Cards".to_string())]} value=cards on_pick=move |v| cards.set(v) />
                    </Show>
                    <span class="spacer"></span>
                    <button class="btn primary" on:click=move |_| adding.set(true)><Icon name=IconName::Plus small=true />"Add connection"</button>
                </div>
                <Show when=move || adding.get()>
                    <section class="panel"><LinkForm on_cancel=move || adding.set(false) on_save=Callback::new(move |i| save(None, i)) /></section>
                </Show>
                {move || {
                    let list = open.links.get();
                    if list.is_empty() {
                        return view! {
                            <section class="panel"><Empty icon=IconName::Connections text="No connections yet. Add who they know. Someone new becomes an Empty profile you can fill in later." /></section>
                        }.into_any();
                    }
                    if cards.get() {
                        return view! { <div class="card-grid">{list.into_iter().map(card).collect_view()}</div> }.into_any();
                    }
                    view! {
                        <section class="panel">
                            {list.into_iter().map(|l| {
                                let id = l.id;
                                let open_form = Memo::new(move |_| editing.get() == Some(id));
                                move || if open_form.get() {
                                    view! { <LinkForm initial=Some(l.clone()) on_cancel=move || editing.set(None) on_save=Callback::new(move |i| save(Some(id), i)) /> }.into_any()
                                } else {
                                    row(l.clone()).into_any()
                                }
                            }).collect_view()}
                        </section>
                    }.into_any()
                }}
            </div>
            <div class="stack">
                {move || (!open.links.with(Vec::is_empty)).then(|| view! {
                    <section class="panel">
                        <header class="panel-head">
                            <h2>"Closest"</h2>
                            <a class="link-btn" href=format!("/connections?from={}", open.id)>"How are they connected to…"</a>
                        </header>
                        <MiniGraph name=open.name() photo=open.person.with(|p| p.avatar_sha.clone()) links=open.links.get() />
                    </section>
                })}
            </div>
        </div>
    }
}

#[component]
fn LinkForm(
    #[prop(optional_no_strip)] initial: Option<Link>,
    #[prop(into)] on_save: Callback<ConnectionInput>,
    #[prop(into)] on_cancel: Callback<()>,
) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let editing = initial.is_some();
    let people = load(api::list_people);
    let known = load(api::relations);
    let other = RwSignal::new(initial.as_ref().map(|l| l.other_id.to_string()).unwrap_or_default());
    let relation = RwSignal::new(initial.as_ref().map(|l| l.relation.clone()).unwrap_or_default());
    let strength = RwSignal::new(initial.as_ref().map_or(3, |l| l.strength));
    let way = RwSignal::new(match &initial {
        Some(l) if !l.two_way => if l.outgoing { Way::From } else { Way::To },
        _ => Way::Both,
    });
    let note = RwSignal::new(initial.as_ref().map(|l| l.note.clone()).unwrap_or_default());
    let source = RwSignal::new(initial.as_ref().and_then(|l| l.source.clone()).unwrap_or_default());
    let found_on = RwSignal::new(initial.as_ref().and_then(|l| l.found_on.clone()).unwrap_or_default());
    let confidence = RwSignal::new(initial.as_ref().map(|l| l.confidence).unwrap_or_default());
    let items = Signal::derive(move || {
        let all = people.get().and_then(Result::ok).unwrap_or_default();
        person_items(all.iter().filter(|p| p.id != open.id))
    });
    // Kinds already used first, then common ones.
    let kinds = Signal::derive(move || {
        let mut out: Vec<String> = known.get().and_then(Result::ok).unwrap_or_default();
        out.extend(COMMON.iter().filter(|c| !out.iter().any(|o| o.eq_ignore_ascii_case(c))).map(|c| c.to_string()).collect::<Vec<_>>());
        out
    });
    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let who = other.get_untracked();
        if who.is_empty() {
            app.error("Pick or type a person first.");
            return;
        }
        on_save.run(ConnectionInput {
            other_id: who.parse().ok(),
            other_name: who.strip_prefix('+').unwrap_or_default().to_string(),
            outgoing: way.get_untracked() != Way::To,
            relation: relation.get_untracked(),
            strength: strength.get_untracked(),
            two_way: way.get_untracked() == Way::Both,
            note: note.get_untracked(),
            source: opt(source.get_untracked()),
            found_on: opt(found_on.get_untracked()),
            confidence: confidence.get_untracked(),
        });
    };
    let name = open.name();
    view! {
        <form class="point-form form" on:submit=submit on:keydown=move |e| if e.key() == "Escape" && !e.default_prevented() { e.prevent_default(); on_cancel.run(()) }>
            <div class="form-row">
                <div class="field grow"><span class="field-label">"Person"</span><Picker items=items value=other label="Person" focus=!editing hint="Type a name" allow_new=true /></div>
                <Field label="How they're connected".to_string() value=relation hint="Friend, sibling, coworker…".to_string() grow=true suggest=kinds />
            </div>
            <div class="form-row">
                <div class="field"><span class="field-label">"How strong"</span>
                    <Choice label="How strong" options={(1..=5i64).map(|n| (n, n.to_string())).collect::<Vec<_>>()} value=strength on_pick=move |n| strength.set(n) />
                </div>
                <div class="field"><span class="field-label">"Direction"</span>
                    <Choice label="Direction" options={vec![(Way::Both, "Both ways".to_string()), (Way::From, format!("From {name}")), (Way::To, format!("To {name}"))]} value=way on_pick=move |w| way.set(w) />
                </div>
            </div>
            <Field label="Note".to_string() value=note hint="Optional".to_string() />
            <div class="form-row">
                <Field label="Where I found it".to_string() value=source hint="Site, link or person".to_string() grow=true />
                <Field label="Found on".to_string() value=found_on kind="date" />
            </div>
            <div class="form-foot">
                <ConfidencePicker value=confidence on_pick=move |c| confidence.set(c) />
                <span class="spacer"></span>
                <button type="button" class="btn" on:click=move |_| on_cancel.run(())>"Cancel"</button>
                <button class="btn primary">{if editing { "Save" } else { "Add connection" }}</button>
            </div>
        </form>
    }
}
