//! People: create, edit, delete, pin, tags.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::db::{log_activity, now_ms};
use crate::models::{Person, PersonInput, PersonSummary};
use crate::{Error, Result};

const TAG_MAX: usize = 40;
const TAG_SEP: char = '\u{1f}';

/// Trims text and turns blanks into `None`.
pub(crate) fn clean(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(Error::Invalid("Give this person a name.".into()));
    }
    Ok(name)
}

fn split_tags(joined: Option<String>) -> Vec<String> {
    let mut tags: Vec<String> = joined
        .map(|j| j.split(TAG_SEP).map(str::to_string).collect())
        .unwrap_or_default();
    tags.sort_by_key(|t| t.to_lowercase());
    tags
}

const TAGS_SQL: &str = "(SELECT group_concat(t.name, char(31)) FROM person_tag pt JOIN tag t ON t.id = pt.tag_id
                         WHERE pt.person_id = p.id)";

pub fn list(conn: &Connection) -> Result<Vec<PersonSummary>> {
    let sql = format!(
        "SELECT p.id, p.name, p.aka, p.is_empty, p.pinned, p.avatar_sha, p.updated_at, {TAGS_SQL},
                (SELECT count(*) FROM data_point d WHERE d.person_id = p.id),
                (SELECT count(*) FROM person_file f WHERE f.person_id = p.id)
         FROM person p ORDER BY p.name COLLATE NOCASE, p.id"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([], |r| {
        Ok(PersonSummary {
            id: r.get(0)?,
            name: r.get(1)?,
            aka: r.get(2)?,
            is_empty: r.get(3)?,
            pinned: r.get(4)?,
            avatar_sha: r.get(5)?,
            updated_at: r.get(6)?,
            tags: split_tags(r.get(7)?),
            details: r.get(8)?,
            files: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn person_from_row(r: &Row<'_>) -> rusqlite::Result<Person> {
    Ok(Person {
        id: r.get(0)?,
        name: r.get(1)?,
        aka: r.get(2)?,
        summary: r.get(3)?,
        is_empty: r.get(4)?,
        pinned: r.get(5)?,
        avatar_sha: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        tags: split_tags(r.get(9)?),
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Person> {
    let sql = format!(
        "SELECT p.id, p.name, p.aka, p.summary, p.is_empty, p.pinned, p.avatar_sha, p.created_at, p.updated_at,
                {TAGS_SQL}
         FROM person p WHERE p.id = ?1"
    );
    conn.query_row(&sql, [id], person_from_row)
        .optional()?
        .ok_or_else(|| Error::Invalid("This person no longer exists.".into()))
}

fn name_of(conn: &Connection, id: i64) -> Result<String> {
    conn.query_row("SELECT name FROM person WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("This person no longer exists.".into()))
}

pub fn create(conn: &Connection, input: &PersonInput) -> Result<Person> {
    let name = clean_name(&input.name)?;
    let now = now_ms();
    conn.execute(
        "INSERT INTO person (name, aka, summary, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![name, clean(input.aka.clone()), input.summary.trim(), now],
    )?;
    let id = conn.last_insert_rowid();
    log_activity(conn, "created", "person", Some(id), &format!("Added {name}"))?;
    get(conn, id)
}

pub fn update(conn: &Connection, id: i64, input: &PersonInput) -> Result<Person> {
    let name = clean_name(&input.name)?;
    let before = get(conn, id)?;
    let aka = clean(input.aka.clone());
    let summary = input.summary.trim();
    if before.name == name && before.aka == aka && before.summary == summary {
        return Ok(before);
    }
    conn.execute(
        "UPDATE person SET name = ?2, aka = ?3, summary = ?4, updated_at = ?5,
                is_empty = is_empty AND ?4 = ''
         WHERE id = ?1",
        params![id, name, aka, summary, now_ms()],
    )?;
    let summary_text = if before.name != name {
        format!("Renamed {} to {name}", before.name)
    } else {
        format!("Edited {name}")
    };
    log_activity(conn, "edited", "person", Some(id), &summary_text)?;
    get(conn, id)
}

/// Deletes the person and everything that belongs only to them. Files are cleaned up by the caller.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    let name = name_of(conn, id)?;
    conn.execute("DELETE FROM person WHERE id = ?1", [id])?;
    conn.execute("DELETE FROM tag WHERE id NOT IN (SELECT tag_id FROM person_tag)", [])?;
    log_activity(conn, "deleted", "person", Some(id), &format!("Deleted {name}"))?;
    Ok(())
}

pub fn set_pinned(conn: &Connection, id: i64, pinned: bool) -> Result<()> {
    let name = name_of(conn, id)?;
    conn.execute("UPDATE person SET pinned = ?2 WHERE id = ?1", params![id, pinned])?;
    let (action, verb) = if pinned { ("pinned", "Pinned") } else { ("unpinned", "Unpinned") };
    log_activity(conn, action, "person", Some(id), &format!("{verb} {name}"))?;
    Ok(())
}

pub fn set_avatar(conn: &Connection, id: i64, sha: Option<&str>) -> Result<()> {
    name_of(conn, id)?;
    conn.execute(
        "UPDATE person SET avatar_sha = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, sha, now_ms()],
    )?;
    Ok(())
}

/// Marks the person as changed and no longer an Empty profile.
pub(crate) fn touch(conn: &Connection, id: i64) -> Result<()> {
    conn.execute(
        "UPDATE person SET updated_at = ?2, is_empty = 0 WHERE id = ?1",
        params![id, now_ms()],
    )?;
    Ok(())
}

/// Tidies tags: single spaces, at most 40 characters, no duplicates (ignoring case), sorted.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TAG_MAX).collect();
        let t = t.trim().to_string();
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out.sort_by_key(|t| t.to_lowercase());
    out
}

pub fn set_tags(conn: &mut Connection, id: i64, tags: &[String]) -> Result<Vec<String>> {
    let name = name_of(conn, id)?;
    let tags = normalize_tags(tags);
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM person_tag WHERE person_id = ?1", [id])?;
    for t in &tags {
        tx.execute("INSERT INTO tag (name) VALUES (?1) ON CONFLICT(name) DO NOTHING", [t])?;
        tx.execute(
            "INSERT OR IGNORE INTO person_tag (person_id, tag_id) SELECT ?1, id FROM tag WHERE name = ?2",
            params![id, t],
        )?;
    }
    tx.execute("DELETE FROM tag WHERE id NOT IN (SELECT tag_id FROM person_tag)", [])?;
    tx.execute("UPDATE person SET updated_at = ?2 WHERE id = ?1", params![id, now_ms()])?;
    log_activity(&tx, "edited", "person", Some(id), &format!("Changed tags of {name}"))?;
    tx.commit()?;
    Ok(get(conn, id)?.tags)
}

pub fn all_tags(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT name FROM tag ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn input(name: &str) -> PersonInput {
        PersonInput {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn create_trims_and_requires_a_name() {
        let conn = db::open_in_memory().unwrap();
        let p = create(
            &conn,
            &PersonInput {
                name: "  Mara   Lind ".into(),
                aka: Some("  ".into()),
                summary: " hi ".into(),
            },
        )
        .unwrap();
        assert_eq!(p.name, "Mara Lind");
        assert_eq!(p.aka, None);
        assert_eq!(p.summary, "hi");
        assert!(matches!(create(&conn, &input("   ")), Err(Error::Invalid(_))));
    }

    #[test]
    fn update_logs_rename_and_skips_no_ops() {
        let conn = db::open_in_memory().unwrap();
        let p = create(&conn, &input("Ana")).unwrap();
        update(&conn, p.id, &input("Ana")).unwrap();
        let count = |c: &Connection| -> i64 { c.query_row("SELECT count(*) FROM activity", [], |r| r.get(0)).unwrap() };
        assert_eq!(count(&conn), 1, "nothing changed, nothing logged");
        let p2 = update(&conn, p.id, &input("Ana Ruiz")).unwrap();
        assert_eq!(p2.name, "Ana Ruiz");
        let last: String = conn
            .query_row("SELECT summary FROM activity ORDER BY id DESC LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(last, "Renamed Ana to Ana Ruiz");
    }

    #[test]
    fn summary_fills_an_empty_profile() {
        let conn = db::open_in_memory().unwrap();
        let p = create(&conn, &input("X")).unwrap();
        conn.execute("UPDATE person SET is_empty = 1", []).unwrap();
        let p = update(&conn, p.id, &input("X")).unwrap();
        assert!(p.is_empty, "no summary yet");
        let p = update(
            &conn,
            p.id,
            &PersonInput {
                name: "X".into(),
                summary: "Lives in Oslo".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!p.is_empty);
    }

    #[test]
    fn tags_are_normalized_shared_and_cleaned_up() {
        let mut conn = db::open_in_memory().unwrap();
        let a = create(&conn, &input("A")).unwrap();
        let b = create(&conn, &input("B")).unwrap();
        let tags = set_tags(&mut conn, a.id, &["  work ".into(), "Work".into(), "oslo".into(), "".into()]).unwrap();
        assert_eq!(tags, ["oslo", "work"]);
        set_tags(&mut conn, b.id, &["WORK".into()]).unwrap();
        assert_eq!(get(&conn, b.id).unwrap().tags, ["work"], "existing tag reused");
        assert_eq!(all_tags(&conn).unwrap(), ["oslo", "work"]);
        set_tags(&mut conn, a.id, &[]).unwrap();
        assert_eq!(all_tags(&conn).unwrap(), ["work"], "unused tags removed");
        let listed = list(&conn).unwrap();
        assert_eq!(listed.iter().find(|p| p.id == b.id).unwrap().tags, ["work"]);
    }

    #[test]
    fn pin_list_and_delete() {
        let conn = db::open_in_memory().unwrap();
        let b = create(&conn, &input("bo")).unwrap();
        let a = create(&conn, &input("Al")).unwrap();
        set_pinned(&conn, b.id, true).unwrap();
        let names: Vec<_> = list(&conn).unwrap().into_iter().map(|p| (p.name, p.pinned)).collect();
        assert_eq!(names, [("Al".to_string(), false), ("bo".to_string(), true)]);
        delete(&conn, a.id).unwrap();
        assert!(get(&conn, a.id).is_err());
        assert_eq!(list(&conn).unwrap().len(), 1);
        assert!(delete(&conn, a.id).is_err());
    }
}
