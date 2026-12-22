//! Details on a profile, each with where it was found and a rating.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::activity::{log, Entry};
use crate::db::{atomic, now_ms};
use crate::fields;
use crate::models::{Confidence, DataPoint, OwnedPoint, PointInput, PointKind};
use crate::people::{clean, name_of, touch};
use crate::{trash, Error, Result};

const COLUMNS: &str = "d.id, d.person_id, d.kind, d.label, d.value, d.source, d.found_on, d.confidence, d.created_at, d.updated_at, d.extra";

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

pub fn list(conn: &Connection, person_id: i64) -> Result<Vec<DataPoint>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM data_point d WHERE d.person_id = ?1 ORDER BY d.created_at, d.id"
    ))?;
    let rows = stmt.query_map([person_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<DataPoint> {
    conn.prepare_cached(&format!("SELECT {COLUMNS} FROM data_point d WHERE d.id = ?1"))?
        .query_row([id], from_row)
        .optional()?
        .ok_or_else(|| Error::gone("detail"))
}

/// Details of every person that match a condition, with whose they are.
pub(crate) fn owned(conn: &Connection, rest: &str, params: impl rusqlite::Params) -> Result<Vec<OwnedPoint>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS}, p.name FROM data_point d JOIN person p ON p.id = d.person_id {rest}"
    ))?;
    let rows = stmt.query_map(params, |r| Ok(OwnedPoint { point: from_row(r)?, person_name: r.get(11)? }))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every detail rated Not sure, newest first.
pub fn not_sure(conn: &Connection, limit: i64) -> Result<Vec<OwnedPoint>> {
    owned(conn, "WHERE d.confidence = 'unverified' ORDER BY d.updated_at DESC, d.id DESC LIMIT ?1", [limit])
}

/// Checks and saves one detail without logging it. `id` is `None` for a new one.
pub(crate) fn write(conn: &Connection, person_id: i64, id: Option<i64>, input: &PointInput) -> Result<i64> {
    let (value, extra) = fields::normalize(input.kind, &input.value, &input.extra).map_err(Error::Invalid)?;
    let now = now_ms();
    conn.prepare_cached(
        "INSERT INTO data_point (id, person_id, kind, label, value, source, found_on, confidence, created_at, updated_at, extra)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10)
         ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, label = excluded.label, value = excluded.value,
             source = excluded.source, found_on = excluded.found_on, confidence = excluded.confidence,
             updated_at = excluded.updated_at, extra = excluded.extra",
    )?
    .execute(params![
        id,
        person_id,
        input.kind.as_db(),
        clean(input.label.as_deref()),
        value,
        clean(input.source.as_deref()),
        clean(input.found_on.as_deref()),
        input.confidence.as_db(),
        now,
        serde_json::to_string(&extra)?
    ])?;
    Ok(id.unwrap_or_else(|| conn.last_insert_rowid()))
}

fn called(d: &DataPoint) -> String {
    d.label.clone().unwrap_or_else(|| d.kind.label().to_lowercase())
}

/// Adds one or more details at once.
pub fn add(conn: &Connection, person_id: i64, inputs: &[PointInput]) -> Result<Vec<DataPoint>> {
    let name = name_of(conn, person_id)?;
    atomic(conn, |c| {
        let mut out = Vec::with_capacity(inputs.len());
        for input in inputs {
            let d = get(c, write(c, person_id, None, input)?)?;
            log(c, Entry::new("added", "data_point", d.id, person_id, format!("Added {} to {name}", called(&d))))?;
            out.push(d);
        }
        touch(c, person_id)?;
        Ok(out)
    })
}

pub fn update(conn: &Connection, id: i64, input: &PointInput) -> Result<DataPoint> {
    let before = get(conn, id)?;
    let name = name_of(conn, before.person_id)?;
    atomic(conn, |c| {
        write(c, before.person_id, Some(id), input)?;
        touch(c, before.person_id)?;
        let d = get(c, id)?;
        log(c, Entry::new("edited", "data_point", id, d.person_id, format!("Edited {} of {name}", called(&d))))?;
        Ok(d)
    })
}

/// Changes only the rating, for quick review.
pub fn rate(conn: &Connection, id: i64, confidence: Confidence) -> Result<DataPoint> {
    let before = get(conn, id)?;
    let name = name_of(conn, before.person_id)?;
    atomic(conn, |c| {
        c.execute(
            "UPDATE data_point SET confidence = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, confidence.as_db(), now_ms()],
        )?;
        touch(c, before.person_id)?;
        let text = format!("Rated {} of {name} {}", called(&before), confidence.label());
        log(c, Entry::new("edited", "data_point", id, before.person_id, text))?;
        get(c, id)
    })
}

/// Moves a detail to Recently deleted. Returns the id to restore it with.
pub fn delete(conn: &Connection, id: i64) -> Result<i64> {
    let d = get(conn, id)?;
    let name = name_of(conn, d.person_id)?;
    atomic(conn, |c| {
        let title = format!("{} {} from {name}", d.title(), d.value);
        let trashed = trash::keep(c, "data_point", d.person_id, &title, &d, &[])?;
        c.execute("DELETE FROM data_point WHERE id = ?1", [id])?;
        log(c, Entry::new("removed", "data_point", id, d.person_id, format!("Removed {} from {name}", called(&d))))?;
        Ok(trashed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db, people};

    #[test]
    fn add_update_rate_delete() {
        let conn = db::open_in_memory().unwrap();
        let p = people::create_empty(&conn, "Ana").unwrap();
        let input = PointInput {
            source: Some("  ".into()),
            found_on: Some("2026-01-02".into()),
            ..PointInput::new(PointKind::Email, " ana@example.com ")
        };
        let d = add(&conn, p, &[input]).unwrap().remove(0);
        assert_eq!((d.value.as_str(), d.source.as_deref(), d.found_on.as_deref()), ("ana@example.com", None, Some("2026-01-02")));
        assert!(!people::get(&conn, p).unwrap().is_empty, "adding a detail fills the profile");
        assert_eq!(not_sure(&conn, 10).unwrap()[0].person_name, "Ana");

        let d = rate(&conn, d.id, Confidence::Confirmed).unwrap();
        assert_eq!((d.confidence, d.value.as_str()), (Confidence::Confirmed, "ana@example.com"));
        assert!(not_sure(&conn, 10).unwrap().is_empty());
        let edited = update(&conn, d.id, &PointInput::new(PointKind::Email, "ana@example.org")).unwrap();
        assert_eq!((edited.id, edited.created_at), (d.id, d.created_at));
        delete(&conn, d.id).unwrap();
        assert!(list(&conn, p).unwrap().is_empty());
    }

    #[test]
    fn a_bad_detail_saves_none_of_the_batch() {
        let conn = db::open_in_memory().unwrap();
        let p = people::sample(&conn, "Ana");
        let batch = [PointInput::new(PointKind::Email, "a@b.c"), PointInput::new(PointKind::Phone, "  ")];
        assert!(add(&conn, p, &batch).is_err());
        assert!(list(&conn, p).unwrap().is_empty());
        assert!(add(&conn, 42, &batch[..1]).is_err(), "unknown person");
    }

    #[test]
    fn structured_details_keep_their_parts() {
        let conn = db::open_in_memory().unwrap();
        let p = people::sample(&conn, "Ana");
        let mut loc = PointInput::new(PointKind::Location, "");
        loc.extra.insert("city".into(), "Oslo".into());
        loc.extra.insert("country".into(), "Norway".into());
        let d = add(&conn, p, &[loc]).unwrap().remove(0);
        assert_eq!(d.value, "Oslo, Norway");
        assert_eq!(d.extra.get("city").map(String::as_str), Some("Oslo"));
    }
}
