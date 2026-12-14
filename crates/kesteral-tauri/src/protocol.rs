//! `kesteral://` protocol: serves vault files (`/vault/<sha256>`) and thumbnails (`/thumb/<sha256>`).
//! Only well-formed SHA-256 names are accepted, so requests can never reach outside the data folder.

use std::borrow::Cow;

use kesteral_core::vault;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{Manager, Runtime, UriSchemeContext};

use crate::state::AppState;

type Body = Cow<'static, [u8]>;

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: Request<Vec<u8>>) -> Response<Body> {
    let state = ctx.app_handle().state::<AppState>();
    let mut parts = req.uri().path().trim_start_matches('/').splitn(2, '/');
    let path = match (parts.next(), parts.next()) {
        (Some("vault"), Some(sha)) => vault::blob_path(&state.paths.vault(), sha),
        (Some("thumb"), Some(sha)) => vault::thumb_path(&state.paths.thumbnails(), sha),
        _ => None,
    };
    let Some(path) = path else {
        return status(StatusCode::BAD_REQUEST);
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return status(StatusCode::NOT_FOUND);
    };
    let mime = sniff(&path, &bytes);
    let total = bytes.len() as u64;
    let builder = Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        // Content-addressed: a name always maps to the same bytes.
        .header(header::CACHE_CONTROL, "max-age=31536000, immutable");
    let range = req.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
    // Audio players ask for byte ranges so they can seek.
    let response = match range.map(|r| parse_range(r, total)) {
        None => builder.body(Cow::Owned(bytes)),
        Some(Some((start, end))) => builder
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
            .body(Cow::Owned(bytes[start as usize..=end as usize].to_vec())),
        Some(None) => builder
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{total}"))
            .body(Cow::Borrowed(&[][..])),
    };
    response.unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
}

/// A single `bytes=` range as inclusive `(start, end)`, clamped to the file.
fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || total == 0 {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            (total.saturating_sub(n), total - 1)
        }
        (s, "") => (s.parse().ok()?, total - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(total - 1)),
    };
    (start <= end && start < total).then_some((start, end))
}

fn sniff(path: &std::path::Path, bytes: &[u8]) -> &'static str {
    if path.extension().is_some_and(|e| e == "webp") {
        return "image/webp";
    }
    match vault::sniff_mime(&bytes[..bytes.len().min(512)]) {
        // The window's video player reads MOV files as MP4 but refuses the QuickTime type.
        "video/quicktime" => "video/mp4",
        mime => mime,
    }
}

fn status(code: StatusCode) -> Response<Body> {
    let mut res = Response::new(Cow::Borrowed(&[][..]));
    *res.status_mut() = code;
    res
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn byte_ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-20", 100), Some((80, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
        assert_eq!(parse_range("bytes=5-2", 100), None);
        assert_eq!(parse_range("bytes=0-1,5-6", 100), None);
        assert_eq!(parse_range("items=0-1", 100), None);
    }
}
