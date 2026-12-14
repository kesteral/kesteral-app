//! User search: pick a person, then look their usernames up on many websites.
//! Kesteral only goes online after the user agrees in a dialog, every time.

use std::collections::BTreeMap;

use kesteral_core::fields;
use kesteral_core::models::{Confidence, DataPoint, PersonSummary, PointInput, PointKind};
use kesteral_core::usersearch::{self, Hit, Outcome, MAX_USERNAMES};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_query_map;

use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{today, use_toasts, Empty, ErrorNote, Loading, Modal, PickItem, Picker, Toasts};

fn today_iso() -> String {
    let (y, m, d) = today();
    format!("{y:04}-{m:02}-{d:02}")
}

fn has_account(points: &[DataPoint], site: &str, username: &str) -> bool {
    points.iter().any(|p| {
        p.kind == PointKind::Account
            && p.label.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(site))
            && p.value.trim_start_matches('@').eq_ignore_ascii_case(username)
    })
}

fn open(url: String, toasts: Toasts) {
    spawn_local(async move {
        if let Err(e) = api::open_link(&url).await {
            toasts.error(e)
        }
    });
}

#[component]
pub fn UserSearch() -> impl IntoView {
    let toasts = use_toasts();
    let query = use_query_map();

    let people = RwSignal::new(None::<Result<Vec<PersonSummary>, String>>);
    spawn_local(async move { people.set(Some(api::list_people().await)) });

    let person = RwSignal::new(query.with_untracked(|q| q.get("person")).unwrap_or_default());
    let points = RwSignal::new(Vec::<DataPoint>::new());
    let usernames = RwSignal::new(Vec::<String>::new());
    let typed = RwSignal::new(String::new());

    let searched = RwSignal::new(Vec::<String>::new());
    let hits = RwSignal::new(Vec::<Hit>::new());
    let run = RwSignal::new(0u32);
    let running = RwSignal::new(false);
    let asking = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    // A new person: load their details and pick out the usernames.
    Effect::new(move |_| {
        let Ok(id) = person.get().parse::<i64>() else { return };
        hits.set(Vec::new());
        searched.set(Vec::new());
        error.set(None);
        spawn_local(async move {
            match api::list_points(id).await {
                Ok(list) => {
                    let found = usersearch::usernames_from(
                        list.iter()
                            .filter(|p| matches!(p.kind, PointKind::Username | PointKind::Account))
                            .map(|p| p.value.as_str()),
                    );
                    usernames.set(found);
                    points.set(list);
                }
                Err(e) => error.set(Some(e)),
            }
        });
    });

    let stop_listening = api::on_user_search(move |hit| {
        if hit.run == run.get_untracked() {
            hits.update(|h| h.push(hit));
        }
    });
    let stop_listening = send_wrapper::SendWrapper::new(stop_listening);
    on_cleanup(move || {
        (stop_listening.take())();
        if running.get_untracked() {
            spawn_local(async move {
                let _ = api::stop_user_search().await;
            });
        }
    });

    let add_typed = move || {
        let Some(u) = usersearch::clean_username(&typed.get_untracked()) else {
            toasts.error("Use letters, numbers, dots, dashes or underscores, with no spaces.");
            return;
        };
        usernames.update(|list| {
            if !list.iter().any(|x| x.eq_ignore_ascii_case(&u)) {
                list.push(u);
            }
        });
        typed.set(String::new());
    };

    let start = move || {
        asking.set(false);
        let names: Vec<String> = usernames.get_untracked().into_iter().take(MAX_USERNAMES).collect();
        let id = (js_sys::Date::now() as u64 % u64::from(u32::MAX)) as u32 | 1;
        run.set(id);
        hits.set(Vec::new());
        searched.set(names.clone());
        error.set(None);
        running.set(true);
        spawn_local(async move {
            let result = api::user_search(id, &names).await;
            if run.get_untracked() == id {
                running.set(false);
                if let Err(e) = result {
                    error.set(Some(e));
                }
            }
        });
    };
    let stop = move || {
        run.set(0);
        running.set(false);
        spawn_local(async move {
            let _ = api::stop_user_search().await;
        });
    };

    let total = move || searched.with(Vec::len) * usersearch::automatic().count();
    let can_search = move || !running.get() && !usernames.with(Vec::is_empty);

    view! {
        <div class="page-head">
            <h1 class="page-title">"User search"</h1>
        </div>
        {move || match people.get() {
            None => view! { <section class="panel"><Loading /></section> }.into_any(),
            Some(Err(e)) => view! { <ErrorNote text=e /> }.into_any(),
            Some(Ok(list)) if list.is_empty() => view! {
                <section class="panel">
                    <Empty icon=IconName::People text="Add a person first, then search for their usernames here.">
                        <a class="btn primary" href="/people?new=1">
                            <Icon name=IconName::Plus small=true />
                            "Add person"
                        </a>
                    </Empty>
                </section>
            }
                .into_any(),
            Some(Ok(list)) => {
                let items: Vec<PickItem> = list
                    .iter()
                    .map(|p| PickItem {
                        key: p.id.to_string(),
                        label: p.name.clone(),
                        aliases: p.aka.iter().cloned().collect(),
                        hint: None,
                    })
                    .collect();
                view! {
                    <section class="panel search-setup">
                        <div class="search-person">
                            <Picker items=items value=person label="Person" />
                        </div>
                        <Show when=move || !person.get().is_empty()>
                            <div class="field">
                                <span class="field-label">"Usernames to look for"</span>
                                <div class="chips">
                                    {move || usernames
                                        .get()
                                        .into_iter()
                                        .enumerate()
                                        .map(|(i, u)| {
                                            let over = i >= MAX_USERNAMES;
                                            let remove = u.clone();
                                            view! {
                                                <span class="tag chip" class:faded=over>
                                                    <span class="mono">{u.clone()}</span>
                                                    <button
                                                        class="chip-x"
                                                        aria-label=format!("Remove {u}")
                                                        data-tip="Remove"
                                                        on:click=move |_| usernames.update(|l| l.retain(|x| *x != remove))
                                                    >
                                                        <Icon name=IconName::Close small=true />
                                                    </button>
                                                </span>
                                            }
                                        })
                                        .collect_view()}
                                    <label class="tag-add">
                                        <Icon name=IconName::Plus small=true />
                                        <input
                                            type="text"
                                            placeholder="Add username"
                                            aria-label="Add username"
                                            spellcheck="false"
                                            prop:value=move || typed.get()
                                            on:input=move |e| typed.set(event_target_value(&e))
                                            on:keydown=move |e| if e.key() == "Enter" { add_typed() }
                                        />
                                    </label>
                                </div>
                                <Show when=move || usernames.with(Vec::is_empty)>
                                    <p class="muted small">"No usernames on this profile yet. Type one above and press Enter."</p>
                                </Show>
                                <Show when=move || usernames.with(|u| u.len() > MAX_USERNAMES)>
                                    <p class="muted small">{format!("Only the first {MAX_USERNAMES} are searched at a time.")}</p>
                                </Show>
                            </div>
                            <div class="search-actions">
                                {move || if running.get() {
                                    view! {
                                        <button class="btn" on:click=move |_| stop()>
                                            <Icon name=IconName::Close small=true />
                                            "Stop"
                                        </button>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <button class="btn primary" disabled=move || !can_search() on:click=move |_| asking.set(true)>
                                            <Icon name=IconName::Globe small=true />
                                            "Search online"
                                        </button>
                                    }
                                        .into_any()
                                }}
                                <Show when=move || running.get() || !hits.with(Vec::is_empty)>
                                    <div class="search-progress">
                                        <div class="bar" aria-hidden="true">
                                            <span style:width=move || {
                                                let t = total().max(1);
                                                format!("{:.1}%", hits.with(Vec::len) as f64 / t as f64 * 100.0)
                                            }></span>
                                        </div>
                                        <span class="muted small" aria-live="polite">
                                            {move || format!("Checked {} of {} sites", hits.with(Vec::len), total())}
                                        </span>
                                    </div>
                                </Show>
                            </div>
                        </Show>
                    </section>
                }
                    .into_any()
            }
        }}
        {move || error.get().map(|e| view! { <ErrorNote text=e /> })}
        {move || searched
            .get()
            .into_iter()
            .map(|u| view! { <UsernameResults username=u hits=hits points=points person=person running=running /> })
            .collect_view()}
        <Show when=move || asking.get()>
            <Modal title="Go online?".to_string() on_close=move || asking.set(false)>
                <div class="modal-body">
                    <p class="modal-text">
                        {move || {
                            let names = usernames.get().into_iter().take(MAX_USERNAMES).collect::<Vec<_>>().join(", ");
                            format!(
                                "Kesteral will visit {} websites and ask whether {names} has an account there. \
                                 The sites see the username and your internet address, like any visit. \
                                 Nothing else from Kesteral is sent.",
                                usersearch::automatic().count()
                            )
                        }}
                    </p>
                </div>
                <footer class="modal-foot">
                    <button class="btn" on:click=move |_| asking.set(false)>"Cancel"</button>
                    <button class="btn primary" autofocus on:click=move |_| start()>"Go online"</button>
                </footer>
            </Modal>
        </Show>
    }
}

#[component]
fn UsernameResults(
    username: String,
    hits: RwSignal<Vec<Hit>>,
    points: RwSignal<Vec<DataPoint>>,
    person: RwSignal<String>,
    running: RwSignal<bool>,
) -> impl IntoView {
    let toasts = use_toasts();
    let name = StoredValue::new(username.clone());
    let mine = move |pick: fn(&Outcome) -> bool| {
        let u = name.get_value();
        hits.with(|h| {
            let mut list: Vec<Hit> = h.iter().filter(|x| x.username == u && pick(&x.outcome)).cloned().collect();
            list.sort_by_key(|h| h.site.to_lowercase());
            list
        })
    };
    let found = move || mine(|o| *o == Outcome::Found);
    let missing = move || mine(|o| *o == Outcome::NotFound).len();
    let unknown = move || mine(|o| matches!(o, Outcome::Unknown(_)));

    let add = move |hit: Hit| {
        let Ok(id) = person.get_untracked().parse::<i64>() else { return };
        let mut extra = BTreeMap::new();
        extra.insert(fields::URL.to_string(), hit.url.clone());
        let input = PointInput {
            kind: PointKind::Account,
            label: Some(hit.site.clone()),
            value: hit.username.clone(),
            extra,
            source: Some("User search".into()),
            found_on: Some(today_iso()),
            confidence: Confidence::Unverified,
        };
        spawn_local(async move {
            match api::add_point(id, &input).await {
                Ok(p) => {
                    points.update(|list| list.push(p));
                    toasts.show(format!("Added {} to the profile", hit.site));
                }
                Err(e) => toasts.error(e),
            }
        });
    };

    view! {
        <section class="panel search-result">
            <header class="panel-head">
                <h2 class="panel-title mono">{username.clone()}</h2>
                <span class="panel-meta">
                    {move || {
                        let f = found().len();
                        let mut parts = vec![format!("Found on {f}"), format!("Not on {}", missing())];
                        let u = unknown().len();
                        if u > 0 {
                            parts.push(format!("Couldn't check {u}"));
                        }
                        parts.join(" · ")
                    }}
                </span>
            </header>
            {move || {
                let list = found();
                if list.is_empty() {
                    let text = if running.get() { "Searching…" } else { "No accounts found on the sites Kesteral can check." };
                    view! { <p class="muted small search-note">{text}</p> }.into_any()
                } else {
                    view! {
                        <ul class="list">
                            {list
                                .into_iter()
                                .map(|hit| {
                                    let on_profile = {
                                        let (site, user) = (hit.site.clone(), hit.username.clone());
                                        move || points.with(|p| has_account(p, &site, &user))
                                    };
                                    let url = hit.url.clone();
                                    let for_add = hit.clone();
                                    view! {
                                        <li class="row hoverable">
                                            <span class="tag kind">{hit.site.clone()}</span>
                                            <span class="row-main">
                                                <div class="row-title mono selectable">{hit.url.clone()}</div>
                                            </span>
                                            <button
                                                class="btn icon-only"
                                                aria-label="Open profile"
                                                data-tip="Open profile"
                                                on:click=move |_| open(url.clone(), toasts)
                                            >
                                                <Icon name=IconName::External small=true />
                                            </button>
                                            {move || if on_profile() {
                                                view! { <span class="tag accent conf">"On profile"</span> }.into_any()
                                            } else {
                                                let h = for_add.clone();
                                                view! {
                                                    <button class="btn small" on:click=move |_| add(h.clone())>
                                                        <Icon name=IconName::Plus small=true />
                                                        "Add to profile"
                                                    </button>
                                                }
                                                    .into_any()
                                            }}
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
            {move || {
                let list = unknown();
                (!list.is_empty()).then(|| view! {
                    <details class="search-more">
                        <summary>{format!("Couldn't check {}", list.len())}</summary>
                        <ul class="list">
                            {list
                                .into_iter()
                                .map(|hit| {
                                    let url = hit.url.clone();
                                    let reason = match &hit.outcome {
                                        Outcome::Unknown(r) => r.clone(),
                                        _ => String::new(),
                                    };
                                    view! {
                                        <li class="row">
                                            <span class="tag kind">{hit.site.clone()}</span>
                                            <span class="row-main row-sub">{reason}</span>
                                            <button class="btn small" on:click=move |_| open(url.clone(), toasts)>
                                                <Icon name=IconName::External small=true />
                                                "Check yourself"
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    </details>
                })
            }}
            <div class="search-manual">
                <span class="field-label">"Check yourself"</span>
                <div class="chips">
                    {usersearch::manual_only()
                        .map(|l| {
                            let url = usersearch::fill(l.profile, &username);
                            view! {
                                <button class="tag link" data-tip="Opens in your browser" on:click=move |_| open(url.clone(), toasts)>
                                    {l.site}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
        </section>
    }
}
