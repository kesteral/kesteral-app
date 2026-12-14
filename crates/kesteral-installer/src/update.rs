//! Finds a newer Kesteral Setup on GitHub and downloads it, so the setup
//! program always installs the newest release. This is the only place
//! Kesteral talks to the internet; the app itself never does.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::payload;

/// `owner/name` of the GitHub repo that publishes releases. Override at build
/// time with the `KESTERAL_REPO` environment variable.
pub const REPO: &str = match option_env!("KESTERAL_REPO") {
    Some(repo) => repo,
    None => "kesteral/kesteral-app",
};

/// Passed to a downloaded setup so it doesn't look for updates again.
pub const SKIP_FLAG: &str = "--no-update-check";

const ASSET_PREFIX: &str = "Kesteral-Setup-";
const ASSET_SUFFIX: &str = ".exe";
const USER_AGENT: &str = "Kesteral-Setup";
/// Setup files are around 10 MB; anything far bigger is not ours.
const MAX_SIZE: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex SHA-256 from GitHub, when the release lists one.
    pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// `v1.2.3` or `1.2.3` as numbers. Anything else (including pre-release tags) is `None`.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let mut parts = s.trim().trim_start_matches(['v', 'V']).split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse_version(candidate), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// The update a GitHub `releases/latest` response offers over `current`, if any.
pub fn from_release_json(json: &str, current: &str) -> Option<Update> {
    let release: Release = serde_json::from_str(json).ok()?;
    if release.draft || release.prerelease || !is_newer(&release.tag_name, current) {
        return None;
    }
    let asset = release.assets.into_iter().find(|a| {
        a.name.starts_with(ASSET_PREFIX)
            && a.name.ends_with(ASSET_SUFFIX)
            && a.browser_download_url.starts_with("https://github.com/")
            && a.size > 0
            && a.size <= MAX_SIZE
    })?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase);
    Some(Update {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        url: asset.browser_download_url,
        size: asset.size,
        sha256,
    })
}

/// Asks GitHub for the latest release. `Ok(None)` means this setup is already the newest.
pub fn check(current: &str) -> Result<Option<Update>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(6))
        .user_agent(USER_AGENT)
        .build();
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    Ok(from_release_json(&body, current))
}

/// Downloads the newer setup into `dir`, checks it, and returns its path.
/// `progress` gets the share done, 0.0 to 1.0.
pub fn download(update: &Update, dir: &Path, progress: &dyn Fn(f64)) -> Result<PathBuf, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(USER_AGENT)
        .build();
    let response = agent.get(&update.url).call().map_err(|e| e.to_string())?;
    let mut reader = response.into_reader().take(update.size + 1);

    let mut bytes = Vec::with_capacity(update.size as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        progress((bytes.len() as f64 / update.size as f64).min(1.0));
    }
    verify(&bytes, update)?;

    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{ASSET_PREFIX}{}{ASSET_SUFFIX}", update.version));
    let mut file = fs::File::create(&path).map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    Ok(path)
}

/// Size, checksum and shape must all match before the file is run.
pub fn verify(bytes: &[u8], update: &Update) -> Result<(), String> {
    if bytes.len() as u64 != update.size {
        return Err("The download was cut short.".into());
    }
    if let Some(expected) = &update.sha256 {
        let actual: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        if &actual != expected {
            return Err("The download doesn't match the release.".into());
        }
    }
    if !bytes.starts_with(b"MZ") || payload::split(bytes).is_none() {
        return Err("The download isn't a Kesteral Setup file.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[
                {{"name":"notes.txt","browser_download_url":"https://github.com/o/r/releases/download/{tag}/notes.txt","size":10}},
                {{"name":"Kesteral-Setup-0.2.0.exe","browser_download_url":"https://github.com/o/r/releases/download/{tag}/Kesteral-Setup-0.2.0.exe","size":1234,"digest":"{digest}"}}
            ]}}"#
        )
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(parse_version("v0.10.2"), Some((0, 10, 2)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3-beta"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
    }

    #[test]
    fn picks_the_setup_file_from_a_newer_release() {
        let hex = "AB".repeat(32);
        let u = from_release_json(&release("v0.2.0", &format!("sha256:{hex}")), "0.1.0").unwrap();
        assert_eq!(u.version, "0.2.0");
        assert!(u.url.ends_with("Kesteral-Setup-0.2.0.exe"));
        assert_eq!(u.size, 1234);
        assert_eq!(u.sha256.as_deref(), Some("ab".repeat(32).as_str()));
    }

    #[test]
    fn ignores_same_older_prerelease_and_bad_input() {
        assert!(from_release_json(&release("v0.1.0", ""), "0.1.0").is_none());
        assert!(from_release_json(&release("v0.0.5", ""), "0.1.0").is_none());
        let pre = release("v0.2.0", "").replace(r#""prerelease":false"#, r#""prerelease":true"#);
        assert!(from_release_json(&pre, "0.1.0").is_none());
        assert!(from_release_json("not json", "0.1.0").is_none());
        let elsewhere = release("v0.2.0", "").replace("https://github.com/", "https://example.com/");
        assert!(from_release_json(&elsewhere, "0.1.0").is_none());
        let no_digest = from_release_json(&release("v0.2.0", "md5:abc"), "0.1.0").unwrap();
        assert_eq!(no_digest.sha256, None);
    }

    #[test]
    fn verify_checks_size_checksum_and_shape() {
        let good = payload::append(b"MZ setup", b"app").unwrap();
        let sha: String = Sha256::digest(&good).iter().map(|b| format!("{b:02x}")).collect();
        let mut u = Update { version: "0.2.0".into(), url: String::new(), size: good.len() as u64, sha256: Some(sha) };
        assert!(verify(&good, &u).is_ok());

        let mut tampered = good.clone();
        tampered[3] ^= 1;
        assert!(verify(&tampered, &u).is_err(), "checksum");
        assert!(verify(&good[..good.len() - 1], &u).is_err(), "size");

        u.sha256 = None;
        let not_setup = b"MZ plain program".to_vec();
        u.size = not_setup.len() as u64;
        assert!(verify(&not_setup, &u).is_err(), "no packed app");
    }
}
