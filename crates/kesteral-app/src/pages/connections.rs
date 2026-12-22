//! Connections: everyone as a graph or a list, filters, and how two people are connected.

use std::collections::{BTreeSet, HashMap, HashSet};

use kesteral_core::graph::{both_know, path};
use kesteral_core::models::{GraphData, GraphLink, GraphPerson};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};

use super::PageHead;
use crate::api;
use crate::app::{load, show};
use crate::graph::{GraphCanvas, Trail};
use crate::icons::{Icon, IconName};
use crate::ui::{Choice, Empty, Feathers, IconButton, PersonAvatar, PickItem, Picker, Rating, Switch, VirtualList};

#[derive(Clone, PartialEq, Default)]
struct Filters {
    relation: String,
    tag: String,
    strength: i64,
    alone: bool,
}

/// The part of the graph that passes the filters. People without a connection only show when asked for.
fn filter(d: &GraphData, f: &Filters) -> GraphData {
    let tagged = |p: &GraphPerson| f.tag.is_empty() || p.tags.contains(&f.tag);
    let allowed: HashSet<i64> = d.people.iter().filter(|p| tagged(p)).map(|p| p.id).collect();
    let links: Vec<GraphLink> = d
        .links
        .iter()
        .filter(|l| {
            l.strength >= f.strength
                && (f.relation.is_empty() || l.relation.eq_ignore_ascii_case(&f.relation))
                && allowed.contains(&l.from)
                && allowed.contains(&l.to)
        })
        .cloned()
        .collect();
    let linked: HashSet<i64> = links.iter().flat_map(|l| [l.from, l.to]).collect();
    let people = d.people.iter().filter(|p| linked.contains(&p.id) || (f.alone && allowed.contains(&p.id))).cloned().collect();
    GraphData { people, links }
}

fn options<'a>(any: &str, values: impl Iterator<Item = &'a String>) -> Vec<PickItem> {
    let mut seen = BTreeSet::new();
    let item = |key: &str, label: &str| PickItem { key: key.into(), label: label.into(), aliases: Vec::new(), hint: None };
    let mut out = vec![item("", any)];
    out.extend(values.filter(|v| !v.is_empty() && seen.insert(v.to_lowercase())).map(|v| item(v, v)));
    out
}

#[component]
pub fn Connections() -> impl IntoView {
    let data = load(api::get_graph);
    let as_list = RwSignal::new(false);
    view! {
        <PageHead title="Connections">
            <Choice
                label="Show as"
                options={vec![(false, "Graph".to_string()), (true, "List".to_string())]}
                value=as_list
                on_pick=move |v| as_list.set(v)
            />
        </PageHead>
        {show(data, move |d: GraphData| {
            if d.links.is_empty() {
                return view! {
                    <section class="panel">
                        <Empty icon=IconName::Connections text="No one is connected yet. Open someone's profile and choose Add connection.">
                            <a class="btn primary" href="/people">"Open People"</a>
                        </Empty>
                    </section>
                }.into_any();
            }
            view! { <Explorer d=d as_list=as_list /> }.into_any()
        })}
    }
}

#[component]
fn Explorer(d: GraphData, as_list: RwSignal<bool>) -> impl IntoView {
    let navigate = use_navigate();
    let query = use_query_map();
    let relation = RwSignal::new(String::new());
    let tag = RwSignal::new(String::new());
    let strength = RwSignal::new(1i64);
    let alone = RwSignal::new(false);
    let find = RwSignal::new(String::new());
    let from = RwSignal::new(query.with_untracked(|q| q.get("from")).unwrap_or_default());
    let to = RwSignal::new(String::new());

    let relations = options("Any kind", d.links.iter().map(|l| &l.relation));
    let tags = options("Any tag", d.people.iter().flat_map(|p| p.tags.iter()));
    let people: Vec<PickItem> = d
        .people
        .iter()
        .map(|p| PickItem { key: p.id.to_string(), label: p.name.clone(), aliases: Vec::new(), hint: None })
        .collect();
    let has_tags = tags.len() > 1;
    let all = StoredValue::new(d);

    let shown = Memo::new(move |_| {
        let f = Filters { relation: relation.get(), tag: tag.get(), strength: strength.get(), alone: alone.get() };
        all.with_value(|d| filter(d, &f))
    });
    let two = move || Some((from.get().parse::<i64>().ok()?, to.get().parse::<i64>().ok()?)).filter(|(a, b)| a != b);
    let trail = Memo::new(move |_| {
        let Some((a, b)) = two() else { return Trail::default() };
        all.with_value(|d| path(&d.links, a, b)).map(|(people, links)| Trail { people, links }).unwrap_or_default()
    });
    let focus = Memo::new(move |_| find.get().parse::<i64>().ok());
    let open = Callback::new(move |id: i64| navigate(&format!("/people/{id}?tab=connections"), Default::default()));

    view! {
        <div class="explorer">
            <section class="panel explorer-view">
                {move || if as_list.get() {
                    view! { <LinkList data=shown /> }.into_any()
                } else {
                    view! { <GraphCanvas data=shown trail=trail focus=focus on_open=open /> }.into_any()
                }}
                <Show when=move || shown.with(|s| s.people.is_empty())>
                    <div class="over"><Empty icon=IconName::Filter text="Nothing passes these filters. Pick another kind, tag or strength." /></div>
                </Show>
            </section>
            <aside class="stack">
                <section class="panel">
                    <div class="panel-body form">
                        <div class="field"><span class="field-label">"Find someone"</span><Picker items=people.clone() value=find label="Find someone" /></div>
                        <div class="field"><span class="field-label">"Kind of connection"</span><Picker items=relations value=relation label="Kind of connection" /></div>
                        {has_tags.then(|| view! { <div class="field"><span class="field-label">"Tag"</span><Picker items=tags value=tag label="Tag" /></div> })}
                        <div class="field">
                            <span class="field-label">"At least this strong"</span>
                            <Choice label="At least this strong" options={(1..=5).map(|n| (n, n.to_string())).collect::<Vec<_>>()} value=strength on_pick=move |n| strength.set(n) />
                        </div>
                        <Switch label="Show people without connections" on=alone on_change=move |v| alone.set(v) />
                    </div>
                </section>
                <section class="panel">
                    <header class="panel-head">
                        <h2>"How are these two connected?"</h2>
                        <Show when=move || !from.with(String::is_empty) || !to.with(String::is_empty)>
                            <IconButton icon=IconName::Close label="Clear" side="end" on_click=move || { from.set(String::new()); to.set(String::new()) } />
                        </Show>
                    </header>
                    <div class="panel-body form">
                        <Picker items=people.clone() value=from label="First person" hint="First person" />
                        <Picker items=people.clone() value=to label="Second person" hint="Second person" />
                    </div>
                    {move || two().map(|(a, b)| all.with_value(|d| view! { <Between d=d.clone() a=a b=b trail=trail.get() /> }))}
                </section>
            </aside>
        </div>
    }
}

/// The chain between two people, and who they both know.
#[component]
fn Between(d: GraphData, a: i64, b: i64, trail: Trail) -> impl IntoView {
    let people: HashMap<i64, GraphPerson> = d.people.iter().map(|p| (p.id, p.clone())).collect();
    let person = |id: &i64| people.get(id).map(|p| view! {
        <a class="chain-person" href=format!("/people/{id}")>
            <PersonAvatar name=p.name.clone() photo=p.avatar_sha.clone() size="xs" />
            {p.name.clone()}
        </a>
    });
    let shared = both_know(&d.links, a, b);
    let chain = if trail.people.is_empty() {
        view! { <p class="panel-body muted">"There's no chain of connections between them yet."</p> }.into_any()
    } else {
        let steps = trail.people.iter().enumerate().map(|(i, id)| {
            let how = i.checked_sub(1).and_then(|j| d.links.iter().find(|l| l.id == trail.links[j])).map(|l| {
                let how = if l.relation.is_empty() { "Connected".to_string() } else { l.relation.clone() };
                view! { <li class="chain-how"><Feathers filled=l.strength of=5 />{how}</li> }
            });
            view! { {how}<li>{person(id)}</li> }
        }).collect_view();
        view! { <ol class="chain">{steps}</ol> }.into_any()
    };
    view! {
        {chain}
        {(!shared.is_empty()).then(|| view! {
            <div class="panel-section">
                <h3 class="label">"People they both know"</h3>
                <ul class="chain">{shared.iter().map(|id| view! { <li>{person(id)}</li> }).collect_view()}</ul>
            </div>
        })}
    }
}

#[derive(Clone)]
struct LinkRow {
    link: GraphLink,
    a: String,
    b: String,
}

#[component]
fn LinkList(data: Memo<GraphData>) -> impl IntoView {
    let rows = Memo::new_with_compare(
        move |_| {
            data.with(|d| {
                let names: HashMap<i64, &String> = d.people.iter().map(|p| (p.id, &p.name)).collect();
                let name = |id| names.get(&id).map(|n| n.to_string()).unwrap_or_default();
                let mut rows: Vec<LinkRow> =
                    d.links.iter().map(|l| LinkRow { a: name(l.from), b: name(l.to), link: l.clone() }).collect();
                rows.sort_by(|x, y| y.link.strength.cmp(&x.link.strength).then_with(|| x.a.to_lowercase().cmp(&y.a.to_lowercase())));
                rows
            })
        },
        |_, _| true,
    );
    view! {
        <VirtualList items=rows height=45.0 render=|r: LinkRow| {
            let l = r.link;
            view! {
                <div class="row link-row">
                    <span class="link-ends">
                        <a href=format!("/people/{}", l.from)>{r.a}</a>
                        <Icon name=if l.two_way { IconName::Both } else { IconName::ArrowRight } small=true />
                        <span class="visually-hidden">{if l.two_way { "and" } else { "to" }}</span>
                        <a href=format!("/people/{}", l.to)>{r.b}</a>
                    </span>
                    <span class="link-how">{l.relation}</span>
                    <span class="link-strength" title=format!("Strength {} of 5", l.strength)><Feathers filled=l.strength of=5 /></span>
                    <Rating value=l.confidence />
                </div>
            }
        } />
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kesteral_core::models::Confidence;

    #[test]
    fn filters_hide_links_and_people_left_alone() {
        let p = |id, tag: &str| GraphPerson { id, name: id.to_string(), avatar_sha: None, is_empty: false, tags: vec![tag.into()] };
        let l = |id, from, to, relation: &str, strength| GraphLink {
            id, from, to, relation: relation.into(), strength, two_way: true, confidence: Confidence::Likely,
        };
        let d = GraphData {
            people: vec![p(1, "x"), p(2, "x"), p(3, "y"), p(4, "x")],
            links: vec![l(1, 1, 2, "Friend", 2), l(2, 2, 3, "Family", 5)],
        };
        let ids = |f: Filters| filter(&d, &f).people.iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(Filters::default()), [1, 2, 3]);
        assert_eq!(ids(Filters { relation: "friend".into(), ..Default::default() }), [1, 2]);
        assert_eq!(ids(Filters { strength: 3, ..Default::default() }), [2, 3]);
        assert_eq!(ids(Filters { tag: "x".into(), ..Default::default() }), [1, 2]);
        assert_eq!(ids(Filters { alone: true, ..Default::default() }), [1, 2, 3, 4]);
    }
}
