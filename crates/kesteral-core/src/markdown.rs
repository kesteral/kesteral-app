//! Markdown to HTML for note previews. Raw HTML is shown as text and only safe link targets survive,
//! so a note can never run script or navigate the app window.

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag};

pub fn to_html(src: &str) -> String {
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let events = Parser::new_ext(src, opts).map(|ev| match ev {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => Event::Start(Tag::Link {
            link_type,
            dest_url: safe_url(dest_url),
            title,
            id,
        }),
        Event::Start(Tag::Image { link_type, dest_url, title, id }) => Event::Start(Tag::Image {
            link_type,
            dest_url: safe_url(dest_url),
            title,
            id,
        }),
        other => other,
    });
    let mut out = String::with_capacity(src.len() * 3 / 2);
    html::push_html(&mut out, events);
    out
}

fn safe_url(url: CowStr<'_>) -> CowStr<'_> {
    let lower = url.trim().to_ascii_lowercase();
    let ok = ["http://", "https://", "mailto:", "#"].iter().any(|p| lower.starts_with(p));
    if ok {
        url
    } else {
        CowStr::Borrowed("#")
    }
}

/// Links to another person are written `[@Name](#person-12)`, so they stay plain Markdown.
pub const PERSON_LINK: &str = "#person-";

/// The text inserted when a person is picked after typing `@` in a note.
pub fn mention(name: &str, id: i64) -> String {
    let name: String = name.chars().filter(|c| !matches!(c, '[' | ']' | '\n' | '\r')).collect();
    format!("[@{}]({PERSON_LINK}{id})", name.trim())
}

/// The person a link points to, if it is a person link.
pub fn person_link_id(href: &str) -> Option<i64> {
    href.strip_prefix(PERSON_LINK)?.parse().ok().filter(|id| *id > 0)
}

/// Every person a note links to, in order, without repeats.
pub fn mentioned_ids(src: &str) -> Vec<i64> {
    let mut out = Vec::new();
    for ev in Parser::new(src) {
        if let Event::Start(Tag::Link { dest_url, .. }) = ev {
            if let Some(id) = person_link_id(&dest_url) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// Points every link to person `from` at person `to` instead, for when two profiles are combined.
pub fn retarget(src: &str, from: i64, to: i64) -> String {
    src.replace(&format!("({PERSON_LINK}{from})"), &format!("({PERSON_LINK}{to})"))
}

/// The `@` being typed just before the caret, as (where the `@` is, what follows it).
/// It must start a word and the text after it may not span lines.
pub fn mention_query(text: &str, caret: usize) -> Option<(usize, String)> {
    let before = text.get(..caret)?;
    let at = before.rfind('@')?;
    let query = &before[at + 1..];
    let starts_word = before[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || c == '(');
    let plain = !query.contains(['\n', '\r', '[', ']', '@']) && query.chars().count() <= 40 && !query.starts_with(' ');
    (starts_word && plain).then(|| (at, query.to_string()))
}

/// First non-empty line without Markdown markers, for note titles in a list.
pub fn first_line(src: &str) -> String {
    let line = src.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let line = line.trim_start_matches(['#', '>', '-', '*', '+', ' ']);
    let mut out: String = line.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
    if out.chars().count() > 80 {
        out = out.chars().take(79).collect::<String>() + "…";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_common_markdown() {
        let html = to_html("# Title\n\n**bold** and `code`\n\n- [x] done\n\n| a | b |\n|---|---|\n| 1 | 2 |");
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<code>code</code>"));
        assert!(html.contains("checkbox"));
        assert!(html.contains("<table>"));
    }

    #[test]
    fn raw_html_is_escaped() {
        let html = to_html("hi <script>alert(1)</script>\n\n<img src=x onerror=alert(1)>");
        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn unsafe_links_are_neutralised() {
        let html = to_html("[a](javascript:alert(1)) [b](https://example.com) [c](file:///C:/x)");
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("file:"));
        assert!(html.contains("https://example.com"));
    }

    #[test]
    fn mentions_render_and_parse() {
        let m = mention("Ana [the] Smith", 12);
        assert_eq!(m, "[@Ana the Smith](#person-12)");
        let note = format!("Met {m} and {} and {m} again", mention("Bo", 3));
        assert!(to_html(&note).contains("href=\"#person-12\""));
        assert_eq!(mentioned_ids(&note), vec![12, 3]);
        assert_eq!(mentioned_ids(&retarget(&note, 12, 5)), vec![5, 3]);
        assert_eq!(person_link_id("#person-x"), None);
        assert_eq!(person_link_id("https://a.com"), None);
    }

    #[test]
    fn finds_the_mention_being_typed() {
        assert_eq!(mention_query("hi @an", 6), Some((3, "an".into())));
        assert_eq!(mention_query("@", 1), Some((0, String::new())));
        assert_eq!(mention_query("Ana Sm", 6), None);
        assert_eq!(mention_query("mail a@b.com", 12), None, "not inside a word");
        assert_eq!(mention_query("hi @an\nx", 8), None, "not across lines");
        assert_eq!(mention_query("hi @ana smith", 13), Some((3, "ana smith".into())));
    }

    #[test]
    fn first_line_strips_markers() {
        assert_eq!(first_line("\n\n## **Meeting** notes\nmore"), "Meeting notes");
        assert_eq!(first_line(""), "");
        assert_eq!(first_line(&"x".repeat(100)).chars().count(), 80);
    }
}
