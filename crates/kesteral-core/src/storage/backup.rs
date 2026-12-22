//! Backups: one `.kest` file (a zip) with the database, every stored file and the settings.

use std::fs::File;
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OpenFlags};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::db::{self, now_ms};
use crate::models::{BackupEvery, BackupInfo};
use crate::paths::DataPaths;
use crate::vault::{blob_path, is_sha256, thumb_path};
use crate::{time, Error, Result};

const AUTO: &str = "auto ";
const EXT: &str = "kest";
const DB: &str = "kesteral.db";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// A name for a new backup, e.g. `Kesteral 2026-12-22 14.05.kest`.
pub fn suggested_name() -> String {
    format!("Kesteral {}.{EXT}", time::file_stamp(now_ms()))
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let path = e?.path();
        if path.is_dir() { walk(&path, found)? } else { found.push(path) }
    }
    Ok(())
}

/// Deletes its file when dropped, so a failed backup leaves nothing behind.
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Copies the database for a backup. Quick, so the app is only held up for this part.
fn snapshot(conn: &Connection, paths: &DataPaths) -> Result<Temp> {
    std::fs::create_dir_all(paths.backups())?;
    let copy = Temp(paths.backups().join(format!(".copy-{}-{}.db", std::process::id(), now_ms())));
    conn.execute("VACUUM INTO ?1", [copy.0.to_string_lossy()])?;
    Ok(copy)
}

/// Writes a full backup to `dest`. It only appears there once it's complete.
pub fn create(conn: &Connection, paths: &DataPaths, dest: &Path) -> Result<()> {
    let copy = snapshot(conn, paths)?;
    let part = Temp(dest.with_extension("kest-part"));
    let mut zip = ZipWriter::new(BufWriter::new(File::create(&part.0)?));
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
    // Photos, videos and sound are already compressed.
    let stored = packed.compression_method(CompressionMethod::Stored);

    zip.start_file(DB, packed)?;
    io::copy(&mut File::open(&copy.0)?, &mut zip)?;
    if let Ok(mut f) = File::open(paths.settings()) {
        zip.start_file("settings.json", packed)?;
        io::copy(&mut f, &mut zip)?;
    }
    for (folder, dir) in [("vault", paths.vault()), ("thumbnails", paths.thumbnails())] {
        let mut files = Vec::new();
        walk(&dir, &mut files)?;
        for path in files {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if is_sha256(name.trim_end_matches(".webp")) {
                zip.start_file(format!("{folder}/{name}"), stored)?;
                io::copy(&mut File::open(&path)?, &mut zip)?;
            }
        }
    }
    zip.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    std::fs::rename(&part.0, dest)?;
    Ok(())
}

/// Backups in the backups folder, newest first.
pub fn list(paths: &DataPaths) -> Result<Vec<BackupInfo>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(paths.backups())?.flatten() {
        let (path, meta) = (e.path(), e.metadata()?);
        let name = e.file_name().to_string_lossy().into_owned();
        if path.extension().is_none_or(|x| x != EXT) {
            continue;
        }
        let at = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
        out.push(BackupInfo {
            automatic: name.starts_with(AUTO),
            path: path.to_string_lossy().into_owned(),
            size: meta.len() as i64,
            name,
            at,
        });
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.at));
    Ok(out)
}

/// Makes today's automatic backup if one is due, and removes the oldest automatic ones. Backups made by hand are never removed.
pub fn run_due(conn: &Connection, paths: &DataPaths, every: BackupEvery, keep: u32) -> Result<bool> {
    let wait = match every {
        BackupEvery::Never => return Ok(false),
        BackupEvery::Day => DAY_MS,
        BackupEvery::Week => 7 * DAY_MS,
    };
    let last = list(paths)?.into_iter().filter(|b| b.automatic).map(|b| b.at).max().unwrap_or(0);
    let anyone: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM person)", [], |r| r.get(0))?;
    if !anyone || now_ms() - last < wait {
        return Ok(false);
    }
    create(conn, paths, &paths.backups().join(format!("{AUTO}{}", suggested_name())))?;
    for old in list(paths)?.into_iter().filter(|b| b.automatic).skip(keep.max(1) as usize) {
        std::fs::remove_file(old.path)?;
    }
    Ok(true)
}

/// Replaces everything with what's in a backup. What was there before is backed up first.
/// Files are only ever added, never removed, so a failed restore can't lose one.
pub fn restore(conn: &mut Connection, paths: &DataPaths, from: &Path) -> Result<()> {
    let bad = || Error::invalid("This isn't a Kesteral backup, or it's damaged.");
    let mut zip = ZipArchive::new(File::open(from)?).map_err(|_| bad())?;
    let copy = Temp(paths.backups().join(format!(".restore-{}-{}.db", std::process::id(), now_ms())));
    {
        let mut entry = zip.by_name(DB).map_err(|_| bad())?;
        io::copy(&mut entry, &mut File::create(&copy.0)?)?;
    }
    {
        // Check it, and bring an older backup up to date, before touching anything.
        let mut db = Connection::open_with_flags(&copy.0, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| bad())?;
        let healthy: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|_| bad())?;
        let version = db::schema_version(&db)?;
        if healthy != "ok" || version == 0 {
            return Err(bad());
        }
        if version > db::latest_version() {
            return Err(Error::invalid("This backup is from a newer version of Kesteral. Update first."));
        }
        db::migrate(&mut db)?;
    }

    let safety = paths.backups().join(format!("Before restoring {}.{EXT}", time::file_stamp(now_ms())));
    create(conn, paths, &safety)?;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        let dest = match name.split_once('/') {
            Some(("vault", sha)) => blob_path(&paths.vault(), sha),
            Some(("thumbnails", t)) => t.strip_suffix(".webp").and_then(|sha| thumb_path(&paths.thumbnails(), sha)),
            _ => None,
        };
        let Some(dest) = dest.filter(|d| !d.exists()) else { continue };
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = Temp(dest.with_extension("part"));
        io::copy(&mut entry, &mut File::create(&part.0)?)?;
        std::fs::rename(&part.0, &dest)?;
    }

    let source = Connection::open(&copy.0)?;
    rusqlite::backup::Backup::new(&source, conn)?.run_to_completion(1000, std::time::Duration::ZERO, None)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{files, people};

    fn setup() -> (tempfile::TempDir, DataPaths, Connection) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DataPaths::new(tmp.path().join("data"));
        paths.ensure().unwrap();
        let conn = db::open(&paths.db(), &paths.backups()).unwrap();
        (tmp, paths, conn)
    }

    #[test]
    fn a_backup_restores_people_and_files() {
        let (tmp, paths, conn) = setup();
        let a = people::sample(&conn, "Ana");
        let file = files::prepare_bytes(&paths, "n.txt", b"hello").unwrap();
        files::attach(&conn, a, &file, false).unwrap();
        let dest = tmp.path().join("b.kest");
        create(&conn, &paths, &dest).unwrap();

        let (_tmp2, paths2, mut other) = setup();
        let reader = db::open_reader(&paths2.db()).unwrap();
        people::sample(&other, "Someone else");
        restore(&mut other, &paths2, &dest).unwrap();
        for c in [&other, &reader] {
            assert_eq!(people::list(c).unwrap().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Ana"]);
        }
        assert_eq!(files::read_text(&paths2, &file.sha256).unwrap().0, "hello");
        let safety = list(&paths2).unwrap();
        assert!(safety.len() == 1 && safety[0].name.starts_with("Before restoring"));
        restore(&mut other, &paths2, Path::new(&safety[0].path)).unwrap();
        assert_eq!(people::list(&other).unwrap()[0].name, "Someone else", "and back again");
        let left: Vec<_> = std::fs::read_dir(paths2.backups()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with('.')).collect();
        assert!(left.is_empty(), "no temporary files left");
    }

    #[test]
    fn a_bad_file_changes_nothing() {
        let (tmp, paths, mut conn) = setup();
        people::sample(&conn, "Ana");
        let junk = tmp.path().join("x.kest");
        std::fs::write(&junk, b"not a zip").unwrap();
        assert!(restore(&mut conn, &paths, &junk).is_err());
        let mut z = ZipWriter::new(File::create(&junk).unwrap());
        z.start_file(DB, SimpleFileOptions::default()).unwrap();
        io::Write::write_all(&mut z, b"not a database").unwrap();
        z.finish().unwrap();
        assert!(restore(&mut conn, &paths, &junk).is_err());
        assert_eq!(people::list(&conn).unwrap().len(), 1);
        assert!(list(&paths).unwrap().is_empty());
    }

    #[test]
    fn automatic_backups_run_when_due_and_are_pruned() {
        let (_tmp, paths, conn) = setup();
        assert!(!run_due(&conn, &paths, BackupEvery::Day, 2).unwrap(), "nothing to back up yet");
        people::sample(&conn, "Ana");
        for i in 0..3 {
            let p = paths.backups().join(format!("{AUTO}{i}.kest"));
            std::fs::write(&p, b"x").unwrap();
            File::options().write(true).open(&p).unwrap().set_modified(UNIX_EPOCH + std::time::Duration::from_secs(i + 1)).unwrap();
        }
        std::fs::write(paths.backups().join("mine.kest"), b"x").unwrap();
        assert!(!run_due(&conn, &paths, BackupEvery::Never, 2).unwrap());
        assert!(run_due(&conn, &paths, BackupEvery::Day, 2).unwrap());
        assert!(!run_due(&conn, &paths, BackupEvery::Day, 2).unwrap(), "once a day");
        let names: Vec<_> = list(&paths).unwrap().into_iter().map(|b| (b.automatic, b.name)).collect();
        assert_eq!(names.iter().filter(|n| n.0).count(), 2);
        assert!(names.iter().any(|n| n.1 == "mine.kest"));
    }
}
