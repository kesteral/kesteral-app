//! SQLite connection setup and schema migrations (tracked with `PRAGMA user_version`).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::{Error, Result};

/// How many before-update copies of the database to keep.
const UPDATE_BACKUPS_KEPT: usize = 5;
const UPDATE_BACKUP_PREFIX: &str = "before-update-";

/// Ordered list of migrations. Append only: never edit one that has shipped.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_people_files.sql"),
    include_str!("../migrations/0003_detail_fields.sql"),
    include_str!("../migrations/0004_voice_messages.sql"),
];

/// Opens the database file. Before a newer version changes the database's
/// layout, it saves a full copy in `backup_dir`, so an update can't lose data.
/// It refuses to open data saved by a newer version rather than risk damaging it.
pub fn open(path: &Path, backup_dir: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    configure(&conn)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    let current = schema_version(&conn)?;
    if current > latest_version() {
        return Err(Error::Invalid(
            "This data was saved by a newer version of Kesteral. Install the newest version to open it.".into(),
        ));
    }
    if current > 0 && current < latest_version() {
        backup_before_update(&conn, backup_dir, current)?;
    }
    migrate(&mut conn)?;
    Ok(conn)
}

/// Copies the whole database (including anything still in the WAL) to the backups folder.
fn backup_before_update(conn: &Connection, dir: &Path, version: usize) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{UPDATE_BACKUP_PREFIX}v{version}-{}.db", now_ms()));
    conn.execute("VACUUM INTO ?1", [path.to_string_lossy()])?;
    prune_update_backups(dir)?;
    Ok(path)
}

/// Keeps the newest few before-update copies. Other backups are never touched.
fn prune_update_backups(dir: &Path) -> Result<()> {
    let mut copies: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(UPDATE_BACKUP_PREFIX) && n.ends_with(".db"))
        })
        .collect();
    copies.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let extra = copies.len().saturating_sub(UPDATE_BACKUPS_KEPT);
    for old in &copies[..extra] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

pub fn open_in_memory() -> Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA busy_timeout = 5000;
         PRAGMA cache_size = -16000;",
    )?;
    Ok(())
}

/// Folds the write-ahead log back into the database file. Called when the app closes.
pub fn checkpoint(conn: &Connection) -> Result<()> {
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    Ok(())
}

pub fn schema_version(conn: &Connection) -> Result<usize> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(v as usize)
}

/// Applies every migration newer than the database, each in its own transaction.
pub fn migrate(conn: &mut Connection) -> Result<()> {
    let current = schema_version(conn)?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

pub fn latest_version() -> usize {
    MIGRATIONS.len()
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Appends an entry to the change log.
pub fn log_activity(
    conn: &Connection,
    action: &str,
    target_kind: &str,
    target_id: Option<i64>,
    summary: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO activity (at, action, target_kind, target_id, summary) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now_ms(), action, target_kind, target_id, summary],
    )?;
    Ok(conn.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_fresh_db_to_latest() {
        let conn = open_in_memory().unwrap();
        assert_eq!(schema_version(&conn).unwrap(), latest_version());
    }

    #[test]
    fn reopening_file_db_is_idempotent_and_uses_wal() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("kesteral.db");
        let backups = tmp.path().join("backups");
        drop(open(&path, &backups).unwrap());
        let conn = open(&path, &backups).unwrap();
        assert!(!backups.exists(), "no copy when nothing changes");
        assert_eq!(schema_version(&conn).unwrap(), latest_version());
        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal");
    }

    fn old_database(path: &Path) {
        let conn = Connection::open(path).unwrap();
        configure(&conn).unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute("INSERT INTO person (id, name, created_at, updated_at) VALUES (1, 'Kept', 1, 1)", [])
            .unwrap();
    }

    #[test]
    fn update_saves_a_copy_first_and_keeps_data() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("kesteral.db");
        let backups = tmp.path().join("backups");
        old_database(&path);

        let conn = open(&path, &backups).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), latest_version());
        let name: String = conn.query_row("SELECT name FROM person WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Kept");

        let copies: Vec<_> = std::fs::read_dir(&backups).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(copies.len(), 1);
        let copy = Connection::open(&copies[0]).unwrap();
        assert_eq!(schema_version(&copy).unwrap(), 1, "the copy is the old database, untouched");
        let name: String = copy.query_row("SELECT name FROM person", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Kept");
    }

    #[test]
    fn only_the_newest_update_copies_are_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("my-backup.kest"), b"keep").unwrap();
        for i in 0..(UPDATE_BACKUPS_KEPT + 3) {
            let p = dir.join(format!("{UPDATE_BACKUP_PREFIX}v1-{i}.db"));
            std::fs::write(&p, b"x").unwrap();
            let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + i as u64);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        prune_update_backups(dir).unwrap();
        let mut left: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert!(left.contains(&"my-backup.kest".to_string()), "other backups are left alone");
        assert_eq!(left.len(), UPDATE_BACKUPS_KEPT + 1);
        assert!(left.contains(&format!("{UPDATE_BACKUP_PREFIX}v1-{}.db", UPDATE_BACKUPS_KEPT + 2)));
        assert!(!left.contains(&format!("{UPDATE_BACKUP_PREFIX}v1-0.db")));
    }

    #[test]
    fn data_from_a_newer_version_is_not_opened() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("kesteral.db");
        old_database(&path);
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 999).unwrap();
        assert!(open(&path, &tmp.path().join("backups")).is_err());
        let conn = Connection::open(&path).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 999, "left exactly as it was");
    }

    #[test]
    fn upgrading_keeps_existing_details_searchable() {
        let mut conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        for sql in &MIGRATIONS[..2] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute_batch(
            "INSERT INTO person (id, name, created_at, updated_at) VALUES (1, 'A', 1, 1);
             INSERT INTO data_point (person_id, kind, value, source, created_at, updated_at)
                VALUES (1, 'email', 'old@example.com', 'forum', 1, 1);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        let (value, extra): (String, String) =
            conn.query_row("SELECT value, extra FROM data_point", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((value.as_str(), extra.as_str()), ("old@example.com", "{}"));
        let hits: i64 = conn
            .query_row("SELECT count(*) FROM data_point_fts WHERE data_point_fts MATCH 'forum'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(hits, 1);
        conn.execute(
            "INSERT INTO data_point (person_id, kind, value, created_at, updated_at) VALUES (1, 'birthday', '2000-01-01', 1, 1)",
            [],
        )
        .expect("new kinds are accepted");
    }

    #[test]
    fn fts_tracks_person_changes() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO person (name, aka, created_at, updated_at) VALUES ('Zoë Novak', 'zn', 1, 1)",
            [],
        )
        .unwrap();
        let hits = |q: &str| -> i64 {
            conn.query_row(
                "SELECT count(*) FROM person_fts WHERE person_fts MATCH ?1",
                [q],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(hits("zoe"), 1, "diacritics are folded");
        conn.execute("UPDATE person SET name = 'Mara Lind' WHERE id = 1", [])
            .unwrap();
        assert_eq!(hits("novak"), 0);
        assert_eq!(hits("lind"), 1);
        conn.execute("DELETE FROM person WHERE id = 1", []).unwrap();
        assert_eq!(hits("lind"), 0);
    }

    #[test]
    fn constraints_reject_bad_values() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO person (name, created_at, updated_at) VALUES ('A', 1, 1)",
            [],
        )
        .unwrap();
        let bad_conf = conn.execute(
            "INSERT INTO data_point (person_id, kind, value, confidence, created_at, updated_at)
             VALUES (1, 'email', 'a@b.c', 'maybe', 1, 1)",
            [],
        );
        assert!(bad_conf.is_err());
        let self_link = conn.execute(
            "INSERT INTO connection (from_person_id, to_person_id, created_at, updated_at) VALUES (1, 1, 1, 1)",
            [],
        );
        assert!(self_link.is_err());
        let orphan = conn.execute(
            "INSERT INTO data_point (person_id, kind, value, created_at, updated_at) VALUES (99, 'email', 'x', 1, 1)",
            [],
        );
        assert!(orphan.is_err(), "foreign keys are enforced");
    }
}
