//! User search: pick a person, then look their usernames up on many websites. The only page that goes
//! online, and only after the user agreed in a dialog. The answer is saved, so it asks once.

use kesteral_core::fields;
use kesteral_core::models::{DataPoint, Extra, PersonSummary, PointInput, PointKind};
use kesteral_core::usersearch::{self, Hit, Outcome};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_query_map;
use send_wrapper::SendWrapper;

use super::PageHead;
use crate::app::{load, show, use_app};
use crate::icons::{Icon, IconName};
use crate::prefs::use_prefs;
use crate::ui::{person_items, Empty, ErrorNote, IconButton, Modal, Picker};
use crate::{api, dom};

fn has_account(points: &[DataPoint], site: &str, username: &str) -> bool {
    points.iter().any(|p| {
        p.kind == PointKind::Account
            && p.label.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(site))
            && p.value.trim_start_matches('@').eq_ignore_ascii_case(username)
    })
}

/// A found account, ready to add to a profile.
fn as_account(hit: &Hit) -> PointInput {
    PointInput {
        label: Some(hit.site.clone()),
        extra: Extra::from([(fields::URL.to_string(), hit.url.clone())]),
        source: Some("User search".into()),
        found_on: Some(dom::today_iso()),
        ..PointInput::new(PointKind::Account, hit.username.clone())
    }
}

/// The current search, shared by the form and the results.
#[derive(Clone, Copy)]
struct Search {
    person: RwSignal<String>,
    points: RwSignal<Vec<DataPoint>>,
    usernames: RwSignal<Vec<String>>,
    /// The usernames the results are for.
    searched: RwSignal<Vec<String>>,
    hits: RwSignal<Vec<Hit>>,
    run: RwSignal<u32>,
    running: RwSignal<bool>,
    error: RwSignal<Option<String>>,
}

impl Search {
    fn start(self) {
        let names = self.usernames.get_untracked();
        let id = (dom::now_ms() as u64 % u64::from(u32::MAX)) as u32 | 1;
        self.run.set(id);
        self.hits.set(Vec::new());
        self.searched.set(names.clone());
        self.error.set(None);
        self.running.set(true);
        spawn_local(async move {
            let result = api::user_search(id, names).await;
            if self.run.try_get_untracked() == Some(id) {
                self.running.set(false);
                self.error.set(result.err());
            }
        });
    }

    fn stop(self) {
        self.run.set(0);
        self.running.set(false);
        spawn_local(async { drop(api::stop_user_search().await) });
    }

    fn total(self) -> usize {
        self.searched.with(Vec::len) * usersearch::automatic().count()
    }
}

#[component]
pub fn UserSearch() -> impl IntoView {
    let query = use_query_map();
    let people = load(api::list_people);
    let s = Search {
        person: RwSignal::new(query.with_untracked(|q| q.get("person")).unwrap_or_default()),
        points: RwSignal::new(Vec::new()),
        usernames: RwSignal::new(Vec::new()),
        searched: RwSignal::new(Vec::new()),
        hits: RwSignal::new(Vec::new()),
        run: RwSignal::new(0),
        running: RwSignal::new(false),
        error: RwSignal::new(None),
    };
    // A new person: load their details and pick out the usernames.
    Effect::new(move |_| {
        let Ok(id) = s.person.get().parse::<i64>() else { return };
        if s.running.get_untracked() {
            s.stop();
        }
        s.hits.set(Vec::new());
        s.searched.set(Vec::new());
        s.error.set(None);
        spawn_local(async move {
            match api::get_profile(id).await {
                Ok(p) if s.person.try_get_untracked() == Some(id.to_string()) => {
                    let named = p.points.iter().filter(|p| matches!(p.kind, PointKind::Username | PointKind::Account));
                    s.usernames.set(usersearch::usernames_from(named.map(|p| p.value.as_str())));
                    s.points.set(p.points);
                }
                Ok(_) => {}
                Err(e) => s.error.set(Some(e)),
            }
        });
    });
    let stop_listening = SendWrapper::new(api::on_user_search(move |hit| {
        if Some(hit.run) == s.run.try_get_untracked() {
            s.hits.update(|h| h.push(hit));
        }
    }));
    on_cleanup(move || {
        (stop_listening.take())();
        if s.running.get_untracked() {
            spawn_local(async { drop(api::stop_user_search().await) });
        }
    });

    view! {
        <PageHead title="User search" />
        {show(people, move |list: Vec<PersonSummary>| {
            if list.is_empty() {
                return view! {
                    <section class="panel">
                        <Empty icon=IconName::People text="Add a person first, then search for their usernames here.">
                            <a class="btn primary" href="/people?new=1"><Icon name=IconName::Plus small=true />"Add person"</a>
                        </Empty>
                    </section>
                }.into_any();
            }
            view! {
                <section class="panel panel-body form">
                    <div class="field narrow">
                        <span class="field-label">"Person"</span>
                        <Picker items=person_items(&list) value=s.person label="Person" />
                    </div>
                    <Show when=move || !s.person.with(String::is_empty)><Setup s=s /></Show>
                </section>
            }.into_any()
        })}
        {move || s.error.get().map(|e| view! { <ErrorNote text=e /> })}
        <For each=move || s.searched.get() key=String::clone let:u><Results username=u s=s /></For>
    }
}

#[component]
fn Setup(s: Search) -> impl IntoView {
    let app = use_app();
    let prefs = use_prefs();
    let typed = RwSignal::new(String::new());
    let asking = RwSignal::new(false);
    let add_typed = move || {
        if typed.with_untracked(|t| t.trim().is_empty()) {
            return;
        }
        let Some(u) = usersearch::clean_username(&typed.get_untracked()) else {
            app.error("Use letters, numbers, dots, dashes or underscores, with no spaces.");
            return;
        };
        s.usernames.update(|l| if !l.iter().any(|x| x.eq_ignore_ascii_case(&u)) { l.push(u) });
        typed.set(String::new());
    };
    let search = move || {
        add_typed();
        if s.usernames.with_untracked(Vec::is_empty) {
            app.error("Type a username first.");
        } else if prefs.with(|p| p.online_agreed) {
            s.start()
        } else {
            asking.set(true)
        }
    };
    // The answer has to be saved before the shell lets a search through.
    let agree = move || {
        asking.set(false);
        let mut settings = prefs.get();
        settings.online_agreed = true;
        app.run(api::save_settings(settings), move |()| {
            prefs.update(|p| p.online_agreed = true);
            s.start();
        });
    };
    view! {
        <div class="field">
            <span class="field-label">"Usernames to look for"</span>
            <div class="chips">
                {move || s.usernames.get().into_iter().map(|u| {
                    let gone = u.clone();
                    view! {
                        <span class="chip">
                            {u.clone()}
                            <IconButton icon=IconName::Close label=format!("Remove {u}") on_click=move || s.usernames.update(|l| l.retain(|x| *x != gone)) />
                        </span>
                    }
                }).collect_view()}
                <input class="input add" type="text" placeholder="Add username" aria-label="Add username" spellcheck="false"
                    prop:value=move || typed.get()
                    on:input=move |e| typed.set(event_target_value(&e))
                    on:keydown=move |e| if e.key() == "Enter" { add_typed() } />
            </div>
        </div>
        <div class="search-go">
            {move || if s.running.get() {
                view! { <button class="btn" on:click=move |_| s.stop()><Icon name=IconName::Close small=true />"Stop"</button> }.into_any()
            } else {
                view! { <button class="btn primary" on:click=move |_| search()><Icon name=IconName::Globe small=true />"Search online"</button> }.into_any()
            }}
            <Show when=move || s.running.get() || !s.hits.with(Vec::is_empty)>
                <span class="bar" aria-hidden="true">
                    <span style:width=move || format!("{:.1}%", s.hits.with(Vec::len) as f64 / s.total().max(1) as f64 * 100.0)></span>
                </span>
                <span class="muted" role="status">{move || format!("Checked {} of {} sites", s.hits.with(Vec::len), s.total())}</span>
            </Show>
        </div>
        <Show when=move || asking.get()>
            <Modal title="Go online?" on_close=move || asking.set(false)>
                <div class="modal-body">
                    <p>{format!(
                        "Kesteral will visit {} websites and ask whether {} has an account there. The sites see the username and your \
                         internet address, like any visit. Nothing else from Kesteral is sent. You'll only be asked this once.",
                        usersearch::automatic().count(),
                        s.usernames.get_untracked().join(", ")
                    )}</p>
                </div>
                <footer class="modal-foot">
                    <button class="btn" on:click=move |_| asking.set(false)>"Cancel"</button>
                    <button class="btn primary" data-focus on:click=move |_| agree()>"Go online"</button>
                </footer>
            </Modal>
        </Show>
    }
}

#[component]
fn Results(username: String, s: Search) -> impl IntoView {
    let app = use_app();
    let name = username.clone();
    let mine = Memo::new(move |_| {
        s.hits.with(|h| {
            let mut l: Vec<Hit> = h.iter().filter(|x| x.username == name).cloned().collect();
            l.sort_by_key(|h| h.site.to_lowercase());
            l
        })
    });
    let found = Memo::new(move |_| mine.with(|m| m.iter().filter(|h| h.outcome == Outcome::Found).cloned().collect::<Vec<_>>()));
    let unknown = Memo::new(move |_| mine.with(|m| m.iter().filter(|h| matches!(h.outcome, Outcome::Unknown(_))).cloned().collect::<Vec<_>>()));
    let new = move || {
        found.with(|f| s.points.with(|p| f.iter().filter(|h| !has_account(p, &h.site, &h.username)).cloned().collect::<Vec<_>>()))
    };
    let add = move |hits: Vec<Hit>| {
        let Ok(id) = s.person.get_untracked().parse::<i64>() else { return };
        let text = match hits.as_slice() {
            [one] => format!("Added {} to the profile", one.site),
            many => format!("Added {} accounts to the profile", many.len()),
        };
        app.run(api::add_points(id, hits.iter().map(as_account).collect()), move |p| {
            s.points.update(|l| l.extend(p));
            app.say(text);
        });
    };
    let summary = move || {
        let (f, u, all) = (found.with(Vec::len), unknown.with(Vec::len), mine.with(Vec::len));
        let base = format!("Found on {f} · Not on {}", all - f - u);
        if u > 0 { format!("{base} · Couldn't check {u}") } else { base }
    };
    let manual = usersearch::manual_only().map(|l| {
        let url = usersearch::fill(l.profile, &username);
        view! { <button class="tag" on:click=move |_| app.open_link(url.clone())>{l.site}<Icon name=IconName::External small=true /></button> }
    }).collect_view();
    view! {
        <section class="panel">
            <header class="panel-head">
                <h2>{username.clone()}</h2>
                <span class="muted">{summary}</span>
                <span class="spacer"></span>
                <Show when=move || { new().len() > 1 }>
                    <button class="btn small" on:click=move |_| add(new())>{move || format!("Add all {} to profile", new().len())}</button>
                </Show>
            </header>
            <Show when=move || found.with(Vec::is_empty)>
                <p class="panel-body muted">{move || if s.running.get() { "Searching…" } else { "No accounts found on the sites Kesteral can check." }}</p>
            </Show>
            <ul class="list">
                <For each=move || found.get() key=|h| h.site.clone() let:h>
                    {
                        let (site, user, url) = (h.site.clone(), h.username.clone(), h.url.clone());
                        let on_profile = move || s.points.with(|p| has_account(p, &site, &user));
                        view! {
                            <li class="row">
                                <span class="row-key">{h.site.clone()}</span>
                                <span class="row-main"><span class="row-title">{h.url.clone()}</span></span>
                                <IconButton icon=IconName::External label="Open profile" on_click=move || app.open_link(url.clone()) />
                                {move || if on_profile() {
                                    view! { <span class="muted done-mark"><Icon name=IconName::Check small=true />"On profile"</span> }.into_any()
                                } else {
                                    let h = h.clone();
                                    view! { <button class="btn small" on:click=move |_| add(vec![h.clone()])>"Add to profile"</button> }.into_any()
                                }}
                            </li>
                        }
                    }
                </For>
            </ul>
            <Show when=move || !unknown.with(Vec::is_empty)>
                <details class="more">
                    <summary>{move || format!("Couldn't check {}", unknown.with(Vec::len))}</summary>
                    <ul class="list">
                        {move || unknown.get().into_iter().map(|h| {
                            let reason = if let Outcome::Unknown(r) = &h.outcome { r.clone() } else { String::new() };
                            view! {
                                <li class="row">
                                    <span class="row-key">{h.site.clone()}</span>
                                    <span class="row-main row-sub">{reason}</span>
                                    <button class="btn small" on:click=move |_| app.open_link(h.url.clone())>"Check yourself"</button>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </details>
            </Show>
            <div class="panel-section">
                <h3 class="label">"Check yourself"</h3>
                <div class="chips">{manual}</div>
            </div>
        </section>
    }
}
