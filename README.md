# Kesteral

A private desktop notebook for research about people. Each person gets a profile with details,
accounts, connections, notes, pictures and files, and everything records where you found it, when, and how sure you are.

Everything stays on your computer: no account, no cloud, no telemetry. Kesteral goes online in only two cases:
the setup program checks GitHub for a newer version, and User search visits websites after you agree to it.

## Install

1. Download `Kesteral-Setup-<version>.exe` from the [Releases](../../releases) page.
2. Run it and choose **Install**. No admin rights are needed; it installs for your Windows user only.

To update, run any setup file. It checks the Releases page and installs the newest version, or the one it carries if
you're offline. Your data is kept. Before a new version changes how data is stored, Kesteral saves a copy in `backups`.
To remove Kesteral, use **Settings › Apps › Installed apps › Kesteral › Uninstall**. It asks whether to delete your data too.

Kesteral needs Windows 10 or 11 with the Microsoft Edge WebView2 Runtime, which Windows already includes.

> The setup file isn't code-signed yet, so Windows SmartScreen may warn you the first time.
> Choose **More info › Run anyway**.

## What it does

**People**
- Profiles with a photo, nicknames, tags and pinning, shown as a list or cards. Select several to tag, pin, export or delete together.
- About 25 kinds of details, from birthday and location to wallets and plates, plus your own custom fields.
- Accounts on about 35 sites, each with its own ID field and profile link, and optional login details.
- **Add from text**: paste a bio or message and pick out the emails, phone numbers, links and usernames in it.
- **Where I found it, Found on, and Not sure / Probably / Sure** on every detail, account, connection and file.
  **Double-check these** lists everything still rated Not sure.
- **History**: a timeline of someone's life from the dates you've saved, and a list of your own changes.
- **Save as PDF** for a printable profile. Passwords are left out.

**Connections**
- Link people with a kind, a strength from 1 to 5 and a direction. Someone you don't have yet becomes an Empty profile.
- A full-window graph with filters, made for thousands of people. Ask **How are these two connected?** to see the shortest chain and who they both know.
- Type `@` in a note to link a person.
- **Find doubles** suggests profiles that share an email, phone, username or name, and combines two into one.

**Files**
- Drop files anywhere on a profile, or paste a screenshot. The same file is stored once, however many people it's on.
- Viewers for photos, PDFs, text, audio and video. Photos show when and where they were taken.
- Turn videos and recordings into MP3 on your computer.

**Finding things**
- Press `/` or `Ctrl K` to search people, details, notes and files, jump to a page or run an action. Save searches you repeat.
- A built-in **Map** of addresses, past locations and photos. It's drawn from a map inside the app and never goes online.
- **User search** looks up usernames on about 50 websites. It asks once before it first goes online and sends only the username.

**Keeping it safe**
- Deleted things stay in **Recently deleted** for 30 days, with Undo right after.
- Backups on a schedule or when you ask, in one `.kest` file, and restore from any of them. Restoring first saves what you have now.
- Import and export as CSV or JSON.
- A **Change log** of everything you did.

Dark and light themes. Everything works from the keyboard; the shortcuts are listed in Settings.

## Where your data lives

| | Folder |
|---|---|
| People, notes, files, settings, backups | `%APPDATA%\Kesteral` |
| Program | `%LOCALAPPDATA%\Programs\Kesteral` |

**Settings › Open data folder** opens it.

**Portable mode:** put an empty file named `portable` next to `kesteral.exe`. Kesteral then keeps its data
in a `data` folder beside the program, for example on a USB stick.

Nothing is encrypted, backups included. Anyone who can open your Windows user folder can read your data, including any
passwords saved on accounts. Use BitLocker or another disk encryption if that matters to you.

## Build from source

You need [Rust](https://rustup.rs) (stable) and:

```powershell
rustup target add wasm32-unknown-unknown
cargo install trunk tauri-cli --locked
```

```powershell
cd crates\kesteral-tauri; cargo tauri dev     # run it; data goes to target\debug\data
.\scripts\build-installer.ps1                  # build the installer into dist\
```

Check and test:

```powershell
cargo clippy --workspace --exclude kesteral-app --all-targets -- -D warnings
cargo clippy -p kesteral-app --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace
```

To release, set `version` in `Cargo.toml` and `crates/kesteral-tauri/tauri.conf.json`, then push a tag such as `v0.2.0`.
The **Release** workflow builds the installer and attaches it.

| Crate | What it is |
|---|---|
| `kesteral-core` | Models, storage, search, backups and all the rules. |
| `kesteral-app` | The interface (Leptos, compiled to WebAssembly). |
| `kesteral-tauri` | The desktop program: window, commands, file serving. |
| `kesteral-installer` | The setup program and uninstaller. |

The map is made from [Natural Earth](https://www.naturalearthdata.com) (public domain).

## License

[MIT](LICENSE)
