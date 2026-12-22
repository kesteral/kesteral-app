//! A person's life in order: birthday, moves, events, dated finds and when photos were taken.

use crate::fields;
use crate::kinds::PointKind;
use crate::models::{DataPoint, FileItem, FileKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Born,
    Moved,
    Left,
    Event,
    Photos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `2019`, `2019-05` or `2019-05-21`.
    pub date: String,
    pub moment: Moment,
    pub text: String,
    /// Thumbnails to show, for photos.
    pub photos: Vec<String>,
}

/// The start of a date that sorts correctly: digits and dashes, starting with a four-digit year.
fn sortable(date: &str) -> Option<&str> {
    let date = date.trim();
    let date = date.split(' ').next().unwrap_or(date);
    let year_ok = date.len() >= 4 && date.as_bytes()[..4].iter().all(u8::is_ascii_digit);
    (year_ok && date.bytes().all(|b| b.is_ascii_digit() || b == b'-')).then_some(date)
}

/// Oldest first. Photos taken on the same day share one entry.
pub fn build(points: &[DataPoint], files: &[FileItem]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut add = |date: Option<&str>, moment: Moment, text: String| {
        if let Some(d) = date.and_then(sortable) {
            out.push(Entry { date: d.to_string(), moment, text, photos: Vec::new() });
        }
    };
    for p in points {
        let part = |k: &str| p.extra.get(k).map(String::as_str);
        match p.kind {
            PointKind::Birthday => add(Some(&p.value), Moment::Born, "Born".into()),
            PointKind::PastLocation => {
                add(part(fields::FROM), Moment::Moved, format!("Moved to {}", p.value));
                add(part(fields::TO), Moment::Left, format!("Left {}", p.value));
            }
            PointKind::Event => {
                let text = match p.label.as_deref().filter(|l| !l.is_empty()) {
                    Some(l) => format!("{l}: {}", p.value),
                    None => p.value.clone(),
                };
                add(part(fields::DATE).or(p.found_on.as_deref()), Moment::Event, text);
            }
            _ => {}
        }
    }
    let mut days: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
    for f in files.iter().filter(|f| f.kind() == FileKind::Image) {
        if let Some(day) = f.taken.as_deref().and_then(sortable) {
            days.entry(day).or_default().push(f.sha256.clone());
        }
    }
    out.extend(days.into_iter().map(|(day, photos)| Entry {
        date: day.to_string(),
        moment: Moment::Photos,
        text: crate::models::count(photos.len() as i64, "photo taken", "photos taken"),
        photos,
    }));
    out.sort_by(|a, b| a.date.cmp(&b.date));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Confidence, PointInput};

    fn point(kind: PointKind, value: &str, extra: &[(&str, &str)]) -> DataPoint {
        let i = PointInput::new(kind, value);
        DataPoint {
            id: 1,
            person_id: 1,
            kind,
            label: None,
            value: i.value,
            extra: extra.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            source: None,
            found_on: None,
            confidence: Confidence::Unverified,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn life_is_in_order() {
        let points = [
            point(PointKind::Event, "Graduated", &[("date", "2015-06")]),
            point(PointKind::PastLocation, "Oslo", &[("from", "2012"), ("to", "2018")]),
            point(PointKind::Birthday, "1994-03-02", &[]),
            point(PointKind::Event, "No date", &[]),
            point(PointKind::Email, "a@b.c", &[]),
        ];
        let texts: Vec<String> = build(&points, &[]).into_iter().map(|e| format!("{} {}", e.date, e.text)).collect();
        assert_eq!(texts, ["1994-03-02 Born", "2012 Moved to Oslo", "2015-06 Graduated", "2018 Left Oslo"]);
    }
}
