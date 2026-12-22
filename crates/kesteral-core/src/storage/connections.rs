//! Connections between people.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::activity::{log, Entry};
use crate::db::{atomic, now_ms};
use crate::models::{Confidence, ConnectionInput, GraphData, GraphLink, GraphPerson, Link};
use crate::people::{self, clean, name_of};
use crate::{trash, Error, Result};

/// Where I found it, for connections added from a note.
pub const FROM_NOTE: &str = "Note";

/// A connection as stored, for restoring and moving.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub from: i64,
    pub to: i64,
    pub relation: String,
    pub strength: i64,
    pub two_way: bool,
    pub note: String,
    pub source: Option<String>,
    pub found_on: Option<String>,
    pub confidence: Confidence,
    pub created_at: i64,
}

const ROW: &str = "from_person_id, to_person_id, relation, strength, two_way, note, source, found_on, confidence, created_at";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        from: r.get(0)?,
        to: r.get(1)?,
        relation: r.get(2)?,
        strength: r.get(3)?,
        two_way: r.get(4)?,
        note: r.get(5)?,
        source: r.get(6)?,
        found_on: r.get(7)?,
        confidence: Confidence::from_db(&r.get::<_, String>(8)?).unwrap_or_default(),
        created_at: r.get(9)?,
    })
}

fn get_row(conn: &Connection, id: i64) -> Result<Row> {
    conn.query_row(&format!("SELECT {ROW} FROM connection WHERE id = ?1"), [id], row)
        .optional()?
        .ok_or_else(|| Error::gone("connection"))
}

pub(crate) fn rows(conn: &Connection, person: i64) -> Result<Vec<Row>> {
    let mut stmt =
        conn.prepare_cached(&format!("SELECT {ROW} FROM connection WHERE from_person_id = ?1 OR to_person_id = ?1"))?;
    let rows = stmt.query_map([person], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Adds the row if both people exist. Returns its id, or `None` when one of them is gone.
pub(crate) fn insert_row(conn: &Connection, c: &Row) -> Result<Option<i64>> {
    let added = conn.execute(
        "INSERT INTO connection (from_person_id, to_person_id, relation, strength, two_way, note, source, found_on,
                                 confidence, created_at, updated_at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11
         WHERE EXISTS (SELECT 1 FROM person WHERE id = ?1) AND EXISTS (SELECT 1 FROM person WHERE id = ?2)",
        params![
            c.from, c.to, c.relation, c.strength, c.two_way, c.note, c.source, c.found_on, c.confidence.as_db(),
            c.created_at, now_ms()
        ],
    )?;
    Ok((added == 1).then(|| conn.last_insert_rowid()))
}

/// Everyone connected to a person, strongest first.
pub fn list(conn: &Connection, person: i64) -> Result<Vec<Link>> {
    let mut stmt = conn.prepare_cached(
        "SELECT c.id, p.id, p.name, p.avatar_sha, p.is_empty, c.from_person_id = ?1, c.relation, c.strength, c.two_way,
                c.note, c.source, c.found_on, c.confidence
         FROM connection c
         JOIN person p ON p.id = CASE WHEN c.from_person_id = ?1 THEN c.to_person_id ELSE c.from_person_id END
         WHERE c.from_person_id = ?1 OR c.to_person_id = ?1
         ORDER BY c.strength DESC, p.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([person], |r| {
        Ok(Link {
            id: r.get(0)?,
            other_id: r.get(1)?,
            other_name: r.get(2)?,
            other_avatar: r.get(3)?,
            other_is_empty: r.get(4)?,
            outgoing: r.get(5)?,
            relation: r.get(6)?,
            strength: r.get(7)?,
            two_way: r.get(8)?,
            note: r.get(9)?,
            source: r.get(10)?,
            found_on: r.get(11)?,
            confidence: Confidence::from_db(&r.get::<_, String>(12)?).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Whether the two people are already connected, in either direction.
pub fn exists_between(conn: &Connection, a: i64, b: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM connection
         WHERE (from_person_id = ?1 AND to_person_id = ?2) OR (from_person_id = ?2 AND to_person_id = ?1))",
        [a, b],
        |r| r.get(0),
    )?)
}

fn repeats(conn: &Connection, a: i64, b: i64, relation: &str, except: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM connection WHERE id <> ?4 AND relation = ?3 COLLATE NOCASE
           AND ((from_person_id = ?1 AND to_person_id = ?2) OR (from_person_id = ?2 AND to_person_id = ?1)))",
        params![a, b, relation, except],
        |r| r.get(0),
    )?)
}

fn build(person: i64, other: i64, input: &ConnectionInput, created_at: i64) -> Result<Row> {
    if person == other {
        return Err(Error::invalid("A person can't be connected to themselves."));
    }
    let (from, to) = if input.outgoing || input.two_way { (person, other) } else { (other, person) };
    Ok(Row {
        from,
        to,
        relation: input.relation.split_whitespace().collect::<Vec<_>>().join(" "),
        strength: input.strength.clamp(1, 5),
        two_way: input.two_way,
        note: input.note.trim().into(),
        source: clean(input.source.as_deref()),
        found_on: clean(input.found_on.as_deref()),
        confidence: input.confidence,
        created_at,
    })
}

fn mark_changed(conn: &Connection, people: [i64; 2]) -> Result<()> {
    conn.execute("UPDATE person SET updated_at = ?3 WHERE id IN (?1, ?2)", params![people[0], people[1], now_ms()])?;
    Ok(())
}

/// Connects someone to `person`. A name that isn't in Kesteral yet becomes an Empty profile.
pub fn add(conn: &Connection, person: i64, input: &ConnectionInput) -> Result<Vec<Link>> {
    let name = name_of(conn, person)?;
    atomic(conn, |c| {
        let other = match input.other_id {
            Some(id) => id,
            None if input.other_name.trim().is_empty() => return Err(Error::invalid("Pick a person or type a name.")),
            None => people::create_empty(c, &input.other_name)?,
        };
        let other_name = name_of(c, other)?;
        let row = build(person, other, input, now_ms())?;
        if repeats(c, person, other, &row.relation, 0)? {
            return Err(Error::Invalid(format!("{name} and {other_name} are already connected like this.")));
        }
        let id = insert_row(c, &row)?.ok_or_else(|| Error::gone("person"))?;
        mark_changed(c, [person, other])?;
        let entry = Entry::new("added", "connection", id, person, format!("Connected {name} and {other_name}"));
        log(c, Entry { other: Some(other), ..entry })?;
        list(c, person)
    })
}

/// Edits a connection as seen from `person`. The two people stay the same.
pub fn update(conn: &Connection, person: i64, id: i64, input: &ConnectionInput) -> Result<Vec<Link>> {
    let before = get_row(conn, id)?;
    let other = if before.from == person { before.to } else { before.from };
    let row = build(person, other, input, before.created_at)?;
    let (name, other_name) = (name_of(conn, person)?, name_of(conn, other)?);
    if repeats(conn, person, other, &row.relation, id)? {
        return Err(Error::Invalid(format!("{name} and {other_name} are already connected like this.")));
    }
    atomic(conn, |c| {
        c.execute(
            "UPDATE connection SET from_person_id = ?2, to_person_id = ?3, relation = ?4, strength = ?5, two_way = ?6,
                    note = ?7, source = ?8, found_on = ?9, confidence = ?10, updated_at = ?11 WHERE id = ?1",
            params![
                id, row.from, row.to, row.relation, row.strength, row.two_way, row.note, row.source, row.found_on,
                row.confidence.as_db(), now_ms()
            ],
        )?;
        mark_changed(c, [person, other])?;
        let entry =
            Entry::new("edited", "connection", id, person, format!("Edited how {name} and {other_name} are connected"));
        log(c, Entry { other: Some(other), ..entry })?;
        list(c, person)
    })
}

/// Moves a connection to Recently deleted. Returns the id to restore it with.
pub fn delete(conn: &Connection, id: i64) -> Result<i64> {
    let row = get_row(conn, id)?;
    let (a, b) = (name_of(conn, row.from)?, name_of(conn, row.to)?);
    atomic(conn, |c| {
        let trashed = trash::keep(c, "connection", row.from, &format!("Connection between {a} and {b}"), &row, &[])?;
        c.execute("DELETE FROM connection WHERE id = ?1", [id])?;
        mark_changed(c, [row.from, row.to])?;
        let entry = Entry::new("removed", "connection", id, row.from, format!("Disconnected {a} and {b}"));
        log(c, Entry { other: Some(row.to), ..entry })?;
        Ok(trashed)
    })
}

/// Adds a two-way, Not sure connection found in a note. False if they were already connected.
pub fn add_from_note(conn: &Connection, from: i64, to: i64) -> Result<bool> {
    if exists_between(conn, from, to)? {
        return Ok(false);
    }
    add(conn, from, &ConnectionInput { other_id: Some(to), source: Some(FROM_NOTE.into()), ..Default::default() })?;
    Ok(true)
}

/// Relations used so far, most used first, to suggest while typing.
pub fn relations(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT relation FROM connection WHERE relation <> '' GROUP BY relation COLLATE NOCASE ORDER BY count(*) DESC, relation LIMIT 50",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Everyone and every connection, for the graph.
pub fn graph(conn: &Connection) -> Result<GraphData> {
    let people = people::list(conn)?
        .into_iter()
        .map(|p| GraphPerson { id: p.id, name: p.name, avatar_sha: p.avatar_sha, is_empty: p.is_empty, tags: p.tags })
        .collect();
    let mut stmt = conn.prepare_cached(
        "SELECT id, from_person_id, to_person_id, relation, strength, two_way, confidence FROM connection",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(GraphLink {
            id: r.get(0)?,
            from: r.get(1)?,
            to: r.get(2)?,
            relation: r.get(3)?,
            strength: r.get(4)?,
            two_way: r.get(5)?,
            confidence: Confidence::from_db(&r.get::<_, String>(6)?).unwrap_or_default(),
        })
    })?;
    Ok(GraphData { people, links: rows.collect::<rusqlite::Result<_>>()? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{activity, db};

    fn to(id: i64, relation: &str) -> ConnectionInput {
        ConnectionInput { other_id: Some(id), relation: relation.into(), ..Default::default() }
    }

    #[test]
    fn both_sides_see_the_connection() {
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (people::sample(&conn, "Ana"), people::sample(&conn, "Bo"));
        let one_way = ConnectionInput { two_way: false, outgoing: false, strength: 9, ..to(b, " works  for ") };
        let l = add(&conn, a, &one_way).unwrap().remove(0);
        assert_eq!((l.other_name.as_str(), l.outgoing, l.strength, l.relation.as_str()), ("Bo", false, 5, "works for"));
        assert!(list(&conn, b).unwrap()[0].outgoing);
        assert_eq!(activity::for_person(&conn, b).unwrap()[0].summary, "Connected Ana and Bo");

        assert!(add(&conn, b, &to(a, "Works for")).is_err(), "same relation twice");
        assert_eq!(add(&conn, b, &to(a, "Cousin")).unwrap().len(), 2, "but another relation is fine");
        let edited = update(&conn, b, l.id, &to(a, "Boss")).unwrap();
        assert!(edited.iter().any(|x| x.relation == "Boss" && x.other_id == a));
        assert_eq!(relations(&conn).unwrap(), ["Boss", "Cousin"]);
    }

    #[test]
    fn unknown_names_become_empty_profiles() {
        let conn = db::open_in_memory().unwrap();
        let a = people::sample(&conn, "Ana");
        let l = add(&conn, a, &ConnectionInput { other_name: "Zed".into(), ..Default::default() }).unwrap();
        assert!(l[0].other_is_empty);
        assert!(add(&conn, a, &ConnectionInput::default()).is_err());
        assert!(add(&conn, a, &to(a, "")).is_err(), "not to themselves");
        let g = graph(&conn).unwrap();
        assert_eq!((g.people.len(), g.links.len()), (2, 1));
    }

    #[test]
    fn from_notes_once_and_deletes_restore() {
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (people::sample(&conn, "Ana"), people::sample(&conn, "Bo"));
        assert!(add_from_note(&conn, a, b).unwrap());
        assert!(!add_from_note(&conn, b, a).unwrap());
        let l = list(&conn, a).unwrap().remove(0);
        assert_eq!((l.source.as_deref(), l.confidence), (Some(FROM_NOTE), Confidence::Unverified));
        let t = delete(&conn, l.id).unwrap();
        assert!(!exists_between(&conn, a, b).unwrap());
        trash::restore(&conn, t).unwrap();
        assert!(exists_between(&conn, a, b).unwrap());
    }
}
