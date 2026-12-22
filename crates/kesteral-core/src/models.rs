//! Types shared between the shell and the UI. No storage concerns, so they compile to WASM.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use crate::kinds::{PointKind, Section};

/// A small enum stored as text: gives it `ALL`, `as_db`, `label` and `from_db`.
macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $db:literal, $label:literal;)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$vmeta])* $variant),* }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),*];
            pub fn as_db(self) -> &'static str { match self { $($name::$variant => $db),* } }
            pub fn label(self) -> &'static str { match self { $($name::$variant => $label),* } }
            pub fn from_db(s: &str) -> Option<Self> { Self::ALL.iter().copied().find(|v| v.as_db() == s) }
        }
    };
}

text_enum!(
    Theme {
        #[default]
        Dark = "dark", "Dark";
        Light = "light", "Light";
    }
);

text_enum!(
    /// How sure I am. Ordered, so the better rating wins when two details are combined.
    Confidence {
        #[default]
        Unverified = "unverified", "Not sure";
        Likely = "likely", "Probably";
        Confirmed = "confirmed", "Sure";
    }
);

text_enum!(
    BackupEvery {
        Never = "never", "Never";
        #[default]
        Day = "day", "Every day";
        Week = "week", "Every week";
    }
);

text_enum!(
    PeopleView {
        #[default]
        List = "list", "List";
        Cards = "cards", "Cards";
    }
);

/// `settings.json`. Missing fields fall back to defaults, so older files always load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub sidebar_collapsed: bool,
    /// The user agreed once that User search may go online; the dialog isn't shown again.
    pub online_agreed: bool,
    pub backup_every: BackupEvery,
    /// How many automatic backups to keep.
    pub backup_keep: u32,
    pub people_view: PeopleView,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            sidebar_collapsed: false,
            online_agreed: false,
            backup_every: BackupEvery::default(),
            backup_keep: 7,
            people_view: PeopleView::default(),
        }
    }
}

// ---------- People ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonRef {
    pub id: i64,
    pub name: String,
}

/// One row of the People list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonSummary {
    pub id: i64,
    pub name: String,
    pub aka: Option<String>,
    pub is_empty: bool,
    pub pinned: bool,
    pub avatar_sha: Option<String>,
    pub tags: Vec<String>,
    pub details: i64,
    pub files: i64,
    pub connections: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub aka: Option<String>,
    pub summary: String,
    pub is_empty: bool,
    pub pinned: bool,
    pub avatar_sha: Option<String>,
    pub tags: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonInput {
    pub name: String,
    pub aka: Option<String>,
    pub summary: String,
}

/// Everything a profile shows, loaded in one go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub person: Person,
    pub points: Vec<DataPoint>,
    pub notes: Vec<Note>,
    pub files: Vec<FileItem>,
    pub connections: Vec<Link>,
}

// ---------- Details ----------

pub type Extra = BTreeMap<String, String>;

/// An email, phone, account, custom field... with where it came from and how sure I am.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataPoint {
    pub id: i64,
    pub person_id: i64,
    pub kind: PointKind,
    pub label: Option<String>,
    pub value: String,
    /// Structured parts, e.g. `city` for a location or `user_id` for an account.
    #[serde(default)]
    pub extra: Extra,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
    pub created_at: i64,
    pub updated_at: i64,
}

impl DataPoint {
    /// What to call it: the field, site or family role when it has one, or its kind.
    pub fn title(&self) -> &str {
        match self.label.as_deref().map(str::trim) {
            Some(l) if self.kind.named_by_label() && !l.is_empty() => l,
            _ => self.kind.label(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointInput {
    pub kind: PointKind,
    pub label: Option<String>,
    pub value: String,
    #[serde(default)]
    pub extra: Extra,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
}

impl PointInput {
    pub fn new(kind: PointKind, value: impl Into<String>) -> Self {
        Self {
            kind,
            label: None,
            value: value.into(),
            extra: Extra::new(),
            source: None,
            found_on: None,
            confidence: Confidence::default(),
        }
    }
}

impl From<DataPoint> for PointInput {
    fn from(d: DataPoint) -> Self {
        Self {
            kind: d.kind,
            label: d.label,
            value: d.value,
            extra: d.extra,
            source: d.source,
            found_on: d.found_on,
            confidence: d.confidence,
        }
    }
}

/// A detail together with whose it is, for pages that list details across people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedPoint {
    pub point: DataPoint,
    pub person_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub person_id: Option<i64>,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

// ---------- Connections ----------

/// A connection seen from one person's profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub id: i64,
    pub other_id: i64,
    pub other_name: String,
    pub other_avatar: Option<String>,
    pub other_is_empty: bool,
    /// The connection starts at this person. Only matters when it isn't two-way.
    pub outgoing: bool,
    pub relation: String,
    pub strength: i64,
    pub two_way: bool,
    pub note: String,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionInput {
    /// Someone already in Kesteral. Without it, `other_name` becomes an Empty profile.
    pub other_id: Option<i64>,
    pub other_name: String,
    pub outgoing: bool,
    pub relation: String,
    pub strength: i64,
    pub two_way: bool,
    pub note: String,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
}

impl Default for ConnectionInput {
    fn default() -> Self {
        Self {
            other_id: None,
            other_name: String::new(),
            outgoing: true,
            relation: String::new(),
            strength: 3,
            two_way: true,
            note: String::new(),
            source: None,
            found_on: None,
            confidence: Confidence::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphPerson {
    pub id: i64,
    pub name: String,
    pub avatar_sha: Option<String>,
    pub is_empty: bool,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphLink {
    pub id: i64,
    pub from: i64,
    pub to: i64,
    pub relation: String,
    pub strength: i64,
    pub two_way: bool,
    pub confidence: Confidence,
}

/// Everyone and how they're connected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphData {
    pub people: Vec<GraphPerson>,
    pub links: Vec<GraphLink>,
}

// ---------- Files ----------

/// What a file can be shown as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileKind {
    Image,
    Pdf,
    Text,
    Audio,
    Video,
    Other,
}

impl FileKind {
    pub fn from_mime(mime: &str) -> Self {
        let base = mime.split(';').next().unwrap_or("").trim();
        match base {
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp" => FileKind::Image,
            "application/pdf" => FileKind::Pdf,
            _ if base.starts_with("text/") || base == "application/json" => FileKind::Text,
            _ if base.starts_with("audio/") => FileKind::Audio,
            _ if base.starts_with("video/") => FileKind::Video,
            _ => FileKind::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FileKind::Image => "Photo",
            FileKind::Pdf => "PDF",
            FileKind::Text => "Text",
            FileKind::Audio => "Audio",
            FileKind::Video => "Video",
            FileKind::Other => "File",
        }
    }
}

/// A stored file. `source` to `voice` describe how it's attached to one person, when listed for a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileItem {
    pub id: i64,
    pub sha256: String,
    pub size: i64,
    pub mime: String,
    pub original_name: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub has_thumb: bool,
    pub created_at: i64,
    /// When the photo was taken, `YYYY-MM-DD HH:MM`, if the camera saved it.
    #[serde(default)]
    pub taken: Option<String>,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
    pub added_at: i64,
    /// Shown in the Voice messages tab instead of Files.
    #[serde(default)]
    pub voice: bool,
}

impl FileItem {
    pub fn kind(&self) -> FileKind {
        FileKind::from_mime(&self.mime)
    }

    /// Videos and recordings that aren't MP3 yet.
    pub fn can_convert(&self) -> bool {
        match self.kind() {
            FileKind::Video => true,
            FileKind::Audio => !self.mime.starts_with("audio/mpeg"),
            _ => false,
        }
    }
}

/// Everything the file info panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    pub file: FileItem,
    pub exif: Vec<(String, String)>,
    pub people: Vec<PersonRef>,
}

/// One tile of the Files page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRow {
    pub file: FileItem,
    pub people: Vec<PersonRef>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkInput {
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddFilesResult {
    pub added: usize,
    /// Already on this profile; nothing changed.
    pub already: usize,
    /// File names that could not be read.
    pub failed: Vec<String>,
}

impl AddFilesResult {
    pub fn merge(&mut self, other: AddFilesResult) {
        self.added += other.added;
        self.already += other.already;
        self.failed.extend(other.failed);
    }
}

// ---------- Overview pages ----------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub people: i64,
    pub pinned: i64,
    pub empty: i64,
    pub files: i64,
    pub file_bytes: i64,
    pub connections: i64,
    pub details: i64,
    pub to_double_check: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityItem {
    pub id: i64,
    pub at: i64,
    pub action: String,
    pub target_kind: String,
    /// Whose profile this happened on, if that person still exists.
    pub person_id: Option<i64>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Birthday {
    pub person: PersonRef,
    pub avatar_sha: Option<String>,
    /// `YYYY-MM-DD`.
    pub date: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dashboard {
    pub stats: Stats,
    /// People changed most recently, newest first.
    pub recent: Vec<PersonSummary>,
    pub pinned: Vec<PersonSummary>,
    pub activity: Vec<ActivityItem>,
    pub double_check: Vec<OwnedPoint>,
    pub birthdays: Vec<Birthday>,
}

/// A place with coordinates, for the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapPin {
    pub person: PersonRef,
    pub avatar_sha: Option<String>,
    pub label: String,
    pub lat: f64,
    pub lon: f64,
    pub source: PinSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinSource {
    Location,
    PastLocation,
    Photo,
}

// ---------- Search ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HitKind {
    Person,
    Detail,
    Note,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub kind: HitKind,
    pub id: i64,
    pub person_id: i64,
    pub person_name: String,
    pub avatar_sha: Option<String>,
    /// The matching text. The part that matched sits between U+0002 and U+0003.
    pub text: String,
    /// What kind of thing it is, e.g. "Email" or "Discord".
    pub label: String,
    /// The profile tab that shows it.
    pub tab: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearch {
    pub id: i64,
    pub name: String,
    pub query: String,
}

// ---------- Doubles, recently deleted, backups ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoublePair {
    pub a: PersonSummary,
    pub b: PersonSummary,
    /// Why they look like the same person, strongest first.
    pub reasons: Vec<String>,
    pub score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombineInput {
    pub keep: i64,
    pub remove: i64,
    pub name: String,
    pub aka: Option<String>,
    pub summary: String,
    pub avatar_sha: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashItem {
    pub id: i64,
    pub at: i64,
    pub kind: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupInfo {
    pub name: String,
    pub path: String,
    pub size: i64,
    pub at: i64,
    pub automatic: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportResult {
    pub people: usize,
    pub details: usize,
    pub notes: usize,
    pub connections: usize,
    pub skipped: usize,
}

/// The start of a text file, for the viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPreview {
    pub text: String,
    pub cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    Json,
    /// JSON that also holds saved account passwords.
    JsonWithPasswords,
    Csv,
}

/// Size in friendly units, e.g. `512 B`, `1.4 MB`.
pub fn format_size(bytes: i64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(v < 100.0);
    format!("{v:.digits$} {}", UNITS[unit])
}

/// `1 file`, `3 files`.
pub fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_roundtrip_and_rank() {
        for c in Confidence::ALL {
            assert_eq!(Confidence::from_db(c.as_db()), Some(*c));
            assert_eq!(serde_json::to_value(c).unwrap(), c.as_db());
        }
        assert_eq!(Confidence::Unverified.label(), "Not sure");
        assert!(Confidence::Confirmed > Confidence::Likely && Confidence::Likely > Confidence::Unverified);
    }

    #[test]
    fn settings_from_the_old_version_still_load() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light","online_agreed":true}"#).unwrap();
        assert_eq!((s.theme, s.online_agreed, s.sidebar_collapsed), (Theme::Light, true, false));
        assert_eq!(s.backup_keep, 7);
        assert_eq!(Settings::default().theme, Theme::Dark);
    }

    #[test]
    fn file_kinds() {
        assert_eq!(FileKind::from_mime("image/jpeg"), FileKind::Image);
        assert_eq!(FileKind::from_mime("text/plain; charset=utf-8"), FileKind::Text);
        assert_eq!(FileKind::from_mime("audio/mpeg"), FileKind::Audio);
        assert_eq!(FileKind::from_mime("video/quicktime"), FileKind::Video);
        assert_eq!(FileKind::from_mime("application/octet-stream"), FileKind::Other);
    }

    #[test]
    fn friendly_numbers() {
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(300 * 1024 * 1024), "300 MB");
        assert_eq!(count(1, "file", "files"), "1 file");
        assert_eq!(count(0, "file", "files"), "0 files");
    }
}
