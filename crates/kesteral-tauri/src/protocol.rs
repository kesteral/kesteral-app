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
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mime = sniff(&path, &bytes);
            Response::builder()
                .header(header::CONTENT_TYPE, mime)
                // Content-addressed: a name always maps to the same bytes.
                .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                .body(Cow::Owned(bytes))
                .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
        }
        Err(_) => status(StatusCode::NOT_FOUND),
    }
}

fn sniff(path: &std::path::Path, bytes: &[u8]) -> &'static str {
    if path.extension().is_some_and(|e| e == "webp") {
        return "image/webp";
    }
    vault::sniff_mime(&bytes[..bytes.len().min(512)])
}

fn status(code: StatusCode) -> Response<Body> {
    let mut res = Response::new(Cow::Borrowed(&[][..]));
    *res.status_mut() = code;
    res
}
