//! The form for adding or changing one detail or account.

use kesteral_core::fields::{self, normalize};
use kesteral_core::models::{Confidence, DataPoint, Extra, PointInput, PointKind};
use kesteral_core::sites;
use leptos::prelude::*;

use crate::dom;
use crate::icons::{Icon, IconName};
use crate::ui::{opt, Choice, ConfidencePicker, Field, IconButton, PickItem, Picker};

/// A box for one of the structured parts.
fn part(extra: RwSignal<Extra>, key: &'static str) -> RwSignal<String> {
    let s = RwSignal::new(extra.with_untracked(|m| m.get(key).cloned().unwrap_or_default()));
    Effect::new(move |_| {
        let v = s.get();
        extra.update(|m| if v.is_empty() { m.remove(key); } else { m.insert(key.into(), v); });
    });
    s
}

fn kinds() -> Vec<PickItem> {
    PointKind::details()
        .map(|k| PickItem {
            key: k.as_db().into(),
            label: if k == PointKind::Custom { "Own field".into() } else { k.label().into() },
            aliases: k.words().iter().map(|w| w.to_string()).collect(),
            hint: Some(k.section().label().into()),
        })
        .collect()
}

fn site_items() -> Vec<PickItem> {
    sites::search("")
        .into_iter()
        .map(|s| PickItem { key: s.name.into(), label: s.name.into(), aliases: s.aliases.iter().map(|a| a.to_string()).collect(), hint: None })
        .collect()
}

#[component]
pub fn PointForm(
    /// The kind to start with.
    kind: PointKind,
    #[prop(optional_no_strip)] initial: Option<DataPoint>,
    /// The site a new account is for.
    #[prop(optional)] site: String,
    #[prop(into)] on_save: Callback<PointInput>,
    #[prop(into)] on_cancel: Callback<()>,
) -> impl IntoView {
    let editing = initial.is_some();
    let accounts = kind == PointKind::Account;
    let start = initial.map_or_else(|| PointInput { label: opt(site), ..PointInput::new(kind, "") }, PointInput::from);
    let kind_key = RwSignal::new(start.kind.as_db().to_string());
    let kind = Memo::new(move |_| PointKind::from_db(&kind_key.get()).unwrap_or(kind));
    let label = RwSignal::new(start.label.clone().unwrap_or_default());
    let value = RwSignal::new(start.value);
    let extra = RwSignal::new(start.extra);
    let source = RwSignal::new(start.source.unwrap_or_default());
    let found_on = RwSignal::new(start.found_on.unwrap_or_default());
    let confidence = RwSignal::new(start.confidence);
    let problem = RwSignal::new(None::<String>);
    // A saved site name that isn't a preset means "Other site" with that name.
    let site_key = RwSignal::new(match &start.label {
        Some(l) if accounts => sites::find(l).name.to_string(),
        _ => sites::SITES[0].name.to_string(),
    });
    let other = move || sites::find(&site_key.get()).name == sites::OTHER.name;
    let dad = RwSignal::new(start.label.as_deref().is_some_and(|l| l.trim().eq_ignore_ascii_case("Dad")));

    let submit = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let k = kind.get_untracked();
        let (v, ex) = (value.get_untracked(), extra.get_untracked());
        if let Err(msg) = normalize(k, &v, &ex) {
            problem.set(Some(msg));
            return;
        }
        problem.set(None);
        on_save.run(PointInput {
            kind: k,
            label: match k {
                PointKind::Family => Some(if dad.get_untracked() { "Dad" } else { "Mom" }.into()),
                PointKind::Account if !untrack(other) => Some(site_key.get_untracked()),
                _ => opt(label.get_untracked()),
            },
            value: v,
            extra: ex,
            source: opt(source.get_untracked()),
            found_on: opt(found_on.get_untracked()),
            confidence: confidence.get_untracked(),
        });
    };
    view! {
        <form class="point-form form" on:submit=submit on:keydown=move |e| if e.key() == "Escape" && !e.default_prevented() { e.prevent_default(); on_cancel.run(()) }>
            {(!accounts).then(|| view! {
                <div class="field narrow"><span class="field-label">"Type"</span><Picker items=kinds() value=kind_key label="Type" focus=!editing /></div>
            })}
            {move || match kind.get() {
                PointKind::Account => view! { <AccountFields site_key=site_key label=label value=value extra=extra editing=editing /> }.into_any(),
                k @ (PointKind::Location | PointKind::PastLocation) => view! {
                    <div class="form-row">
                        <Field label="Country".to_string() value=part(extra, fields::COUNTRY) grow=true />
                        <Field label="State or region".to_string() value=part(extra, fields::STATE) grow=true />
                        <Field label="City".to_string() value=part(extra, fields::CITY) grow=true />
                    </div>
                    <div class="form-row">
                        <Field label="Coordinates (optional)".to_string() value=part(extra, fields::COORDS) hint="59.9139, 10.7522".to_string() grow=true />
                        {(k == PointKind::PastLocation).then(|| view! {
                            <Field label="From".to_string() value=part(extra, fields::FROM) hint="2019 or 2019-05".to_string() />
                            <Field label="To".to_string() value=part(extra, fields::TO) hint="2022".to_string() />
                        })}
                    </div>
                }.into_any(),
                PointKind::Family => view! {
                    <div class="form-row">
                        <div class="field"><span class="field-label">"Who"</span>
                            <Choice label="Who" options={vec![(false, "Mom".to_string()), (true, "Dad".to_string())]} value=dad on_pick=move |v| dad.set(v) />
                        </div>
                        <Field label="Full name".to_string() value=value hint=PointKind::Family.hint().to_string() grow=true focus=editing />
                    </div>
                }.into_any(),
                PointKind::Birthday => view! {
                    <div class="form-row">
                        <Field label="Date of birth".to_string() value=value kind="date" />
                        <span class="muted beside">{move || fields::age(&value.get(), dom::today()).map(|a| format!("{a} years old"))}</span>
                    </div>
                }.into_any(),
                PointKind::Height => view! { <Height extra=extra /> }.into_any(),
                PointKind::Weight => {
                    let unit = part(extra, fields::UNIT);
                    view! {
                        <div class="form-row">
                            <Field label="Weight".to_string() value=part(extra, fields::AMOUNT) hint="70".to_string() />
                            <div class="field"><span class="field-label">"Unit"</span>
                                <Choice label="Unit" options={vec![(false, "kg".to_string()), (true, "lb".to_string())]}
                                    value=Signal::derive(move || unit.with(|u| u == "lb")) on_pick=move |lb| unit.set(if lb { "lb" } else { "kg" }.into()) />
                            </div>
                        </div>
                    }.into_any()
                }
                k => view! {
                    <div class="form-row">
                        {(k == PointKind::Custom).then(|| view! { <Field label="Field name".to_string() value=label hint="e.g. School".to_string() /> })}
                        <Field label=if k == PointKind::Custom { "Value" } else { k.label() }.to_string() value=value hint=k.hint().to_string() grow=true focus=editing />
                        {(k == PointKind::Event).then(|| view! { <Field label="When".to_string() value=part(extra, fields::DATE) hint="2019 or 2019-05-21".to_string() /> })}
                        {(k != PointKind::Custom).then(|| view! { <Field label="Label".to_string() value=label hint="Optional, e.g. Work".to_string() /> })}
                    </div>
                }.into_any(),
            }}
            <div class="form-row">
                <Field label="Where I found it".to_string() value=source hint="Site, link or person".to_string() grow=true />
                <Field label="Found on".to_string() value=found_on kind="date" />
            </div>
            {move || problem.get().map(|p| view! { <p class="problem" role="alert">{p}</p> })}
            <div class="form-foot">
                <ConfidencePicker value=confidence on_pick=move |c| confidence.set(c) />
                <span class="spacer"></span>
                <button type="button" class="btn" on:click=move |_| on_cancel.run(())>"Cancel"</button>
                <button class="btn primary">{match (editing, accounts) { (true, _) => "Save", (_, true) => "Add account", _ => "Add detail" }}</button>
            </div>
        </form>
    }
}

#[component]
fn Height(extra: RwSignal<Extra>) -> impl IntoView {
    let unit = part(extra, fields::UNIT);
    let feet = Memo::new(move |_| unit.with(|u| u == "ft"));
    view! {
        <div class="form-row">
            {move || if feet.get() {
                view! {
                    <Field label="Feet".to_string() value=part(extra, fields::FEET) hint="5".to_string() />
                    <Field label="Inches".to_string() value=part(extra, fields::INCHES) hint="11".to_string() />
                }.into_any()
            } else {
                view! { <Field label="Height".to_string() value=part(extra, fields::AMOUNT) hint="180".to_string() /> }.into_any()
            }}
            <div class="field"><span class="field-label">"Unit"</span>
                <Choice label="Unit" options={vec![(false, "cm".to_string()), (true, "ft / in".to_string())]} value=feet
                    on_pick=move |ft| unit.set(if ft { "ft" } else { "cm" }.into()) />
            </div>
        </div>
    }
}

#[component]
fn AccountFields(site_key: RwSignal<String>, label: RwSignal<String>, value: RwSignal<String>, extra: RwSignal<Extra>, editing: bool) -> impl IntoView {
    let site = Memo::new(move |_| site_key.with(|k| sites::find(k).name));
    let preset = move || sites::find(site.get());
    let user_id = part(extra, fields::USER_ID);
    let login = part(extra, fields::LOGIN);
    let password = part(extra, fields::PASSWORD);
    let show_login = RwSignal::new(extra.with_untracked(|e| e.contains_key(fields::LOGIN) || e.contains_key(fields::PASSWORD)));
    let reveal = RwSignal::new(false);
    let link_hint = Signal::derive(move || sites::profile_link(&preset(), &value.get(), &user_id.get()).unwrap_or_else(|| "https://…".into()));
    view! {
        <div class="form-row">
            <div class="field"><span class="field-label">"Site"</span><Picker items=site_items() value=site_key label="Site" focus=!editing /></div>
            <Show when=move || site.get() == sites::OTHER.name><Field label="Site name".to_string() value=label hint="e.g. a forum's name".to_string() grow=true /></Show>
        </div>
        <div class="form-row">
            <Field label=Signal::derive(move || preset().username_label.to_string()) value=value hint=Signal::derive(move || preset().username_hint.to_string()) grow=true />
            {move || preset().id_label.map(|l| view! { <Field label=l.to_string() value=user_id hint=preset().id_hint.to_string() grow=true /> })}
            <Field label="Display name".to_string() value=part(extra, fields::DISPLAY_NAME) grow=true />
        </div>
        <Field label="Profile link".to_string() value=part(extra, fields::URL) hint=link_hint />
        {move || if show_login.get() {
            view! {
                <div class="form-row">
                    <Field label="Login email or phone".to_string() value=login grow=true />
                    <label class="field grow">
                        <span class="field-label">"Password"</span>
                        <input class="input" type=move || if reveal.get() { "text" } else { "password" } autocomplete="off"
                            prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e)) />
                    </label>
                    <button type="button" class="btn beside" on:click=move |_| reveal.update(|r| *r = !*r)>{move || if reveal.get() { "Hide" } else { "Show" }}</button>
                    <IconButton icon=IconName::Close label="Remove login details" side="end" on_click=move || {
                        login.set(String::new());
                        password.set(String::new());
                        show_login.set(false);
                    } />
                </div>
            }.into_any()
        } else {
            view! { <button type="button" class="link-btn" on:click=move |_| show_login.set(true)><Icon name=IconName::Plus small=true />"Add login details"</button> }.into_any()
        }}
    }
}

/// `true` when a detail with the same kind and value is already in the list.
pub fn already_there(points: &[DataPoint], p: &PointInput) -> bool {
    points.iter().any(|d| d.kind == p.kind && d.value.eq_ignore_ascii_case(p.value.trim()) && (p.kind != PointKind::Account || d.label == p.label))
}

pub const RATINGS: [Confidence; 3] = [Confidence::Unverified, Confidence::Likely, Confidence::Confirmed];
