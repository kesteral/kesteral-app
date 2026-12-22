//! Every kind of detail, defined once: how it's stored, what it's called, where it's shown and
//! which words find it. Adding a kind means adding one block here (and a rule in `fields.rs`
//! if it has structured parts). The database needs no change.

use serde::{Deserialize, Serialize};

/// Groups details are shown in, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Personal,
    Family,
    Location,
    Contact,
    Online,
    Other,
    /// Accounts have their own tab.
    Accounts,
}

impl Section {
    pub const DETAILS: [Section; 6] =
        [Section::Personal, Section::Family, Section::Location, Section::Contact, Section::Online, Section::Other];

    pub fn label(self) -> &'static str {
        match self {
            Section::Personal => "Personal",
            Section::Family => "Family",
            Section::Location => "Location",
            Section::Contact => "Contact",
            Section::Online => "Online",
            Section::Other => "Other",
            Section::Accounts => "Accounts",
        }
    }
}

macro_rules! kinds {
    ($($(#[$doc:meta])* $name:ident { $db:literal, $label:literal, $section:ident, hint: $hint:literal, words: [$($word:literal),* $(,)?] })*) => {
        /// Kinds of detail a person can have, in the order they are shown.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum PointKind { $($(#[$doc])* $name),* }

        impl PointKind {
            pub const ALL: &'static [PointKind] = &[$(PointKind::$name),*];

            /// The name in the database. Never change one that has shipped.
            pub fn as_db(self) -> &'static str { match self { $(PointKind::$name => $db),* } }
            pub fn label(self) -> &'static str { match self { $(PointKind::$name => $label),* } }
            pub fn section(self) -> Section { match self { $(PointKind::$name => Section::$section),* } }
            /// Placeholder for the value box.
            pub fn hint(self) -> &'static str { match self { $(PointKind::$name => $hint),* } }
            /// Other words that find this kind in the type picker.
            pub fn words(self) -> &'static [&'static str] { match self { $(PointKind::$name => &[$($word),*]),* } }
        }
    };
}

kinds! {
    FullName { "full_name", "Full name", Personal, hint: "First, middle and last name",
        words: ["name", "real name", "legal name", "first name", "last name", "surname", "maiden name"] }
    Gender { "gender", "Gender", Personal, hint: "e.g. Female, Male, Non-binary",
        words: ["sex", "male", "female", "pronouns", "man", "woman"] }
    Birthday { "birthday", "Birthday", Personal, hint: "",
        words: ["dob", "date of birth", "birth", "birthdate", "born", "age"] }
    Height { "height", "Height", Personal, hint: "", words: ["tall", "cm", "feet", "size"] }
    Weight { "weight", "Weight", Personal, hint: "", words: ["kg", "lbs", "pounds", "kilos"] }
    FavoriteColor { "favorite_color", "Favorite color", Personal, hint: "e.g. Purple",
        words: ["colour", "favourite color", "favourite colour", "likes"] }
    Disorder { "disorder", "Disorder", Personal, hint: "e.g. ADHD, asthma",
        words: ["condition", "diagnosis", "illness", "health", "mental", "adhd", "autism", "medical"] }
    IdNumber { "id_number", "ID", Personal, hint: "Number on the document",
        words: ["passport", "national id", "document", "id number"] }
    /// The label holds who it is: Mom or Dad.
    Family { "family", "Family", Family, hint: "First and last name",
        words: ["family name", "parent", "parents", "dad", "father", "papa", "mom", "mum", "mother", "mama"] }
    Location { "location", "Location", Location, hint: "",
        words: ["country", "state", "city", "lives", "lives in", "coordinates", "gps", "where"] }
    PastLocation { "past_location", "Past location", Location, hint: "",
        words: ["moved", "history", "previous", "lived", "former", "country history"] }
    Address { "address", "Address", Location, hint: "Street, number, postcode",
        words: ["street", "home", "house", "postal"] }
    Phone { "phone", "Phone", Contact, hint: "+1 555 0100",
        words: ["number", "phone number", "mobile", "cell", "telephone", "tel"] }
    Email { "email", "Email", Contact, hint: "name@example.com",
        words: ["mail", "e-mail", "gmail", "outlook", "email address"] }
    Device { "device", "Phone model", Contact, hint: "iPhone 15 Pro, Galaxy S23…",
        words: ["iphone", "android", "samsung", "device", "which phone"] }
    Username { "username", "Username", Online, hint: "Username",
        words: ["handle", "nickname", "alias", "screen name", "user"] }
    Ip { "ip", "IP address", Online, hint: "203.0.113.7", words: ["ip", "network", "vpn"] }
    Domain { "domain", "Domain", Online, hint: "example.com", words: ["website", "site", "url", "web", "link"] }
    Wallet { "wallet", "Wallet", Online, hint: "Wallet address",
        words: ["crypto", "bitcoin", "btc", "ethereum", "eth"] }
    Plate { "plate", "Plate", Other, hint: "License plate",
        words: ["car", "license plate", "vehicle", "registration"] }
    Event { "event", "Event", Other, hint: "What happened", words: ["happened", "incident", "date", "timeline"] }
    Custom { "custom", "Field", Other, hint: "Value", words: ["other", "field", "custom"] }
    /// The label holds the site's name.
    Account { "account", "Account", Accounts, hint: "Username", words: ["profile", "social", "login"] }
}

impl PointKind {
    pub fn from_db(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.as_db() == s)
    }

    /// Every kind shown on the Details tab.
    pub fn details() -> impl Iterator<Item = PointKind> {
        Self::ALL.iter().copied().filter(|k| k.section() != Section::Accounts)
    }

    /// Kinds whose label is their real name (a custom field, a site, Mom or Dad).
    pub fn named_by_label(self) -> bool {
        matches!(self, PointKind::Custom | PointKind::Account | PointKind::Family)
    }

    /// Two people sharing one of these are probably the same person.
    pub fn identifies(self) -> bool {
        matches!(
            self,
            PointKind::Email | PointKind::Phone | PointKind::Username | PointKind::Account | PointKind::Wallet
                | PointKind::IdNumber | PointKind::Plate
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_roundtrip_and_are_unique() {
        for (i, k) in PointKind::ALL.iter().enumerate() {
            assert_eq!(PointKind::from_db(k.as_db()), Some(*k));
            assert_eq!(serde_json::to_value(k).unwrap(), k.as_db(), "wire and database names match");
            assert!(PointKind::ALL[i + 1..].iter().all(|o| o.label() != k.label()));
        }
        assert_eq!(PointKind::from_db("nope"), None);
        assert_eq!(PointKind::ALL.len(), 23, "kinds the old version saved must all still load");
    }

    #[test]
    fn nicknames_find_the_right_kind() {
        let first = |q: &str| {
            crate::fuzzy::rank(q, PointKind::details().collect(), |k| {
                std::iter::once(k.label()).chain(k.words().iter().copied()).collect()
            })[0]
        };
        assert_eq!(first("mail"), PointKind::Email);
        assert_eq!(first("dob"), PointKind::Birthday);
        assert_eq!(first("city"), PointKind::Location);
        assert_eq!(first("moved"), PointKind::PastLocation);
        assert_eq!(first("iphone"), PointKind::Device);
        assert_eq!(first("number"), PointKind::Phone);
    }
}
