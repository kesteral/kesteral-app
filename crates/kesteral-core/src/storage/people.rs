//! People: create, edit, delete, pin, tags.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::activity::{log, Entry};
use crate::db::{atomic, now_ms};
use crate::models::{Person, PersonInput, PersonSummary};
use crate::{trash, Error, Result};

const TAG_MAX: usize = 40;
const TAG_SEP: char = '\u{1f}';

/// Trims text and turns blanks into `None`.
pub(crate) fn clean(s: Option<&str>) -> Option<String> {
    s.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_name(name: &str) -> Result<String> {
    let name = one_line(name);
    if name.is_empty() {
        return Err(Error::invalid("Give this person a name."));
    }
    Ok(name)
}

fn split_tags(joined: Option<String>) -> Vec<String> {
    let mut tags: Vec<String> = joined.map(|j| j.split(TAG_SEP).map(str::to_string).collect()).unwrap_or_default();
    tags.sort_by_key(|t| t.to_lowercase());
    tags
}

const TAGS: &str = "(SELECT group_concat(t.name, char(31)) FROM person_tag pt JOIN tag t ON t.id = pt.tag_id WHERE pt.person_id = p.id)";

fn summaries(conn: &Connection, rest: &str, params: impl rusqlite::Params) -> Result<Vec<PersonSummary>> {
    let sql = format!(
        "SELECT p.id, p.name, p.aka, p.is_empty, p.pinned, p.avatar_sha, p.updated_at, {TAGS},
                (SELECT count(*) FROM data_point d WHERE d.person_id = p.id),
                (SELECT count(*) FROM person_file f WHERE f.person_id = p.id),
                (SELECT count(*) FROM connection c WHERE c.from_person_id = p.id)
              + (SELECT count(*) FROM connection c WHERE c.to_person_id = p.id)
         FROM person p {rest}"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params, |r| {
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
            connections: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn list(conn: &Connection) -> Result<Vec<PersonSummary>> {
    summaries(conn, "ORDER BY p.name COLLATE NOCASE, p.id", [])
}

pub fn recent(conn: &Connection, limit: i64) -> Result<Vec<PersonSummary>> {
    summaries(conn, "ORDER BY p.updated_at DESC, p.id DESC LIMIT ?1", [limit])
}

pub fn pinned(conn: &Connection) -> Result<Vec<PersonSummary>> {
    summaries(conn, "WHERE p.pinned = 1 ORDER BY p.name COLLATE NOCASE", [])
}

pub fn summary(conn: &Connection, id: i64) -> Result<PersonSummary> {
    summaries(conn, "WHERE p.id = ?1", [id])?.pop().ok_or_else(|| Error::gone("person"))
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Person> {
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
    conn.prepare_cached(&format!(
        "SELECT p.id, p.name, p.aka, p.summary, p.is_empty, p.pinned, p.avatar_sha, p.created_at, p.updated_at, {TAGS}
         FROM person p WHERE p.id = ?1"
    ))?
    .query_row([id], from_row)
    .optional()?
    .ok_or_else(|| Error::gone("person"))
}

pub(crate) fn name_of(conn: &Connection, id: i64) -> Result<String> {
    conn.prepare_cached("SELECT name FROM person WHERE id = ?1")?
        .query_row([id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::gone("person"))
}

/// Adds the row. Numbers are never reused, so history, note links and restores can't land on someone else.
fn insert(conn: &Connection, input: &PersonInput, is_empty: bool) -> Result<i64> {
    let name = clean_name(&input.name)?;
    let now = now_ms();
    conn.prepare_cached(
        "INSERT INTO person (id, name, aka, summary, is_empty, created_at, updated_at)
         VALUES (1 + max(coalesce((SELECT max(id) FROM person), 0),
                         coalesce((SELECT max(person_id) FROM activity), 0),
                         coalesce((SELECT max(person_id) FROM trash), 0)), ?1, ?2, ?3, ?4, ?5, ?5)",
    )?
    .execute(params![name, clean(input.aka.as_deref()), input.summary.trim(), is_empty, now])?;
    let id = conn.last_insert_rowid();
    let summary = if is_empty { format!("Added {name} as an Empty profile") } else { format!("Added {name}") };
    log(conn, Entry::new("created", "person", id, id, summary))?;
    Ok(id)
}

pub fn create(conn: &Connection, input: &PersonInput) -> Result<Person> {
    atomic(conn, |c| get(c, insert(c, input, false)?))
}

/// Someone only known by name so far.
pub fn create_empty(conn: &Connection, name: &str) -> Result<i64> {
    atomic(conn, |c| insert(c, &PersonInput { name: name.into(), ..Default::default() }, true))
}

pub fn update(conn: &Connection, id: i64, input: &PersonInput) -> Result<Person> {
    let name = clean_name(&input.name)?;
    let before = get(conn, id)?;
    let aka = clean(input.aka.as_deref());
    let summary = input.summary.trim();
    if before.name == name && before.aka == aka && before.summary == summary {
        return Ok(before);
    }
    atomic(conn, |c| {
        c.execute(
            "UPDATE person SET name = ?2, aka = ?3, summary = ?4, updated_at = ?5, is_empty = is_empty AND ?4 = ''
             WHERE id = ?1",
            params![id, name, aka, summary, now_ms()],
        )?;
        let text =
            if before.name != name { format!("Renamed {} to {name}", before.name) } else { format!("Edited {name}") };
        log(c, Entry::new("edited", "person", id, id, text))?;
        get(c, id)
    })
}

/// Moves people to Recently deleted. Returns the ids to restore them with.
pub fn delete(conn: &Connection, ids: &[i64]) -> Result<Vec<i64>> {
    atomic(conn, |c| {
        ids.iter()
            .map(|&id| {
                let name = name_of(c, id)?;
                let trashed = trash::keep_person(c, id)?;
                c.execute("DELETE FROM person WHERE id = ?1", [id])?;
                drop_unused_tags(c)?;
                log(c, Entry::new("deleted", "person", id, id, format!("Deleted {name}")))?;
                Ok(trashed)
            })
            .collect()
    })
}

pub fn set_pinned(conn: &Connection, ids: &[i64], pinned: bool) -> Result<()> {
    atomic(conn, |c| {
        for &id in ids {
            let name = name_of(c, id)?;
            if c.execute("UPDATE person SET pinned = ?2 WHERE id = ?1 AND pinned <> ?2", params![id, pinned])? == 1 {
                let (action, verb) = if pinned { ("pinned", "Pinned") } else { ("unpinned", "Unpinned") };
                log(c, Entry::new(action, "person", id, id, format!("{verb} {name}")))?;
            }
        }
        Ok(())
    })
}

pub fn set_avatar(conn: &Connection, id: i64, sha: Option<&str>) -> Result<()> {
    name_of(conn, id)?;
    conn.execute("UPDATE person SET avatar_sha = ?2, updated_at = ?3 WHERE id = ?1", params![id, sha, now_ms()])?;
    Ok(())
}

/// Marks the person as changed and no longer an Empty profile.
pub(crate) fn touch(conn: &Connection, id: i64) -> Result<()> {
    conn.prepare_cached("UPDATE person SET updated_at = ?2, is_empty = 0 WHERE id = ?1")?
        .execute(params![id, now_ms()])?;
    Ok(())
}

/// Tidies tags: single spaces, at most 40 characters, no duplicates (ignoring case), sorted.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = one_line(t).chars().take(TAG_MAX).collect::<String>().trim().to_string();
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out.sort_by_key(|t| t.to_lowercase());
    out
}

pub(crate) fn link_tags(conn: &Connection, id: i64, tags: &[String]) -> Result<()> {
    for t in normalize_tags(tags) {
        conn.execute("INSERT INTO tag (name) VALUES (?1) ON CONFLICT(name) DO NOTHING", [&t])?;
        conn.execute(
            "INSERT OR IGNORE INTO person_tag (person_id, tag_id) SELECT ?1, id FROM tag WHERE name = ?2",
            params![id, t],
        )?;
    }
    Ok(())
}

pub(crate) fn drop_unused_tags(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM tag WHERE id NOT IN (SELECT tag_id FROM person_tag)", [])?;
    Ok(())
}

pub fn set_tags(conn: &Connection, id: i64, tags: &[String]) -> Result<Vec<String>> {
    let name = name_of(conn, id)?;
    atomic(conn, |c| {
        c.execute("DELETE FROM person_tag WHERE person_id = ?1", [id])?;
        link_tags(c, id, tags)?;
        drop_unused_tags(c)?;
        c.execute("UPDATE person SET updated_at = ?2 WHERE id = ?1", params![id, now_ms()])?;
        log(c, Entry::new("edited", "person", id, id, format!("Changed tags of {name}")))?;
        Ok(get(c, id)?.tags)
    })
}

/// Adds one tag to many people at once.
pub fn add_tag(conn: &Connection, ids: &[i64], tag: &str) -> Result<()> {
    let tags = normalize_tags(&[tag.to_string()]);
    let Some(tag) = tags.first() else { return Err(Error::invalid("Type a tag first.")) };
    atomic(conn, |c| {
        for &id in ids {
            let name = name_of(c, id)?;
            link_tags(c, id, &tags)?;
            log(c, Entry::new("edited", "person", id, id, format!("Tagged {name} with {tag}")))?;
        }
        Ok(())
    })
}

pub fn all_tags(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT name FROM tag ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
pub(crate) fn sample(conn: &Connection, name: &str) -> i64 {
    create(conn, &PersonInput { name: name.into(), ..Default::default() }).unwrap().id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{activity, db};

    fn input(name: &str, summary: &str) -> PersonInput {
        PersonInput { name: name.into(), aka: Some("  ".into()), summary: summary.into() }
    }

    #[test]
    fn create_trims_and_requires_a_name() {
        let conn = db::open_in_memory().unwrap();
        let p = create(&conn, &input("  Mara   Lind ", " hi ")).unwrap();
        assert_eq!((p.name.as_str(), p.aka, p.summary.as_str()), ("Mara Lind", None, "hi"));
        assert!(matches!(create(&conn, &input("   ", "")), Err(Error::Invalid(_))));
    }

    #[test]
    fn update_logs_renames_and_skips_no_ops() {
        let conn = db::open_in_memory().unwrap();
        let id = sample(&conn, "Ana");
        update(&conn, id, &input("Ana", "")).unwrap();
        assert_eq!(activity::list(&conn, 0, 10).unwrap().len(), 1, "nothing changed, nothing logged");
        update(&conn, id, &input("Ana Ruiz", "")).unwrap();
        assert_eq!(activity::list(&conn, 0, 1).unwrap()[0].summary, "Renamed Ana to Ana Ruiz");
    }

    #[test]
    fn a_summary_fills_an_empty_profile() {
        let conn = db::open_in_memory().unwrap();
        let id = create_empty(&conn, "X").unwrap();
        assert!(update(&conn, id, &input("Xe", "")).unwrap().is_empty);
        assert!(!update(&conn, id, &input("Xe", "Lives in Oslo")).unwrap().is_empty);
    }

    #[test]
    fn tags_are_tidied_shared_and_cleaned_up() {
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (sample(&conn, "A"), sample(&conn, "B"));
        let tags = set_tags(&conn, a, &["  work ".into(), "Work".into(), "oslo".into(), "".into()]).unwrap();
        assert_eq!(tags, ["oslo", "work"]);
        add_tag(&conn, &[a, b], "WORK").unwrap();
        assert_eq!(get(&conn, b).unwrap().tags, ["work"], "existing tag reused");
        set_tags(&conn, a, &[]).unwrap();
        assert_eq!(all_tags(&conn).unwrap(), ["work"], "unused tags removed");
        assert!(add_tag(&conn, &[a], "  ").is_err());
    }

    #[test]
    fn pin_list_and_delete() {
        let conn = db::open_in_memory().unwrap();
        let (b, a) = (sample(&conn, "bo"), sample(&conn, "Al"));
        set_pinned(&conn, &[b], true).unwrap();
        let names: Vec<_> = list(&conn).unwrap().into_iter().map(|p| (p.name, p.pinned)).collect();
        assert_eq!(names, [("Al".to_string(), false), ("bo".to_string(), true)]);
        assert_eq!(pinned(&conn).unwrap().len(), 1);
        delete(&conn, &[a]).unwrap();
        assert!(get(&conn, a).is_err());
        assert!(delete(&conn, &[b, a]).is_err());
        assert!(get(&conn, b).is_ok(), "a failed batch deletes nobody");
        assert!(sample(&conn, "New") > a, "numbers aren't reused");
    }
}
