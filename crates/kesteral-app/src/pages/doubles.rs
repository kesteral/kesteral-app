//! Find doubles: profiles that look like the same person, combined side by side.

use kesteral_core::models::{CombineInput, DoublePair, PersonSummary, Profile};
use leptos::prelude::*;

use super::dashboard::contents;
use super::PageHead;
use crate::api;
use crate::app::{load, show, use_app};
use crate::icons::{Icon, IconName};
use crate::ui::{opt, person_items, Choice, Empty, Field, Modal, PersonAvatar, Picker};

#[component]
pub fn Doubles() -> impl IntoView {
    let app = use_app();
    let pairs = load(api::find_doubles);
    let people = load(api::list_people);
    let combining = RwSignal::new(None::<(i64, i64)>);
    let picking = RwSignal::new(false);
    view! {
        <PageHead title="Find doubles">
            <button class="btn" on:click=move |_| picking.set(true)><Icon name=IconName::Doubles small=true />"Combine two people"</button>
        </PageHead>
        {show(pairs, move |list: Vec<DoublePair>| {
            if list.is_empty() {
                return view! {
                    <section class="panel">
                        <Empty icon=IconName::Doubles text="No doubles found. People who share an email, phone, username or name show up here." />
                    </section>
                }.into_any();
            }
            list.into_iter().map(|p| {
                let (a, b) = (p.a.id, p.b.id);
                view! {
                    <section class="panel">
                        <div class="pair-people"><Side p=p.a /><Side p=p.b /></div>
                        <div class="pair-foot">
                            <span class="pair-why">{p.reasons.join(" · ")}</span>
                            <button class="btn" on:click=move |_| app.run(api::not_a_double(a, b), move |()| app.refresh())>"Different people"</button>
                            <button class="btn primary" on:click=move |_| combining.set(Some((a, b)))>"Combine"</button>
                        </div>
                    </section>
                }
            }).collect_view().into_any()
        })}
        <Show when=move || picking.get()>
            <PickTwo
                people=people.get().and_then(Result::ok).unwrap_or_default()
                on_close=move || picking.set(false)
                on_pick=Callback::new(move |two| { picking.set(false); combining.set(Some(two)) })
            />
        </Show>
        {move || combining.get().map(|(a, b)| view! { <Combine a=a b=b on_close=move || combining.set(None) /> })}
    }
}

#[component]
fn Side(p: PersonSummary) -> impl IntoView {
    let facts = contents(&p);
    view! {
        <a class="row" href=format!("/people/{}", p.id)>
            <PersonAvatar name=p.name.clone() photo=p.avatar_sha size="lg" />
            <span class="row-main">
                <span class="row-title">{p.name}</span>
                <span class="row-sub">{facts}</span>
                {p.aka.map(|a| view! { <span class="row-sub">{format!("Also known as {a}")}</span> })}
            </span>
        </a>
    }
}

#[component]
fn PickTwo(people: Vec<PersonSummary>, #[prop(into)] on_close: Callback<()>, on_pick: Callback<(i64, i64)>) -> impl IntoView {
    let items = person_items(&people);
    let (a, b) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let both = move || Some((a.get().parse::<i64>().ok()?, b.get().parse::<i64>().ok()?)).filter(|(a, b)| a != b);
    view! {
        <Modal title="Combine two people" on_close=on_close>
            <div class="modal-body form">
                <div class="field"><span class="field-label">"First person"</span><Picker items=items.clone() value=a label="First person" focus=true /></div>
                <div class="field"><span class="field-label">"Second person"</span><Picker items=items value=b label="Second person" /></div>
            </div>
            <footer class="modal-foot">
                <button class="btn" on:click=move |_| on_close.run(())>"Cancel"</button>
                <button class="btn primary" disabled=move || both().is_none() on:click=move |_| if let Some(two) = both() { on_pick.run(two) }>"Compare them"</button>
            </footer>
        </Modal>
    }
}

/// Both nicknames, and the name that isn't kept, so nobody becomes harder to find.
fn joined_aka(keep: &str, parts: &[Option<&str>]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for p in parts.iter().flatten().flat_map(|p| p.split(',')).map(str::trim) {
        if !p.is_empty() && !p.eq_ignore_ascii_case(keep.trim()) && !out.iter().any(|o| o.eq_ignore_ascii_case(p)) {
            out.push(p);
        }
    }
    out.join(", ")
}

fn joined_summary(a: &str, b: &str) -> String {
    let (a, b) = (a.trim(), b.trim());
    match (a.is_empty(), b.is_empty() || a == b) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a}\n\n{b}"),
    }
}

#[component]
fn Combine(a: i64, b: i64, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let both = load(move || async move { Ok((api::get_profile(a).await?, api::get_profile(b).await?)) });
    view! {
        <Modal title="Combine" wide=true on_close=on_close>
            {show(both, move |(a, b): (Profile, Profile)| view! { <CombineForm a=a b=b on_close=on_close /> })}
        </Modal>
    }
}

#[component]
fn CombineForm(a: Profile, b: Profile, on_close: Callback<()>) -> impl IntoView {
    let app = use_app();
    let fullness = |p: &Profile| p.points.len() + p.files.len() + p.notes.len() + p.connections.len();
    let (keep, gone) = if fullness(&b) > fullness(&a) { (b, a) } else { (a, b) };
    let (ids, k, g) = ((keep.person.id, gone.person.id), keep.person.clone(), gone.person.clone());
    let use_gone_name = RwSignal::new(false);
    let name = RwSignal::new(k.name.clone());
    let aka = RwSignal::new(joined_aka(&k.name, &[k.aka.as_deref(), g.aka.as_deref(), Some(&g.name)]));
    let summary = RwSignal::new(joined_summary(&k.summary, &g.summary));
    let use_gone_photo = RwSignal::new(k.avatar_sha.is_none() && g.avatar_sha.is_some());
    let photos = StoredValue::new((k.avatar_sha.clone(), g.avatar_sha.clone()));
    let two_photos = k.avatar_sha.is_some() && g.avatar_sha.is_some() && k.avatar_sha != g.avatar_sha;
    let names = StoredValue::new((k.name.clone(), g.name.clone(), k.aka.clone(), g.aka.clone()));
    let pick_name = move |other: bool| {
        use_gone_name.set(other);
        names.with_value(|(kn, gn, ka, ga)| {
            let (keep, drop) = if other { (gn, kn) } else { (kn, gn) };
            name.set(keep.clone());
            aka.set(joined_aka(keep, &[ka.as_deref(), ga.as_deref(), Some(drop)]));
        });
    };
    let column = |p: &Profile| {
        let list = p.points.iter().take(8).map(|d| view! { <dt>{d.title().to_string()}</dt><dd>{d.value.clone()}</dd> }).collect_view();
        let more = p.points.len().saturating_sub(8);
        view! {
            <div class="compare-side">
                <div class="compare-head"><PersonAvatar name=p.person.name.clone() photo=p.person.avatar_sha.clone() size="lg" /><strong>{p.person.name.clone()}</strong></div>
                {if p.points.is_empty() { view! { <p class="muted">"No details yet"</p> }.into_any() } else { view! { <dl class="facts">{list}</dl> }.into_any() }}
                {(more > 0).then(|| view! { <p class="muted">{format!("and {more} more")}</p> })}
            </div>
        }
    };
    let save = move |_| {
        let input = CombineInput {
            keep: ids.0,
            remove: ids.1,
            name: name.get_untracked(),
            aka: opt(aka.get_untracked()),
            summary: summary.get_untracked(),
            avatar_sha: photos.with_value(|p| if use_gone_photo.get_untracked() { p.1.clone() } else { p.0.clone() }),
        };
        app.run(api::combine(input), move |()| {
            app.say(format!("Combined into {}", name.get_untracked()));
            on_close.run(());
            app.refresh();
        });
    };
    view! {
        <div class="modal-body form">
            <div class="compare">{column(&keep)}{column(&gone)}</div>
            {(k.name != g.name).then(|| view! {
                <div class="field"><span class="field-label">"Which name to use"</span>
                    <Choice label="Which name to use" options={vec![(false, k.name.clone()), (true, g.name.clone())]} value=use_gone_name on_pick=pick_name />
                </div>
            })}
            {two_photos.then(|| view! {
                <div class="field"><span class="field-label">"Which photo to use"</span>
                    <Choice label="Which photo to use" options={vec![(false, format!("From {}", k.name)), (true, format!("From {}", g.name))]} value=use_gone_photo on_pick=move |v| use_gone_photo.set(v) />
                </div>
            })}
            <div class="form-row">
                <Field label="Name".to_string() value=name grow=true />
                <Field label="Also known as".to_string() value=aka grow=true />
            </div>
            <label class="field"><span class="field-label">"Summary"</span>
                <textarea class="input" rows="3" prop:value=move || summary.get() on:input=move |e| summary.set(event_target_value(&e))></textarea>
            </label>
            <p class="muted">"Details, notes, files and connections from both are kept. Anything they share is kept once. The second profile goes to Recently deleted."</p>
        </div>
        <footer class="modal-foot">
            <button class="btn" on:click=move |_| on_close.run(())>"Cancel"</button>
            <button class="btn primary" disabled=move || name.read().trim().is_empty() on:click=save>"Combine"</button>
        </footer>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combining_keeps_every_name_and_both_summaries() {
        assert_eq!(joined_aka("Ana Lopez", &[Some("Ani, ana lopez"), Some("ANI"), Some("A. Lopez")]), "Ani, A. Lopez");
        assert_eq!(joined_summary("One", " "), "One");
        assert_eq!(joined_summary("", "Two"), "Two");
        assert_eq!(joined_summary("One", "One"), "One");
        assert_eq!(joined_summary("One", "Two"), "One\n\nTwo");
    }
}
