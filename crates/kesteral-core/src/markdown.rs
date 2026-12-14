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
    fn first_line_strips_markers() {
        assert_eq!(first_line("\n\n## **Meeting** notes\nmore"), "Meeting notes");
        assert_eq!(first_line(""), "");
        assert_eq!(first_line(&"x".repeat(100)).chars().count(), 80);
    }
}
