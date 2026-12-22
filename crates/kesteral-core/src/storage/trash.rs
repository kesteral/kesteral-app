//! Recently deleted: everything removed waits here for 30 days and can be put back.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::activity::{log, Entry};
use crate::connections::{self, Row as ConnectionRow};
use crate::db::{atomic, now_ms};
use crate::models::{Confidence, DataPoint, Note, Person, TrashItem};
use crate::people::{link_tags, name_of, touch};
use crate::{notes, people, points, Error, Result};

const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// How a file was attached to someone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FileLink {
    pub file_id: i64,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
    pub voice: bool,
    pub added_at: i64,
}

#[derive(Serialize, Deserialize)]
struct Bundle {
    person: Person,
    points: Vec<DataPoint>,
    notes: Vec<Note>,
    files: Vec<FileLink>,
    connections: Vec<ConnectionRow>,
}

/// Stores something about to be deleted. `files` are kept from being cleaned up meanwhile.
pub(crate) fn keep(conn: &Connection, kind: &str, person_id: i64, title: &str, payload: &impl Serialize, files: &[i64]) -> Result<i64> {
    let title: String = title.chars().take(160).collect();
    conn.execute(
        "INSERT INTO trash (at, kind, person_id, title, payload) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now_ms(), kind, person_id, title, serde_json::to_string(payload)?],
    )?;
    let id = conn.last_insert_rowid();
    for f in files {
        conn.execute("INSERT OR IGNORE INTO trash_file (trash_id, file_id) VALUES (?1, ?2)", [id, *f])?;
    }
    Ok(id)
}

pub(crate) fn file_links(conn: &Connection, person_id: i64) -> Result<Vec<FileLink>> {
    let mut stmt = conn.prepare_cached(
        "SELECT file_id, source, found_on, confidence, voice, added_at FROM person_file WHERE person_id = ?1",
    )?;
    let rows = stmt.query_map([person_id], |r| {
        Ok(FileLink {
            file_id: r.get(0)?,
            source: r.get(1)?,
            found_on: r.get(2)?,
            confidence: Confidence::from_db(&r.get::<_, String>(3)?).unwrap_or_default(),
            voice: r.get(4)?,
            added_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn attach_link(conn: &Connection, person_id: i64, l: &FileLink) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO person_file (person_id, file_id, source, found_on, confidence, voice, added_at)
         SELECT ?1, id, ?3, ?4, ?5, ?6, ?7 FROM file WHERE id = ?2",
        params![person_id, l.file_id, l.source, l.found_on, l.confidence.as_db(), l.voice, l.added_at],
    )?;
    Ok(())
}

/// Stores a whole profile. The caller deletes it.
pub(crate) fn keep_person(conn: &Connection, id: i64) -> Result<i64> {
    let bundle = Bundle {
        person: people::get(conn, id)?,
        points: points::list(conn, id)?,
        notes: notes::list(conn, id)?,
        files: file_links(conn, id)?,
        connections: connections::rows(conn, id)?,
    };
    let files: Vec<i64> = bundle.files.iter().map(|f| f.file_id).collect();
    keep(conn, "person", id, &bundle.person.name, &bundle, &files)
}

pub fn list(conn: &Connection) -> Result<Vec<TrashItem>> {
    let mut stmt = conn.prepare_cached("SELECT id, at, kind, title FROM trash ORDER BY id DESC LIMIT 2000")?;
    let rows =
        stmt.query_map([], |r| Ok(TrashItem { id: r.get(0)?, at: r.get(1)?, kind: r.get(2)?, title: r.get(3)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn insert_point(conn: &Connection, person: i64, d: &DataPoint) -> Result<()> {
    conn.execute(
        "INSERT INTO data_point (person_id, kind, label, value, extra, source, found_on, confidence, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            person, d.kind.as_db(), d.label, d.value, serde_json::to_string(&d.extra)?, d.source, d.found_on,
            d.confidence.as_db(), d.created_at, d.updated_at
        ],
    )?;
    Ok(())
}

fn insert_note(conn: &Connection, person: i64, n: &Note) -> Result<()> {
    conn.execute(
        "INSERT INTO note (person_id, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![person, n.body, n.created_at, n.updated_at],
    )?;
    Ok(())
}

fn restore_person(conn: &Connection, b: Bundle) -> Result<()> {
    let p = &b.person;
    conn.execute(
        "INSERT INTO person (id, name, aka, summary, is_empty, pinned, avatar_sha, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![p.id, p.name, p.aka, p.summary, p.is_empty, p.pinned, p.avatar_sha, p.created_at, p.updated_at],
    )?;
    link_tags(conn, p.id, &p.tags)?;
    b.points.iter().try_for_each(|d| insert_point(conn, p.id, d))?;
    b.notes.iter().try_for_each(|n| insert_note(conn, p.id, n))?;
    b.files.iter().try_for_each(|f| attach_link(conn, p.id, f))?;
    // Connections to people who are also gone can't come back.
    b.connections.iter().try_for_each(|c| connections::insert_row(conn, c).map(|_| ()))
}

fn parse<T: DeserializeOwned>(json: &str) -> Result<T> {
    Ok(serde_json::from_str(json)?)
}

/// Puts something back. Returns whose profile it's on.
pub fn restore(conn: &Connection, id: i64) -> Result<i64> {
    let (kind, person, title, payload): (String, i64, String, String) = conn
        .query_row("SELECT kind, person_id, title, payload FROM trash WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional()?
        .ok_or_else(|| Error::invalid("This isn't in Recently deleted any more."))?;
    if kind != "person" && name_of(conn, person).is_err() {
        return Err(Error::invalid("The person this belonged to was deleted. Restore them first."));
    }
    atomic(conn, |c| {
        match kind.as_str() {
            "person" => restore_person(c, parse(&payload)?)?,
            "data_point" => insert_point(c, person, &parse(&payload)?)?,
            "note" => insert_note(c, person, &parse(&payload)?)?,
            "file" => attach_link(c, person, &parse(&payload)?)?,
            "connection" => {
                if connections::insert_row(c, &parse(&payload)?)?.is_none() {
                    return Err(Error::invalid("The other person was deleted. Restore them first."));
                }
            }
            _ => return Err(Error::invalid("This can't be restored.")),
        }
        c.execute("DELETE FROM trash WHERE id = ?1", [id])?;
        if kind != "person" {
            touch(c, person)?;
        }
        log(c, Entry::new("restored", &kind, id, person, format!("Restored {title}")))?;
        Ok(person)
    })
}

/// Deletes for good: one item, or everything. Files are cleaned up by the caller.
pub fn empty(conn: &Connection, only: Option<i64>) -> Result<()> {
    conn.execute("DELETE FROM trash WHERE ?1 IS NULL OR id = ?1", [only])?;
    Ok(())
}

/// Lets go of things deleted more than 30 days ago.
pub fn expire(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM trash WHERE at < ?1", [now_ms() - KEEP_MS])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::models::{ConnectionInput, PointInput, PointKind};

    #[test]
    fn a_deleted_person_comes_back_whole() {
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (people::sample(&conn, "Ana"), people::sample(&conn, "Bo"));
        people::set_tags(&conn, a, &["oslo".into()]).unwrap();
        points::add(&conn, a, &[PointInput::new(PointKind::Email, "a@b.c")]).unwrap();
        notes::create(&conn, a, "hello").unwrap();
        connections::add(&conn, a, &ConnectionInput { other_id: Some(b), relation: "Friend".into(), ..Default::default() })
            .unwrap();
        conn.execute("INSERT INTO file (id, sha256, size, mime, original_name, created_at) VALUES (4, 'x', 1, 'text/plain', 'n', 1)", []).unwrap();
        conn.execute("INSERT INTO person_file (person_id, file_id, added_at, voice) VALUES (?1, 4, 9, 1)", [a]).unwrap();
        let before = (people::get(&conn, a).unwrap(), file_links(&conn, a).unwrap());

        let t = people::delete(&conn, &[a]).unwrap()[0];
        assert!(connections::list(&conn, b).unwrap().is_empty());
        assert_eq!(list(&conn).unwrap()[0].title, "Ana");
        assert_eq!(restore(&conn, t).unwrap(), a);
        assert_eq!((people::get(&conn, a).unwrap(), file_links(&conn, a).unwrap()), before);
        assert_eq!(points::list(&conn, a).unwrap()[0].value, "a@b.c");
        assert_eq!(notes::list(&conn, a).unwrap()[0].body, "hello");
        assert_eq!(connections::list(&conn, b).unwrap()[0].other_name, "Ana");
        assert!(list(&conn).unwrap().is_empty());
        assert!(restore(&conn, t).is_err(), "only once");
    }

    #[test]
    fn small_things_need_their_person() {
        let conn = db::open_in_memory().unwrap();
        let a = people::sample(&conn, "Ana");
        let d = points::add(&conn, a, &[PointInput::new(PointKind::Phone, "+1 555 0100")]).unwrap().remove(0);
        let t = points::delete(&conn, d.id).unwrap();
        let person = people::delete(&conn, &[a]).unwrap()[0];
        assert!(restore(&conn, t).is_err());
        restore(&conn, person).unwrap();
        restore(&conn, t).unwrap();
        assert_eq!(points::list(&conn, a).unwrap()[0].value, "+1 555 0100");
    }

    #[test]
    fn old_items_expire() {
        let conn = db::open_in_memory().unwrap();
        for at in [1, now_ms()] {
            conn.execute("INSERT INTO trash (at, kind, person_id, title, payload) VALUES (?1, 'note', 1, 't', '{}')", [at]).unwrap();
        }
        assert_eq!(expire(&conn).unwrap(), 1);
        empty(&conn, None).unwrap();
        assert!(list(&conn).unwrap().is_empty());
    }
}
