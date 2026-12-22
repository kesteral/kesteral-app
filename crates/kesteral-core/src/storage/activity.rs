//! The change log: what happened, when, and on whose profile.

use rusqlite::{params, Connection, Row};

use crate::db::now_ms;
use crate::models::ActivityItem;
use crate::Result;

/// One thing that happened. `person` is the profile it belongs to.
pub struct Entry<'a> {
    pub action: &'a str,
    pub kind: &'a str,
    pub target: i64,
    pub person: i64,
    pub other: Option<i64>,
    pub summary: String,
}

impl<'a> Entry<'a> {
    pub fn new(action: &'a str, kind: &'a str, target: i64, person: i64, summary: String) -> Self {
        Self { action, kind, target, person, other: None, summary }
    }
}

pub fn log(conn: &Connection, e: Entry<'_>) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO activity (at, action, target_kind, target_id, person_id, other_id, summary)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![now_ms(), e.action, e.kind, e.target, e.person, e.other, e.summary])?;
    Ok(())
}

const COLUMNS: &str = "a.id, a.at, a.action, a.target_kind, (SELECT p.id FROM person p WHERE p.id = a.person_id), a.summary";

fn from_row(r: &Row<'_>) -> rusqlite::Result<ActivityItem> {
    Ok(ActivityItem {
        id: r.get(0)?,
        at: r.get(1)?,
        action: r.get(2)?,
        target_kind: r.get(3)?,
        person_id: r.get(4)?,
        summary: r.get(5)?,
    })
}

/// Newest first. `before` is the id of the last item already shown, 0 to start.
pub fn list(conn: &Connection, before: i64, limit: i64) -> Result<Vec<ActivityItem>> {
    let before = if before == 0 { i64::MAX } else { before };
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM activity a WHERE a.id < ?1 ORDER BY a.id DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map([before, limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Everything that happened on one profile, newest first.
pub fn for_person(conn: &Connection, person_id: i64) -> Result<Vec<ActivityItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM activity a WHERE a.person_id = ?1 OR a.other_id = ?1 ORDER BY a.id DESC LIMIT 1000"
    ))?;
    let rows = stmt.query_map([person_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn pages_and_people() {
        let conn = db::open_in_memory().unwrap();
        for i in 1..=5 {
            log(&conn, Entry { other: (i == 5).then_some(9), ..Entry::new("added", "note", i, i % 2, format!("n{i}")) }).unwrap();
        }
        let first = list(&conn, 0, 2).unwrap();
        assert_eq!(first.iter().map(|a| a.summary.as_str()).collect::<Vec<_>>(), ["n5", "n4"]);
        assert_eq!(first[0].person_id, None, "that person doesn't exist");
        assert_eq!(list(&conn, first[1].id, 10).unwrap().len(), 3);
        assert_eq!(for_person(&conn, 1).unwrap().len(), 3);
        assert_eq!(for_person(&conn, 9).unwrap().len(), 1, "connections show on both profiles");
    }
}
