//! Markdown notes on a profile.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::db::{log_activity, now_ms};
use crate::models::Note;
use crate::people::touch;
use crate::{Error, Result};

/// Edits to the same note within this window share one change log entry.
const EDIT_COALESCE_MS: i64 = 10 * 60 * 1000;

fn from_row(r: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        person_id: r.get(1)?,
        body: r.get(2)?,
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
    })
}

pub fn list_for_person(conn: &Connection, person_id: i64) -> Result<Vec<Note>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, person_id, body, created_at, updated_at FROM note
         WHERE person_id = ?1 ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([person_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<Note> {
    conn.query_row(
        "SELECT id, person_id, body, created_at, updated_at FROM note WHERE id = ?1",
        [id],
        from_row,
    )
    .optional()?
    .ok_or_else(|| Error::Invalid("This note no longer exists.".into()))
}

fn owner_name(conn: &Connection, person_id: Option<i64>) -> Result<String> {
    let Some(id) = person_id else { return Ok(String::new()) };
    conn.query_row("SELECT name FROM person WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("This person no longer exists.".into()))
}

pub fn create_for_person(conn: &Connection, person_id: i64, body: &str) -> Result<Note> {
    let name = owner_name(conn, Some(person_id))?;
    let now = now_ms();
    conn.execute(
        "INSERT INTO note (person_id, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![person_id, body, now],
    )?;
    let id = conn.last_insert_rowid();
    touch(conn, person_id)?;
    log_activity(conn, "added", "note", Some(id), &format!("Added a note to {name}"))?;
    get(conn, id)
}

pub fn update(conn: &Connection, id: i64, body: &str) -> Result<Note> {
    let before = get(conn, id)?;
    if before.body == body {
        return Ok(before);
    }
    let now = now_ms();
    conn.execute("UPDATE note SET body = ?2, updated_at = ?3 WHERE id = ?1", params![id, body, now])?;
    if let Some(pid) = before.person_id {
        touch(conn, pid)?;
    }
    let recently_logged: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM activity WHERE target_kind = 'note' AND target_id = ?1 AND action = 'edited' AND at > ?2)",
        params![id, now - EDIT_COALESCE_MS],
        |r| r.get(0),
    )?;
    if !recently_logged {
        let name = owner_name(conn, before.person_id)?;
        log_activity(conn, "edited", "note", Some(id), &format!("Edited a note on {name}"))?;
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    let before = get(conn, id)?;
    let name = owner_name(conn, before.person_id)?;
    conn.execute("DELETE FROM note WHERE id = ?1", [id])?;
    log_activity(conn, "removed", "note", Some(id), &format!("Removed a note from {name}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PersonInput;
    use crate::{db, people};

    #[test]
    fn notes_roundtrip_and_edits_are_coalesced() {
        let conn = db::open_in_memory().unwrap();
        let p = people::create(&conn, &PersonInput { name: "Ana".into(), ..Default::default() }).unwrap();
        let n = create_for_person(&conn, p.id, "").unwrap();
        update(&conn, n.id, "# Hello").unwrap();
        update(&conn, n.id, "# Hello there").unwrap();
        update(&conn, n.id, "# Hello there").unwrap();
        let edits: i64 = conn
            .query_row("SELECT count(*) FROM activity WHERE target_kind = 'note'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(edits, 2, "one for adding, one for the burst of edits");
        assert_eq!(list_for_person(&conn, p.id).unwrap()[0].body, "# Hello there");
        delete(&conn, n.id).unwrap();
        assert!(list_for_person(&conn, p.id).unwrap().is_empty());
    }

    #[test]
    fn notes_go_with_the_person() {
        let conn = db::open_in_memory().unwrap();
        let p = people::create(&conn, &PersonInput { name: "Ana".into(), ..Default::default() }).unwrap();
        create_for_person(&conn, p.id, "x").unwrap();
        people::delete(&conn, p.id).unwrap();
        let left: i64 = conn.query_row("SELECT count(*) FROM note", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }
}
