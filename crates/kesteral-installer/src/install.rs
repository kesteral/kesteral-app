//! Installing and removing Kesteral for the current user. No admin rights needed:
//! the program goes to `%LOCALAPPDATA%\Programs\Kesteral` and is listed under the user's installed apps.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

pub const APP_EXE: &str = "kesteral.exe";
pub const UNINSTALL_EXE: &str = "uninstall.exe";
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Kesteral";
const SHORTCUT: &str = "Kesteral.lnk";
/// Folders the app's window keeps (web cache, window position). Not user data.
const APP_ID: &str = "app.kesteral.desktop";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct Places {
    /// `%APPDATA%`
    pub roaming: PathBuf,
    /// `%LOCALAPPDATA%`
    pub local: PathBuf,
    pub desktop: PathBuf,
    /// Registry key (under HKCU) for the "installed apps" entry.
    pub uninstall_key: String,
}

impl Places {
    pub fn default_dir(&self) -> PathBuf {
        self.local.join("Programs").join("Kesteral")
    }
    pub fn start_menu(&self) -> PathBuf {
        self.roaming.join(r"Microsoft\Windows\Start Menu\Programs")
    }
    /// Where the app keeps people, notes and files.
    pub fn user_data(&self) -> PathBuf {
        self.roaming.join("Kesteral")
    }
}

#[derive(Debug, Clone)]
pub struct Installed {
    pub dir: PathBuf,
    pub version: String,
}

/// What an earlier install left in the registry, if it still exists on disk.
pub fn installed(places: &Places) -> Option<Installed> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&places.uninstall_key).ok()?;
    let dir: String = key.get_value("InstallLocation").ok()?;
    let version: String = key.get_value("DisplayVersion").unwrap_or_default();
    let dir = PathBuf::from(dir);
    dir.join(APP_EXE).exists().then_some(Installed { dir, version })
}

/// A picked folder gets its own `Kesteral` subfolder, so we never mix files into, say, the Desktop.
pub fn normalize_dir(picked: &Path) -> PathBuf {
    let named = picked
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("kesteral"));
    if named {
        picked.to_path_buf()
    } else {
        picked.join("Kesteral")
    }
}

fn locked(e: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION / ERROR_ACCESS_DENIED while the program runs.
    matches!(e.raw_os_error(), Some(32) | Some(5)) || e.kind() == io::ErrorKind::PermissionDenied
}

fn friendly(e: io::Error, what: &str) -> String {
    if locked(&e) {
        "Kesteral is open. Close it, then try again.".into()
    } else {
        format!("Couldn't {what}: {e}")
    }
}

/// Writes a file next to its final place, then swaps it in, so a failure never leaves half a program.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, bytes)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub struct Options {
    pub dir: PathBuf,
    pub desktop: bool,
    pub start_menu: bool,
}

/// Copies the program and uninstaller, then adds shortcuts and the "installed apps" entry.
/// `step` is told about progress (0-100) as it goes.
pub fn install(
    places: &Places,
    opts: &Options,
    app: &[u8],
    uninstaller: &[u8],
    version: &str,
    step: &dyn Fn(u8, &str),
) -> Result<PathBuf, String> {
    step(40, "Copying Kesteral");
    std::fs::create_dir_all(&opts.dir).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            "This folder needs admin rights. Pick one in your user folder instead.".to_string()
        } else {
            format!("Couldn't create the folder: {e}")
        }
    })?;
    let exe = opts.dir.join(APP_EXE);
    write_atomically(&exe, app).map_err(|e| friendly(e, "copy Kesteral"))?;
    write_atomically(&opts.dir.join(UNINSTALL_EXE), uninstaller).map_err(|e| friendly(e, "add the uninstaller"))?;

    step(70, "Adding shortcuts");
    let shortcuts = [
        (opts.desktop, places.desktop.join(SHORTCUT)),
        (opts.start_menu, places.start_menu().join(SHORTCUT)),
    ];
    for (wanted, lnk) in shortcuts {
        if wanted {
            make_shortcut(&exe, &opts.dir, &lnk).map_err(|e| format!("Couldn't add a shortcut: {e}"))?;
        } else {
            let _ = std::fs::remove_file(lnk);
        }
    }

    step(90, "Registering");
    register(&places.uninstall_key, &opts.dir, version, app.len() + uninstaller.len()).map_err(|e| format!("Couldn't register Kesteral: {e}"))?;
    step(100, "Done");
    Ok(exe)
}

fn make_shortcut(target: &Path, dir: &Path, lnk: &Path) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut link = mslnk::ShellLink::new(target).map_err(|e| e.to_string())?;
    link.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    link.set_icon_location(Some(target.to_string_lossy().into_owned()));
    link.create_lnk(lnk).map_err(|e| e.to_string())
}

fn register(key_path: &str, dir: &Path, version: &str, bytes: usize) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(key_path)?;
    let dir_s = dir.to_string_lossy();
    key.set_value("DisplayName", &"Kesteral")?;
    key.set_value("DisplayVersion", &version)?;
    key.set_value("Publisher", &"Kesteral")?;
    key.set_value("DisplayIcon", &format!("{}\\{APP_EXE},0", dir_s))?;
    key.set_value("InstallLocation", &dir_s.as_ref())?;
    key.set_value("UninstallString", &format!("\"{}\\{UNINSTALL_EXE}\" --uninstall", dir_s))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    key.set_value("EstimatedSize", &u32::try_from(bytes / 1024).unwrap_or(u32::MAX))?;
    Ok(())
}

/// Removes the program, shortcuts and registry entry. User data goes only when asked.
/// Only files Kesteral put there are deleted; the folder itself goes only if it ends up empty.
pub fn uninstall(places: &Places, dir: &Path, delete_data: bool) -> Result<(), String> {
    match std::fs::remove_file(dir.join(APP_EXE)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(friendly(e, "remove Kesteral")),
        _ => {}
    }
    let _ = std::fs::remove_file(dir.join(APP_EXE).with_extension("new"));
    for lnk in [places.desktop.join(SHORTCUT), places.start_menu().join(SHORTCUT)] {
        let _ = std::fs::remove_file(lnk);
    }
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&places.uninstall_key);
    for cache in [places.local.join(APP_ID), places.roaming.join(APP_ID)] {
        let _ = std::fs::remove_dir_all(cache);
    }
    if delete_data {
        match std::fs::remove_dir_all(places.user_data()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("Couldn't delete your data: {e}")),
            _ => {}
        }
    }
    Ok(())
}

/// A running program can't delete itself, so a hidden command waits a moment and removes the
/// uninstaller and the (by then empty) folder after we exit.
pub fn delete_self_later(dir: &Path) {
    use std::os::windows::process::CommandExt;
    let uninstaller = dir.join(UNINSTALL_EXE);
    let script = format!(
        "ping 127.0.0.1 -n 3 > nul & del /f /q \"{}\" & rmdir \"{}\"",
        uninstaller.display(),
        dir.display()
    );
    let _ = Command::new("cmd").args(["/C", &script]).creation_flags(CREATE_NO_WINDOW).spawn();
}

pub fn launch(exe: &Path) -> io::Result<()> {
    let mut cmd = Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_folders_get_a_kesteral_subfolder() {
        assert_eq!(normalize_dir(Path::new(r"D:\Apps")), Path::new(r"D:\Apps\Kesteral"));
        assert_eq!(normalize_dir(Path::new(r"D:\Apps\kesteral")), Path::new(r"D:\Apps\kesteral"));
    }

    #[test]
    fn default_places() {
        let p = Places {
            roaming: PathBuf::from(r"C:\U\Roaming"),
            local: PathBuf::from(r"C:\U\Local"),
            desktop: PathBuf::from(r"C:\U\Desktop"),
            uninstall_key: UNINSTALL_KEY.into(),
        };
        assert_eq!(p.default_dir(), Path::new(r"C:\U\Local\Programs\Kesteral"));
        assert_eq!(p.user_data(), Path::new(r"C:\U\Roaming\Kesteral"));
        assert!(p.start_menu().ends_with(r"Start Menu\Programs"));
    }

    #[test]
    fn swapping_in_a_file_replaces_it_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a.exe");
        std::fs::write(&f, b"old").unwrap();
        write_atomically(&f, b"new").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"new");
        assert!(!tmp.path().join("a.new").exists());
    }

    fn test_places(tmp: &Path) -> Places {
        Places {
            roaming: tmp.join("roaming"),
            local: tmp.join("local"),
            desktop: tmp.join("desktop"),
            // Never the real entry: tests must not touch an actual install.
            uninstall_key: format!(r"Software\KesteralSetupTest-{}", std::process::id()),
        }
    }

    #[test]
    fn install_then_uninstall_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let places = test_places(tmp.path());
        let dir = places.local.join("Programs").join("Kesteral");
        let opts = Options { dir: dir.clone(), desktop: true, start_menu: true };
        let exe = install(&places, &opts, b"app", b"uninstaller", "1.2.3", &|_, _| {}).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"app");
        assert!(dir.join(UNINSTALL_EXE).exists());
        assert!(places.desktop.join(SHORTCUT).exists());
        assert!(places.start_menu().join(SHORTCUT).exists());
        let found = installed(&places).unwrap();
        assert_eq!((found.dir.as_path(), found.version.as_str()), (dir.as_path(), "1.2.3"));

        uninstall(&places, &dir, false).unwrap();
        assert!(installed(&places).is_none());
        assert!(!places.desktop.join(SHORTCUT).exists());
        assert!(!exe.exists());
    }

    #[test]
    fn updating_never_touches_user_data() {
        let tmp = tempfile::tempdir().unwrap();
        let places = test_places(tmp.path());
        let dir = places.local.join("Programs").join("Kesteral");
        let opts = Options { dir: dir.clone(), desktop: false, start_menu: false };
        install(&places, &opts, b"app v1", b"uninstaller", "0.1.0", &|_, _| {}).unwrap();

        let data = places.user_data();
        std::fs::create_dir_all(data.join("vault").join("ab")).unwrap();
        std::fs::write(data.join("kesteral.db"), b"people").unwrap();
        std::fs::write(data.join("vault").join("ab").join("abc"), b"photo").unwrap();
        std::fs::write(data.join("settings.json"), b"{}").unwrap();

        let exe = install(&places, &opts, b"app v2", b"uninstaller", "0.2.0", &|_, _| {}).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"app v2");
        assert_eq!(installed(&places).unwrap().version, "0.2.0");
        assert_eq!(std::fs::read(data.join("kesteral.db")).unwrap(), b"people");
        assert_eq!(std::fs::read(data.join("vault").join("ab").join("abc")).unwrap(), b"photo");
        assert_eq!(std::fs::read(data.join("settings.json")).unwrap(), b"{}");
        uninstall(&places, &dir, false).unwrap();
    }

    #[test]
    fn uninstall_only_removes_our_files() {
        let tmp = tempfile::tempdir().unwrap();
        let places = test_places(tmp.path());
        let dir = tmp.path().join("Kesteral");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(APP_EXE), b"x").unwrap();
        std::fs::write(dir.join("mine.txt"), b"keep").unwrap();
        std::fs::create_dir_all(places.user_data()).unwrap();
        std::fs::write(places.user_data().join("kesteral.db"), b"db").unwrap();

        uninstall(&places, &dir, false).unwrap();
        assert!(!dir.join(APP_EXE).exists());
        assert!(dir.join("mine.txt").exists(), "unknown files are left alone");
        assert!(places.user_data().join("kesteral.db").exists(), "data kept unless asked");

        uninstall(&places, &dir, true).unwrap();
        assert!(!places.user_data().exists());
    }
}
