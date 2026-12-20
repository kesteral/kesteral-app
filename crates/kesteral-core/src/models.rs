//! Types shared between the shell and the UI. Kept free of storage concerns so they compile to WASM.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub sidebar_collapsed: bool,
    /// The user agreed once that User search may go online; the dialog isn't shown again.
    pub online_agreed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            sidebar_collapsed: false,
            online_agreed: false,
        }
    }
}

/// How sure I am about a data point. Stored as `unverified` / `likely` / `confirmed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    #[default]
    Unverified,
    Likely,
    Confirmed,
}

impl Confidence {
    pub const ALL: [Confidence; 3] = [Confidence::Unverified, Confidence::Likely, Confidence::Confirmed];

    pub fn as_db(self) -> &'static str {
        match self {
            Confidence::Unverified => "unverified",
            Confidence::Likely => "likely",
            Confidence::Confirmed => "confirmed",
        }
    }

    pub fn from_db(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_db() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Confidence::Unverified => "Not sure",
            Confidence::Likely => "Probably",
            Confidence::Confirmed => "Sure",
        }
    }
}

/// Kinds of data point a person can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointKind {
    Email,
    Phone,
    Username,
    Address,
    Ip,
    Domain,
    Wallet,
    Plate,
    IdNumber,
    Custom,
    Account,
    Event,
    Birthday,
    Height,
    Weight,
    Location,
    PastLocation,
    Device,
    FullName,
    Gender,
    FavoriteColor,
    Disorder,
    Family,
}

impl PointKind {
    pub const ALL: [PointKind; 23] = [
        PointKind::Email,
        PointKind::Phone,
        PointKind::Username,
        PointKind::Address,
        PointKind::Ip,
        PointKind::Domain,
        PointKind::Wallet,
        PointKind::Plate,
        PointKind::IdNumber,
        PointKind::Custom,
        PointKind::Account,
        PointKind::Event,
        PointKind::Birthday,
        PointKind::Height,
        PointKind::Weight,
        PointKind::Location,
        PointKind::PastLocation,
        PointKind::Device,
        PointKind::FullName,
        PointKind::Gender,
        PointKind::FavoriteColor,
        PointKind::Disorder,
        PointKind::Family,
    ];

    pub fn as_db(self) -> &'static str {
        match self {
            PointKind::Email => "email",
            PointKind::Phone => "phone",
            PointKind::Username => "username",
            PointKind::Address => "address",
            PointKind::Ip => "ip",
            PointKind::Domain => "domain",
            PointKind::Wallet => "wallet",
            PointKind::Plate => "plate",
            PointKind::IdNumber => "id_number",
            PointKind::Custom => "custom",
            PointKind::Account => "account",
            PointKind::Event => "event",
            PointKind::Birthday => "birthday",
            PointKind::Height => "height",
            PointKind::Weight => "weight",
            PointKind::Location => "location",
            PointKind::PastLocation => "past_location",
            PointKind::Device => "device",
            PointKind::FullName => "full_name",
            PointKind::Gender => "gender",
            PointKind::FavoriteColor => "favorite_color",
            PointKind::Disorder => "disorder",
            PointKind::Family => "family",
        }
    }

    pub fn from_db(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_db() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            PointKind::Email => "Email",
            PointKind::Phone => "Phone",
            PointKind::Username => "Username",
            PointKind::Address => "Address",
            PointKind::Ip => "IP address",
            PointKind::Domain => "Domain",
            PointKind::Wallet => "Wallet",
            PointKind::Plate => "Plate",
            PointKind::IdNumber => "ID",
            PointKind::Custom => "Field",
            PointKind::Account => "Account",
            PointKind::Event => "Event",
            PointKind::Birthday => "Birthday",
            PointKind::Height => "Height",
            PointKind::Weight => "Weight",
            PointKind::Location => "Location",
            PointKind::PastLocation => "Past location",
            PointKind::Device => "Phone model",
            PointKind::FullName => "Full name",
            PointKind::Gender => "Gender",
            PointKind::FavoriteColor => "Favorite color",
            PointKind::Disorder => "Disorder",
            PointKind::Family => "Family",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub people: i64,
    pub pinned: i64,
    pub projects: i64,
    pub open_projects: i64,
    pub files: i64,
    pub connections: i64,
    pub data_points: i64,
    pub to_double_check: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonCard {
    pub id: i64,
    pub name: String,
    pub aka: Option<String>,
    pub is_empty: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityItem {
    pub id: i64,
    pub at: i64,
    pub action: String,
    pub target_kind: String,
    pub target_id: Option<i64>,
    pub summary: String,
}

/// A data point rated "Not sure" that is waiting for a second look.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoubleCheckItem {
    pub id: i64,
    pub person_id: i64,
    pub person_name: String,
    pub kind: PointKind,
    pub label: Option<String>,
    pub value: String,
    pub source: Option<String>,
    pub found_on: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dashboard {
    pub stats: Stats,
    pub recent: Vec<ActivityItem>,
    pub pinned: Vec<PersonCard>,
    pub double_check: Vec<DoubleCheckItem>,
}

/// Short reference to a person, e.g. in a file's "Linked to" list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonRef {
    pub id: i64,
    pub name: String,
}

/// One row of the People list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Editable fields of a person.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonInput {
    pub name: String,
    pub aka: Option<String>,
    pub summary: String,
}

/// An email, phone, account, custom field... with where it came from and how sure I am.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataPoint {
    pub id: i64,
    pub person_id: i64,
    pub kind: PointKind,
    pub label: Option<String>,
    pub value: String,
    /// Structured parts, e.g. `city`/`country`/`coords` for a location or `user_id`/`password` for an account.
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointInput {
    pub kind: PointKind,
    pub label: Option<String>,
    pub value: String,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub person_id: Option<i64>,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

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

/// A stored file. The `link_*` fields describe how it is attached to one person, when listed for a profile.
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

/// "Where I found it", "Found on" and the rating for a file attached to a person.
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
    if v >= 100.0 {
        format!("{v:.0} {}", UNITS[unit])
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidence_roundtrip_and_labels() {
        for c in Confidence::ALL {
            assert_eq!(Confidence::from_db(c.as_db()), Some(c));
        }
        assert_eq!(Confidence::Unverified.label(), "Not sure");
        assert_eq!(Confidence::Likely.label(), "Probably");
        assert_eq!(Confidence::Confirmed.label(), "Sure");
        assert_eq!(Confidence::from_db("maybe"), None);
    }

    #[test]
    fn point_kind_roundtrip() {
        for k in PointKind::ALL {
            assert_eq!(PointKind::from_db(k.as_db()), Some(k));
        }
    }

    #[test]
    fn settings_default_is_dark_and_tolerates_missing_fields() {
        assert_eq!(Settings::default().theme, Theme::Dark);
        let s: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(s.theme, Theme::Light);
        assert!(!s.sidebar_collapsed);
    }
    #[test]
    fn file_kind_from_mime() {
        assert_eq!(FileKind::from_mime("image/jpeg"), FileKind::Image);
        assert_eq!(FileKind::from_mime("application/pdf"), FileKind::Pdf);
        assert_eq!(FileKind::from_mime("text/plain; charset=utf-8"), FileKind::Text);
        assert_eq!(FileKind::from_mime("application/octet-stream"), FileKind::Other);
        assert_eq!(FileKind::from_mime("audio/mpeg"), FileKind::Audio);
        assert_eq!(FileKind::from_mime("video/quicktime"), FileKind::Video);
    }

    #[test]
    fn sizes_are_friendly() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_size(300 * 1024 * 1024), "300 MB");
    }
}
