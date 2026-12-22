//! Layout of the portable `data/` folder that lives next to the executable.

use std::path::{Path, PathBuf};

use crate::Result;

/// Folder name inside the user's app data folder.
pub const APP_FOLDER: &str = "Kesteral";
/// A file with this name beside the program keeps data next to it instead.
pub const PORTABLE_MARKER: &str = "portable";

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
}

impl DataPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `data/` beside the running executable.
    pub fn beside_exe() -> Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().unwrap_or_else(|| Path::new("."));
        Ok(Self::new(dir.join("data")))
    }

    /// Where the app keeps its data:
    /// - a `data/` folder beside the program when it runs portable (a `portable` file or an existing
    ///   `data/kesteral.db` next to the exe) or when it's a development build;
    /// - otherwise `Kesteral` inside the user's app data folder (`%APPDATA%\Kesteral` on Windows).
    pub fn choose(exe_dir: &Path, user_data_dir: &Path, dev_build: bool) -> Self {
        let beside = exe_dir.join("data");
        let portable = exe_dir.join(PORTABLE_MARKER).exists() || beside.join("kesteral.db").exists();
        if dev_build || portable {
            Self::new(beside)
        } else {
            Self::new(user_data_dir.join(APP_FOLDER))
        }
    }

    pub fn db(&self) -> PathBuf {
        self.root.join("kesteral.db")
    }
    pub fn vault(&self) -> PathBuf {
        self.root.join("vault")
    }
    pub fn thumbnails(&self) -> PathBuf {
        self.root.join("thumbnails")
    }
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Creates any missing folders. Never removes anything.
    pub fn ensure(&self) -> Result<()> {
        for dir in [self.root.clone(), self.vault(), self.thumbnails(), self.backups()] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_app_data_unless_portable_or_dev() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("app");
        let user = tmp.path().join("roaming");
        std::fs::create_dir_all(&exe).unwrap();
        assert_eq!(DataPaths::choose(&exe, &user, false).root, user.join("Kesteral"));
        assert_eq!(DataPaths::choose(&exe, &user, true).root, exe.join("data"));
        std::fs::write(exe.join("portable"), "").unwrap();
        assert_eq!(DataPaths::choose(&exe, &user, false).root, exe.join("data"));
        std::fs::remove_file(exe.join("portable")).unwrap();
        std::fs::create_dir_all(exe.join("data")).unwrap();
        std::fs::write(exe.join("data").join("kesteral.db"), "").unwrap();
        assert_eq!(DataPaths::choose(&exe, &user, false).root, exe.join("data"), "existing portable data wins");
    }

    #[test]
    fn ensure_creates_layout_and_keeps_existing_files() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DataPaths::new(tmp.path().join("data"));
        paths.ensure().unwrap();
        std::fs::write(paths.vault().join("keep"), b"x").unwrap();
        paths.ensure().unwrap();
        assert!(paths.thumbnails().is_dir());
        assert!(paths.backups().is_dir());
        assert!(paths.vault().join("keep").exists());
    }
}
