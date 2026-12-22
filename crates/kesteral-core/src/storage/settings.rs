//! `settings.json`. Saved through a temporary file, so a crash never leaves it half written.

use std::path::Path;

use crate::models::Settings;
use crate::Result;

/// A missing or unreadable file gives the defaults instead of blocking startup.
pub fn load(path: &Path) -> Settings {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Theme;

    #[test]
    fn survives_missing_and_broken_files() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(load(&path), Settings::default());
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(load(&path), Settings::default());
        let s = Settings { theme: Theme::Light, backup_keep: 3, ..Default::default() };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
    }
}
