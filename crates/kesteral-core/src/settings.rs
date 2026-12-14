//! `settings.json` load/save. Writes go through a temp file + rename so a crash never leaves it half written.

use std::path::Path;

use crate::models::Settings;
use crate::Result;

/// Missing or unreadable settings fall back to defaults instead of blocking startup.
pub fn load(path: &Path) -> Settings {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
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
    fn missing_or_corrupt_file_gives_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        assert_eq!(load(&path), Settings::default());
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(load(&path).theme, Theme::Dark);
    }

    #[test]
    fn older_settings_files_still_load() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, br#"{"theme":"light","sidebar_collapsed":true}"#).unwrap();
        let s = load(&path);
        assert_eq!((s.theme, s.sidebar_collapsed, s.online_agreed), (Theme::Light, true, false));
    }

    #[test]
    fn save_then_load_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let s = Settings {
            theme: Theme::Light,
            sidebar_collapsed: true,
            online_agreed: true,
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        let s2 = Settings {
            theme: Theme::Dark,
            ..s
        };
        save(&path, &s2).unwrap();
        assert_eq!(load(&path), s2);
    }
}
