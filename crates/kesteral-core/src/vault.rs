//! Content-addressed file store: `vault/<first 2 hex chars>/<sha256>`.

use std::path::{Path, PathBuf};

/// True for a lowercase 64-char hex SHA-256. Everything that becomes a path goes through this.
pub fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn blob_path(vault: &Path, sha: &str) -> Option<PathBuf> {
    is_sha256(sha).then(|| vault.join(&sha[..2]).join(sha))
}

pub fn thumb_path(thumbs: &Path, sha: &str) -> Option<PathBuf> {
    is_sha256(sha).then(|| thumbs.join(format!("{sha}.webp")))
}

/// Best-effort MIME type from leading bytes, for serving vault files.
pub fn sniff_mime(head: &[u8]) -> &'static str {
    const SIGS: &[(&[u8], &str)] = &[
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"%PDF-", "application/pdf"),
        (b"BM", "image/bmp"),
    ];
    if let Some((_, mime)) = SIGS.iter().find(|(sig, _)| head.starts_with(sig)) {
        return mime;
    }
    if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return "image/webp";
    }
    if let Some(mime) = sniff_audio(head) {
        return mime;
    }
    let utf8 = match std::str::from_utf8(head) {
        Ok(_) => true,
        // A multi-byte char cut off at the end of the sample is still text.
        Err(e) => e.error_len().is_none(),
    };
    if utf8 && !head.contains(&0) {
        return "text/plain; charset=utf-8";
    }
    "application/octet-stream"
}

/// Audio containers recognised from their first bytes.
fn sniff_audio(head: &[u8]) -> Option<&'static str> {
    const SIGS: &[(&[u8], &str)] = &[
        (b"ID3", "audio/mpeg"),
        (b"fLaC", "audio/flac"),
        (b"OggS", "audio/ogg"),
        (b"#!AMR", "audio/amr"),
        (b"MThd", "audio/midi"),
        (b"\x1a\x45\xdf\xa3", "video/webm"),
        (b"\x30\x26\xb2\x75\x8e\x66\xcf\x11", "audio/x-ms-wma"),
    ];
    if let Some((_, mime)) = SIGS.iter().find(|(sig, _)| head.starts_with(sig)) {
        return Some(mime);
    }
    if head.len() >= 12 {
        match (&head[..4], &head[8..12]) {
            (b"RIFF", b"WAVE") => return Some("audio/wav"),
            (b"RIFF", b"AVI ") => return Some("video/x-msvideo"),
            (b"FORM", b"AIFF" | b"AIFC") => return Some("audio/aiff"),
            (_, b"M4A " | b"M4B " | b"M4P ") if &head[4..8] == b"ftyp" => return Some("audio/mp4"),
            (_, b"qt  ") if &head[4..8] == b"ftyp" => return Some("video/quicktime"),
            (_, b"3gp4" | b"3gp5" | b"3gp6" | b"3g2a") if &head[4..8] == b"ftyp" => return Some("video/3gpp"),
            (_, _) if &head[4..8] == b"ftyp" => return Some("video/mp4"),
            _ => {}
        }
    }
    // Bare MPEG audio frames: 11 sync bits, then the version and layer.
    match head {
        [0xff, b, ..] if b & 0xf6 == 0xf0 => Some("audio/aac"),
        [0xff, b, ..] if b & 0xe0 == 0xe0 && b & 0x06 != 0 => Some("audio/mpeg"),
        _ => None,
    }
}

/// The type to store for a file: from its first bytes, with the name settling
/// what the bytes can't (a recording with an odd start, audio-only WebM).
pub fn file_mime(head: &[u8], name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match sniff_mime(head) {
        "application/octet-stream" => media_mime_from_name(name).unwrap_or("application/octet-stream"),
        "video/webm" if matches!(ext.as_str(), "weba" | "mka") => "audio/webm",
        "video/mp4" if matches!(ext.as_str(), "m4a" | "aac") => "audio/mp4",
        sniffed => sniffed,
    }
}

/// Audio or video type from a file name, for files whose first bytes say nothing.
pub fn media_mime_from_name(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp3" | "mpga" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" | "m4b" | "mp4a" => "audio/mp4",
        "aac" => "audio/aac",
        "weba" => "audio/webm",
        "wma" => "audio/x-ms-wma",
        "aif" | "aiff" | "aifc" => "audio/aiff",
        "amr" => "audio/amr",
        "mid" | "midi" => "audio/midi",
        "mp4" | "m4v" => "video/mp4",
        "mov" | "qt" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "3gp" => "video/3gpp",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn rejects_non_hash_input() {
        assert!(is_sha256(SHA));
        assert!(!is_sha256(&SHA.to_uppercase()));
        assert!(!is_sha256("../../etc/passwd"));
        assert!(!is_sha256(&SHA[..63]));
        assert!(blob_path(Path::new("v"), "..").is_none());
    }

    #[test]
    fn blob_path_uses_prefix_folder() {
        let p = blob_path(Path::new("vault"), SHA).unwrap();
        assert_eq!(p, Path::new("vault").join("e3").join(SHA));
    }

    #[test]
    fn sniffs_audio() {
        assert_eq!(sniff_mime(b"ID3\x04\x00\x00\x00"), "audio/mpeg");
        assert_eq!(sniff_mime(b"\xff\xfb\x90\x00"), "audio/mpeg");
        assert_eq!(sniff_mime(b"\xff\xf1\x50\x80"), "audio/aac");
        assert_eq!(sniff_mime(b"RIFF\x24\x08\x00\x00WAVEfmt "), "audio/wav");
        assert_eq!(sniff_mime(b"OggS\x00\x02"), "audio/ogg");
        assert_eq!(sniff_mime(b"fLaC\x00\x00"), "audio/flac");
        assert_eq!(sniff_mime(b"\x00\x00\x00\x20ftypM4A \x00\x00"), "audio/mp4");
        assert_eq!(sniff_mime(b"FORM\x00\x00\x00\x00AIFF"), "audio/aiff");
        assert_eq!(sniff_mime(b"\xff\xd8\xff\xe0"), "image/jpeg", "JPEG is not MPEG audio");
        assert_eq!(media_mime_from_name("Voice Memo.M4A"), Some("audio/mp4"));
        assert_eq!(media_mime_from_name("notes.txt"), None);
    }

    #[test]
    fn sniffs_video_and_lets_the_name_settle_ties() {
        assert_eq!(sniff_mime(b"\x00\x00\x00\x14ftypqt  \x00\x00"), "video/quicktime");
        assert_eq!(sniff_mime(b"\x00\x00\x00\x18ftypisom\x00\x00"), "video/mp4");
        assert_eq!(sniff_mime(b"RIFF\x00\x00\x00\x00AVI LIST"), "video/x-msvideo");
        assert_eq!(file_mime(b"\x1a\x45\xdf\xa3\x01", "clip.webm"), "video/webm");
        assert_eq!(file_mime(b"\x1a\x45\xdf\xa3\x01", "note.weba"), "audio/webm");
        assert_eq!(file_mime(b"\x00\x01\x02", "IMG_0001.MOV"), "video/quicktime");
        assert_eq!(file_mime(b"\x00\x01\x02", "notes.bin"), "application/octet-stream");
    }

    #[test]
    fn sniffs_common_types() {
        assert_eq!(sniff_mime(b"\x89PNG\r\n\x1a\n...."), "image/png");
        assert_eq!(sniff_mime(b"\xff\xd8\xff\xe0"), "image/jpeg");
        assert_eq!(sniff_mime(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(sniff_mime(b"%PDF-1.7"), "application/pdf");
        assert_eq!(sniff_mime(b"hello"), "text/plain; charset=utf-8");
        assert_eq!(sniff_mime(&[0, 159, 146, 150]), "application/octet-stream");
    }
}
