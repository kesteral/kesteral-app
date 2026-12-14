//! User search: which websites to look a username up on, and how to read
//! their answers. The actual web requests happen in the desktop shell, and
//! only after the user agrees to go online.
//!
//! Every automatic check below was tested against an account that exists and
//! one that doesn't. Sites that answer both the same way (Instagram,
//! Facebook and others) are listed as "check yourself" links instead, so a
//! result is never guessed.

use serde::{Deserialize, Serialize};

/// How a site's answer shows whether the account exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detect {
    /// 200 means it exists; 404, 410 or 400 means it doesn't.
    Status,
    /// 200 and this text is missing means it exists.
    MissingText(&'static str),
    /// 200 and this text is present means it exists.
    FoundText(&'static str),
}

/// How to ask one site about a username. `{}` is replaced with the username.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    pub url: &'static str,
    /// JSON body to POST instead of a GET. `{}` becomes the username as a JSON string.
    pub post: Option<&'static str>,
    pub detect: Detect,
    /// Some sites only answer requests that look like a web browser.
    pub browser: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lookup {
    /// Matches the account preset name where there is one, so results can be
    /// added to a profile as that kind of account.
    pub site: &'static str,
    /// The profile page a person would open.
    pub profile: &'static str,
    /// `None` for sites that can't be checked automatically.
    pub check: Option<Check>,
}

const fn auto(site: &'static str, profile: &'static str, url: &'static str, detect: Detect, browser: bool) -> Lookup {
    Lookup { site, profile, check: Some(Check { url, post: None, detect, browser }) }
}

const fn auto_post(
    site: &'static str,
    profile: &'static str,
    url: &'static str,
    body: &'static str,
    detect: Detect,
) -> Lookup {
    Lookup { site, profile, check: Some(Check { url, post: Some(body), detect, browser: false }) }
}

const fn simple(site: &'static str, profile: &'static str) -> Lookup {
    auto(site, profile, profile, Detect::Status, true)
}

const fn manual(site: &'static str, profile: &'static str) -> Lookup {
    Lookup { site, profile, check: None }
}

use Detect::{FoundText, MissingText, Status};

pub const LOOKUPS: &[Lookup] = &[
    // Social and messaging
    simple("X (Twitter)", "https://x.com/{}"),
    simple("YouTube", "https://www.youtube.com/@{}"),
    simple("Snapchat", "https://www.snapchat.com/add/{}"),
    // Every TikTok page loads with 200; a real account's carries its user data with status 0,
    // a missing one status 10221.
    auto("TikTok", "https://www.tiktok.com/@{}", "https://www.tiktok.com/@{}", FoundText("\"statusCode\":0"), true),
    auto("Telegram", "https://t.me/{}", "https://t.me/{}", FoundText("tgme_page_title"), true),
    auto("Twitch", "https://www.twitch.tv/{}", "https://www.twitch.tv/{}", MissingText("<title>Twitch</title>"), true),
    simple("Tumblr", "https://{}.tumblr.com"),
    auto(
        "Mastodon",
        "https://mastodon.social/@{}",
        "https://mastodon.social/api/v1/accounts/lookup?acct={}",
        Status,
        true,
    ),
    auto(
        "Bluesky",
        "https://bsky.app/profile/{}.bsky.social",
        "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={}.bsky.social",
        Status,
        true,
    ),
    simple("Tellonym", "https://tellonym.me/{}"),
    simple("Linktree", "https://linktr.ee/{}"),
    simple("About.me", "https://about.me/{}"),
    auto("Gravatar", "https://gravatar.com/{}", "https://en.gravatar.com/{}.json", Status, true),
    // Games
    auto_post(
        "Roblox",
        "https://www.roblox.com/user.aspx?username={}",
        "https://users.roblox.com/v1/usernames/users",
        r#"{"usernames":[{}],"excludeBannedUsers":false}"#,
        MissingText("\"data\":[]"),
    ),
    auto(
        "Steam",
        "https://steamcommunity.com/id/{}",
        "https://steamcommunity.com/id/{}",
        MissingText("The specified profile could not be found"),
        true,
    ),
    auto(
        "Minecraft",
        "https://namemc.com/profile/{}",
        "https://api.mojang.com/users/profiles/minecraft/{}",
        Status,
        true,
    ),
    auto("Chess.com", "https://www.chess.com/member/{}", "https://api.chess.com/pub/player/{}", Status, false),
    auto("Lichess", "https://lichess.org/@/{}", "https://lichess.org/api/user/{}", Status, true),
    auto("osu!", "https://osu.ppy.sh/users/{}", "https://osu.ppy.sh/users/{}", Status, false),
    auto("Speedrun.com", "https://www.speedrun.com/users/{}", "https://www.speedrun.com/api/v1/users/{}", Status, true),
    simple("itch.io", "https://{}.itch.io"),
    auto(
        "Duolingo",
        "https://www.duolingo.com/profile/{}",
        "https://www.duolingo.com/2017-06-30/users?username={}",
        MissingText("\"users\":[]"),
        true,
    ),
    auto("Scratch", "https://scratch.mit.edu/users/{}", "https://api.scratch.mit.edu/users/{}", Status, true),
    // Music, video and art
    simple("SoundCloud", "https://soundcloud.com/{}"),
    auto("Mixcloud", "https://www.mixcloud.com/{}/", "https://api.mixcloud.com/{}/", Status, true),
    simple("Last.fm", "https://www.last.fm/user/{}"),
    simple("Vimeo", "https://vimeo.com/{}"),
    simple("Flickr", "https://www.flickr.com/people/{}"),
    simple("DeviantArt", "https://www.deviantart.com/{}"),
    simple("Dribbble", "https://dribbble.com/{}"),
    auto("Wattpad", "https://www.wattpad.com/user/{}", "https://www.wattpad.com/api/v3/users/{}", Status, true),
    simple("Patreon", "https://www.patreon.com/{}"),
    // Code and work
    simple("GitHub", "https://github.com/{}"),
    auto("GitLab", "https://gitlab.com/{}", "https://gitlab.com/api/v4/users?username={}", MissingText("[]"), true),
    auto("Codeberg", "https://codeberg.org/{}", "https://codeberg.org/api/v1/users/{}", Status, false),
    auto("Docker Hub", "https://hub.docker.com/u/{}", "https://hub.docker.com/v2/users/{}/", Status, true),
    auto("DEV", "https://dev.to/{}", "https://dev.to/api/users/by_username?url={}", Status, true),
    auto(
        "Hacker News",
        "https://news.ycombinator.com/user?id={}",
        "https://hacker-news.firebaseio.com/v0/user/{}.json",
        MissingText("null"),
        true,
    ),
    simple("Replit", "https://replit.com/@{}"),
    simple("Kaggle", "https://www.kaggle.com/{}"),
    simple("HackerOne", "https://hackerone.com/{}"),
    simple("Fiverr", "https://www.fiverr.com/{}"),
    auto("Trello", "https://trello.com/{}", "https://trello.com/1/Members/{}", Status, true),
    simple("Pastebin", "https://pastebin.com/u/{}"),
    simple("Slides", "https://slides.com/{}"),
    simple("Habr", "https://habr.com/ru/users/{}/"),
    auto(
        "Wikipedia",
        "https://en.wikipedia.org/wiki/User:{}",
        "https://en.wikipedia.org/w/api.php?action=query&list=users&ususers={}&format=json",
        MissingText("\"missing\""),
        false,
    ),
    // Money and other
    simple("Venmo", "https://account.venmo.com/u/{}"),
    simple("Untappd", "https://untappd.com/user/{}"),
    // Can't be checked automatically: these answer the same way whether or not the account exists.
    manual("Instagram", "https://www.instagram.com/{}/"),
    manual("Facebook", "https://www.facebook.com/{}"),
    manual("Threads", "https://www.threads.net/@{}"),
    manual("Pinterest", "https://www.pinterest.com/{}/"),
    manual("Reddit", "https://www.reddit.com/user/{}"),
    manual("LinkedIn", "https://www.linkedin.com/in/{}"),
    manual("Spotify", "https://open.spotify.com/user/{}"),
    manual("Medium", "https://medium.com/@{}"),
    manual("Cash App", "https://cash.app/${}"),
    manual("PayPal", "https://www.paypal.me/{}"),
    manual("VK", "https://vk.com/{}"),
    // These block automatic checks.
    manual("Kick", "https://kick.com/{}"),
    manual("Xbox", "https://xboxgamertag.com/search/{}"),
    manual("Genius", "https://genius.com/{}"),
];

pub fn automatic() -> impl Iterator<Item = &'static Lookup> {
    LOOKUPS.iter().filter(|l| l.check.is_some())
}

pub fn manual_only() -> impl Iterator<Item = &'static Lookup> {
    LOOKUPS.iter().filter(|l| l.check.is_none())
}

/// What one site said about one username.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "reason")]
pub enum Outcome {
    Found,
    NotFound,
    /// The site blocked the check, timed out or answered oddly.
    Unknown(String),
}

/// One result, sent to the window as the search runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub run: u32,
    pub username: String,
    pub site: String,
    pub url: String,
    pub outcome: Outcome,
}

/// Reads a site's answer. `status` is the HTTP status after redirects.
pub fn judge(detect: Detect, status: u16, body: &str) -> Outcome {
    match (detect, status) {
        (Detect::Status, 200) => Outcome::Found,
        (_, 404 | 410) | (Detect::Status, 400) => Outcome::NotFound,
        (Detect::MissingText(t), 200) => {
            if body.contains(t) {
                Outcome::NotFound
            } else {
                Outcome::Found
            }
        }
        (Detect::FoundText(t), 200) => {
            if body.contains(t) {
                Outcome::Found
            } else {
                Outcome::NotFound
            }
        }
        (_, 403 | 429 | 999) => Outcome::Unknown("The site blocked the check".into()),
        (_, s) => Outcome::Unknown(format!("The site answered with code {s}")),
    }
}

/// Fills `{}` in a URL with the username, made safe for a URL.
pub fn fill(template: &str, username: &str) -> String {
    let encoded: String = username
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    template.replace("{}", &encoded)
}

/// Trims a username and drops a leading `@`. `None` when it can't be a
/// username: empty, too long, or containing spaces or other symbols.
pub fn clean_username(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('@');
    let ok = (1..=40).contains(&s.chars().count())
        && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'));
    ok.then(|| s.to_string())
}

/// Usernames worth searching from a person's details and accounts, in order, without repeats.
pub fn usernames_from<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in values {
        if let Some(u) = clean_username(v) {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&u)) {
                out.push(u);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lookup_has_a_username_slot_and_https() {
        for l in LOOKUPS {
            assert!(l.profile.starts_with("https://") && l.profile.contains("{}"), "{}", l.site);
            if let Some(c) = l.check {
                let slot = c.url.contains("{}") || c.post.is_some_and(|b| b.contains("{}"));
                assert!(c.url.starts_with("https://") && slot, "{}", l.site);
            }
        }
        let mut names: Vec<_> = LOOKUPS.iter().map(|l| l.site).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), LOOKUPS.len(), "no site listed twice");
        assert!(automatic().count() >= 45);
        assert!(manual_only().any(|l| l.site == "Instagram"));
    }

    #[test]
    fn site_names_match_account_presets_where_they_exist() {
        for name in ["X (Twitter)", "Roblox", "Steam", "Snapchat", "Telegram", "GitHub", "Instagram", "Xbox"] {
            assert!(LOOKUPS.iter().any(|l| l.site == name));
            assert_eq!(crate::sites::find(name).name, name);
        }
    }

    #[test]
    fn judging_answers() {
        assert_eq!(judge(Status, 200, ""), Outcome::Found);
        assert_eq!(judge(Status, 404, ""), Outcome::NotFound);
        assert_eq!(judge(Status, 400, ""), Outcome::NotFound);
        assert!(matches!(judge(Status, 403, ""), Outcome::Unknown(_)));
        assert!(matches!(judge(Status, 500, ""), Outcome::Unknown(_)));
        assert_eq!(judge(MissingText("could not be found"), 200, "profile could not be found"), Outcome::NotFound);
        assert_eq!(judge(MissingText("could not be found"), 200, "<h1>Gabe</h1>"), Outcome::Found);
        assert_eq!(judge(FoundText("tgme_page_title"), 200, "<div class=\"tgme_page_title\">"), Outcome::Found);
        assert_eq!(judge(FoundText("tgme_page_title"), 200, "<div>"), Outcome::NotFound);
        assert_eq!(judge(MissingText("[]"), 404, ""), Outcome::NotFound);
        assert!(matches!(judge(MissingText("[]"), 400, ""), Outcome::Unknown(_)), "400 only counts for status checks");
    }

    #[test]
    fn usernames_are_encoded_and_cleaned() {
        assert_eq!(fill("https://x.com/{}", "a.b_c-d"), "https://x.com/a.b_c-d");
        assert_eq!(fill("https://x.com/{}", "ü/?"), "https://x.com/%C3%BC%2F%3F");
        assert_eq!(clean_username(" @Name_01 "), Some("Name_01".into()));
        assert_eq!(clean_username("two words"), None);
        assert_eq!(clean_username("+1 555 0100"), None);
        assert_eq!(clean_username(""), None);
        assert_eq!(clean_username(&"a".repeat(41)), None);
        assert_eq!(usernames_from(["ana", "@Ana", "bo b", "ana.k"]), vec!["ana", "ana.k"]);
    }
}
