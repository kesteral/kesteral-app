//! Markdown notes on a profile.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::activity::{log, Entry};
use crate::db::{atomic, now_ms};
use crate::markdown;
use crate::models::Note;
use crate::people::{name_of, touch};
use crate::{trash, Error, Result};

/// Edits to the same note within this window share one change log entry.
const SAME_EDIT_MS: i64 = 10 * 60 * 1000;

fn from_row(r: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note { id: r.get(0)?, person_id: r.get(1)?, body: r.get(2)?, created_at: r.get(3)?, updated_at: r.get(4)? })
}

pub fn list(conn: &Connection, person_id: i64) -> Result<Vec<Note>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, person_id, body, created_at, updated_at FROM note WHERE person_id = ?1 ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([person_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<Note> {
    conn.prepare_cached("SELECT id, person_id, body, created_at, updated_at FROM note WHERE id = ?1")?
        .query_row([id], from_row)
        .optional()?
        .ok_or_else(|| Error::gone("note"))
}

pub fn create(conn: &Connection, person_id: i64, body: &str) -> Result<Note> {
    let name = name_of(conn, person_id)?;
    atomic(conn, |c| {
        c.execute(
            "INSERT INTO note (person_id, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![person_id, body, now_ms()],
        )?;
        let id = c.last_insert_rowid();
        touch(c, person_id)?;
        log(c, Entry::new("added", "note", id, person_id, format!("Added a note to {name}")))?;
        get(c, id)
    })
}

pub fn update(conn: &Connection, id: i64, body: &str) -> Result<Note> {
    let before = get(conn, id)?;
    if before.body == body {
        return Ok(before);
    }
    let now = now_ms();
    atomic(conn, |c| {
        c.execute("UPDATE note SET body = ?2, updated_at = ?3 WHERE id = ?1", params![id, body, now])?;
        if let Some(person) = before.person_id {
            touch(c, person)?;
            let logged: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM activity
                 WHERE target_kind = 'note' AND target_id = ?1 AND action = 'edited' AND at > ?2)",
                params![id, now - SAME_EDIT_MS],
                |r| r.get(0),
            )?;
            if !logged {
                log(c, Entry::new("edited", "note", id, person, format!("Edited a note on {}", name_of(c, person)?)))?;
            }
        }
        get(c, id)
    })
}

/// Moves a note to Recently deleted. Returns the id to restore it with, or `None` if it was blank.
pub fn delete(conn: &Connection, id: i64) -> Result<Option<i64>> {
    let note = get(conn, id)?;
    atomic(conn, |c| {
        let mut trashed = None;
        if let Some(person) = note.person_id {
            let name = name_of(c, person)?;
            if !note.body.trim().is_empty() {
                let title = format!("Note \"{}\" from {name}", markdown::first_line(&note.body));
                trashed = Some(trash::keep(c, "note", person, &title, &note, &[])?);
            }
            log(c, Entry::new("removed", "note", id, person, format!("Removed a note from {name}")))?;
        }
        c.execute("DELETE FROM note WHERE id = ?1", [id])?;
        Ok(trashed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{activity, db, people};

    #[test]
    fn a_burst_of_edits_is_one_log_entry() {
        let conn = db::open_in_memory().unwrap();
        let p = people::sample(&conn, "Ana");
        let n = create(&conn, p, "").unwrap();
        for body in ["# Hello", "# Hello there", "# Hello there"] {
            update(&conn, n.id, body).unwrap();
        }
        assert_eq!(activity::for_person(&conn, p).unwrap().len(), 3, "person, note, one edit");
        assert_eq!(list(&conn, p).unwrap()[0].body, "# Hello there");
        assert!(delete(&conn, n.id).unwrap().is_some());
        let blank = create(&conn, p, " ").unwrap();
        assert_eq!(delete(&conn, blank.id).unwrap(), None, "nothing worth keeping");
        assert!(list(&conn, p).unwrap().is_empty());
    }
}
