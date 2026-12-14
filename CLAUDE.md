# Kesteral
Personal desktop app in Rust where I store OSINT research about people: each person has a profile with info, photos, files, and connections to other people. Single-user, never shared. No login, no password, no encryption, no cloud, no telemetry. Priorities: speed, polished design, clean code.

## Stack
- Tauri v2 + Leptos (CSR/WASM), all Rust. Cargo workspace `kesteral` with crates `kesteral-core` (models/db/logic), `kesteral-app` (UI), `kesteral-tauri` (shell).
- Plain SQLite (WAL, FTS5), no encryption. Data folder `%APPDATA%\Kesteral` for installed builds; `data/` next to the executable for dev builds and portable mode (a `portable` file beside the exe): kesteral.db, vault/<sha256 prefix>/<sha256>, thumbnails/, backups/, settings.json. Files are stored by SHA-256 (same file added twice is stored once). Custom `kesteral://` protocol serves vault files and thumbnails.
- Release profile: opt-level 3, lto fat, codegen-units 1, panic=abort, strip.
- Install any missing tools yourself (Rust, wasm32 target, VS Build Tools, trunk, tauri-cli). Keep `data/` in .gitignore and never delete it.

## Design (all styling via CSS tokens in tokens.css, no hardcoded colors or radii)
- Dark, minimal, dense-but-airy dashboard. Background #0A0A0B, panels #131315, 1px borders #222226, accent purple #8B5CF6, white headings, muted gray #8A8A93 secondary text. Inter font, 150ms transitions, purple focus rings.
- BOXY by default (--radius-box: 3px): cards, panels, buttons, inputs, dropdowns, tags, modals, tabs, table rows, tooltips, active sidebar item.
- ROUND only (--radius-pill: 999px): global search bar, command palette input, circular send button, avatar, notification dots, toggle switches, thin progress bars.
- Layout: left sidebar ~215px with collapsible groups, small muted section labels, thin line icons, 14px labels. Top bar: sidebar toggle, breadcrumb, pill search with "/" hint, plain thin line user-icon avatar. Stat cards: muted label, big bold number, tiny caption, optional thin purple bar. Large bold page titles.
- Dark is the default; light theme via toggle. The "Dark theme" switch must be ON when dark and always match the saved theme in settings.json, including after restart.
- Simple angular kestrel logo mark in purple.
- NEVER add: "LOCAL" badges, "WAL"/status chips, green dots, subtitles/taglines/helper paragraphs under titles, marketing text like "zero cloud".

## UI wording (visible text only, never rename DB tables, types or routes)
Plain, friendly, short. Buttons start with a verb. Use: People (not subjects), Add person, Projects (not cases), Start project, Connections, Add connection, Files, Double-check these, Not sure / Probably / Sure (DB stores unverified/likely/confirmed), Where I found it, Found on, History, Shortcuts, Empty profile (fill in later), People they both know, How are these two connected?, Find doubles, Combine, Save as PDF, Change log. Never show: entity, node, artifact, provenance, metadata, ingest, stub, hash. Empty states say what to do. Icon-only buttons get tooltips.

## Data points
Every data point (email, phone, username, address, IP, domain, wallet, plate, ID, custom field, account, connection, event) stores: where I found it, found on, and a Not sure/Probably/Sure rating.

## Milestones (build one at a time, only when I say go)
1. Workspace, data folder, migrations, Tauri shell, sidebar, top bar, theme toggle, logo, Dashboard (stat cards, recent activity, pinned people, double-check list, shortcuts).
2. People and Files: People CRUD, profile tabs (Details, Accounts, Notes with live Markdown preview, Files), tags, pinning, drag-and-drop files (must work inside the Tauri window via Tauri's drag-drop events), SHA-256 dedup, thumbnails, file info panel (EXIF), image lightbox, PDF/text viewer.
3. Connections: per-person tab (list/card view, relationship type, strength 1-5, two-way links, unknown people become Empty profiles), mini graph, full-screen canvas force-directed graph (zoom, pan, filters, click opens profile, smooth at 2,000+ nodes), People they both know, How are these two connected?
4. Search (/ or Ctrl+K), command palette, saved searches, Projects (group people/files/notes, status, priority, tasks), History per person and project, offline map of addresses.
5. Find doubles with side-by-side Combine, CSV/JSON import/export, Save as PDF, change log, scheduled .kest zip backups with restore.

## Working rules
- Work autonomously and fix compile errors yourself.
- Keep usage low: don't take screenshots or launch the app unless I ask. Verify with `cargo check`, `cargo clippy` and `cargo test` (add tests for the core logic). I will test the real window myself and report problems.
- Be concise in replies: a short summary of what was built, nothing more.
- Only do the current milestone, then stop.