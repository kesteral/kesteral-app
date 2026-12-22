//! Add from text: finds details in anything pasted (a bio, a signature, a list). Runs on this computer
//! only; the user picks what to keep before anything is saved.

use std::net::IpAddr;

use crate::fields;
use crate::kinds::PointKind;
use crate::models::PointInput;
use crate::sites::{self, Link};

/// Details found in `text`, in reading order, without repeats.
pub fn details(text: &str) -> Vec<PointInput> {
    let mut out: Vec<PointInput> = Vec::new();
    let mut add = |p: PointInput| {
        let clean = fields::normalize(p.kind, &p.value, &p.extra);
        let Ok((value, extra)) = clean else { return };
        let p = PointInput { value, extra, ..p };
        if !out.iter().any(|o| o.kind == p.kind && o.label == p.label && o.value.eq_ignore_ascii_case(&p.value)) {
            out.push(p);
        }
    };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(p) = labelled(line) {
            add(p);
        } else {
            scan(line, &mut add);
        }
    }
    out
}

/// `Email: a@b.c`, `Discord - name`, `Birthday: 1990-01-02`.
fn labelled(line: &str) -> Option<PointInput> {
    let (name, value) = line.split_once(": ").or_else(|| line.split_once(" - ")).or_else(|| line.split_once(":\t"))?;
    let name = name.trim_start_matches(['-', '*', '•', ' ']).trim().to_lowercase();
    let value = value.trim();
    if value.is_empty() || name.is_empty() || name.len() > 24 {
        return None;
    }
    let site = sites::SITES
        .iter()
        .find(|s| s.name.to_lowercase() == name || (name.len() > 2 && s.aliases.contains(&name.as_str())));
    let kind = PointKind::details().find(|k| {
        *k != PointKind::Custom && (k.label().to_lowercase() == name || k.words().contains(&name.as_str()))
    });
    match (kind, site) {
        // A web address after a site's name is a link to that account.
        (_, Some(_)) if value.contains("://") => web(value),
        (Some(PointKind::Email), _) if !is_email(value) => None,
        (Some(PointKind::Phone), _) => phone(value).map(|v| PointInput::new(PointKind::Phone, v)),
        (Some(PointKind::Birthday), _) => iso_date(value).map(|d| PointInput::new(PointKind::Birthday, d)),
        (Some(PointKind::Domain), _) => web(value),
        (Some(PointKind::Location), _) => Some(place(value)),
        // These need structured parts, so a plain line isn't enough.
        (Some(PointKind::Height | PointKind::Weight | PointKind::PastLocation | PointKind::Family), _) => None,
        (Some(k), _) => Some(PointInput::new(k, value)),
        (None, Some(s)) if !value.contains(char::is_whitespace) => {
            Some(PointInput { label: Some(s.name.into()), ..PointInput::new(PointKind::Account, value) })
        }
        _ => None,
    }
}

fn place(value: &str) -> PointInput {
    let mut p = PointInput::new(PointKind::Location, "");
    if fields::parse_coords(value).is_some() {
        p.extra.insert(fields::COORDS.into(), value.into());
        return p;
    }
    let parts: Vec<&str> = value.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    let keys: &[&str] = match parts.len() {
        1 => &[fields::CITY],
        2 => &[fields::CITY, fields::COUNTRY],
        _ => &[fields::CITY, fields::STATE, fields::COUNTRY],
    };
    for (k, v) in keys.iter().zip(parts) {
        p.extra.insert(k.to_string(), v.into());
    }
    p
}

/// Loose text: look at each word on its own, then for coordinates and phone numbers that span words.
fn scan(line: &str, add: &mut impl FnMut(PointInput)) {
    let mut rest = String::with_capacity(line.len());
    for raw in line.split_whitespace() {
        let word = raw.trim_matches(|c: char| matches!(c, ',' | ';' | '.' | '<' | '>' | '(' | ')' | '[' | ']' | '"' | '\'' | '!' | '?'));
        let found = if is_email(word) {
            Some(PointInput::new(PointKind::Email, word))
        } else if word.contains("://") || word.starts_with("www.") {
            web(word)
        } else if word.parse::<IpAddr>().is_ok() && word.len() >= 7 {
            Some(PointInput::new(PointKind::Ip, word))
        } else if is_wallet(word) {
            Some(PointInput::new(PointKind::Wallet, word))
        } else if known_domain(word) {
            web(&format!("https://{word}"))
        } else if word.len() > 2 && word.starts_with('@') && crate::usersearch::clean_username(word).is_some() {
            Some(PointInput::new(PointKind::Username, &word[1..]))
        } else {
            None
        };
        match found {
            Some(p) => {
                add(p);
                rest.push('|');
            }
            None => rest.push_str(raw),
        }
        rest.push(' ');
    }
    for piece in rest.split('|') {
        if let Some(c) = coords(piece) {
            let mut p = PointInput::new(PointKind::Location, "");
            p.extra.insert(fields::COORDS.into(), c);
            add(p);
        } else {
            for run in number_runs(piece) {
                if let Some(v) = phone(run) {
                    add(PointInput::new(PointKind::Phone, v));
                }
            }
        }
    }
}

fn is_email(w: &str) -> bool {
    let Some((user, host)) = w.split_once('@') else { return false };
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '%'));
    let tld = host.rsplit_once('.').map(|(h, t)| !h.is_empty() && t.len() >= 2 && t.chars().all(char::is_alphabetic));
    ok(user) && ok(host) && tld == Some(true)
}

fn is_wallet(w: &str) -> bool {
    let alnum = w.bytes().all(|b| b.is_ascii_alphanumeric());
    let base58 = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() && !matches!(b, b'0' | b'O' | b'I' | b'l'));
    let digits = w.bytes().filter(u8::is_ascii_digit).count();
    match w.len() {
        42 if w.starts_with("0x") => w[2..].bytes().all(|b| b.is_ascii_hexdigit()),
        42..=62 if w.starts_with("bc1") => alnum,
        26..=35 if w.starts_with(['1', '3']) => base58(w) && digits < w.len() && digits > 1,
        _ => false,
    }
}

/// `t.me/name` written without `https://`.
fn known_domain(w: &str) -> bool {
    w.contains('/') && split_link(&format!("https://{w}")).is_some()
}

/// The preset and username or ID in a profile link, if it follows a known site's pattern.
fn split_link(url: &str) -> Option<(&'static str, String, bool)> {
    let bare = |u: &str| {
        let u = u.split_once("://").map_or(u, |(_, r)| r);
        u.trim_start_matches("www.").trim_start_matches("m.").to_string()
    };
    let link = bare(url);
    let link = link.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    sites::SITES.iter().find_map(|s| {
        let (template, by_id) = match s.link {
            Link::None => return None,
            Link::Username(t) => (t, false),
            Link::Id(t) => (t, true),
        };
        let template = bare(template);
        let (before, after) = template.split_once("{}")?;
        let name = strip_ignoring_case(link, before)?;
        let after = after.trim_end_matches('/');
        let name = if after.is_empty() { name } else { name.strip_suffix(after)? };
        let ok = !name.is_empty() && !name.contains(['/', ' ']);
        ok.then(|| (s.name, name.trim_start_matches('@').to_string(), by_id))
    })
}

fn strip_ignoring_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

/// A web address: an account when it's a known site, otherwise a website.
fn web(url: &str) -> Option<PointInput> {
    let url = url.trim_end_matches(['.', ',', ')']);
    if let Some((site, name, by_id)) = split_link(url) {
        let mut p = PointInput { label: Some(site.into()), ..PointInput::new(PointKind::Account, "") };
        if by_id {
            p.extra.insert(fields::USER_ID.into(), name);
        } else {
            p.value = name;
        }
        p.extra.insert(fields::URL.into(), if url.contains("://") { url.into() } else { format!("https://{url}") });
        return Some(p);
    }
    url.contains('.').then(|| PointInput::new(PointKind::Domain, url))
}

/// `59.9139, 10.7522`, only when both parts have decimals, so ordinary numbers aren't mistaken for a place.
fn coords(piece: &str) -> Option<String> {
    let words: Vec<&str> = piece.split([' ', ',', ';']).filter(|w| !w.is_empty()).collect();
    words.windows(2).find_map(|w| {
        let precise = |s: &str| s.split_once('.').is_some_and(|(_, d)| d.len() >= 3);
        let text = format!("{}, {}", w[0], w[1]);
        (precise(w[0]) && precise(w[1]) && fields::parse_coords(&text).is_some()).then_some(text)
    })
}

/// Stretches made only of characters a phone number can have.
fn number_runs(piece: &str) -> impl Iterator<Item = &str> {
    piece
        .split(|c: char| !(c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | ' ' | '.' | '/')))
        .map(str::trim)
        .filter(|r| !r.is_empty())
}

/// A phone number: 8 to 15 digits with a leading `+` or `0`, or grouped like `(555) 010-0199`. Not a date.
fn phone(run: &str) -> Option<String> {
    let run = run.trim().trim_end_matches(['-', '.', '/', '(', ' ']);
    let digits = run.bytes().filter(u8::is_ascii_digit).count();
    let shaped = run.starts_with(['+', '0', '(']) || run[1.min(run.len())..].contains(['-', ' ']);
    let only = run.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | ' ' | '.' | '/'));
    ((8..=15).contains(&digits) && shaped && only && iso_date(run).is_none()).then(|| run.to_string())
}

/// Exactly `YYYY-MM-DD`, or `DD.MM.YYYY` turned into it.
fn iso_date(s: &str) -> Option<String> {
    let s = s.trim();
    let p: Vec<&str> = s.split(['-', '.', '/']).collect();
    let [a, b, c] = p.as_slice() else { return None };
    let (y, m, d) = if a.len() == 4 { (a, b, c) } else if c.len() == 4 && s.contains('.') { (c, b, a) } else { return None };
    let (yn, mn, dn): (u32, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    ((1000..3000).contains(&yn) && (1..=12).contains(&mn) && (1..=31).contains(&dn)).then(|| format!("{yn:04}-{mn:02}-{dn:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<(PointKind, String)> {
        details(text).into_iter().map(|p| (p.kind, p.value)).collect()
    }

    #[test]
    fn finds_contacts_in_loose_text() {
        let got = found("Reach me at Ana.Lopez@example.com, or call +47 22 33 44 55. Server 203.0.113.7!");
        assert_eq!(
            got,
            [
                (PointKind::Email, "Ana.Lopez@example.com".into()),
                (PointKind::Ip, "203.0.113.7".into()),
                (PointKind::Phone, "+47 22 33 44 55".into()),
            ]
        );
    }

    #[test]
    fn links_become_accounts() {
        let got = details("https://www.instagram.com/ana.l/ and t.me/ana_l and https://example.org/blog");
        assert_eq!(got[0].label.as_deref(), Some("Instagram"));
        assert_eq!(got[0].value, "ana.l");
        assert_eq!((got[1].label.as_deref(), got[1].value.as_str()), (Some("Telegram"), "ana_l"));
        assert_eq!((got[2].kind, got[2].value.as_str()), (PointKind::Domain, "https://example.org/blog"));
        let roblox = &details("https://www.roblox.com/users/42/profile")[0];
        assert_eq!(roblox.extra.get(fields::USER_ID).map(String::as_str), Some("42"));
    }

    #[test]
    fn labelled_lines_use_their_label() {
        let got = details("Name: Ana Lopez\nBirthday: 2.3.1994\n- Discord: ana_l\nLives in: Oslo, Norway\nPhone: 555-0100-22");
        let kinds: Vec<_> = got.iter().map(|p| (p.kind, p.value.as_str())).collect();
        assert_eq!(
            kinds,
            [
                (PointKind::FullName, "Ana Lopez"),
                (PointKind::Birthday, "1994-03-02"),
                (PointKind::Account, "ana_l"),
                (PointKind::Location, "Oslo, Norway"),
                (PointKind::Phone, "555-0100-22"),
            ]
        );
    }

    #[test]
    fn coordinates_wallets_and_handles() {
        assert_eq!(found("met at 59.9139, 10.7522")[0], (PointKind::Location, "59.913900, 10.752200".into()));
        assert_eq!(found("0x52908400098527886E0F7030069857D2E4169EE7")[0].0, PointKind::Wallet);
        assert_eq!(found("ask @ana_l about it"), [(PointKind::Username, "ana_l".into())]);
    }

    #[test]
    fn ordinary_text_gives_nothing() {
        for text in ["", "We met in 2019 at 14:30.", "Paid 1200 for 3 nights", "on 2024-05-01 she left", "a/b testing", "https://", "é@ü", "- : -"] {
            assert!(details(text).is_empty(), "{text:?} gave {:?}", details(text));
        }
    }

    #[test]
    fn repeats_are_dropped() {
        assert_eq!(details("a@b.co A@B.co a@b.co").len(), 1);
    }
}
