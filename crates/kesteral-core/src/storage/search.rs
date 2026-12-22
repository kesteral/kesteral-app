//! Search everything: names, details, notes and file names. Whole words come from the full-text
//! index; parts of words ("oe_9" inside "zoe_99") and small typos in names are found too.

use std::collections::HashSet;

use rusqlite::{params, Connection, Row};

use crate::models::{HitKind, PointKind, SavedSearch, SearchHit};
use crate::{fuzzy, Error, Result};

/// Marks around the matching part of a hit's text.
pub const MARK: [char; 2] = ['\u{2}', '\u{3}'];

/// `ana oslo` becomes `"ana"* "oslo"*`: every word must match, the end of each may be missing.
fn fts_query(q: &str) -> Option<String> {
    let words: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn like_pattern(q: &str) -> String {
    let mut p = String::from("%");
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            p.push('\\');
        }
        p.push(c);
    }
    p.push('%');
    p
}

/// Wraps the first place `q` appears in marks, ignoring case.
fn mark(text: &str, q: &str) -> String {
    let lower = text.to_lowercase();
    match lower.find(&q.to_lowercase()) {
        // Lowercasing can change lengths in some scripts; then leave the text plain.
        Some(at) if lower.len() == text.len() && text.is_char_boundary(at) && text.is_char_boundary(at + q.len()) => {
            format!("{}{}{}{}{}", &text[..at], MARK[0], &text[at..at + q.len()], MARK[1], &text[at + q.len()..])
        }
        _ => text.to_string(),
    }
}

fn tab_for(kind: PointKind) -> &'static str {
    if kind == PointKind::Account { "accounts" } else { "details" }
}

struct Found {
    hits: Vec<SearchHit>,
    seen: HashSet<(HitKind, i64, i64)>,
}

impl Found {
    fn add(&mut self, h: SearchHit) {
        if self.seen.insert((h.kind, h.id, h.person_id)) {
            self.hits.push(h);
        }
    }

    fn run(&mut self, conn: &Connection, sql: &str, args: impl rusqlite::Params, map: impl Fn(&Row<'_>) -> rusqlite::Result<SearchHit>) -> Result<()> {
        let mut stmt = conn.prepare_cached(sql)?;
        for h in stmt.query_map(args, map)? {
            self.add(h?);
        }
        Ok(())
    }
}

fn person_hit(r: &Row<'_>) -> rusqlite::Result<SearchHit> {
    let id = r.get(0)?;
    let name: String = r.get(1)?;
    Ok(SearchHit {
        kind: HitKind::Person,
        id,
        person_id: id,
        text: name.clone(),
        person_name: name,
        avatar_sha: r.get(2)?,
        label: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
        tab: "details".into(),
    })
}

fn detail_hit(r: &Row<'_>) -> rusqlite::Result<SearchHit> {
    let kind = PointKind::from_db(&r.get::<_, String>(4)?).unwrap_or(PointKind::Custom);
    let label: Option<String> = r.get(5)?;
    Ok(SearchHit {
        kind: HitKind::Detail,
        id: r.get(0)?,
        person_id: r.get(1)?,
        person_name: r.get(2)?,
        avatar_sha: r.get(3)?,
        label: label.filter(|l| kind.named_by_label() && !l.is_empty()).unwrap_or_else(|| kind.label().into()),
        text: r.get(6)?,
        tab: tab_for(kind).into(),
    })
}

fn other_hit(r: &Row<'_>, kind: HitKind) -> rusqlite::Result<SearchHit> {
    let tab = match kind {
        HitKind::Note => "notes",
        _ if r.get::<_, bool>(6)? => "voice",
        _ if r.get::<_, String>(5)?.starts_with("image/") => "pictures",
        _ => "files",
    };
    Ok(SearchHit {
        kind,
        id: r.get(0)?,
        person_id: r.get(1)?,
        person_name: r.get(2)?,
        avatar_sha: r.get(3)?,
        text: r.get(4)?,
        label: if kind == HitKind::Note { "Note" } else { "File" }.into(),
        tab: tab.into(),
    })
}

/// Best matches first within each kind: people, details, notes, files. `limit` applies to each kind.
pub fn search(conn: &Connection, query: &str, limit: i64) -> Result<Vec<SearchHit>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Found { hits: Vec::new(), seen: HashSet::new() };
    let fts = fts_query(q);
    let like = (q.chars().count() >= 2).then(|| like_pattern(q));

    if let Some(m) = &fts {
        out.run(
            conn,
            "SELECT p.id, p.name, p.avatar_sha, p.aka FROM person_fts f JOIN person p ON p.id = f.rowid
             WHERE person_fts MATCH ?1 ORDER BY bm25(person_fts, 10.0, 6.0, 1.0), p.updated_at DESC LIMIT ?2",
            params![m, limit],
            person_hit,
        )?;
    }
    if let Some(l) = &like {
        out.run(
            conn,
            "SELECT id, name, avatar_sha, aka FROM person WHERE name LIKE ?1 ESCAPE '\\' OR aka LIKE ?1 ESCAPE '\\'
             ORDER BY updated_at DESC LIMIT ?2",
            params![l, limit],
            person_hit,
        )?;
    }
    if out.hits.is_empty() && q.chars().count() >= 3 {
        let mut stmt = conn.prepare_cached("SELECT id, name, avatar_sha, aka FROM person")?;
        let everyone = stmt.query_map([], person_hit)?.collect::<rusqlite::Result<Vec<_>>>()?;
        for h in fuzzy::rank(q, everyone, |h| vec![&h.person_name, &h.label]).into_iter().take(5) {
            out.add(h);
        }
    }
    out.hits.truncate(limit as usize);

    const DETAIL: &str = "d.id, d.person_id, p.name, p.avatar_sha, d.kind, d.label";
    if let Some(m) = &fts {
        out.run(
            conn,
            &format!(
                "SELECT {DETAIL}, highlight(data_point_fts, 1, char(2), char(3))
                 FROM data_point_fts f JOIN data_point d ON d.id = f.rowid JOIN person p ON p.id = d.person_id
                 WHERE data_point_fts MATCH ?1 ORDER BY bm25(data_point_fts, 2.0, 10.0, 1.0, 3.0) LIMIT ?2"
            ),
            params![m, limit],
            detail_hit,
        )?;
    }
    if let Some(l) = &like {
        out.run(
            conn,
            &format!(
                "SELECT {DETAIL}, d.value FROM data_point d JOIN person p ON p.id = d.person_id
                 WHERE d.value LIKE ?1 ESCAPE '\\' ORDER BY d.updated_at DESC LIMIT ?2"
            ),
            params![l, limit],
            |r| detail_hit(r).map(|h| SearchHit { text: mark(&h.text, q), ..h }),
        )?;
    }
    // A phone number is found however it was typed: +47 22 33 matches 004722-33.
    let digits: String = q.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 5 && q.chars().all(|c| c.is_ascii_digit() || " +-()./".contains(c)) {
        out.run(
            conn,
            &format!(
                "SELECT {DETAIL}, d.value FROM data_point d JOIN person p ON p.id = d.person_id
                 WHERE d.kind = 'phone' AND
                       replace(replace(replace(replace(replace(d.value, ' ', ''), '-', ''), '(', ''), ')', ''), '.', '') LIKE ?1
                 LIMIT ?2"
            ),
            params![format!("%{digits}%"), limit],
            detail_hit,
        )?;
    }
    if let Some(m) = &fts {
        out.run(
            conn,
            "SELECT n.id, n.person_id, p.name, p.avatar_sha, snippet(note_fts, 0, char(2), char(3), '…', 14)
             FROM note_fts f JOIN note n ON n.id = f.rowid JOIN person p ON p.id = n.person_id
             WHERE note_fts MATCH ?1 ORDER BY bm25(note_fts) LIMIT ?2",
            params![m, limit],
            |r| other_hit(r, HitKind::Note),
        )?;
        out.run(
            conn,
            "SELECT x.id, pf.person_id, p.name, p.avatar_sha, highlight(file_fts, 0, char(2), char(3)), x.mime, pf.voice
             FROM file_fts f JOIN file x ON x.id = f.rowid JOIN person_file pf ON pf.file_id = x.id
             JOIN person p ON p.id = pf.person_id
             WHERE file_fts MATCH ?1 ORDER BY bm25(file_fts) LIMIT ?2",
            params![m, limit],
            |r| other_hit(r, HitKind::File),
        )?;
    }
    Ok(out.hits)
}

pub fn saved(conn: &Connection) -> Result<Vec<SavedSearch>> {
    let mut stmt = conn.prepare_cached("SELECT id, name, query FROM saved_search ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| Ok(SavedSearch { id: r.get(0)?, name: r.get(1)?, query: r.get(2)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn save(conn: &Connection, name: &str, query: &str) -> Result<Vec<SavedSearch>> {
    let (name, query) = (name.trim(), query.trim());
    if query.is_empty() {
        return Err(Error::invalid("Search for something first."));
    }
    let name = if name.is_empty() { query } else { name };
    conn.execute(
        "INSERT INTO saved_search (name, query) VALUES (?1, ?2) ON CONFLICT(query) DO UPDATE SET name = excluded.name",
        [name, query],
    )?;
    saved(conn)
}

pub fn forget(conn: &Connection, id: i64) -> Result<Vec<SavedSearch>> {
    conn.execute("DELETE FROM saved_search WHERE id = ?1", [id])?;
    saved(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{PersonInput, PointInput};
    use crate::{db, notes, people, points};

    fn setup() -> (Connection, i64, i64) {
        let conn = db::open_in_memory().unwrap();
        let ana = people::create(&conn, &PersonInput { name: "Ana López".into(), aka: Some("Annie".into()), summary: String::new() }).unwrap().id;
        let bo = people::sample(&conn, "Bo Berg");
        let mut account = PointInput { label: Some("Discord".into()), ..PointInput::new(PointKind::Account, "zoe_99") };
        account.extra.insert("password".into(), "hunter2".into());
        points::add(&conn, bo, &[account, PointInput::new(PointKind::Phone, "+47 (22) 33-44 55")]).unwrap();
        notes::create(&conn, bo, "Met Ana at the harbour in Bergen last summer").unwrap();
        (conn, ana, bo)
    }

    fn kinds(conn: &Connection, q: &str) -> Vec<(HitKind, i64)> {
        search(conn, q, 10).unwrap().into_iter().map(|h| (h.kind, h.person_id)).collect()
    }

    #[test]
    fn finds_every_kind_of_thing() {
        let (conn, ana, bo) = setup();
        assert_eq!(kinds(&conn, "lopez ana"), [(HitKind::Person, ana)], "any order, without accents");
        assert_eq!(kinds(&conn, "annie"), [(HitKind::Person, ana)]);
        assert_eq!(kinds(&conn, "ana"), [(HitKind::Person, ana), (HitKind::Note, bo)]);
        assert_eq!(kinds(&conn, "oe_9"), [(HitKind::Detail, bo)], "the middle of a username");
        assert_eq!(kinds(&conn, "22334455"), [(HitKind::Detail, bo)], "phone typed differently");
        assert_eq!(kinds(&conn, "lopze"), [(HitKind::Person, ana)], "small typo");
        assert_eq!(kinds(&conn, "discord")[0], (HitKind::Detail, bo));
        assert!(kinds(&conn, "hunter2").is_empty(), "passwords are never searched");
    }

    #[test]
    fn matches_are_marked_and_odd_input_is_safe() {
        let (conn, ..) = setup();
        let note = search(&conn, "harbour", 5).unwrap().remove(0);
        assert!(note.text.contains("\u{2}harbour\u{3}"));
        assert_eq!(note.tab, "notes");
        assert_eq!(search(&conn, "oe_9", 5).unwrap()[0].text, "z\u{2}oe_9\u{3}9");
        for q in ["", "  ", "\"", "* OR (", "%", "a\"b*", "ß", "İ"] {
            search(&conn, q, 5).unwrap();
        }
    }

    #[test]
    fn saved_searches() {
        let (conn, ..) = setup();
        save(&conn, "", " oslo ").unwrap();
        let list = save(&conn, "Oslo people", "oslo").unwrap();
        assert_eq!((list.len(), list[0].name.as_str()), (1, "Oslo people"));
        assert!(save(&conn, "x", " ").is_err());
        assert!(forget(&conn, list[0].id).unwrap().is_empty());
    }
}
