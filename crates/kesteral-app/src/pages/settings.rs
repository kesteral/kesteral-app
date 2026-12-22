//! Settings: look, backups, moving data in and out, and recently deleted.

use kesteral_core::models::{count, format_size, BackupEvery, BackupInfo, ExportFormat, ImportResult, Theme, TrashItem};
use kesteral_core::time;
use leptos::prelude::*;

use super::PageHead;
use crate::app::{load, show, use_app};
use crate::icons::{Icon, IconName};
use crate::prefs::use_prefs;
use crate::ui::{Choice, ConfirmDialog, Empty, IconButton, Switch};
use crate::{api, dom};

const SHORTCUTS: [(&str, &str); 9] = [
    ("/", "Search everything"),
    ("Ctrl K", "Search everything, from anywhere"),
    ("Ctrl B", "Show or hide the sidebar"),
    ("Ctrl Shift L", "Switch between dark and light"),
    ("Ctrl V", "Add a copied picture or file to the open profile"),
    ("Ctrl S", "Save the open note now"),
    ("@", "Link a person in a note"),
    ("← →", "Previous or next file in the viewer"),
    ("Esc", "Close what's open"),
];

#[component]
pub fn SettingsPage() -> impl IntoView {
    let prefs = use_prefs();
    let app = use_app();
    view! {
        <PageHead title="Settings">
            <button class="btn" on:click=move |_| app.run(api::data_folder(), |()| {})><Icon name=IconName::Folder small=true />"Open data folder"</button>
        </PageHead>
        <div class="settings">
            <section class="setting">
                <h2>"Look"</h2>
                <div class="panel panel-body form">
                    <Switch label="Dark theme" on=Signal::derive(move || prefs.with(|s| s.theme == Theme::Dark)) on_change=move |_| prefs.toggle_theme() />
                    <Switch label="Small sidebar" on=Signal::derive(move || prefs.with(|s| s.sidebar_collapsed)) on_change=move |_| prefs.toggle_sidebar() />
                </div>
            </section>
            <Backups />
            <MoveData />
            <Trash />
            <section class="setting" id="shortcuts">
                <h2>"Shortcuts"</h2>
                <dl class="panel panel-body shortcuts">
                    {SHORTCUTS.iter().map(|(k, what)| view! { <dt><kbd>{*k}</kbd></dt><dd>{*what}</dd> }).collect_view()}
                </dl>
            </section>
        </div>
    }
}

#[component]
fn Backups() -> impl IntoView {
    let app = use_app();
    let prefs = use_prefs();
    let list = load(api::list_backups);
    let busy = RwSignal::new(false);
    // The backup to go back to; `None` inside means one picked from a file.
    let restoring = RwSignal::new(None::<Option<BackupInfo>>);
    let back_up = move |elsewhere: bool| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            match api::create_backup(elsewhere).await {
                Ok(true) => { app.say("Backed up"); app.refresh() }
                Ok(false) => {}
                Err(e) => app.error(e),
            }
            busy.set(false);
        });
    };
    let restore = move || {
        let Some(which) = restoring.get_untracked() else { return };
        restoring.set(None);
        busy.set(true);
        leptos::task::spawn_local(async move {
            match api::restore_backup(which.map(|b| b.path)).await {
                Ok(true) => { app.say("Backup restored"); app.refresh() }
                Ok(false) => {}
                Err(e) => app.error(e),
            }
            busy.set(false);
        });
    };
    view! {
        <section class="setting" id="backups">
            <h2>"Backups"</h2>
            <div class="panel">
                <div class="panel-body form">
                    <div class="setting-line">
                        <span>"Back up by itself"</span>
                        <Choice label="Back up by itself" options={BackupEvery::ALL.iter().map(|b| (*b, b.label().to_string())).collect::<Vec<_>>()}
                            value=Signal::derive(move || prefs.with(|s| s.backup_every)) on_pick=move |v| prefs.update(|s| s.backup_every = v) />
                    </div>
                    <Show when=move || prefs.with(|s| s.backup_every != BackupEvery::Never)>
                        <div class="setting-line">
                            <span>"How many to keep"</span>
                            <Choice label="How many to keep" options={[3u32, 7, 14, 30].iter().map(|n| (*n, n.to_string())).collect::<Vec<_>>()}
                                value=Signal::derive(move || prefs.with(|s| s.backup_keep)) on_pick=move |v| prefs.update(|s| s.backup_keep = v) />
                        </div>
                    </Show>
                    <div class="row-buttons">
                        <button class="btn primary" disabled=move || busy.get() on:click=move |_| back_up(false)>
                            <Icon name=IconName::Save small=true />{move || if busy.get() { "Working…" } else { "Back up now" }}
                        </button>
                        <button class="btn" disabled=move || busy.get() on:click=move |_| back_up(true)>"Save a backup elsewhere"</button>
                        <button class="btn" disabled=move || busy.get() on:click=move |_| restoring.set(Some(None))>"Restore from a file"</button>
                    </div>
                </div>
                {show(list, move |l: Vec<BackupInfo>| view! {
                    <ul class="list">
                        {l.into_iter().map(|b| {
                            let when = format!("{}, {}", dom::fmt_date(b.at), dom::clock(b.at));
                            let sub = format!("{} · {}", if b.automatic { "Made by itself" } else { "Made by you" }, format_size(b.size));
                            view! {
                                <li class="row">
                                    <span class="row-main"><span class="row-title">{when}</span><span class="row-sub">{sub}</span></span>
                                    <button class="btn small" disabled=move || busy.get() on:click=move |_| restoring.set(Some(Some(b.clone())))>"Restore"</button>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                })}
            </div>
        </section>
        <Show when=move || restoring.with(Option::is_some)>
            <ConfirmDialog
                title="Restore this backup?"
                text="Everything goes back to how it was in the backup. What you have now is backed up first, so you can return to it."
                confirm="Restore"
                on_confirm=restore
                on_cancel=move || restoring.set(None)
            />
        </Show>
    }
}

fn imported(r: &ImportResult) -> String {
    let mut text = format!("Added {} with {}", count(r.people as i64, "person", "people"), count(r.details as i64, "detail", "details"));
    if r.skipped > 0 {
        text += &format!(". {} couldn't be read", r.skipped);
    }
    text
}

#[component]
fn MoveData() -> impl IntoView {
    let app = use_app();
    let passwords = RwSignal::new(false);
    let export = move |format| app.run(api::export_people(format, Vec::new()), move |saved| if saved { app.say("Exported") });
    view! {
        <section class="setting" id="import">
            <h2>"Import and export"</h2>
            <div class="panel panel-body form">
                <div class="setting-line">
                    <span>"Add people from a CSV or JSON file"</span>
                    <button class="btn" on:click=move |_| app.run(api::import_people(), move |r| if let Some(r) = r { app.say(imported(&r)); app.refresh() })>
                        <Icon name=IconName::Upload small=true />"Import people"
                    </button>
                </div>
                <div class="setting-line">
                    <span>"Save everyone as a spreadsheet"</span>
                    <button class="btn" on:click=move |_| export(ExportFormat::Csv)>"Export CSV"</button>
                </div>
                <div class="setting-line">
                    <span>"Save everyone with notes and connections"</span>
                    <button class="btn" on:click=move |_| export(if passwords.get_untracked() { ExportFormat::JsonWithPasswords } else { ExportFormat::Json })>"Export JSON"</button>
                </div>
                <Switch label="Include account passwords in the JSON file" on=passwords on_change=move |v| passwords.set(v) />
            </div>
        </section>
    }
}

#[component]
fn Trash() -> impl IntoView {
    let app = use_app();
    let list = load(api::list_trash);
    // What to delete for good: one item, or everything.
    let emptying = RwSignal::new(None::<Option<i64>>);
    let icon = |kind: &str| match kind {
        "person" => IconName::User,
        "note" => IconName::Note,
        "file" => IconName::File,
        "connection" => IconName::Connections,
        _ => IconName::Info,
    };
    view! {
        <section class="setting" id="deleted">
            <h2>"Recently deleted"</h2>
            <div class="panel">
                {show(list, move |l: Vec<TrashItem>| {
                    if l.is_empty() {
                        return view! { <Empty icon=IconName::Trash text="Nothing here. What you delete can be restored from here for 30 days." /> }.into_any();
                    }
                    let now = dom::now_ms();
                    view! {
                        <ul class="list">
                            {l.into_iter().map(|t| view! {
                                <li class="row">
                                    <span class="row-icon"><Icon name=icon(&t.kind) small=true /></span>
                                    <span class="row-main"><span class="row-title">{t.title.clone()}</span><span class="row-sub">{format!("Deleted {}", time::relative(now, t.at))}</span></span>
                                    <button class="btn small" on:click=move |_| app.run(api::restore_trash(vec![t.id]), move |()| { app.say("Restored"); app.refresh() })>"Restore"</button>
                                    <IconButton icon=IconName::Trash label="Delete for good" side="end" on_click=move || emptying.set(Some(Some(t.id))) />
                                </li>
                            }).collect_view()}
                        </ul>
                        <div class="panel-foot"><button class="btn" on:click=move |_| emptying.set(Some(None))>"Delete everything here for good"</button></div>
                    }.into_any()
                })}
            </div>
        </section>
        <Show when=move || emptying.with(Option::is_some)>
            <ConfirmDialog
                title="Delete for good?"
                text="This can't be undone. Backups made earlier still have it."
                confirm="Delete for good"
                on_cancel=move || emptying.set(None)
                on_confirm=move || {
                    let Some(only) = emptying.get_untracked() else { return };
                    emptying.set(None);
                    app.run(api::empty_trash(only), move |()| app.refresh());
                }
            />
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_result_reads_naturally() {
        let r = ImportResult { people: 1, details: 3, skipped: 2, ..Default::default() };
        assert_eq!(imported(&r), "Added 1 person with 3 details. 2 couldn't be read");
    }
}
