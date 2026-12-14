//! Presets for the Accounts tab: what each site calls its username and ID, and how to link to a profile.

use crate::fuzzy;

/// How a profile link is built: from the username or from the site's numeric ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    None,
    Username(&'static str),
    Id(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub name: &'static str,
    /// Other names people type, e.g. "insta", "ig".
    pub aliases: &'static [&'static str],
    pub username_label: &'static str,
    pub username_hint: &'static str,
    /// The site's own account ID, e.g. "Discord ID". `None` when there isn't a useful one.
    pub id_label: Option<&'static str>,
    pub id_hint: &'static str,
    pub link: Link,
}

const fn site(
    name: &'static str,
    aliases: &'static [&'static str],
    id_label: Option<&'static str>,
    id_hint: &'static str,
    link: Link,
) -> Site {
    Site {
        name,
        aliases,
        username_label: "Username",
        username_hint: "username",
        id_label,
        id_hint,
        link,
    }
}

const fn named(mut s: Site, label: &'static str, hint: &'static str) -> Site {
    s.username_label = label;
    s.username_hint = hint;
    s
}

pub const OTHER: Site = Site {
    name: "Other site",
    aliases: &["custom", "website", "forum"],
    username_label: "Username",
    username_hint: "username",
    id_label: Some("Account ID"),
    id_hint: "ID, if the site shows one",
    link: Link::None,
};

pub const SITES: &[Site] = &[
    site("Discord", &["dc", "dsc"], Some("Discord ID"), "17-20 digits, e.g. 123456789012345678", Link::Id("https://discord.com/users/{}")),
    site("Instagram", &["insta", "ig", "gram"], Some("User ID"), "numeric ID", Link::Username("https://www.instagram.com/{}/")),
    site("Snapchat", &["snap", "sc"], None, "", Link::Username("https://www.snapchat.com/add/{}")),
    site("TikTok", &["tt", "tik tok"], Some("User ID"), "numeric ID", Link::Username("https://www.tiktok.com/@{}")),
    site("Roblox", &["rbx", "blox"], Some("Roblox user ID"), "e.g. 1234567", Link::Id("https://www.roblox.com/users/{}/profile")),
    site("X (Twitter)", &["twitter", "x", "tweet"], Some("User ID"), "numeric ID", Link::Username("https://x.com/{}")),
    site("Facebook", &["fb", "meta"], Some("Profile ID"), "numeric ID", Link::Username("https://www.facebook.com/{}")),
    site("YouTube", &["yt", "tube"], Some("Channel ID"), "starts with UC…", Link::Username("https://www.youtube.com/@{}")),
    site("Twitch", &["ttv"], Some("User ID"), "numeric ID", Link::Username("https://www.twitch.tv/{}")),
    site("Kick", &[], None, "", Link::Username("https://kick.com/{}")),
    site("Reddit", &["subreddit"], None, "", Link::Username("https://www.reddit.com/user/{}")),
    site("Telegram", &["tg"], Some("User ID"), "numeric ID", Link::Username("https://t.me/{}")),
    named(site("WhatsApp", &["wa", "whats app"], None, "", Link::None), "Phone number", "+1 555 0100"),
    named(site("Signal", &[], None, "", Link::None), "Username or phone", "name.01"),
    site("Threads", &[], None, "", Link::Username("https://www.threads.net/@{}")),
    site("Pinterest", &["pin"], None, "", Link::Username("https://www.pinterest.com/{}/")),
    site("Tumblr", &[], None, "", Link::Username("https://{}.tumblr.com")),
    site("LinkedIn", &["linked in", "li"], None, "", Link::Username("https://www.linkedin.com/in/{}")),
    site("GitHub", &["git", "gh"], Some("User ID"), "numeric ID", Link::Username("https://github.com/{}")),
    site("Spotify", &[], Some("User ID"), "from the profile link", Link::Id("https://open.spotify.com/user/{}")),
    site("SoundCloud", &["sc"], None, "", Link::Username("https://soundcloud.com/{}")),
    named(site("Steam", &["valve"], Some("SteamID64"), "17 digits, starts with 7656…", Link::Id("https://steamcommunity.com/profiles/{}")), "Profile name", "name"),
    named(site("Xbox", &["xbl", "microsoft"], Some("XUID"), "numeric ID", Link::Username("https://www.xbox.com/play/user/{}")), "Gamertag", "gamertag"),
    named(site("PlayStation", &["psn", "ps4", "ps5", "sony"], Some("Account ID"), "numeric ID", Link::None), "PSN ID", "online ID"),
    named(site("Epic Games", &["fortnite", "epic"], Some("Account ID"), "32 characters", Link::None), "Display name", "name"),
    named(site("Minecraft", &["mc", "mojang"], Some("UUID"), "e.g. 069a79f4-44e9-4726-a5be-fca90e38aaf5", Link::Id("https://namemc.com/profile/{}")), "Username", "name"),
    named(site("Nintendo", &["switch"], Some("Friend code"), "SW-1234-5678-9012", Link::None), "Nickname", "name"),
    named(site("Riot Games", &["valorant", "league", "lol", "riot id"], None, "", Link::None), "Riot ID", "name#tag"),
    named(site("Battle.net", &["blizzard", "battletag"], None, "", Link::None), "BattleTag", "name#1234"),
    named(site("Cash App", &["cashapp", "cashtag"], None, "", Link::Username("https://cash.app/${}")), "Cashtag", "name"),
    site("PayPal", &["pp"], None, "", Link::Username("https://www.paypal.me/{}")),
    site("Venmo", &[], None, "", Link::Username("https://account.venmo.com/u/{}")),
    named(site("Email account", &["gmail", "outlook", "yahoo", "icloud", "proton", "mail"], None, "", Link::None), "Email address", "name@example.com"),
    site("OnlyFans", &["of"], None, "", Link::Username("https://onlyfans.com/{}")),
    site("VK", &["vkontakte"], Some("User ID"), "numeric ID", Link::Id("https://vk.com/id{}")),
];

/// The preset with this name (any case), or the "Other site" preset.
pub fn find(name: &str) -> Site {
    SITES
        .iter()
        .copied()
        .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
        .unwrap_or(OTHER)
}

/// Presets best matching what was typed, best first, "Other site" last.
pub fn search(query: &str) -> Vec<Site> {
    let mut out = fuzzy::rank(query, SITES.to_vec(), |s| {
        std::iter::once(s.name).chain(s.aliases.iter().copied()).collect()
    });
    out.push(OTHER);
    out
}

/// Profile link from the username or ID, when the site has a known pattern.
pub fn profile_link(site: &Site, username: &str, id: &str) -> Option<String> {
    let clean = |s: &str| {
        let s = s.trim().trim_start_matches('@').trim_start_matches('$').trim();
        (!s.is_empty() && !s.contains(char::is_whitespace)).then(|| s.to_string())
    };
    match site.link {
        Link::None => None,
        Link::Username(t) => clean(username).map(|u| t.replace("{}", &u)),
        Link::Id(t) => clean(id).map(|i| t.replace("{}", &i)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nicknames_find_sites() {
        assert_eq!(search("insta")[0].name, "Instagram");
        assert_eq!(search("snap")[0].name, "Snapchat");
        assert_eq!(search("twitter")[0].name, "X (Twitter)");
        assert_eq!(search("fortnite")[0].name, "Epic Games");
        assert_eq!(search("robox")[0].name, "Roblox");
        assert_eq!(search("zzzz").len(), 1, "only Other site");
        assert_eq!(search("").len(), SITES.len() + 1);
    }

    #[test]
    fn links_use_username_or_id() {
        let discord = find("discord");
        assert_eq!(discord.id_label, Some("Discord ID"));
        assert_eq!(profile_link(&discord, "mara", "123").as_deref(), Some("https://discord.com/users/123"));
        assert_eq!(profile_link(&discord, "mara", ""), None);
        let tt = find("TikTok");
        assert_eq!(profile_link(&tt, "@mara", "").as_deref(), Some("https://www.tiktok.com/@mara"));
        assert_eq!(profile_link(&find("Roblox"), "", "42").as_deref(), Some("https://www.roblox.com/users/42/profile"));
        assert_eq!(profile_link(&find("Instagram"), "two words", ""), None);
        assert_eq!(find("unknown site").name, "Other site");
    }

    #[test]
    fn site_names_are_unique() {
        for (i, a) in SITES.iter().enumerate() {
            assert!(SITES[i + 1..].iter().all(|b| !b.name.eq_ignore_ascii_case(a.name)), "{}", a.name);
        }
    }
}
