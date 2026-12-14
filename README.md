# Kesteral

A private desktop notebook for research about people. Each person gets a profile with details,
accounts, pictures, notes and files, and every detail records where you found it, when, and how sure you are.

Everything stays on your computer: no account, no cloud, no telemetry. Kesteral goes online in only two cases: the setup program checks GitHub for a newer version, and User search visits websites after you agree to it.

## Install

1. Download `Kesteral-Setup-<version>.exe` from the [Releases](../../releases) page.
2. Run it and choose **Install**. No admin rights are needed; it installs for your Windows user only.

Updating never touches your data. Before a new version changes how the data is stored, Kesteral saves a copy of it in `backups`.
To update, run any setup file. It checks the Releases page and, if there's a newer version, downloads that one
and installs it instead. Offline, it installs the version it carries. Your data is kept.
To remove Kesteral, use **Settings › Apps › Installed apps › Kesteral › Uninstall**. You'll be asked whether to delete your data too.

Kesteral needs Windows 10 or 11 with the Microsoft Edge WebView2 Runtime, which Windows already includes.

> The setup file isn't code-signed yet, so Windows SmartScreen may warn you the first time.
> Choose **More info › Run anyway**.

## Features

- **People**: profiles with a photo, nicknames, tags and pinning.
- **Details**: birthday, height, weight, location (country, state, city and coordinates), past locations,
  phone numbers, phone model, emails, usernames, addresses, IPs, domains, wallets, plates, IDs, events and custom fields.
- **Accounts**: presets for Discord, Instagram, Snapchat, TikTok, Roblox, Steam, Xbox, PlayStation and about 30 more sites,
  each with its own ID field and profile link, plus optional login details.
- **Where I found it, Found on, and Not sure / Probably / Sure** on every detail, account and file.
- **Pictures and files**: drag and drop onto the window. Each file is stored once, however many people it's on.
  Photos get thumbnails and their camera details (date taken, GPS, camera). Includes a photo viewer, a PDF viewer, a text viewer and an audio player
  (MP3, WAV, OGG, Opus, FLAC, AAC, M4A and WebM; other audio files open in another app), and a video player (MP4, MOV, WebM).
- **Voice messages**: each profile has a Voice messages tab. Add recordings there, or right-click a video or recording and
  choose **Convert to MP3**. The sound is converted on your computer and the MP3 keeps where you found the original.
- **User search**: pick a person and look their usernames up on about 50 websites (GitHub, X, YouTube, Roblox, Steam,
  Twitch, Telegram and more). It asks once before it first goes online, and only the username is sent. Accounts it finds can
  be added to the profile as Not sure. Sites that don't allow automatic checks, like Instagram and TikTok, get one-click links.
- **Notes** in Markdown with a live preview.
- **Search**: forgiving search for detail types, sites and details ("mail" finds Email, "insta" finds Instagram).
- Dark and light themes.

## Where your data lives

| | Folder |
|---|---|
| People, notes, files, settings | `%APPDATA%\Kesteral` |
| Program | `%LOCALAPPDATA%\Programs\Kesteral` |

Click **Open data folder** at the bottom of the sidebar to open it.

**Portable mode:** put an empty file named `portable` next to `kesteral.exe`. Kesteral then keeps its data
in a `data` folder beside the program, e.g. on a USB stick.

**Backups:** close Kesteral and copy the data folder.

Nothing is encrypted. Anyone who can open your Windows user folder can read your data, including any
passwords saved on accounts. Use Windows BitLocker or another disk encryption if that matters to you.

## Build from source

You need [Rust](https://rustup.rs) (stable) and:

```powershell
rustup target add wasm32-unknown-unknown
cargo install trunk tauri-cli --locked
```

Run in development (data goes to `target\debug\data`):

```powershell
cd crates\kesteral-tauri
cargo tauri dev
```

Build the installer (output in `dist\`):

```powershell
.\scripts\build-installer.ps1
```

Check and test:

```powershell
cargo clippy --workspace --exclude kesteral-app --all-targets
cargo clippy -p kesteral-app --target wasm32-unknown-unknown
cargo test --workspace
```

### Releasing

Bump `version` in the root `Cargo.toml`, then push a tag such as `v0.2.0`. The **Release** workflow builds
the installer and attaches it to a GitHub release.

## Project layout

| Crate | What it is |
|---|---|
| `kesteral-core` | Data models, SQLite storage and migrations, file vault, search and field rules. |
| `kesteral-app` | The interface (Leptos, compiled to WebAssembly). |
| `kesteral-tauri` | The desktop program: window, commands, file serving. |
| `kesteral-installer` | The setup program and uninstaller. |

## License

[MIT](LICENSE)
