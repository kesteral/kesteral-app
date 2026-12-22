//! Pages that look across everyone: Dashboard, map, and a whole profile in one go.

use rusqlite::Connection;

use crate::models::{Birthday, Dashboard, MapPin, PersonRef, PinSource, PointKind, Profile, Stats};
use crate::{activity, connections, fields, files, notes, people, points, Result};

pub fn load(conn: &Connection) -> Result<Dashboard> {
    Ok(Dashboard {
        stats: stats(conn)?,
        recent: people::recent(conn, 6)?,
        pinned: people::pinned(conn)?,
        activity: activity::list(conn, 0, 10)?,
        double_check: points::not_sure(conn, 6)?,
        birthdays: birthdays(conn)?,
    })
}

pub fn stats(conn: &Connection) -> Result<Stats> {
    Ok(conn.query_row(
        "SELECT (SELECT count(*) FROM person), (SELECT count(*) FROM person WHERE pinned = 1),
                (SELECT count(*) FROM person WHERE is_empty = 1),
                (SELECT count(DISTINCT file_id) FROM person_file),
                (SELECT coalesce(sum(size), 0) FROM file WHERE id IN (SELECT file_id FROM person_file)),
                (SELECT count(*) FROM connection), (SELECT count(*) FROM data_point),
                (SELECT count(*) FROM data_point WHERE confidence = 'unverified')",
        [],
        |r| {
            Ok(Stats {
                people: r.get(0)?,
                pinned: r.get(1)?,
                empty: r.get(2)?,
                files: r.get(3)?,
                file_bytes: r.get(4)?,
                connections: r.get(5)?,
                details: r.get(6)?,
                to_double_check: r.get(7)?,
            })
        },
    )?)
}

/// Every full birthday. The window works out which come up next, since it knows today's local date.
fn birthdays(conn: &Connection) -> Result<Vec<Birthday>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.name, p.avatar_sha, max(d.value) FROM data_point d JOIN person p ON p.id = d.person_id
         WHERE d.kind = 'birthday' AND d.value LIKE '____-__-__' GROUP BY p.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Birthday { person: PersonRef { id: r.get(0)?, name: r.get(1)? }, avatar_sha: r.get(2)?, date: r.get(3)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn profile(conn: &Connection, id: i64) -> Result<Profile> {
    Ok(Profile {
        person: people::get(conn, id)?,
        points: points::list(conn, id)?,
        notes: notes::list(conn, id)?,
        files: files::list_for_person(conn, id)?,
        connections: connections::list(conn, id)?,
    })
}

/// Every place with coordinates: locations, past locations, and photos that saved where they were taken.
pub fn map_pins(conn: &Connection) -> Result<Vec<MapPin>> {
    let mut out = Vec::new();
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.name, p.avatar_sha, d.value, json_extract(iif(json_valid(d.extra), d.extra, '{}'), '$.coords'), d.kind
         FROM data_point d JOIN person p ON p.id = d.person_id
         WHERE d.kind IN ('location', 'past_location') AND json_extract(iif(json_valid(d.extra), d.extra, '{}'), '$.coords') IS NOT NULL
         UNION ALL
         SELECT p.id, p.name, p.avatar_sha, f.original_name, json_extract(e.value, '$[1]'), 'photo'
         FROM file f JOIN json_each(f.exif) e JOIN person_file pf ON pf.file_id = f.id JOIN person p ON p.id = pf.person_id
         WHERE json_extract(e.value, '$[0]') = 'Location'",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let Some((lat, lon)) = fields::parse_coords(&r.get::<_, String>(4)?) else { continue };
        let kind: String = r.get(5)?;
        out.push(MapPin {
            person: PersonRef { id: r.get(0)?, name: r.get(1)? },
            avatar_sha: r.get(2)?,
            label: r.get(3)?,
            lat,
            lon,
            source: match PointKind::from_db(&kind) {
                Some(PointKind::Location) => PinSource::Location,
                Some(_) => PinSource::PastLocation,
                None => PinSource::Photo,
            },
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::models::PointInput;

    #[test]
    fn an_empty_database_gives_an_empty_dashboard() {
        assert_eq!(load(&db::open_in_memory().unwrap()).unwrap(), Dashboard::default());
    }

    #[test]
    fn counts_birthdays_and_pins() {
        let conn = db::open_in_memory().unwrap();
        let (a, _) = (people::sample(&conn, "Ana"), people::create_empty(&conn, "Bo").unwrap());
        people::set_pinned(&conn, &[a], true).unwrap();
        let mut place = PointInput::new(PointKind::Location, "");
        place.extra.insert("coords".into(), "59.9139, 10.7522".into());
        points::add(&conn, a, &[PointInput::new(PointKind::Birthday, "1994-03-02"), place]).unwrap();
        conn.execute(
            r#"INSERT INTO file (id, sha256, size, mime, original_name, exif, created_at)
               VALUES (1, 'x', 50, 'image/jpeg', 'a.jpg', '[["Camera","X"],["Location","1.5, 2.5"]]', 1)"#,
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO person_file (person_id, file_id, added_at) VALUES (?1, 1, 1)", [a]).unwrap();

        let d = load(&conn).unwrap();
        assert_eq!((d.stats.people, d.stats.pinned, d.stats.empty, d.stats.details, d.stats.file_bytes), (2, 1, 1, 2, 50));
        assert_eq!((d.birthdays[0].date.as_str(), d.pinned.len(), d.double_check.len()), ("1994-03-02", 1, 2));
        let pins = map_pins(&conn).unwrap();
        assert_eq!(pins.iter().map(|p| p.source).collect::<Vec<_>>(), [PinSource::Location, PinSource::Photo]);
        assert_eq!((pins[1].lat, pins[1].lon), (1.5, 2.5));
        assert_eq!(profile(&conn, a).unwrap().points.len(), 2);
    }
}
