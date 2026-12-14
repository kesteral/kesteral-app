//! Queries behind the Dashboard page.

use rusqlite::Connection;

use crate::models::{ActivityItem, Dashboard, DoubleCheckItem, PersonCard, PointKind, Stats};
use crate::Result;

const RECENT_LIMIT: usize = 12;
const PINNED_LIMIT: usize = 8;
const DOUBLE_CHECK_LIMIT: usize = 8;
/// The Double-check page shows everything up to this many, newest first.
const DOUBLE_CHECK_PAGE_LIMIT: usize = 5_000;

pub fn load(conn: &Connection) -> Result<Dashboard> {
    Ok(Dashboard {
        stats: stats(conn)?,
        recent: recent_activity(conn, RECENT_LIMIT)?,
        pinned: pinned_people(conn, PINNED_LIMIT)?,
        double_check: double_check(conn, DOUBLE_CHECK_LIMIT)?,
    })
}

pub fn stats(conn: &Connection) -> Result<Stats> {
    Ok(conn.query_row(
        "SELECT
            (SELECT count(*) FROM person),
            (SELECT count(*) FROM person WHERE pinned = 1),
            (SELECT count(*) FROM project),
            (SELECT count(*) FROM project WHERE status = 'open'),
            (SELECT count(*) FROM file),
            (SELECT count(*) FROM connection),
            (SELECT count(*) FROM data_point),
            (SELECT count(*) FROM data_point WHERE confidence = 'unverified')",
        [],
        |r| {
            Ok(Stats {
                people: r.get(0)?,
                pinned: r.get(1)?,
                projects: r.get(2)?,
                open_projects: r.get(3)?,
                files: r.get(4)?,
                connections: r.get(5)?,
                data_points: r.get(6)?,
                to_double_check: r.get(7)?,
            })
        },
    )?)
}

pub fn recent_activity(conn: &Connection, limit: usize) -> Result<Vec<ActivityItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, at, action, target_kind, target_id, summary
         FROM activity ORDER BY at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit as i64], |r| {
        Ok(ActivityItem {
            id: r.get(0)?,
            at: r.get(1)?,
            action: r.get(2)?,
            target_kind: r.get(3)?,
            target_id: r.get(4)?,
            summary: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn pinned_people(conn: &Connection, limit: usize) -> Result<Vec<PersonCard>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, name, aka, is_empty, updated_at
         FROM person WHERE pinned = 1 ORDER BY name COLLATE NOCASE LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit as i64], |r| {
        Ok(PersonCard {
            id: r.get(0)?,
            name: r.get(1)?,
            aka: r.get(2)?,
            is_empty: r.get(3)?,
            updated_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every detail rated Not sure, for the Double-check page.
pub fn double_check_all(conn: &Connection) -> Result<Vec<DoubleCheckItem>> {
    double_check(conn, DOUBLE_CHECK_PAGE_LIMIT)
}

pub fn double_check(conn: &Connection, limit: usize) -> Result<Vec<DoubleCheckItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT d.id, d.person_id, p.name, d.kind, d.label, d.value, d.source, d.found_on
         FROM data_point d JOIN person p ON p.id = d.person_id
         WHERE d.confidence = 'unverified'
         ORDER BY d.updated_at DESC, d.id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit as i64], |r| {
        let kind: String = r.get(3)?;
        Ok(DoubleCheckItem {
            id: r.get(0)?,
            person_id: r.get(1)?,
            person_name: r.get(2)?,
            kind: PointKind::from_db(&kind).unwrap_or(PointKind::Custom),
            label: r.get(4)?,
            value: r.get(5)?,
            source: r.get(6)?,
            found_on: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed(conn: &Connection) {
        conn.execute_batch(
            "INSERT INTO person (id, name, pinned, created_at, updated_at) VALUES
                (1, 'Bea', 1, 1, 1), (2, 'adam', 1, 1, 1), (3, 'Cy', 0, 1, 1);
             INSERT INTO data_point (person_id, kind, value, confidence, source, created_at, updated_at) VALUES
                (1, 'email', 'bea@example.com', 'unverified', 'forum post', 1, 10),
                (1, 'phone', '+1 555', 'confirmed', NULL, 1, 20),
                (2, 'username', 'adam_x', 'unverified', NULL, 1, 30);
             INSERT INTO connection (from_person_id, to_person_id, created_at, updated_at) VALUES (1, 2, 1, 1);
             INSERT INTO project (name, status, created_at, updated_at) VALUES ('P1', 'open', 1, 1), ('P2', 'closed', 1, 1);",
        )
        .unwrap();
    }

    #[test]
    fn empty_database_gives_empty_dashboard() {
        let conn = db::open_in_memory().unwrap();
        assert_eq!(load(&conn).unwrap(), Dashboard::default());
    }

    #[test]
    fn counts_and_lists() {
        let conn = db::open_in_memory().unwrap();
        seed(&conn);
        let d = load(&conn).unwrap();
        assert_eq!(
            d.stats,
            Stats {
                people: 3,
                pinned: 2,
                projects: 2,
                open_projects: 1,
                files: 0,
                connections: 1,
                data_points: 3,
                to_double_check: 2
            }
        );
        let pinned: Vec<_> = d.pinned.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(pinned, ["adam", "Bea"], "pinned sorted by name, case-insensitive");
        let checks: Vec<_> = d.double_check.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(
            checks,
            ["adam_x", "bea@example.com"],
            "newest first, only Not sure"
        );
        assert_eq!(d.double_check[1].person_name, "Bea");
        assert_eq!(d.double_check[1].kind, PointKind::Email);
    }

    #[test]
    fn double_check_all_lists_every_not_sure_detail() {
        let conn = db::open_in_memory().unwrap();
        conn.execute("INSERT INTO person (id, name, created_at, updated_at) VALUES (1, 'Bea', 1, 1)", []).unwrap();
        for i in 0..(DOUBLE_CHECK_LIMIT as i64 + 4) {
            conn.execute(
                "INSERT INTO data_point (person_id, kind, value, confidence, created_at, updated_at)
                 VALUES (1, 'email', ?1, 'unverified', 1, ?2)",
                rusqlite::params![format!("u{i}@example.com"), i],
            )
            .unwrap();
        }
        let all = double_check_all(&conn).unwrap();
        assert_eq!(all.len(), DOUBLE_CHECK_LIMIT + 4);
        assert_eq!(all[0].value, format!("u{}@example.com", DOUBLE_CHECK_LIMIT + 3));
    }

    #[test]
    fn recent_activity_is_newest_first_and_limited() {
        let conn = db::open_in_memory().unwrap();
        for i in 0..20 {
            conn.execute(
                "INSERT INTO activity (at, action, target_kind, summary) VALUES (?1, 'created', 'person', ?2)",
                rusqlite::params![i, format!("item {i}")],
            )
            .unwrap();
        }
        let recent = recent_activity(&conn, 5).unwrap();
        assert_eq!(recent.len(), 5);
        assert_eq!(recent[0].summary, "item 19");
        db::log_activity(&conn, "created", "person", Some(1), "newest").unwrap();
        assert_eq!(recent_activity(&conn, 1).unwrap()[0].summary, "newest");
    }
}
