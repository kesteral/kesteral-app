//! Checks on the look and the wording that don't need a window: contrast, tokens, classes and words.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const TOKENS: &str = include_str!("../styles/tokens.css");
const CSS: &str = include_str!("../styles/app.css");

type Rgba = (f64, f64, f64, f64);

/// Every Rust file of the UI except this one, without its test module.
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().is_some_and(|n| n != "look.rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
                out.push((p.display().to_string(), code.to_string()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    assert!(out.len() > 20);
    out
}

fn no_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
    }
    out + rest
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// The names that follow `mark`, such as `.` for classes or `var(--` for tokens.
fn names(text: &str, mark: &str) -> BTreeSet<String> {
    text.match_indices(mark)
        .map(|(i, _)| text[i + mark.len()..].chars().take_while(|c| is_word(*c)).collect::<String>())
        .filter(|n| n.starts_with(|c: char| c.is_ascii_alphabetic()))
        .collect()
}

fn block(from: &str) -> BTreeMap<String, String> {
    let css = no_comments(TOKENS);
    let body = css.split_once(from).unwrap().1.split('}').next().unwrap();
    body.split(';').filter_map(|d| d.trim().strip_prefix("--")?.split_once(':')).map(|(k, v)| (k.trim().into(), v.trim().into())).collect()
}

fn dark() -> BTreeMap<String, String> {
    block(":root {")
}

fn light() -> BTreeMap<String, String> {
    let mut all = dark();
    all.extend(block(":root[data-theme=\"light\"] {"));
    all
}

fn color(v: &str) -> Rgba {
    if let Some(hex) = v.strip_prefix('#') {
        let n = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
        return (n(0), n(2), n(4), 1.0);
    }
    let parts: Vec<f64> =
        v.trim_start_matches("rgba(").trim_end_matches(')').split(',').map(|p| p.trim().parse().unwrap()).collect();
    (parts[0], parts[1], parts[2], parts[3])
}

fn over(top: Rgba, under: Rgba) -> Rgba {
    let mix = |a: f64, b: f64| a * top.3 + b * (1.0 - top.3);
    (mix(top.0, under.0), mix(top.1, under.1), mix(top.2, under.2), 1.0)
}

fn brightness(c: Rgba) -> f64 {
    let l = |v: f64| {
        let v = v / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * l(c.0) + 0.7152 * l(c.1) + 0.0722 * l(c.2)
}

fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (a, b) = (brightness(a), brightness(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Lowest contrast allowed for text or a shape on each surface it is used on. `a+b` is `a` laid over `b`.
const TEXT: f64 = 4.5;
const SHAPE: f64 = 3.0;

#[test]
fn text_and_shapes_stand_out_in_both_themes() {
    let surfaces = ["bg", "panel", "panel-raised", "sunken", "hover"];
    let mut pairs: Vec<(&str, String, f64)> = Vec::new();
    for s in surfaces {
        for t in ["text", "text-body", "text-muted", "accent-text", "danger"] {
            pairs.push((t, s.to_string(), TEXT));
        }
        pairs.push(("accent", s.to_string(), SHAPE));
        pairs.push(("focus-ring", s.to_string(), SHAPE));
        pairs.push(("text-muted", s.to_string(), SHAPE));
    }
    for s in ["bg", "panel", "panel-raised", "sunken"] {
        for soft in ["accent-soft", "accent-soft-hover", "danger-soft", "danger-soft-hover"] {
            pairs.push(("text", format!("{soft}+{s}"), TEXT));
        }
        for t in ["text-body", "text-muted", "accent-text"] {
            pairs.push((t, format!("accent-soft+{s}"), TEXT));
        }
        pairs.push(("danger", format!("danger-soft+{s}"), SHAPE));
    }
    pairs.push(("text", "track".into(), TEXT));
    pairs.push(("text-body", "drop-bg+bg".into(), TEXT));
    pairs.push(("text-body", "map-land".into(), TEXT));
    pairs.push(("text-muted", "map-land".into(), TEXT));
    pairs.push(("on-accent", "marker".into(), TEXT));
    pairs.push(("knob", "text-muted".into(), SHAPE));
    pairs.push(("knob", "accent".into(), SHAPE));
    pairs.push(("viewer-text", "viewer-bg".into(), TEXT));
    pairs.push(("viewer-text", "viewer-hover+viewer-bg".into(), TEXT));
    pairs.push(("viewer-muted", "viewer-bg".into(), TEXT));
    pairs.push(("ink", "paper".into(), TEXT));
    pairs.push(("ink-soft", "paper".into(), TEXT));

    let mut bad = Vec::new();
    for (theme, all) in [("dark", dark()), ("light", light())] {
        for (front, back, least) in &pairs {
            let surface = back.rsplit('+').map(|n| color(&all[n])).reduce(|under, top| over(top, under)).unwrap();
            let got = contrast(over(color(&all[*front]), surface), surface);
            if got < *least {
                bad.push(format!("{theme}: {front} on {back} is {got:.2}, needs {least}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_token_exists_and_is_used() {
    let defined: BTreeSet<String> = dark().into_keys().collect();
    let extra: Vec<_> = light().into_keys().filter(|k| !defined.contains(k)).collect();
    assert!(extra.is_empty(), "only in the light theme: {extra:?}");

    let css = no_comments(CSS);
    let mut used = names(&css, "var(--");
    used.extend(names(TOKENS, "var(--"));
    for (_, code) in sources() {
        used.extend(names(&code, "token(\"--"));
    }
    let local = names(&css, "  --");
    let missing: Vec<_> = used.iter().filter(|u| !defined.contains(*u) && !local.contains(*u)).collect();
    assert!(missing.is_empty(), "used but not defined: {missing:?}");
    let spare: Vec<_> = defined.iter().filter(|d| !used.contains(*d)).collect();
    assert!(spare.is_empty(), "defined but not used: {spare:?}");
}

#[test]
fn colors_and_corners_only_come_from_tokens() {
    let css = no_comments(CSS);
    for line in css.lines().map(str::trim) {
        let Some((prop, value)) = line.trim_end_matches(';').split_once(": ") else { continue };
        if line.ends_with('{') {
            continue;
        }
        for bad in ["#", "rgb", "hsl", "white", "black"] {
            assert!(!value.split([' ', ',', '(']).any(|w| w.starts_with(bad)), "{line}");
        }
        if prop == "border-radius" {
            assert!(value.starts_with("var(--radius-"), "{line}");
        }
    }
    // Round is for a few things only; everything else is boxy.
    let round = css.split('}').filter(|r| r.contains("--radius-pill")).map(|r| r.split('{').next().unwrap().trim().to_string());
    let allowed = ["avatar", "search-pill", "palette-input", "switch", "bar", "scrollbar", "mini-person", "report"];
    let odd: Vec<_> = round.filter(|r| !allowed.iter().any(|a| r.contains(a))).collect();
    assert!(odd.is_empty(), "{odd:?}");
}

#[test]
fn classes_match_between_code_and_styles() {
    let css = no_comments(CSS);
    let selectors: String = css.split('}').filter_map(|r| r.split('{').next()).collect::<Vec<_>>().join("\n");
    let styled: BTreeSet<String> = css
        .split('}')
        .flat_map(|r| r.rsplit_once('{').map(|x| names(x.0, ".")).unwrap_or_default())
        .chain(names(&selectors, "."))
        .collect();
    let mut all = String::new();
    let mut used = BTreeSet::new();
    for (_, code) in sources() {
        for part in code.split("class=\"").skip(1) {
            used.extend(part.split('"').next().unwrap().split_whitespace().map(str::to_string));
        }
        used.extend(names(&code, "class:"));
        all.push_str(&code);
    }
    let bare: Vec<_> = used.iter().filter(|c| !styled.contains(*c)).collect();
    assert!(bare.is_empty(), "used but not styled: {bare:?}");
    let words: BTreeSet<&str> = all.split(|c| !is_word(c)).collect();
    // Ratings are named after what the database stores.
    let stored = ["unverified", "confirmed"];
    let dead: Vec<_> = styled.iter().filter(|c| !words.contains(c.as_str()) && !stored.contains(&c.as_str())).collect();
    assert!(dead.is_empty(), "styled but not used: {dead:?}");
}

/// The text in quotes that a person could read: it has a space, or starts with a capital.
fn visible(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
        for (i, s) in line.replace("\\\"", "'").split('"').enumerate() {
            if i % 2 == 1 && (s.contains(' ') || s.starts_with(|c: char| c.is_uppercase())) && !s.starts_with('<') && !s.starts_with("M ") {
                out.push(s.to_string());
            }
        }
    }
    out
}

#[test]
fn wording_stays_plain() {
    let banned = [
        "entity", "entities", "node", "nodes", "artifact", "artifacts", "provenance", "metadata", "ingest", "stub", "hash", "subject",
        "subjects", "seamless", "powerful", "effortless", "database", "sync",
    ];
    for (file, code) in sources() {
        assert!(!code.contains('\u{2014}'), "em dash in {file}");
        for text in visible(&code) {
            let lower = text.to_lowercase();
            let found: Vec<_> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| banned.contains(w)).collect();
            assert!(found.is_empty(), "{file}: {text:?}");
        }
    }
}

#[test]
fn media_and_controls_are_complete() {
    for (file, code) in sources() {
        for tag in ["<img ", "<video ", "<iframe "] {
            for part in code.split(tag).skip(1) {
                let el = part.split('>').next().unwrap();
                assert!(el.contains("width=") && el.contains("height="), "{file}: {tag}{el}");
                assert!(tag != "<img " || el.contains("alt="), "{file}: {tag}{el}");
            }
        }
        for lone in ["<div on:click", "<span on:click", "<li on:click"] {
            assert!(!code.contains(lone), "{file}: {lone} should be a button or a link");
        }
    }
}

/// The window paints this color before the UI loads, so a different one would flash.
#[test]
fn the_window_starts_in_the_theme_background() {
    let shell = include_str!("../../kesteral-tauri/src/main.rs");
    for (theme, all) in [("Dark", dark()), ("Light", light())] {
        let hex = all["bg"].to_uppercase();
        let want = format!("Theme::{theme} => Color(0x{}, 0x{}, 0x{}, 0xFF)", &hex[1..3], &hex[3..5], &hex[5..7]);
        assert!(shell.contains(&want), "expected {want}");
    }
}
