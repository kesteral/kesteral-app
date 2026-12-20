//! Details and Accounts tabs: the About fields plus rated details in sections, and accounts with site presets.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use kesteral_core::fields::{self, normalize};
use kesteral_core::models::{Confidence, DataPoint, PersonInput, PointInput, PointKind};
use kesteral_core::{fuzzy, sites};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::use_profile;
use crate::api;
use crate::icons::{Icon, IconName};
use crate::ui::{
    confidence_class, copy_text, opt, today, use_toasts, ConfidencePicker, ConfirmDialog, Empty, PickItem, Picker,
    Toasts,
};

/// Details grouped the way they are shown. Accounts have their own tab.
const SECTIONS: &[(&str, &[PointKind])] = &[
    ("Personal", &[
        PointKind::FullName,
        PointKind::Gender,
        PointKind::Birthday,
        PointKind::Height,
        PointKind::Weight,
        PointKind::FavoriteColor,
        PointKind::Disorder,
        PointKind::IdNumber,
    ]),
    ("Family", &[PointKind::Family]),
    ("Location", &[PointKind::Location, PointKind::PastLocation, PointKind::Address]),
    ("Contact", &[PointKind::Phone, PointKind::Email, PointKind::Device]),
    ("Online", &[PointKind::Username, PointKind::Ip, PointKind::Domain, PointKind::Wallet]),
    ("Other", &[PointKind::Plate, PointKind::Event, PointKind::Custom]),
];

/// Who a Family detail is. Stored as the detail's label.
const FAMILY: &[&str] = &["Mom", "Dad"];

thread_local! {
    /// Account sites the user folded away; kept while the app runs, like the sidebar groups.
    static FOLDED_SITES: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Name of the group an account goes under, and the key it's grouped by.
fn site_group(d: &DataPoint) -> (String, String) {
    let name = d.label.clone().filter(|l| !l.trim().is_empty()).unwrap_or_else(|| sites::OTHER.name.to_string());
    let key = name.trim().to_lowercase();
    (name, key)
}

/// Accounts split into one group per site, in the order given.
fn group_by_site(list: Vec<DataPoint>) -> Vec<(String, String, Vec<DataPoint>)> {
    let mut groups: Vec<(String, String, Vec<DataPoint>)> = Vec::new();
    for d in list {
        let (name, key) = site_group(&d);
        match groups.iter_mut().find(|g| g.1 == key) {
            Some(g) => g.2.push(d),
            None => groups.push((name, key, vec![d])),
        }
    }
    groups
}

fn detail_kinds() -> Vec<PointKind> {
    SECTIONS.iter().flat_map(|(_, k)| k.iter().copied()).collect()
}

/// Words that should find a kind in the type picker.
fn kind_aliases(kind: PointKind) -> &'static [&'static str] {
    match kind {
        PointKind::Email => &["mail", "e-mail", "gmail", "outlook"],
        PointKind::Phone => &["number", "phone number", "mobile", "cell", "telephone"],
        PointKind::Username => &["handle", "nickname", "alias", "screen name"],
        PointKind::Address => &["street", "home", "house", "postal"],
        PointKind::Ip => &["ip address", "network", "vpn"],
        PointKind::Domain => &["website", "site", "url", "web"],
        PointKind::Wallet => &["crypto", "bitcoin", "btc", "ethereum", "eth"],
        PointKind::Plate => &["car", "license plate", "vehicle", "registration"],
        PointKind::IdNumber => &["passport", "ssn", "national id", "document", "id number"],
        PointKind::Custom => &["other", "field", "custom"],
        PointKind::Event => &["happened", "incident", "date", "timeline"],
        PointKind::Birthday => &["dob", "date of birth", "birth", "born", "age"],
        PointKind::Height => &["tall", "cm", "feet", "size"],
        PointKind::Weight => &["kg", "lbs", "pounds", "kilos"],
        PointKind::Location => &["country", "state", "city", "lives", "coordinates", "gps", "where"],
        PointKind::PastLocation => &["moved", "history", "previous", "lived", "former", "country history"],
        PointKind::Device => &["phone model", "iphone", "android", "samsung", "device", "which phone"],
        PointKind::FullName => &["name", "real name", "legal name", "first name", "last name", "surname", "maiden name"],
        PointKind::Gender => &["sex", "male", "female", "pronouns", "man", "woman"],
        PointKind::FavoriteColor => &["colour", "favourite color", "favourite colour", "likes"],
        PointKind::Disorder => &["condition", "diagnosis", "illness", "health", "mental", "adhd", "autism", "medical"],
        PointKind::Family => &["family name", "parent", "parents", "dad", "father", "papa", "mom", "mum", "mother", "mama"],
        PointKind::Account => &[],
    }
}

fn kind_items() -> Vec<PickItem> {
    detail_kinds()
        .into_iter()
        .map(|k| PickItem {
            key: k.as_db().into(),
            label: k.label().into(),
            aliases: kind_aliases(k).iter().map(|a| a.to_string()).collect(),
            hint: None,
        })
        .collect()
}

fn site_items() -> Vec<PickItem> {
    sites::SITES
        .iter()
        .chain(std::iter::once(&sites::OTHER))
        .map(|s| PickItem {
            key: s.name.into(),
            label: s.name.into(),
            aliases: s.aliases.iter().map(|a| a.to_string()).collect(),
            hint: s.id_label.filter(|_| s.name != sites::OTHER.name).map(str::to_string),
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Details,
    Accounts,
}

fn is_link(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    v.starts_with("http://") || v.starts_with("https://")
}

fn open_link(url: String, toasts: Toasts) {
    spawn_local(async move {
        if let Err(e) = api::open_link(&url).await {
            toasts.error(e);
        }
    });
}

/// All the text a detail can be found by in the search box.
fn search_words(d: &DataPoint) -> Vec<&str> {
    let mut words = vec![d.kind.label(), d.value.as_str()];
    words.extend(kind_aliases(d.kind).iter().copied());
    words.extend(d.label.as_deref());
    words.extend(d.source.as_deref());
    words.extend(d.extra.iter().filter(|(k, _)| k.as_str() != fields::PASSWORD).map(|(_, v)| v.as_str()));
    words
}

#[component]
pub fn DetailsTab() -> impl IntoView {
    view! {
        <div class="grid">
            <div class="col">
                <PointList mode=Mode::Details />
            </div>
            <div class="col">
                <About />
            </div>
        </div>
    }
}

#[component]
pub fn AccountsTab() -> impl IntoView {
    view! { <PointList mode=Mode::Accounts /> }
}

/// Name, nickname and summary. Each field saves when you leave it.
#[component]
fn About() -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let current = move || {
        profile.person.with_untracked(|p| {
            p.as_ref()
                .map(|p| PersonInput {
                    name: p.name.clone(),
                    aka: p.aka.clone(),
                    summary: p.summary.clone(),
                })
                .unwrap_or_default()
        })
    };
    let start = current();
    let name = RwSignal::new(start.name);
    let aka = RwSignal::new(start.aka.unwrap_or_default());
    let summary = RwSignal::new(start.summary);

    let save = move || {
        let input = PersonInput {
            name: name.get_untracked(),
            aka: opt(aka.get_untracked()),
            summary: summary.get_untracked(),
        };
        let before = current();
        if input.name.trim() == before.name && input.aka == before.aka && input.summary.trim() == before.summary {
            return;
        }
        if input.name.trim().is_empty() {
            name.set(before.name);
            toasts.error("A person needs a name.");
            return;
        }
        spawn_local(async move {
            match api::update_person(profile.id, &input).await {
                Ok(p) => profile.person.set(Some(p)),
                Err(e) => toasts.error(e),
            }
        });
    };

    view! {
        <section class="panel">
            <header class="panel-head">
                <h2 class="panel-title">"About"</h2>
            </header>
            <div class="panel-body form">
                <label class="field">
                    <span class="field-label">"Name"</span>
                    <input
                        class="input"
                        type="text"
                        prop:value=move || name.get()
                        on:input=move |e| name.set(event_target_value(&e))
                        on:change=move |_| save()
                    />
                </label>
                <label class="field">
                    <span class="field-label">"Also known as"</span>
                    <input
                        class="input"
                        type="text"
                        placeholder="Nicknames, other spellings"
                        prop:value=move || aka.get()
                        on:input=move |e| aka.set(event_target_value(&e))
                        on:change=move |_| save()
                    />
                </label>
                <label class="field">
                    <span class="field-label">"Summary"</span>
                    <textarea
                        class="input area"
                        rows="6"
                        placeholder="Who they are, in a few lines"
                        prop:value=move || summary.get()
                        on:input=move |e| summary.set(event_target_value(&e))
                        on:change=move |_| save()
                    ></textarea>
                </label>
            </div>
        </section>
    }
}

#[component]
fn PointList(mode: Mode) -> impl IntoView {
    let profile = use_profile();
    let toasts = use_toasts();
    let adding = RwSignal::new(false);
    let editing = RwSignal::new(None::<i64>);
    let deleting = RwSignal::new(None::<DataPoint>);
    let query = RwSignal::new(String::new());

    let kinds: Vec<PointKind> = match mode {
        Mode::Details => detail_kinds(),
        Mode::Accounts => vec![PointKind::Account],
    };
    let kinds = StoredValue::new(kinds);
    let items = Memo::new(move |_| {
        let q = query.get();
        let mut list: Vec<DataPoint> =
            profile.points.with(|p| p.iter().filter(|d| kinds.with_value(|k| k.contains(&d.kind))).cloned().collect());
        list.sort_by_key(|d| {
            let order = kinds.with_value(|k| k.iter().position(|x| *x == d.kind));
            let site = d.label.clone().unwrap_or_default().to_lowercase();
            (order, if mode == Mode::Accounts { site } else { String::new() }, d.created_at, d.id)
        });
        if q.trim().is_empty() {
            list
        } else {
            fuzzy::rank(&q, list, search_words)
        }
    });
    let searching = move || !query.with(|q| q.trim().is_empty());
    let folded = RwSignal::new(FOLDED_SITES.with(|f| f.borrow().clone()));
    let toggle_site = move |key: String| {
        folded.update(|f| {
            if !f.remove(&key) {
                f.insert(key);
            }
        });
        FOLDED_SITES.with(|f| *f.borrow_mut() = folded.get_untracked());
    };
    let (title, add_label, empty_text, search_hint) = match mode {
        Mode::Details => (
            "Details",
            "Add detail",
            "No details yet. Add a birthday, location, emails, phone numbers and anything else you find.",
            "Search details",
        ),
        Mode::Accounts => (
            "Accounts",
            "Add account",
            "No accounts yet. Add their Discord, Instagram, Roblox and other profiles.",
            "Search accounts",
        ),
    };

    let create = Callback::new(move |input: PointInput| {
        spawn_local(async move {
            match api::add_point(profile.id, &input).await {
                Ok(d) => {
                    profile.points.update(|p| p.push(d));
                    adding.set(false);
                    profile.person.update(|p| {
                        if let Some(p) = p {
                            p.is_empty = false;
                        }
                    });
                }
                Err(e) => toasts.error(e),
            }
        });
    });
    let confirm_delete = Callback::new(move |_| {
        let Some(d) = deleting.get_untracked() else { return };
        deleting.set(None);
        spawn_local(async move {
            match api::delete_point(d.id).await {
                Ok(()) => profile.points.update(|p| p.retain(|x| x.id != d.id)),
                Err(e) => toasts.error(e),
            }
        });
    });

    let row = move |d: DataPoint, grouped: bool| {
        let id = d.id;
        let shown = d.clone();
        let save = Callback::new(move |input: PointInput| {
            spawn_local(async move {
                match api::update_point(id, &input).await {
                    Ok(n) => {
                        profile.points.update(|p| {
                            if let Some(x) = p.iter_mut().find(|x| x.id == id) {
                                *x = n
                            }
                        });
                        editing.set(None);
                    }
                    Err(e) => toasts.error(e),
                }
            });
        });
        view! {
            <Show
                when=move || editing.get() == Some(id)
                fallback=move || view! {
                    <PointRow
                        d=shown.clone()
                        grouped=grouped
                        on_edit=move || { adding.set(false); editing.set(Some(id)); }
                        on_delete=Callback::new(move |d: DataPoint| deleting.set(Some(d)))
                    />
                }
            >
                <li><PointForm mode=mode initial=Some(d.clone()) on_save=save on_cancel=move || editing.set(None) /></li>
            </Show>
        }
    };

    view! {
        <section class="panel">
            <header class="panel-head">
                <h2 class="panel-title">{title}</h2>
                <div class="panel-tools">
                    <label class="field-inline mini">
                        <Icon name=IconName::Search small=true />
                        <input
                            class="bare"
                            type="text"
                            placeholder=search_hint
                            aria-label=search_hint
                            prop:value=move || query.get()
                            on:input=move |e| query.set(event_target_value(&e))
                            on:keydown=move |e| if e.key() == "Escape" { query.set(String::new()) }
                        />
                    </label>
                    <button class="btn small" on:click=move |_| { editing.set(None); adding.set(true); }>
                        <Icon name=IconName::Plus small=true />
                        {add_label}
                    </button>
                </div>
            </header>
            <Show when=move || adding.get()>
                <PointForm mode=mode initial=None on_save=create on_cancel=move || adding.set(false) />
            </Show>
            {move || {
                let list = items.get();
                if list.is_empty() {
                    if adding.get() {
                        return ().into_any();
                    }
                    let (icon, text) = if searching() {
                        (IconName::Search, "Nothing matches. Try another word.")
                    } else if mode == Mode::Accounts {
                        (IconName::Globe, empty_text)
                    } else {
                        (IconName::Info, empty_text)
                    };
                    return view! { <Empty icon=icon text=text compact=true /> }.into_any();
                }
                if searching() {
                    return view! { <ul class="list">{list.into_iter().map(|d| row(d, false)).collect_view()}</ul> }.into_any();
                }
                if mode == Mode::Accounts {
                    return group_by_site(list)
                        .into_iter()
                        .map(|(name, key, accounts)| {
                            let count = accounts.len();
                            let k = key.clone();
                            let is_folded = move || folded.with(|f| f.contains(&k));
                            let k = key.clone();
                            let is_folded2 = is_folded.clone();
                            view! {
                                <div class="section site-group" class:closed=is_folded>
                                    <button
                                        class="site-head"
                                        aria-expanded=move || (!is_folded2()).to_string()
                                        on:click=move |_| toggle_site(k.clone())
                                    >
                                        <Icon name=IconName::Chevron small=true />
                                        <span class="site-name">{name}</span>
                                        <span class="site-count">{count}</span>
                                    </button>
                                    <div class="site-body">
                                        <div>
                                            <ul class="list">{accounts.into_iter().map(|d| row(d, true)).collect_view()}</ul>
                                        </div>
                                    </div>
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any();
                }
                SECTIONS
                    .iter()
                    .filter_map(|(name, section)| {
                        let in_section: Vec<DataPoint> = list.iter().filter(|d| section.contains(&d.kind)).cloned().collect();
                        (!in_section.is_empty()).then(|| view! {
                            <div class="section">
                                <h3 class="section-title">{*name}</h3>
                                <ul class="list">{in_section.into_iter().map(|d| row(d, false)).collect_view()}</ul>
                            </div>
                        })
                    })
                    .collect_view()
                    .into_any()
            }}
        </section>
        {move || deleting.get().map(|d| view! {
            <ConfirmDialog
                title=format!("Delete {}?", d.label.clone().unwrap_or_else(|| d.kind.label().to_lowercase()))
                text=format!("{} will be removed from this profile.", d.value)
                confirm="Delete"
                on_confirm=confirm_delete
                on_cancel=move || deleting.set(None)
            />
        })}
    }
}

/// Main text and extra lines for a detail, by kind.
fn describe(d: &DataPoint) -> (String, Vec<String>) {
    let ex = |k: &str| d.extra.get(k).cloned();
    let mut lines = Vec::new();
    let main = match d.kind {
        PointKind::Birthday => match fields::age(&d.value, today()) {
            Some(a) => format!("{} · {a} years old", d.value),
            None => d.value.clone(),
        },
        PointKind::Location | PointKind::PastLocation => {
            let when = match (ex(fields::FROM), ex(fields::TO)) {
                (Some(f), Some(t)) => Some(format!("From {f} to {t}")),
                (Some(f), None) => Some(format!("From {f}")),
                (None, Some(t)) => Some(format!("Until {t}")),
                _ => None,
            };
            lines.extend(when);
            if let Some(c) = ex(fields::COORDS).filter(|c| *c != d.value) {
                lines.push(format!("Coordinates {c}"));
            }
            d.value.clone()
        }
        PointKind::Account => {
            let site = sites::find(d.label.as_deref().unwrap_or(""));
            let mut parts = Vec::new();
            if let Some(n) = ex(fields::DISPLAY_NAME) {
                parts.push(n);
            }
            if let Some(id) = ex(fields::USER_ID).filter(|id| *id != d.value) {
                parts.push(format!("{} {id}", site.id_label.unwrap_or("ID")));
            }
            if !parts.is_empty() {
                lines.push(parts.join(" · "));
            }
            d.value.clone()
        }
        _ => d.value.clone(),
    };
    let mut found = Vec::new();
    if let Some(s) = d.source.clone() {
        found.push(format!("Where I found it: {s}"));
    }
    if let Some(f) = d.found_on.clone() {
        found.push(format!("Found on {f}"));
    }
    if !found.is_empty() {
        lines.push(found.join(" · "));
    }
    (main, lines)
}

/// Link to open for a detail: a web value, a map for coordinates, or a profile for an account.
fn link_for(d: &DataPoint) -> Option<(String, &'static str)> {
    match d.kind {
        PointKind::Location | PointKind::PastLocation => d
            .extra
            .get(fields::COORDS)
            .and_then(|c| fields::parse_coords(c))
            .map(|c| (fields::map_link(c), "Show on map")),
        PointKind::Account => d
            .extra
            .get(fields::URL)
            .filter(|u| is_link(u))
            .cloned()
            .or_else(|| {
                let site = sites::find(d.label.as_deref().unwrap_or(""));
                sites::profile_link(&site, &d.value, d.extra.get(fields::USER_ID).map_or("", String::as_str))
            })
            .or_else(|| is_link(&d.value).then(|| d.value.clone()))
            .map(|u| (u, "Open profile")),
        _ => is_link(&d.value).then(|| (d.value.clone(), "Open link")),
    }
}

#[component]
fn PointRow(
    d: DataPoint,
    #[prop(into)] on_edit: Callback<()>,
    #[prop(into)] on_delete: Callback<DataPoint>,
    /// Shown under a site heading, so the site tag would repeat it.
    #[prop(optional)]
    grouped: bool,
) -> impl IntoView {
    let toasts = use_toasts();
    let named_by_label = matches!(d.kind, PointKind::Custom | PointKind::Account | PointKind::Family);
    let tag = if named_by_label {
        d.label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| d.kind.label().to_string())
    } else {
        d.kind.label().to_string()
    };
    let label = (!named_by_label).then(|| d.label.clone()).flatten();
    let (main, lines) = describe(&d);
    let link = link_for(&d);
    let login = d.extra.get(fields::LOGIN).cloned();
    let password = d.extra.get(fields::PASSWORD).cloned();
    let reveal = RwSignal::new(false);
    let copy_value = d.value.clone();
    let removed = d.clone();

    view! {
        <li class="row hoverable point">
            {(!grouped).then(|| view! { <span class="tag kind">{tag}</span> })}
            <span class="row-main">
                <div class="row-title selectable">
                    <span class="mono">{main}</span>
                    {label.map(|l| view! { <span class="row-label">{l}</span> })}
                </div>
                {lines.into_iter().map(|l| view! { <div class="row-sub">{l}</div> }).collect_view()}
                {(login.is_some() || password.is_some()).then(|| {
                    let pw_for_copy = password.clone();
                    view! {
                        <div class="row-sub login-line">
                            {login.clone().map(|l| view! { <span>"Login "<span class="mono selectable">{l}</span></span> })}
                            {password.clone().map(|p| {
                                let masked = "•".repeat(p.chars().count().clamp(6, 12));
                                view! {
                                    <span class="pw">
                                        "Password "
                                        <span class="mono selectable">{move || if reveal.get() { p.clone() } else { masked.clone() }}</span>
                                        <button class="link-btn" on:click=move |_| reveal.update(|r| *r = !*r)>
                                            {move || if reveal.get() { "Hide" } else { "Show" }}
                                        </button>
                                        <button class="link-btn" on:click=move |_| {
                                            if let Some(p) = pw_for_copy.clone() { copy_text(p, toasts, "password") }
                                        }>"Copy"</button>
                                    </span>
                                }
                            })}
                        </div>
                    }
                })}
            </span>
            <span class=format!("{} conf", confidence_class(d.confidence))>{d.confidence.label()}</span>
            <span class="row-actions">
                <button class="btn icon-only" aria-label="Copy" data-tip="Copy" on:click=move |_| copy_text(copy_value.clone(), toasts, "to clipboard")>
                    <Icon name=IconName::Copy small=true />
                </button>
                {link.map(|(url, tip)| view! {
                    <button class="btn icon-only" aria-label=tip data-tip=tip on:click=move |_| open_link(url.clone(), toasts)>
                        <Icon name=IconName::External small=true />
                    </button>
                })}
                <button class="btn icon-only" aria-label="Edit" data-tip="Edit" on:click=move |_| on_edit.run(())>
                    <Icon name=IconName::Pencil small=true />
                </button>
                <button class="btn icon-only" aria-label="Delete" data-tip="Delete" data-tip-side="end" on:click=move |_| on_delete.run(removed.clone())>
                    <Icon name=IconName::Trash small=true />
                </button>
            </span>
        </li>
    }
}

/// Text input bound to one key of the extra fields.
#[component]
fn ExtraInput(
    extra: RwSignal<BTreeMap<String, String>>,
    key: &'static str,
    #[prop(into)] label: Signal<String>,
    #[prop(into, optional)] placeholder: Signal<String>,
    #[prop(default = "text")] kind: &'static str,
    #[prop(optional)] wide: bool,
) -> impl IntoView {
    view! {
        <label class="field" class:grow=wide>
            <span class="field-label">{label}</span>
            <input
                class="input"
                type=kind
                placeholder=placeholder
                prop:value=move || extra.with(|m| m.get(key).cloned().unwrap_or_default())
                on:input=move |e| {
                    let v = event_target_value(&e);
                    extra.update(|m| {
                        m.insert(key.to_string(), v);
                    });
                }
            />
        </label>
    }
}

#[component]
fn PointForm(
    mode: Mode,
    initial: Option<DataPoint>,
    #[prop(into)] on_save: Callback<PointInput>,
    #[prop(into)] on_cancel: Callback<()>,
) -> impl IntoView {
    let first_kind = if mode == Mode::Accounts { PointKind::Account } else { PointKind::Email };
    let kind_key = RwSignal::new(initial.as_ref().map_or(first_kind, |d| d.kind).as_db().to_string());
    let kind = Memo::new(move |_| PointKind::from_db(&kind_key.get()).unwrap_or(first_kind));
    let label = RwSignal::new(initial.as_ref().and_then(|d| d.label.clone()).unwrap_or_default());
    let value = RwSignal::new(initial.as_ref().map(|d| d.value.clone()).unwrap_or_default());
    let extra = RwSignal::new(initial.as_ref().map(|d| d.extra.clone()).unwrap_or_default());
    let source = RwSignal::new(initial.as_ref().and_then(|d| d.source.clone()).unwrap_or_default());
    let found_on = RwSignal::new(initial.as_ref().and_then(|d| d.found_on.clone()).unwrap_or_default());
    let confidence = RwSignal::new(initial.as_ref().map_or(Confidence::Unverified, |d| d.confidence));
    let problem = RwSignal::new(None::<String>);
    let editing = initial.is_some();

    // Family: Mom or Dad, kept in the label. Anything else saved there starts as Mom.
    let family_role = move || {
        let l = label.get();
        FAMILY.iter().find(|r| r.eq_ignore_ascii_case(l.trim())).unwrap_or(&FAMILY[0]).to_string()
    };

    // Accounts: the picked preset. A saved site name that isn't a preset means "Other site" with that name.
    let start_label = label.get_untracked();
    let site_key = RwSignal::new(if start_label.is_empty() {
        sites::SITES[0].name.to_string()
    } else {
        sites::find(&start_label).name.to_string()
    });
    let site = Memo::new(move |_| sites::find(&site_key.get()));
    let is_other = move || site.get().name == sites::OTHER.name;
    let show_login = RwSignal::new(
        initial.as_ref().is_some_and(|d| d.extra.contains_key(fields::LOGIN) || d.extra.contains_key(fields::PASSWORD)),
    );
    let reveal = RwSignal::new(false);

    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let k = kind.get_untracked();
        let mut ex = extra.get_untracked();
        if k == PointKind::Account && !show_login.get_untracked() {
            ex.remove(fields::LOGIN);
            ex.remove(fields::PASSWORD);
        }
        let saved_label = if k == PointKind::Family {
            Some(family_role())
        } else if k != PointKind::Account {
            opt(label.get_untracked())
        } else if is_other() {
            opt(label.get_untracked()).filter(|l| sites::find(l).name == sites::OTHER.name)
        } else {
            Some(site_key.get_untracked())
        };
        if let Err(msg) = normalize(k, &value.get_untracked(), &ex) {
            problem.set(Some(msg));
            return;
        }
        problem.set(None);
        on_save.run(PointInput {
            kind: k,
            label: saved_label,
            value: value.get_untracked(),
            extra: ex,
            source: opt(source.get_untracked()),
            found_on: opt(found_on.get_untracked()),
            confidence: confidence.get_untracked(),
        });
    };
    let value_placeholder = move || match kind.get() {
        PointKind::Email => "name@example.com",
        PointKind::Phone => "+1 555 0100",
        PointKind::Event => "What happened",
        PointKind::FullName => "First, middle and last name",
        PointKind::Gender => "e.g. Female, Male, Non-binary",
        PointKind::FavoriteColor => "e.g. Purple",
        PointKind::Disorder => "e.g. ADHD, asthma",
        PointKind::Family => "First and last name",
        PointKind::Device => "iPhone 15 Pro, Galaxy S23…",
        PointKind::Address => "Street, number, postcode",
        PointKind::Ip => "203.0.113.7",
        PointKind::Wallet => "Wallet address",
        _ => "Value",
    };
    let label_placeholder = move || {
        if kind.get() == PointKind::Custom { "e.g. School" } else { "Optional, e.g. Work" }
    };

    // Inputs that depend on the kind of detail.
    let body = move || {
        let k = kind.get();
        match k {
            PointKind::Account => view! {
                <div class="form-row">
                    <div class="field">
                        <span class="field-label">"Site"</span>
                        <Picker items=site_items() value=site_key label="Site" autofocus=!editing />
                    </div>
                    <Show when=is_other>
                        <label class="field grow">
                            <span class="field-label">"Site name"</span>
                            <input class="input" type="text" placeholder="e.g. a forum's name"
                                prop:value=move || label.get() on:input=move |e| label.set(event_target_value(&e)) />
                        </label>
                    </Show>
                </div>
                <div class="form-row">
                    <label class="field grow">
                        <span class="field-label">{move || site.get().username_label}</span>
                        <input class="input" type="text" placeholder=move || site.get().username_hint
                            prop:value=move || value.get() on:input=move |e| value.set(event_target_value(&e)) />
                    </label>
                    {move || site.get().id_label.map(|id_label| view! {
                        <ExtraInput extra=extra key=fields::USER_ID label=id_label.to_string()
                            placeholder=site.get().id_hint.to_string() wide=true />
                    })}
                    <ExtraInput extra=extra key=fields::DISPLAY_NAME label="Display name".to_string() wide=true />
                </div>
                <div class="form-row">
                    <ExtraInput extra=extra key=fields::URL label="Profile link".to_string()
                        placeholder=Signal::derive(move || {
                            let s = site.get();
                            let id = extra.with(|m| m.get(fields::USER_ID).cloned().unwrap_or_default());
                            sites::profile_link(&s, &value.get(), &id).unwrap_or_else(|| "https://…".into())
                        })
                        wide=true />
                </div>
                <Show
                    when=move || show_login.get()
                    fallback=move || view! {
                        <div class="form-row">
                            <button type="button" class="link-btn" on:click=move |_| show_login.set(true)>
                                <Icon name=IconName::Plus small=true />
                                "Add login details"
                            </button>
                        </div>
                    }
                >
                    <div class="form-row bottom">
                        <ExtraInput extra=extra key=fields::LOGIN label="Login email or phone".to_string() wide=true />
                        <label class="field grow">
                            <span class="field-label">"Password"</span>
                            <input class="input" type=move || if reveal.get() { "text" } else { "password" } autocomplete="off"
                                prop:value=move || extra.with(|m| m.get(fields::PASSWORD).cloned().unwrap_or_default())
                                on:input=move |e| { let v = event_target_value(&e); extra.update(|m| { m.insert(fields::PASSWORD.into(), v); }); } />
                        </label>
                        <button type="button" class="btn" on:click=move |_| reveal.update(|r| *r = !*r)>
                            {move || if reveal.get() { "Hide" } else { "Show" }}
                        </button>
                        <button type="button" class="btn icon-only" aria-label="Remove login details" data-tip="Remove login details" data-tip-side="end"
                            on:click=move |_| { show_login.set(false); extra.update(|m| { m.remove(fields::LOGIN); m.remove(fields::PASSWORD); }); }>
                            <Icon name=IconName::Close small=true />
                        </button>
                    </div>
                </Show>
            }.into_any(),
            PointKind::Location | PointKind::PastLocation => view! {
                <div class="form-row">
                    <ExtraInput extra=extra key=fields::COUNTRY label="Country".to_string() wide=true />
                    <ExtraInput extra=extra key=fields::STATE label="State or region".to_string() wide=true />
                    <ExtraInput extra=extra key=fields::CITY label="City".to_string() wide=true />
                </div>
                <div class="form-row">
                    <ExtraInput extra=extra key=fields::COORDS label="Coordinates (optional)".to_string()
                        placeholder="59.9139, 10.7522".to_string() wide=true />
                    {(k == PointKind::PastLocation).then(|| view! {
                        <ExtraInput extra=extra key=fields::FROM label="From".to_string() placeholder="2019 or 2019-05".to_string() />
                        <ExtraInput extra=extra key=fields::TO label="To".to_string() placeholder="2022".to_string() />
                    })}
                </div>
            }.into_any(),
            PointKind::Family => view! {
                <div class="form-row bottom">
                    <div class="field">
                        <span class="field-label">"Who"</span>
                        <div class="seg" role="radiogroup" aria-label="Who">
                            {FAMILY.iter().map(|role| view! {
                                <button type="button" role="radio" class="seg-item"
                                    aria-checked=move || (family_role() == *role).to_string()
                                    on:click=move |_| label.set(role.to_string())>
                                    {*role}
                                </button>
                            }).collect_view()}
                        </div>
                    </div>
                    <label class="field grow">
                        <span class="field-label">"Full name"</span>
                        <input class="input" type="text" placeholder=value_placeholder autofocus=editing
                            prop:value=move || value.get() on:input=move |e| value.set(event_target_value(&e)) />
                    </label>
                </div>
            }.into_any(),
            PointKind::Birthday => view! {
                <div class="form-row bottom">
                    <label class="field">
                        <span class="field-label">"Date of birth"</span>
                        <input class="input" type="date"
                            prop:value=move || value.get() on:input=move |e| value.set(event_target_value(&e)) />
                    </label>
                    <span class="muted small age">
                        {move || fields::age(&value.get(), today()).map(|a| format!("{a} years old"))}
                    </span>
                </div>
            }.into_any(),
            PointKind::Weight => view! {
                <div class="form-row bottom">
                    <ExtraInput extra=extra key=fields::AMOUNT label="Weight".to_string() placeholder="70".to_string() kind="number" />
                    <UnitPicker extra=extra options=&[("kg", "kg"), ("lb", "lb")] />
                </div>
            }.into_any(),
            PointKind::Height => view! {
                <div class="form-row bottom">
                    <Show
                        when=move || extra.with(|m| m.get(fields::UNIT).is_some_and(|u| u == "ft"))
                        fallback=move || view! {
                            <ExtraInput extra=extra key=fields::AMOUNT label="Height".to_string() placeholder="180".to_string() kind="number" />
                        }
                    >
                        <ExtraInput extra=extra key=fields::FEET label="Feet".to_string() placeholder="5".to_string() kind="number" />
                        <ExtraInput extra=extra key=fields::INCHES label="Inches".to_string() placeholder="11".to_string() kind="number" />
                    </Show>
                    <UnitPicker extra=extra options=&[("cm", "cm"), ("ft", "ft / in")] />
                </div>
            }.into_any(),
            _ => view! {
                <div class="form-row">
                    <label class="field grow">
                        <span class="field-label">{move || kind.get().label()}</span>
                        <input class="input" type="text" placeholder=value_placeholder autofocus=editing
                            prop:value=move || value.get() on:input=move |e| value.set(event_target_value(&e)) />
                    </label>
                    <label class="field label-field">
                        <span class="field-label">{move || if kind.get() == PointKind::Custom { "Field name" } else { "Label" }}</span>
                        <input class="input" type="text" placeholder=label_placeholder
                            prop:value=move || label.get() on:input=move |e| label.set(event_target_value(&e)) />
                    </label>
                </div>
            }.into_any(),
        }
    };

    view! {
        <form class="point-form" on:submit=submit on:keydown=move |e| if e.key() == "Escape" { e.stop_propagation(); on_cancel.run(()) }>
            {(mode == Mode::Details).then(|| view! {
                <div class="form-row">
                    <div class="field">
                        <span class="field-label">"Type"</span>
                        <Picker items=kind_items() value=kind_key label="Type" autofocus=!editing />
                    </div>
                </div>
            })}
            {body}
            <div class="form-row">
                <label class="field grow">
                    <span class="field-label">"Where I found it"</span>
                    <input class="input" type="text" placeholder="Site, link or person"
                        prop:value=move || source.get() on:input=move |e| source.set(event_target_value(&e)) />
                </label>
                <label class="field">
                    <span class="field-label">"Found on"</span>
                    <input class="input" type="date"
                        prop:value=move || found_on.get() on:input=move |e| found_on.set(event_target_value(&e)) />
                </label>
            </div>
            {move || problem.get().map(|p| view! { <div class="form-problem" role="alert">{p}</div> })}
            <div class="form-row">
                <ConfidencePicker value=confidence />
                <span class="spacer"></span>
                <button type="button" class="btn" on:click=move |_| on_cancel.run(())>"Cancel"</button>
                <button type="submit" class="btn primary">{if editing { "Save" } else { "Add" }}</button>
            </div>
        </form>
    }
}

/// Small segmented choice for a unit, stored under `unit`. The first option is the default.
#[component]
fn UnitPicker(extra: RwSignal<BTreeMap<String, String>>, options: &'static [(&'static str, &'static str)]) -> impl IntoView {
    let current = move || extra.with(|m| m.get(fields::UNIT).cloned()).unwrap_or_else(|| options[0].0.to_string());
    view! {
        <div class="field">
            <span class="field-label">"Unit"</span>
            <div class="seg" role="radiogroup" aria-label="Unit">
                {options.iter().map(|(key, label)| view! {
                    <button type="button" role="radio" class="seg-item"
                        aria-checked=move || (current() == *key).to_string()
                        on:click=move |_| extra.update(|m| { m.insert(fields::UNIT.into(), key.to_string()); })>
                        {*label}
                    </button>
                }).collect_view()}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_cover_every_kind_but_accounts_once() {
        let kinds = detail_kinds();
        for k in PointKind::ALL {
            let n = kinds.iter().filter(|x| **x == k).count();
            assert_eq!(n, usize::from(k != PointKind::Account), "{k:?}");
        }
    }

    #[test]
    fn type_picker_finds_by_nickname() {
        let first = |q: &str| {
            fuzzy::rank(q, kind_items(), |it| {
                std::iter::once(it.label.as_str()).chain(it.aliases.iter().map(String::as_str)).collect()
            })[0]
                .label
                .clone()
        };
        assert_eq!(first("mail"), "Email");
        assert_eq!(first("dob"), "Birthday");
        assert_eq!(first("city"), "Location");
        assert_eq!(first("moved"), "Past location");
        assert_eq!(first("iphone"), "Phone model");
        assert_eq!(first("number"), "Phone");
    }

    #[test]
    fn accounts_group_by_site_ignoring_case() {
        let acct = |id: i64, site: Option<&str>| DataPoint {
            id,
            kind: PointKind::Account,
            label: site.map(str::to_string),
            person_id: 1,
            value: format!("user{id}"),
            extra: BTreeMap::new(),
            source: None,
            found_on: None,
            confidence: Confidence::Unverified,
            created_at: 0,
            updated_at: 0,
        };
        let groups = group_by_site(vec![
            acct(1, Some("Discord")),
            acct(2, Some("discord")),
            acct(3, Some("TikTok")),
            acct(4, None),
            acct(5, Some("  ")),
        ]);
        let shape: Vec<(&str, Vec<i64>)> =
            groups.iter().map(|(n, _, ds)| (n.as_str(), ds.iter().map(|d| d.id).collect())).collect();
        assert_eq!(shape, [("Discord", vec![1, 2]), ("TikTok", vec![3]), (sites::OTHER.name, vec![4, 5])]);
    }

    #[test]
    fn links_are_web_only() {
        assert!(is_link(" https://x.com/a"));
        assert!(!is_link("javascript:alert(1)"));
        assert!(!is_link("@handle"));
    }
}
