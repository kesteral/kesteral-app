//! Details tab: everything known, in sections, each line with its rating and where it was found.

use kesteral_core::fields;
use kesteral_core::models::{Confidence, DataPoint, PersonInput, PointInput, PointKind, Section};
use kesteral_core::{extract, fuzzy, sites, time};
use leptos::prelude::*;

use super::form::{already_there, PointForm, RATINGS};
use super::{reveal, target, use_open, Open, Tab};
use crate::app::{use_app, App};
use crate::graph::MiniGraph;
use crate::icons::{Icon, IconName};
use crate::ui::{opt, Empty, Field, FilterBox, IconButton, Modal, Rating};
use crate::{api, dom};

fn is_link(v: &str) -> bool {
    let v = v.trim().to_ascii_lowercase();
    v.starts_with("http://") || v.starts_with("https://")
}

/// Everything a detail can be found by. Passwords stay out.
fn words(d: &DataPoint) -> Vec<&str> {
    let mut w = vec![d.kind.label(), d.value.as_str()];
    w.extend(d.kind.words());
    w.extend(d.label.as_deref());
    w.extend(d.source.as_deref());
    w.extend(d.extra.iter().filter(|(k, _)| k.as_str() != fields::PASSWORD).map(|(_, v)| v.as_str()));
    w
}

/// A detail's main text, and the smaller lines under it.
pub fn describe(d: &DataPoint, today: (i32, u32, u32)) -> (String, Vec<String>) {
    let part = |k: &str| d.extra.get(k).cloned();
    let mut main = d.value.clone();
    let mut about = Vec::new();
    match d.kind {
        PointKind::Birthday => {
            main = time::friendly_date(&d.value);
            about.extend(fields::age(&d.value, today).map(|a| format!("{a} years old")));
        }
        PointKind::Location | PointKind::PastLocation => {
            about.extend(match (part(fields::FROM), part(fields::TO)) {
                (Some(f), Some(t)) => Some(format!("From {f} to {t}")),
                (Some(f), None) => Some(format!("From {f}")),
                (None, Some(t)) => Some(format!("Until {t}")),
                _ => None,
            });
            about.extend(part(fields::COORDS).filter(|c| *c != d.value));
        }
        PointKind::Account => {
            about.extend(part(fields::DISPLAY_NAME));
            let id_label = sites::find(d.label.as_deref().unwrap_or("")).id_label.unwrap_or("ID");
            about.extend(part(fields::USER_ID).filter(|i| *i != d.value).map(|i| format!("{id_label} {i}")));
        }
        PointKind::Event => about.extend(part(fields::DATE).map(|w| time::friendly_date(&w))),
        _ => {}
    }
    if !d.kind.named_by_label() {
        about.extend(d.label.clone().filter(|l| !l.trim().is_empty()));
    }
    let found = match (&d.source, &d.found_on) {
        (Some(s), Some(f)) => Some(format!("Found at {s} on {}", time::friendly_date(f))),
        (Some(s), None) => Some(format!("Found at {s}")),
        (None, Some(f)) => Some(format!("Found on {}", time::friendly_date(f))),
        _ => None,
    };
    let lines = [(!about.is_empty()).then(|| about.join(" · ")), found].into_iter().flatten().collect();
    (main, lines)
}

/// Where a detail leads outside the app.
fn link_for(d: &DataPoint) -> Option<(String, &'static str)> {
    let web = is_link(&d.value).then(|| d.value.clone());
    match d.kind {
        PointKind::Location | PointKind::PastLocation => {
            let at = fields::parse_coords(d.extra.get(fields::COORDS)?)?;
            Some((fields::map_link(at), "Open street map in browser"))
        }
        PointKind::Account => {
            let site = sites::find(d.label.as_deref().unwrap_or(""));
            let id = d.extra.get(fields::USER_ID).map_or("", String::as_str);
            let url = d.extra.get(fields::URL).filter(|u| is_link(u)).cloned();
            url.or_else(|| sites::profile_link(&site, &d.value, id)).or(web).map(|u| (u, "Open profile"))
        }
        PointKind::Domain => web.or_else(|| Some(format!("https://{}", d.value.trim()))).map(|u| (u, "Open website")),
        _ => web.map(|u| (u, "Open link")),
    }
}

/// Saves changes to a detail.
pub fn save(app: App, open: Open, id: i64, input: PointInput, then: impl FnOnce() + 'static) {
    app.run(api::update_point(id, input), move |p| {
        open.points.update(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { *x = p });
        then();
    });
}

pub fn add(app: App, open: Open, inputs: Vec<PointInput>, then: impl FnOnce() + 'static) {
    app.run(api::add_points(open.id, inputs), move |new| {
        open.points.update(|l| l.extend(new));
        open.person.update(|p| p.is_empty = false);
        then();
    });
}

/// One detail: what it is, the value, how sure, and actions.
#[component]
pub fn PointRow(d: DataPoint, #[prop(into)] on_edit: Callback<i64>) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let id = d.id;
    let (main, lines) = describe(&d, dom::today());
    let link = link_for(&d);
    let place = d.extra.get(fields::COORDS).filter(|_| matches!(d.kind, PointKind::Location | PointKind::PastLocation)).cloned();
    let login = d.extra.get(fields::LOGIN).cloned();
    let password = d.extra.get(fields::PASSWORD).cloned();
    let shown = RwSignal::new(false);
    let (copy, title) = (d.value.clone(), d.title().to_string());
    let rating = RwSignal::new(d.confidence);
    let next = move || {
        let at = RATINGS.iter().position(|r| *r == rating.get_untracked()).unwrap_or(0);
        app.run(api::rate_point(id, RATINGS[(at + 1) % 3]), move |p| {
            rating.set(p.confidence);
            open.points.update_untracked(|l| if let Some(x) = l.iter_mut().find(|x| x.id == id) { *x = p });
        });
    };
    let delete = {
        let title = title.clone();
        move || {
            let title = title.clone();
            app.run(api::delete_point(id), move |trash| {
                open.points.update(|l| l.retain(|x| x.id != id));
                app.deleted(format!("Deleted {title}"), vec![trash]);
            })
        }
    };
    view! {
        <div class="point" id=format!("point-{id}")>
            <span class="point-key">{(d.kind != PointKind::Account).then_some(title)}</span>
            <div class="point-main">
                <span class="point-value">{main}</span>
                {lines.into_iter().map(|l| view! { <span class="row-sub">{l}</span> }).collect_view()}
                {login.map(|l| { let c = l.clone(); view! {
                    <span class="row-sub">"Login "{l}<button class="link-btn" on:click=move |_| app.copy(&c, "login")>"Copy"</button></span>
                }})}
                {password.map(|p| { let c = p.clone(); view! {
                    <span class="row-sub">
                        "Password "
                        <span class="secret">{move || if shown.get() { p.clone() } else { "••••••••".into() }}</span>
                        <button class="link-btn" on:click=move |_| shown.update(|s| *s = !*s)>{move || if shown.get() { "Hide" } else { "Show" }}</button>
                        <button class="link-btn" on:click=move |_| app.copy(&c, "password")>"Copy"</button>
                    </span>
                }})}
            </div>
            <button class="rate" data-tip="Change rating" aria-label=move || format!("Rated {}. Change rating", rating.get().label()) on:click=move |_| next()>
                <Rating value=rating />
            </button>
            <span class="row-actions">
                {place.map(|c| view! {
                    <a class="btn icon-only" href=format!("/map?at={}", c.replace(' ', "")) aria-label="Show on map" data-tip="Show on map"><Icon name=IconName::Map small=true /></a>
                })}
                {link.map(|(url, tip)| view! { <IconButton icon=IconName::External label=tip on_click=move || app.open_link(url.clone()) /> })}
                <IconButton icon=IconName::Copy label="Copy" on_click=move || app.copy(&copy, "to clipboard") />
                <IconButton icon=IconName::Pencil label="Edit" on_click=move || on_edit.run(id) />
                <IconButton icon=IconName::Trash label="Delete" side="end" on_click=delete />
            </span>
        </div>
    }
}

/// A row, or its form while it's being changed.
#[component]
pub fn PointItem(d: DataPoint, editing: RwSignal<Option<i64>>) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let id = d.id;
    let is_open = Memo::new(move |_| editing.get() == Some(id));
    move || if is_open.get() {
        view! {
            <PointForm kind=d.kind initial=Some(d.clone()) on_cancel=move || editing.set(None)
                on_save=Callback::new(move |input| save(app, open, id, input, move || editing.set(None))) />
        }.into_any()
    } else {
        view! { <PointRow d=d.clone() on_edit=Callback::new(move |id| editing.set(Some(id))) /> }.into_any()
    }
}

#[component]
pub fn Details() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let filter = RwSignal::new(String::new());
    let adding = RwSignal::new(None::<PointKind>);
    let pasting = RwSignal::new(false);
    let editing = RwSignal::new(None::<i64>);
    if let Some(id) = target() {
        reveal(format!("point-{id}"));
    }
    let shown = Memo::new(move |_| {
        let list: Vec<DataPoint> = open.points.with(|p| p.iter().filter(|d| d.kind != PointKind::Account).cloned().collect());
        let q = filter.get();
        if q.trim().is_empty() { list } else { fuzzy::rank(&q, list, words) }
    });
    let any = Memo::new(move |_| open.points.with(|p| p.iter().any(|d| d.kind != PointKind::Account)));
    view! {
        <div class="columns">
            <div class="stack">
                <div class="toolbar">
                    <Show when=move || any.get()><FilterBox value=filter hint="Filter details" /></Show>
                    <span class="spacer"></span>
                    <button class="btn" on:click=move |_| pasting.set(true)><Icon name=IconName::Text small=true />"Add from text"</button>
                    <button class="btn primary" on:click=move |_| adding.set(Some(PointKind::Email))><Icon name=IconName::Plus small=true />"Add detail"</button>
                </div>
                {move || adding.get().map(|kind| view! {
                    <section class="panel">
                        <PointForm kind=kind on_cancel=move || adding.set(None)
                            on_save=Callback::new(move |i: PointInput| {
                                if open.points.with_untracked(|p| already_there(p, &i)) {
                                    app.error("That's already on this profile.");
                                    return;
                                }
                                add(app, open, vec![i], move || adding.set(None))
                            }) />
                    </section>
                })}
                {move || {
                    let list = shown.get();
                    if list.is_empty() {
                        return if any.get() {
                            view! { <section class="panel"><Empty icon=IconName::Search text="Nothing matches. Try another word." /></section> }.into_any()
                        } else {
                            view! { <section class="panel"><Empty icon=IconName::Info text="Nothing known yet. Add a detail, or paste a bio or message with Add from text." /></section> }.into_any()
                        };
                    }
                    Section::DETAILS.into_iter().filter_map(|s| {
                        let mut mine: Vec<DataPoint> = list.iter().filter(|d| d.kind.section() == s).cloned().collect();
                        // Kinds in their usual order; ones of a kind keep theirs.
                        mine.sort_by_key(|d| PointKind::ALL.iter().position(|k| *k == d.kind));
                        let first = PointKind::details().find(|k| k.section() == s)?;
                        (!mine.is_empty()).then(|| view! {
                            <section class="panel">
                                <header class="panel-head">
                                    <h2>{s.label()}</h2>
                                    <IconButton icon=IconName::Plus label=format!("Add to {}", s.label()) side="end" on_click=move || adding.set(Some(first)) />
                                </header>
                                {mine.into_iter().map(|d| view! { <PointItem d=d editing=editing /> }).collect_view()}
                            </section>
                        })
                    }).collect_view().into_any()
                }}
            </div>
            <div class="stack">
                <About />
                {move || {
                    let links = open.links.get();
                    (!links.is_empty()).then(|| view! {
                        <section class="panel">
                            <header class="panel-head">
                                <h2>"Connections"</h2>
                                <a class="link-btn" href=format!("/people/{}?tab=connections", open.id)>"See all"</a>
                            </header>
                            <MiniGraph name=open.name() photo=open.person.with(|p| p.avatar_sha.clone()) links=links />
                        </section>
                    })
                }}
            </div>
        </div>
        <Show when=move || pasting.get()><FromText on_close=move || pasting.set(false) /></Show>
    }
}

/// Name, nickname and summary. Saves when a box is left.
#[component]
fn About() -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let p = open.person.get_untracked();
    let name = RwSignal::new(p.name);
    let aka = RwSignal::new(p.aka.unwrap_or_default());
    let summary = RwSignal::new(p.summary);
    let save = move || {
        let input = PersonInput { name: name.get_untracked(), aka: opt(aka.get_untracked()), summary: summary.get_untracked() };
        let same = open.person.with_untracked(|p| p.name == input.name.trim() && p.aka == input.aka && p.summary == input.summary);
        if same {
            return;
        }
        if input.name.trim().is_empty() {
            name.set(open.person.with_untracked(|p| p.name.clone()));
            app.error("A person needs a name.");
            return;
        }
        app.run(api::update_person(open.id, input), move |p| open.person.set(p));
    };
    let created = open.person.with_untracked(|p| dom::fmt_date(p.created_at));
    let changed = move || time::relative(dom::now_ms(), open.person.with(|p| p.updated_at));
    view! {
        <section class="panel">
            <header class="panel-head"><h2>"About"</h2></header>
            <div class="panel-body form">
                <Field label="Name".to_string() value=name on_leave=save />
                <Field label="Also known as".to_string() value=aka hint="Nicknames, other spellings".to_string() on_leave=save />
                <label class="field">
                    <span class="field-label">"Summary"</span>
                    <textarea class="input" rows="5" placeholder="Who they are, in a few lines" prop:value=move || summary.get()
                        on:input=move |e| summary.set(event_target_value(&e)) on:change=move |_| save()></textarea>
                </label>
                <p class="muted">{move || format!("Added {created}. Changed {}.", changed())}</p>
            </div>
        </section>
    }
}

/// Finds details in pasted text; the user ticks what to keep.
#[component]
fn FromText(#[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let app = use_app();
    let open = use_open();
    let text = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let skipped = RwSignal::new(std::collections::HashSet::<usize>::new());
    let found = Memo::new(move |_| {
        let mine = open.points.get_untracked();
        extract::details(&text.get()).into_iter().filter(|p| !already_there(&mine, p)).collect::<Vec<_>>()
    });
    let kept = move || found.with(|f| skipped.with(|s| f.iter().enumerate().filter(|(i, _)| !s.contains(i)).map(|(_, p)| p.clone()).collect::<Vec<_>>()));
    let save = move |_| {
        let inputs: Vec<PointInput> = untrack(kept)
            .into_iter()
            .map(|p| PointInput { source: opt(source.get_untracked()), found_on: Some(dom::today_iso()), confidence: Confidence::Unverified, ..p })
            .collect();
        let accounts = inputs.iter().all(|p| p.kind == PointKind::Account);
        let text = format!("Added {}", kesteral_core::models::count(inputs.len() as i64, "detail", "details"));
        add(app, open, inputs, move || {
            app.say(text);
            if accounts {
                open.tab.set(Tab::Accounts);
            }
            on_close.run(());
        });
    };
    view! {
        <Modal title="Add from text" wide=true on_close=on_close>
            <div class="modal-body form">
                <label class="field">
                    <span class="field-label">"Text"</span>
                    <textarea class="input" rows="7" data-focus placeholder="Paste a bio, a message or a signature. Emails, phone numbers, links and more are picked out."
                        prop:value=move || text.get() on:input=move |e| { text.set(event_target_value(&e)); skipped.set(Default::default()) }></textarea>
                </label>
                {move || {
                    let list = found.get();
                    if list.is_empty() {
                        return (!text.with(|t| t.trim().is_empty())).then(|| view! { <p class="muted">"Nothing new found in this text."</p> }).into_any();
                    }
                    view! {
                        <ul class="finds">
                            {list.into_iter().enumerate().map(|(i, p)| {
                                let title = if p.kind.named_by_label() { p.label.clone().unwrap_or_else(|| p.kind.label().into()) } else { p.kind.label().into() };
                                view! {
                                    <li><label>
                                        <input type="checkbox" prop:checked=move || !skipped.with(|s| s.contains(&i)) on:change=move |_| skipped.update(|s| if !s.remove(&i) { s.insert(i); }) />
                                        <span class="point-key">{title}</span>
                                        <span>{p.value}</span>
                                    </label></li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
                <Field label="Where I found it".to_string() value=source hint="Site, link or person".to_string() />
            </div>
            <footer class="modal-foot">
                <button class="btn" on:click=move |_| on_close.run(())>"Cancel"</button>
                <button class="btn primary" disabled=move || kept().is_empty() on:click=save>
                    {move || match kept().len() { 0 => "Add details".to_string(), n => format!("Add {}", kesteral_core::models::count(n as i64, "detail", "details")) }}
                </button>
            </footer>
        </Modal>
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::point;
    use super::*;

    #[test]
    fn details_read_naturally() {
        let mut d = point(1, PointKind::Birthday, "1990-01-05");
        d.source = Some("Facebook".into());
        d.found_on = Some("2026-02-03".into());
        let (main, lines) = describe(&d, (2026, 12, 22));
        assert_eq!(main, time::friendly_date("1990-01-05"));
        assert_eq!(lines, ["36 years old".to_string(), format!("Found at Facebook on {}", time::friendly_date("2026-02-03"))]);

        let mut e = point(2, PointKind::Email, "a@b.c");
        e.label = Some("Work".into());
        assert_eq!(describe(&e, (2026, 1, 1)).1, ["Work"]);
    }

    #[test]
    fn links_lead_to_the_right_place() {
        let mut a = point(1, PointKind::Account, "octocat");
        a.label = Some("GitHub".into());
        assert_eq!(link_for(&a).unwrap().0, "https://github.com/octocat");
        assert_eq!(link_for(&point(2, PointKind::Domain, "example.com")).unwrap().0, "https://example.com");
        assert!(link_for(&point(3, PointKind::Email, "a@b.c")).is_none());
    }

    #[test]
    fn passwords_are_never_searched() {
        let mut a = point(1, PointKind::Account, "x");
        a.extra.insert(fields::PASSWORD.into(), "hunter2".into());
        assert!(!words(&a).contains(&"hunter2"));
    }
}
