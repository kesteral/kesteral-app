//! Files on profiles. Bytes live once in the vault under their SHA-256; the database links them to people.
//!
//! Adding a file is split in two so the slow part never holds the database:
//! [`prepare_path`] / [`prepare_bytes`] copy, hash and read the photo, then [`attach`] records it.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, Connection, OptionalExtension, Row};
use sha2::{Digest, Sha256};

use crate::activity::{log, Entry};
use crate::db::{atomic, now_ms};
use crate::media::{self, Analysis};
use crate::models::{Confidence, FileInfo, FileItem, FileKind, FileRow, LinkInput, PersonRef};
use crate::paths::DataPaths;
use crate::people::{self, clean, name_of, touch};
use crate::vault::{blob_path, file_mime, thumb_path};
use crate::{trash, Error, Result};

/// Largest text file shown in the viewer.
pub const TEXT_PREVIEW_MAX: usize = 2 * 1024 * 1024;
const NAME_MAX: usize = 200;

/// A file copied into the vault and ready to be attached to a profile.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub sha256: String,
    pub size: i64,
    pub mime: String,
    pub name: String,
    pub analysis: Analysis,
}

fn temp_path(vault: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    vault.join(format!(".incoming-{}-{}-{n}", std::process::id(), now_ms()))
}

fn clean_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    let base: String = base.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    if base.is_empty() {
        "Untitled".into()
    } else {
        base
    }
}

/// Streams `reader` into the vault while hashing it. The same bytes are only ever stored once.
fn store(paths: &DataPaths, mut reader: impl Read) -> Result<(String, i64, Vec<u8>)> {
    let vault = paths.vault();
    std::fs::create_dir_all(&vault)?;
    let tmp = temp_path(&vault);
    let result = (|| -> Result<(String, i64, Vec<u8>)> {
        let mut out = io::BufWriter::new(std::fs::File::create(&tmp)?);
        let mut hasher = Sha256::new();
        let mut head = Vec::with_capacity(512);
        let mut buf = vec![0u8; 64 * 1024];
        let mut size: i64 = 0;
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            if head.len() < 512 {
                let take = (512 - head.len()).min(n);
                head.extend_from_slice(&buf[..take]);
            }
            size += n as i64;
        }
        out.flush()?;
        drop(out);
        let sha = hex(&hasher.finalize());
        let dest = blob_path(&vault, &sha).ok_or_else(|| Error::invalid("Bad file name."))?;
        if dest.exists() {
            std::fs::remove_file(&tmp)?;
        } else {
            std::fs::create_dir_all(dest.parent().unwrap_or(&vault))?;
            std::fs::rename(&tmp, &dest)?;
        }
        Ok((sha, size, head))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn finish(paths: &DataPaths, sha: String, size: i64, head: &[u8], name: &str) -> Result<Prepared> {
    let mime = file_mime(head, name).to_string();
    let thumb = thumb_path(&paths.thumbnails(), &sha).ok_or_else(|| Error::invalid("Bad file name."))?;
    // A thumbnail means this photo was read before; its row already holds the details.
    let analysis = if FileKind::from_mime(&mime) == FileKind::Image && !thumb.exists() {
        std::fs::create_dir_all(paths.thumbnails())?;
        let blob = blob_path(&paths.vault(), &sha).ok_or_else(|| Error::invalid("Bad file name."))?;
        media::analyze_image(&std::fs::read(blob)?, &thumb)
    } else {
        Analysis::default()
    };
    Ok(Prepared {
        sha256: sha,
        size,
        mime,
        name: clean_file_name(name),
        analysis,
    })
}

/// Files stored before a type was recognised (such as audio) get their real
/// type from their first bytes or name. Returns how many changed.
pub fn refresh_unknown_types(conn: &Connection, paths: &DataPaths) -> Result<usize> {
    let unknown: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, sha256, original_name FROM file WHERE mime = 'application/octet-stream'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, sha, name) in unknown {
        let Some(blob) = blob_path(&paths.vault(), &sha) else { continue };
        let mut head = Vec::with_capacity(512);
        let Ok(file) = std::fs::File::open(blob) else { continue };
        file.take(512).read_to_end(&mut head)?;
        let mime = file_mime(&head, &name);
        if mime != "application/octet-stream" {
            changed += conn.execute("UPDATE file SET mime = ?1 WHERE id = ?2", params![mime, id])?;
        }
    }
    Ok(changed)
}

pub fn prepare_path(paths: &DataPaths, path: &Path) -> Result<Prepared> {
    if !path.is_file() {
        return Err(Error::invalid("Only files can be added, not folders."));
    }
    let (sha, size, head) = store(paths, std::fs::File::open(path)?)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    finish(paths, sha, size, &head, &name)
}

pub fn prepare_bytes(paths: &DataPaths, name: &str, bytes: &[u8]) -> Result<Prepared> {
    let (sha, size, head) = store(paths, bytes)?;
    finish(paths, sha, size, &head, name)
}

/// Records a file (once) and links it to the person. `voice` files go to the Voice messages tab, and one
/// already on the profile moves there. Returns false if it was already on their profile.
pub fn attach(conn: &Connection, person_id: i64, file: &Prepared, voice: bool) -> Result<bool> {
    let person = name_of(conn, person_id)?;
    let (w, h) = file.analysis.dimensions.map_or((None, None), |(w, h)| (Some(w), Some(h)));
    atomic(conn, |c| {
        c.execute(
            "INSERT INTO file (sha256, size, mime, original_name, width, height, exif, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT(sha256) DO NOTHING",
            params![file.sha256, file.size, file.mime, file.name, w, h, serde_json::to_string(&file.analysis.exif)?, now_ms()],
        )?;
        let id = id_of(c, &file.sha256)?;
        let linked = c.execute(
            "INSERT OR IGNORE INTO person_file (person_id, file_id, added_at, voice) VALUES (?1, ?2, ?3, ?4)",
            params![person_id, id, now_ms(), voice],
        )? == 1;
        if linked {
            touch(c, person_id)?;
            log(c, Entry::new("added", "file", id, person_id, format!("Added {} to {person}", file.name)))?;
        } else if voice {
            c.execute("UPDATE person_file SET voice = 1 WHERE person_id = ?1 AND file_id = ?2", [person_id, id])?;
        }
        Ok(linked)
    })
}

pub fn id_of(conn: &Connection, sha: &str) -> Result<i64> {
    conn.query_row("SELECT id FROM file WHERE sha256 = ?1", [sha], |r| r.get(0)).optional()?.ok_or_else(|| Error::gone("file"))
}

const FILE: &str = "f.id, f.sha256, f.size, f.mime, f.original_name, f.width, f.height, f.created_at,
    (SELECT json_extract(e.value, '$[1]') FROM json_each(f.exif) e WHERE json_extract(e.value, '$[0]') = 'Taken' LIMIT 1)";
const LINK: &str = "pf.source, pf.found_on, pf.confidence, pf.added_at, pf.voice";

/// Reads a row of [`FILE`], followed by [`LINK`] when `linked`.
fn from_row(r: &Row<'_>, linked: bool) -> rusqlite::Result<FileItem> {
    let width: Option<i64> = r.get(5)?;
    let created_at: i64 = r.get(7)?;
    let mut f = FileItem {
        id: r.get(0)?,
        sha256: r.get(1)?,
        size: r.get(2)?,
        mime: r.get(3)?,
        original_name: r.get(4)?,
        has_thumb: width.is_some(),
        width,
        height: r.get(6)?,
        created_at,
        taken: r.get(8)?,
        source: None,
        found_on: None,
        confidence: Confidence::default(),
        added_at: created_at,
        voice: false,
    };
    if linked {
        f.source = r.get(9)?;
        f.found_on = r.get(10)?;
        f.confidence = Confidence::from_db(&r.get::<_, String>(11)?).unwrap_or_default();
        f.added_at = r.get(12)?;
        f.voice = r.get(13)?;
    }
    Ok(f)
}

pub fn list_for_person(conn: &Connection, person_id: i64) -> Result<Vec<FileItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {FILE}, {LINK} FROM person_file pf JOIN file f ON f.id = pf.file_id
         WHERE pf.person_id = ?1 ORDER BY pf.added_at DESC, f.id DESC"
    ))?;
    let rows = stmt.query_map([person_id], |r| from_row(r, true))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every file on someone's profile, newest first, with the people it belongs to.
pub fn list_all(conn: &Connection) -> Result<Vec<FileRow>> {
    let mut owners: HashMap<i64, Vec<PersonRef>> = HashMap::new();
    let mut stmt = conn.prepare_cached(
        "SELECT pf.file_id, p.id, p.name FROM person_file pf JOIN person p ON p.id = pf.person_id ORDER BY p.name COLLATE NOCASE",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get(0)?, PersonRef { id: r.get(1)?, name: r.get(2)? })))? {
        let (file, person) = row?;
        owners.entry(file).or_default().push(person);
    }
    let mut stmt = conn.prepare_cached(&format!("SELECT {FILE} FROM file f ORDER BY f.created_at DESC, f.id DESC"))?;
    let rows = stmt.query_map([], |r| from_row(r, false))?;
    let mut out = Vec::new();
    for file in rows {
        let file = file?;
        // Files only kept for Recently deleted don't show.
        if let Some(people) = owners.remove(&file.id) {
            out.push(FileRow { file, people });
        }
    }
    Ok(out)
}

/// Details for the info panel. With a person, includes how the file is attached to them.
pub fn info(conn: &Connection, file_id: i64, person_id: Option<i64>) -> Result<FileInfo> {
    let file = match person_id {
        Some(p) => conn.query_row(
            &format!("SELECT {FILE}, {LINK} FROM person_file pf JOIN file f ON f.id = pf.file_id WHERE pf.file_id = ?1 AND pf.person_id = ?2"),
            [file_id, p],
            |r| from_row(r, true),
        ),
        None => conn.query_row(&format!("SELECT {FILE} FROM file f WHERE f.id = ?1"), [file_id], |r| from_row(r, false)),
    }
    .optional()?
    .ok_or_else(|| Error::gone("file"))?;
    let exif: String = conn.query_row("SELECT exif FROM file WHERE id = ?1", [file_id], |r| r.get(0))?;
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.name FROM person_file pf JOIN person p ON p.id = pf.person_id WHERE pf.file_id = ?1 ORDER BY p.name COLLATE NOCASE",
    )?;
    let people = stmt
        .query_map([file_id], |r| Ok(PersonRef { id: r.get(0)?, name: r.get(1)? }))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(FileInfo { file, exif: serde_json::from_str(&exif).unwrap_or_default(), people })
}

fn on_profile(changed: usize) -> Result<()> {
    if changed == 0 {
        return Err(Error::invalid("This file is no longer on this profile."));
    }
    Ok(())
}

pub fn update_link(conn: &Connection, person_id: i64, file_id: i64, link: &LinkInput) -> Result<()> {
    let person = name_of(conn, person_id)?;
    atomic(conn, |c| {
        on_profile(c.execute(
            "UPDATE person_file SET source = ?3, found_on = ?4, confidence = ?5 WHERE person_id = ?1 AND file_id = ?2",
            params![person_id, file_id, clean(link.source.as_deref()), clean(link.found_on.as_deref()), link.confidence.as_db()],
        )?)?;
        let (_, name) = stored(c, file_id)?;
        touch(c, person_id)?;
        log(c, Entry::new("edited", "file", file_id, person_id, format!("Edited {name} on {person}")))
    })
}

/// Uses one of the person's photos as their profile photo.
pub fn set_avatar(conn: &Connection, person_id: i64, file_id: Option<i64>) -> Result<()> {
    let Some(id) = file_id else { return people::set_avatar(conn, person_id, None) };
    let file = info(conn, id, Some(person_id))?.file;
    if file.kind() != FileKind::Image {
        return Err(Error::invalid("Only photos can be used as a profile photo."));
    }
    people::set_avatar(conn, person_id, Some(&file.sha256))
}

/// Moves a file on the profile into Voice messages, or back to Files.
pub fn set_voice(conn: &Connection, person_id: i64, file_id: i64, voice: bool) -> Result<()> {
    on_profile(conn.execute(
        "UPDATE person_file SET voice = ?3 WHERE person_id = ?1 AND file_id = ?2",
        params![person_id, file_id, voice],
    )?)?;
    touch(conn, person_id)
}

/// A file's SHA-256 and the name the user gave it.
pub fn stored(conn: &Connection, file_id: i64) -> Result<(String, String)> {
    conn.query_row("SELECT sha256, original_name FROM file WHERE id = ?1", [file_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| Error::gone("file"))
}

/// The name for an MP3 made from `name`: "clip.mov" becomes "clip.mp3".
pub fn mp3_name(name: &str) -> String {
    let stem = name.rsplit_once('.').map(|(s, _)| s).filter(|s| !s.is_empty()).unwrap_or(name);
    format!("{stem}.mp3")
}

/// Adds an MP3 made from `from_file` as a voice message, keeping the original's Where I found it, Found on and rating.
pub fn attach_converted(conn: &Connection, person_id: i64, from_file: i64, mp3: &Prepared) -> Result<()> {
    let person = name_of(conn, person_id)?;
    let original = info(conn, from_file, Some(person_id)).ok().map(|i| i.file);
    let (_, from_name) = stored(conn, from_file)?;
    atomic(conn, |c| {
        let added = attach(c, person_id, mp3, true)?;
        let id = id_of(c, &mp3.sha256)?;
        if let Some(o) = original.filter(|_| added) {
            c.execute(
                "UPDATE person_file SET source = ?3, found_on = ?4, confidence = ?5 WHERE person_id = ?1 AND file_id = ?2",
                params![person_id, id, o.source, o.found_on, o.confidence.as_db()],
            )?;
        }
        log(c, Entry::new("added", "file", id, person_id, format!("Converted {from_name} to MP3 for {person}")))
    })
}

/// Takes files off the profile. They stay in Recently deleted; returns the ids to restore them with.
pub fn remove(conn: &Connection, person_id: i64, file_ids: &[i64]) -> Result<Vec<i64>> {
    let person = name_of(conn, person_id)?;
    atomic(conn, |c| {
        let links = trash::file_links(c, person_id)?;
        file_ids
            .iter()
            .map(|&id| {
                let link = links.iter().find(|l| l.file_id == id).ok_or_else(|| Error::gone("file"))?;
                let (sha, name) = stored(c, id)?;
                let trashed = trash::keep(c, "file", person_id, &format!("{name} from {person}"), link, &[id])?;
                c.execute("DELETE FROM person_file WHERE person_id = ?1 AND file_id = ?2", [person_id, id])?;
                c.execute("UPDATE person SET avatar_sha = NULL WHERE id = ?1 AND avatar_sha = ?2", params![person_id, sha])?;
                log(c, Entry::new("removed", "file", id, person_id, format!("Removed {name} from {person}")))?;
                Ok(trashed)
            })
            .collect()
    })
}

/// Deletes files no profile, project or recently deleted item uses, along with their bytes and thumbnails.
pub fn purge_orphans(conn: &Connection, paths: &DataPaths) -> Result<usize> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, sha256 FROM file f
         WHERE NOT EXISTS (SELECT 1 FROM person_file WHERE file_id = f.id)
           AND NOT EXISTS (SELECT 1 FROM project_file WHERE file_id = f.id)
           AND NOT EXISTS (SELECT 1 FROM trash_file WHERE file_id = f.id)",
    )?;
    let orphans: Vec<(i64, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (id, sha) in &orphans {
        conn.execute("DELETE FROM file WHERE id = ?1", [id])?;
        for path in [blob_path(&paths.vault(), sha), thumb_path(&paths.thumbnails(), sha)].into_iter().flatten() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
    }
    Ok(orphans.len())
}

/// Text of a stored file for the viewer, cut at [`TEXT_PREVIEW_MAX`]. Returns `(text, was_cut)`.
pub fn read_text(paths: &DataPaths, sha: &str) -> Result<(String, bool)> {
    let path = blob_path(&paths.vault(), sha).ok_or_else(|| Error::invalid("Bad file name."))?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(TEXT_PREVIEW_MAX as u64 + 1).read_to_end(&mut bytes)?;
    let cut = bytes.len() > TEXT_PREVIEW_MAX;
    bytes.truncate(TEXT_PREVIEW_MAX);
    Ok((String::from_utf8_lossy(&bytes).into_owned(), cut))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn setup() -> (tempfile::TempDir, DataPaths, Connection, i64, i64) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DataPaths::new(tmp.path().join("data"));
        paths.ensure().unwrap();
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (people::sample(&conn, "Ana"), people::sample(&conn, "Bo"));
        (tmp, paths, conn, a, b)
    }

    fn png() -> Vec<u8> {
        let mut buf = io::Cursor::new(Vec::new());
        image::RgbImage::new(20, 10).write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    fn vault_files(paths: &DataPaths) -> usize {
        std::fs::read_dir(paths.vault())
            .unwrap()
            .flatten()
            .filter(|d| d.path().is_dir())
            .map(|d| std::fs::read_dir(d.path()).unwrap().count())
            .sum()
    }

    #[test]
    fn the_same_bytes_are_stored_once() {
        let (_t, paths, conn, a, b) = setup();
        let p = prepare_bytes(&paths, "C:\\x\\pic.png", &png()).unwrap();
        assert_eq!((p.name.as_str(), p.analysis.dimensions), ("pic.png", Some((20, 10))));
        assert!(attach(&conn, a, &p, false).unwrap());
        assert!(!attach(&conn, a, &p, false).unwrap());
        assert!(attach(&conn, b, &prepare_bytes(&paths, "copy.png", &png()).unwrap(), false).unwrap());
        assert_eq!(vault_files(&paths), 1);
        let all = list_all(&conn).unwrap();
        assert_eq!((all.len(), all[0].people.len()), (1, 2));
        assert!(all[0].file.has_thumb);
    }

    #[test]
    fn hashes_match_a_known_value() {
        let (_t, paths, ..) = setup();
        let p = prepare_bytes(&paths, "a.txt", b"abc").unwrap();
        assert_eq!(p.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn removed_files_can_come_back_until_the_trash_is_emptied() {
        let (_t, paths, conn, a, _) = setup();
        attach(&conn, a, &prepare_bytes(&paths, "p.png", &png()).unwrap(), false).unwrap();
        let id = list_for_person(&conn, a).unwrap()[0].id;
        set_avatar(&conn, a, Some(id)).unwrap();
        let link = LinkInput { source: Some("Forum".into()), ..Default::default() };
        update_link(&conn, a, id, &link).unwrap();

        let t = remove(&conn, a, &[id]).unwrap()[0];
        assert_eq!(people::get(&conn, a).unwrap().avatar_sha, None);
        assert_eq!(purge_orphans(&conn, &paths).unwrap(), 0, "still needed by the trash");
        assert!(list_all(&conn).unwrap().is_empty());
        trash::restore(&conn, t).unwrap();
        assert_eq!(list_for_person(&conn, a).unwrap()[0].source.as_deref(), Some("Forum"));

        remove(&conn, a, &[id]).unwrap();
        trash::empty(&conn, None).unwrap();
        assert_eq!(purge_orphans(&conn, &paths).unwrap(), 1);
        assert_eq!(vault_files(&paths), 0);
        assert!(remove(&conn, a, &[id]).is_err());
    }

    #[test]
    fn voice_messages_and_converted_files() {
        let (_t, paths, conn, a, _) = setup();
        attach(&conn, a, &prepare_bytes(&paths, "clip.mov", b"\0\0\0\x14ftypqt  \0\0").unwrap(), false).unwrap();
        let clip = list_for_person(&conn, a).unwrap().remove(0);
        assert!(clip.can_convert() && !clip.voice);
        assert!(set_avatar(&conn, a, Some(clip.id)).is_err(), "not a photo");
        update_link(&conn, a, clip.id, &LinkInput { source: Some("Chat".into()), found_on: None, confidence: Confidence::Likely }).unwrap();
        let mp3 = prepare_bytes(&paths, &mp3_name(&clip.original_name), b"ID3\x04\0\0\0").unwrap();
        attach_converted(&conn, a, clip.id, &mp3).unwrap();
        let made = list_for_person(&conn, a).unwrap().into_iter().find(|f| f.voice).unwrap();
        assert_eq!((made.original_name.as_str(), made.source.as_deref(), made.confidence), ("clip.mp3", Some("Chat"), Confidence::Likely));
        set_voice(&conn, a, made.id, false).unwrap();
        assert!(list_for_person(&conn, a).unwrap().iter().all(|f| !f.voice));
        assert_eq!(mp3_name(".hidden"), ".hidden.mp3");
    }

    #[test]
    fn unknown_types_are_recognised_later_and_folders_refused() {
        let (_t, paths, conn, a, _) = setup();
        attach(&conn, a, &prepare_bytes(&paths, "memo.wav", b"RIFF\x24\x08\0\0WAVEfmt ").unwrap(), false).unwrap();
        conn.execute("UPDATE file SET mime = 'application/octet-stream'", []).unwrap();
        assert_eq!(refresh_unknown_types(&conn, &paths).unwrap(), 1);
        assert_eq!(list_for_person(&conn, a).unwrap()[0].kind(), FileKind::Audio);
        assert!(prepare_path(&paths, &paths.vault()).is_err());
    }
}
