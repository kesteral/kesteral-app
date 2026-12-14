//! Details on a profile: emails, phones, accounts, custom fields... each with where it was found and a rating.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::db::{log_activity, now_ms};
use crate::fields;
use crate::models::{Confidence, DataPoint, PointInput, PointKind};
use crate::people::{clean, touch};
use crate::{Error, Result};

const COLUMNS: &str =
    "id, person_id, kind, label, value, source, found_on, confidence, created_at, updated_at, extra";

fn from_row(r: &Row<'_>) -> rusqlite::Result<DataPoint> {
    let kind: String = r.get(2)?;
    let conf: String = r.get(7)?;
    Ok(DataPoint {
        id: r.get(0)?,
        person_id: r.get(1)?,
        kind: PointKind::from_db(&kind).unwrap_or(PointKind::Custom),
        label: r.get(3)?,
        value: r.get(4)?,
        source: r.get(5)?,
        found_on: r.get(6)?,
        confidence: Confidence::from_db(&conf).unwrap_or_default(),
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        extra: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
    })
}

struct Clean {
    label: Option<String>,
    value: String,
    extra: String,
    source: Option<String>,
    found_on: Option<String>,
}

fn clean_input(input: &PointInput) -> Result<Clean> {
    let (value, extra) = fields::normalize(input.kind, &input.value, &input.extra).map_err(Error::Invalid)?;
    Ok(Clean {
        label: clean(input.label.clone()),
        value,
        extra: serde_json::to_string(&extra)?,
        source: clean(input.source.clone()),
        found_on: clean(input.found_on.clone()),
    })
}

fn describe(kind: PointKind, label: Option<&str>) -> String {
    label.map(str::to_string).unwrap_or_else(|| kind.label().to_lowercase())
}

fn person_name(conn: &Connection, id: i64) -> Result<String> {
    conn.query_row("SELECT name FROM person WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("This person no longer exists.".into()))
}

pub fn list(conn: &Connection, person_id: i64) -> Result<Vec<DataPoint>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM data_point WHERE person_id = ?1 ORDER BY created_at, id"
    ))?;
    let rows = stmt.query_map([person_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<DataPoint> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM data_point WHERE id = ?1"), [id], from_row)
        .optional()?
        .ok_or_else(|| Error::Invalid("This detail no longer exists.".into()))
}

pub fn add(conn: &Connection, person_id: i64, input: &PointInput) -> Result<DataPoint> {
    let c = clean_input(input)?;
    let name = person_name(conn, person_id)?;
    let now = now_ms();
    conn.execute(
        "INSERT INTO data_point (person_id, kind, label, value, source, found_on, confidence, created_at, updated_at, extra)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9)",
        params![
            person_id,
            input.kind.as_db(),
            c.label,
            c.value,
            c.source,
            c.found_on,
            input.confidence.as_db(),
            now,
            c.extra
        ],
    )?;
    let id = conn.last_insert_rowid();
    touch(conn, person_id)?;
    log_activity(
        conn,
        "added",
        "data_point",
        Some(id),
        &format!("Added {} to {name}", describe(input.kind, c.label.as_deref())),
    )?;
    get(conn, id)
}

pub fn update(conn: &Connection, id: i64, input: &PointInput) -> Result<DataPoint> {
    let c = clean_input(input)?;
    let before = get(conn, id)?;
    conn.execute(
        "UPDATE data_point SET kind = ?2, label = ?3, value = ?4, source = ?5, found_on = ?6, confidence = ?7,
                updated_at = ?8, extra = ?9
         WHERE id = ?1",
        params![
            id,
            input.kind.as_db(),
            c.label,
            c.value,
            c.source,
            c.found_on,
            input.confidence.as_db(),
            now_ms(),
            c.extra
        ],
    )?;
    touch(conn, before.person_id)?;
    let name = person_name(conn, before.person_id)?;
    log_activity(
        conn,
        "edited",
        "data_point",
        Some(id),
        &format!("Edited {} of {name}", describe(input.kind, c.label.as_deref())),
    )?;
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    let before = get(conn, id)?;
    let name = person_name(conn, before.person_id)?;
    conn.execute("DELETE FROM data_point WHERE id = ?1", [id])?;
    log_activity(
        conn,
        "removed",
        "data_point",
        Some(id),
        &format!("Removed {} from {name}", describe(before.kind, before.label.as_deref())),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PersonInput;
    use crate::{dashboard, db, people};

    fn point(kind: PointKind, value: &str) -> PointInput {
        PointInput {
            kind,
            label: None,
            value: value.into(),
            extra: Default::default(),
            source: Some("  ".into()),
            found_on: Some("2026-01-02".into()),
            confidence: Confidence::Unverified,
        }
    }

    #[test]
    fn add_update_delete_roundtrip() {
        let conn = db::open_in_memory().unwrap();
        let p = people::create(&conn, &PersonInput { name: "Ana".into(), ..Default::default() }).unwrap();
        conn.execute("UPDATE person SET is_empty = 1", []).unwrap();

        let d = add(&conn, p.id, &point(PointKind::Email, " ana@example.com ")).unwrap();
        assert_eq!(d.value, "ana@example.com");
        assert_eq!(d.source, None, "blank source dropped");
        assert_eq!(d.found_on.as_deref(), Some("2026-01-02"));
        assert!(!people::get(&conn, p.id).unwrap().is_empty, "adding a detail fills the profile");
        assert_eq!(dashboard::stats(&conn).unwrap().to_double_check, 1);

        let mut edit = point(PointKind::Email, "ana@example.org");
        edit.confidence = Confidence::Confirmed;
        let d2 = update(&conn, d.id, &edit).unwrap();
        assert_eq!(d2.confidence, Confidence::Confirmed);
        assert_eq!(dashboard::stats(&conn).unwrap().to_double_check, 0);

        assert!(add(&conn, p.id, &point(PointKind::Phone, "  ")).is_err());
        delete(&conn, d.id).unwrap();
        assert!(list(&conn, p.id).unwrap().is_empty());
    }

    #[test]
    fn structured_details_keep_their_parts_and_are_searchable() {
        let conn = db::open_in_memory().unwrap();
        let p = people::create(&conn, &PersonInput { name: "Ana".into(), ..Default::default() }).unwrap();
        let mut input = point(PointKind::Account, "@ana_r");
        input.label = Some("Discord".into());
        input.extra.insert("user_id".into(), "123456789012345678".into());
        input.extra.insert("password".into(), "hunter2".into());
        let d = add(&conn, p.id, &input).unwrap();
        assert_eq!(d.value, "ana_r");
        assert_eq!(d.extra.get("user_id").map(String::as_str), Some("123456789012345678"));
        let hits: i64 = conn
            .query_row("SELECT count(*) FROM data_point_fts WHERE data_point_fts MATCH '123456789012345678'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(hits, 1, "account IDs are in the search index");

        let mut loc = point(PointKind::Location, "");
        loc.extra.insert("city".into(), "Oslo".into());
        loc.extra.insert("country".into(), "Norway".into());
        assert_eq!(add(&conn, p.id, &loc).unwrap().value, "Oslo, Norway");
        assert!(add(&conn, p.id, &point(PointKind::Location, "")).is_err());
    }

    #[test]
    fn rejects_unknown_person() {
        let conn = db::open_in_memory().unwrap();
        assert!(add(&conn, 42, &point(PointKind::Email, "x")).is_err());
    }
}
