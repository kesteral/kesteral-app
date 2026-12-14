//! The app travels inside the setup program, appended to its end:
//! `[setup program][compressed app][app size: u64 LE][MAGIC]`.
//! The uninstaller is the same setup program with that tail cut off.

use std::io::{self, Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

pub const MAGIC: &[u8; 8] = b"KESTPAY1";
const TRAILER: usize = 16;

/// Setup program plus the compressed app.
pub fn append(setup: &[u8], app: &[u8]) -> io::Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::with_capacity(app.len() / 2), Compression::best());
    enc.write_all(app)?;
    let packed = enc.finish()?;
    let mut out = Vec::with_capacity(setup.len() + packed.len() + TRAILER);
    out.extend_from_slice(setup);
    out.extend_from_slice(&packed);
    out.extend_from_slice(&(packed.len() as u64).to_le_bytes());
    out.extend_from_slice(MAGIC);
    Ok(out)
}

/// Splits a setup program into (program without the app, compressed app). `None` when nothing is appended.
pub fn split(file: &[u8]) -> Option<(&[u8], &[u8])> {
    if file.len() < TRAILER || &file[file.len() - 8..] != MAGIC {
        return None;
    }
    let len_bytes: [u8; 8] = file[file.len() - TRAILER..file.len() - 8].try_into().ok()?;
    let len = usize::try_from(u64::from_le_bytes(len_bytes)).ok()?;
    let end = file.len() - TRAILER;
    let start = end.checked_sub(len)?;
    Some((&file[..start], &file[start..end]))
}

pub fn unpack(packed: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    ZlibDecoder::new(packed).read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let setup = b"MZ setup program bytes".to_vec();
        let app: Vec<u8> = (0..50_000u32).flat_map(|i| (i % 251).to_le_bytes()).collect();
        let file = append(&setup, &app).unwrap();
        let (program, packed) = split(&file).unwrap();
        assert_eq!(program, setup.as_slice());
        assert_eq!(unpack(packed).unwrap(), app);
    }

    #[test]
    fn plain_programs_have_no_app() {
        assert!(split(b"MZ just a program").is_none());
        assert!(split(b"").is_none());
        let mut bad = b"tiny".to_vec();
        bad.extend_from_slice(&(999u64).to_le_bytes());
        bad.extend_from_slice(MAGIC);
        assert!(split(&bad).is_none(), "length larger than the file");
    }
}
