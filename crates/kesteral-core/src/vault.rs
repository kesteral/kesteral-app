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
    fn sniffs_common_types() {
        assert_eq!(sniff_mime(b"\x89PNG\r\n\x1a\n...."), "image/png");
        assert_eq!(sniff_mime(b"\xff\xd8\xff\xe0"), "image/jpeg");
        assert_eq!(sniff_mime(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(sniff_mime(b"%PDF-1.7"), "application/pdf");
        assert_eq!(sniff_mime(b"hello"), "text/plain; charset=utf-8");
        assert_eq!(sniff_mime(&[0, 159, 146, 150]), "application/octet-stream");
    }
}
