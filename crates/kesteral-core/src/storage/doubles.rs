//! Find doubles: profiles that look like the same person, and Combine.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};

use crate::activity::{log, Entry};
use crate::connections;
use crate::db::{atomic, now_ms};
use crate::models::{CombineInput, DoublePair, PersonInput, PointInput, PointKind};
use crate::people::{self, link_tags};
use crate::{markdown, notes, points, trash, Error, Result};

/// A value shared by more people than this (a company phone, a family email) says little.
const TOO_COMMON: usize = 6;
const MAX_PAIRS: usize = 200;

/// The part of a detail that must match: case, spacing and phone punctuation don't count.
fn key(kind: PointKind, label: Option<&str>, value: &str) -> Option<String> {
    let v: String = match kind {
        PointKind::Phone => {
            let digits: String = value.chars().filter(char::is_ascii_digit).collect();
            let digits = digits.trim_start_matches('0');
            // Country codes are often left out, so compare the last 8 digits.
            (digits.len() >= 7).then(|| digits[digits.len().saturating_sub(8)..].to_string())?
        }
        PointKind::Plate | PointKind::IdNumber => value.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect(),
        _ => value.trim().trim_start_matches('@').to_lowercase(),
    };
    let site = label.filter(|_| kind == PointKind::Account).unwrap_or("").to_lowercase();
    (v.chars().count() >= 3).then(|| format!("{}\u{1f}{site}\u{1f}{v}", kind.as_db()))
}

fn weight(kind: PointKind) -> u32 {
    match kind {
        PointKind::Email | PointKind::Phone | PointKind::IdNumber | PointKind::Wallet => 60,
        PointKind::Account | PointKind::Plate => 50,
        _ => 30,
    }
}

fn name_words(name: &str) -> Vec<String> {
    let mut w: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .map(crate::fuzzy::norm)
        .filter(|w| !w.is_empty())
        .collect();
    w.sort();
    w
}

/// Likely doubles, most likely first.
pub fn find(conn: &Connection) -> Result<Vec<DoublePair>> {
    let mut why: HashMap<(i64, i64), (u32, Vec<String>)> = HashMap::new();
    let mut note = |a: i64, b: i64, score: u32, reason: String| {
        if a != b {
            let e = why.entry((a.min(b), a.max(b))).or_default();
            if !e.1.contains(&reason) {
                e.0 += score;
                e.1.push(reason);
            }
        }
    };

    let mut shared: HashMap<String, Vec<(i64, String, PointKind)>> = HashMap::new();
    let kinds: Vec<String> =
        PointKind::ALL.iter().filter(|k| k.identifies()).map(|k| format!("'{}'", k.as_db())).collect();
    for o in points::owned(conn, &format!("WHERE d.kind IN ({})", kinds.join(",")), [])? {
        let d = o.point;
        if let Some(k) = key(d.kind, d.label.as_deref(), &d.value) {
            let group = shared.entry(k).or_default();
            if !group.iter().any(|g| g.0 == d.person_id) {
                let reason = format!("Same {}: {}", if d.kind == PointKind::Account { d.title().to_string() } else { d.title().to_lowercase() }, d.value);
                group.push((d.person_id, reason, d.kind));
            }
        }
    }
    for group in shared.values().filter(|g| (2..=TOO_COMMON).contains(&g.len())) {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                note(a.0, b.0, weight(a.2), a.1.clone());
            }
        }
    }

    let everyone = people::list(conn)?;
    let mut names: HashMap<Vec<String>, Vec<i64>> = HashMap::new();
    for p in &everyone {
        let mut mine = HashSet::new();
        for n in std::iter::once(p.name.as_str()).chain(p.aka.iter().flat_map(|a| a.split(','))) {
            let words = name_words(n);
            // A single first name is too common to mean anything on its own.
            if words.len() >= 2 && mine.insert(words.clone()) {
                names.entry(words).or_default().push(p.id);
            }
        }
    }
    let mut similar: HashMap<String, Vec<(&Vec<String>, i64)>> = HashMap::new();
    for (words, ids) in &names {
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                note(*a, *b, 40, "Same name".into());
            }
        }
        // Only names sharing a whole word are compared, which keeps this quick with thousands of people.
        for w in words {
            for id in ids {
                similar.entry(w.clone()).or_default().push((words, *id));
            }
        }
    }
    for group in similar.values().filter(|g| g.len() <= 60) {
        for (i, (wa, a)) in group.iter().enumerate() {
            for (wb, b) in &group[i + 1..] {
                if wa != wb && wa.len() == wb.len() {
                    let differ: Vec<_> = wa.iter().filter(|w| !wb.contains(w)).zip(wb.iter().filter(|w| !wa.contains(w))).collect();
                    if let [(x, y)] = differ[..] {
                        if x.chars().count() >= 4 && crate::fuzzy::typos(x, y) == 1 {
                            note(*a, *b, 25, "Very similar name".into());
                        }
                    }
                }
            }
        }
    }

    let mut dismissed = HashSet::new();
    let mut stmt = conn.prepare_cached("SELECT a, b FROM not_double")?;
    for pair in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        dismissed.insert(pair?);
    }
    let by_id: HashMap<i64, _> = everyone.into_iter().map(|p| (p.id, p)).collect();
    let mut out: Vec<DoublePair> = why
        .into_iter()
        .filter(|(pair, (score, _))| *score >= 25 && !dismissed.contains(pair))
        .filter_map(|((a, b), (score, reasons))| {
            Some(DoublePair { a: by_id.get(&a)?.clone(), b: by_id.get(&b)?.clone(), reasons, score })
        })
        .collect();
    out.sort_by(|x, y| y.score.cmp(&x.score).then(x.a.name.cmp(&y.a.name)).then(x.a.id.cmp(&y.a.id)));
    out.truncate(MAX_PAIRS);
    Ok(out)
}

/// Remembers that two profiles are different people.
pub fn dismiss(conn: &Connection, a: i64, b: i64) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO not_double (a, b) VALUES (?1, ?2)", [a.min(b), a.max(b)])?;
    Ok(())
}

/// Moves everything from one profile to the other, then puts the emptied one in Recently deleted.
pub fn combine(conn: &Connection, input: &CombineInput) -> Result<()> {
    let (keep, gone) = (input.keep, input.remove);
    if keep == gone {
        return Err(Error::invalid("Pick two different people."));
    }
    people::name_of(conn, keep)?;
    let removed = people::get(conn, gone)?;
    atomic(conn, |c| {
        trash::keep_person(c, gone)?;

        let mut mine = points::list(c, keep)?;
        for d in points::list(c, gone)? {
            let same = |x: &&mut crate::models::DataPoint| {
                x.kind == d.kind && x.title() == d.title() && x.value.eq_ignore_ascii_case(&d.value)
            };
            match mine.iter_mut().find(same) {
                // The same detail twice becomes one with the better rating and all of its parts.
                Some(x) => {
                    let mut merged = PointInput::from(x.clone());
                    merged.confidence = x.confidence.max(d.confidence);
                    merged.source = merged.source.or(d.source);
                    merged.found_on = merged.found_on.or(d.found_on);
                    for (k, v) in d.extra {
                        merged.extra.entry(k).or_insert(v);
                    }
                    points::write(c, keep, Some(x.id), &merged)?;
                }
                None => {
                    c.execute("UPDATE data_point SET person_id = ?1 WHERE id = ?2", [keep, d.id])?;
                }
            }
        }
        c.execute("UPDATE note SET person_id = ?1 WHERE person_id = ?2", [keep, gone])?;
        for l in trash::file_links(c, gone)? {
            trash::attach_link(c, keep, &l)?;
        }
        let mut theirs: HashSet<(i64, String)> =
            connections::list(c, keep)?.into_iter().map(|l| (l.other_id, l.relation.to_lowercase())).collect();
        for mut r in connections::rows(c, gone)? {
            let other = if r.from == gone { r.to } else { r.from };
            if other == keep || !theirs.insert((other, r.relation.to_lowercase())) {
                continue;
            }
            if r.from == gone { r.from = keep } else { r.to = keep }
            connections::insert_row(c, &r)?;
        }
        link_tags(c, keep, &removed.tags)?;

        let mut stmt = c.prepare("SELECT id FROM note WHERE body LIKE ?1")?;
        let linked: Vec<i64> =
            stmt.query_map([format!("%({}{gone})%", markdown::PERSON_LINK)], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for id in linked {
            let body = markdown::retarget(&notes::get(c, id)?.body, gone, keep);
            c.execute("UPDATE note SET body = ?2 WHERE id = ?1", params![id, body])?;
        }

        // History moves too, so the kept profile shows both pasts.
        c.execute("UPDATE activity SET other_id = ?1 WHERE person_id = ?2 AND target_kind <> 'person'", [keep, gone])?;
        c.execute("DELETE FROM person WHERE id = ?1", [gone])?;
        people::drop_unused_tags(c)?;

        let fields = PersonInput { name: input.name.clone(), aka: input.aka.clone(), summary: input.summary.clone() };
        people::update(c, keep, &fields)?;
        c.execute(
            "UPDATE person SET avatar_sha = ?2, pinned = pinned OR ?3, is_empty = is_empty AND ?4, updated_at = ?5 WHERE id = ?1",
            params![keep, input.avatar_sha, removed.pinned, removed.is_empty, now_ms()],
        )?;
        let text = format!("Combined {} into {}", removed.name, input.name.trim());
        log(c, Entry::new("combined", "person", keep, keep, text))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Confidence, ConnectionInput};
    use crate::{activity, db};

    fn with(conn: &Connection, name: &str, details: &[(PointKind, &str)]) -> i64 {
        let id = people::sample(conn, name);
        let inputs: Vec<_> = details.iter().map(|(k, v)| PointInput::new(*k, *v)).collect();
        points::add(conn, id, &inputs).unwrap();
        id
    }

    #[test]
    fn finds_shared_details_and_similar_names() {
        let conn = db::open_in_memory().unwrap();
        let a = with(&conn, "Ana Lopez", &[(PointKind::Phone, "+47 22 33 44 55"), (PointKind::Email, "A@b.com")]);
        let b = with(&conn, "A. L.", &[(PointKind::Phone, "0022334455"), (PointKind::Email, "a@B.com")]);
        let c = with(&conn, "Lopez, Ana", &[]);
        let d = with(&conn, "Ana Lopes", &[]);
        with(&conn, "Ana", &[(PointKind::Gender, "Female")]);
        with(&conn, "Bo", &[(PointKind::Gender, "Female")]);
        let pairs: Vec<_> = find(&conn).unwrap().into_iter().map(|p| (p.a.id, p.b.id, p.reasons)).collect();
        assert_eq!((pairs[0].0, pairs[0].1, pairs[0].2.len()), (a, b, 2));
        assert_eq!((pairs[1].0, pairs[1].1, pairs[1].2[0].as_str()), (a, c, "Same name"));
        assert!(pairs.iter().any(|p| p.1 == d && p.2 == ["Very similar name"]));
        assert_eq!(pairs.len(), 4, "a common gender or first name isn't enough: {pairs:?}");
        dismiss(&conn, b, a).unwrap();
        assert_eq!(find(&conn).unwrap().len(), 3);
    }

    #[test]
    fn combining_keeps_everything_once() {
        let conn = db::open_in_memory().unwrap();
        let a = with(&conn, "Ana Lopez", &[(PointKind::Email, "a@b.com")]);
        let b = with(&conn, "Ana L", &[(PointKind::Email, "A@B.com"), (PointKind::Phone, "+47 22 33 44 55")]);
        let c = people::sample(&conn, "Cy");
        let email_b = points::list(&conn, b).unwrap()[0].id;
        points::rate(&conn, email_b, Confidence::Confirmed).unwrap();
        for (p, o) in [(a, c), (b, c), (b, a)] {
            connections::add(&conn, p, &ConnectionInput { other_id: Some(o), relation: "Friend".into(), ..Default::default() }).unwrap();
        }
        notes::create(&conn, c, &markdown::mention("Ana L", b)).unwrap();
        notes::create(&conn, b, "about b").unwrap();
        people::set_tags(&conn, b, &["oslo".into()]).unwrap();

        combine(&conn, &CombineInput { keep: a, remove: b, name: "Ana Lopez".into(), aka: Some("Ana L".into()), summary: "S".into(), avatar_sha: None }).unwrap();

        let p = people::get(&conn, a).unwrap();
        assert_eq!((p.aka.as_deref(), p.tags.as_slice()), (Some("Ana L"), &["oslo".to_string()][..]));
        let d = points::list(&conn, a).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d.iter().find(|d| d.kind == PointKind::Email).unwrap().confidence, Confidence::Confirmed);
        assert_eq!(connections::list(&conn, a).unwrap().len(), 1, "no link to themselves, no repeat");
        assert_eq!(markdown::mentioned_ids(&notes::list(&conn, c).unwrap()[0].body), [a]);
        assert_eq!(notes::list(&conn, a).unwrap().len(), 1);
        assert!(people::get(&conn, b).is_err());
        assert_eq!(activity::for_person(&conn, a).unwrap()[0].summary, "Combined Ana L into Ana Lopez");
        assert_eq!(trash::list(&conn).unwrap()[0].title, "Ana L", "the other profile can still be restored");
    }
}
