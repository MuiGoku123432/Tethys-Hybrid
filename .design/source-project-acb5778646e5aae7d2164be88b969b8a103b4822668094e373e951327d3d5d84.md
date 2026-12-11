//! Tethys deterministic world engine: continent placement, parameters and the
//! generate pipeline. Output bytes depend only on (seed, k, parameters).

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub mod column;
pub mod continent;
pub mod determinism;
pub mod erosion;
pub mod grid;
pub mod hash;
pub mod mapfile;
pub(crate) mod noise;
pub mod par;
pub mod params;
pub mod pipeline;
pub mod report;
pub mod stages;
pub mod timing;
pub mod torus;
pub mod world;

/// Version of every on-disk format this crate writes. Bump when output bytes change.
pub const SCHEMA_VERSION: u32 = 1;

/// Version of this engine crate, recorded in every output.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Lowercase hex encoding, used for keys in file names and JSON.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(char::from(DIGITS[usize::from(b >> 4)]));
        s.push(char::from(DIGITS[usize::from(b & 0x0f)]));
    }
    s
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `bytes` to `{path}.tmp-{pid}-{n}` and renames it over `path`, so a reader
/// never sees a partial file at the final path. The temp file is removed on error.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let Some(file_name) = path.file_name() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "write_atomic: path has no file name",
        ));
    };
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(".tmp-{}-{n}", std::process::id()));
    let tmp = path.with_file_name(tmp_name);
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_lowercase_and_zero_padded() {
        assert_eq!(hex(&[0x00, 0x0f, 0xab, 0xff]), "000fabff");
    }
}
