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

use crate::db::{log_activity, now_ms};
use crate::media::{self, Analysis};
use crate::models::{Confidence, FileInfo, FileItem, FileKind, FileRow, LinkInput, PersonRef};
use crate::paths::DataPaths;
use crate::people::{clean, touch};
use crate::vault::{blob_path, file_mime, thumb_path};
use crate::{Error, Result};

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
        let dest = blob_path(&vault, &sha).ok_or_else(|| Error::Invalid("Bad file name.".into()))?;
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
    let thumb = thumb_path(&paths.thumbnails(), &sha).ok_or_else(|| Error::Invalid("Bad file name.".into()))?;
    // A thumbnail means this photo was read before; its row already holds the details.
    let analysis = if FileKind::from_mime(&mime) == FileKind::Image && !thumb.exists() {
        std::fs::create_dir_all(paths.thumbnails())?;
        let blob = blob_path(&paths.vault(), &sha).ok_or_else(|| Error::Invalid("Bad file name.".into()))?;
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
        return Err(Error::Invalid("Only files can be added, not folders.".into()));
    }
    let (sha, size, head) = store(paths, std::fs::File::open(path)?)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    finish(paths, sha, size, &head, &name)
}

pub fn prepare_bytes(paths: &DataPaths, name: &str, bytes: &[u8]) -> Result<Prepared> {
    let (sha, size, head) = store(paths, bytes)?;
    finish(paths, sha, size, &head, name)
}

fn person_name(conn: &Connection, id: i64) -> Result<String> {
    conn.query_row("SELECT name FROM person WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("This person no longer exists.".into()))
}

/// Records the file (once) and links it to the person. Returns false if it was already on their profile.
pub fn attach(conn: &Connection, person_id: i64, file: &Prepared) -> Result<bool> {
    attach_as(conn, person_id, file, false)
}

/// Like [`attach`], and `voice` files go to the Voice messages tab. A file
/// already on the profile moves there too.
pub fn attach_as(conn: &Connection, person_id: i64, file: &Prepared, voice: bool) -> Result<bool> {
    let person = person_name(conn, person_id)?;
    let (w, h) = file.analysis.dimensions.map_or((None, None), |(w, h)| (Some(w), Some(h)));
    conn.execute(
        "INSERT INTO file (sha256, size, mime, original_name, width, height, exif, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(sha256) DO NOTHING",
        params![
            file.sha256,
            file.size,
            file.mime,
            file.name,
            w,
            h,
            serde_json::to_string(&file.analysis.exif)?,
            now_ms()
        ],
    )?;
    let file_id: i64 = conn.query_row("SELECT id FROM file WHERE sha256 = ?1", [&file.sha256], |r| r.get(0))?;
    let linked = conn.execute(
        "INSERT OR IGNORE INTO person_file (person_id, file_id, added_at, voice) VALUES (?1, ?2, ?3, ?4)",
        params![person_id, file_id, now_ms(), voice],
    )? == 1;
    if voice && !linked {
        conn.execute(
            "UPDATE person_file SET voice = 1 WHERE person_id = ?1 AND file_id = ?2",
            params![person_id, file_id],
        )?;
    }
    if linked {
        touch(conn, person_id)?;
        log_activity(conn, "added", "file", Some(file_id), &format!("Added {} to {person}", file.name))?;
    }
    Ok(linked)
}

const FILE_COLS: &str = "f.id, f.sha256, f.size, f.mime, f.original_name, f.width, f.height, f.created_at";

fn item_from_row(r: &Row<'_>, linked: bool) -> rusqlite::Result<FileItem> {
    let width: Option<i64> = r.get(5)?;
    let created_at: i64 = r.get(7)?;
    let (source, found_on, confidence, added_at, voice) = if linked {
        let conf: String = r.get(10)?;
        (r.get(8)?, r.get(9)?, Confidence::from_db(&conf).unwrap_or_default(), r.get(11)?, r.get(12)?)
    } else {
        (None, None, Confidence::default(), created_at, false)
    };
    Ok(FileItem {
        id: r.get(0)?,
        sha256: r.get(1)?,
        size: r.get(2)?,
        mime: r.get(3)?,
        original_name: r.get(4)?,
        has_thumb: width.is_some(),
        width,
        height: r.get(6)?,
        created_at,
        source,
        found_on,
        confidence,
        added_at,
        voice,
    })
}

pub fn list_for_person(conn: &Connection, person_id: i64) -> Result<Vec<FileItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {FILE_COLS}, pf.source, pf.found_on, pf.confidence, pf.added_at, pf.voice
         FROM person_file pf JOIN file f ON f.id = pf.file_id
         WHERE pf.person_id = ?1 ORDER BY pf.added_at DESC, f.id DESC"
    ))?;
    let rows = stmt.query_map([person_id], |r| item_from_row(r, true))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn people_by_file(conn: &Connection) -> Result<HashMap<i64, Vec<PersonRef>>> {
    let mut stmt = conn.prepare_cached(
        "SELECT pf.file_id, p.id, p.name FROM person_file pf JOIN person p ON p.id = pf.person_id
         ORDER BY p.name COLLATE NOCASE",
    )?;
    let mut map: HashMap<i64, Vec<PersonRef>> = HashMap::new();
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, PersonRef { id: r.get(1)?, name: r.get(2)? })))?;
    for row in rows {
        let (file, person) = row?;
        map.entry(file).or_default().push(person);
    }
    Ok(map)
}

/// Every file, newest first, with the people it belongs to.
pub fn list_all(conn: &Connection) -> Result<Vec<FileRow>> {
    let mut people = people_by_file(conn)?;
    let mut stmt =
        conn.prepare_cached(&format!("SELECT {FILE_COLS} FROM file f ORDER BY f.created_at DESC, f.id DESC"))?;
    let rows = stmt.query_map([], |r| item_from_row(r, false))?;
    let mut out = Vec::new();
    for row in rows {
        let file = row?;
        out.push(FileRow {
            people: people.remove(&file.id).unwrap_or_default(),
            file,
        });
    }
    Ok(out)
}

/// Details for the info panel. With a person, includes how the file is attached to them.
pub fn info(conn: &Connection, file_id: i64, person_id: Option<i64>) -> Result<FileInfo> {
    let not_found = || Error::Invalid("This file no longer exists.".into());
    let file = match person_id {
        Some(pid) => conn
            .query_row(
                &format!(
                    "SELECT {FILE_COLS}, pf.source, pf.found_on, pf.confidence, pf.added_at, pf.voice
                     FROM person_file pf JOIN file f ON f.id = pf.file_id
                     WHERE pf.file_id = ?1 AND pf.person_id = ?2"
                ),
                params![file_id, pid],
                |r| item_from_row(r, true),
            )
            .optional()?,
        None => conn
            .query_row(&format!("SELECT {FILE_COLS} FROM file f WHERE f.id = ?1"), [file_id], |r| {
                item_from_row(r, false)
            })
            .optional()?,
    }
    .ok_or_else(not_found)?;
    let exif_json: String = conn.query_row("SELECT exif FROM file WHERE id = ?1", [file_id], |r| r.get(0))?;
    let exif = serde_json::from_str(&exif_json).unwrap_or_default();
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.name FROM person_file pf JOIN person p ON p.id = pf.person_id
         WHERE pf.file_id = ?1 ORDER BY p.name COLLATE NOCASE",
    )?;
    let people = stmt
        .query_map([file_id], |r| Ok(PersonRef { id: r.get(0)?, name: r.get(1)? }))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(FileInfo { file, exif, people })
}

pub fn update_link(conn: &Connection, person_id: i64, file_id: i64, link: &LinkInput) -> Result<()> {
    let changed = conn.execute(
        "UPDATE person_file SET source = ?3, found_on = ?4, confidence = ?5 WHERE person_id = ?1 AND file_id = ?2",
        params![
            person_id,
            file_id,
            clean(link.source.clone()),
            clean(link.found_on.clone()),
            link.confidence.as_db()
        ],
    )?;
    if changed == 0 {
        return Err(Error::Invalid("This file is no longer on this profile.".into()));
    }
    let person = person_name(conn, person_id)?;
    let name: String = conn.query_row("SELECT original_name FROM file WHERE id = ?1", [file_id], |r| r.get(0))?;
    touch(conn, person_id)?;
    log_activity(conn, "edited", "file", Some(file_id), &format!("Edited {name} on {person}"))?;
    Ok(())
}

/// Uses one of the person's photos as their profile photo.
pub fn set_avatar(conn: &Connection, person_id: i64, file_id: Option<i64>) -> Result<()> {
    let sha = match file_id {
        Some(fid) => {
            let (sha, mime): (String, String) = conn
                .query_row(
                    "SELECT f.sha256, f.mime FROM person_file pf JOIN file f ON f.id = pf.file_id
                     WHERE pf.person_id = ?1 AND pf.file_id = ?2",
                    params![person_id, fid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| Error::Invalid("This file is no longer on this profile.".into()))?;
            if FileKind::from_mime(&mime) != FileKind::Image {
                return Err(Error::Invalid("Only photos can be used as a profile photo.".into()));
            }
            Some(sha)
        }
        None => None,
    };
    crate::people::set_avatar(conn, person_id, sha.as_deref())
}

/// Uses an already attached file, found by its SHA-256, as the profile photo.
pub fn set_avatar_by_sha(conn: &Connection, person_id: i64, sha: &str) -> Result<()> {
    let id: i64 = conn
        .query_row("SELECT id FROM file WHERE sha256 = ?1", [sha], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Invalid("This file no longer exists.".into()))?;
    set_avatar(conn, person_id, Some(id))
}

/// Moves a file on the profile into Voice messages, or back to Files.
pub fn set_voice(conn: &Connection, person_id: i64, file_id: i64, voice: bool) -> Result<()> {
    let changed = conn.execute(
        "UPDATE person_file SET voice = ?3 WHERE person_id = ?1 AND file_id = ?2",
        params![person_id, file_id, voice],
    )?;
    if changed == 0 {
        return Err(Error::Invalid("This file is no longer on this profile.".into()));
    }
    touch(conn, person_id)?;
    Ok(())
}

/// What Convert to MP3 needs to know about a file: its stored bytes' name and
/// the name the user gave it.
pub fn stored(conn: &Connection, file_id: i64) -> Result<(String, String)> {
    conn.query_row("SELECT sha256, original_name FROM file WHERE id = ?1", [file_id], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
    .optional()?
    .ok_or_else(|| Error::Invalid("This file no longer exists.".into()))
}

/// The name for an MP3 made from `name`: "clip.mov" becomes "clip.mp3".
pub fn mp3_name(name: &str) -> String {
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    };
    format!("{stem}.mp3")
}

/// Adds an MP3 made from `from_file` to the profile as a voice message. It
/// keeps the original's Where I found it, Found on and rating.
pub fn attach_converted(conn: &Connection, person_id: i64, from_file: i64, mp3: &Prepared) -> Result<()> {
    let person = person_name(conn, person_id)?;
    let added = attach_as(conn, person_id, mp3, true)?;
    let file_id: i64 = conn.query_row("SELECT id FROM file WHERE sha256 = ?1", [&mp3.sha256], |r| r.get(0))?;
    if added {
        conn.execute(
            "UPDATE person_file SET (source, found_on, confidence) =
                 (SELECT source, found_on, confidence FROM person_file WHERE person_id = ?1 AND file_id = ?2)
             WHERE person_id = ?1 AND file_id = ?3
               AND EXISTS (SELECT 1 FROM person_file WHERE person_id = ?1 AND file_id = ?2)",
            params![person_id, from_file, file_id],
        )?;
    }
    let (_, from_name) = stored(conn, from_file)?;
    log_activity(conn, "added", "file", Some(file_id), &format!("Converted {from_name} to MP3 for {person}"))?;
    Ok(())
}

/// Takes the file off the profile. Files no one uses any more are deleted from the vault.
pub fn remove_from_person(conn: &Connection, paths: &DataPaths, person_id: i64, file_id: i64) -> Result<()> {
    let person = person_name(conn, person_id)?;
    let (sha, name): (String, String) = conn
        .query_row("SELECT sha256, original_name FROM file WHERE id = ?1", [file_id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?
        .ok_or_else(|| Error::Invalid("This file no longer exists.".into()))?;
    conn.execute(
        "DELETE FROM person_file WHERE person_id = ?1 AND file_id = ?2",
        params![person_id, file_id],
    )?;
    conn.execute(
        "UPDATE person SET avatar_sha = NULL WHERE id = ?1 AND avatar_sha = ?2",
        params![person_id, sha],
    )?;
    log_activity(conn, "removed", "file", Some(file_id), &format!("Removed {name} from {person}"))?;
    purge_orphans(conn, paths)?;
    Ok(())
}

/// Deletes files linked to no person and no project, along with their stored bytes and thumbnails.
pub fn purge_orphans(conn: &Connection, paths: &DataPaths) -> Result<usize> {
    let orphans: Vec<(i64, String)> = {
        let mut stmt = conn.prepare_cached(
            "SELECT id, sha256 FROM file f
             WHERE NOT EXISTS (SELECT 1 FROM person_file WHERE file_id = f.id)
               AND NOT EXISTS (SELECT 1 FROM project_file WHERE file_id = f.id)",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (id, sha) in &orphans {
        conn.execute("DELETE FROM file WHERE id = ?1", [id])?;
        conn.execute("UPDATE person SET avatar_sha = NULL WHERE avatar_sha = ?1", [sha])?;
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
    let path = blob_path(&paths.vault(), sha).ok_or_else(|| Error::Invalid("Bad file name.".into()))?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(TEXT_PREVIEW_MAX as u64 + 1).read_to_end(&mut bytes)?;
    let cut = bytes.len() > TEXT_PREVIEW_MAX;
    bytes.truncate(TEXT_PREVIEW_MAX);
    Ok((String::from_utf8_lossy(&bytes).into_owned(), cut))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PersonInput;
    use crate::{db, people};

    fn setup() -> (tempfile::TempDir, DataPaths, Connection, i64, i64) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = DataPaths::new(tmp.path().join("data"));
        paths.ensure().unwrap();
        let conn = db::open_in_memory().unwrap();
        let a = people::create(&conn, &PersonInput { name: "Ana".into(), ..Default::default() }).unwrap();
        let b = people::create(&conn, &PersonInput { name: "Bo".into(), ..Default::default() }).unwrap();
        (tmp, paths, conn, a.id, b.id)
    }

    fn png() -> Vec<u8> {
        use image::{DynamicImage, ImageFormat, RgbImage};
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(640, 480, image::Rgb([10, 20, 30])));
        let mut buf = io::Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    #[test]
    fn audio_is_recognised_now_and_for_older_files() {
        let (_tmp, paths, conn, a, _) = setup();
        let mp3 = prepare_bytes(&paths, "call.mp3", b"ID3\x04\x00\x00\x00\x00\x00\x00frames").unwrap();
        assert_eq!(mp3.mime, "audio/mpeg");
        let memo = prepare_bytes(&paths, "memo.m4a", b"\x00\x01\x02\x03\x00\x00 odd start").unwrap();
        assert_eq!(memo.mime, "audio/mp4", "falls back to the file name");
        attach(&conn, a, &memo).unwrap();

        // Pretend it was stored before audio was recognised.
        conn.execute("UPDATE file SET mime = 'application/octet-stream'", []).unwrap();
        assert_eq!(refresh_unknown_types(&conn, &paths).unwrap(), 1);
        assert_eq!(list_for_person(&conn, a).unwrap()[0].kind(), FileKind::Audio);
        assert_eq!(refresh_unknown_types(&conn, &paths).unwrap(), 0);
    }

    #[test]
    fn voice_messages_have_their_own_place() {
        let (_tmp, paths, conn, a, b) = setup();
        let clip = prepare_bytes(&paths, "IMG_0001.MOV", b"\x00\x00\x00\x14ftypqt  \x00\x00\x00\x00moov").unwrap();
        assert_eq!(clip.mime, "video/quicktime");
        attach(&conn, a, &clip).unwrap();
        let clip_id = list_for_person(&conn, a).unwrap()[0].id;
        update_link(
            &conn,
            a,
            clip_id,
            &LinkInput { source: Some("Telegram".into()), found_on: None, confidence: Confidence::Likely },
        )
        .unwrap();

        let mp3 = prepare_bytes(&paths, &mp3_name("IMG_0001.MOV"), b"ID3\x04\x00\x00\x00\x00\x00\x00sound").unwrap();
        attach_converted(&conn, a, clip_id, &mp3).unwrap();
        let list = list_for_person(&conn, a).unwrap();
        let voice: Vec<_> = list.iter().filter(|f| f.voice).collect();
        assert_eq!(voice.len(), 1);
        assert_eq!(voice[0].original_name, "IMG_0001.mp3");
        assert_eq!(voice[0].source.as_deref(), Some("Telegram"), "keeps where it was found");
        assert_eq!(voice[0].confidence, Confidence::Likely);
        assert!(!list.iter().find(|f| f.id == clip_id).unwrap().voice, "the video stays in Files");

        // The same recording on someone else is theirs to sort.
        attach(&conn, b, &mp3).unwrap();
        assert!(!list_for_person(&conn, b).unwrap()[0].voice);
        set_voice(&conn, b, voice[0].id, true).unwrap();
        assert!(list_for_person(&conn, b).unwrap()[0].voice);
        set_voice(&conn, a, voice[0].id, false).unwrap();
        assert!(list_for_person(&conn, a).unwrap().iter().all(|f| !f.voice));
        assert!(set_voice(&conn, b, 9999, true).is_err());

        // Uploading straight into Voice messages moves a file that's already there.
        attach_as(&conn, a, &mp3, true).unwrap();
        assert!(list_for_person(&conn, a).unwrap().iter().any(|f| f.voice));
    }

    #[test]
    fn mp3_names() {
        assert_eq!(mp3_name("clip.mov"), "clip.mp3");
        assert_eq!(mp3_name("a.b.mp4"), "a.b.mp3");
        assert_eq!(mp3_name("noext"), "noext.mp3");
        assert_eq!(mp3_name(".hidden"), ".hidden.mp3");
    }

    fn vault_files(paths: &DataPaths) -> usize {
        std::fs::read_dir(paths.vault())
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|d| std::fs::read_dir(d.path()).unwrap().count())
            .sum()
    }

    #[test]
    fn hashes_match_known_value() {
        let (_t, paths, ..) = setup();
        let p = prepare_bytes(&paths, "empty.txt", b"").unwrap();
        assert_eq!(p.sha256, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(p.size, 0);
    }

    #[test]
    fn same_file_is_stored_once_and_linked_per_person() {
        let (_t, paths, conn, a, b) = setup();
        let bytes = png();
        let first = prepare_bytes(&paths, "C:\\pics\\face.png", &bytes).unwrap();
        assert_eq!(first.name, "face.png");
        assert_eq!(first.analysis.dimensions, Some((640, 480)));
        assert!(attach(&conn, a, &first).unwrap());

        let again = prepare_bytes(&paths, "copy.png", &bytes).unwrap();
        assert!(!attach(&conn, a, &again).unwrap(), "already on this profile");
        assert!(attach(&conn, b, &again).unwrap());

        assert_eq!(vault_files(&paths), 1);
        let count: i64 = conn.query_row("SELECT count(*) FROM file", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 1);
        let listed = list_for_person(&conn, b).unwrap();
        assert_eq!(listed[0].original_name, "face.png", "first name wins");
        assert!(listed[0].has_thumb);
        assert_eq!(listed[0].kind(), FileKind::Image);
        assert!(thumb_path(&paths.thumbnails(), &first.sha256).unwrap().exists());
        let all = list_all(&conn).unwrap();
        assert_eq!(all[0].people.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Ana", "Bo"]);
    }

    #[test]
    fn prepare_path_streams_from_disk() {
        let (t, paths, conn, a, _) = setup();
        let src = t.path().join("notes.txt");
        std::fs::write(&src, "hello world").unwrap();
        let p = prepare_path(&paths, &src).unwrap();
        assert_eq!(p.mime, "text/plain; charset=utf-8");
        assert_eq!(p.name, "notes.txt");
        attach(&conn, a, &p).unwrap();
        assert_eq!(read_text(&paths, &p.sha256).unwrap(), ("hello world".to_string(), false));
        assert!(prepare_path(&paths, t.path()).is_err(), "folders are refused");
        let leftovers = std::fs::read_dir(paths.vault())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".incoming"))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn removing_last_link_deletes_bytes_and_avatar() {
        let (_t, paths, conn, a, b) = setup();
        let p = prepare_bytes(&paths, "face.png", &png()).unwrap();
        attach(&conn, a, &p).unwrap();
        attach(&conn, b, &p).unwrap();
        let fid = list_for_person(&conn, a).unwrap()[0].id;
        set_avatar(&conn, a, Some(fid)).unwrap();
        assert_eq!(people::get(&conn, a).unwrap().avatar_sha.as_deref(), Some(p.sha256.as_str()));

        remove_from_person(&conn, &paths, a, fid).unwrap();
        assert_eq!(people::get(&conn, a).unwrap().avatar_sha, None);
        assert_eq!(vault_files(&paths), 1, "still used by Bo");

        people::delete(&conn, b).unwrap();
        assert_eq!(purge_orphans(&conn, &paths).unwrap(), 1);
        assert_eq!(vault_files(&paths), 0);
        assert!(!thumb_path(&paths.thumbnails(), &p.sha256).unwrap().exists());
    }

    #[test]
    fn link_details_and_avatar_rules() {
        let (_t, paths, conn, a, _) = setup();
        let txt = prepare_bytes(&paths, "a.txt", b"x").unwrap();
        attach(&conn, a, &txt).unwrap();
        let fid = list_for_person(&conn, a).unwrap()[0].id;
        assert!(set_avatar(&conn, a, Some(fid)).is_err(), "text can't be a profile photo");
        update_link(
            &conn,
            a,
            fid,
            &LinkInput {
                source: Some(" forum ".into()),
                found_on: Some("2026-03-01".into()),
                confidence: Confidence::Likely,
            },
        )
        .unwrap();
        let info = info(&conn, fid, Some(a)).unwrap();
        assert_eq!(info.file.source.as_deref(), Some("forum"));
        assert_eq!(info.file.confidence, Confidence::Likely);
        assert_eq!(info.people.len(), 1);
        assert!(info.exif.is_empty());
    }
}
