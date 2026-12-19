//! Streaming SHA-256 for multi-gigabyte files: fixed-size chunks, constant memory.

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

const CHUNK: usize = 4 * 1024 * 1024;

/// Hashes `path`, calling `progress(bytes_done, bytes_total)` after every chunk.
/// Returns early with `None` when `cancelled()` becomes true.
pub fn sha256_file(
    path: &Path,
    mut progress: impl FnMut(u64, u64),
    cancelled: impl Fn() -> bool,
) -> std::io::Result<Option<String>> {
    let mut file = std::fs::File::open(path)?;
    let total = file.metadata()?.len();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    let mut done: u64 = 0;
    loop {
        if cancelled() {
            return Ok(None);
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done, total);
    }
    Ok(Some(hex(&hasher.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn matches_known_digest_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.bin");
        std::fs::File::create(&p)
            .unwrap()
            .write_all(b"abc")
            .unwrap();
        let mut calls = 0;
        let digest = sha256_file(
            &p,
            |d, t| {
                calls += 1;
                assert_eq!((d, t), (3, 3));
            },
            || false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn large_file_streams_in_chunks_and_can_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.bin");
        let data = vec![7u8; CHUNK * 2 + 10];
        std::fs::write(&p, &data).unwrap();
        let mut chunks = 0;
        let digest = sha256_file(&p, |_, _| chunks += 1, || false)
            .unwrap()
            .unwrap();
        assert_eq!(chunks, 3);
        let expected = hex(&Sha256::digest(&data));
        assert_eq!(digest, expected);

        let cancelled = sha256_file(&p, |_, _| {}, || true).unwrap();
        assert!(cancelled.is_none());
    }
}
