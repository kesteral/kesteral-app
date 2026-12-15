//! Connections between people. For now only what notes need: checking and adding a link.

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::{log_activity, now_ms};
use crate::{Error, Result};

/// Where I found it, for connections added from a note.
pub const FROM_NOTE: &str = "Note";

/// Whether the two people are already connected, in either direction.
pub fn exists_between(conn: &Connection, a: i64, b: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM connection
         WHERE (from_person_id = ?1 AND to_person_id = ?2) OR (from_person_id = ?2 AND to_person_id = ?1))",
        params![a, b],
        |r| r.get(0),
    )?)
}

fn name(conn: &Connection, id: i64) -> Result<String> {
    conn.query_row("SELECT name FROM person WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("This person no longer exists.".into()))
}

/// Adds a two-way, Not sure connection found in a note. Returns false if they were already connected.
pub fn add_from_note(conn: &Connection, from: i64, to: i64) -> Result<bool> {
    if from == to {
        return Err(Error::Invalid("A person can't be connected to themselves.".into()));
    }
    let (a, b) = (name(conn, from)?, name(conn, to)?);
    if exists_between(conn, from, to)? {
        return Ok(false);
    }
    let now = now_ms();
    conn.execute(
        "INSERT INTO connection (from_person_id, to_person_id, two_way, source, confidence, created_at, updated_at)
         VALUES (?1, ?2, 1, ?3, 'unverified', ?4, ?4)",
        params![from, to, FROM_NOTE, now],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute("UPDATE person SET updated_at = ?3 WHERE id IN (?1, ?2)", params![from, to, now])?;
    log_activity(conn, "added", "connection", Some(id), &format!("Connected {a} and {b}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PersonInput;
    use crate::{db, people};

    fn person(conn: &Connection, name: &str) -> i64 {
        people::create(conn, &PersonInput { name: name.into(), ..Default::default() }).unwrap().id
    }

    #[test]
    fn adds_once_in_either_direction() {
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (person(&conn, "Ana"), person(&conn, "Bo"));
        assert!(!exists_between(&conn, a, b).unwrap());
        assert!(add_from_note(&conn, a, b).unwrap());
        assert!(exists_between(&conn, b, a).unwrap());
        assert!(!add_from_note(&conn, b, a).unwrap(), "already connected");
        let (source, conf): (String, String) = conn
            .query_row("SELECT source, confidence FROM connection", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((source.as_str(), conf.as_str()), (FROM_NOTE, "unverified"));
        let logged: i64 = conn
            .query_row("SELECT count(*) FROM activity WHERE target_kind = 'connection'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(logged, 1);
    }

    #[test]
    fn refuses_self_and_missing_people() {
        let conn = db::open_in_memory().unwrap();
        let a = person(&conn, "Ana");
        assert!(add_from_note(&conn, a, a).is_err());
        assert!(add_from_note(&conn, a, 999).is_err());
    }
}
