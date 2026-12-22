//! `kesteral://` serves stored files (`/vault/<sha256>`) and thumbnails (`/thumb/<sha256>`).
//! Only well-formed SHA-256 names are accepted, so requests can never reach outside the data folder.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use kesteral_core::paths::DataPaths;
use kesteral_core::vault;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::state::AppState;

/// The most sent for one range. Players ask again for the rest, so a long video never sits in memory.
const CHUNK: u64 = 4 * 1024 * 1024;

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = app.try_state::<AppState>().and_then(|s| locate(&s.paths, req.uri().path()));
        let range = req.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
        responder.respond(match path {
            None => status(StatusCode::BAD_REQUEST),
            Some(p) => serve(&p, range).unwrap_or_else(|_| status(StatusCode::NOT_FOUND)),
        });
    });
}

fn locate(paths: &DataPaths, url_path: &str) -> Option<PathBuf> {
    match url_path.trim_start_matches('/').split_once('/')? {
        ("vault", sha) => vault::blob_path(&paths.vault(), sha),
        ("thumb", sha) => vault::thumb_path(&paths.thumbnails(), sha),
        _ => None,
    }
}

fn serve(path: &Path, range: Option<&str>) -> io::Result<Response<Vec<u8>>> {
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let mut head = Vec::with_capacity(512);
    file.by_ref().take(512).read_to_end(&mut head)?;
    let builder = Response::builder()
        .header(header::CONTENT_TYPE, mime(path, &head))
        .header(header::ACCEPT_RANGES, "bytes")
        // Named by content, so a name always means the same bytes.
        .header(header::CACHE_CONTROL, "max-age=31536000, immutable");
    let response = match range.map(|r| parse_range(r, total)) {
        None => {
            let mut bytes = head;
            bytes.reserve(total as usize);
            file.read_to_end(&mut bytes)?;
            builder.body(bytes)
        }
        Some(Some((start, end))) => {
            let end = end.min(start + CHUNK - 1);
            let mut bytes = vec![0; (end - start + 1) as usize];
            file.seek(SeekFrom::Start(start))?;
            file.read_exact(&mut bytes)?;
            builder
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                .body(bytes)
        }
        Some(None) => builder
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{total}"))
            .body(Vec::new()),
    };
    response.map_err(io::Error::other)
}

/// A single `bytes=` range as inclusive `(start, end)`, clamped to the file.
fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || total == 0 {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => (total.saturating_sub(suffix.parse().ok()?), total - 1),
        (s, "") => (s.parse().ok()?, total - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(total - 1)),
    };
    (start <= end && start < total).then_some((start, end))
}

fn mime(path: &Path, head: &[u8]) -> &'static str {
    if path.extension().is_some_and(|e| e == "webp") {
        return "image/webp";
    }
    match vault::sniff_mime(head) {
        // The window's video player reads MOV files as MP4 but refuses the QuickTime type.
        "video/quicktime" => "video/mp4",
        mime => mime,
    }
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    let mut res = Response::new(Vec::new());
    *res.status_mut() = code;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-20", 100), Some((80, 99)));
        for bad in ["bytes=100-", "bytes=5-2", "bytes=0-1,5-6", "items=0-1", "bytes=x-"] {
            assert_eq!(parse_range(bad, 100), None, "{bad}");
        }
    }

    #[test]
    fn long_files_come_in_pieces_and_whole_when_asked() {
        let path = std::env::temp_dir().join(format!("kesteral-range-{}", std::process::id()));
        let data: Vec<u8> = (0..CHUNK + 1000).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let first = serve(&path, Some("bytes=5-")).unwrap();
        assert_eq!(first.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(first.body().as_slice(), &data[5..5 + CHUNK as usize]);
        assert_eq!(first.headers()[header::CONTENT_RANGE], format!("bytes 5-{}/{}", CHUNK + 4, data.len()));
        assert_eq!(serve(&path, Some("bytes=-3")).unwrap().body().as_slice(), &data[data.len() - 3..]);
        assert_eq!(serve(&path, None).unwrap().body(), &data);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn only_real_names_are_served() {
        let paths = DataPaths::new("data");
        let sha = "ab".repeat(32);
        assert!(locate(&paths, &format!("/vault/{sha}")).is_some());
        for bad in ["/vault/../kesteral.db", "/vault/", "/settings.json", &format!("/other/{sha}")] {
            assert!(locate(&paths, bad).is_none(), "{bad}");
        }
    }
}
